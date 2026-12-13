//! Gives the Windows program (the window) its icon.

#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "REncore")
        .set("FileDescription", "REncore, the Encore converter")
        .compile()
        .expect("cannot add the icon to the Windows program");
}

#[cfg(not(windows))]
fn main() {}
