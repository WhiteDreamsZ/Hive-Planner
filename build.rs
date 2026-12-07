// Runs before the app is compiled. On Windows it puts the app icon inside the
// .exe so it shows in Explorer and on the taskbar. Other systems skip it.
fn main() {
    // Only redo this step when the icon files change.
    println!("cargo:rerun-if-changed=icon.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // If the icon can't be added, we still build the app, just without it.
        let _ = embed_resource::compile("icon.rc", embed_resource::NONE);
    }
}
