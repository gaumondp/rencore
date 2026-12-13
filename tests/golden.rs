//! Parity with the original C++ reader.
//!
//! `tests/private/golden-counts.txt` lists, for each private test score, how
//! many blocks and elements the original Enc2MusicXML reader found. These
//! tests parse the same scores and compare the counts. They are skipped when
//! the private folder is absent (a fresh public clone).

use std::{collections::HashMap, fs, path::PathBuf};

use rencore::model::ElemKind;

fn private_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/private")
}

#[test]
fn element_counts_match_the_original_reader() {
    let Ok(golden) = fs::read_to_string(private_dir().join("golden-counts.txt")) else {
        eprintln!("skipped: tests/private/golden-counts.txt not found");
        return;
    };
    let mut checked = 0;
    let mut failures = Vec::new();
    for line in golden.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        // The file name may contain spaces: the 14 counts come last.
        let parts: Vec<&str> = line.split(' ').collect();
        let (name_parts, counts) = parts.split_at(parts.len() - 14);
        let name = name_parts.join(" ");
        let counts: Vec<usize> = counts.iter().map(|c| c.parse().expect("count")).collect();
        let bytes = fs::read(private_dir().join(&name)).expect("score listed in golden file");
        let file = rencore::parse(&bytes);

        let mut got: HashMap<ElemKind, usize> = HashMap::new();
        for m in &file.measures {
            for e in m.elems.iter().filter(|e| !e.synthetic) {
                *got.entry(e.data.kind()).or_default() += 1;
            }
        }
        let n = |k: ElemKind| got.get(&k).copied().unwrap_or(0);
        let actual = [
            file.measures.len(),
            file.lines.len(),
            n(ElemKind::Clef),
            n(ElemKind::KeyChange),
            n(ElemKind::Tie),
            n(ElemKind::Beam),
            n(ElemKind::Ornament),
            n(ElemKind::Lyric),
            n(ElemKind::Chord),
            n(ElemKind::Rest),
            n(ElemKind::Note),
            n(ElemKind::Unknown),
            file.none_elems,
        ];
        if actual[..] != counts[..13] {
            failures.push(format!(
                "{name}\n  expected {:?}\n  got      {:?}",
                &counts[..13],
                actual
            ));
        }
        checked += 1;
    }
    assert!(
        failures.is_empty(),
        "{} of {checked} scores differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(checked > 0, "golden file lists no scores");
}
