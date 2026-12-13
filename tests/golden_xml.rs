//! Regression tests on the private test scores.
//! Skipped when the private folder is absent.

use std::{fs, path::PathBuf};

fn private_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/private")
}

/// First line where two texts differ, with a little context.
fn first_difference(expected: &str, got: &str) -> String {
    for (i, (a, b)) in expected.lines().zip(got.lines()).enumerate() {
        if a != b {
            return format!("line {}:\n    expected {a}\n    got      {b}", i + 1);
        }
    }
    format!(
        "lengths differ: expected {} lines, got {}",
        expected.lines().count(),
        got.lines().count()
    )
}

/// The output with the corrections (tuplets, types, dots) must not change by
/// accident: it is compared with a saved copy made after checking that
/// MuseScore imports it.
#[test]
fn corrected_output_matches_the_saved_copy() {
    let Ok(list) = fs::read_to_string(private_dir().join("golden-counts.txt")) else {
        eprintln!("skipped: tests/private not found");
        return;
    };
    let mut failures = Vec::new();
    for line in list.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let parts: Vec<&str> = line.split(' ').collect();
        let name = parts[..parts.len() - 14].join(" ");
        let stem = std::path::Path::new(&name)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let expected = fs::read_to_string(private_dir().join("golden-rencore").join(format!("{stem}.musicxml")))
            .expect("saved copy");
        let file = rencore::parse(&fs::read(private_dir().join(&name)).expect("score"));
        let got = rencore::to_musicxml(&file, &rencore::Options::default()).xml;
        if got != expected {
            failures.push(format!("{name}: {}", first_difference(&expected, &got)));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The reference scores that failed in MuseScore with the original tool
/// (unbalanced triplets) convert without a single issue.
#[test]
fn real_world_scores_convert_without_issues() {
    let mut checked = 0;
    for entry in fs::read_dir(private_dir()).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "enc") {
            continue;
        }
        let file = rencore::parse(&fs::read(&path).expect("score"));
        let result = rencore::to_musicxml(&file, &rencore::Options::default());
        assert!(
            result.issues.is_empty(),
            "{}: {:?}",
            path.display(),
            result.issues.first()
        );
        checked += 1;
    }
    if checked == 0 {
        eprintln!("skipped: no private scores found");
    }
}
