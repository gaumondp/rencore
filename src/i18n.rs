//! Interface texts in English and French.
//!
//! Every text has a [`Key`]; [`tr`] returns it in the chosen language. A
//! test checks that no key is missing in either language.

use crate::batch::{Reason, RunError};

/// A language of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Fr,
}

impl Lang {
    /// The language of the operating system, English when it is not French.
    pub fn detect() -> Self {
        match sys_locale::get_locale() {
            Some(l) if l.to_ascii_lowercase().starts_with("fr") => Self::Fr,
            _ => Self::En,
        }
    }

    /// Name of the language, in that language.
    pub fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Fr => "Français",
        }
    }
}

/// An interface text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Slogan,
    DropHere,
    ChooseFile,
    ChooseFolder,
    Input,
    Output,
    ChooseOutput,
    NothingChosen,
    Formats,
    FormatMusicXml,
    FormatPdf,
    FormatMscz,
    MuseScoreMissing,
    MuseScorePath,
    Browse,
    Convert,
    Converting,
    ReportTitle,
    Converted,
    Warnings,
    Errors,
    Skipped,
    LogWritten,
    Close,
    BasedOn,
    Thanks,
    MuseScoreFree,
    MuseScoreInstall,
    MuseScoreAfter,
    SearchAgain,
    MuseScoreFound,
    About,
    Author,
    ProjectPage,
    ReportProblem,
    License,
    Version,
    Stop,
    Stopping,
    StoppedNote,
    Overwrite,
    OverwriteTip,
    ReuseNote,
    Theme,
    ThemeSystem,
    ThemeLight,
    ThemeDark,
}

impl Key {
    /// Every key, for the completeness test.
    pub const ALL: [Key; 47] = [
        Key::Slogan,
        Key::DropHere,
        Key::ChooseFile,
        Key::ChooseFolder,
        Key::Input,
        Key::Output,
        Key::ChooseOutput,
        Key::NothingChosen,
        Key::Formats,
        Key::FormatMusicXml,
        Key::FormatPdf,
        Key::FormatMscz,
        Key::MuseScoreMissing,
        Key::MuseScorePath,
        Key::Browse,
        Key::Convert,
        Key::Converting,
        Key::ReportTitle,
        Key::Converted,
        Key::Warnings,
        Key::Errors,
        Key::Skipped,
        Key::LogWritten,
        Key::Close,
        Key::BasedOn,
        Key::Thanks,
        Key::MuseScoreFree,
        Key::MuseScoreInstall,
        Key::MuseScoreAfter,
        Key::SearchAgain,
        Key::MuseScoreFound,
        Key::About,
        Key::Author,
        Key::ProjectPage,
        Key::ReportProblem,
        Key::License,
        Key::Version,
        Key::Stop,
        Key::Stopping,
        Key::StoppedNote,
        Key::Overwrite,
        Key::OverwriteTip,
        Key::ReuseNote,
        Key::Theme,
        Key::ThemeSystem,
        Key::ThemeLight,
        Key::ThemeDark,
    ];
}

