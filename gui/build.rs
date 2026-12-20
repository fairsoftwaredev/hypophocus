//! On Windows, puts the app icon and the name "HypoPhocus" into
//! hypophocus-app.exe [shown in Explorer and the taskbar]. Does nothing
//! when building on other systems.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    windows_icon();
}

#[cfg(windows)]
fn windows_icon() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico")
        .set("ProductName", "HypoPhocus")
        .set("FileDescription", "HypoPhocus");
    res.compile().expect("could not add the icon to the .exe");
}

#[cfg(not(windows))]
fn windows_icon() {}
