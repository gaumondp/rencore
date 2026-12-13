//! The window: drop a file or a folder, choose where the results go, convert.
//!
//! The conversion runs in a thread. The window gets progress messages
//! through a channel, and answers "this file exists" questions through a
//! reply channel while the thread waits.
//!
//! The look is flat on purpose: one accent colour taken from the logo, plain
//! cards with a thin border, no gradients and no shadows.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{self, Align, Color32, CornerRadius, Layout, RichText, Stroke, vec2};

use crate::batch::{self, Format, Job, Report, RunError, Status, find_musescore};
use crate::convert::Options;
use crate::i18n::{Key, Lang, reason, run_error, tr};
use crate::info;

#[cfg(feature = "screenshot")]
mod screenshot;

/// The program's icon: rounded square with a transparent background.
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

/// The blue of the logo's background (its lighter, top-left tone). It is the
/// colour of the buttons and of the selected items, on both themes.
const BLUE: Color32 = Color32::from_rgb(58, 62, 140);
/// Main text and secondary text, for the light and the dark theme. The light
/// text is nearly black on white, the dark text nearly white on navy: both
/// well above the contrast WCAG asks for (4.5 to 1).
const TEXT_LIGHT: Color32 = Color32::from_rgb(14, 16, 32);
const TEXT_MUTED_LIGHT: Color32 = Color32::from_rgb(58, 62, 88);
const TEXT_DARK: Color32 = Color32::from_rgb(242, 244, 252);
const TEXT_MUTED_DARK: Color32 = Color32::from_rgb(184, 190, 216);

/// A lighter tone of it for links and small text on the dark theme.
const BLUE_LIGHT: Color32 = Color32::from_rgb(150, 158, 240);

/// Size of the window when it opens: tall enough for the page at its tallest,
/// when MuseScore is missing and its help is shown.
const WINDOW_SIZE: [f32; 2] = [940.0, 800.0];

/// Space between the window edge and the content, left and right.
const PAGE_MARGIN_X: i8 = 28;

/// A decoded picture: RGBA pixels, 8 bits per channel.
struct Picture {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

/// Decodes the program's icon. `None` if the file is not 8-bit RGBA.
fn decode_icon() -> Option<Picture> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(ICON_PNG)).read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buffer.truncate(info.buffer_size());
    Some(Picture {
        rgba: buffer,
        width: info.width,
        height: info.height,
    })
}

