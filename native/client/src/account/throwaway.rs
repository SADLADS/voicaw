//! Accounts, against a throwaway server of today's (`e2e/start-api.mjs`), with today's app as their other device.
//! On Linux: GitHub's Windows builds don't have the server's packages.

use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use futures::executor::block_on;
use serde_json::{Map, Value, json};

use crate::account::{self, AuthenticatorSecret, LogIn, Session, SignUp, Trouble};
use crate::encryption::RecoveryCode;
use crate::server::{Kind, Login, NotFound, Place, Server};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const PASSWORD: &str = "correct horse Zoë 🐴";

struct Throwaway {
    process: Child,
    port: u16,
}

impl Drop for Throwaway {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Throwaway {
    fn start() -> Self {
        // Two at once, so they're different.
        let free = [(); 2].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
        let [port, files] = free.map(|taken| taken.local_addr().unwrap().port());
        let process = Command::new("node")
            .arg("e2e/start-api.mjs")
            .current_dir(ROOT)
            .env("NODE_NO_WARNINGS", "1")
            .env("E2E_API_PORT", port.to_string())
            .env("E2E_S3_PORT", files.to_string())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let started = Self { process, port };
        let since = Instant::now();
        while block_on(started.server().get("config").done()).is_err() {
            assert!(since.elapsed() < Duration::from_secs(30), "the server doesn't start");
            sleep(Duration::from_millis(50));
        }
        started
    }

    fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// A device where nobody's logged in.
    fn server(&self) -> Server {
        let api = format!("{}/api/", self.address());
        let place = Place::new(&api, &format!("ws://127.0.0.1:{}/", self.port)).unwrap();
        Server::new(place, None).unwrap()
    }

    fn terms(&self) -> String {
        let config: Value = block_on(self.server().get("config").send()).unwrap();
        config["termsVersion"].as_str().unwrap().to_owned()
    }

    fn today(&self, what: &str, input: Value) -> Value {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/account/today.mjs");
        let done = Command::new("node")
            .args([script, &self.address(), what, &input.to_string()])
            .env("NODE_NO_WARNINGS", "1")
            .stderr(Stdio::inherit())
            .output()
            .unwrap();
        // The last line: libraries write some of their own.
        let said = String::from_utf8(done.stdout).unwrap();
        serde_json::from_str(said.trim().lines().last().unwrap()).unwrap()
    }

    /// What today's app gets when it logs in: the keys, or null.
    fn todays_keys(&self, username: &str, password: &str) -> Value {
        let input = json!({ "username": username, "password": password });
        self.today("login", input)["keys"]["public"].clone()
    }

