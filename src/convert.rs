// Port of Enc2MusicXML, copyright (C) 2018 Leon Vinken, which builds on enc2ly by
// Felipe E. F. de Castro. GNU General Public License, version 3 or (at your option)
// any later version.

//! Converts a parsed Encore file to MusicXML.
//!
//! Port of `mxmlconverter.cpp`, kept behaviour-compatible with the original
//! Enc2MusicXML so the two outputs can be compared byte for byte.

use std::collections::BTreeSet;

use crate::connector::{CHORD_CLUSTER_THRESHOLD, ElemId, NoteConnector};
use crate::duration::*;
use crate::model::*;
use crate::mxml::{self, StartStop, TupletState, WedgeType};
use crate::tuplet::TupletHandler;
use crate::xml::XmlWriter;

/// Converts `ef` to a MusicXML document and lists the places where the
/// result would not add up for MuseScore.
pub fn to_musicxml(ef: &EncFile, options: &Options) -> Conversion {
    let mut c = Converter::new(ef, options);
    c.convert();
    Conversion {
        xml: c.w.finish(),
        issues: c.issues,
    }
}

/// Settings of a conversion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Written in the `<encoding>` element.
    pub software: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            software: "REncore".to_string(),
        }
    }
}

/// A place where the written MusicXML does not add up, which MuseScore
/// rejects as an "incomplete measure".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// 1-based measure number.
    pub measure: usize,
    /// 0-based staff index.
    pub staff: usize,
    pub message: String,
}

/// The result of a conversion.
#[derive(Debug, Clone)]
pub struct Conversion {
    pub xml: String,
    pub issues: Vec<Issue>,
}

/// Live-recorded chords have notes at ticks 0, 1, 2... Notes within this
/// window of the chord root belong to the chord.
const CHORD_MIDI_THRESHOLD: i32 = 2 * CHORD_CLUSTER_THRESHOLD;

fn is_chord_of(root_tick: i32, note_tick: u16) -> bool {
    if root_tick < 0 {
        return false;
    }
    let delta = i32::from(note_tick) - root_tick;
    (0..CHORD_MIDI_THRESHOLD).contains(&delta)
}

// ---------------------------------------------------------------------
// pitch, clef, key
// ---------------------------------------------------------------------

const ALTER_TAB: [i32; 12] = [0, 1, 0, 1, 0, 0, 1, 0, 1, 0, 1, 0];
const NOTE_TAB: [char; 12] = ['C', 'C', 'D', 'D', 'E', 'F', 'F', 'G', 'G', 'A', 'A', 'B'];

/// Pitch spelling from a MIDI pitch, the accidental glyph (0 none, 2 flat)
/// and the key. Simple: a repeated accidental in a measure is not tracked.
fn midi_pitch_to_xml(pitch: u8, accidental: u8, fifths: i32) -> (char, i32, i32) {
    let p = i32::from(pitch);
    let flat = accidental == 2;
    if flat || (ALTER_TAB[(p % 12) as usize] != 0 && accidental == 0 && fifths < 0) {
        (NOTE_TAB[((p + 1) % 12) as usize], -1, (p + 1) / 12 - 1)
    } else {
        (NOTE_TAB[(p % 12) as usize], ALTER_TAB[(p % 12) as usize], p / 12 - 1)
    }
}

/// Clef sign, line and octave change.
fn clef_to_xml(clef: i8) -> Option<(&'static str, i32, i32)> {
    Some(match clef {
        0 => ("G", 2, 0),
        1 => ("F", 4, 0),
        2 => ("C", 3, 0),
        3 => ("C", 4, 0),
        4 => ("G", 2, 1),
        5 => ("G", 2, -1),
        6 => ("F", 4, -1),
        7 => ("percussion", 2, 0),
        8 => ("TAB", 5, 0),
        _ => return None,
    })
}

/// Encore key index to MusicXML fifths.
fn key_to_fifths(key: u8) -> i32 {
    const V: [i32; 15] = [0, -1, -2, -3, -4, -5, -6, -7, 1, 2, 3, 4, 5, 6, 7];
    V.get(usize::from(key)).copied().unwrap_or(0)
}

