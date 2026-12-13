//! The converter on small scores built in memory. These tests need no real
//! score, so they run everywhere, including the public continuous integration.

mod common;

use common::{Bar, Placed, encore_file};
use rencore::{Conversion, Options, parse};

fn convert(bars: &[Bar]) -> Conversion {
    let file = parse(&encore_file(bars));
    rencore::parse::check(&file).expect("the built file is a score");
    rencore::to_musicxml(&file, &Options::default())
}

fn count(xml: &str, needle: &str) -> usize {
    xml.matches(needle).count()
}

/// 2/4 or 4/4 bar helper.
fn bar(beats: u8, beat_type: u8, elements: Vec<Placed>) -> Bar {
    let ticks = u16::from(beats) * 960 / u16::from(beat_type);
    Bar {
        beats,
        beat_type,
        ticks,
        elements,
    }
}

#[test]
fn a_swung_pair_of_sixteenths_becomes_two_balanced_triplet_brackets() {
    // Sixteenths written, but sounding 80 + 40 ticks: the shape that left
    // unbalanced brackets, and that MuseScore refused, with the original tool.
    let notes = vec![
        Placed::note(0, 5, 60),
        Placed::note(80, 5, 62),
        Placed::note(120, 5, 64),
        Placed::note(200, 5, 65),
    ];
    let result = convert(&[bar(1, 4, notes)]);
    let xml = &result.xml;
    assert!(result.issues.is_empty(), "{:?}", result.issues);
    assert_eq!(count(xml, "<tuplet type=\"start\"/>"), 2, "two brackets start");
    assert_eq!(count(xml, "<tuplet type=\"stop\"/>"), 2, "and two stop");
    assert_eq!(count(xml, "<actual-notes>3</actual-notes>"), 4);
    assert_eq!(count(xml, "<duration>80</duration>"), 2);
    assert_eq!(count(xml, "<duration>40</duration>"), 2);
    assert_eq!(
        count(xml, "<type>eighth</type>"),
        2,
        "the long member is written as an eighth"
    );
    assert_eq!(count(xml, "<type>16th</type>"), 2);
}

#[test]
fn plain_notes_keep_their_values_and_get_no_tuplet() {
    let notes = vec![
        Placed::note(0, 2, 62),
        Placed::note(480, 3, 64),
        Placed::note(720, 3, 65),
    ];
    let result = convert(&[bar(4, 4, notes)]);
    let xml = &result.xml;
    assert!(result.issues.is_empty(), "{:?}", result.issues);
    assert_eq!(count(xml, "<duration>480</duration>"), 1);
    assert_eq!(count(xml, "<duration>240</duration>"), 2);
    assert_eq!(count(xml, "<type>half</type>"), 1);
    assert_eq!(count(xml, "<type>quarter</type>"), 2);
    assert_eq!(count(xml, "time-modification"), 0);
    assert_eq!(count(xml, "<tuplet"), 0);
    assert!(xml.contains("<step>D</step>") && xml.contains("<step>E</step>") && xml.contains("<step>F</step>"));
}

#[test]
fn a_dotted_quarter_and_an_eighth_get_one_dot() {
    let notes = vec![Placed::note(0, 3, 60), Placed::note(360, 4, 62)];
    let result = convert(&[bar(2, 4, notes)]);
    let xml = &result.xml;
    assert!(result.issues.is_empty(), "{:?}", result.issues);
    assert_eq!(count(xml, "<dot/>"), 1);
    assert_eq!(count(xml, "<duration>360</duration>"), 1);
    assert_eq!(count(xml, "<duration>120</duration>"), 1);
}

#[test]
fn a_rest_is_written_as_a_rest_with_its_duration() {
    let result = convert(&[bar(2, 4, vec![Placed::rest(0, 3), Placed::note(240, 3, 60)])]);
    assert!(result.issues.is_empty(), "{:?}", result.issues);
    assert_eq!(count(&result.xml, "<rest/>"), 1);
    assert_eq!(count(&result.xml, "<duration>240</duration>"), 2);
}

#[test]
fn two_voices_are_written_one_after_the_other_with_a_backup() {
    let notes = vec![
        Placed::note(0, 2, 60),
        Placed::note(0, 3, 67).in_voice(1),
        Placed::note(240, 3, 69).in_voice(1),
    ];
    let result = convert(&[bar(2, 4, notes)]);
    assert!(result.issues.is_empty(), "{:?}", result.issues);
    assert_eq!(
        count(&result.xml, "<backup>"),
        1,
        "back to the start for the second voice"
    );
    assert_eq!(count(&result.xml, "<voice>1</voice>"), 1);
    assert_eq!(count(&result.xml, "<voice>2</voice>"), 2);
}

#[test]
fn a_sharp_and_a_flat_are_spelled_from_the_accidental() {
    let notes = vec![
        Placed::note(0, 3, 61).with_glyph(1),
        Placed::note(240, 3, 61).with_glyph(2),
    ];
    let result = convert(&[bar(2, 4, notes)]);
    assert!(result.xml.contains("<step>C</step>") && result.xml.contains("<alter>1</alter>"));
    assert!(result.xml.contains("<step>D</step>") && result.xml.contains("<alter>-1</alter>"));
}

#[test]
fn a_note_that_does_not_fit_the_measure_is_dropped_not_overflowed() {
    // A whole note in a 1/4 bar: Encore lets it be written, but it would pass the barline.
    let result = convert(&[bar(1, 4, vec![Placed::note(0, 1, 60)])]);
    assert_eq!(count(&result.xml, "<duration>960</duration>"), 0);
    // The voice is still filled to the end of the measure.
    assert_eq!(count(&result.xml, "<duration>240</duration>"), 1);
}

#[test]
fn the_parts_measures_and_time_signature_are_written() {
    let bars = [
        bar(3, 4, vec![Placed::note(0, 3, 60)]),
        bar(3, 4, vec![Placed::note(0, 3, 62)]),
    ];
    let xml = convert(&bars).xml;
    assert_eq!(count(&xml, "<measure number="), 2);
    assert!(xml.contains("<beats>3</beats>") && xml.contains("<beat-type>4</beat-type>"));
    assert!(xml.contains("<software>REncore</software>"));
}

#[test]
fn damaged_copies_of_these_scores_never_crash_the_converter() {
    let scores = [
        encore_file(&[bar(
            1,
            4,
            vec![
                Placed::note(0, 5, 60),
                Placed::note(80, 5, 62),
                Placed::note(120, 5, 64),
            ],
        )]),
        encore_file(&[bar(
            4,
            4,
            vec![
                Placed::note(0, 2, 60),
                Placed::note(0, 3, 67).in_voice(1),
                Placed::rest(480, 2),
            ],
        )]),
    ];
    let mut seed = 12345u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    for score in &scores {
        let attempts = (0..score.len())
            .map(|len| score[..len].to_vec())
            .chain((0..300).map(|_| {
                let mut copy = score.clone();
                for _ in 0..1 + next() % 8 {
                    let at = next() % copy.len();
                    copy[at] = next() as u8;
                }
                copy
            }));
        for bytes in attempts {
            let outcome = std::panic::catch_unwind(|| {
                let file = parse(&bytes);
                rencore::to_musicxml(&file, &Options::default())
            });
            assert!(outcome.is_ok(), "a damaged score made the converter panic");
        }
    }
}
