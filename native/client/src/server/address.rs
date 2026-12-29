//! Which server: Voicaw's own, or another that's chosen on the login screen (`client/src/utils/server.js`).

use serde_json::Value;
use url::{Host, Url};

use super::Server;

const OURS: (&str, &str) = ("https://app.voicaw.com/api/", "wss://api.voicaw.com/");

/// Where a server is. Always encrypted, unless it's on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    api: Url,
    socket: Url,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotFound {
    NoAddress,
    /// The password and the login would cross the network in the clear: it's never asked.
    NotEncrypted,
    /// Nothing there, or nothing of ours.
    Unreachable,
}

fn is_this_computer(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// `scheme`: "http" or "ws".
pub(crate) fn is_safe(url: &Url, scheme: &str) -> bool {
    match url.scheme().strip_prefix(scheme) {
        Some("s") => true,
        Some("") => is_this_computer(url),
        _ => false,
    }
}

/// What somebody typed, as the address of a server's API. Without a scheme it's https.
fn read(typed: &str) -> Option<Url> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    let has_scheme = typed.split_once("://").is_some_and(|(scheme, _)| {
        let mut letters = scheme.bytes();
        letters.next().is_some_and(|first| first.is_ascii_alphabetic())
            && letters
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-'))
    });
    let typed = if has_scheme { typed.to_owned() } else { format!("https://{typed}") };
    let mut url = Url::parse(&typed).ok()?;
    let is_plain = url.username().is_empty() && url.password().is_none() && url.has_host();
    if !is_plain || !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let path = url.path().trim_end_matches('/');
    let path = format!("{}/api/", path.strip_suffix("/api").unwrap_or(path));
    url.set_path(&path);
    url.set_query(None);
    url.set_fragment(None);
    Some(url)
}

impl Place {
    /// Voicaw's own.
    pub fn ours() -> Self {
        let url = |text| Url::parse(text).expect("they're addresses");
        Self { api: url(OURS.0), socket: url(OURS.1) }
    }

    /// One that was chosen before. None if it isn't one any more.
    pub fn new(api: &str, socket: &str) -> Option<Self> {
        let (mut api, socket) = (Url::parse(api).ok()?, Url::parse(socket).ok()?);
        if !api.path().ends_with('/') {
            api.set_path(&format!("{}/", api.path()));
        }
        (is_safe(&api, "http") && is_safe(&socket, "ws")).then_some(Self { api, socket })
    }

    pub fn api(&self) -> &Url {
        &self.api
    }

    pub fn socket(&self) -> &Url {
        &self.socket
    }

    /// A websocket is asked for as anything else is.
    pub(super) fn socket_request(&self) -> Url {
        let mut url = self.socket.clone();
        let scheme = url.scheme().replacen("ws", "http", 1);
        // Between these four it always can.
        let _ = url.set_scheme(&scheme);
        url
    }

    pub fn is_ours(&self) -> bool {
        self.api.as_str() == OURS.0
    }

    pub(super) fn is_encrypted(&self) -> bool {
        self.api.scheme() == "https"
    }

    /// What it's called on the login screen: "chat.example.com".
    pub fn name(&self) -> String {
        let host = self.api.host_str().unwrap_or_default();
        self.api.port().map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))
    }

    /// Asks the server at what somebody typed whether it's one of Voicaw.
    pub async fn find(typed: &str) -> Result<Self, NotFound> {
        let api = read(typed).ok_or(NotFound::NoAddress)?;
        if !is_safe(&api, "http") {
            return Err(NotFound::NotEncrypted);
        }
        if api.as_str() == OURS.0 {
            return Ok(Self::ours());
        }
        // Unless it says otherwise. (http and ws, https and wss.)
        let mut socket = api.join("socket").map_err(|_| NotFound::NoAddress)?;
        let scheme = api.scheme().replacen("http", "ws", 1);
        socket.set_scheme(&scheme).map_err(|()| NotFound::NoAddress)?;
        let mut place = Self { api, socket };
        let server = Server::new(place.clone(), None).ok_or(NotFound::Unreachable)?;
        let config: Value = server.get("config").send().await.map_err(|_| NotFound::Unreachable)?;
        if ["signupMode", "termsVersion"].iter().any(|name| config.get(name).is_none()) {
            return Err(NotFound::Unreachable);
        }
        let named = config["websocketUrl"].as_str().and_then(|url| place.api.join(url).ok());
        if let Some(named) = named.filter(|url| is_safe(url, "ws")) {
            place.socket = named;
        }
        Ok(place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_people_type() {
        let typed = |text| read(text).map(String::from);
        for (text, api) in [
            (" chat.example.com ", "https://chat.example.com/api/"),
            ("https://example.com/voicaw/api/?a#b", "https://example.com/voicaw/api/"),
            ("localhost:3000", "https://localhost:3000/api/"),
            ("http://[::1]:3000/", "http://[::1]:3000/api/"),
        ] {
            assert_eq!(typed(text).as_deref(), Some(api), "{text}");
        }
        for wrong in ["", " ", "ftp://example.com", "https://a:b@example.com", "https://", "a b"] {
            assert_eq!(typed(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn unencrypted_only_on_this_computer() {
        let place = |api, socket| Place::new(api, socket).map(|place| place.name());
        assert_eq!(
            place("http://127.0.0.9:1/api", "ws://a.localhost/"),
            Some("127.0.0.9:1".into())
        );
        assert_eq!(place("http://example.com/api/", "wss://example.com/"), None);
        assert_eq!(place("https://example.com/api/", "ws://example.com/"), None);
        assert_eq!(place("https://localhost.example.com/", "ws://localhost.example.com/"), None);
        assert!(Place::ours().is_ours() && Place::ours().is_encrypted());
        assert!(Place::new(OURS.0, OURS.1).is_some());
    }
}