/// Opens the window and returns when it is closed. `input` is chosen as the
/// scores to convert.
pub fn run(input: Option<PathBuf>) -> Result<(), String> {
    let icon = decode_icon();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(info::NAME)
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size([800.0, 560.0])
        .with_drag_and_drop(true);
    if let Some(p) = &icon {
        viewport = viewport.with_icon(egui::IconData {
            rgba: p.rgba.clone(),
            width: p.width,
            height: p.height,
        });
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        info::NAME,
        options,
        Box::new(move |cc| {
            apply_style(&cc.egui_ctx);
            #[cfg_attr(not(feature = "screenshot"), allow(unused_mut))]
            let mut app = App::new(&cc.egui_ctx, icon.as_ref(), input);
            #[cfg(feature = "screenshot")]
            if let Some(path) = std::env::var_os("RENCORE_SCREENSHOT") {
                app.prepare_screenshot(&cc.egui_ctx, PathBuf::from(path));
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())
}

/// Flat style for both themes: roomy spacing, soft corners, no shadows. The
/// greys are tinted with the blue of the logo.
fn apply_style(ctx: &egui::Context) {
    for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        ctx.style_mut_of(theme, |style| {
            style.spacing.item_spacing = vec2(10.0, 10.0);
            style.spacing.button_padding = vec2(14.0, 8.0);
            style.spacing.interact_size.y = 32.0;
            for (text_style, size) in [
                (egui::TextStyle::Heading, 18.0),
                (egui::TextStyle::Body, 15.0),
                (egui::TextStyle::Button, 15.0),
                (egui::TextStyle::Small, 13.0),
            ] {
                if let Some(font) = style.text_styles.get_mut(&text_style) {
                    font.size = size;
                }
            }
            // page, card, border, button, hovered button, pressed button, link
            let rgb = |r, g, b| Color32::from_rgb(r, g, b);
            let (page, card, border, button, hovered, pressed, link) = if dark {
                (
                    rgb(15, 16, 36),
                    rgb(24, 26, 54),
                    rgb(46, 50, 94),
                    rgb(38, 41, 82),
                    rgb(48, 52, 102),
                    BLUE,
                    BLUE_LIGHT,
                )
            } else {
                (
                    rgb(240, 242, 249),
                    Color32::WHITE,
                    rgb(212, 216, 232),
                    rgb(230, 233, 246),
                    rgb(218, 223, 243),
                    rgb(196, 202, 236),
                    BLUE,
                )
            };
            let v = &mut style.visuals;
            v.panel_fill = page;
            v.override_text_color = Some(if dark { TEXT_DARK } else { TEXT_LIGHT });
            v.window_fill = card;
            v.faint_bg_color = if dark { rgb(19, 21, 46) } else { rgb(247, 248, 252) };
            v.window_stroke = Stroke::new(1.0, border);
            v.window_corner_radius = CornerRadius::same(14);
            v.window_shadow = egui::Shadow::NONE;
            v.popup_shadow = egui::Shadow::NONE;
            v.hyperlink_color = link;
            // Selected items (the language, a ticked box): the blue of the logo, white text.
            v.selection.bg_fill = BLUE;
            v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
            for (w, fill) in [
                (&mut v.widgets.inactive, button),
                (&mut v.widgets.hovered, hovered),
                (&mut v.widgets.active, pressed),
                (&mut v.widgets.open, hovered),
            ] {
                w.weak_bg_fill = fill;
                w.bg_fill = fill;
            }
            for w in [
                &mut v.widgets.noninteractive,
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                w.corner_radius = CornerRadius::same(8);
            }
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, border);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, link);
        });
    }
}

/// The colour of a drop zone outline when files are held over it, and of the progress bar.
fn accent(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode { BLUE_LIGHT } else { BLUE }
}

/// A flat card: filled, with a thin border and soft corners.
fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(12)
        .inner_margin(20)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Secondary text: dimmer than the main text but still easy to read.
fn muted(ui: &egui::Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(muted_color(ui))
}

fn muted_color(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        TEXT_MUTED_DARK
    } else {
        TEXT_MUTED_LIGHT
    }
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).heading().strong());
}

/// A box that shows a chosen path, or `placeholder` when nothing is chosen.
/// It is outlined in the accent colour while files are held over it.
fn zone(ui: &mut egui::Ui, chosen: Option<&Path>, placeholder: &str, highlight: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), egui::Sense::hover());
    let border = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let (stroke, fill) = if highlight {
        (Stroke::new(2.0, accent(ui)), accent(ui).gamma_multiply(0.12))
    } else {
        (Stroke::new(1.0, border), ui.visuals().faint_bg_color)
    };
    ui.painter().rect(rect, 10, fill, stroke, egui::StrokeKind::Inside);
    let (text, color) = match chosen {
        Some(p) => (p.display().to_string(), ui.visuals().text_color()),
        None => (placeholder.to_string(), muted_color(ui)),
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(16.0, 8.0))), |ui| {
        ui.centered_and_justified(|ui| {
            ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
        });
    });
}

/// A blue block arrow pointing right, from the source to the destination: a
/// thick shaft and a tall head, as high as the width allows.
fn arrow(ui: &mut egui::Ui, size: egui::Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let color = accent(ui);
    let (x0, x1, y) = (rect.left() + 8.0, rect.right() - 8.0, rect.center().y);
    let head_length = 28.0;
    let (shaft, head) = (7.0, 34.0); // half the thickness of the shaft, half the height of the head
    let neck = x1 - head_length;
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(x0, y - shaft),
            egui::pos2(neck, y - shaft),
            egui::pos2(neck, y + shaft),
            egui::pos2(x0, y + shaft),
        ],
        color,
        Stroke::NONE,
    ));
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(x1, y),
            egui::pos2(neck, y - head),
            egui::pos2(neck, y + head),
        ],
        color,
        Stroke::NONE,
    ));
}

