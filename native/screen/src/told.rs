//! What `voicaw-capture.exe` (`electron/game-capture/helper`) says, a line of JSON each.

use serde::{Deserialize, Deserializer, de::Error as _};

use crate::Unhooked;

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub(crate) enum Told {
    /// The textures that pictures come in from now on.
    Ready {
        #[serde(rename = "gen")]
        set: u32,
        width: u32,
        height: u32,
        /// Good in this process, and closed by the one that says so.
        #[serde(deserialize_with = "numbers")]
        handles: Vec<u64>,
    },
    /// There's a picture in that one, ours until we say otherwise.
    Frame {
        #[serde(rename = "gen")]
        set: u32,
        slot: usize,
    },
    Error {
        code: String,
    },
    /// The game's closed.
    Stopped,
    #[serde(other)]
    Other,
}

/// Too large for JSON's own, so they're written as text.
fn numbers<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u64>, D::Error> {
    let texts = Vec::<String>::deserialize(from)?;
    texts.iter().map(|it| it.parse().map_err(D::Error::custom)).collect()
}

impl Told {
    /// None if it's something else.
    pub(crate) fn read(line: &str) -> Option<Self> {
        serde_json::from_str(line).ok()
    }
}

/// Why, by the code it gives (`gameCaptureFailureKey` in `client/src/voice/gameCapture.js`).
pub(crate) fn why(code: &str) -> Unhooked {
    match code {
        "elevated" => Unhooked::Elevated,
        "hook_not_loaded" | "inject_failed" => Unhooked::Blocked,
        "unsupported_format" | "no_adapter" => Unhooked::Unsupported,
        _ => Unhooked::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_the_helper() {
        let ready = r#"{"event":"ready","gen":2,"width":1920,"height":1080,"format":"bgra","handles":["18446744073709551615","12"]}"#;
        let set = Told::Ready { set: 2, width: 1920, height: 1080, handles: vec![u64::MAX, 12] };
        assert_eq!(Told::read(ready), Some(set));
        let frame = r#"{"event":"frame","gen":2,"slot":3,"timestamp":123456}"#;
        assert_eq!(Told::read(frame), Some(Told::Frame { set: 2, slot: 3 }));
        let error =
            r#"{"event":"error","code":"elevated","message":"The game runs as administrator."}"#;
        assert_eq!(Told::read(error), Some(Told::Error { code: "elevated".into() }));
        let stopped = r#"{"event":"stopped","reason":"game_closed"}"#;
        assert_eq!(Told::read(stopped), Some(Told::Stopped));
        assert_eq!(Told::read(r#"{"event":"log","message":"hello"}"#), Some(Told::Other));
        for wrong in
            ["", "hello", r#"{"event":"ready","gen":1}"#, r#"{"event":"frame","gen":-1,"slot":0}"#]
        {
            assert_eq!(Told::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn says_why() {
        let codes =
            ["elevated", "inject_failed", "hook_not_loaded", "no_adapter", "hook_not_ready"];
        let expected = [
            Unhooked::Elevated,
            Unhooked::Blocked,
            Unhooked::Blocked,
            Unhooked::Unsupported,
            Unhooked::Failed,
        ];
        assert_eq!(codes.map(why), expected);
    }
}
