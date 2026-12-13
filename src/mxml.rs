// Port of Enc2MusicXML, copyright (C) 2018 Leon Vinken, which builds on enc2ly by
// Felipe E. F. de Castro. GNU General Public License, version 3 or (at your option)
// any later version.

//! MusicXML element writers: one function per kind of element, on top of
//! [`XmlWriter`]. Port of `mxmlwriter.cpp`.

use crate::model::GraceType;
use crate::xml::XmlWriter;

/// State of a note inside a tuplet bracket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TupletState {
    None,
    Start,
    Stop,
    /// Stop the previous group and start a new one.
    StopStart,
}

/// Start or stop of a tie or slur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartStop {
    Start,
    Stop,
}

impl StartStop {
    fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
        }
    }
}

/// Kind of wedge (hairpin) element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WedgeType {
    Crescendo,
    Diminuendo,
    Stop,
}

/// DOCTYPE line of a MusicXML 3.1 partwise document.
pub const DOCTYPE: &str = "<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 3.1 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">";

/// Writes a `<backup>`: the time goes back by `duration` ticks, to write another
/// voice over the same measure.
pub fn backup(w: &mut XmlWriter, duration: i32) {
    if duration > 0 {
        w.start("backup");
        w.int_element("duration", i64::from(duration));
        w.end();
    }
}

/// Writes the left barline of a measure.
pub fn barline_left(w: &mut XmlWriter, repeat_start: bool, ending_start: bool, dbl_left: bool, ending_number: &str) {
    if !(repeat_start || ending_start || dbl_left) {
        return;
    }
    w.start("barline");
    w.attr("location", "left");
    if repeat_start {
        w.text_element("bar-style", "heavy-light");
        w.start("repeat");
        w.attr("direction", "forward");
        w.end();
    }
    if dbl_left {
        w.text_element("bar-style", "light-light");
    }
    if ending_start {
        w.start("ending");
        w.attr("number", ending_number);
        w.attr("type", "start");
        w.end();
    }
    w.end();
}

/// Writes the right barline of a measure.
pub fn barline_right(
    w: &mut XmlWriter,
    repeat_end: bool,
    ending_stop: bool,
    barline_end: bool,
    barline_dbl: bool,
    repeat_alternative: i32,
) {
    if !(repeat_end || ending_stop || barline_end || barline_dbl) {
        return;
    }
    w.start("barline");
    w.attr("location", "right");
    if repeat_end || barline_end {
        w.text_element("bar-style", "light-heavy");
    }
    if barline_dbl {
        w.text_element("bar-style", "light-light");
    }
    if ending_stop {
        let kind = if repeat_alternative == 1 { "stop" } else { "discontinue" };
        w.start("ending");
        w.attr("number", &repeat_alternative.to_string());
        w.attr("type", kind);
        w.end();
    }
    if repeat_end || repeat_alternative == 1 {
        w.start("repeat");
        w.attr("direction", "backward");
        w.end();
    }
    w.end();
}

/// Writes a clef. `number` is the 0-based staff number, or -1 for a
/// single-staff part.
pub fn clef(w: &mut XmlWriter, number: i32, sign: &str, line: i32, oct_change: i32) {
    w.start("clef");
    if number >= 0 {
        w.attr("number", &(number + 1).to_string());
    }
    w.text_element("sign", sign);
    w.int_element("line", i64::from(line));
    if oct_change != 0 {
        w.int_element("clef-octave-change", i64::from(oct_change));
    }
    w.end();
}

/// Writes `count` `<dot/>` elements.
pub fn dots(w: &mut XmlWriter, count: i32) {
    for _ in 0..count {
        w.empty("dot");
    }
}

fn duration_to_type(d: i32) -> Option<&'static str> {
    Some(match d {
        960 => "whole",
        720 | 480 => "half",
        360 | 240 => "quarter",
        180 | 120 => "eighth",
        90 | 60 => "16th",
        45 | 30 => "32nd",
        15 => "64th",
        7 => "128th",
        _ => return None,
    })
}

/// Standard note durations, longest first. Triplets need a tuplet context
/// and are left out.
const STANDARD_DURATIONS: [i32; 12] = [720, 480, 360, 240, 180, 120, 90, 60, 45, 30, 15, 7];