/// Returns the text for `key` in `lang`.
pub fn tr(lang: Lang, key: Key) -> &'static str {
    use Key::*;
    match (lang, key) {
        (Lang::En, Slogan) => "The Encore converter to MusicXML, PDF and MuseScore.",
        (Lang::Fr, Slogan) => "Le convertisseur Encore vers MusicXML, PDF et MuseScore.",
        (Lang::En, DropHere) => "Drop an Encore file or a folder here",
        (Lang::Fr, DropHere) => "Déposez ici un fichier Encore ou un dossier",
        (Lang::En, ChooseFile) => "Choose a file…",
        (Lang::Fr, ChooseFile) => "Choisir un fichier…",
        (Lang::En, ChooseFolder) => "Choose a folder…",
        (Lang::Fr, ChooseFolder) => "Choisir un dossier…",
        (Lang::En, Input) => "Scores to convert",
        (Lang::Fr, Input) => "Partitions à convertir",
        (Lang::En, Output) => "Destination folder",
        (Lang::Fr, Output) => "Dossier de destination",
        (Lang::En, ChooseOutput) => "Choose the destination…",
        (Lang::Fr, ChooseOutput) => "Choisir la destination…",
        (Lang::En, NothingChosen) => "No folder selected.",
        (Lang::Fr, NothingChosen) => "Aucun dossier sélectionné.",
        (Lang::En, Formats) => "Formats",
        (Lang::Fr, Formats) => "Formats",
        (Lang::En, FormatMusicXml) => "MusicXML",
        (Lang::Fr, FormatMusicXml) => "MusicXML",
        (Lang::En, FormatPdf) => "PDF",
        (Lang::Fr, FormatPdf) => "PDF",
        (Lang::En, FormatMscz) => "MuseScore",
        (Lang::Fr, FormatMscz) => "MuseScore",
        (Lang::En, MuseScoreMissing) => "MuseScore was not found on this computer.",
        (Lang::Fr, MuseScoreMissing) => {
            "MuseScore est introuvable. Il est nécessaire pour les fichiers PDF et MuseScore."
        }
        (Lang::En, MuseScorePath) => "MuseScore program",
        (Lang::Fr, MuseScorePath) => "Programme MuseScore",
        (Lang::En, Browse) => "Browse…",
        (Lang::Fr, Browse) => "Parcourir…",
        (Lang::En, Convert) => "Convert",
        (Lang::Fr, Convert) => "Convertir",
        (Lang::En, Converting) => "Converting…",
        (Lang::Fr, Converting) => "Conversion en cours…",
        (Lang::En, ReportTitle) => "Result",
        (Lang::Fr, ReportTitle) => "Résultat",
        (Lang::En, Converted) => "Converted",
        (Lang::Fr, Converted) => "Convertis",
        (Lang::En, Warnings) => "With warnings",
        (Lang::Fr, Warnings) => "Avec avertissements",
        (Lang::En, Errors) => "Failed",
        (Lang::Fr, Errors) => "En échec",
        (Lang::En, Skipped) => "Skipped",
        (Lang::Fr, Skipped) => "Ignorés",
        (Lang::En, LogWritten) => "Error log:",
        (Lang::Fr, LogWritten) => "Journal des erreurs\u{a0}:",
        (Lang::En, Close) => "Close",
        (Lang::Fr, Close) => "Fermer",
        (Lang::En, BasedOn) => {
            "REncore is a Rust port of Enc2MusicXML by Leon Vinken, which builds on enc2ly by Felipe E. F. de Castro."
        }
        (Lang::Fr, BasedOn) => {
            "REncore est un portage en Rust d’Enc2MusicXML de Leon Vinken, lui-même fondé sur enc2ly de Felipe E. F. de Castro."
        }
        (Lang::En, MuseScoreFree) => {
            "PDF and MuseScore files are made by MuseScore, a free and open-source music notation program."
        }
        (Lang::Fr, MuseScoreFree) => {
            "Les fichiers PDF et MuseScore sont produits par MuseScore, un logiciel de notation musicale gratuit et libre."
        }
        (Lang::En, MuseScoreInstall) => "Download MuseScore (free)",
        (Lang::Fr, MuseScoreInstall) => "Télécharger MuseScore (gratuit)",
        (Lang::En, MuseScoreAfter) => {
            "Install it, then press \u{201c}Search again\u{201d}. If it is installed in an unusual place, use \u{201c}Browse\u{2026}\u{201d}."
        }
        (Lang::Fr, MuseScoreAfter) => {
            "Installez-le, puis appuyez sur «\u{a0}Chercher à nouveau\u{a0}». S’il est installé à un endroit inhabituel, utilisez «\u{a0}Parcourir…\u{a0}»."
        }
        (Lang::En, SearchAgain) => "Search again",
        (Lang::Fr, SearchAgain) => "Chercher à nouveau",
        (Lang::En, MuseScoreFound) => "MuseScore found",
        (Lang::Fr, MuseScoreFound) => "MuseScore trouvé",
        (Lang::En, About) => "About",
        (Lang::Fr, About) => "À propos",
        (Lang::En, Author) => "Author",
        (Lang::Fr, Author) => "Auteur",
        (Lang::En, ProjectPage) => "Project page",
        (Lang::Fr, ProjectPage) => "Page du projet",
        (Lang::En, ReportProblem) => "Report a problem",
        (Lang::Fr, ReportProblem) => "Signaler un problème",
        (Lang::En, License) => "Free software under the GNU General Public License, version 3 or later.",
        (Lang::Fr, License) => "Logiciel libre sous licence publique générale GNU, version 3 ou ultérieure.",
        (Lang::En, Version) => "Version",
        (Lang::Fr, Version) => "Version",
        (Lang::En, Theme) => "Theme",
        (Lang::Fr, Theme) => "Thème",
        (Lang::En, ThemeSystem) => "System",
        (Lang::Fr, ThemeSystem) => "Système",
        (Lang::En, ThemeLight) => "Light",
        (Lang::Fr, ThemeLight) => "Clair",
        (Lang::En, ThemeDark) => "Dark",
        (Lang::Fr, ThemeDark) => "Sombre",
        (Lang::En, Overwrite) => "Overwrite the files that already exist",
        (Lang::Fr, Overwrite) => "Écraser les fichiers déjà existants",
        (Lang::En, OverwriteTip) => {
            "Unticked, only new files are made and the files that already exist are left as they are."
        }
        (Lang::Fr, OverwriteTip) => {
            "Sans cette case cochée, seuls de nouveaux fichiers sont créés et les fichiers déjà existants restent intacts."
        }
        (Lang::En, ReuseNote) => "MusicXML files already in the destination are used as they are.",
        (Lang::Fr, ReuseNote) => "Les fichiers MusicXML déjà présents dans la destination sont utilisés tels quels.",
        (Lang::En, Stop) => "Stop",
        (Lang::Fr, Stop) => "Arrêter",
        (Lang::En, Stopping) => "Stopping…",
        (Lang::Fr, Stopping) => "Arrêt en cours…",
        (Lang::En, StoppedNote) => "The run was stopped before the end.",
        (Lang::Fr, StoppedNote) => "La conversion a été arrêtée avant la fin.",
        (Lang::En, Thanks) => "Thank you to the authors of these tools.",
        (Lang::Fr, Thanks) => "Merci aux auteurs de ces outils.",
    }
}

