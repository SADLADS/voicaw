use super::*;

/// Steam, with another library, in a folder of its own.
struct Disk(PathBuf);

impl Drop for Disk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Disk {
    fn new(name: &str) -> Self {
        let place =
            std::env::temp_dir().join(format!("voicaw-games-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&place);
        let disk = Self(place);
        let other = disk.0.join("other").display().to_string().replace('\\', "\\\\");
        disk.write(
            "steam/steamapps/libraryfolders.vdf",
            &format!("\"libraryfolders\"\n{{\n\t\"0\" {{ \"path\" \"{other}\" \"apps\" {{ \"10\" \"1\" }} }}\n}}"),
        );
        disk.app("steam", 10, "Birds \\\"of\\\" Prey", "Birds");
        disk.app("steam", 20, "Proton 11.0", "Proton 11.0");
        disk.app("other", 30, "Caves", "caves and more");
        disk.write("steam/steamapps/appmanifest_40.acf", "\"AppState\" { \"appid\" ");
        disk.write(
            "steam/steamapps/appmanifest_x.acf",
            "\"AppState\" { \"appid\" \"50\" \"name\" \"No\" }",
        );
        disk.write("other/steamapps/common/caves and more/bin/CavesClient.exe", "");
        disk
    }

    fn write(&self, name: &str, what: &str) {
        let file = self.0.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, what).unwrap();
    }

    fn app(&self, library: &str, id: u64, name: &str, folder: &str) {
        let about = format!(
            "\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{folder}\"\n}}\n"
        );
        self.write(&format!("{library}/steamapps/appmanifest_{id}.acf"), &about);
    }

    fn steam(&self) -> Steam {
        // The same place by another name is only read once.
        Steam::at(&[self.0.join("steam"), self.0.join("other/../steam"), self.0.join("none")])
    }
}

fn names(steam: &Steam) -> Vec<(u64, &str)> {
    let mut names: Vec<_> = steam.apps.iter().map(|app| (app.id, app.name.as_str())).collect();
    names.sort_unstable();
    names
}

#[test]
fn reads_what_steam_wrote() {
    let disk = Disk::new("read");
    let steam = disk.steam();
    assert_eq!(names(&steam), [(10, "Birds \"of\" Prey"), (20, "Proton 11.0"), (30, "Caves")]);
    assert!(Steam::at(&[]).played().is_empty());
}

#[test]
fn damaged_lists_are_read_as_far_as_they_go() {
    for (written, count) in
        [("", 0), ("\"a\" \"b\" }", 1), ("{ { \"a\"", 0), ("\"a\" { \"b", 1), ("\"a\" }", 0)]
    {
        let read = Values::read(&mut parts(written).into_iter(), 0);
        assert_eq!(read.0.len(), count, "{written}");
    }
    // It ends, however deep.
    Values::read(&mut parts(&"\"a\" { ".repeat(100_000)).into_iter(), 0);
}

#[test]
fn knows_a_game_by_what_runs() {
    let disk = Disk::new("run");
    let steam = disk.steam();
    let started = |id, path: &str| Process { id, paths: vec![path.into()], ..Process::default() };
    let told = |id, app| Process { id, app: Some(app), ..Process::default() };
    let games = steam.among([
        started(1, r"Z:\home\ann\SteamApps\common\BIRDS\birds.exe"),
        told(2, 10),
        started(3, "/mnt/steamapps/common/Caves and More/bin/caves"),
        // What it runs in isn't a game, unless it's told which is in it.
        started(4, "/home/ann/steamapps/common/Proton 11.0/proton"),
        told(5, 20),
        Process { paths: vec!["/x/steamapps/common/birds/run".into()], ..told(6, 20) },
        started(7, "/usr/bin/steam"),
        started(8, "/steamapps/common/"),
        told(9, 0),
    ]);
    let found: Vec<_> = games.iter().map(|it| (it.app, it.processes.as_slice())).collect();
    assert_eq!(found, [(10, &[1, 2, 6][..]), (30, &[3][..])]);
}

#[test]
fn knows_a_guarded_game_by_its_programs_name() {
    let disk = Disk::new("guarded");
    let mut steam = disk.steam();
    steam.programs = programs(&steam.apps);
    let named = |id, name: &str| Process { id, name: Some(name.into()), ..Process::default() };
    let games = steam.among([named(1, "cavesclient.EXE"), named(2, "svchost.exe")]);
    assert_eq!(games.iter().map(|it| &it.processes[..]).collect::<Vec<_>>(), [&[1][..]]);
}

/// The system's own list, with one that says it's a game.
#[cfg(target_os = "linux")]
#[test]
fn sees_one_that_runs() {
    use std::process::Command;

    let disk = Disk::new("sees");
    let mut game = Command::new("sleep").arg("60").env("SteamAppId", "30").spawn().unwrap();
    let played = disk.steam().played();
    game.kill().unwrap();
    game.wait().unwrap();
    // Nothing else here says it's one of these.
    let expected = Game { app: 30, name: "Caves".into(), processes: vec![game.id()] };
    assert_eq!(played, [expected]);
}

/// This test, by where it is.
#[cfg(windows)]
#[test]
fn sees_where_programs_are() {
    let ours = system::processes().into_iter().find(|it| it.id == std::process::id()).unwrap();
    let here = std::env::current_exe().unwrap();
    assert_eq!(ours.paths, [here.display().to_string()]);
}
