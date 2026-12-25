//! What the program shares with the React app, made from the React app's own files.

// How a build script talks to Cargo.
#![allow(clippy::print_stdout)]

mod emoji;
mod strings;
mod themes;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build");
    emoji::generate()?;
    emoji::generate_names()?;
    strings::generate()?;
    themes::generate()
}
