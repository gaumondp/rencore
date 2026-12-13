//! Debug helper: converts one file and reports the issues found.
//!
//! Usage: `cargo run --release --example convert -- in.enc out.musicxml`

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let file = rencore::parse(&std::fs::read(&args[1]).expect("readable file"));
    let options = rencore::Options::default();
    let result = rencore::to_musicxml(&file, &options);
    std::fs::write(&args[2], &result.xml).expect("writable output");
    println!("issues: {}", result.issues.len());
    for i in result.issues.iter().take(3) {
        println!("  measure {} staff {}: {}", i.measure, i.staff, i.message);
    }
}
