//! Which games of Steam's are being played (`electron/runningGames.js`, `gameLookup.js`): found on this computer only, by asking
//! nobody.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
#[path = "games/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "games/windows.rs"]
mod system;

/// One that's being played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// Steam's number for it.
    pub app: u64,
    pub name: String,
    pub processes: Vec<u32>,
}

/// One that's installed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct App {
    id: u64,
    name: String,
    /// Where it is, `steamapps/common/` of its library.
    folder: Option<PathBuf>,
}

/// What's running, as far as it can be seen.
#[derive(Debug, Default)]
struct Process {
    id: u32,
    /// As Steam told it.
    app: Option<u64>,
    /// The program, and what it was started with.
    paths: Vec<String>,
    /// The program's name alone, if where it is may not be known: so are games that guard against cheating.
    name: Option<String>,
}

/// What Steam has installed here.
#[derive(Debug, Default)]
pub struct Steam {
    apps: Vec<App>,
    /// By the name of a program, in small letters, which of `apps` it's of.
    programs: HashMap<String, usize>,
}

impl Steam {
    /// Reads Steam's own lists. Waits for the disk.
    pub fn here() -> Self {
        Self::at(&system::places())
    }

    fn at(places: &[PathBuf]) -> Self {
        let mut seen = HashSet::new();
        let mut apps = Vec::new();
        for place in places.iter().filter_map(|it| fs::canonicalize(it).ok()) {
            for library in libraries(&place) {
                if seen.insert(library.clone()) {
                    apps.extend(installed(&library));
                }
            }
        }
        // Only there may it be hidden where a program is.
        let programs = if cfg!(windows) { programs(&apps) } else { HashMap::new() };
        Self { apps, programs }
    }

    /// Those that are being played, each once. Waits for the system.
    pub fn played(&self) -> Vec<Game> {
        if self.apps.is_empty() { Vec::new() } else { self.among(system::processes()) }
    }

    fn among(&self, processes: impl IntoIterator<Item = Process>) -> Vec<Game> {
        let mut games: BTreeMap<u64, Game> = BTreeMap::new();
        for process in processes {
            let told = process.app.and_then(|id| self.apps.iter().find(|app| app.id == id));
            let app = told
                .filter(|app| !is_tool(&app.name))
                .or_else(|| process.paths.iter().find_map(|path| self.with(path)))
                .or_else(|| self.apps.get(*self.programs.get(&process.name?.to_lowercase())?));
            if let Some(app) = app {
                let game = Game { app: app.id, name: app.name.clone(), processes: Vec::new() };
                games.entry(app.id).or_insert(game).processes.push(process.id);
            }
        }
        games.into_values().collect()
    }

    /// Whose folder that's in, also as Wine writes it (`Z:\home\...`).
    fn with(&self, path: &str) -> Option<&App> {
        const GAMES: &str = "/steamapps/common/";
        let path = path.replace('\\', "/").to_lowercase();
        let inside = &path[path.find(GAMES)? + GAMES.len()..];
        let folder = inside.split('/').next()?;
        let is_in = |app: &&App| {
            let its = app.folder.as_deref().and_then(Path::file_name);
            its.is_some_and(|its| its.to_string_lossy().to_lowercase() == folder)
        };
        self.apps.iter().filter(is_in).find(|app| !is_tool(&app.name))
    }
}

/// What games run inside, not a game itself.
fn is_tool(name: &str) -> bool {
    let name = name.to_lowercase();
    ["proton", "steam linux runtime", "steamworks common", "steamvr"]
        .iter()
        .any(|tool| name.starts_with(tool))
}

/// Where Steam keeps games, by its list of those places: with itself, and maybe on other disks.
fn libraries(steam: &Path) -> Vec<PathBuf> {
    let list = read(&steam.join("steamapps/libraryfolders.vdf"));
    let others = list.within("libraryfolders").into_iter().flat_map(|all| &all.0);
    let others = others.filter_map(|(_, one)| match one {
        // As older ones wrote it.
        Value::Text(path) => Some(path.as_str()),
        Value::Within(one) => one.text("path"),
    });
    let others = others.filter(|path| Path::new(path).is_absolute()).map(PathBuf::from);
    [steam.to_owned()].into_iter().chain(others).collect()
}