/// The main button: filled with the blue of the logo, text centred. When it
/// cannot be used it turns a flat grey-blue instead of fading.
fn primary_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
    let dark = ui.visuals().dark_mode;
    let (fill, text_color) = match (enabled, dark) {
        (true, _) => (BLUE, Color32::WHITE),
        (false, true) => (Color32::from_rgb(34, 37, 72), Color32::from_rgb(128, 133, 172)),
        (false, false) => (Color32::from_rgb(222, 225, 238), Color32::from_rgb(130, 135, 160)),
    };
    let button = egui::Button::new(RichText::new(text).strong().color(text_color))
        .fill(fill)
        .stroke(Stroke::NONE)
        .sense(if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        });
    ui.add_sized([ui.available_width(), 46.0], button).clicked() && enabled
}

/// What the worker thread tells the window.
enum Msg {
    Progress { done: usize, total: usize, file: PathBuf },
    Done(Result<Report, RunError>),
}

/// The most recent progress message of a frame.
#[derive(Default)]
struct Progress {
    latest: Option<(usize, usize, PathBuf)>,
}

/// Reads every pending message. Returns the final result when the run is
/// over: either its own, or an error when the worker ended without one (it
/// panicked), so the window never stays on "Converting" forever.
fn drain(rx: &Receiver<Msg>, progress: &mut Progress) -> Option<Result<Report, RunError>> {
    loop {
        match rx.try_recv() {
            Ok(Msg::Progress { done, total, file }) => progress.latest = Some((done, total, file)),
            Ok(Msg::Done(result)) => return Some(result),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                return Some(Err(RunError::Crashed));
            }
        }
    }
}

enum State {
    Idle,
    Running {
        done: usize,
        total: usize,
        file: PathBuf,
        rx: Receiver<Msg>,
        /// Set by the Stop button; the worker reads it between two files.
        stop: Arc<AtomicBool>,
    },
    Finished(Result<Report, RunError>),
}

/// The theme the user picked: follow the system, or force light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThemeChoice {
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    const ALL: [ThemeChoice; 3] = [Self::System, Self::Light, Self::Dark];

    fn preference(self) -> egui::ThemePreference {
        match self {
            Self::System => egui::ThemePreference::System,
            Self::Light => egui::ThemePreference::Light,
            Self::Dark => egui::ThemePreference::Dark,
        }
    }

    fn key(self) -> Key {
        match self {
            Self::System => Key::ThemeSystem,
            Self::Light => Key::ThemeLight,
            Self::Dark => Key::ThemeDark,
        }
    }
}

struct App {
    lang: Lang,
    theme: ThemeChoice,
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    musicxml: bool,
    pdf: bool,
    mscz: bool,
    /// Replace the files that already exist (otherwise only new files are made).
    overwrite: bool,
    musescore: Option<PathBuf>,
    state: State,
    #[cfg(feature = "screenshot")]
    screenshot: Option<screenshot::Screenshot>,
    logo: Option<egui::TextureHandle>,
    show_about: bool,
}

impl App {
    fn new(ctx: &egui::Context, icon: Option<&Picture>, input: Option<PathBuf>) -> Self {
        let logo = icon.map(|p| {
            let size = [p.width as usize, p.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &p.rgba);
            ctx.load_texture("logo", image, egui::TextureOptions::LINEAR)
        });
        Self {
            lang: Lang::detect(),
            theme: ThemeChoice::System,
            input,
            output: None,
            musicxml: true,
            pdf: false,
            mscz: false,
            overwrite: false,
            musescore: find_musescore(),
            state: State::Idle,
            #[cfg(feature = "screenshot")]
            screenshot: None,
            logo,
            show_about: false,
        }
    }

    fn formats(&self) -> BTreeSet<Format> {
        [
            (self.musicxml, Format::MusicXml),
            (self.pdf, Format::Pdf),
            (self.mscz, Format::Mscz),
        ]
        .into_iter()
        .filter_map(|(on, f)| on.then_some(f))
        .collect()
    }

