// Port of Enc2MusicXML, copyright (C) 2018 Leon Vinken, which builds on enc2ly by
// Felipe E. F. de Castro. GNU General Public License, version 3 or (at your option)
// any later version.

//! Reader for Encore (`.enc`) files.
//!
//! This is a port of the reader in Enc2MusicXML (`encfile.cpp`), kept
//! behaviour-compatible so its output can be compared with the original.

use std::collections::BTreeMap;

use crate::model::*;
use crate::reader::Reader;

/// Notes within this many ticks of each other count as simultaneous
/// (timing drift of live-recorded chords).
const CHORD_CLUSTER_THRESHOLD: i32 = 4;

/// Parses the bytes of an Encore file. Never fails: unreadable parts are
/// skipped or left at their defaults, as the original tool does.
pub fn parse(bytes: &[u8]) -> EncFile {
    let mut r = Reader::new(bytes);
    let mut file = EncFile {
        header: read_header(&mut r),
        ..EncFile::default()
    };
    let mut char_size = CharSize::OneByte;

    while !r.at_end() {
        let magic = find_next_known_magic(&mut r);
        let var_size = r.u32();
        match magic.as_str() {
            "LINE" => {
                let line = read_line(&mut r, var_size, i32::from(file.header.staff_per_system));
                file.lines.push(line);
            }
            "MEAS" => {
                let mut m = read_measure(&mut r, var_size, &mut file.none_elems, file.header.is_very_old_format());
                calculate_real_durations(&mut m);
                file.measures.push(m);
            }
            "TEXT" => file.text = read_text(&mut r, var_size),
            "TITL" => file.title = read_title(&mut r, var_size, char_size),
            m if is_instrument_magic(m) => {
                let probe = !file.header.is_old_format() && !file.header.is_very_old_format();
                let instrument = read_instrument(&mut r, var_size, probe);
                char_size = instrument.char_size();
                file.instruments.push(instrument);
            }
            _ => r.skip(i64::from(var_size)),
        }
    }

    fixup_instruments(&mut file.instruments, i32::from(file.header.instrument_count));
    while (file.instruments.len() as i64) < i64::from(file.header.instrument_count) {
        file.instruments.push(Instrument::default());
    }
    if !file.header.is_old_format() && !file.header.is_very_old_format() {
        recover_instrument_names(&mut r, &mut file.instruments);
        read_midi_programs(&mut r, &mut file.instruments);
    }
    if let Some(first) = file.lines.first() {
        count_staves(&mut file.instruments, &first.staves);
        propagate_staff_visibility(&mut file.instruments, &first.staves);
    }
    add_spanner_ends(&mut file.measures);
    file
}

/// Why a file cannot be converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreadable {
    /// No Encore header: not an Encore file, or a damaged one.
    NotEncore,
    /// An older Encore format, saved in an encrypted container (`ZBOT`,
    /// `ZBOP` or `ZBO6`). Not supported yet.
    Encrypted(String),
    /// An Encore file with no measure: there is nothing to convert.
    NoMeasures,
}

/// Checks that `parse` found a score in the file. `parse` itself never fails,
/// so without this check any file would "convert" to an empty score.
pub fn check(file: &EncFile) -> Result<(), Unreadable> {
    if file.header.magic.is_empty() {
        let magic = &file.header.unknown_magic;
        return Err(if matches!(magic.as_str(), "ZBOT" | "ZBOP" | "ZBO6") {
            Unreadable::Encrypted(magic.clone())
        } else {
            Unreadable::NotEncore
        });
    }
    if file.measures.is_empty() {
        return Err(Unreadable::NoMeasures);
    }
    Ok(())
}

// ---------------------------------------------------------------------
// blocks and magic strings
// ---------------------------------------------------------------------

fn read_magic(r: &mut Reader) -> String {
    let mut magic = String::new();
    for _ in 0..4 {
        if r.at_end() {
            break;
        }
        magic.push(char::from(r.u8()));
    }
    magic
}

