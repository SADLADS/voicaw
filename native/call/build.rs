fn main() {
    // LiveKit's library uses GLib on Linux without asking for it to be linked.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|system| system == "linux") {
        for library in ["gio-2.0", "gobject-2.0", "glib-2.0"] {
            println!("cargo:rustc-link-lib={library}");
        }
    }
}
