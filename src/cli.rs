//! Command line: `rencore-cli [OPTIONS] <INPUT> <OUTPUT>`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::batch::{self, Format, Job, Status, find_musescore};
use crate::convert::Options;

/// Help text, shown for `--help` and after a usage error.
pub const HELP: &str = "\
REncore, the command line: the Encore converter to MusicXML, PDF and MuseScore.

Usage: rencore-cli [OPTIONS] <INPUT> <OUTPUT>
       (the window is the separate program `rencore`)

  INPUT   an Encore file, or a folder searched for .enc files
  OUTPUT  the folder that receives the results; names and folders are kept

Options:
  --musicxml            write MusicXML (the default when no format is given)
  --pdf                 write PDF (needs MuseScore)
  --mscz                write MuseScore files (needs MuseScore)
  --overwrite           replace the files that already exist
  --musescore <PATH>    MuseScore's program, if it is not found automatically
  -h, --help            show this help
  -V, --version         show the version

Without --overwrite, only new files are made and existing ones are left as they
are. With only --pdf or --mscz, the MusicXML files already in OUTPUT are used
as they are, unless --overwrite is given.
When a file fails, a log named conversion-error-DDMMYYYY-HHMMSS.log is
written in OUTPUT.
";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub enum Command {
    Help,
    Version,
    Convert { job: Box<Job> },
}

/// Reads the arguments (without the program name).
pub fn parse_args(args: &[String], musescore_found: Option<PathBuf>) -> Result<Command, String> {
    let mut formats = BTreeSet::new();
    let mut overwrite = false;
    let mut musescore = None;
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--musicxml" => {
                formats.insert(Format::MusicXml);
            }
            "--pdf" => {
                formats.insert(Format::Pdf);
            }
            "--mscz" => {
                formats.insert(Format::Mscz);
            }
            "--overwrite" => overwrite = true,
            "--musescore" => musescore = Some(PathBuf::from(it.next().ok_or("--musescore needs a path")?)),
            other if other.starts_with('-') && other.len() > 1 => return Err(format!("unknown option {other}")),
            path => paths.push(PathBuf::from(path)),
        }
    }
    let [input, output] = <[PathBuf; 2]>::try_from(paths)
        .map_err(|p| format!("expected an input and an output, got {} path(s)", p.len()))?;
    if formats.is_empty() {
        formats.insert(Format::MusicXml);
    }
    let job = Job {
        input,
        output,
        formats,
        overwrite,
        musescore: musescore.or(musescore_found),
        export_timeout: std::time::Duration::from_secs(300),
        options: Options::default(),
    };
    Ok(Command::Convert { job: Box::new(job) })
}

/// Runs a conversion and prints a summary. Returns the exit code.
pub fn run_job(job: &Job) -> i32 {
    let mut progress = |done: usize, total: usize, file: &Path| {
        if done < total {
            eprintln!("[{}/{}] {}", done + 1, total, file.display());
        } else {
            eprintln!("making PDF and MuseScore files: {}", file.display());
        }
    };
    // Nothing stops the command line but the terminal itself.
    let stop = std::sync::atomic::AtomicBool::new(false);
    let report = match batch::run(job, &stop, &mut progress) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return 2;
        }
    };
    for r in report.results.iter().filter(|r| r.status != Status::Ok) {
        eprintln!("{:?}: {}", r.status, r.relative.display());
        for note in &r.notes {
            eprintln!("    {}", crate::i18n::reason(crate::i18n::Lang::En, note));
        }
    }
    println!(
        "{} converted, {} with warnings, {} failed, {} skipped",
        report.count(Status::Ok),
        report.count(Status::Warning),
        report.count(Status::Error),
        report.count(Status::Skipped)
    );
    if let Some(log) = &report.log {
        eprintln!("error log: {}", log.display());
    }
    if let Some(problem) = &report.log_error {
        eprintln!("{problem}");
    }
    if report.count(Status::Error) > 0 { 1 } else { 0 }
}

/// Entry point of the command line. Returns the exit code.
pub fn main(args: &[String]) -> i32 {
    match parse_args(args, find_musescore()) {
        Ok(Command::Help) => {
            print!("{HELP}");
            0
        }
        Ok(Command::Version) => {
            println!("rencore-cli {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Ok(Command::Convert { job }) => run_job(&job),
        Err(message) => {
            eprintln!("error: {message}\n\n{HELP}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, String> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        parse_args(&args, None)
    }

    fn job_of(args: &[&str]) -> Job {
        match parse(args).unwrap() {
            Command::Convert { job } => *job,
            other => panic!("not a conversion: {other:?}"),
        }
    }

    #[test]
    fn musicxml_is_the_default_format() {
        let job = job_of(&["in", "out"]);
        assert_eq!(job.formats, BTreeSet::from([Format::MusicXml]));
        assert!(!job.overwrite, "existing files are kept unless --overwrite is given");
    }

    #[test]
    fn formats_and_flags_are_read() {
        let job = job_of(&["--pdf", "--mscz", "--overwrite", "in", "out"]);
        assert_eq!(job.formats, BTreeSet::from([Format::Pdf, Format::Mscz]));
        assert!(job.overwrite);
        assert_eq!((job.input, job.output), (PathBuf::from("in"), PathBuf::from("out")));
    }

    #[test]
    fn help_and_version_win() {
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["in", "-V", "out"]), Ok(Command::Version));
    }

    #[test]
    fn bad_usage_is_an_error() {
        assert!(parse(&["only-one"]).is_err());
        assert!(parse(&["a", "b", "c"]).is_err());
        assert!(parse(&["--bogus", "a", "b"]).unwrap_err().contains("--bogus"));
        assert!(parse(&["--musescore"]).is_err());
    }

    #[test]
    fn an_explicit_musescore_path_beats_the_detected_one() {
        let args: Vec<String> = ["--musescore", "/x/mscore", "a", "b"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let Command::Convert { job } = parse_args(&args, Some(PathBuf::from("/auto"))).unwrap() else {
            panic!()
        };
        assert_eq!(job.musescore, Some(PathBuf::from("/x/mscore")));
    }
}