    fn needs_musescore(&self) -> bool {
        self.pdf || self.mscz
    }

    fn can_convert(&self) -> bool {
        self.input.is_some()
            && self.output.is_some()
            && !self.formats().is_empty()
            && (!self.needs_musescore() || self.musescore.is_some())
    }

    fn start(&mut self, ctx: &egui::Context) {
        let (Some(input), Some(output)) = (self.input.clone(), self.output.clone()) else {
            return;
        };
        let job = Job {
            input,
            output,
            formats: self.formats(),
            overwrite: self.overwrite,
            musescore: self.musescore.clone(),
            export_timeout: std::time::Duration::from_secs(300),
            options: Options::default(),
        };
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        thread::spawn(move || {
            let mut progress = |done, total, file: &Path| {
                let _ = tx.send(Msg::Progress {
                    done,
                    total,
                    file: file.to_path_buf(),
                });
                ctx.request_repaint();
            };
            let result = batch::run(&job, &worker_stop, &mut progress);
            let _ = tx.send(Msg::Done(result));
            ctx.request_repaint();
        });
        self.state = State::Running {
            done: 0,
            total: 0,
            file: PathBuf::new(),
            rx,
            stop,
        };
    }

    /// Reads the messages the worker sent since the last frame.
    fn poll(&mut self) {
        let State::Running {
            done, total, file, rx, ..
        } = &mut self.state
        else {
            return;
        };
        let mut progress = Progress::default();
        let finished = drain(rx, &mut progress);
        if let Some((d, t, f)) = progress.latest {
            (*done, *total, *file) = (d, t, f);
        }
        if let Some(result) = finished {
            self.state = State::Finished(result);
        }
    }

