# REncore — minimal spec

> The Encore converter to MusicXML, PDF and MuseScore written in Rust.

Micro-project. Rust port of [Enc2MusicXML](https://github.com/lvinken/Enc2MusicXML)
(itself based on enc2ly), with a batch mode and a small GUI.
Binary name: `rencore`. The README does not list which test files were used; test scores that are not
redistributable live in `tests/private/`, which Git ignores.

## Goal

Convert folders of Encore (`.enc`) scores to MusicXML, keeping file names and
folder hierarchy. Optional outputs: PDF and MuseScore native (`.mscz`).

## Decisions

| # | Decision |
|---|----------|
| D1 | Language: Rust. One binary, CLI and GUI, macOS and Windows. |
| D2 | GUI: `eframe`/`egui` (drag and drop of files or folders) + `rfd` (folder picker). No web view, no Qt. |
| D3 | License: GPL-3.0-or-later (derivative of GPL code). Credits to Enc2MusicXML and enc2ly in README. |
| D4 | Default output: MusicXML (`.musicxml`). `--pdf` and `--mscz` are optional and added later. |
| D5 | PDF and `.mscz` come from MuseScore's command line applied to the generated MusicXML. MuseScore is not bundled; its path is detected or given by the user. |
| D6 | The reference oracle is the C++ tool (upstream `testdata` and `.ref.xml`). Port first for parity, then fix triplets as a deliberate, tested divergence. |
| D7 | Documentation, code comments, commit messages, log text: English only. UI strings: English and French from v1, kept in one string table per language. |
| D8 | README has an "Origin and thanks" section naming Enc2MusicXML (by lvinken, GitHub), enc2ly (Felipe E. F. de Castro) and go-enc2ly (Han-Wen Nienhuys), with links, and states this project is a port. |

## Behavior

1. Input: a file or a folder. A folder is walked recursively for `*.enc` (case-insensitive).
2. Output root: chosen by the user. For `in/a/b/x.enc`, outputs are `out/a/b/x.musicxml`, `out/a/b/x.pdf`, `out/a/b/x.mscz`. Same base name, same relative path.
3. Existing outputs. One option, "Overwrite the files that already exist" (`--overwrite` on the command line), off by default.
   - Off: only new files are made. A file that already exists is left as it is and counted as skipped. No dialog.
   - On: existing files are replaced.
   Second pass: when only PDF and/or MuseScore is wanted, the MusicXML already in the output tree is used as it is
   (never regenerated); when it is missing, it is made in a temporary file. A reused MusicXML is not checked
   against the `.enc`: if the score changed, delete the old MusicXML or tick MusicXML and overwrite.
   Decided on 2026-12-12, replacing the earlier four-button dialog and the "reuse" checkbox, which users found unclear.
4. One bad file never stops the batch. Each file gets a status: `ok`, `warning` (converted, structural check failed), `error`.
5. Logs. Nothing is logged on success. If at least one file has status `error`, one file is written in the output root:
   `conversion-error-DDMMYYYY-HHMMSS.log` (local time, e.g. `conversion-error-12122026-143015.log`).
   It lists each failed input (relative path) with the reason. Warnings appear in the on-screen report only.
6. On-screen report at the end of the run: counts per status, list of non-ok files with the reason.
7. Structural check after conversion: every measure's total duration equals its time signature. Failing files are `warning`, not silent.
8. Language. The interface is available in English and French from v1. It follows the OS language and can be switched in the app. All documentation, code comments, log content and CLI help are in English.

## Triplet fix (acceptance)

The four reference scores (kept private, not in the repo) import into MuseScore 4 without
"Incomplete measure" errors, and all measure durations match their time signature.
Upstream `testdata` outputs stay identical except where a test documents the change.

## Out of scope for now

Layout fidelity, bundling MuseScore, code signing.

## Planned after v1 (not limits of the format)

Lyrics and nested tuplets are limits of the original C++ tool, not of the `.enc` format, which is documented for both.
They are planned as M8 and M9 once parity and the triplet fix are done. Lyrics: stored per syllable, anchored to the note column,
verse N on voice N-1, later verses carry tick 0 so the anchor decides. Nested tuplets: the ratio is stored per note, so nesting
is inferred from tick positions.

## Milestones

| M | Content | Done when |
|---|---------|-----------|
| M1 | Parse `.enc` | Block and element counts equal the original reader on every private score (`tests/golden.rs`); field-level parity is proven by M2 (identical MusicXML). The original LilyPond-style text dump is not ported. |
| M2 | MusicXML writer | Output equals upstream `*.ref.xml` |
| M3 | Batch + CLI + conflict handling + error log | Recursive run mirrors the tree; conflicts handled; log written only on error |
| M4 | GUI, EN and FR | Source on the left, arrow, destination on the right, formats, overwrite option, progress, report; every string translated |
| M5 | Triplet fix | Acceptance above |
| M6 | PDF and `.mscz` | Added after MusicXML without redoing it |
| M7 | README, CI, release | Public repo, binaries for macOS and Windows |
| M8 | Lyrics | Syllables, hyphens and verses exported; checked on scores that have lyrics |
| M9 | Nested tuplets | Nested groups exported; mixed-value runs resolved from tick positions |

M5 notes (tuplet causes to check first, from the format documentation): the tuplet byte can be zero on an interior or opening member of a marked group;
a dotted note is not a bracket member and the base value is read without dots; some groups are implicit (constant sounding/face ratio, byte zero);
stored ticks are rounded and can fall backwards, so a rest or member must not be dropped by comparing it to a running total.

## Test data

All reference scores live in `tests/private/` (ignored by Git, never published): the upstream Enc2MusicXML test set in `tests/private/upstream/`, other fixtures, and personal scores. Tests that need them are skipped when the folder is absent, so a fresh clone still builds and runs the remaining tests.

## Branding

Logo: `assets/logo.png` (1024x1024, generated with Gemini and supplied by the project owner). It has an opaque light background around the rounded icon. App icons for macOS and Windows will need a version cropped to the rounded square with a transparent background.