/// Writes a rest that fills a gap in a voice. A `<forward>` would not count
/// toward the voice duration in MuseScore.
pub fn gap_rest(w: &mut XmlWriter, duration: i32, voice: i32, staff: i32) {
    if duration <= 0 {
        return;
    }
    let Some(kind) = duration_to_type(duration) else {
        // Split into the largest standard rest that fits, then the remainder.
        if let Some(&d) = STANDARD_DURATIONS.iter().find(|&&d| d <= duration) {
            gap_rest(w, d, voice, staff);
            gap_rest(w, duration - d, voice, staff);
        }
        // Below a 128th note: too small to write.
        return;
    };
    w.start("note");
    w.empty("rest");
    w.int_element("duration", i64::from(duration));
    w.text_element("type", kind);
    if matches!(duration, 720 | 360 | 180 | 90 | 45) {
        w.empty("dot");
    }
    w.int_element("voice", i64::from(voice + 1));
    if staff > 0 {
        w.int_element("staff", i64::from(staff));
    }
    w.end();
}

/// Writes a fermata.
pub fn fermata(w: &mut XmlWriter) {
    w.start("notations");
    w.empty("fermata");
    w.end();
}

/// Writes the `<grace>` marker of a grace note.
pub fn grace(w: &mut XmlWriter, kind: GraceType) {
    match kind {
        GraceType::Acciaccatura => {
            w.start("grace");
            w.attr("slash", "yes");
            w.end();
        }
        GraceType::Appoggiatura => w.empty("grace"),
        GraceType::Normal => {}
    }
}

/// Writes the `<identification>` block.
pub fn identification(w: &mut XmlWriter, author: &str, lyricist: &str, rights: &str, software: &str) {
    w.start("identification");
    if !author.is_empty() {
        w.start("creator");
        w.attr("type", "composer");
        w.characters(author);
        w.end();
    }
    if !lyricist.is_empty() {
        w.start("creator");
        w.attr("type", "lyricist");
        w.characters(lyricist);
        w.end();
    }
    if !rights.is_empty() {
        w.text_element("rights", rights);
    }
    w.start("encoding");
    w.text_element("software", software);
    w.end();
    w.end();
}

/// Writes a key signature.
pub fn key(w: &mut XmlWriter, fifths: i32) {
    w.start("key");
    w.int_element("fifths", i64::from(fifths));
    w.end();
}

/// Writes a metronome mark.
pub fn metronome(w: &mut XmlWriter, beat_unit: &str, beat_unit_dots: i32, per_minute: i32) {
    w.start("direction");
    w.attr("placement", "above");
    w.start("direction-type");
    w.start("metronome");
    w.text_element("beat-unit", beat_unit);
    for _ in 0..beat_unit_dots {
        w.empty("beat-unit-dot");
    }
    w.int_element("per-minute", i64::from(per_minute));
    w.end();
    w.end();
    w.end();
}

/// Writes a coda or segno sign at the left of a measure.
pub fn repeat_left(w: &mut XmlWriter, coda: bool, segno: bool) {
    if coda || segno {
        w.start("direction");
        w.attr("placement", "above");
        w.start("direction-type");
        w.empty(if coda { "coda" } else { "segno" });
        w.end();
        w.end();
    }
}

/// Writes a jump text (D.C., D.S., Fine...) at the right of a measure.
pub fn repeat_right(w: &mut XmlWriter, words: &str) {
    if !words.is_empty() {
        w.start("direction");
        w.attr("placement", "above");
        w.start("direction-type");
        w.text_element("words", words);
        w.end();
        w.end();
    }
}

/// Writes a `<score-part>`.
pub fn score_part(w: &mut XmlWriter, n: i32, name: &str, midi_program: i32) {
    w.start("score-part");
    w.attr("id", &format!("P{n}"));
    w.text_element("part-name", name);
    if midi_program > 0 {
        w.start("score-instrument");
        w.attr("id", &format!("P{n}-I1"));
        w.text_element("instrument-name", name);
        w.end();
        w.start("midi-instrument");
        w.attr("id", &format!("P{n}-I1"));
        w.int_element("midi-channel", i64::from(n));
        w.int_element("midi-program", i64::from(midi_program));
        w.end();
    }
    w.end();
}