fn is_instrument_magic(magic: &str) -> bool {
    let c: Vec<char> = magic.chars().collect();
    c.len() >= 4 && c[0] == 'T' && c[1] == 'K' && c[2].is_ascii_digit() && c[3].is_ascii_digit()
}

fn is_known_magic(magic: &str) -> bool {
    magic.chars().count() >= 4 && (matches!(magic, "LINE" | "MEAS" | "TITL" | "TEXT") || is_instrument_magic(magic))
}

/// Slides a four-character window over the data until it matches a block
/// we handle. Returns an empty string at the end of the data.
fn find_next_known_magic(r: &mut Reader) -> String {
    let mut window: Vec<char> = read_magic(r).chars().collect();
    let as_string = |w: &[char]| w.iter().collect::<String>();
    while !is_known_magic(&as_string(&window)) && !r.at_end() {
        if !window.is_empty() {
            window.remove(0);
        }
        window.push(char::from(r.u8()));
    }
    let magic = as_string(&window);
    if is_known_magic(&magic) { magic } else { String::new() }
}

fn read_header(r: &mut Reader) -> Header {
    let mut h = Header {
        magic: read_magic(r),
        ..Header::default()
    };
    match h.magic.as_str() {
        "SCOW" => r.set_little_endian(true),
        "SCO5" => r.set_little_endian(false),
        _ => {
            h.unknown_magic = std::mem::take(&mut h.magic);
            return h;
        }
    }
    h.format_magic = r.u8();
    r.skip(0x28 - 5);
    h.version = r.u16();
    h.unknown1 = r.u16();
    h.fixed1 = r.u16();
    h.line_count = r.i16();
    h.page_count = r.i16();
    h.instrument_count = r.i8();
    h.staff_per_system = r.i8();
    h.measure_count = r.i16();
    r.skip(0xC2 - 0x36);
    h
}