/// Writes why a file got its status, in `lang`.
pub fn reason(lang: Lang, reason: &Reason) -> String {
    let code = |c: &Option<i32>| match (c, lang) {
        (Some(n), Lang::En) => format!("exit code {n}"),
        (Some(n), Lang::Fr) => format!("code de sortie {n}"),
        (None, Lang::En) => "no exit code".to_string(),
        (None, Lang::Fr) => "pas de code de sortie".to_string(),
    };
    match (lang, reason) {
        (Lang::En, Reason::CannotRead(e)) => format!("cannot read the file: {e}"),
        (Lang::Fr, Reason::CannotRead(e)) => format!("impossible de lire le fichier\u{a0}: {e}"),
        (Lang::En, Reason::NotEncore) => "this is not an Encore file".to_string(),
        (Lang::Fr, Reason::NotEncore) => "ce n’est pas un fichier Encore".to_string(),
        (Lang::En, Reason::EncryptedFormat(m)) => {
            format!("this is an older, encrypted Encore format ({m}) that is not supported yet")
        }
        (Lang::Fr, Reason::EncryptedFormat(m)) => {
            format!("format Encore plus ancien et chiffré ({m}), pas encore pris en charge")
        }
        (Lang::En, Reason::NoMeasures) => "the file has no measures".to_string(),
        (Lang::Fr, Reason::NoMeasures) => "le fichier ne contient aucune mesure".to_string(),
        (Lang::En, Reason::ConverterCrashed) => "the converter failed on this file (internal error)".to_string(),
        (Lang::Fr, Reason::ConverterCrashed) => "le convertisseur a échoué sur ce fichier (erreur interne)".to_string(),
        (Lang::En, Reason::CannotWrite { path, error }) => format!("cannot write {path}: {error}"),
        (Lang::Fr, Reason::CannotWrite { path, error }) => format!("impossible d’écrire {path}\u{a0}: {error}"),
        (Lang::En, Reason::CannotMakeTemp(e)) => format!("cannot make a temporary file: {e}"),
        (Lang::Fr, Reason::CannotMakeTemp(e)) => format!("impossible de créer un fichier temporaire\u{a0}: {e}"),
        (Lang::En, Reason::Issue { measure, staff, detail }) => format!("measure {measure}, staff {staff}: {detail}"),
        (Lang::Fr, Reason::Issue { measure, staff, detail }) => {
            format!("mesure {measure}, portée {staff}\u{a0}: {detail}")
        }
        (Lang::En, Reason::MoreIssues(n)) => format!("... and {n} more"),
        (Lang::Fr, Reason::MoreIssues(n)) => format!("… et {n} autres"),
        (_, Reason::MuseScoreFailed { output, code: c }) => match lang {
            Lang::En => format!("MuseScore could not make {output} ({})", code(c)),
            Lang::Fr => format!("MuseScore n’a pas pu produire {output} ({})", code(c)),
        },
        (Lang::En, Reason::MuseScoreTimeout { output, seconds }) => {
            format!("MuseScore took more than {seconds} seconds for {output}")
        }
        (Lang::Fr, Reason::MuseScoreTimeout { output, seconds }) => {
            format!("MuseScore a dépassé {seconds}\u{a0}secondes pour {output}")
        }
        (Lang::En, Reason::MuseScoreNotRun { path, error }) => format!("cannot run MuseScore ({path}): {error}"),
        (Lang::Fr, Reason::MuseScoreNotRun { path, error }) => {
            format!("impossible de lancer MuseScore ({path})\u{a0}: {error}")
        }
        (Lang::En, Reason::KeptAll) => "every output already exists and was kept".to_string(),
        (Lang::Fr, Reason::KeptAll) => "tous les fichiers de sortie existent déjà et ont été conservés".to_string(),
        (Lang::En, Reason::StoppedBeforeExport) => "stopped before the PDF or MuseScore file was made".to_string(),
        (Lang::Fr, Reason::StoppedBeforeExport) => {
            "arrêté avant la production du PDF ou du fichier MuseScore".to_string()
        }
        (Lang::En, Reason::SameOutputName(other)) => {
            format!("not converted: its output files would have the same names as those of {other}")
        }
        (Lang::Fr, Reason::SameOutputName(other)) => {
            format!("non converti\u{a0}: ses fichiers de sortie porteraient les mêmes noms que ceux de {other}")
        }
    }
}