    /// Logs in on a device of its own.
    fn log_in(&self, username: &str, password: &str) -> Result<(Server, Session), Trouble> {
        let server = self.server();
        match block_on(account::log_in(&server, username, password))? {
            LogIn::Done(session) => {
                server.set_login(Some(session.login.clone()));
                Ok((server, *session))
            }
            LogIn::TwoFactor(_) => panic!("it asks for a code"),
        }
    }
}

fn published(session: &Session) -> Value {
    let keys = session.keys.public().unwrap();
    json!({
        "identityKey": keys.identity,
        "encryptionKey": keys.encryption,
        "encryptionKeySignature": keys.signature,
    })
}

fn wrong_login<T>(result: Result<T, Trouble>) -> bool {
    matches!(result, Err(Trouble::WrongLogin))
}

#[test]
fn a_new_account_and_its_passwords() {
    let throwaway = Throwaway::start();
    let server = throwaway.server();
    let terms = throwaway.terms();
    let new =
        |username, password, terms| SignUp { username, password, invite: "", reason: "", terms };
    let sign_up =
        |new| block_on(account::sign_up(&server, new)).map(|(session, _)| session.account);
    assert_eq!(sign_up(new("nadia", "short", None)), Err(Trouble::PasswordTooShort));
    let refused = sign_up(new("nadia", PASSWORD, None)).unwrap_err();
    assert_eq!(refused.code(), Some("terms"));
    assert_eq!(sign_up(new("a b", PASSWORD, Some(&terms))).unwrap_err().code(), Some("username"));

    let made = block_on(account::sign_up(&server, new("Nadia", PASSWORD, Some(&terms))));
    let (session, code) = made.unwrap();
    assert_eq!(session.account.username, "nadia");
    assert!(session.account.has_recovery_code && session.account.has_accepted_terms);
    server.set_login(Some(session.login.clone()));
    let profile: Value = block_on(server.get("profile").send()).unwrap();
    assert_eq!(profile["id"], session.account.id);
    assert!(matches!(sign_up(new("nadia", PASSWORD, Some(&terms))), Err(Trouble::Server(_))));
    assert_eq!(throwaway.todays_keys("nadia", PASSWORD), published(&session));

    assert!(wrong_login(throwaway.log_in("nadia", "correct horse Zoe 🐴")));
    assert!(wrong_login(throwaway.log_in("nobody", PASSWORD)));
    let (other, again) = throwaway.log_in("NADIA", PASSWORD).unwrap();
    assert_eq!(published(&again), published(&session));

    // A new password logs the other device out.
    let change = |from, to| block_on(account::change_password(&server, "nadia", from, to));
    assert_eq!(change("not the password", "another password"), Err(Trouble::WrongCurrentPassword));
    change(PASSWORD, "another password").unwrap();
    assert!(wrong_login(throwaway.log_in("nadia", PASSWORD)));
    assert_eq!(throwaway.todays_keys("nadia", "another password"), published(&session));
    let gone = block_on(other.get("profile").done()).unwrap_err();
    assert!(gone.is_login_refused(), "{gone:?}");
    block_on(server.get("profile").done()).unwrap();

    // Forgotten: the code opens the keys, once.
    let recover = |code: &RecoveryCode| {
        block_on(account::recover(&throwaway.server(), "nadia", &code.shown(), "a third password"))
    };
    assert!(recover(&RecoveryCode::new()).is_err());
    let recovery = recover(&code).unwrap();
    assert!(!recovery.needs_two_factor);
    throwaway.log_in("nadia", "another password").unwrap();
    let back = block_on(recovery.finish("")).unwrap();
    assert_eq!(published(&back), published(&session));
    assert!(wrong_login(throwaway.log_in("nadia", "another password")));
    assert!(recover(&code).is_err() && recover(&recovery.new_code).is_ok());

    // Another code, then nothing at all.
    let (server, session) = throwaway.log_in("nadia", "a third password").unwrap();
    let code = RecoveryCode::new();
    let saved = account::save_recovery_code(&server, "nadia", "a third password", &code);
    block_on(saved).unwrap();
    assert!(recover(&recovery.new_code).is_err() && recover(&code).is_ok());
    block_on(account::log_out(&server, session.login)).unwrap();
    let gone = block_on(server.get("profile").done()).unwrap_err();
    assert!(gone.is_login_refused(), "{gone:?}");
    let (server, _) = throwaway.log_in("nadia", "a third password").unwrap();
    let no_groups = Map::new();
    let delete = account::delete(&server, "nadia", "a third password", &no_groups, false);
    block_on(delete).unwrap();
    assert!(wrong_login(throwaway.log_in("nadia", "a third password")));
}

#[test]
fn todays_account_with_two_factor() {
    let throwaway = Throwaway::start();
    let code = RecoveryCode::new();
    let made = throwaway.today(
        "register",
        json!({
            "username": "ann", "password": PASSWORD, "recoveryCode": *code.shown(),
            "terms": throwaway.terms(),
        }),
    );
    assert_eq!(made["status"], 201);
    let (server, session) = throwaway.log_in("ann", PASSWORD).unwrap();
    assert_eq!(published(&session), made["keys"]["public"]);

    let secret = AuthenticatorSecret::new();
    let codes = throwaway.today("codes", json!({ "secret": secret.text() }));
    let [now, next] = [&codes[0], &codes[1]].map(|code| code.as_str().unwrap());
    let enable =
        |code| block_on(account::enable_two_factor(&server, "ann", PASSWORD, &secret, code));
    assert_eq!(enable("12345").unwrap_err().code(), Some("two_factor_invalid"));
    let backup_codes = enable(now).unwrap();
    let state = block_on(account::two_factor(&server)).unwrap();
    assert_eq!((state.enabled, state.backup_codes_left as usize), (true, backup_codes.len()));

    let device = throwaway.server();
    let Ok(LogIn::TwoFactor(step)) = block_on(account::log_in(&device, "ann", PASSWORD)) else {
        panic!("it doesn't ask for a code");
    };
    let wrong = block_on(step.finish(now)).map(|_| ()).unwrap_err();
    assert_eq!(wrong.code(), Some("two_factor_invalid"));
    let session = block_on(step.finish(&format!(" {next} "))).unwrap();
    assert_eq!(published(&session), made["keys"]["public"]);
    assert_eq!(session.account.two_factor_failures, 1);
    block_on(account::saw_two_factor_failures(&server)).unwrap();

    let recover = account::recover(&device, "ann", code.plain(), "another password");
    let recovery = block_on(recover).unwrap();
    assert!(recovery.needs_two_factor);
    let without = block_on(recovery.finish("")).map(|_| ()).unwrap_err();
    assert_eq!(without.code(), Some("two_factor_required"));
    let session = block_on(recovery.finish(&backup_codes[0])).unwrap();
    device.set_login(Some(session.login));
    let with = |code| account::new_backup_codes(&device, "ann", "another password", code);
    let codes = block_on(with(&backup_codes[1])).unwrap();
    let off = |code| account::disable_two_factor(&device, "ann", "another password", code);
    assert!(block_on(off(&backup_codes[2])).is_err());
    block_on(off(&codes[0])).unwrap();
    throwaway.log_in("ann", "another password").unwrap();
}

#[test]
fn finding_servers_and_staying_logged_in() {
    let throwaway = Throwaway::start();
    let find = |typed: &str| block_on(Place::find(typed));
    let place = find(&throwaway.address()).unwrap();
    assert_eq!(place.api().as_str(), format!("{}/api/", throwaway.address()));
    assert_eq!(find("not an address"), Err(NotFound::NoAddress));
    assert_eq!(find("http://example.com"), Err(NotFound::NotEncrypted));
    // Encrypted, which this one isn't.
    assert_eq!(find(&format!("localhost:{}", throwaway.port)), Err(NotFound::Unreachable));

    let user = json!({ "username": "ann", "password": PASSWORD, "terms": throwaway.terms() });
    throwaway.today("register", user.clone());
    let (server, session) = throwaway.log_in("ann", PASSWORD).unwrap();
    let mut logins = server.logins();
    block_on(server.get("profile").done()).unwrap();
    assert!(!logins.has_changed().unwrap());

    // Two days old: the server gives another for it.
    let old = throwaway.today("aged", json!({ "token": session.login.token() }));
    let old = Login::read(old.as_str().unwrap()).unwrap();
    server.set_login(Some(old.clone()));
    logins.mark_unchanged();
    let asked = server.get("profile");
    // Not if somebody's logged out by the time it comes.
    server.set_login(None);
    block_on(asked.done()).unwrap();
    assert_eq!(server.login(), None);
    server.set_login(Some(old.clone()));
    block_on(server.get("profile").done()).unwrap();
    let renewed = server.login().unwrap();
    assert!(renewed != old && renewed.session == old.session);
    assert!(logins.has_changed().unwrap());

    drop(throwaway);
    let gone = block_on(server.get("profile").done()).unwrap_err();
    assert_eq!((gone.kind, gone.is_login_refused()), (Kind::Offline, false));
}
