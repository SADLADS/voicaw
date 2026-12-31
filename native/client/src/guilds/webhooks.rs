//! What lets other programs write in a channel (`guild/ChannelWebhooks.jsx`, `server/routes/webhooks.js`).

use data_encoding::BASE64;
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::server::{Failure, Server};

pub const LONGEST_WEBHOOK_NAME: usize = 80;

/// Whoever has its token can write as it, so it's never logged: there's no `Debug`.
#[derive(Clone, Deserialize)]
pub struct Webhook {
    pub id: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub token: String,
    /// Who made it.
    pub user: Option<Maker>,
    /// In seconds.
    pub created_at: i64,
}

#[derive(Clone, Deserialize)]
pub struct Maker {
    pub username: String,
}

/// Another picture for one.
#[derive(Clone)]
pub enum WebhookPicture {
    /// A WebP file, already cut out.
    Cut(Vec<u8>),
    /// All of a GIF, which the server cuts for it to go on moving: from where, and how large, in parts of it.
    Moving(Vec<u8>, [f32; 4]),
}

/// Only what's different.
#[derive(Default)]
pub struct WebhookChange {
    pub name: Option<String>,
    /// The inner None: none any more.
    pub picture: Option<Option<WebhookPicture>>,
}

impl WebhookChange {
    fn said(&self) -> Value {
        let mut said = Map::new();
        if let Some(name) = &self.name {
            said.insert("name".into(), name.as_str().into());
        }
        let data = |kind, file: &[u8]| format!("data:{kind};base64,{}", BASE64.encode(file));
        match &self.picture {
            None => {}
            Some(None) => {
                said.insert("avatar".into(), Value::Null);
            }
            Some(Some(WebhookPicture::Cut(file))) => {
                said.insert("avatar".into(), data("image/webp", file).into());
            }
            Some(Some(WebhookPicture::Moving(file, [x, y, width, height]))) => {
                said.insert("avatar".into(), data("image/gif", file).into());
                let part = json!({ "x": x, "y": y, "width": width, "height": height });
                said.insert("avatarCrop".into(), part);
            }
        }
        said.into()
    }
}

pub async fn ask_webhooks(server: &Server, channel: i64) -> Result<Vec<Webhook>, Failure> {
    server.get(format!("channels/{channel}/webhooks")).send().await
}

pub async fn create_webhook(server: &Server, channel: i64, name: &str) -> Result<Webhook, Failure> {
    server.post(format!("channels/{channel}/webhooks"), &json!({ "name": name })).send().await
}

/// Gives it as it is then.
pub async fn change_webhook(
    server: &Server,
    webhook: &str,
    change: &WebhookChange,
) -> Result<Webhook, Failure> {
    let path = format!("webhooks/{webhook}");
    server.ask(Method::PATCH, path).with(&change.said()).send().await
}

pub async fn delete_webhook(server: &Server, webhook: &str) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("webhooks/{webhook}")).done().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_different_is_said() {
        let said = |name: Option<&str>, picture| {
            WebhookChange { name: name.map(Into::into), picture }.said()
        };
        assert_eq!(said(Some("Films"), None), json!({ "name": "Films" }));
        assert_eq!(said(None, Some(None)), json!({ "avatar": null }));
        let cut = WebhookPicture::Cut(b"abc".to_vec());
        assert_eq!(said(None, Some(Some(cut))), json!({ "avatar": "data:image/webp;base64,YWJj" }));
        let moving = WebhookPicture::Moving(b"abc".to_vec(), [0.25, 0., 0.5, 1.]);
        let part = json!({ "x": 0.25, "y": 0.0, "width": 0.5, "height": 1.0 });
        let gif = json!({ "avatar": "data:image/gif;base64,YWJj", "avatarCrop": part });
        assert_eq!(said(None, Some(Some(moving))), gif);
    }
}
