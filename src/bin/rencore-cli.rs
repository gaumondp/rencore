//! The command line of REncore.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(rencore::cli::main(&args));
}