/// Writes the staff number of a note (multi-staff parts only).
pub fn staff(w: &mut XmlWriter, nstaves: i32, staff: i32) {
    if nstaves > 1 {
        w.int_element("staff", i64::from(staff));
    }
}

/// Writes the number of staves of a part (multi-staff parts only).
pub fn staves(w: &mut XmlWriter, nstaves: i32) {
    if nstaves > 1 {
        w.int_element("staves", i64::from(nstaves));
    }
}

/// Writes a pitch.
pub fn pitch(w: &mut XmlWriter, step: char, alter: i32, octave: i32) {
    w.start("pitch");
    w.text_element("step", &step.to_string());
    if alter != 0 {
        w.int_element("alter", i64::from(alter));
    }
    w.int_element("octave", i64::from(octave));
    w.end();
}

/// Writes the start or stop of slur number 1.
pub fn slur(w: &mut XmlWriter, kind: StartStop) {
    w.start("notations");
    w.start("slur");
    w.attr("type", kind.name());
    w.attr("number", "1");
    w.end();
    w.end();
}

/// Writes a `<tie>`.
pub fn tie(w: &mut XmlWriter, kind: StartStop) {
    w.start("tie");
    w.attr("type", kind.name());
    w.end();
}

/// Writes a `<tied>` notation.
pub fn tied(w: &mut XmlWriter, kind: StartStop) {
    w.start("notations");
    w.start("tied");
    w.attr("type", kind.name());
    w.end();
    w.end();
}

/// Writes a time signature.
pub fn time(w: &mut XmlWriter, beats: u32, beat_type: u32) {
    w.start("time");
    w.int_element("beats", i64::from(beats));
    w.int_element("beat-type", i64::from(beat_type));
    w.end();
}

/// Writes `<time-modification>` for a real tuplet (such as 3:2).
pub fn time_modification(w: &mut XmlWriter, actual: i32, normal: i32) {
    if actual > 1 && normal > 0 && actual != normal {
        w.start("time-modification");
        w.int_element("actual-notes", i64::from(actual));
        w.int_element("normal-notes", i64::from(normal));
        w.end();
    }
}

fn tuplet_mark(w: &mut XmlWriter, kind: &str) {
    w.start("tuplet");
    w.attr("type", kind);
    w.end();
}

/// Writes the tuplet bracket start and/or stop of a note.
pub fn tuplet(w: &mut XmlWriter, state: TupletState) {
    if state == TupletState::None {
        return;
    }
    w.start("notations");
    match state {
        TupletState::Stop => tuplet_mark(w, "stop"),
        TupletState::Start => tuplet_mark(w, "start"),
        TupletState::StopStart => {
            tuplet_mark(w, "stop");
            tuplet_mark(w, "start");
        }
        TupletState::None => {}
    }
    w.end();
}

/// Writes the voice number, only in parts that have several voices.
pub fn voice(w: &mut XmlWriter, has_multiple_voices: bool, voice: i32) {
    if has_multiple_voices {
        w.int_element("voice", i64::from(voice));
    }
}

/// Writes a wedge (hairpin) start or stop, number 1.
pub fn wedge(w: &mut XmlWriter, kind: WedgeType) {
    let name = match kind {
        WedgeType::Crescendo => "crescendo",
        WedgeType::Diminuendo => "diminuendo",
        WedgeType::Stop => "stop",
    };
    w.start("direction");
    w.start("direction-type");
    w.start("wedge");
    w.attr("type", name);
    w.attr("number", "1");
    w.end();
    w.end();
    w.end();
}

/// Writes a text direction.
pub fn words(w: &mut XmlWriter, text: &str) {
    w.start("direction");
    w.start("direction-type");
    w.text_element("words", text);
    w.end();
    w.end();
}

/// Writes the `<work>` block.
pub fn work(w: &mut XmlWriter, title: &str, subtitle: &str) {
    w.start("work");
    if !subtitle.is_empty() {
        w.text_element("work-number", subtitle);
    }
    w.text_element("work-title", title);
    w.end();
}