    fn take_dropped(&mut self, ctx: &egui::Context) {
        if !matches!(self.state, State::Idle) {
            return;
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            self.input = Some(path);
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        // Toolbar: language, theme, about. Right aligned, on its own row so it
        // never sits on top of the title.
        // A right-to-left layout alone would take the whole height of the
        // window: it is put in a row.
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(tr(lang, Key::About)).clicked() {
                    self.show_about = true;
                }
                let before = self.theme;
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(format!("{}: {}", tr(lang, Key::Theme), tr(lang, self.theme.key())))
                    .show_ui(ui, |ui| {
                        for choice in ThemeChoice::ALL {
                            ui.selectable_value(&mut self.theme, choice, tr(lang, choice.key()));
                        }
                    });
                if self.theme != before {
                    ui.ctx().set_theme(self.theme.preference());
                }
                for l in [Lang::Fr, Lang::En] {
                    ui.selectable_value(&mut self.lang, l, l.name());
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new((logo.id(), vec2(104.0, 104.0))));
            }
            ui.add_space(8.0);
            ui.vertical(|ui| {
                // Centre the two lines against the logo.
                ui.add_space(22.0);
                ui.label(RichText::new(info::NAME).size(32.0).strong());
                ui.label(muted(ui, tr(lang, Key::Slogan)));
            });
        });
    }

    /// Height of the inside of the two cards, so they are the same size.
    const CARD_BODY_HEIGHT: f32 = 176.0;
    /// Width between the two cards, where the arrow is.
    const ARROW_WIDTH: f32 = 76.0;

    /// The source on the left, an arrow, the destination on the right.
    fn source_and_destination(&mut self, ui: &mut egui::Ui) {
        let col = ((ui.available_width() - Self::ARROW_WIDTH - 2.0 * ui.spacing().item_spacing.x) / 2.0).floor();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(col, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(col);
                self.input_section(ui);
            });
            // About the height of a card: its inside plus the margins and borders.
            arrow(ui, vec2(Self::ARROW_WIDTH, Self::CARD_BODY_HEIGHT + 42.0));
            ui.allocate_ui_with_layout(vec2(col, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(col);
                self.output_section(ui);
            });
        });
    }

    fn input_section(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        card(ui, |ui| {
            ui.set_min_height(Self::CARD_BODY_HEIGHT);
            section_title(ui, tr(lang, Key::Input));
            ui.add_space(4.0);
            let hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
            zone(ui, self.input.as_deref(), tr(lang, Key::DropHere), hovering);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr(lang, Key::ChooseFile)).clicked()
                    && let Some(p) = rfd::FileDialog::new().add_filter("Encore", &["enc", "ENC"]).pick_file()
                {
                    self.input = Some(p);
                }
                if ui.button(tr(lang, Key::ChooseFolder)).clicked()
                    && let Some(p) = rfd::FileDialog::new().pick_folder()
                {
                    self.input = Some(p);
                }
            });
        });
    }

    fn output_section(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        card(ui, |ui| {
            ui.set_min_height(Self::CARD_BODY_HEIGHT);
            section_title(ui, tr(lang, Key::Output));
            ui.add_space(4.0);
            zone(ui, self.output.as_deref(), tr(lang, Key::NothingChosen), false);
            ui.add_space(6.0);
            if ui.button(tr(lang, Key::ChooseOutput)).clicked()
                && let Some(p) = rfd::FileDialog::new().pick_folder()
            {
                self.output = Some(p);
            }
        });
    }

    /// Explains what to do when MuseScore is missing, with the download link.
    fn musescore_help(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let amber = Color32::from_rgb(214, 140, 0);
        egui::Frame::new()
            .fill(amber.gamma_multiply(0.12))
            .stroke(Stroke::new(1.0, amber))
            .corner_radius(10)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(tr(lang, Key::MuseScoreMissing)).strong());
                ui.label(tr(lang, Key::MuseScoreFree));
                ui.hyperlink_to(tr(lang, Key::MuseScoreInstall), info::MUSESCORE_URL);
                ui.label(tr(lang, Key::MuseScoreAfter));
                ui.horizontal(|ui| {
                    if ui.button(tr(lang, Key::SearchAgain)).clicked() {
                        self.musescore = find_musescore();
                    }
                    if ui.button(tr(lang, Key::Browse)).clicked()
                        && let Some(p) = rfd::FileDialog::new().pick_file()
                    {
                        self.musescore = Some(p);
                    }
                });
            });
    }

    fn formats_section(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        card(ui, |ui| {
            section_title(ui, tr(lang, Key::Formats));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.musicxml, tr(lang, Key::FormatMusicXml));
                ui.checkbox(&mut self.pdf, tr(lang, Key::FormatPdf));
                ui.checkbox(&mut self.mscz, tr(lang, Key::FormatMscz));
            });
            if self.needs_musescore() {
                match self.musescore.clone() {
                    Some(p) => {
                        let found = format!("{}: {}", tr(lang, Key::MuseScoreFound), p.display());
                        ui.label(muted(ui, found));
                    }
                    None => self.musescore_help(ui),
                }
            }
            if self.needs_musescore() && !self.musicxml && !self.overwrite {
                ui.label(muted(ui, tr(lang, Key::ReuseNote)));
            }
            ui.separator();
            ui.checkbox(&mut self.overwrite, tr(lang, Key::Overwrite));
            ui.label(muted(ui, tr(lang, Key::OverwriteTip)));
        });
    }

    fn idle_view(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        self.source_and_destination(ui);
        ui.add_space(6.0);
        self.formats_section(ui);
        ui.add_space(10.0);
        if primary_button(ui, tr(lang, Key::Convert), self.can_convert()) {
            let ctx = ui.ctx().clone();
            self.start(&ctx);
        }
        ui.add_space(4.0);
        let credit = format!("{} {}", tr(lang, Key::BasedOn), tr(lang, Key::Thanks));
        ui.label(muted(ui, credit).small());
    }

    fn running_view(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let State::Running {
            done,
            total,
            file,
            stop,
            ..
        } = &self.state
        else {
            return;
        };
        card(ui, |ui| {
            section_title(ui, tr(lang, Key::Converting));
            let fraction = if *total == 0 { 0.0 } else { *done as f32 / *total as f32 };
            ui.add(
                egui::ProgressBar::new(fraction)
                    .text(format!("{done} / {total}"))
                    .fill(accent(ui)),
            );
            ui.add(egui::Label::new(muted(ui, file.display().to_string())).truncate());
            let stopping = stop.load(Ordering::Relaxed);
            let label = tr(lang, if stopping { Key::Stopping } else { Key::Stop });
            if ui.add_enabled(!stopping, egui::Button::new(label)).clicked() {
                stop.store(true, Ordering::Relaxed);
            }
        });
    }

    fn report_view(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let State::Finished(result) = &self.state else {
            return;
        };
        card(ui, |ui| {
            section_title(ui, tr(lang, Key::ReportTitle));
            match result {
                Err(error) => {
                    ui.colored_label(Color32::RED, run_error(lang, error));
                }
                Ok(report) => {
                    if report.stopped {
                        ui.label(tr(lang, Key::StoppedNote));
                    }
                    for (key, status) in [
                        (Key::Converted, Status::Ok),
                        (Key::Warnings, Status::Warning),
                        (Key::Errors, Status::Error),
                        (Key::Skipped, Status::Skipped),
                    ] {
                        ui.label(format!("{}: {}", tr(lang, key), report.count(status)));
                    }
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for r in report.results.iter().filter(|r| r.status != Status::Ok) {
                            ui.label(RichText::new(r.relative.display().to_string()).strong());
                            for note in &r.notes {
                                ui.label(muted(ui, reason(lang, note)));
                            }
                        }
                    });
                    if let Some(log) = &report.log {
                        ui.label(format!("{} {}", tr(lang, Key::LogWritten), log.display()));
                    }
                    if let Some(problem) = &report.log_error {
                        ui.colored_label(Color32::RED, problem);
                    }
                }
            }
        });
        if primary_button(ui, tr(lang, Key::Close), true) {
            self.state = State::Idle;
        }
    }

    /// The "About" window: author, links, origin and licence.
    fn about_window(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        let logo = self.logo.clone();
        let mut open = self.show_about;
        egui::Window::new(tr(lang, Key::About))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.vertical_centered(|ui| {
                    if let Some(logo) = &logo {
                        ui.add(egui::Image::new((logo.id(), vec2(88.0, 88.0))));
                    }
                    ui.label(RichText::new(info::NAME).size(24.0).strong());
                    ui.label(muted(ui, format!("{} {}", tr(lang, Key::Version), info::VERSION)));
                    ui.label(tr(lang, Key::Slogan));
                });
                ui.separator();
                ui.label(RichText::new(tr(lang, Key::Author)).strong());
                ui.label(info::AUTHOR);
                ui.hyperlink_to("GitHub: gaumondp", info::AUTHOR_GITHUB);
                ui.hyperlink_to(tr(lang, Key::ProjectPage), info::REPO_URL);
                ui.hyperlink_to(tr(lang, Key::ReportProblem), info::ISSUES_URL);
                ui.separator();
                ui.label(tr(lang, Key::BasedOn));
                ui.hyperlink_to("Enc2MusicXML", info::ORIGIN_URL);
                ui.label(tr(lang, Key::Thanks));
                ui.separator();
                ui.label(muted(ui, tr(lang, Key::License)));
            });
        self.show_about = open;
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        let ctx = ui.ctx().clone();
        self.take_dropped(&ctx);
        #[cfg(feature = "screenshot")]
        self.step_screenshot(&ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(ui.visuals().panel_fill))
            .show(ui, |ui| self.page(ui));
        if self.show_about {
            self.about_window(&ctx);
        }
    }
}