fn repeat_to_words(code: u8) -> &'static str {
    match code {
        0x84 => "D.S.",
        0x80 => "D.C. al Coda",
        0x82 => "D.C. al Fine",
        0x81 => "D.S. al Coda",
        0x83 => "D.S. al Fine",
        0x87 => "D.C.",
        0x86 => "Fine",
        _ => "",
    }
}

fn repeat_alternative_to_ending_number(alt: u8) -> String {
    (1..=4)
        .filter(|i| alt & (1 << (i - 1)) != 0)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn multi_line(items: &[String]) -> String {
    let mut res = String::new();
    if let Some(first) = items.first() {
        res.push_str(first);
        for s in &items[1..] {
            if !s.is_empty() {
                res.push('\n');
                res.push_str(s);
            }
        }
    }
    res
}

// ---------------------------------------------------------------------
// the converter
// ---------------------------------------------------------------------

struct Converter<'a> {
    ef: &'a EncFile,
    nc: NoteConnector<'a>,
    w: XmlWriter,
    software: &'a str,
    issues: Vec<Issue>,
    /// Half ticks written so far in the current voice and measure.
    voice_half_ticks: i32,
    voices_per_part: Vec<usize>,
    current_fifths: i32,
}

fn note_of(e: &MeasureElem) -> Option<&Note> {
    match &e.data {
        ElemData::Note(n) => Some(n),
        _ => None,
    }
}

/// What was written for a note or a rest, to check against its duration.
#[derive(Clone, Copy)]
struct Written<'t> {
    type_name: &'t str,
    dots: i32,
    ratio: (i32, i32),
    duration: i32,
}

impl<'a> Converter<'a> {
    fn new(ef: &'a EncFile, options: &'a Options) -> Self {
        let voices_per_part = (0..ef.instruments.len())
            .map(|i| {
                let voices: BTreeSet<u8> = ef
                    .measures
                    .iter()
                    .flat_map(|m| &m.elems)
                    .filter(|e| usize::from(e.staff_idx) == i)
                    .map(|e| e.voice)
                    .collect();
                voices.len()
            })
            .collect();
        Self {
            ef,
            nc: NoteConnector::new(ef),
            w: XmlWriter::new(),
            software: &options.software,
            issues: Vec::new(),
            voice_half_ticks: 0,
            voices_per_part,
            current_fifths: 0,
        }
    }

    fn convert(&mut self) {
        self.w.begin(mxml::DOCTYPE);
        self.w.start("score-partwise");
        let title = &self.ef.title;
        mxml::work(&mut self.w, &title.title, &multi_line(&title.subtitle));
        mxml::identification(
            &mut self.w,
            &multi_line(&title.author),
            &multi_line(&title.instruction),
            &multi_line(&title.copyright),
            self.software,
        );
        self.part_list();
        self.parts();
        self.w.end();
    }

    fn has_multiple_voices(&self, part: usize) -> bool {
        self.voices_per_part.get(part).is_some_and(|&n| n > 1)
    }

    fn nstaves(&self, part: usize) -> i32 {
        self.ef.instruments.get(part).map_or(1, |i| i.staves)
    }

    fn is_tablature(&self, part: usize) -> bool {
        self.ef
            .lines
            .first()
            .and_then(|l| l.staves.get(part))
            .is_some_and(|s| s.staff_type == StaffType::Tab || s.clef == 8)
    }

    fn is_hidden(&self, part: usize) -> bool {
        self.ef.instruments.get(part).is_some_and(|i| !i.show_staff)
    }