fn read_instrument(r: &mut Reader, var_size: u32, probe_encoding: bool) -> Instrument {
    let mut instrument = Instrument {
        offset: var_size & 0xFFFF,
        ..Instrument::default()
    };
    let mut size = instrument.char_size();
    if probe_encoding && size == CharSize::OneByte {
        let saved = r.pos() as i64;
        let (b0, b1) = (r.u8(), r.u8());
        r.seek(saved);
        if (0x20..0x7F).contains(&b0) && b1 == 0 {
            size = CharSize::TwoBytes;
        }
    }
    let mut nread: i64 = 8;
    let mut units: Vec<u16> = Vec::new();
    loop {
        let unit = match size {
            CharSize::OneByte => {
                nread += 1;
                u16::from(r.u8())
            }
            CharSize::TwoBytes => {
                nread += 2;
                r.u16()
            }
        };
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    instrument.name = String::from_utf16_lossy(&units);
    r.skip(i64::from(instrument.offset) - nread);
    instrument
}

fn read_line(r: &mut Reader, var_size: u32, staff_per_system: i32) -> Line {
    let mut line = Line {
        offset: var_size,
        ..Line::default()
    };
    r.skip(10);
    line.start = r.u16();
    line.measure_count = r.u8();
    for _ in 0..staff_per_system.max(0) {
        line.staves.push(read_line_staff(r));
    }
    r.skip(i64::from(var_size) + 8 - 21 - 30 * i64::from(staff_per_system));
    line
}

fn read_line_staff(r: &mut Reader) -> LineStaff {
    r.skip(14);
    let clef = r.i8();
    let key = r.u8();
    let page_idx = r.u8();
    r.skip(2);
    let show_staff = r.u8() != 0;
    let staff_type = StaffType::from_u8(r.u8());
    let instr_staff_idx = r.u8();
    r.skip(8);
    LineStaff {
        clef,
        key,
        page_idx,
        show_staff,
        staff_type,
        instr_staff_idx,
    }
}

// ---------------------------------------------------------------------
// measures
// ---------------------------------------------------------------------

fn read_measure(r: &mut Reader, var_size: u32, none_elems: &mut usize, very_old: bool) -> Measure {
    let mut m = Measure {
        varsize: var_size,
        ..Measure::default()
    };
    let start = r.pos() as i64;

    m.bpm = r.u16();
    m.time_sig_glyph = r.u8();
    r.skip(1);
    m.beat_ticks = r.u16();
    m.dur_ticks = r.u16();

    r.seek(start + 0x08);
    m.time_sig_num = r.u8();
    m.time_sig_den = r.u8();

    r.seek(start + 0x0C);
    m.bar_type_start = r.u8();
    m.bar_type_end = r.u8();
    r.skip(1);
    m.repeat_alternative = r.u8();

    // The jump sign is byte 1 of this 32-bit value.
    r.seek(start + 0x19);
    m.coda = r.u32();

    let elem_offset: i64 = if very_old { 0x3E } else { 0x36 };
    r.seek(start + elem_offset);
    let end = start + i64::from(m.varsize) + elem_offset;

    let mut tick = r.u16();
    if tick == 0xFFFF {
        r.seek(end);
        return m;
    }

    const MAX_ELEMENTS: usize = 10_000;
    let mut count = 0;
    while tick != 0xFFFF {
        count += 1;
        if count > MAX_ELEMENTS || r.pos() as i64 >= end - 2 {
            break;
        }
        let elem_start = r.pos() as i64 - 2;
        let type_voice = r.u8();
        // Sometimes the previous element is two bytes too short and the
        // end marker 0xFFFF lands in the type byte and the next one.
        if type_voice == 0xFF {
            r.u8();
            break;
        }
        let type_code = type_voice >> 4;
        let voice = type_voice & 0x0F;

        let Some(kind) = kind_from_code(type_code) else {
            // Unsupported element type: skip it using its size field.
            let size = r.u8();
            if size > 3 {
                r.seek(elem_start + i64::from(size));
            } else {
                break;
            }
            tick = r.u16();
            continue;
        };

        let mut elem = MeasureElem {
            tick,
            type_code,
            voice,
            size: 0,
            staff_idx: 0,
            xoffset: 0,
            real_duration: -1,
            synthetic: false,
            data: ElemData::Unknown,
        };
        read_elem(r, &mut elem, kind);
        let size = elem.size;
        if elem.data_kind().is_none() {
            *none_elems += 1;
        } else {
            m.elems.push(elem);
        }

        if size > 0 {
            let spacing = if very_old { i64::from(size) * 2 } else { i64::from(size) };
            r.seek(elem_start + spacing);
        } else {
            r.seek(r.pos() as i64 + 1);
        }

        tick = r.u16();
        if very_old && r.pos() as i64 >= end - 4 {
            break;
        }
    }
    r.seek(end);
    m
}

/// `None` for codes above 11 (unsupported); `Some(None)` is not needed
/// because the "none" kind is handled through [`MeasureElem::data_kind`].
fn kind_from_code(code: u8) -> Option<ElemKind> {
    Some(match code {
        0 => ElemKind::None,
        1 => ElemKind::Clef,
        2 => ElemKind::KeyChange,
        3 => ElemKind::Tie,
        4 => ElemKind::Beam,
        5 => ElemKind::Ornament,
        6 => ElemKind::Lyric,
        7 => ElemKind::Chord,
        8 => ElemKind::Rest,
        9 => ElemKind::Note,
        10 | 11 => ElemKind::Unknown,
        _ => return None,
    })
}

impl MeasureElem {
    /// Kind of the element, or `None` for a "none" element, which the
    /// original reader reads and then drops.
    fn data_kind(&self) -> Option<ElemKind> {
        if self.type_code == 0 {
            None
        } else {
            Some(self.data.kind())
        }
    }
}

fn read_elem_header(r: &mut Reader, e: &mut MeasureElem) {
    e.size = r.u8();
    e.staff_idx = r.u8() & 0x3F;
}

fn skip_rest_of(r: &mut Reader, e: &MeasureElem, already: i64) {
    r.skip(i64::from(e.size) - 5 - already);
}

fn read_elem(r: &mut Reader, e: &mut MeasureElem, kind: ElemKind) {
    read_elem_header(r, e);
    match kind {
        ElemKind::None | ElemKind::Unknown => {
            skip_rest_of(r, e, 0);
            e.data = ElemData::Unknown;
        }
        ElemKind::Clef => {
            skip_rest_of(r, e, 0);
            e.data = ElemData::Clef;
        }
        ElemKind::KeyChange => {
            let tipo = r.u8();
            skip_rest_of(r, e, 1);
            e.xoffset = 0;
            e.data = ElemData::KeyChange { tipo };
        }
        ElemKind::Tie => {
            let dir = if e.size > 5 { r.u8() } else { 0 };
            let read5 = i64::from(e.size > 5);
            r.skip(4);
            e.xoffset = r.u8();
            r.skip(i64::from(e.size) - 5 - read5 - 5 - 1);
            e.data = ElemData::Tie { is_start: dir == 0xFE };
        }
        ElemKind::Beam => {
            skip_rest_of(r, e, 0);
            e.xoffset = 255;
            e.data = ElemData::Beam;
        }
        ElemKind::Ornament => e.data = ElemData::Ornament(read_ornament(r, e)),
        ElemKind::Lyric => {
            skip_rest_of(r, e, 0);
            e.data = ElemData::Lyric;
        }
        ElemKind::Chord => e.data = ElemData::Chord(read_chord(r, e)),
        ElemKind::Rest => {
            let face_value = r.u8();
            r.skip(4);
            e.xoffset = r.u8();
            r.skip(2);
            let tuplet = r.u8();
            let dot_control = r.u8();
            r.skip(i64::from(e.size) - 10 - 5);
            e.data = ElemData::Rest(Rest {
                face_value,
                tuplet,
                dot_control,
            });
        }
        ElemKind::Note => e.data = ElemData::Note(read_note(r, e)),
    }
}

fn read_ornament(r: &mut Reader, e: &mut MeasureElem) -> Ornament {
    let mut o = Ornament::default();
    let mut rem = (i32::from(e.size) - 5).max(0);
    fn rd(r: &mut Reader, rem: &mut i32, field: &mut u8) {
        if *rem > 0 {
            *field = r.u8();
            *rem -= 1;
        }
    }
    fn sk(r: &mut Reader, rem: &mut i32, n: i32) {
        let t = n.min(*rem);
        if t > 0 {
            r.skip(i64::from(t));
            *rem -= t;
        }
    }
    rd(r, &mut rem, &mut o.tipo);
    sk(r, &mut rem, 4);
    rd(r, &mut rem, &mut e.xoffset);
    sk(r, &mut rem, 7);
    rd(r, &mut rem, &mut o.al_mezuro);
    sk(r, &mut rem, 1);
    rd(r, &mut rem, &mut o.xoffset2);
    sk(r, &mut rem, 5);
    rd(r, &mut rem, &mut o.speguleco);
    o.speguleco &= 3;
    sk(r, &mut rem, 1);
    rd(r, &mut rem, &mut o.noto);
    sk(r, &mut rem, 1);
    rd(r, &mut rem, &mut o.tempo);
    sk(r, &mut rem, 1);
    rd(r, &mut rem, &mut o.tind);
    if rem > 0 {
        r.skip(i64::from(rem));
    }
    o
}

fn read_chord(r: &mut Reader, e: &mut MeasureElem) -> Chord {
    let mut c = Chord {
        toniko: r.u8(),
        tipo: r.u8(),
        ..Chord::default()
    };
    r.skip(3);
    e.xoffset = r.u8();
    r.skip(1);
    c.radiko = r.u8();
    c.baso = r.u8();
    if c.tipo & 1 != 0 {
        // 18 UTF-16 characters, NUL-terminated
        let mut units = Vec::new();
        let mut done = false;
        for _ in 0..18 {
            let lower = u16::from(r.u8());
            let upper = u16::from(r.u8());
            let unit = (upper << 8) + lower;
            if unit == 0 {
                done = true;
            }
            if !done {
                units.push(unit);
            }
        }
        c.text = String::from_utf16_lossy(&units);
        r.skip(i64::from(e.size) - 5 - 9 - 2 * 18);
    } else {
        r.skip(i64::from(e.size) - 5 - 9);
    }
    c
}

fn read_note(r: &mut Reader, e: &mut MeasureElem) -> Note {
    // Format 0xC2 notes (size 22) store the pitch where the tuplet byte is.
    let needs_pitch_fix = e.size == 22;
    let mut n = Note {
        face_value: r.u8(),
        grace1: r.u8(),
        grace2: r.u8(),
        ..Note::default()
    };
    r.skip(2);
    e.xoffset = r.u8();
    r.skip(1);
    n.position = r.i8();
    n.tuplet = r.u8();
    n.dot_control = r.u8();
    n.semitone_pitch = r.u8();
    n.playback_dur_ticks = r.u16();
    r.skip(1);
    n.velocity = r.u8();
    n.options = r.u8();
    n.alteration_glyph = r.u8();
    r.skip(2);
    n.articulation_up = r.u8();
    r.skip(1);
    n.articulation_down = r.u8();
    r.skip(i64::from(e.size) - 27);
    if needs_pitch_fix {
        n.semitone_pitch = n.tuplet;
        n.tuplet = 0;
    }
    n
}

/// Computes `real_duration` of notes and rests from tick differences.
fn calculate_real_durations(m: &mut Measure) {
    let dur_ticks = m.dur_ticks;
    let mut groups: BTreeMap<(u8, u8), Vec<usize>> = BTreeMap::new();
    for (i, e) in m.elems.iter().enumerate() {
        if e.tick > dur_ticks {
            continue;
        }
        if matches!(e.data, ElemData::Note(_) | ElemData::Rest(_)) {
            groups.entry((e.staff_idx, e.voice)).or_default().push(i);
        }
    }
    for idxs in groups.values_mut() {
        idxs.sort_by_key(|&i| m.elems[i].tick);
        for k in 0..idxs.len() {
            let tick_i = i32::from(m.elems[idxs[k]].tick);
            let next_tick: i16 = if k + 1 < idxs.len() {
                let mut j = k + 1;
                while j < idxs.len() && i32::from(m.elems[idxs[j]].tick) == tick_i {
                    j += 1;
                }
                while j < idxs.len() && i32::from(m.elems[idxs[j]].tick) - tick_i < CHORD_CLUSTER_THRESHOLD {
                    j += 1;
                }
                if j < idxs.len() {
                    m.elems[idxs[j]].tick as i16
                } else {
                    dur_ticks as i16
                }
            } else {
                dur_ticks as i16
            };
            let duration = i32::from(next_tick) - tick_i;
            if duration > 0 {
                m.elems[idxs[k]].real_duration = duration as i16;
            }
        }
    }
}

// ---------------------------------------------------------------------
// TEXT and TITL blocks
// ---------------------------------------------------------------------

fn read_text(r: &mut Reader, var_size: u32) -> Text {
    let mut t = Text {
        varsize: var_size,
        ..Text::default()
    };
    r.skip(2);
    let count = r.u16();
    r.skip(4);
    for _ in 0..count {
        t.texts.push(read_single_text(r));
    }
    t
}

/// A text starts with a 16-byte header whose first two bytes are the size
/// of the rest of the header plus the string.
fn read_single_text(r: &mut Reader) -> String {
    let size = r.u16();
    r.skip(14);
    let mut text = String::new();
    let mut done = false;
    // The original loops 4 billion times when `size` < 14; we read nothing.
    for _ in 0..size.saturating_sub(14) {
        let b = r.u8();
        if b == 0 || b == 4 {
            done = true;
        }
        if !done {
            text.push(char::from(b));
        }
    }
    text
}

fn read_text_item(r: &mut Reader, size: CharSize) -> String {
    r.skip(30);
    let mut units: Vec<u16> = Vec::new();
    let mut done = false;
    let chars = match size {
        CharSize::OneByte => 66,
        CharSize::TwoBytes => 513,
    };
    for _ in 0..chars {
        let unit = match size {
            CharSize::OneByte => u16::from(r.u8()),
            CharSize::TwoBytes => {
                let lower = u16::from(r.u8());
                let upper = u16::from(r.u8());
                (upper << 8) + lower
            }
        };
        if unit == 0 {
            done = true;
        }
        if !done {
            units.push(unit);
        }
    }
    String::from_utf16_lossy(&units)
}

fn read_title(r: &mut Reader, var_size: u32, char_size: CharSize) -> Title {
    let mut t = Title {
        varsize: var_size,
        ..Title::default()
    };
    // The block size tells the encoding better than the TK00 block does.
    let cs = if var_size >= 10_000 {
        CharSize::TwoBytes
    } else {
        char_size
    };
    r.skip(2);
    t.title = read_text_item(r, cs);
    let mut items = |n: usize| (0..n).map(|_| read_text_item(r, cs)).collect::<Vec<_>>();
    t.subtitle = items(2);
    t.instruction = items(3);
    t.author = items(4);
    t.header = items(2);
    t.footer = items(2);
    t.copyright = items(6);
    r.skip(match cs {
        CharSize::OneByte => 504,
        CharSize::TwoBytes => 120,
    });
    t
}

// ---------------------------------------------------------------------
// post-processing
// ---------------------------------------------------------------------

/// Copies slur and wedge starts as stop elements into the measure where
/// they end.
fn add_spanner_ends(measures: &mut [Measure]) {
    let mut ends: Vec<Vec<MeasureElem>> = vec![Vec::new(); measures.len()];
    for (i, m) in measures.iter().enumerate() {
        for e in &m.elems {
            let ElemData::Ornament(o) = &e.data else { continue };
            let stop = match o.tipo {
                ornament_type::SLUR_START => ornament_type::SLUR_STOP,
                ornament_type::WEDGE_START => ornament_type::WEDGE_STOP,
                _ => continue,
            };
            let end_meas = i as i64 + i64::from(o.al_mezuro);
            if end_meas >= 0 && (end_meas as usize) < ends.len() {
                let mut end = e.clone();
                end.synthetic = true;
                end.xoffset = o.xoffset2;
                if let ElemData::Ornament(eo) = &mut end.data {
                    eo.tipo = stop;
                }
                ends[end_meas as usize].push(end);
            }
        }
    }
    for (m, extra) in measures.iter_mut().zip(ends) {
        m.elems.extend(extra);
    }
}

/// Creates "Part n" instruments when the file has no instrument blocks.
fn fixup_instruments(instruments: &mut Vec<Instrument>, count: i32) {
    if instruments.is_empty() {
        for i in 0..count.max(0) {
            instruments.push(Instrument {
                name: format!("Part {}", i + 1),
                ..Instrument::default()
            });
        }
    }
}

fn count_staves(instruments: &mut [Instrument], staves: &[LineStaff]) {
    for (i, instrument) in instruments.iter_mut().enumerate() {
        instrument.staves = staves.iter().filter(|s| s.instrument_index() == i).count() as i32;
    }
}

fn propagate_staff_visibility(instruments: &mut [Instrument], staves: &[LineStaff]) {
    for (i, instrument) in instruments.iter_mut().enumerate() {
        if let Some(s) = staves.iter().find(|s| s.instrument_index() == i) {
            instrument.show_staff = s.show_staff;
        }
    }
}

/// Encore 5.0.2 can omit the TK block headers while still writing names at
/// a fixed position. Recovers the missing names from there.
fn recover_instrument_names(r: &mut Reader, instruments: &mut [Instrument]) {
    const NAME_BASE: i64 = 202;
    const NAME_STEP: i64 = 2158;
    let size = r.len() as i64;
    for (n, instrument) in instruments.iter_mut().enumerate() {
        if !instrument.name.is_empty() {
            continue;
        }
        let off = NAME_BASE + n as i64 * NAME_STEP;
        if off + 2 >= size || !r.seek(off) {
            break;
        }
        let (b0, b1) = (r.u8(), r.u8());
        if !(0x20..0x7F).contains(&b0) || b1 != 0 {
            continue;
        }
        r.seek(off);
        let mut units = Vec::new();
        while !r.at_end() {
            let unit = r.u16();
            if unit == 0 {
                break;
            }
            units.push(unit);
        }
        instrument.name = String::from_utf16_lossy(&units);
    }
}

/// Reads the General MIDI program of each instrument from a fixed table.
fn read_midi_programs(r: &mut Reader, instruments: &mut [Instrument]) {
    const PRG_BASE: i64 = 2278;
    const PRG_STEP: i64 = 2158;
    let size = r.len() as i64;
    for (n, instrument) in instruments.iter_mut().enumerate() {
        let off = PRG_BASE + n as i64 * PRG_STEP;
        if off >= size || !r.seek(off) {
            break;
        }
        let prg = r.u8();
        if (1..=128).contains(&prg) {
            instrument.midi_program = i32::from(prg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 194-byte "SCOW" header in the Encore 5 layout.
    fn header(instruments: i8, staves_per_system: i8, measures: i16) -> Vec<u8> {
        let mut h = vec![0u8; 0xC2];
        h[..4].copy_from_slice(b"SCOW");
        h[4] = 0xC4;
        h[0x28..0x2A].copy_from_slice(&0x0420u16.to_le_bytes());
        h[0x2E..0x30].copy_from_slice(&1i16.to_le_bytes()); // lines
        h[0x30..0x32].copy_from_slice(&1i16.to_le_bytes()); // pages
        h[0x32] = instruments as u8;
        h[0x33] = staves_per_system as u8;
        h[0x34..0x36].copy_from_slice(&measures.to_le_bytes());
        h
    }

    /// A block: magic, 32-bit size, then `body`.
    fn block(magic: &[u8; 4], size: u32, body: &[u8]) -> Vec<u8> {
        let mut b = magic.to_vec();
        b.extend_from_slice(&size.to_le_bytes());
        b.extend_from_slice(body);
        b
    }

    #[test]
    fn reads_the_header_fields() {
        let file = parse(&header(2, 3, 17));
        assert_eq!(file.header.magic, "SCOW");
        assert_eq!(file.header.format_magic, 0xC4);
        assert_eq!(file.header.version, 0x0420);
        assert_eq!(file.header.instrument_count, 2);
        assert_eq!(file.header.staff_per_system, 3);
        assert_eq!(file.header.measure_count, 17);
        assert!(!file.header.is_old_format());
    }

    #[test]
    fn a_file_with_another_magic_has_an_empty_header() {
        let file = parse(b"RIFFxxxxxxxxxxxx");
        assert_eq!(file.header.magic, "");
        assert!(file.measures.is_empty());
    }

    #[test]
    fn instruments_without_blocks_are_named_part_n() {
        let file = parse(&header(2, 1, 0));
        let names: Vec<_> = file.instruments.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Part 1", "Part 2"]);
    }

    #[test]
    fn reads_a_one_byte_instrument_name_and_skips_garbage_before_blocks() {
        let mut data = header(1, 1, 0);
        data.extend_from_slice(&[0x55, 0x66, 0x77]); // garbage between blocks
        let mut body = b"Flute\0".to_vec();
        body.resize(100 - 8, 0);
        data.extend(block(b"TK00", 100, &body));
        let file = parse(&data);
        assert_eq!(file.instruments.len(), 1);
        assert_eq!(file.instruments[0].name, "Flute");
        assert_eq!(file.instruments[0].offset, 100);
    }

    #[test]
    fn reads_a_measure_with_one_note_and_computes_its_duration() {
        let mut body = vec![0u8; 0x36 + 28 + 2];
        // `body` starts right after the 8-byte magic + size, i.e. at the
        // position the reader calls `start`.
        body[0..2].copy_from_slice(&120u16.to_le_bytes()); // bpm
        body[4..6].copy_from_slice(&240u16.to_le_bytes()); // beat ticks
        body[6..8].copy_from_slice(&960u16.to_le_bytes()); // measure ticks
        body[8] = 4; // time signature 4/4
        body[9] = 4;
        let elems = 0x36;
        // one note at tick 0, voice 0, size 28, then the 0xFFFF terminator
        body[elems..elems + 2].copy_from_slice(&0u16.to_le_bytes());
        body[elems + 2] = 0x90; // type 9 = note, voice 0
        body[elems + 3] = 28; // size
        body[elems + 4] = 1; // staff
        body[elems + 5] = 3; // face value
        let end = elems + 28;
        body[end..end + 2].copy_from_slice(&0xFFFFu16.to_le_bytes());
        let mut data = header(1, 1, 1);
        data.extend(block(b"MEAS", (body.len() - 0x36) as u32 + 2, &body));
        let file = parse(&data);
        assert_eq!(file.measures.len(), 1);
        let m = &file.measures[0];
        assert_eq!((m.time_sig_num, m.time_sig_den, m.dur_ticks), (4, 4, 960));
        assert_eq!(m.elems.len(), 1);
        assert_eq!(m.elems[0].data.kind(), ElemKind::Note);
        assert_eq!(m.elems[0].real_duration, 960);
    }

    #[test]
    fn a_file_without_an_encore_header_is_not_a_score() {
        assert_eq!(check(&parse(b"")), Err(Unreadable::NotEncore));
        assert_eq!(
            check(&parse(b"just some text, not a score")),
            Err(Unreadable::NotEncore)
        );
        assert_eq!(check(&parse(&[0x5A; 3000])), Err(Unreadable::NotEncore));
    }

    #[test]
    fn the_older_encrypted_containers_are_named() {
        for magic in ["ZBOT", "ZBOP", "ZBO6"] {
            let mut data = magic.as_bytes().to_vec();
            data.extend_from_slice(&[0u8; 400]);
            assert_eq!(check(&parse(&data)), Err(Unreadable::Encrypted(magic.to_string())));
        }
    }

    #[test]
    fn an_encore_file_without_measures_has_nothing_to_convert() {
        assert_eq!(check(&parse(&header(1, 1, 0))), Err(Unreadable::NoMeasures));
    }

    #[test]
    fn a_file_with_a_measure_is_a_score() {
        let mut data = header(1, 1, 1);
        data.extend(block(b"MEAS", 2, &empty_measure_body()));
        assert_eq!(check(&parse(&data)), Ok(()));
    }

    /// The body of a measure with no element: the end marker at the first element.
    fn empty_measure_body() -> Vec<u8> {
        let mut body = vec![0u8; 0x36 + 2];
        body[6..8].copy_from_slice(&960u16.to_le_bytes());
        body[8] = 4;
        body[9] = 4;
        body[0x36..0x38].copy_from_slice(&0xFFFFu16.to_le_bytes());
        body
    }
}
