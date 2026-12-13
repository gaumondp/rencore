//! Batch conversion of a file or a folder tree.
//!
//! Output files keep the name and the folder hierarchy of the input:
//! `in/a/b/x.enc` becomes `out/a/b/x.musicxml`. One bad file never stops
//! the run. PDF and MuseScore files are made by MuseScore's command line from
//! the MusicXML.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use crate::convert::{Conversion, Options, to_musicxml};
use crate::parse::{Unreadable, check};

/// An output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Format {
    MusicXml,
    Pdf,
    /// MuseScore's own format.
    Mscz,
}

impl Format {
    /// File extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::MusicXml => "musicxml",
            Self::Pdf => "pdf",
            Self::Mscz => "mscz",
        }
    }
}

/// What to convert and where to put it.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// An Encore file, or a folder searched recursively for `.enc` files.
    pub input: PathBuf,
    /// Root of the output tree.
    pub output: PathBuf,
    pub formats: BTreeSet<Format>,
    /// Replace the output files that already exist. When false, only new files
    /// are made and the existing ones are left as they are.
    pub overwrite: bool,
    /// MuseScore's executable, needed for PDF and MuseScore output.
    pub musescore: Option<PathBuf>,
    /// How long MuseScore may take for one file before it is stopped.
    pub export_timeout: Duration,
    pub options: Options,
}

/// How a file ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// Converted, but the result may not import cleanly.
    Warning,
    Error,
    /// Nothing was made for this file: its outputs were kept, or the run was stopped.
    Skipped,
}

/// Why a file got its status. [`crate::i18n::reason`] writes it in English or
/// French; the error log is always in English.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    CannotRead(String),
    /// No Encore header.
    NotEncore,
    /// An older, encrypted Encore format (the four bytes that name it).
    EncryptedFormat(String),
    NoMeasures,
    /// The converter crashed on this file.
    ConverterCrashed,
    CannotWrite {
        path: String,
        error: String,
    },
    CannotMakeTemp(String),
    /// A measure that may not import cleanly into MuseScore.
    Issue {
        measure: usize,
        staff: usize,
        detail: String,
    },
    /// More issues than the ones listed.
    MoreIssues(usize),
    MuseScoreFailed {
        output: String,
        code: Option<i32>,
    },
    MuseScoreTimeout {
        output: String,
        seconds: u64,
    },
    MuseScoreNotRun {
        path: String,
        error: String,
    },
    /// Every output of the file already existed and was kept.
    KeptAll,
    /// The run was stopped before this file's PDF or MuseScore file was made.
    StoppedBeforeExport,
    /// Another score would write the same output files (names that differ only
    /// by letter case), so this one is not converted. Holds the other score.
    SameOutputName(String),
}

impl From<Unreadable> for Reason {
    fn from(u: Unreadable) -> Self {
        match u {
            Unreadable::NotEncore => Self::NotEncore,
            Unreadable::Encrypted(magic) => Self::EncryptedFormat(magic),
            Unreadable::NoMeasures => Self::NoMeasures,
        }
    }
}

/// The outcome for one input file.
#[derive(Debug, Clone)]
pub struct FileResult {
    /// Path relative to the input root.
    pub relative: PathBuf,
    pub status: Status,
    /// Reasons, for every status other than `Ok`.
    pub notes: Vec<Reason>,
}

/// The outcome of a run.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub results: Vec<FileResult>,
    /// The run was stopped before the end.
    pub stopped: bool,
    /// The error log, written only when a file failed.
    pub log: Option<PathBuf>,
    /// Why the log could not be written, when it could not.
    pub log_error: Option<String>,
}

impl Report {
    /// Number of files with this status.
    pub fn count(&self, status: Status) -> usize {
        self.results.iter().filter(|r| r.status == status).count()
    }
}

/// Why a run could not even start.
#[derive(Debug)]
pub enum RunError {
    /// PDF or MuseScore files are wanted but MuseScore is not where it should
    /// be (the path that was tried, if one was given).
    MuseScoreMissing(Option<PathBuf>),
    /// The input cannot be read.
    Io(io::Error),
    /// The input holds no `.enc` file (the folder that was searched).
    NoScores(PathBuf),
    /// The thread that ran the job ended without a result.
    Crashed,
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&crate::i18n::run_error(crate::i18n::Lang::En, self))
    }
}

impl std::error::Error for RunError {}

impl From<io::Error> for RunError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// The `.enc` files found under the input, and the folders that could not be read.
struct Inputs {
    /// Each file with its path relative to the input.
    files: Vec<(PathBuf, PathBuf)>,
    /// Folders below the input that could not be listed, with why.
    unreadable: Vec<(PathBuf, String)>,
}

/// Finds the `.enc` files under `input`. A folder inside it that cannot be read
/// is noted and skipped, so it never stops the others; only the input itself
/// can make this fail.
fn collect_inputs(input: &Path) -> io::Result<Inputs> {
    fn is_enc(p: &Path) -> bool {
        p.extension().is_some_and(|e| e.eq_ignore_ascii_case("enc"))
            && !p
                .file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|n| n.starts_with('.'))
    }
    fn list(dir: &Path) -> io::Result<Vec<fs::DirEntry>> {
        let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        Ok(entries)
    }
    fn walk(dir: &Path, root: &Path, found: &mut Inputs) {
        let entries = match list(dir) {
            Ok(entries) => entries,
            Err(e) => {
                let relative = dir.strip_prefix(root).unwrap_or(dir).to_path_buf();
                found.unreadable.push((relative, e.to_string()));
                return;
            }
        };
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                // A link to a folder could lead back to a parent and loop.
                if !entry.file_type().is_ok_and(|t| t.is_symlink()) {
                    walk(&path, root, found);
                }
            } else if path.is_file() && is_enc(&path) {
                let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                found.files.push((path, relative));
            }
        }
    }
    let mut found = Inputs {
        files: Vec::new(),
        unreadable: Vec::new(),
    };
    if input.is_dir() {
        list(input)?; // the input itself must be readable
        walk(input, input, &mut found);
    } else {
        let name = PathBuf::from(input.file_name().unwrap_or_default());
        found.files.push((input.to_path_buf(), name));
    }
    Ok(found)
}

