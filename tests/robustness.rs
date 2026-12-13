//! Damaged files must never crash the converter: the batch relies on that
//! for the files that really are damaged.
//!
//! Uses the private test scores, truncated and with bytes changed. Skipped
//! when the private folder is absent.

use std::{fs, panic, path::PathBuf};

fn private_scores() -> Vec<(String, Vec<u8>)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/private/upstream");
    let mut scores = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let small = entry.metadata().is_ok_and(|m| m.len() < 60_000);
        if small && path.extension().is_some_and(|e| e == "enc") {
            scores.push((path.display().to_string(), fs::read(path).unwrap()));
        }
    }
    scores
}

/// Deterministic pseudo-random numbers, so a failure can be replayed.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

fn convert_does_not_panic(bytes: &[u8]) -> bool {
    panic::catch_unwind(|| {
        let file = rencore::parse(bytes);
        rencore::to_musicxml(&file, &rencore::Options::default());
    })
    .is_ok()
}

#[test]
fn truncated_files_do_not_crash() {
    let mut failures = Vec::new();
    for (name, bytes) in private_scores() {
        for len in (0..bytes.len()).step_by(97) {
            if !convert_does_not_panic(&bytes[..len]) {
                failures.push(format!("{name} cut at {len}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} crashes, first: {:?}",
        failures.len(),
        failures.first()
    );
}

#[test]
fn files_with_changed_bytes_do_not_crash() {
    let mut rng = Lcg(42);
    let mut failures = Vec::new();
    for (name, bytes) in private_scores() {
        for round in 0..40 {
            let mut copy = bytes.clone();
            for _ in 0..1 + rng.next() % 20 {
                let at = (rng.next() as usize) % copy.len();
                copy[at] = rng.next() as u8;
            }
            if !convert_does_not_panic(&copy) {
                failures.push(format!("{name} round {round}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} crashes, first: {:?}",
        failures.len(),
        failures.first()
    );
}
