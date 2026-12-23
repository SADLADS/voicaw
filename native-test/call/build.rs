fn main() {
    // webrtc-sys's Wayland screen sharing uses GLib but doesn't link it itself.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        for lib in ["gio-2.0", "gobject-2.0", "glib-2.0"] {
            println!("cargo:rustc-link-arg=-l{lib}");
        }
    }
}