/// Writes why a run could not start, in `lang`.
pub fn run_error(lang: Lang, error: &RunError) -> String {
    let url = crate::info::MUSESCORE_URL;
    match (lang, error) {
        (Lang::En, RunError::MuseScoreMissing(path)) => {
            let at = path.as_ref().map_or(String::new(), |p| format!(" at {}", p.display()));
            format!(
                "MuseScore was not found{at}. It is needed for PDF and MuseScore files, and it is free and open source: install it from {url} and run this again, or give its location with --musescore."
            )
        }
        (Lang::Fr, RunError::MuseScoreMissing(path)) => {
            let at = path
                .as_ref()
                .map_or(String::new(), |p| format!(" à l’emplacement {}", p.display()));
            format!(
                "MuseScore est introuvable{at}. Il est nécessaire pour les fichiers PDF et MuseScore, et il est gratuit et libre\u{a0}: installez-le depuis {url}, puis relancez, ou indiquez son emplacement avec --musescore."
            )
        }
        (Lang::En, RunError::Io(e)) => format!("cannot read the scores: {e}"),
        (Lang::Fr, RunError::Io(e)) => format!("impossible de lire les partitions\u{a0}: {e}"),
        (Lang::En, RunError::NoScores(p)) => format!("no .enc file found in {}", p.display()),
        (Lang::Fr, RunError::NoScores(p)) => format!("aucun fichier .enc trouvé dans {}", p.display()),
        (Lang::En, RunError::Crashed) => "the conversion stopped unexpectedly".to_string(),
        (Lang::Fr, RunError::Crashed) => "la conversion s’est arrêtée de façon inattendue".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_text_in_both_languages() {
        for key in Key::ALL {
            for lang in [Lang::En, Lang::Fr] {
                assert!(!tr(lang, key).is_empty(), "{key:?} in {lang:?}");
            }
        }
    }

    #[test]
    fn all_lists_every_key_once() {
        // `tr` matches every key exhaustively, so the compiler checks the
        // match; this checks that `ALL` has no duplicate.
        let mut seen = std::collections::HashSet::new();
        for key in Key::ALL {
            assert!(seen.insert(format!("{key:?}")), "duplicate {key:?}");
        }
    }

    #[test]
    fn french_uses_the_typography_of_the_language() {
        // No straight apostrophe, and no ordinary space before : ; ? !
        // (a no-break space is used instead).
        for key in Key::ALL {
            let text = tr(Lang::Fr, key);
            assert!(!text.contains('\''), "{key:?} has a straight apostrophe");
            for mark in [" :", " ;", " ?", " !"] {
                assert!(!text.contains(mark), "{key:?} has an ordinary space before a mark");
            }
        }
    }

    fn every_reason() -> Vec<Reason> {
        vec![
            Reason::CannotRead("denied".into()),
            Reason::NotEncore,
            Reason::EncryptedFormat("ZBOT".into()),
            Reason::NoMeasures,
            Reason::ConverterCrashed,
            Reason::CannotWrite {
                path: "out/a.pdf".into(),
                error: "denied".into(),
            },
            Reason::CannotMakeTemp("full".into()),
            Reason::Issue {
                measure: 4,
                staff: 2,
                detail: "a quarter lasts 240 ticks".into(),
            },
            Reason::MoreIssues(7),
            Reason::MuseScoreFailed {
                output: "a.pdf".into(),
                code: Some(40),
            },
            Reason::MuseScoreFailed {
                output: "a.pdf".into(),
                code: None,
            },
            Reason::MuseScoreTimeout {
                output: "a.pdf".into(),
                seconds: 300,
            },
            Reason::MuseScoreNotRun {
                path: "mscore".into(),
                error: "not found".into(),
            },
            Reason::KeptAll,
            Reason::StoppedBeforeExport,
            Reason::SameOutputName("a.enc".into()),
        ]
    }

    fn every_run_error() -> Vec<RunError> {
        vec![
            RunError::MuseScoreMissing(None),
            RunError::MuseScoreMissing(Some("/x/mscore".into())),
            RunError::Io(std::io::Error::other("denied")),
            RunError::NoScores("/x/in".into()),
            RunError::Crashed,
        ]
    }

    #[test]
    fn every_reason_is_written_in_both_languages_and_keeps_its_details() {
        for r in every_reason() {
            let (en, fr) = (reason(Lang::En, &r), reason(Lang::Fr, &r));
            assert!(!en.is_empty() && !fr.is_empty(), "{r:?}");
            assert_ne!(en, fr, "{r:?} is not translated");
        }
        let issue = Reason::Issue {
            measure: 4,
            staff: 2,
            detail: "D".into(),
        };
        assert_eq!(reason(Lang::En, &issue), "measure 4, staff 2: D");
        assert_eq!(reason(Lang::Fr, &issue), "mesure 4, portée 2\u{a0}: D");
        let timeout = Reason::MuseScoreTimeout {
            output: "o.pdf".into(),
            seconds: 300,
        };
        assert!(reason(Lang::En, &timeout).contains("300") && reason(Lang::Fr, &timeout).contains("300"));
    }

    #[test]
    fn the_french_reasons_follow_the_typography() {
        let reasons = every_reason();
        let errors = every_run_error();
        let texts = reasons
            .iter()
            .map(|r| reason(Lang::Fr, r))
            .chain(errors.iter().map(|e| run_error(Lang::Fr, e)));
        for text in texts {
            assert!(!text.contains('\''), "straight apostrophe in: {text}");
            for mark in [" :", " ;", " ?", " !"] {
                assert!(!text.contains(mark), "ordinary space before a mark in: {text}");
            }
        }
    }

    #[test]
    fn a_missing_musescore_says_where_to_get_it_and_that_it_is_free() {
        for error in [
            RunError::MuseScoreMissing(None),
            RunError::MuseScoreMissing(Some("/x/mscore".into())),
        ] {
            let en = run_error(Lang::En, &error);
            assert!(
                en.contains(crate::info::MUSESCORE_URL) && en.contains("free and open source"),
                "{en}"
            );
            let fr = run_error(Lang::Fr, &error);
            assert!(
                fr.contains(crate::info::MUSESCORE_URL) && fr.contains("gratuit et libre"),
                "{fr}"
            );
        }
        assert!(run_error(Lang::En, &RunError::MuseScoreMissing(Some("/x/mscore".into()))).contains("/x/mscore"));
    }

    #[test]
    fn run_errors_are_written_in_both_languages() {
        for e in every_run_error() {
            assert_ne!(run_error(Lang::En, &e), run_error(Lang::Fr, &e), "{e:?}");
        }
    }
}
