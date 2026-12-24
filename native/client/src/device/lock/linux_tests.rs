use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use futures::executor::block_on;

use super::super::Keeper;
use super::*;
use crate::account::{Account, Session};
use crate::device::Device;
use crate::encryption::Backup;
use crate::server::{Login, Place};

/// A D-Bus and GNOME's keyring for this test only.
struct Desktop {
    folder: PathBuf,
    running: Vec<Child>,
    address: String,
}

impl Drop for Desktop {
    fn drop(&mut self) {
        for child in self.running.iter_mut().rev() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl Desktop {
    fn start(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("voicaw-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        // One that starts no keyring by itself.
        let config = format!(
            "<busconfig><type>session</type><listen>unix:dir={}</listen><policy context='default'>\
             <allow send_destination='*' eavesdrop='true'/><allow eavesdrop='true'/><allow own='*'/>\
             </policy></busconfig>",
            folder.display()
        );
        fs::write(folder.join("bus.conf"), config).unwrap();
        let mut bus = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", folder.join("bus.conf").display()))
            .args(["--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap()).read_line(&mut address).unwrap();
        Self { folder, running: vec![bus], address: address.trim().into() }
    }

    /// The person's keyring, open.
    fn open_keyring(&mut self) {
        let mut keyring = Command::new("gnome-keyring-daemon")
            .args(["--foreground", "--unlock", "--components=secrets"])
            .env("DBUS_SESSION_BUS_ADDRESS", &self.address)
            .env("XDG_DATA_HOME", self.folder.join("keyrings"))
            .env("XDG_RUNTIME_DIR", &self.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        keyring.stdin.take().unwrap().write_all(b"password").unwrap();
        self.running.push(keyring);
        let bus = self.keyring();
        let is_there = || matches!(block_on(bus.open()), Ok(Some(_)));
        for _ in 0..200 {
            if is_there() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the keyring doesn't start");
    }

    fn close_keyring(&mut self) {
        let mut keyring = self.running.pop().unwrap();
        keyring.kill().unwrap();
        keyring.wait().unwrap();
    }

    fn keyring(&self) -> Keyring {
        Keyring::Bus(self.address.clone())
    }

    fn app(&self) -> PathBuf {
        self.folder.join("voicaw")
    }

    fn device(&self) -> Result<Device, Trouble> {
        Device::open(&self.app(), &self.keyring())
    }
}

fn session() -> Session {
    let claims = data_encoding::BASE64URL_NOPAD.encode(br#"{"id":7,"sid":"abc"}"#);
    let account = Account {
        id: 7,
        username: "ann".into(),
        has_recovery_code: true,
        is_pending: false,
        has_accepted_terms: true,
        two_factor_failures: 2,
    };
    let login = Login::read(&format!("x.{claims}.secret")).unwrap();
    Session { account, login, keys: Backup::new().unwrap() }
}

fn is_kept(device: &Device, session: &Session) -> bool {
    let kept = device.session().unwrap();
    kept.is_some_and(|kept| {
        kept.place == Place::ours()
            && kept.session.account == session.account
            && kept.session.login == session.login
            && kept.session.keys.json() == session.keys.json()
    })
}

/// None of the secrets can be read in the app's files, and nobody else can read those.
fn is_private(folder: &Path, session: &Session) {
    let private = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o077 == 0;
    assert!(private(folder));
    for file in fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        assert!(private(&path), "{path:?}");
        let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
        assert!(!text.contains(session.login.token()) && !text.contains("identityKey"), "{path:?}");
    }
}

#[test]
fn stays_logged_in_with_a_keyring() {
    let mut desktop = Desktop::start("keyring");
    desktop.open_keyring();
    let session = session();
    let device = desktop.device().unwrap();
    assert_eq!(device.keeper(), Keeper::System);
    assert!(device.session().unwrap().is_none());
    device.keep_session(&Place::ours(), &session).unwrap();
    is_private(&desktop.app(), &session);
    assert_eq!(fs::read(desktop.app().join("key")).unwrap(), b"v1.system.");
    assert!(is_kept(&desktop.device().unwrap(), &session));

    // Without the keyring nothing's lost, and nothing opens.
    desktop.close_keyring();
    assert!(matches!(desktop.device(), Err(Trouble::KeyringLocked)));
    let gone = desktop.folder.join("gone");
    fs::create_dir(&gone).unwrap();
    for name in ["key", "session"] {
        fs::copy(desktop.app().join(name), gone.join(name)).unwrap();
    }
    // Unless somebody logs in without it.
    let afresh = Device::start_again(&gone, &desktop.keyring()).unwrap();
    assert!(afresh.keeper() == Keeper::File && afresh.session().unwrap().is_none());
    desktop.open_keyring();
    let device = desktop.device().unwrap();
    assert!(is_kept(&device, &session));
    device.forget_session().unwrap();
    device.forget_session().unwrap();
    assert!(desktop.device().unwrap().session().unwrap().is_none());

    // Somebody deletes the key from their keyring: logged out, and it starts afresh.
    device.keep_session(&Place::ours(), &session).unwrap();
    block_on(async {
        let keyring = desktop.keyring().open().await.unwrap().unwrap();
        for item in keyring.search_items(&ours(&desktop.app())).await.unwrap() {
            item.delete(None).await.unwrap();
        }
    });
    let device = desktop.device().unwrap();
    assert!(device.keeper() == Keeper::System && device.session().unwrap().is_none());
}

#[test]
fn stays_logged_in_without_one() {
    let mut desktop = Desktop::start("files");
    let session = session();
    let device = desktop.device().unwrap();
    assert_eq!(device.keeper(), Keeper::File);
    device.keep_session(&Place::ours(), &session).unwrap();
    is_private(&desktop.app(), &session);
    // One that comes later changes nothing.
    desktop.open_keyring();
    let device = desktop.device().unwrap();
    assert!(device.keeper() == Keeper::File && is_kept(&device, &session));

    // Damaged: logged out, not broken.
    let path = desktop.app().join("session");
    let mut bytes = fs::read(&path).unwrap();
    bytes[20] ^= 1;
    fs::write(&path, bytes).unwrap();
    assert!(device.session().unwrap().is_none());
    fs::write(desktop.app().join("key"), "nonsense").unwrap();
    assert_eq!(desktop.device().unwrap().keeper(), Keeper::System);
}

#[test]
fn a_keyring_that_never_answers_holds_nobody_up() {
    let folder = std::env::temp_dir().join(format!("voicaw-silent-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let bus = folder.join("bus");
    let _silent = std::os::unix::net::UnixListener::bind(&bus).unwrap();
    let keyring = Keyring::Bus(format!("unix:path={}", bus.display()));
    let since = std::time::Instant::now();
    assert_eq!(Device::open(&folder.join("voicaw"), &keyring).unwrap().keeper(), Keeper::File);
    assert!(since.elapsed() < 3 * PATIENCE);
    fs::remove_dir_all(&folder).unwrap();
}