/// The inputs whose output files would have the same names as an earlier
/// input's, ignoring letter case (`a.enc` and `A.ENC` side by side on a case
/// sensitive disk). Each is returned with the earlier input it clashes with.
fn name_clashes(files: &[(PathBuf, PathBuf)]) -> Vec<(usize, String)> {
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut clashes = Vec::new();
    for (i, (_, relative)) in files.iter().enumerate() {
        let key = relative.with_extension("").to_string_lossy().to_lowercase();
        match seen.get(&key) {
            Some(&first) => clashes.push((i, files[first].1.display().to_string())),
            None => {
                seen.insert(key, i);
            }
        }
    }
    clashes
}

/// Writes a file through a temporary name so a failure never leaves half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(".part");
    let temp = PathBuf::from(temp);
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path)
}

/// How a MuseScore process ended without an exit status.
#[derive(Debug, PartialEq, Eq)]
enum Interrupted {
    NotRun {
        path: String,
        error: String,
    },
    Timeout(u64),
    /// The user stopped the run.
    Stopped,
}

/// Runs MuseScore with `args` and waits for it, at most `timeout`. A process
/// that takes longer, or that the user stops, is killed.
fn run_musescore(
    musescore: &Path,
    args: &[&OsStr],
    timeout: Duration,
    stop: &AtomicBool,
) -> Result<std::process::ExitStatus, Interrupted> {
    if stop.load(Ordering::Relaxed) {
        return Err(Interrupted::Stopped); // starting MuseScore only to kill it would waste seconds
    }
    let mut child = Command::new(musescore)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Interrupted::NotRun {
            path: musescore.display().to_string(),
            error: e.to_string(),
        })?;
    let deadline = Instant::now() + timeout;
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Interrupted::Stopped);
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Interrupted::Timeout(timeout.as_secs()));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                return Err(Interrupted::NotRun {
                    path: musescore.display().to_string(),
                    error: e.to_string(),
                });
            }
        }
    }
}

/// The name MuseScore writes to first (`x.pdf` becomes `x.part.pdf`; MuseScore
/// picks the format from the extension). A file that is already there is only
/// replaced when the new one is complete, so a failure never destroys it.
fn part_path(output: &Path) -> PathBuf {
    let extension = output.extension().and_then(OsStr::to_str).unwrap_or_default();
    output.with_extension(format!("part.{extension}"))
}

/// Puts the finished `x.part.pdf` in place of `x.pdf`. False when MuseScore made nothing.
fn publish_part(output: &Path) -> io::Result<bool> {
    let part = part_path(output);
    if !part.is_file() {
        return Ok(false);
    }
    fs::rename(&part, output)?;
    Ok(true)
}

/// Makes one PDF or MuseScore file with `mscore -o OUTPUT INPUT`. When the user
/// stops the run, the reason is [`Reason::StoppedBeforeExport`].
fn export_one(
    musescore: &Path,
    musicxml: &Path,
    output: &Path,
    timeout: Duration,
    stop: &AtomicBool,
) -> Result<(), Reason> {
    let out = output.display().to_string();
    let cannot_write = |e: io::Error| Reason::CannotWrite {
        path: out.clone(),
        error: e.to_string(),
    };
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(cannot_write)?;
    }
    let part = part_path(output);
    let _ = fs::remove_file(&part); // left by an earlier run that was killed
    let args = [OsStr::new("-o"), part.as_os_str(), musicxml.as_os_str()];
    let ran = run_musescore(musescore, &args, timeout, stop);
    let made = matches!(&ran, Ok(status) if status.success()) && publish_part(output).map_err(cannot_write)?;
    let _ = fs::remove_file(&part);
    match ran {
        Ok(_) if made => Ok(()),
        Ok(status) => Err(Reason::MuseScoreFailed {
            output: out,
            code: status.code(),
        }),
        Err(Interrupted::NotRun { path, error }) => Err(Reason::MuseScoreNotRun { path, error }),
        Err(Interrupted::Timeout(seconds)) => Err(Reason::MuseScoreTimeout { output: out, seconds }),
        Err(Interrupted::Stopped) => Err(Reason::StoppedBeforeExport),
    }
}

/// A MuseScore file to make from a MusicXML file.
struct Export {
    /// Index of the file's result in the report.
    result_index: usize,
    musicxml: PathBuf,
    output: PathBuf,
}

/// How many exports one MuseScore process handles. Starting MuseScore takes
/// most of the time of a small score, so a process takes many files.
const EXPORTS_PER_PROCESS: usize = 25;

