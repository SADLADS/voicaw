//! A server of today's for one test (`e2e/start-api.mjs`), with today's app as another device.
//! On Linux: GitHub's Windows builds don't have the server's packages.

pub(crate) mod chats;

use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use futures::executor::block_on;
use serde_json::{Value, json};

use crate::account::{LogIn, Session, Trouble, log_in};

use crate::server::{Place, Server};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

pub(crate) struct Throwaway {
    process: Child,
    pub(crate) port: u16,
    files: u16,
}

impl Drop for Throwaway {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Once it answers. None if it ended: something else had taken a port.
fn run(port: u16, files: u16) -> Option<Child> {
    let mut process = Command::new("node")
        .arg("e2e/start-api.mjs")
        .current_dir(ROOT)
        .env("NODE_NO_WARNINGS", "1")
        .env("E2E_API_PORT", port.to_string())
        .env("E2E_S3_PORT", files.to_string())
        // It lets people into calls, though nothing's there that would carry their sound.
        .env("LIVEKIT_URL", "ws://127.0.0.1:9")
        .env("LIVEKIT_API_KEY", "test")
        .env("LIVEKIT_API_SECRET", "a secret of nobody's, for tests only")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let since = Instant::now();
    while block_on(server(port).get("config").done()).is_err() {
        if process.try_wait().unwrap().is_some() {
            return None;
        }
        assert!(since.elapsed() < Duration::from_secs(30), "the server doesn't start");
        sleep(Duration::from_millis(50));
    }
    Some(process)
}

/// A device where nobody's logged in.
fn server(port: u16) -> Server {
    let api = format!("http://127.0.0.1:{port}/api/");
    let place = Place::new(&api, &format!("ws://127.0.0.1:{port}/")).unwrap();
    Server::new(place, None).unwrap()
}

impl Throwaway {
    pub(crate) fn start() -> Self {
        let try_one = || {
            // Two at once, so they're different. Another test may take one before the server does.
            let free = [(); 2].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
            let [port, files] = free.map(|taken| taken.local_addr().unwrap().port());
            Some(Self { process: run(port, files)?, port, files })
        };
        (0..10).find_map(|_| try_one()).expect("a server")
    }

    pub(crate) fn stop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }

    /// In the same place, but knowing nobody.
    pub(crate) fn start_again(&mut self) {
        self.stop();
        self.process = run(self.port, self.files).expect("its ports are its own");
    }

    pub(crate) fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// A device where nobody's logged in.
    pub(crate) fn server(&self) -> Server {
        server(self.port)
    }

    pub(crate) fn terms(&self) -> String {
        let config: Value = block_on(self.server().get("config").send()).unwrap();
        config["termsVersion"].as_str().unwrap().to_owned()
    }

    pub(crate) fn today(&self, what: &str, input: Value) -> Value {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/throwaway/today.mjs");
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

    pub(crate) fn register(&self, username: &str, password: &str) {
        let user = json!({ "username": username, "password": password, "terms": self.terms() });
        self.today("register", user);
    }

    /// What today's app gets when it logs in: the keys, or null.
    pub(crate) fn todays_keys(&self, username: &str, password: &str) -> Value {
        let input = json!({ "username": username, "password": password });
        self.today("login", input)["keys"]["public"].clone()
    }

    /// Logs in on a device of its own.
    pub(crate) fn log_in(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(Server, Session), Trouble> {
        let server = self.server();
        match block_on(log_in(&server, username, password))? {
            LogIn::Done(session) => {
                server.set_login(Some(session.login.clone()));
                Ok((server, *session))
            }
            LogIn::TwoFactor(_) => panic!("it asks for a code"),
        }
    }
}
