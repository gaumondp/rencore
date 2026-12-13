// Port of Enc2MusicXML, copyright (C) 2018 Leon Vinken, which builds on enc2ly by
// Felipe E. F. de Castro. GNU General Public License, version 3 or (at your option)
// any later version.

//! How long a note or rest lasts, what type it is written as, and how many
//! dots it has.
//!
//! Encore does not store a length. A note has a face value (how it is
//! drawn), a position, and the sounding gap to the next note; the written
//! duration is rebuilt from these. 240 ticks make a quarter note.

use crate::model::{GraceType, Measure, MeasureElem, Note, Rest};

/// Ticks of the plain note values, from a whole note to a 64th.
pub(crate) const PLAIN_BASES: [i32; 7] = [960, 480, 240, 120, 60, 30, 15];

/// The values a tuplet bracket is built from: a quarter note and shorter.
pub(crate) fn bracket_values() -> &'static [i32] {
    &PLAIN_BASES[2..]
}

/// Ticks of a note value (1 = whole ... 8 = 128th).
pub(crate) fn face_value_to_duration(face_value: u8) -> i32 {
    match face_value {
        1 => 960,
        2 => 480,
        3 => 240,
        4 => 120,
        5 => 60,
        6 => 30,
        7 => 15,
        8 => 7,
        _ => 0,
    }
}

pub(crate) fn face_value_to_xml(face_value: u8) -> &'static str {
    match face_value {
        1 => "whole",
        2 => "half",
        3 => "quarter",
        4 => "eighth",
        5 => "16th",
        6 => "32nd",
        7 => "64th",
        8 => "128th",
        _ => "???",
    }
}

/// Note type that matches a written duration: plain, dotted, double or
/// triple dotted, triplet or quintuplet. A duration that matches none keeps
/// the type of its face value. Encore often writes a wrong last duration in a
/// measure, so the type is corrected instead of the duration (which would
/// overflow the measure).
pub(crate) fn note_type(duration: i32, face_value: u8) -> &'static str {
    match duration {
        960 | 768 | 640 => "whole",
        480 | 720 | 840 | 900 | 384 | 320 => "half",
        240 | 360 | 420 | 450 | 192 | 160 => "quarter",
        120 | 180 | 210 | 225 | 96 | 80 => "eighth",
        60 | 90 | 105 | 48 | 40 => "16th",
        30 | 45 | 24 | 20 => "32nd",
        15 | 12 | 10 => "64th",
        7 => "128th",
        _ => face_value_to_xml(face_value & 0x0F),
    }
}

/// Detects a triplet (3:2) or quintuplet (5:4) from the duration alone: it
/// is the duration of a plain value under that ratio. The face value is not
/// used because it is wrong for members of a tuplet. Returns
/// `(actual, normal)`, or `(0, 0)` when the duration is not a tuplet's.
pub(crate) fn detect_tuplet(duration: i32) -> (i32, i32) {
    if PLAIN_BASES.iter().any(|&b| duration == b * 2 / 3) {
        (3, 2)
    } else if PLAIN_BASES.iter().any(|&b| duration == b * 4 / 5) {
        (5, 4)
    } else {
        (0, 0)
    }
}

/// True for a duration that is a known MusicXML note length (plain,
/// dotted, double-dotted, triple-dotted or triplet).
fn is_standard_duration(d: i32) -> bool {
    matches!(
        d,
        960 | 480 | 240 | 120 | 60 | 30 | 15 | 7 // plain
            | 720 | 360 | 180 | 90 | 45 // dotted
            | 840 | 420 | 210 | 105 // double dotted
            | 900 | 450 | 225 // triple dotted
            | 640 | 320 | 160 | 80 | 40 | 20 // triplets
    )
}

pub(crate) fn is_grace(note: &Note) -> bool {
    note.grace_type() != GraceType::Normal
}

/// Written duration of a note.
pub(crate) fn duration_note(e: &MeasureElem, note: &Note) -> i32 {
    if is_grace(note) {
        return 0;
    }
    // A live-recorded file can have a tick difference much larger than the
    // written value, so only trust standard or tuplet durations.
    let real = i32::from(e.real_duration);
    if real > 0 && (is_standard_duration(real) || detect_tuplet(real).0 > 0) {
        return real;
    }
    let face = face_value_to_duration(note.face_value & 0x0F);
    // A tuplet written in the file (such as 7:4) takes less than its face value.
    let (actual, normal) = (i32::from(note.actual_notes()), i32::from(note.normal_notes()));
    if actual > 1 && normal > 0 && actual != normal {
        return face * normal / actual;
    }
    face
}

/// Written duration of a rest. A rest sounding as a triplet or quintuplet of
/// its face value (such as 40 ticks for a sixteenth) is one of that tuplet.
pub(crate) fn duration_rest(e: &MeasureElem, rest: &Rest) -> i32 {
    let base = face_value_to_duration(rest.face_value & 0x0F);
    if base <= 0 {
        return 0;
    }
    let real = i32::from(e.real_duration);
    if real > 0 && (real == base * 2 / 3 || real == base * 4 / 5) {
        return real;
    }
    let dc = i32::from(rest.dot_control);
    if rest.dot_control > 0 {
        if dc == base * 3 / 2 {
            return base * 3 / 2;
        } else if dc == base * 7 / 4 {
            return base * 7 / 4;
        } else if dc == base * 15 / 8 {
            return base * 15 / 8;
        }
    }
    base
}