impl App {
    /// The whole page. The margin is inside the scroll area, so the scroll bar
    /// sits at the window's edge and the content has the same margin on both sides.
    fn page(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(PAGE_MARGIN_X, 22))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.header(ui);
                    ui.add_space(16.0);
                    match &self.state {
                        State::Idle => self.idle_view(ui),
                        State::Running { .. } => self.running_view(ui),
                        State::Finished(_) => self.report_view(ui),
                    }
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_of(rx: &Receiver<Msg>) -> (Option<Result<Report, RunError>>, Progress) {
        let mut progress = Progress::default();
        let finished = drain(rx, &mut progress);
        (finished, progress)
    }

    #[test]
    fn drain_keeps_the_latest_progress_and_waits_for_the_end() {
        let (tx, rx) = mpsc::channel();
        tx.send(Msg::Progress {
            done: 0,
            total: 3,
            file: "a.enc".into(),
        })
        .unwrap();
        tx.send(Msg::Progress {
            done: 1,
            total: 3,
            file: "b.enc".into(),
        })
        .unwrap();
        let (finished, progress) = run_of(&rx);
        assert!(finished.is_none());
        assert_eq!(progress.latest, Some((1, 3, PathBuf::from("b.enc"))));
    }

    #[test]
    fn drain_reports_the_result_when_the_run_ends() {
        let (tx, rx) = mpsc::channel();
        tx.send(Msg::Done(Ok(Report::default()))).unwrap();
        let (finished, _) = run_of(&rx);
        assert!(matches!(finished, Some(Ok(_))));
    }

