//! A LiveKit server of a test's own: `VOICAW_LIVEKIT`, or this computer's `~/livekit/livekit-server`.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use voicaw_call::{Call, Events};

const SECRET: &str = "only-for-this-test-and-long-enough";
pub const SOON: Duration = Duration::from_secs(15);

/// Its port, and what it has said.
pub struct Server(Child, pub u16, Arc<Mutex<String>>, String);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Of this computer in its network, where a call comes from: Windows may not carry anything from there to 127.0.0.1.
fn own_address() -> IpAddr {
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    // Nothing's sent: it only finds out which way that would go. Without a network there's only this computer.
    let found = socket.connect("192.0.2.1:9").and_then(|()| socket.local_addr());
    found.map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |it| it.ip())
}

impl Server {
    pub fn start() -> Self {
        // One after another: Windows gives the ports that this one has just looked for to the other test's, and
        // both servers end, or one is taken for the other.
        static STARTING: Mutex<()> = Mutex::new(());
        let _alone = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
        // Another program may still take one before the server asks for it: it ends then.
        let until = Instant::now() + SOON;
        loop {
            // All at once, or they could be the same.
            let [port, tcp, udp] = {
                let tcp = [(); 2].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
                let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
                let [port, tcp] = tcp.each_ref().map(|it| it.local_addr().unwrap().port());
                [port, tcp, udp.local_addr().unwrap().port()]
            };
            let at = own_address();
            let config = format!(
                "port: {port}\nbind_addresses: [127.0.0.1]\nkeys: {{ test: {SECRET} }}\n\
                 rtc: {{ tcp_port: {tcp}, udp_port: {udp}, use_external_ip: false, node_ip: {at} }}\n\
                 logging: {{ level: info, pion_level: warn }}\n"
            );
            let mut server = Self(Self::run(&config), port, Arc::default(), config);
            if server.is_there(until) {
                return server;
            }
            assert!(Instant::now() < until, "the server keeps ending");
        }
    }

    fn run(config: &str) -> Child {
        let program = std::env::var_os("VOICAW_LIVEKIT").map_or_else(
            || std::env::home_dir().unwrap().join("livekit/livekit-server"),
            PathBuf::from,
        );
        let mut run = Command::new(program);
        run.args(["--config-body", config]).stdout(Stdio::null()).stderr(Stdio::piped());
        run.spawn().unwrap()
    }

    /// Waits until it answers. False if it ended instead.
    fn is_there(&mut self, until: Instant) -> bool {
        let (said, mut saying) = (self.2.clone(), self.0.stderr.take().unwrap());
        std::thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(length @ 1..) = saying.read(&mut bytes) {
                let text = String::from_utf8_lossy(&bytes[..length]);
                said.lock().unwrap_or_else(PoisonError::into_inner).push_str(&text);
            }
        });
        while self.0.try_wait().unwrap().is_none() {
            if TcpStream::connect(("127.0.0.1", self.1)).is_ok() {
                return true;
            }
            assert!(Instant::now() < until, "the server doesn't start");
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// Ends it without a word to anyone, and starts one in its place that knows nothing of its calls.
    pub fn start_again(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
        self.0 = Self::run(&self.3);
        assert!(self.is_there(Instant::now() + SOON), "the server ended");
    }

    /// What lets them into the test's call.
    pub fn token(who: &str) -> String {
        let until = SystemTime::now() + Duration::from_secs(600);
        let until = until.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
        let claims = format!(
            r#"{{"iss":"test","sub":"{who}","name":"{who}'s name","exp":{until},"video":{{"roomJoin":true,"room":"test","canPublish":true,"canSubscribe":true}}}}"#
        );
        let encode = |bytes: &[u8]| BASE64_URL_SAFE_NO_PAD.encode(bytes);
        let signed =
            format!("{}.{}", encode(br#"{"alg":"HS256","typ":"JWT"}"#), encode(claims.as_bytes()));
        let mut signature = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        signature.update(signed.as_bytes());
        format!("{signed}.{}", encode(&signature.finalize().into_bytes()))
    }

    pub async fn join(&self, who: &str, key: Option<&[u8; 32]>) -> (Call, Events) {
        self.join_through(self.1, who, key).await
    }

    pub async fn join_through(
        &self,
        port: u16,
        who: &str,
        key: Option<&[u8; 32]>,
    ) -> (Call, Events) {
        let token = Self::token(who);
        let joined = Call::join(&format!("ws://127.0.0.1:{port}"), &token, key).await;
        joined.unwrap_or_else(|error| {
            let said = self.2.lock().unwrap_or_else(PoisonError::into_inner);
            panic!(
                "{who} can't join: {error:?}. The server's port is {}, and it said:\n{said}",
                self.1
            )
        })
    }
}
