//! What's found out about files before they're sent, for compare/attaching.mjs: a folder for the smaller pictures, then
//! the files. A line of JSON for each.

// What it reads. Whatever goes wrong here is to stop it.
#![allow(clippy::print_stdout, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;
use std::{env, fs};

use serde_json::json;
use voicaw_app::attaching::look;
use voicaw_client::attachment::{Source, is_sound, kind_of};

fn main() -> ExitCode {
    let mut arguments = env::args().skip(1);
    let folder = arguments.next().expect("a folder");
    if folder == voicaw_pdf::ARGUMENT {
        return voicaw_pdf::serve();
    }
    for path in arguments.map(PathBuf::from) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let since = Instant::now();
        let kind = kind_of(&name);
        let known = look(&Source::file(path).unwrap(), kind, &name);
        let took = since.elapsed().as_millis();
        if let Some(small) = &known.small {
            fs::write(Path::new(&folder).join(format!("{name}.small")), small).unwrap();
        }
        println!(
            "{}",
            json!({
                "name": name, "kind": kind, "shape": known.shape, "length": known.length, "pages": known.pages,
                "small": known.small.map(|small| small.len()), "took": took,
                "sound": is_sound(kind, &name),
            })
        );
    }
    ExitCode::SUCCESS
}