fn installed(library: &Path) -> Vec<App> {
    let place = library.join("steamapps");
    let files = fs::read_dir(&place).into_iter().flatten().flatten();
    let is_one = |name: &str| {
        let number = name.strip_prefix("appmanifest_").and_then(|it| it.strip_suffix(".acf"));
        number.is_some_and(|it| it.parse::<u64>().is_ok())
    };
    let files = files.filter(|file| file.file_name().to_str().is_some_and(is_one));
    let app = |file: fs::DirEntry| {
        let about = read(&file.path());
        let about = about.within("AppState")?;
        Some(App {
            id: about.text("appid")?.parse().ok()?,
            name: about.text("name").filter(|name| !name.is_empty())?.to_owned(),
            folder: about.text("installdir").map(|it| place.join("common").join(it)),
        })
    };
    files.filter_map(app).collect()
}

/// The programs at the top of each game's folder, and one folder down.
fn programs(apps: &[App]) -> HashMap<String, usize> {
    /// Some have a great many, with nothing to run in them.
    const MOST: usize = 50;
    let mut programs = HashMap::new();
    let games = apps.iter().enumerate().filter(|(_, app)| !is_tool(&app.name));
    for (at, folder) in games.filter_map(|(at, app)| Some((at, app.folder.as_ref()?))) {
        let mut folders = Vec::new();
        let mut look = |folder: &Path, folders: &mut Vec<PathBuf>| {
            for file in fs::read_dir(folder).into_iter().flatten().flatten() {
                let name = file.file_name().to_string_lossy().to_lowercase();
                match file.file_type() {
                    Ok(kind) if kind.is_dir() => folders.push(file.path()),
                    Ok(_) if name.ends_with(".exe") => _ = programs.entry(name).or_insert(at),
                    _ => {}
                }
            }
        };
        look(folder, &mut folders);
        for folder in folders.iter().take(MOST) {
            look(folder, &mut Vec::new());
        }
    }
    programs
}

/// Steam's own way of writing things down: `"key" "text"` and `"key" { ... }`.
#[derive(Debug, Default, PartialEq)]
struct Values(Vec<(String, Value)>);

#[derive(Debug, PartialEq)]
enum Value {
    Text(String),
    Within(Values),
}

enum Part {
    Text(String),
    Open,
    Close,
}

/// Nothing if it can't be read.
fn read(file: &Path) -> Values {
    let written = fs::read(file).unwrap_or_default();
    Values::read(&mut parts(&String::from_utf8_lossy(&written)).into_iter(), 0)
}

fn parts(written: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rest = written.chars();
    while let Some(letter) = rest.next() {
        match letter {
            '{' => parts.push(Part::Open),
            '}' => parts.push(Part::Close),
            '"' => {
                let mut text = String::new();
                while let Some(letter) = rest.next().filter(|it| *it != '"') {
                    // What's after a backslash is only itself.
                    text.extend(if letter == '\\' { rest.next() } else { Some(letter) });
                }
                parts.push(Part::Text(text));
            }
            _ => {}
        }
    }
    parts
}

impl Values {
    /// `depth`: how many it's within. Steam's are a few deep.
    fn read(parts: &mut impl Iterator<Item = Part>, depth: usize) -> Self {
        const DEEPEST: usize = 32;
        let mut values = Vec::new();
        while let Some(part) = parts.next() {
            let key = match part {
                Part::Close => break,
                Part::Open => continue,
                Part::Text(key) => key,
            };
            match parts.next() {
                Some(Part::Text(text)) => values.push((key, Value::Text(text))),
                Some(Part::Open) if depth < DEEPEST => {
                    values.push((key, Value::Within(Self::read(&mut *parts, depth + 1))));
                }
                Some(_) | None => break,
            }
        }
        Self(values)
    }

    /// Newer ones write some keys larger or smaller than older ones.
    fn get(&self, key: &str) -> Option<&Value> {
        self.0.iter().find(|(its, _)| its.eq_ignore_ascii_case(key)).map(|(_, value)| value)
    }

    fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Text(text) => Some(text),
            Value::Within(_) => None,
        }
    }

    fn within(&self, key: &str) -> Option<&Self> {
        match self.get(key)? {
            Value::Within(within) => Some(within),
            Value::Text(_) => None,
        }
    }
}

#[cfg(test)]
mod tests;
