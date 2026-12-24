//! What a screen reader gets of the message box on Windows, asked for as Narrator does; `compare/spoken.mjs` checks
//! more of it on Linux. Before: `cargo build --release -p voicaw-app --features drive --example box`.

#[cfg(windows)]
#[path = "spoken/windows.rs"]
mod spoken;

fn main() {
    #[cfg(windows)]
    spoken::check().expect("a screen reader gets all of it");
}