/// A string for a JSON file, with the escapes JSON needs (Windows paths have
/// backslashes).
fn json_string(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Makes several files with one MuseScore process (`mscore -j JOBFILE`).
/// Returns, for each file of the group, whether it was made. A file that was
/// already there stays until a new one is complete.
fn export_group(musescore: &Path, group: &[Export], timeout: Duration, stop: &AtomicBool) -> Vec<bool> {
    let mut jobs = Vec::new();
    for e in group {
        let part = part_path(&e.output);
        let _ = fs::remove_file(&part);
        if let Some(parent) = e.output.parent() {
            let _ = fs::create_dir_all(parent);
        }
        jobs.push(format!(
            "{{\"in\":{},\"out\":{}}}",
            json_string(&e.musicxml.to_string_lossy()),
            json_string(&part.to_string_lossy())
        ));
    }
    if let Ok(job_file) = temp_file("json") {
        if fs::write(&job_file, format!("[{}]", jobs.join(","))).is_ok() {
            // A group that fails or hangs is not an error here: the files it did
            // not make are retried one by one.
            let _ = run_musescore(musescore, &[OsStr::new("-j"), job_file.as_os_str()], timeout, stop);
        }
        let _ = fs::remove_file(&job_file);
    }
    group
        .iter()
        .map(|e| {
            let made = publish_part(&e.output).unwrap_or(false);
            let _ = fs::remove_file(part_path(&e.output));
            made
        })
        .collect()
}

/// Marks a file whose PDF or MuseScore file was not made because the run was stopped.
fn mark_stopped(result: &mut FileResult) {
    if matches!(result.status, Status::Ok | Status::Warning) {
        result.status = Status::Skipped;
    }
    if !result.notes.contains(&Reason::StoppedBeforeExport) {
        result.notes.push(Reason::StoppedBeforeExport);
    }
}

/// Makes every pending PDF and MuseScore file: in groups first, then one by
/// one for the files a group did not make (a stuck or failing file must not
/// cost the others). Stops between files when `stop` is set.
fn export_all(
    job: &Job,
    results: &mut [FileResult],
    pending: &[Export],
    stop: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize, &Path),
) {
    let Some(musescore) = &job.musescore else { return }; // checked before the run
    let total = results.len();
    for group in pending.chunks(EXPORTS_PER_PROCESS) {
        if stop.load(Ordering::Relaxed) {
            group.iter().for_each(|e| mark_stopped(&mut results[e.result_index]));
            continue;
        }
        progress(total, total, &results[group[0].result_index].relative);
        let made = export_group(musescore, group, job.export_timeout, stop);
        for (e, _) in group.iter().zip(made).filter(|(_, made)| !made) {
            match export_one(musescore, &e.musicxml, &e.output, job.export_timeout, stop) {
                Ok(()) => {}
                Err(Reason::StoppedBeforeExport) => mark_stopped(&mut results[e.result_index]),
                Err(reason) => {
                    let r = &mut results[e.result_index];
                    r.status = Status::Error;
                    r.notes.push(reason);
                }
            }
        }
    }
}

/// Where the MusicXML comes from when only PDF or MuseScore output is wanted.
enum XmlSource {
    /// Written to the output tree (it is itself an output).
    Output(PathBuf),
    /// An existing file that is reused as it is.
    Existing(PathBuf),
    /// A temporary file, deleted afterwards.
    Temporary(PathBuf),
}

/// A new, empty temporary file. The name is hard to guess
/// and the file is created exclusively, so nobody else can plant a link there.
fn temp_file(extension: &str) -> io::Result<PathBuf> {
    use std::sync::atomic::AtomicUsize;
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    for _ in 0..100 {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("rencore-{}-{nanos:x}-{n}.{extension}", std::process::id()));
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary file name",
    ))
}

/// Decides which outputs of a file are made: all of them when overwriting,
/// otherwise only those that do not exist yet. Also says whether the MusicXML
/// was kept because it already existed (it can then feed a PDF).
fn plan_file(job: &Job, relative: &Path) -> (BTreeSet<Format>, bool) {
    let mut todo = BTreeSet::new();
    let mut kept_xml = false;
    for &format in &job.formats {
        let target = job.output.join(relative.with_extension(format.extension()));
        if job.overwrite || !target.exists() {
            todo.insert(format);
        } else {
            kept_xml |= format == Format::MusicXml;
        }
    }
    (todo, kept_xml)
}

/// What a run has prepared for the export phase.
#[derive(Default)]
struct Staged {
    exports: Vec<Export>,
    /// Temporary MusicXML files, deleted at the end of the run.
    temps: Vec<PathBuf>,
}

/// One input file of a run.
struct Item<'a> {
    input: &'a Path,
    relative: &'a Path,
    /// Index of its result in the report.
    index: usize,
}

/// Reads and converts the bytes of a score. A file that is not a score is an
/// error: `parse` alone would turn any file into an empty score.
fn convert_bytes(bytes: &[u8], options: &Options) -> Result<Conversion, Reason> {
    let file = crate::parse(bytes);
    check(&file)?;
    Ok(to_musicxml(&file, options))
}

/// Converts one file to MusicXML and stages its PDF and MuseScore files.
/// Never panics: a failure becomes an `Error` result.
fn convert_one(job: &Job, item: &Item, todo: &BTreeSet<Format>, kept_xml: bool, staged: &mut Staged) -> FileResult {
    let (input, relative) = (item.input, item.relative);
    let mut result = FileResult {
        relative: relative.to_path_buf(),
        status: Status::Ok,
        notes: Vec::new(),
    };
    let fail = |mut result: FileResult, reason: Reason| {
        result.status = Status::Error;
        result.notes.push(reason);
        result
    };
    let xml_target = job.output.join(relative.with_extension(Format::MusicXml.extension()));
    let exports: Vec<Format> = todo.iter().copied().filter(|f| *f != Format::MusicXml).collect();

    // Choose where the MusicXML comes from, and whether it must be made.
    // Only PDF or MuseScore wanted: the MusicXML already there is used as it is,
    // unless the files are to be replaced (it may not match the score any more).
    let reuse = !job.overwrite && !job.formats.contains(&Format::MusicXml);
    let source = if todo.contains(&Format::MusicXml) {
        XmlSource::Output(xml_target.clone())
    } else if (reuse || kept_xml) && xml_target.exists() {
        XmlSource::Existing(xml_target.clone())
    } else {
        match temp_file("musicxml") {
            Ok(p) => {
                staged.temps.push(p.clone());
                XmlSource::Temporary(p)
            }
            Err(e) => return fail(result, Reason::CannotMakeTemp(e.to_string())),
        }
    };

    if let XmlSource::Output(path) | XmlSource::Temporary(path) = &source {
        let bytes = match fs::read(input) {
            Ok(b) => b,
            Err(e) => return fail(result, Reason::CannotRead(e.to_string())),
        };
        let converted = catch_unwind(AssertUnwindSafe(|| convert_bytes(&bytes, &job.options)))
            .unwrap_or(Err(Reason::ConverterCrashed));
        let conversion = match converted {
            Ok(c) => c,
            Err(reason) => return fail(result, reason),
        };
        if !conversion.issues.is_empty() {
            result.status = Status::Warning;
            let total = conversion.issues.len();
            for issue in conversion.issues.iter().take(3) {
                result.notes.push(Reason::Issue {
                    measure: issue.measure,
                    staff: issue.staff + 1,
                    detail: issue.message.clone(),
                });
            }
            if total > 3 {
                result.notes.push(Reason::MoreIssues(total - 3));
            }
        }
        if let Err(e) = write_atomic(path, conversion.xml.as_bytes()) {
            let reason = Reason::CannotWrite {
                path: path.display().to_string(),
                error: e.to_string(),
            };
            return fail(result, reason);
        }
    }

    let xml_path = match &source {
        XmlSource::Output(p) | XmlSource::Existing(p) | XmlSource::Temporary(p) => p.clone(),
    };
    for format in exports {
        staged.exports.push(Export {
            result_index: item.index,
            musicxml: xml_path.clone(),
            output: job.output.join(relative.with_extension(format.extension())),
        });
    }
    result
}

