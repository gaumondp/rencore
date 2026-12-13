//! The command line program, started the way a user starts it. These tests
//! build their scores in memory, so they run everywhere.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{Bar, Placed, encore_file};

fn cli(args: &[&dyn AsRef<std::ffi::OsStr>]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rencore-cli"));
    for a in args {
        command.arg(a.as_ref());
    }
    command.output().expect("rencore-cli starts")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rencore-cli-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn a_score() -> Vec<u8> {
    encore_file(&[Bar {
        beats: 2,
        beat_type: 4,
        ticks: 480,
        elements: vec![Placed::note(0, 3, 60), Placed::note(240, 3, 62)],
    }])
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn it_converts_a_folder_keeping_names_and_folders() {
    let dir = scratch("folder");
    write(&dir.join("in/a/b/song one.enc"), &a_score());
    write(&dir.join("in/other.ENC"), &a_score());
    write(&dir.join("in/readme.txt"), b"not a score, and not looked at");
    let out = cli(&[&dir.join("in"), &dir.join("out")]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(stdout(&out).contains("2 converted"), "{}", stdout(&out));
    assert!(dir.join("out/a/b/song one.musicxml").is_file());
    assert!(dir.join("out/other.musicxml").is_file());
    assert!(!dir.join("out/readme.musicxml").exists());
    let xml = fs::read_to_string(dir.join("out/other.musicxml")).unwrap();
    assert!(xml.contains("<score-partwise>") && xml.contains("<software>REncore</software>"));
}

#[test]
fn a_second_run_leaves_existing_files_alone_unless_told_to_overwrite() {
    let dir = scratch("overwrite");
    write(&dir.join("in/x.enc"), &a_score());
    assert_eq!(cli(&[&dir.join("in"), &dir.join("out")]).status.code(), Some(0));
    fs::write(dir.join("out/x.musicxml"), "MY EDIT").unwrap();

    let second = cli(&[&dir.join("in"), &dir.join("out")]);
    assert_eq!(second.status.code(), Some(0));
    assert!(stdout(&second).contains("1 skipped"), "{}", stdout(&second));
    assert_eq!(fs::read_to_string(dir.join("out/x.musicxml")).unwrap(), "MY EDIT");

    let forced = cli(&[&"--overwrite", &dir.join("in"), &dir.join("out")]);
    assert_eq!(forced.status.code(), Some(0));
    assert_ne!(fs::read_to_string(dir.join("out/x.musicxml")).unwrap(), "MY EDIT");
}

#[test]
fn a_file_that_is_not_a_score_fails_with_a_log_and_the_others_still_convert() {
    let dir = scratch("failure");
    write(&dir.join("in/good.enc"), &a_score());
    write(&dir.join("in/damaged.enc"), &[0x41; 2000]);
    let out = cli(&[&dir.join("in"), &dir.join("out")]);
    assert_eq!(out.status.code(), Some(1), "a failed file gives exit code 1");
    assert!(
        stdout(&out).contains("1 converted") && stdout(&out).contains("1 failed"),
        "{}",
        stdout(&out)
    );
    assert!(stderr(&out).contains("this is not an Encore file"), "{}", stderr(&out));
    assert!(dir.join("out/good.musicxml").is_file());
    assert!(
        !dir.join("out/damaged.musicxml").exists(),
        "no empty score is written for it"
    );
    let logs: Vec<_> = fs::read_dir(dir.join("out"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("conversion-error-"))
        .collect();
    assert_eq!(logs.len(), 1, "one error log");
    let text = fs::read_to_string(logs[0].path()).unwrap();
    assert!(text.starts_with("damaged.enc: this is not an Encore file"), "{text}");
}

#[test]
fn a_clean_run_writes_no_log() {
    let dir = scratch("no-log");
    write(&dir.join("in/x.enc"), &a_score());
    cli(&[&dir.join("in"), &dir.join("out")]);
    let any_log = fs::read_dir(dir.join("out"))
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".log"));
    assert!(!any_log);
}

#[test]
fn pdf_without_musescore_stops_at_once_and_says_where_to_get_it() {
    let dir = scratch("no-musescore");
    for n in 0..20 {
        write(&dir.join(format!("in/{n}.enc")), &a_score());
    }
    let missing = dir.join("nowhere/mscore");
    let out = cli(&[&"--pdf", &"--musescore", &missing, &dir.join("in"), &dir.join("out")]);
    assert_eq!(out.status.code(), Some(2), "a usage problem, not 20 failed files");
    let message = stderr(&out);
    assert!(
        message.contains("https://musescore.org/download") && message.contains("free and open source"),
        "{message}"
    );
    assert!(!dir.join("out").exists(), "nothing was converted");
}

#[test]
fn bad_usage_and_help() {
    let usage = cli(&[&"only-one-argument"]);
    assert_eq!(usage.status.code(), Some(2));
    assert!(stderr(&usage).contains("Usage: rencore-cli"));

    let help = cli(&[&"--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(stdout(&help).contains("--overwrite") && stdout(&help).contains("--musescore"));

    let version = cli(&[&"--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert!(stdout(&version).starts_with("rencore-cli "));
}

#[test]
fn an_input_that_does_not_exist_is_an_error_with_a_message() {
    let dir = scratch("missing-input");
    let out = cli(&[&dir.join("no-such-folder"), &dir.join("out")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("not an Encore file") || stderr(&out).contains("cannot"),
        "{}",
        stderr(&out)
    );
}
