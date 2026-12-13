// The window: no console on Windows, so no terminal appears when it is opened.
// The command line is the separate `rencore-cli` program.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    // A file or folder given on the command line (or dropped on the program's
    // icon on Windows) is chosen as the scores to convert.
    let input = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    if let Err(e) = rencore::gui::run(input) {
        eprintln!("error: {e}");
        std::process::exit(2);
    }
}
