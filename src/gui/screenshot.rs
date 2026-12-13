//! A picture of the real window, for the README. Built only with
//! `--features screenshot`, so it is not in the program users receive.

use super::*;

/// A request to save a picture of the window and quit (see
/// [`App::prepare_screenshot`]).
pub(super) struct Screenshot {
    pub(super) path: PathBuf,
    frames: u32,
}

impl App {
    /// Fills the window with an example, in English and in the light theme, and
    /// saves a picture of it at `path` before quitting. Started with the
    /// `RENCORE_SCREENSHOT=path.png` environment variable; it makes the picture
    /// of the README, so the picture is the real window.
    pub(super) fn prepare_screenshot(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.lang = Lang::En;
        self.theme = ThemeChoice::Light;
        ctx.set_theme(self.theme.preference());
        self.input = Some(PathBuf::from("/Users/me/Scores/Encore"));
        self.output = Some(PathBuf::from("/Users/me/Scores/Converted"));
        self.musicxml = true;
        self.pdf = true;
        self.musescore = Some(PathBuf::from("/Applications/MuseScore 4.app/Contents/MacOS/mscore"));
        self.screenshot = Some(Screenshot { path, frames: 0 });
    }

    /// Asks for the picture a few frames after the start (so the layout has
    /// settled); the picture is saved and the window closed when it arrives.
    pub(super) fn step_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.screenshot else { return };
        shot.frames += 1;
        ctx.request_repaint();
        if shot.frames == 8 {
            let (path, ctx) = (shot.path.clone(), ctx.clone());
            ctx.clone().request_screenshot(move |image| {
                if let Err(e) = save_png(&path, &image) {
                    eprintln!("cannot save the picture: {e}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                ctx.request_repaint();
            });
        }
    }
}

/// Writes a picture of the window as a PNG file.
fn save_png(path: &Path, image: &egui::ColorImage) -> Result<(), Box<dyn std::error::Error>> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, image.width() as u32, image.height() as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(image.as_raw())?;
    Ok(())
}