    #[test]
    fn a_worker_that_vanishes_ends_the_run_with_an_error() {
        let (tx, rx) = mpsc::channel::<Msg>();
        drop(tx); // the thread panicked: nothing will ever be sent
        let (finished, _) = run_of(&rx);
        assert!(matches!(finished, Some(Err(_))));
    }

    #[test]
    fn the_icon_is_a_square_with_transparent_corners() {
        let icon = decode_icon().expect("the icon is 8-bit RGBA");
        assert_eq!((icon.width, icon.height), (512, 512));
        let alpha = |x: usize, y: usize| icon.rgba[(y * icon.width as usize + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0, "the corner is transparent");
        assert_eq!(alpha(256, 256), 255, "the middle is opaque");
    }

    #[test]
    fn the_about_texts_name_the_author_and_link_to_github() {
        assert!(info::AUTHOR_GITHUB.starts_with("https://github.com/gaumondp"));
        assert!(info::REPO_URL.starts_with(info::AUTHOR_GITHUB));
        assert!(info::ISSUES_URL.ends_with("/issues"));
        assert!(!info::AUTHOR.is_empty());
    }

    /// What the page paints in a window of `width` x `height`: the wide boxes
    /// (cards, button) and how far down the content goes.
    struct Painted {
        boxes: Vec<egui::Rect>,
        content_bottom: f32,
    }

    fn paint_page(width: f32, height: f32, setup: impl FnOnce(&mut App)) -> Painted {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, None, None);
        setup(&mut app);
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new())
                .show(ui, |ui| app.page(ui));
        });
        output.textures_delta.clear();
        let boxes: Vec<egui::Rect> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.rect.width() > 150.0 && r.rect.width() < width - 10.0 => Some(r.rect),
                _ => None,
            })
            .collect();
        let content_bottom = boxes.iter().map(|r| r.bottom()).fold(0.0, f32::max);
        Painted { boxes, content_bottom }
    }

    #[test]
    fn the_content_has_the_same_margin_on_both_sides() {
        let painted = paint_page(WINDOW_SIZE[0], WINDOW_SIZE[1], |_| {});
        let left = painted.boxes.iter().map(|r| r.left()).fold(f32::MAX, f32::min);
        let right = painted.boxes.iter().map(|r| r.right()).fold(f32::MIN, f32::max);
        let margin = f32::from(PAGE_MARGIN_X);
        assert!(
            (left - margin).abs() < 1.5,
            "left margin is {left} px, expected {margin}"
        );
        let right_margin = WINDOW_SIZE[0] - right;
        assert!(
            right_margin >= margin - 1.5,
            "the content reaches {right}: right margin is {right_margin} px"
        );
        assert!(
            right_margin <= margin + 20.0,
            "right margin is {right_margin} px, expected about {margin}"
        );
    }

    #[test]
    fn source_and_destination_are_side_by_side_with_an_arrow_between() {
        let painted = paint_page(WINDOW_SIZE[0], WINDOW_SIZE[1], |_| {});
        // The two cards are the two boxes at the top of the page that share a row.
        let mut cards: Vec<&egui::Rect> = painted
            .boxes
            .iter()
            .filter(|r| r.width() > 300.0 && r.width() < 460.0 && r.height() > 150.0)
            .collect();
        cards.sort_by(|a, b| a.left().total_cmp(&b.left()));
        assert!(cards.len() >= 2, "expected two cards, found {}", cards.len());
        let (source, destination) = (cards[0], cards[1]);
        assert!((source.top() - destination.top()).abs() < 1.0, "same row");
        assert!(
            destination.left() - source.right() > 50.0,
            "room for the arrow between them"
        );
        assert!((source.height() - destination.height()).abs() < 1.0, "same height");
    }

    /// Room under the last box for the credit line and the bottom margin.
    const BELOW_LAST_BOX: f32 = 48.0;

    #[test]
    fn everything_fits_in_the_default_window_without_scrolling() {
        let [width, height] = WINDOW_SIZE;
        let painted = paint_page(width, height, |_| {});
        assert!(
            painted.content_bottom + BELOW_LAST_BOX <= height,
            "the page reaches {} px",
            painted.content_bottom
        );
    }

    #[test]
    fn the_page_still_fits_when_the_musescore_help_is_shown() {
        let [width, height] = WINDOW_SIZE;
        let painted = paint_page(width, height, |app| {
            app.pdf = true;
            app.musescore = None;
        });
        assert!(
            painted.content_bottom + BELOW_LAST_BOX <= height,
            "with the MuseScore help the page reaches {} px of {height}",
            painted.content_bottom
        );
    }

    use crate::batch::{FileResult, Reason};

    #[test]
    fn the_running_view_shows_progress_and_a_stop_button_within_the_window() {
        let [width, height] = WINDOW_SIZE;
        let painted = paint_page(width, height, |app| {
            let (_tx, rx) = mpsc::channel();
            app.state = State::Running {
                done: 3,
                total: 10,
                file: "a/b.enc".into(),
                rx,
                stop: Arc::new(AtomicBool::new(false)),
            };
        });
        assert!(!painted.boxes.is_empty(), "the progress card is painted");
        assert!(painted.content_bottom < height);
    }

    #[test]
    fn the_report_view_draws_every_kind_of_result_in_both_languages() {
        let [width, height] = WINDOW_SIZE;
        for lang in [Lang::En, Lang::Fr] {
            let painted = paint_page(width, height, |app| {
                app.lang = lang;
                let result = |status, notes| FileResult {
                    relative: "x.enc".into(),
                    status,
                    notes,
                };
                let report = Report {
                    results: vec![
                        result(Status::Ok, vec![]),
                        result(
                            Status::Warning,
                            vec![Reason::Issue {
                                measure: 2,
                                staff: 1,
                                detail: "d".into(),
                            }],
                        ),
                        result(Status::Error, vec![Reason::NotEncore]),
                        result(Status::Skipped, vec![Reason::KeptAll, Reason::StoppedBeforeExport]),
                    ],
                    stopped: true,
                    log: Some("out/conversion-error.log".into()),
                    log_error: Some("a problem".into()),
                };
                app.state = State::Finished(Ok(report));
            });
            assert!(painted.content_bottom < height, "{lang:?}");
        }
    }

    #[test]
    fn a_run_that_could_not_start_shows_its_error() {
        let [width, height] = WINDOW_SIZE;
        let painted = paint_page(width, height, |app| {
            app.state = State::Finished(Err(RunError::MuseScoreMissing(None)));
        });
        assert!(painted.content_bottom < height);
    }

    #[test]
    fn the_header_takes_a_few_lines_not_the_whole_window() {
        let painted = paint_page(WINDOW_SIZE[0], WINDOW_SIZE[1], |_| {});
        let first_card_top = painted.boxes.iter().map(|r| r.top()).fold(f32::MAX, f32::min);
        // Toolbar row, logo row and spacing: well under a third of the window.
        assert!(first_card_top < 230.0, "the first card starts {first_card_top} px down");
    }
}