/// File name of the error log: `conversion-error-DDMMYYYY-HHMMSS.log`.
fn error_log_name() -> String {
    format!("conversion-error-{}.log", chrono::Local::now().format("%d%m%Y-%H%M%S"))
}

/// The log is in English, whatever the language of the window.
fn write_error_log(output: &Path, results: &[FileResult]) -> io::Result<PathBuf> {
    let mut text = String::new();
    for r in results.iter().filter(|r| r.status == Status::Error) {
        for note in &r.notes {
            let line = crate::i18n::reason(crate::i18n::Lang::En, note);
            text.push_str(&format!("{}: {line}\n", r.relative.display()));
        }
    }
    let path = output.join(error_log_name());
    write_atomic(&path, text.as_bytes())?;
    Ok(path)
}

/// Checks, before anything is converted, that MuseScore can be used when PDF or
/// MuseScore files are wanted: a missing program would otherwise fail every file.
///
/// shortcut: a bare command name (no folder in it) is not checked, because it
/// is looked up in the PATH when it is started; a wrong one fails each export.
fn check_musescore(job: &Job) -> Result<(), RunError> {
    if !job.formats.contains(&Format::Pdf) && !job.formats.contains(&Format::Mscz) {
        return Ok(());
    }
    match &job.musescore {
        None => Err(RunError::MuseScoreMissing(None)),
        Some(p) if p.components().count() > 1 && !p.is_file() => Err(RunError::MuseScoreMissing(Some(p.clone()))),
        Some(_) => Ok(()),
    }
}

/// Runs a job. `progress` is called before each file with
/// `(files done, total files, current file)`. Setting `stop` ends the run
/// after the file being converted (or MuseScore process being run).
pub fn run(job: &Job, stop: &AtomicBool, progress: &mut dyn FnMut(usize, usize, &Path)) -> Result<Report, RunError> {
    check_musescore(job)?;
    let Inputs {
        files: inputs,
        unreadable,
    } = collect_inputs(&job.input)?;
    if inputs.is_empty() && unreadable.is_empty() {
        return Err(RunError::NoScores(job.input.clone()));
    }
    let total = inputs.len();
    let mut report = Report::default();
    let mut staged = Staged::default();
    for (folder, error) in unreadable {
        report.results.push(FileResult {
            relative: folder,
            status: Status::Error,
            notes: vec![Reason::CannotRead(error)],
        });
    }
    let clashes = name_clashes(&inputs);
    for (done, (input, relative)) in inputs.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        progress(done, total, relative);
        if let Some((_, other)) = clashes.iter().find(|(i, _)| *i == done) {
            report.results.push(FileResult {
                relative: relative.clone(),
                status: Status::Error,
                notes: vec![Reason::SameOutputName(other.clone())],
            });
            continue;
        }
        let (todo, kept_xml) = plan_file(job, relative);
        if todo.is_empty() {
            report.results.push(FileResult {
                relative: relative.clone(),
                status: Status::Skipped,
                notes: vec![Reason::KeptAll],
            });
        } else {
            let item = Item {
                input,
                relative,
                index: report.results.len(),
            };
            let result = convert_one(job, &item, &todo, kept_xml, &mut staged);
            report.results.push(result);
        }
    }
    export_all(job, &mut report.results, &staged.exports, stop, progress);
    report.stopped = stop.load(Ordering::Relaxed);
    for temp in &staged.temps {
        let _ = fs::remove_file(temp);
    }
    if report.count(Status::Error) > 0 {
        match write_error_log(&job.output, &report.results) {
            Ok(path) => report.log = Some(path),
            Err(e) => {
                report.log_error = Some(format!("cannot write the error log in {}: {e}", job.output.display()));
            }
        }
    }
    Ok(report)
}