/// Measure duration from the time signature. The raw duration of a
/// MIDI-recorded measure can be a few ticks off.
pub(crate) fn theoretical_dur_ticks(m: &Measure) -> i32 {
    if m.time_sig_num == 0 || m.time_sig_den == 0 {
        return i32::from(m.dur_ticks);
    }
    let beat = match m.time_sig_den {
        1 => 960,
        2 => 480,
        4 => 240,
        8 => 120,
        16 => 60,
        32 => 30,
        64 => 15,
        _ => 240,
    };
    i32::from(m.time_sig_num) * beat
}

/// Ticks of a plain note type, such as "quarter".
fn type_ticks(type_name: &str) -> i32 {
    match type_name {
        "whole" => 960,
        "half" => 480,
        "quarter" => 240,
        "eighth" => 120,
        "16th" => 60,
        "32nd" => 30,
        "64th" => 15,
        _ => 7,
    }
}

/// Ticks a note takes as written: its type, dots and tuplet ratio. MuseScore
/// computes this and rejects the measure when it differs from `<duration>`.
pub(crate) fn written_ticks(type_name: &str, dots: i32, actual: i32, normal: i32) -> i32 {
    scaled(type_ticks(type_name), dots, actual, normal)
}

/// Like [`written_ticks`] but in half ticks, because a 128th is 7.5 ticks.
pub(crate) fn written_half_ticks(type_name: &str, dots: i32, actual: i32, normal: i32) -> i32 {
    let base2 = if type_name == "128th" {
        15
    } else {
        2 * type_ticks(type_name)
    };
    scaled(base2, dots, actual, normal)
}

/// `base` made longer by `dots` dots and shorter by an `actual`:`normal` tuplet.
fn scaled(base: i32, dots: i32, actual: i32, normal: i32) -> i32 {
    let mut ticks = base * (2 * (1 << dots) - 1) / (1 << dots);
    if actual > 1 && normal > 0 && actual != normal {
        ticks = ticks * normal / actual;
    }
    ticks
}

/// Number of dots, from the duration and the note type that was written. It
/// does not trust the face value, which can differ from the type chosen to
/// match the duration.
pub(crate) fn dots_for_type(duration: i32, type_name: &str) -> i32 {
    let base = type_ticks(type_name);
    match duration {
        d if d == base * 3 / 2 => 1,
        d if d == base * 7 / 4 => 2,
        d if d == base * 15 / 8 => 3,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elem(real_duration: i16) -> MeasureElem {
        MeasureElem {
            tick: 0,
            type_code: 8,
            voice: 0,
            size: 16,
            staff_idx: 0,
            xoffset: 0,
            real_duration,
            synthetic: false,
            data: crate::model::ElemData::Unknown,
        }
    }

    #[test]
    fn tuplets_are_detected_from_the_duration_not_the_face_value() {
        assert_eq!(detect_tuplet(80), (3, 2)); // a triplet eighth
        assert_eq!(detect_tuplet(48), (5, 4)); // a quintuplet sixteenth
        assert_eq!(detect_tuplet(120), (0, 0));
    }

    #[test]
    fn dots_follow_the_type_that_was_written() {
        assert_eq!(dots_for_type(360, "quarter"), 1);
        assert_eq!(dots_for_type(840, "half"), 2);
        assert_eq!(dots_for_type(240, "quarter"), 0);
        assert_eq!(dots_for_type(80, "eighth"), 0); // a triplet, not a dot
    }

    #[test]
    fn written_ticks_match_what_musescore_computes() {
        assert_eq!(written_ticks("eighth", 0, 3, 2), 80);
        assert_eq!(written_ticks("quarter", 1, 0, 0), 360);
        assert_eq!(written_ticks("16th", 0, 5, 4), 48);
        assert_eq!(written_ticks("half", 2, 0, 0), 840);
        assert_eq!(written_half_ticks("128th", 0, 0, 0), 15); // 7.5 ticks
    }

    #[test]
    fn every_duration_the_converter_writes_has_a_consistent_type() {
        // For each duration with a known type, type + dots + tuplet gives the duration back.
        for d in [
            960, 720, 480, 360, 240, 180, 120, 90, 60, 45, 30, 15, 840, 420, 210, 105, 900, 450, 225,
        ] {
            let t = note_type(d, 3);
            assert_eq!(written_ticks(t, dots_for_type(d, t), 0, 0), d, "plain or dotted {d}");
        }
        for d in [640, 320, 160, 80, 40, 20, 10] {
            let t = note_type(d, 3);
            assert_eq!(written_ticks(t, 0, 3, 2), d, "triplet {d}");
        }
        for d in [768, 384, 192, 96, 48, 24, 12] {
            let t = note_type(d, 3);
            assert_eq!(written_ticks(t, 0, 5, 4), d, "quintuplet {d}");
        }
    }

    #[test]
    fn an_unknown_duration_keeps_the_type_of_the_face_value() {
        assert_eq!(note_type(137, 4), "eighth");
        assert_eq!(note_type(0, 5), "16th");
    }

    #[test]
    fn a_rest_of_two_thirds_of_its_face_value_is_a_triplet_rest() {
        let rest = Rest {
            face_value: 5,
            tuplet: 0,
            dot_control: 0x18,
        };
        assert_eq!(duration_rest(&elem(40), &rest), 40);
        assert_eq!(duration_rest(&elem(0), &rest), 60);
    }

    #[test]
    fn an_explicit_tuplet_shortens_a_note_with_a_stray_duration() {
        // 7:4 sixteenth: 60 * 4 / 7 = 34 ticks, whatever the gap says.
        let note = Note {
            face_value: 5,
            tuplet: 0x74,
            ..Note::default()
        };
        assert_eq!(duration_note(&elem(2564), &note), 34);
        // A standard gap is trusted as it is.
        assert_eq!(
            duration_note(
                &elem(120),
                &Note {
                    face_value: 5,
                    ..Note::default()
                }
            ),
            120
        );
    }
}
