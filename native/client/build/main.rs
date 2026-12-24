//! What the program shares with the React app, made from the React app's own files.

// How a build script talks to Cargo.
#![allow(clippy::print_stdout)]

mod strings;
mod themes;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build");
    strings::generate()?;
    themes::generate()
}
