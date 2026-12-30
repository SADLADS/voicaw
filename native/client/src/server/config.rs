//! What a server says of itself to anybody (`/api/config`).

use serde::{Deserialize, Deserializer};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SignUps {
    #[default]
    Open,
    /// Only with an invite.
    Invite,
    /// An admin lets them in, unless they've an invite.
    Request,
}

/// Only what the app has a use for. A server may be older, or say something new: then it's as if it said nothing.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Where pictures and the like are.
    #[serde(deserialize_with = "or_usual")]
    pub s3_endpoint: String,
    /// How long a message may be, in UTF-16 units.
    #[serde(rename = "maxPlaintextLength", deserialize_with = "or_usual_length")]
    pub longest_message: usize,
    /// How many bytes an upload may have, encrypted.
    #[serde(rename = "maxUploadBytes", deserialize_with = "or_usual_upload")]
    pub largest_upload: u64,
    /// It has GIFs to pick from.
    #[serde(rename = "gifsEnabled", deserialize_with = "or_usual")]
    pub has_gifs: bool,
    /// There can be calls.
    #[serde(rename = "voiceEnabled", deserialize_with = "or_usual")]
    pub has_calls: bool,
    #[serde(rename = "signupMode", deserialize_with = "or_usual")]
    pub sign_ups: SignUps,
    /// Somebody who asks to be let in has to say why.
    #[serde(rename = "signupReason", deserialize_with = "is_required")]
    pub needs_reason: bool,
    #[serde(deserialize_with = "or_usual")]
    pub terms_version: Option<String>,
    pub terms_url: String,
    pub privacy_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            s3_endpoint: String::new(),
            longest_message: LONGEST_MESSAGE,
            largest_upload: LARGEST_UPLOAD,
            has_gifs: false,
            has_calls: false,
            sign_ups: SignUps::default(),
            needs_reason: false,
            terms_version: None,
            terms_url: "https://voicaw.com/terms/".into(),
            privacy_url: "https://voicaw.com/privacy/".into(),
        }
    }
}

fn or_usual<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(
    from: D,
) -> Result<T, D::Error> {
    Ok(T::deserialize(Value::deserialize(from)?).unwrap_or_default())
}

/// Today's own.
const LONGEST_MESSAGE: usize = 5000;
const LARGEST_UPLOAD: u64 = 500 * 1024 * 1024;

fn or_usual_length<'de, D: Deserializer<'de>>(from: D) -> Result<usize, D::Error> {
    Ok(usize::deserialize(Value::deserialize(from)?).unwrap_or(LONGEST_MESSAGE))
}

fn or_usual_upload<'de, D: Deserializer<'de>>(from: D) -> Result<u64, D::Error> {
    let said = u64::deserialize(Value::deserialize(from)?).ok();
    Ok(said.filter(|bytes| *bytes > 0).unwrap_or(LARGEST_UPLOAD))
}

fn is_required<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(from)? == "required")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_older_and_newer_servers() {
        let read = |said| serde_json::from_value::<Config>(said).unwrap();
        assert_eq!(read(json!({})), Config::default());
        let said = json!({ "signupMode": "request", "signupReason": "required", "termsVersion": "2026-11-01", "maxPlaintextLength": 9000, "gifsEnabled": true, "more": 1 });
        let config = read(said);
        assert_eq!((config.sign_ups, config.needs_reason), (SignUps::Request, true));
        assert_eq!((config.longest_message, config.has_gifs), (9000, true));
        assert_eq!(read(json!({ "maxPlaintextLength": "long" })).longest_message, 5000);
        for (says, largest) in
            [(json!(7), 7), (json!(0), LARGEST_UPLOAD), (json!("much"), LARGEST_UPLOAD)]
        {
            assert_eq!(read(json!({ "maxUploadBytes": says })).largest_upload, largest);
        }
        assert_eq!(config.terms_version.as_deref(), Some("2026-11-01"));
        assert_eq!(read(json!({ "signupMode": "lottery" })).sign_ups, SignUps::Open);
    }
}