    fn visible_parts(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.ef.instruments.len()).filter(|&i| !self.is_tablature(i) && !self.is_hidden(i))
    }

    fn part_list(&mut self) {
        self.w.start("part-list");
        let parts: Vec<usize> = self.visible_parts().collect();
        for (n, &i) in parts.iter().enumerate() {
            let instr = &self.ef.instruments[i];
            mxml::score_part(&mut self.w, n as i32 + 1, &instr.name, instr.midi_program);
        }
        self.w.end();
    }

    fn parts(&mut self) {
        let parts: Vec<usize> = self.visible_parts().collect();
        for (n, &i) in parts.iter().enumerate() {
            self.w.start("part");
            self.w.attr("id", &format!("P{}", n + 1));
            for m in 0..self.ef.measures.len() {
                self.measure(i, m);
            }
            self.w.end();
        }
    }

    fn attributes(&mut self, part: usize) {
        self.w.start("attributes");
        self.w.int_element("divisions", 240);
        self.key();
        if let Some(m) = self.ef.measures.first() {
            mxml::time(&mut self.w, u32::from(m.time_sig_num), u32::from(m.time_sig_den));
        }
        let nstaves = self.nstaves(part);
        mxml::staves(&mut self.w, nstaves);
        self.clefs(part);
        self.w.end();
    }

    /// Key of the first staff of the first system.
    fn key(&mut self) {
        if self.ef.measures.is_empty() {
            return;
        }
        if let Some(staff) = self.ef.lines.first().and_then(|l| l.staves.first()) {
            self.current_fifths = key_to_fifths(staff.key);
            mxml::key(&mut self.w, self.current_fifths);
        }
    }

    /// Clefs of the first system (a later clef change is not written).
    fn clefs(&mut self, part: usize) {
        if self.ef.measures.is_empty() {
            return;
        }
        let Some(line) = self.ef.lines.first() else { return };
        let part_staves = self.nstaves(part);
        for i in 0..part_staves.max(0) as usize {
            let Some(staff) = line.staves.get(part + i) else { break };
            if let Some((sign, line_nr, oct)) = clef_to_xml(staff.clef) {
                mxml::clef(
                    &mut self.w,
                    if part_staves > 1 { i as i32 } else { -1 },
                    sign,
                    line_nr,
                    oct,
                );
            }
        }
    }

    fn barline_left(&mut self, part: usize, mi: usize) {
        let measures = &self.ef.measures;
        let m = &measures[mi];
        let alt = m.repeat_alternative;
        let ending_start = alt != 0 && (mi == 0 || measures[mi - 1].repeat_alternative != alt) && part == 0;
        mxml::barline_left(
            &mut self.w,
            m.bar_type_start == 2,
            ending_start,
            m.bar_type_start == 3,
            &repeat_alternative_to_ending_number(alt),
        );
    }

    fn barline_right(&mut self, part: usize, mi: usize) {
        let measures = &self.ef.measures;
        let m = &measures[mi];
        let alt = m.repeat_alternative;
        let ending_stop =
            alt != 0 && (mi == measures.len() - 1 || measures[mi + 1].repeat_alternative != alt) && part == 0;
        mxml::barline_right(
            &mut self.w,
            m.bar_type_end == 4,
            ending_stop,
            m.bar_type_end == 5,
            m.bar_type_end == 6,
            i32::from(alt),
        );
    }

    fn measure(&mut self, part: usize, mi: usize) {
        let ef = self.ef;
        let m = &ef.measures[mi];
        self.w.start("measure");
        self.w.attr("number", &(mi + 1).to_string());

        let key_change = m.elems.iter().find_map(|e| match e.data {
            ElemData::KeyChange { tipo } => Some(tipo),
            _ => None,
        });
        let voices: BTreeSet<u8> = m
            .elems
            .iter()
            .filter(|e| usize::from(e.staff_idx) == part)
            .map(|e| e.voice)
            .collect();

        self.barline_left(part, mi);

        let time_changed = mi > 0 && {
            let prev = &ef.measures[mi - 1];
            m.time_sig_num != prev.time_sig_num || m.time_sig_den != prev.time_sig_den
        };
        if mi == 0 {
            self.attributes(part);
        } else if key_change.is_some() || time_changed {
            self.w.start("attributes");
            if let Some(tipo) = key_change {
                self.current_fifths = key_to_fifths(tipo);
                mxml::key(&mut self.w, self.current_fifths);
            }
            if time_changed {
                mxml::time(&mut self.w, u32::from(m.time_sig_num), u32::from(m.time_sig_den));
            }
            self.w.end();
        }

        if part == 0 {
            let code = m.repeat();
            mxml::repeat_left(&mut self.w, code == 0x85 || code == 0x89, code == 0x88);
        }

        // All voices start at tick 0 with no gaps: the stored ticks jitter.
        let measure_dur = theoretical_dur_ticks(m);
        // Senders of filtered MIDI-artifact ties, so their receivers go too.
        let mut filtered_tie_senders: BTreeSet<(usize, u8, u8)> = BTreeSet::new();
        let mut tick = 0;
        for &v in &voices {
            self.voice_half_ticks = 0;
            let mut th = TupletHandler::default();
            if tick > 0 {
                mxml::backup(&mut self.w, tick);
                tick = 0;
            }
            let voice_elems = self.collect_voice_elems(part, mi, v, measure_dur, &mut tick, &mut filtered_tie_senders);
            tick = 0;
            self.write_voice_elems(part, mi, &voice_elems, measure_dur, &mut th, &mut tick);

            // Fill the gap to the end of the measure with a rest.
            if tick < measure_dur {
                let staff = i32::from(self.nstaves(part) > 1);
                mxml::gap_rest(&mut self.w, measure_dur - tick, i32::from(v), staff);
                self.voice_half_ticks += 2 * (measure_dur - tick);
                tick = measure_dur;
            }
            if self.voice_half_ticks != 2 * measure_dur {
                self.issues.push(Issue {
                    measure: mi + 1,
                    staff: part,
                    message: format!(
                        "voice {} adds up to {} ticks as written, the measure has {measure_dur}",
                        v + 1,
                        f64::from(self.voice_half_ticks) / 2.0
                    ),
                });
            }
        }

        if part == 0 {
            mxml::repeat_right(&mut self.w, repeat_to_words(m.repeat()));
        }
        self.barline_right(part, mi);
        self.w.end();
    }

    /// First pass over a voice: the elements to write, after dropping
    /// garbage, overflow and MIDI artifacts.
    fn collect_voice_elems(
        &self,
        part: usize,
        mi: usize,
        voice: u8,
        measure_dur: i32,
        tick: &mut i32,
        filtered_tie_senders: &mut BTreeSet<(usize, u8, u8)>,
    ) -> Vec<usize> {
        let m = &self.ef.measures[mi];
        let mut out = Vec::new();
        let mut chord_root_tick = -999;
        for (ei, e) in m.elems.iter().enumerate() {
            if usize::from(e.staff_idx) != part || e.voice != voice || i32::from(e.tick) > measure_dur {
                continue;
            }
            match &e.data {
                ElemData::Note(note) => {
                    let is_chord = is_chord_of(chord_root_tick, e.tick);
                    if !is_chord {
                        let note_dur = duration_note(e, note);
                        if *tick >= measure_dur || *tick + note_dur > measure_dur {
                            continue;
                        }
                        chord_root_tick = i32::from(e.tick);
                    }
                    let real = i32::from(e.real_duration);
                    if real > 0 && real < 15 {
                        if face_value_to_duration(note.face_value & 0x0F) <= 15 {
                            // 64th and 128th notes: keep a tie start or a chord note.
                            if !self.nc.tie_start((mi, ei)) && !is_chord {
                                if note.grace1 & 0x0F == 1 {
                                    filtered_tie_senders.insert((part, voice, note.semitone_pitch));
                                }
                                continue;
                            }
                        } else if real > CHORD_CLUSTER_THRESHOLD {
                            continue;
                        }
                    }
                    // A tie receiver whose sender was filtered goes too.
                    if note.grace1 & 0x0F == 2 && filtered_tie_senders.remove(&(part, voice, note.semitone_pitch)) {
                        continue;
                    }
                    out.push(ei);
                    if !is_chord {
                        *tick += duration_note(e, note);
                    }
                }
                ElemData::Rest(rest) => {
                    let dur = duration_rest(e, rest);
                    if dur <= 0 || *tick + dur > measure_dur {
                        continue;
                    }
                    chord_root_tick = i32::from(e.tick);
                    out.push(ei);
                    *tick += dur;
                }
                _ => {}
            }
        }
        out
    }

    /// Second pass over a voice: writes the notes and rests.
    fn write_voice_elems(
        &mut self,
        part: usize,
        mi: usize,
        voice_elems: &[usize],
        measure_dur: i32,
        th: &mut TupletHandler,
        tick: &mut i32,
    ) {
        let ef = self.ef;
        let m = &ef.measures[mi];
        let mut chord_root_tick = -999;
        let mut last_root_dur = 0;
        for (i, &ei) in voice_elems.iter().enumerate() {
            let e = &m.elems[ei];
            let (next_is_tuplet, is_last) = self.look_ahead(m, voice_elems, i);
            let duration;
            match &e.data {
                ElemData::Note(note) => {
                    let saved_root = chord_root_tick;
                    let is_chord = is_chord_of(chord_root_tick, e.tick);
                    if !is_chord {
                        chord_root_tick = i32::from(e.tick);
                        // Skip a root whose duration would pass the measure end.
                        if *tick + duration_note(e, note) > measure_dur {
                            chord_root_tick = saved_root;
                            continue;
                        }
                    }
                    let id = (mi, ei);
                    if let Some((_, dir)) = self.nc.direction(id) {
                        if dir.tipo == ornament_type::STAFF_TEXT && usize::from(dir.tind) < ef.text.texts.len() {
                            mxml::words(&mut self.w, &ef.text.texts[usize::from(dir.tind)]);
                        } else if dir.tipo == ornament_type::TEMPO {
                            mxml::metronome(
                                &mut self.w,
                                face_value_to_xml((dir.noto & 0x0F) + 1),
                                i32::from(dir.noto & 0x80 != 0),
                                i32::from(dir.tempo),
                            );
                        }
                    }
                    if let Some(wedge) = self.nc.wedge_start(id) {
                        let kind = if wedge.speguleco & 1 != 0 {
                            WedgeType::Diminuendo
                        } else {
                            WedgeType::Crescendo
                        };
                        mxml::wedge(&mut self.w, kind);
                    }
                    let force_close = th.needs_close() && (!next_is_tuplet || is_last);
                    self.write_note(e, note, id, part, th, is_chord, force_close, last_root_dur);
                    duration = if is_chord { 0 } else { duration_note(e, note) };
                    if !is_chord {
                        last_root_dur = duration;
                    }
                    if self.nc.wedge_stop(id) {
                        mxml::wedge(&mut self.w, WedgeType::Stop);
                    }
                }
                ElemData::Rest(rest) => {
                    chord_root_tick = i32::from(e.tick);
                    let force_close = th.needs_close() && (!next_is_tuplet || is_last);
                    self.write_rest(e, rest, (mi, part), th, force_close);
                    duration = duration_rest(e, rest);
                }
                _ => continue,
            }
            *tick += duration;
        }
        if th.needs_close() {
            th.close();
        }
    }

    /// Looks at the next non-chord note or rest: is it part of a tuplet, and
    /// is the current element the last one of the voice?
    fn look_ahead(&self, m: &Measure, voice_elems: &[usize], i: usize) -> (bool, bool) {
        let cur = &m.elems[voice_elems[i]];
        let cur_is_note = note_of(cur).is_some();
        for &j in &voice_elems[i + 1..] {
            let next = &m.elems[j];
            match &next.data {
                ElemData::Note(n) => {
                    if cur_is_note && is_chord_of(i32::from(cur.tick), next.tick) {
                        continue;
                    }
                    let mut actual = i32::from(n.actual_notes());
                    if actual == 0 {
                        actual = detect_tuplet(duration_note(next, n)).0;
                    }
                    return (actual > 0, false);
                }
                ElemData::Rest(r) => {
                    let mut actual = i32::from(r.actual_notes());
                    if actual == 0 {
                        actual = detect_tuplet(duration_rest(next, r)).0;
                    }
                    return (actual > 0, false);
                }
                _ => {}
            }
        }
        (false, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn write_note(
        &mut self,
        e: &MeasureElem,
        note: &Note,
        id: ElemId,
        part: usize,
        th: &mut TupletHandler,
        chord: bool,
        force_close_tuplet: bool,
        chord_root_dur: i32,
    ) {
        // A chord note takes its root's duration, so the importer's measure
        // total does not count it twice.
        let note_dur = if chord && chord_root_dur > 0 {
            chord_root_dur
        } else {
            duration_note(e, note)
        };
        let (step, alter, octave) = midi_pitch_to_xml(note.semitone_pitch, note.alteration_glyph, self.current_fifths);
        let type_name = note_type(note_dur, note.face_value);
        // Dots come from the written duration: the dot byte is unreliable.
        let dots = dots_for_type(note_dur, type_name);
        let (mut actual, mut normal) = (i32::from(note.actual_notes()), i32::from(note.normal_notes()));
        if actual == 0 && note_dur > 0 {
            (actual, normal) = detect_tuplet(note_dur);
        }
        if !is_grace(note) {
            let written = Written {
                type_name,
                dots,
                ratio: (actual, normal),
                duration: note_dur,
            };
            self.check_written(id.0, part, &written, !chord);
        }
        let w = &mut self.w;
        w.start("note");
        mxml::grace(w, note.grace_type());
        if chord {
            w.empty("chord");
        }
        mxml::pitch(w, step, alter, octave);
        if !is_grace(note) {
            w.int_element("duration", i64::from(note_dur));
        }
        let tie_start = self.nc.tie_start(id);
        let tie_stop = self.nc.tie_stop(id);
        if tie_stop {
            mxml::tie(w, StartStop::Stop);
        }
        if tie_start {
            mxml::tie(w, StartStop::Start);
        }
        mxml::voice(
            w,
            self.voices_per_part.get(part).is_some_and(|&n| n > 1),
            i32::from(e.voice) + 1,
        );
        w.text_element("type", type_name);
        mxml::dots(w, dots);
        mxml::time_modification(w, actual, normal);
        let nstaves = self.ef.instruments.get(part).map_or(1, |i| i.staves);
        mxml::staff(w, nstaves, if e.voice < 4 { 1 } else { 2 });
        // A chord note does not count for the tuplet state.
        let mut state = if chord {
            TupletState::None
        } else {
            th.new_note(actual, normal, note_dur)
        };
        if force_close_tuplet && !chord && state == TupletState::None && th.needs_close() {
            state = TupletState::Stop;
            th.close();
        }
        mxml::tuplet(w, state);

        if self.nc.slur_stop(id) {
            mxml::slur(w, StartStop::Stop);
        }
        if self.nc.slur_start(id) {
            mxml::slur(w, StartStop::Start);
        }
        if tie_stop {
            mxml::tied(w, StartStop::Stop);
        }
        if tie_start {
            mxml::tied(w, StartStop::Start);
        }
        if note.articulation_up == 0x20 {
            mxml::fermata(w);
        }
        w.end();
    }

    /// Records an issue when what is written (type, dots, tuplet) does not
    /// give the duration: MuseScore refuses such a measure.
    fn check_written(&mut self, measure: usize, staff: usize, w: &Written, counts: bool) {
        let Written {
            type_name,
            dots,
            ratio: (actual, normal),
            duration,
        } = *w;
        if counts {
            self.voice_half_ticks += written_half_ticks(type_name, dots, actual, normal);
        }
        let written = written_ticks(type_name, dots, actual, normal);
        // A 128th is 7 ticks but 7.5 as written: allow one tick.
        if (written - duration).abs() > 1 {
            self.issues.push(Issue {
                measure: measure + 1,
                staff,
                message: format!(
                    "a {type_name} with {dots} dot(s) and ratio {actual}:{normal} lasts {written} ticks, not {duration}"
                ),
            });
        }
    }

    fn write_rest(
        &mut self,
        e: &MeasureElem,
        rest: &Rest,
        (mi, part): (usize, usize),
        th: &mut TupletHandler,
        force_close_tuplet: bool,
    ) {
        let dur = duration_rest(e, rest);
        let nstaves = self.nstaves(part);
        let multiple = self.has_multiple_voices(part);
        let type_name = note_type(dur, rest.face_value);
        let dots = dots_for_type(dur, type_name);
        let (mut actual, mut normal) = (i32::from(rest.actual_notes()), i32::from(rest.normal_notes()));
        if actual == 0 {
            (actual, normal) = detect_tuplet(dur);
        }
        let written = Written {
            type_name,
            dots,
            ratio: (actual, normal),
            duration: dur,
        };
        self.check_written(mi, part, &written, true);
        let w = &mut self.w;
        w.start("note");
        w.empty("rest");
        w.int_element("duration", i64::from(dur));
        mxml::voice(w, multiple, i32::from(e.voice) + 1);
        w.text_element("type", type_name);
        mxml::dots(w, dots);
        mxml::time_modification(w, actual, normal);
        mxml::staff(w, nstaves, if e.voice < 4 { 1 } else { 2 });
        let mut state = th.new_note(actual, normal, dur);
        if force_close_tuplet && state == TupletState::None && th.needs_close() {
            state = TupletState::Stop;
            th.close();
        }
        mxml::tuplet(w, state);
        w.end();
    }
}
