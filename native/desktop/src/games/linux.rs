//! From `/proc`: only our own, as others' can't be read.

use std::fs;
use std::path::PathBuf;

use super::Process;

pub fn places() -> Vec<PathBuf> {
    let Some(home) = std::env::home_dir() else { return Vec::new() };
    let places = [
        ".steam/steam",
        ".local/share/Steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        "snap/steam/common/.local/share/Steam",
    ];
    places.map(|place| home.join(place)).into()
}

pub fn processes() -> Vec<Process> {
    let all = fs::read_dir("/proc").into_iter().flatten().flatten();
    let process = |file: fs::DirEntry| {
        let id = file.file_name().to_str()?.parse().ok()?;
        let around = fs::read(file.path().join("environ")).ok()?;
        // Steam tells everything a game starts, also what runs in Proton.
        let told = around.split(|byte| *byte == 0).find_map(|one| {
            let one = std::str::from_utf8(one).ok()?;
            one.strip_prefix("SteamAppId=")
                .or_else(|| one.strip_prefix("SteamGameId="))?
                .parse()
                .ok()
        });
        let started = fs::read(file.path().join("cmdline")).unwrap_or_default();
        let paths = started.split(|byte| *byte == 0).filter(|it| !it.is_empty()).take(4);
        let paths = paths.map(|path| String::from_utf8_lossy(path).into_owned()).collect();
        Some(Process { id, app: told, paths, name: None })
    };
    all.filter_map(process).collect()
}
