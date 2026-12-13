//! Checks on the project itself: legal notices and the continuous integration files.

use std::{fs, path::PathBuf};

fn project_file(path: &str) -> String {
    let full = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_to_string(&full).unwrap_or_else(|e| panic!("cannot read {}: {e}", full.display()))
}

/// REncore is a port of Enc2MusicXML: the GPL asks the copyright notice of the
/// original to stay in the files that derive from it.
#[test]
fn the_files_derived_from_enc2musicxml_carry_its_copyright_notice() {
    for file in [
        "src/model.rs",
        "src/parse.rs",
        "src/connector.rs",
        "src/convert.rs",
        "src/duration.rs",
        "src/tuplet.rs",
        "src/mxml.rs",
    ] {
        let text = project_file(file);
        let head: String = text.lines().take(4).collect::<Vec<_>>().join("\n");
        assert!(
            head.contains("Leon Vinken") && head.contains("General Public License"),
            "{file} has no notice"
        );
    }
}

#[test]
fn the_license_file_and_the_package_agree() {
    assert!(project_file("COPYING").contains("GNU GENERAL PUBLIC LICENSE"));
    assert!(project_file("Cargo.toml").contains("license = \"GPL-3.0-or-later\""));
}

/// A job that asks for a runner image GitHub has retired waits for a day and
/// then fails, so a retired label must never come back.
#[test]
fn the_workflows_use_no_retired_runner_image() {
    const RETIRED: [&str; 5] = ["macos-12", "macos-13", "ubuntu-18.04", "ubuntu-20.04", "windows-2019"];
    for file in [".github/workflows/ci.yml", ".github/workflows/release.yml"] {
        let text = project_file(file);
        assert!(text.contains("runs-on"), "{file} runs nothing");
        for label in RETIRED {
            assert!(!text.contains(label), "{file} uses the retired image {label}");
        }
    }
}

#[test]
fn the_release_builds_the_intel_mac_on_the_intel_runner() {
    let text = project_file(".github/workflows/release.yml");
    assert!(text.contains("macos-15-intel") && text.contains("x86_64-apple-darwin"));
    assert!(text.contains("aarch64-apple-darwin"));
}

#[test]
fn the_readme_documents_every_command_line_option() {
    let readme = project_file("README.md");
    let help = rencore::cli::HELP;
    for option in help.split_whitespace().filter(|w| w.starts_with("--")) {
        let option = option.trim_end_matches([',', '.', ')']);
        assert!(readme.contains(option), "the README does not mention {option}");
    }
}