/// Finds MuseScore on this computer.
pub fn find_musescore() -> Option<PathBuf> {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/Applications/MuseScore 4.app/Contents/MacOS/mscore",
            "/Applications/MuseScore 3.app/Contents/MacOS/mscore",
        ]
    } else if cfg!(windows) {
        &[
            r"C:\Program Files\MuseScore 4\bin\MuseScore4.exe",
            r"C:\Program Files\MuseScore 3\bin\MuseScore3.exe",
        ]
    } else {
        &[
            "/usr/bin/mscore",
            "/usr/bin/musescore",
            "/usr/bin/musescore4",
            "/usr/local/bin/mscore",
        ]
    };
    candidates.iter().map(PathBuf::from).find(|p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The smallest Encore file that is a score: a header and one empty measure.
    fn tiny_enc() -> Vec<u8> {
        let mut file = vec![0u8; 0xC2];
        file[..4].copy_from_slice(b"SCOW");
        file[4] = 0xC4;
        let mut measure = vec![0u8; 0x38];
        measure[6..8].copy_from_slice(&960u16.to_le_bytes());
        measure[8] = 4;
        measure[9] = 4;
        measure[0x36..0x38].copy_from_slice(&0xFFFFu16.to_le_bytes());
        file.extend_from_slice(b"MEAS");
        file.extend_from_slice(&2u32.to_le_bytes());
        file.extend(measure);
        file
    }

    /// A fresh empty folder under the system temp folder.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rencore-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn job(input: &Path, output: &Path, formats: &[Format]) -> Job {
        Job {
            input: input.into(),
            output: output.into(),
            formats: formats.iter().copied().collect(),
            overwrite: false,
            musescore: None,
            export_timeout: Duration::from_secs(60),
            options: Options::default(),
        }
    }

    fn run_quiet(job: &Job) -> Report {
        run(job, &AtomicBool::new(false), &mut |_, _, _| {}).unwrap()
    }

    #[test]
    fn existing_files_are_kept_and_only_new_ones_are_made() {
        let dir = scratch("keep-existing");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("a.enc"), &tiny_enc());
        put(&input.join("b.enc"), &tiny_enc());
        put(&output.join("a.musicxml"), b"KEEP");
        let report = run_quiet(&job(&input, &output, &[Format::MusicXml]));
        assert_eq!(fs::read(output.join("a.musicxml")).unwrap(), b"KEEP");
        assert!(output.join("b.musicxml").is_file());
        assert_eq!(
            (report.results[0].status, report.results[1].status),
            (Status::Skipped, Status::Ok)
        );
        assert!(report.log.is_none(), "keeping a file is not an error");
    }

    #[test]
    fn with_overwrite_existing_files_are_replaced() {
        let dir = scratch("overwrite");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("a.enc"), &tiny_enc());
        put(&output.join("a.musicxml"), b"OLD");
        let mut j = job(&input, &output, &[Format::MusicXml]);
        j.overwrite = true;
        let report = run_quiet(&j);
        assert_ne!(fs::read(output.join("a.musicxml")).unwrap(), b"OLD");
        assert_eq!(report.results[0].status, Status::Ok);
    }

    #[cfg(unix)]
    #[test]
    fn a_kept_musicxml_still_feeds_the_pdf_that_is_new() {
        let dir = scratch("kept-xml-feeds-pdf");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("a.enc"), &tiny_enc());
        put(&output.join("a.musicxml"), b"EXISTING XML");
        let mut j = job(&input, &output, &[Format::MusicXml, Format::Pdf]);
        j.musescore = Some(fake_musescore(&dir));
        let report = run_quiet(&j);
        assert_eq!(report.results[0].status, Status::Ok);
        assert_eq!(fs::read(output.join("a.musicxml")).unwrap(), b"EXISTING XML", "kept");
        assert_eq!(
            fs::read(output.join("a.pdf")).unwrap(),
            b"EXISTING XML",
            "made from the kept file"
        );
    }

    #[test]
    fn the_output_mirrors_names_and_folders() {
        let dir = scratch("mirror");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("a/b/x.enc"), &tiny_enc());
        put(&input.join("y.ENC"), &tiny_enc());
        put(&input.join("a/._junk.enc"), b"resource fork");
        put(&input.join("notes.txt"), b"not a score");
        let report = run_quiet(&job(&input, &output, &[Format::MusicXml]));
        assert_eq!(report.results.len(), 2);
        assert!(output.join("a/b/x.musicxml").is_file());
        assert!(output.join("y.musicxml").is_file());
        assert!(report.log.is_none(), "nothing failed, so there is no log");
    }

    #[test]
    fn a_single_file_goes_to_the_output_root() {
        let dir = scratch("single");
        put(&dir.join("in/x.enc"), &tiny_enc());
        run_quiet(&job(&dir.join("in/x.enc"), &dir.join("out"), &[Format::MusicXml]));
        assert!(dir.join("out/x.musicxml").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_file_does_not_stop_the_others_and_is_logged() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("error-log");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("a_bad.enc"), &tiny_enc());
        put(&input.join("b_good.enc"), &tiny_enc());
        fs::set_permissions(input.join("a_bad.enc"), fs::Permissions::from_mode(0o000)).unwrap();
        let report = run_quiet(&job(&input, &output, &[Format::MusicXml]));
        fs::set_permissions(input.join("a_bad.enc"), fs::Permissions::from_mode(0o644)).unwrap();
        if report.count(Status::Error) == 0 {
            return; // running as a user that ignores permissions (root)
        }
        assert_eq!(report.count(Status::Ok), 1);
        assert!(output.join("b_good.musicxml").is_file());
        let log = report.log.expect("an error log");
        let name = log.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with("conversion-error-") && name.ends_with(".log"),
            "{name}"
        );
        let stamp = &name["conversion-error-".len()..name.len() - ".log".len()];
        assert_eq!(stamp.len(), 15, "DDMMYYYY-HHMMSS");
        assert_eq!(stamp.as_bytes()[8], b'-');
        assert!(
            fs::read_to_string(&log)
                .unwrap()
                .starts_with("a_bad.enc: cannot read the file")
        );
    }

    #[cfg(unix)]
    fn fake_musescore(dir: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        // Copies the MusicXML it is given to the output name: `-o OUT IN`.
        let script = dir.join("fake-mscore.sh");
        fs::write(&script, "#!/bin/sh\ncp \"$3\" \"$2\"\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    #[cfg(unix)]
    #[test]
    fn a_second_pass_reuses_the_existing_musicxml_for_pdf() {
        let dir = scratch("reuse");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("x.enc"), &tiny_enc());
        put(&output.join("x.musicxml"), b"EXISTING XML");
        let mut j = job(&input, &output, &[Format::Pdf]);
        j.musescore = Some(fake_musescore(&dir));
        let report = run_quiet(&j);
        assert_eq!(report.results[0].status, Status::Ok);
        assert_eq!(
            fs::read(output.join("x.musicxml")).unwrap(),
            b"EXISTING XML",
            "not regenerated"
        );
        assert_eq!(
            fs::read(output.join("x.pdf")).unwrap(),
            b"EXISTING XML",
            "made from the existing file"
        );
    }

    #[test]
    fn a_missing_musescore_is_reported_before_anything_is_converted() {
        let dir = scratch("no-musescore");
        let (input, output) = (dir.join("in"), dir.join("out"));
        for n in ["a", "b", "c"] {
            put(&input.join(format!("{n}.enc")), &tiny_enc());
        }
        let stop = AtomicBool::new(false);
        let mut none = job(&input, &output, &[Format::Pdf]);
        none.musescore = None;
        assert!(matches!(
            run(&none, &stop, &mut |_, _, _| {}),
            Err(RunError::MuseScoreMissing(None))
        ));

        let mut wrong = job(&input, &output, &[Format::MusicXml, Format::Mscz]);
        wrong.musescore = Some(dir.join("no/such/mscore"));
        let Err(RunError::MuseScoreMissing(Some(path))) = run(&wrong, &stop, &mut |_, _, _| {}) else {
            panic!("expected a missing MuseScore");
        };
        assert!(path.ends_with("mscore"));
        assert!(!output.exists(), "nothing was converted or written");
    }

    #[test]
    fn musicxml_alone_does_not_need_musescore() {
        let dir = scratch("xml-without-musescore");
        put(&dir.join("in/a.enc"), &tiny_enc());
        let report = run_quiet(&job(&dir.join("in"), &dir.join("out"), &[Format::MusicXml]));
        assert_eq!(report.count(Status::Ok), 1);
    }

    #[test]
    fn a_file_that_is_not_a_score_is_an_error_not_an_empty_score() {
        let dir = scratch("not-a-score");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("good.enc"), &tiny_enc());
        put(&input.join("random.enc"), &[0x5A; 3000]);
        put(&input.join("notes.ENC"), b"just some text");
        let mut encrypted = b"ZBOT".to_vec();
        encrypted.extend_from_slice(&[7u8; 500]);
        put(&input.join("old.enc"), &encrypted);
        let report = run_quiet(&job(&input, &output, &[Format::MusicXml]));
        let reason_of = |name: &str| {
            let r = report
                .results
                .iter()
                .find(|r| r.relative.file_stem().is_some_and(|s| s == name))
                .unwrap();
            (r.status, r.notes.clone())
        };
        assert_eq!(reason_of("good").0, Status::Ok);
        assert_eq!(reason_of("random"), (Status::Error, vec![Reason::NotEncore]));
        assert_eq!(reason_of("notes"), (Status::Error, vec![Reason::NotEncore]));
        assert_eq!(
            reason_of("old"),
            (Status::Error, vec![Reason::EncryptedFormat("ZBOT".into())])
        );
        assert!(!output.join("random.musicxml").exists(), "no empty score is written");
        let log = fs::read_to_string(report.log.expect("a log")).unwrap();
        assert!(log.contains("random.enc: this is not an Encore file"), "{log}");
        assert!(
            log.contains("old.enc: this is an older, encrypted Encore format (ZBOT)"),
            "{log}"
        );
    }

    #[test]
    fn a_single_file_that_is_not_a_score_is_an_error_too() {
        let dir = scratch("single-not-a-score");
        put(&dir.join("notes.txt"), b"not an Encore file");
        let report = run_quiet(&job(&dir.join("notes.txt"), &dir.join("out"), &[Format::MusicXml]));
        assert_eq!(report.results[0].status, Status::Error);
    }

    #[test]
    fn stopping_before_the_run_converts_nothing() {
        let dir = scratch("stop-before");
        put(&dir.join("in/a.enc"), &tiny_enc());
        let stop = AtomicBool::new(true);
        let report = run(
            &job(&dir.join("in"), &dir.join("out"), &[Format::MusicXml]),
            &stop,
            &mut |_, _, _| {},
        )
        .unwrap();
        assert!(report.stopped);
        assert!(report.results.is_empty());
        assert!(!dir.join("out/a.musicxml").exists());
    }

    #[test]
    fn stopping_in_the_middle_keeps_what_was_done() {
        let dir = scratch("stop-middle");
        let (input, output) = (dir.join("in"), dir.join("out"));
        for n in ["a", "b", "c"] {
            put(&input.join(format!("{n}.enc")), &tiny_enc());
        }
        let stop = AtomicBool::new(false);
        // The user presses Stop while the second file is announced: that file is
        // finished, the third one is not started.
        let mut progress = |done: usize, _: usize, _: &Path| {
            if done == 1 {
                stop.store(true, Ordering::Relaxed);
            }
        };
        let report = run(&job(&input, &output, &[Format::MusicXml]), &stop, &mut progress).unwrap();
        assert!(report.stopped);
        assert_eq!(
            report.results.len(),
            2,
            "the file in progress is finished, the next is not started"
        );
        assert!(output.join("a.musicxml").is_file() && output.join("b.musicxml").is_file());
        assert!(!output.join("c.musicxml").exists());
    }

    #[cfg(unix)]
    #[test]
    fn stopping_during_the_export_kills_musescore_and_marks_the_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("stop-export");
        let (input, output) = (dir.join("in"), dir.join("out"));
        for n in ["a", "b"] {
            put(&input.join(format!("{n}.enc")), &tiny_enc());
        }
        let script = dir.join("slow.sh");
        fs::write(
            &script,
            "#!/bin/sh
sleep 30
",
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let mut j = job(&input, &output, &[Format::Pdf]);
        j.musescore = Some(script);
        j.export_timeout = Duration::from_secs(60);
        use std::sync::Arc;
        let stop = Arc::new(AtomicBool::new(false));
        let stopper = {
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(400));
                stop.store(true, Ordering::Relaxed);
            })
        };
        let started = Instant::now();
        let report = run(&j, &stop, &mut |_, _, _| {}).unwrap();
        stopper.join().unwrap();
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "did not wait for the slow MuseScore"
        );
        assert!(report.stopped);
        assert_eq!(report.count(Status::Skipped), 2);
        assert!(
            report
                .results
                .iter()
                .all(|r| r.notes.contains(&Reason::StoppedBeforeExport))
        );
        assert!(report.log.is_none(), "stopping is not an error");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_back_to_a_parent_folder_does_not_repeat_the_scores() {
        let dir = scratch("symlink-loop");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("a/x.enc"), &tiny_enc());
        std::os::unix::fs::symlink("..", input.join("a/loop")).unwrap();
        let report = run_quiet(&job(&input, &output, &[Format::MusicXml]));
        assert_eq!(report.results.len(), 1);
    }

    #[test]
    fn an_unwritable_destination_still_gives_a_report() {
        let dir = scratch("unwritable");
        put(&dir.join("in/x.enc"), &tiny_enc());
        // The destination is below a regular file, so nothing can be created there.
        put(&dir.join("blocker"), b"a file, not a folder");
        let j = job(&dir.join("in"), &dir.join("blocker/out"), &[Format::MusicXml]);
        let report = run_quiet(&j);
        assert_eq!(report.count(Status::Error), 1);
        assert!(report.log.is_none());
        assert!(report.log_error.is_some(), "the report says why there is no log");
    }

    #[cfg(unix)]
    #[test]
    fn a_stuck_musescore_is_stopped_and_the_next_file_still_runs() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("timeout");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("a.enc"), &tiny_enc());
        put(&input.join("b.enc"), &tiny_enc());
        let script = dir.join("hang.sh");
        // Hangs for a.pdf (written as a.part.pdf first), copies the MusicXML for the other file.
        fs::write(
            &script,
            "#!/bin/sh\ncase \"$2\" in *a.part.pdf) sleep 30;; *) cp \"$3\" \"$2\";; esac\n",
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let mut j = job(&input, &output, &[Format::Pdf]);
        j.musescore = Some(script);
        j.export_timeout = Duration::from_secs(2); // a slow start of the fake must not time out
        let started = Instant::now();
        let report = run_quiet(&j);
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "did not wait for the stuck process"
        );
        assert_eq!(report.results[0].status, Status::Error);
        assert!(matches!(report.results[0].notes[0], Reason::MuseScoreTimeout { .. }));
        assert_eq!(report.results[1].status, Status::Ok);
    }

    /// A MuseScore that understands `-j JOBFILE` and `-o OUT IN`, logs each
    /// call ("batch" or "single") and makes no file whose name has "bad".
    #[cfg(unix)]
    fn fake_musescore_with_jobs(dir: &Path, log: &Path, stuck_batch: bool) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join("fake-mscore.py");
        fs::write(
            &script,
            format!(
                "#!/usr/bin/env python3\n\
                 import sys, json, shutil, time\n\
                 def log(s): open({log:?}, 'a').write(s + '\\n')\n\
                 if sys.argv[1] == '-j':\n\
                 \x20   log('batch')\n\
                 \x20   if {stuck}: time.sleep(30)\n\
                 \x20   for j in json.load(open(sys.argv[2])):\n\
                 \x20       if 'bad' not in j['out']: shutil.copy(j['in'], j['out'])\n\
                 else:\n\
                 \x20   log('single')\n\
                 \x20   if 'bad' in sys.argv[2]: sys.exit(1)\n\
                 \x20   shutil.copy(sys.argv[3], sys.argv[2])\n",
                log = log.display().to_string(),
                stuck = if stuck_batch { "True" } else { "False" },
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    #[cfg(unix)]
    fn calls(log: &Path) -> Vec<String> {
        fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[cfg(unix)]
    #[test]
    fn many_files_go_through_one_musescore_process() {
        let dir = scratch("one-process");
        let (input, output, log) = (dir.join("in"), dir.join("out"), dir.join("calls.log"));
        for n in ["a", "b", "c"] {
            put(&input.join(format!("sub/{n}.enc")), &tiny_enc());
        }
        let mut j = job(&input, &output, &[Format::Pdf]);
        j.musescore = Some(fake_musescore_with_jobs(&dir, &log, false));
        let report = run_quiet(&j);
        assert_eq!(report.count(Status::Ok), 3);
        assert_eq!(calls(&log), ["batch"], "one process, no single calls");
        assert!(output.join("sub/b.pdf").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_file_the_group_missed_is_retried_alone_and_does_not_hurt_the_others() {
        let dir = scratch("retry");
        let (input, output, log) = (dir.join("in"), dir.join("out"), dir.join("calls.log"));
        for n in ["a", "bad", "c"] {
            put(&input.join(format!("{n}.enc")), &tiny_enc());
        }
        let mut j = job(&input, &output, &[Format::Pdf]);
        j.musescore = Some(fake_musescore_with_jobs(&dir, &log, false));
        let report = run_quiet(&j);
        let status = |name: &str| {
            report
                .results
                .iter()
                .find(|r| r.relative.file_stem().is_some_and(|s| s == name))
                .unwrap()
                .status
        };
        assert_eq!(
            (status("a"), status("bad"), status("c")),
            (Status::Ok, Status::Error, Status::Ok)
        );
        assert_eq!(calls(&log), ["batch", "single"], "only the missing file is retried");
        assert!(report.log.is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_stuck_group_is_killed_and_its_files_are_made_one_by_one() {
        let dir = scratch("stuck-group");
        let (input, output, log) = (dir.join("in"), dir.join("out"), dir.join("calls.log"));
        for n in ["a", "b"] {
            put(&input.join(format!("{n}.enc")), &tiny_enc());
        }
        let mut j = job(&input, &output, &[Format::Pdf]);
        j.musescore = Some(fake_musescore_with_jobs(&dir, &log, true));
        j.export_timeout = Duration::from_secs(2); // slow starts of the fake must not time out
        let started = Instant::now();
        let report = run_quiet(&j);
        assert!(started.elapsed() < Duration::from_secs(20));
        assert_eq!(report.count(Status::Ok), 2);
        assert_eq!(calls(&log), ["batch", "single", "single"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_does_not_stop_the_others() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("unreadable-folder");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("a_good.enc"), &tiny_enc());
        put(&input.join("locked/x.enc"), &tiny_enc());
        put(&input.join("z_good.enc"), &tiny_enc());
        fs::set_permissions(input.join("locked"), fs::Permissions::from_mode(0o000)).unwrap();
        let report = run_quiet(&job(&input, &output, &[Format::MusicXml]));
        fs::set_permissions(input.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
        if report.count(Status::Error) == 0 {
            return; // running as a user that ignores permissions (root)
        }
        assert_eq!(report.count(Status::Ok), 2, "the other scores are converted");
        let locked = report
            .results
            .iter()
            .find(|r| r.relative == Path::new("locked"))
            .unwrap();
        assert!(matches!(locked.notes[0], Reason::CannotRead(_)));
        assert!(report.log.is_some(), "the folder is in the error log");
    }

    #[test]
    fn a_folder_without_scores_is_an_error_not_an_empty_success() {
        let dir = scratch("no-scores");
        put(&dir.join("in/readme.txt"), b"nothing here");
        let result = run(
            &job(&dir.join("in"), &dir.join("out"), &[Format::MusicXml]),
            &AtomicBool::new(false),
            &mut |_, _, _| {},
        );
        assert!(matches!(result, Err(RunError::NoScores(p)) if p.ends_with("in")));
    }

    #[test]
    fn names_that_differ_only_by_case_are_reported_as_clashes() {
        let file = |p: &str| (PathBuf::from(p), PathBuf::from(p));
        let files = [file("a.enc"), file("b.enc"), file("A.ENC"), file("sub/a.enc")];
        assert_eq!(name_clashes(&files), vec![(2, "a.enc".to_string())]);
    }

    #[cfg(unix)]
    fn failing_musescore(dir: &Path) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join("failing-mscore.sh");
        fs::write(&script, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        script
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_export_keeps_the_pdf_that_was_already_there() {
        let dir = scratch("keep-old-pdf");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("x.enc"), &tiny_enc());
        put(&output.join("x.pdf"), b"OLD PDF");
        let mut j = job(&input, &output, &[Format::Pdf]);
        j.overwrite = true;
        j.musescore = Some(failing_musescore(&dir));
        let report = run_quiet(&j);
        assert_eq!(report.results[0].status, Status::Error);
        assert_eq!(fs::read(output.join("x.pdf")).unwrap(), b"OLD PDF", "not destroyed");
        assert!(!output.join("x.part.pdf").exists(), "no half-made file is left");
    }

    #[cfg(unix)]
    #[test]
    fn a_complete_export_replaces_the_old_pdf() {
        let dir = scratch("replace-old-pdf");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("x.enc"), &tiny_enc());
        put(&output.join("x.pdf"), b"OLD PDF");
        let mut j = job(&input, &output, &[Format::Pdf]);
        j.overwrite = true;
        j.musescore = Some(fake_musescore(&dir));
        assert_eq!(run_quiet(&j).results[0].status, Status::Ok);
        assert_ne!(fs::read(output.join("x.pdf")).unwrap(), b"OLD PDF");
        assert!(!output.join("x.part.pdf").exists());
    }

    #[cfg(unix)]
    #[test]
    fn with_overwrite_a_pdf_is_made_from_the_score_not_from_an_old_musicxml() {
        let dir = scratch("overwrite-ignores-old-xml");
        let (input, output) = (dir.join("in"), dir.join("out"));
        put(&input.join("x.enc"), &tiny_enc());
        put(&output.join("x.musicxml"), b"STALE XML");
        let mut j = job(&input, &output, &[Format::Pdf]);
        j.overwrite = true;
        j.musescore = Some(fake_musescore(&dir));
        assert_eq!(run_quiet(&j).results[0].status, Status::Ok);
        let pdf = fs::read_to_string(output.join("x.pdf")).unwrap();
        assert!(pdf.starts_with("<?xml"), "made from the score: {pdf:.40}");
        assert_eq!(fs::read(output.join("x.musicxml")).unwrap(), b"STALE XML", "left alone");
    }

    #[cfg(unix)]
    #[test]
    fn musescore_is_not_started_when_the_run_is_already_stopped() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("no-start-when-stopped");
        let marker = dir.join("started");
        let script = dir.join("mark.sh");
        fs::write(
            &script,
            format!("#!/bin/sh\ntouch {:?}\n", marker.display().to_string()),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let outcome = run_musescore(&script, &[], Duration::from_secs(5), &AtomicBool::new(true));
        assert_eq!(outcome.unwrap_err(), Interrupted::Stopped);
        assert!(!marker.exists());
    }

    #[test]
    fn json_strings_escape_quotes_backslashes_and_control_characters() {
        assert_eq!(json_string(r#"C:\scores\"a".enc"#), r#""C:\\scores\\\"a\".enc""#);
        assert_eq!(json_string("tab\there"), r#""tab\there""#);
        assert_eq!(json_string("\u{1}"), r#""\u0001""#);
    }

    #[test]
    fn temporary_names_are_new_every_time_and_files_are_created_empty() {
        let (a, b) = (temp_file("musicxml").unwrap(), temp_file("musicxml").unwrap());
        assert_ne!(a, b);
        assert_eq!(fs::metadata(&a).unwrap().len(), 0);
        let _ = (fs::remove_file(a), fs::remove_file(b));
    }
}
