//! Debug helper: prints the notes and rests of one measure.
//!
//! Usage: `cargo run --example dump -- file.enc MEASURE_NUMBER STAFF_INDEX`

use rencore::model::ElemData;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let file = rencore::parse(&std::fs::read(&args[1]).expect("readable file"));
    let measure: usize = args[2].parse().expect("measure number, 1-based");
    let staff: u8 = args[3].parse().expect("staff index, 0-based");
    let m = &file.measures[measure - 1];
    println!("dur_ticks {} time {}/{}", m.dur_ticks, m.time_sig_num, m.time_sig_den);
    for e in m.elems.iter().filter(|e| e.staff_idx == staff) {
        match &e.data {
            ElemData::Note(n) => println!(
                "note v{} tick {:4} real {:4} face {} dotctl {:#04x} tuplet {:#04x} pitch {} playdur {} grace {:#04x}/{:#04x}",
                e.voice,
                e.tick,
                e.real_duration,
                n.face_value,
                n.dot_control,
                n.tuplet,
                n.semitone_pitch,
                n.playback_dur_ticks,
                n.grace1,
                n.grace2
            ),
            ElemData::Rest(r) => println!(
                "rest v{} tick {:4} real {:4} face {} dotctl {:#04x} tuplet {:#04x}",
                e.voice, e.tick, e.real_duration, r.face_value, r.dot_control, r.tuplet
            ),
            _ => {}
        }
    }
}
