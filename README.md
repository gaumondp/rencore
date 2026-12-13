<p align="center">
  <img src="assets/logo.png" alt="REncore logo" width="160">
</p>

# REncore

> The Encore converter to MusicXML, PDF and MuseScore written in Rust.

REncore turns Encore (`.enc`) scores into MusicXML, PDF and MuseScore files. Give it one score or a whole
folder: the results keep the names and the folder structure of the originals.

<p align="center">
  <img src="assets/screenshot-light.png" alt="The REncore window: the scores on the left, an arrow, the destination on the right, then the formats and the Convert button" width="720">
</p>

## Contents

- [Features](#features)
- [Install](#install)
- [Use the window](#use-the-window)
- [MuseScore: needed for PDF and MuseScore files](#musescore-needed-for-pdf-and-musescore-files)
- [Use the command line](#use-the-command-line)
- [Existing files, logs and second passes](#existing-files-logs-and-second-passes)
- [Known limits](#known-limits)
- [Build and test](#build-and-test)
- [Origin and thanks](#origin-and-thanks)
- [Author and license](#author-and-license)

## Features

**Conversion**

- Reads Encore 5 files (and the older layouts the original tool reads) and writes MusicXML 3.1.
- Converts a single file, or a folder and everything below it, keeping names and folders:
  `scores/a/b/song.enc` becomes `out/a/b/song.musicxml`.
- Optionally makes a PDF and a MuseScore file (`.mscz`) from the MusicXML, using MuseScore.
- Rebuilds tuplet brackets from the durations of the notes. This fixes the unbalanced triplets that made
  some scores fail to import into MuseScore with the original tool.
- Checks every converted score. If what is written would not add up in MuseScore (an "incomplete measure"),
  the file is reported with a warning instead of failing silently.

**Large folders**

- Never stops on a bad file: the other files are converted and the failures are listed.
- Makes PDF and MuseScore files in groups, with one MuseScore process for many files, and stops a MuseScore
  that gets stuck.
- Leaves existing files alone unless you ask to replace them, so a run can be repeated safely.
- Writes an error log, only when a file failed.

**The application**

- A window for everyone: drop a folder, pick a destination, convert. No terminal.
- English and French, light and dark themes (or follow the system).
- A command line for scripts, in the same package.

## Install

Download the zip for your system from the [releases page](https://github.com/gaumondp/rencore/releases).

- **macOS:** open the zip and drag `REncore.app` to your Applications folder. The first time, right-click
  the application and choose "Open" (it is not signed by Apple). It opens like any other application, with
  no terminal.
- **Windows:** unzip, then double-click `rencore.exe`. If Windows warns you, choose "More info", then "Run
  anyway". `rencore.exe` is the window; `rencore-cli.exe` is the command line.

## Use the window

The window shows the source on the left, an arrow, and the destination on the right.

1. Drop an Encore file or a folder on the window, or use "Choose a file…" / "Choose a folder…".
2. Choose the destination folder.
3. Tick the formats you want: MusicXML, PDF, MuseScore.
4. Press "Convert".

While it works, the "Stop" button ends the run after the file in progress. When it is done, the window lists
what was converted, what has a warning, what failed and what was skipped.

By default, only new files are made: a file that already exists in the destination is left as it is. Tick
"Overwrite the files that already exist" to replace them. The "Theme" menu picks the light or dark look (or
follows your system), the language buttons switch between English and Français, and the "About" button shows
the author, the project page and where to report a problem.

## MuseScore: needed for PDF and MuseScore files

MusicXML files need nothing else. PDF and MuseScore files are made by [MuseScore](https://musescore.org/download),
a **free and open-source** music notation program (version 4 is tested).

**If REncore says MuseScore was not found:**

1. Download MuseScore from <https://musescore.org/download> and install it. It is free.
2. Come back to REncore and press "Search again". It looks in the usual places.
3. If MuseScore is installed somewhere unusual, press "Browse…" and choose its program.

On the command line, give the program's location with `--musescore`. REncore starts MuseScore once for a group
of files instead of once per file, which is much faster on a large folder, and it stops a MuseScore that takes
more than five minutes on a file or a group (the files of that group are then retried one by one).

## Use the command line

```
rencore-cli [OPTIONS] <INPUT> <OUTPUT>
```

`INPUT` is an Encore file, or a folder that is searched for `.enc` files. `OUTPUT` is the folder that receives
the results; names and folders are kept.

```sh
# a folder of scores to MusicXML
rencore-cli ~/scores ~/converted

# a PDF and a MuseScore file for each score
rencore-cli --pdf --mscz ~/scores ~/converted

# MusicXML and PDF, replacing what is already there
rencore-cli --musicxml --pdf --overwrite ~/scores ~/converted

# MuseScore installed in an unusual place
rencore-cli --pdf --musescore "/opt/musescore/bin/mscore" ~/scores ~/converted
```

| Option | Meaning |
|--------|---------|
| `--musicxml` | Write MusicXML. This is the default when no format is given. |
| `--pdf` | Write PDF (needs MuseScore). |
| `--mscz` | Write MuseScore files (needs MuseScore). |
| `--overwrite` | Replace the files that already exist. Without it, only new files are made. |
| `--musescore <PATH>` | MuseScore's program, if it is not found automatically. |
| `-h`, `--help` | Show the help. |
| `-V`, `--version` | Show the version. |

Formats can be combined. With only `--pdf` or `--mscz`, the MusicXML files already in `OUTPUT` are used as they are, unless `--overwrite` is given.

The exit code is 0 when no file failed, 1 when a file failed, 2 for a usage error.

## Existing files, logs and second passes

- **Existing files.** Without "Overwrite" (`--overwrite` on the command line), a file that already exists is
  never touched: only new files are made, and the report counts the others as skipped.
- **Error log.** Nothing is logged when all goes well. If a file fails, one log named
  `conversion-error-DDMMYYYY-HHMMSS.log` is written in the destination folder, listing each failed file and why.
  Warnings are shown in the window and on the command line, not in the log.
- **Second pass.** You converted to MusicXML yesterday and now want PDFs? Tick only PDF. The MusicXML files
  already in the destination are used as they are instead of being made again. A MusicXML file used this way
  is not compared with the score: if the score changed, tick "Overwrite" (or delete the old MusicXML) to
  make it again. With "Overwrite" ticked, the PDF is made from the score, not from the old MusicXML. A PDF or
  MuseScore file that is replaced is only replaced when the new one is complete.

## Known limits

- Lyrics are not exported yet.
- Older Encore files saved in the encrypted format (their first bytes are `ZBOT`, `ZBOP` or `ZBO6`) are not read
  yet. They are reported as failed files, never as empty scores. Opening one in Encore and saving it again
  usually gives a file REncore can read.
- Nested tuplets (a tuplet inside a tuplet) are not rebuilt.
- Layout (system breaks, spacing, page size) is not carried over; MusicXML does not hold it well.
- Scores with very many 128th notes can report a warning: a 128th is 7.5 ticks long and MusicXML can only
  count whole ticks here.
- Only the clefs of the first system are written (clef changes are not), and a few rare articulations are ignored.

## Build and test

You need a recent [Rust](https://www.rust-lang.org/tools/install).

```sh
cargo build --release          # target/release/rencore (window) and rencore-cli
cargo test                     # unit and integration tests
cargo build --release --no-default-features   # command line only, no window
packaging/macos/build-app.sh target/release/rencore dist   # REncore.app, on a Mac
```

The picture at the top of this page is made by the program itself, so it is always the real window. A build
with the `screenshot` feature (not part of the releases) fills the window with an example, saves the picture
and quits:

```sh
cargo build --release --features screenshot
RENCORE_SCREENSHOT=assets/screenshot-light.png target/release/rencore
```

## Origin and thanks

REncore is a port to Rust of **[Enc2MusicXML](https://github.com/lvinken/Enc2MusicXML)** by Leon Vinken
([lvinken](https://github.com/lvinken)). Enc2MusicXML in turn builds on **enc2ly** by Felipe E. F. de Castro
and takes ideas from **go-enc2ly** by Han-Wen Nienhuys. Without their work on reading Encore files, this
project would not exist. Thank you.

The rules for rebuilding tuplets come from the public documentation of the Encore file format written for
the Encore importer proposed to MuseScore
([pull request 34129](https://github.com/musescore/MuseScore/pull/34129)).

Enc2MusicXML is copyright (C) 2018 Leon Vinken. If you can, use and support the original too.

## Author and license

By Patrick Gaumond ([gaumondp](https://github.com/gaumondp) on GitHub). To report a problem, open an issue on the
[project page](https://github.com/gaumondp/rencore/issues).

GNU General Public License, version 3 or (at your option) any later version, like the program it is derived
from. See [COPYING](COPYING).
