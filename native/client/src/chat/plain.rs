//! What's in a message besides its text where the server reads along: what a bot sends with it (`MessageEmbeds.jsx`,
//! `MessageFiles.jsx`), who's called in it, and who it's from if that's nobody with an account.

use std::sync::Arc;

use jiff::Timestamp;
use serde::Deserialize;
use serde_json::Value;

use super::message::{Message, Row};
use crate::attachment::{Address, safe};
use crate::bots::{Part, rows};
use crate::encryption::{Embed, Media, from_server};
use crate::guilds::Thread;

/// Discord's: neither panels nor previews are shown.
const SUPPRESS_EMBEDS: i64 = 1 << 2;
/// A bot has yet to say what it answers.
const THINKING: i64 = 1 << 7;
/// How large its icons may be made.
const ICON: (u32, u32) = (12, 128);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plain {
    pub panels: Vec<Panel>,
    /// But for those that a panel shows.
    pub files: Vec<File>,
    /// Nothing's shown for the links in its text.
    pub hides_previews: bool,
    /// Its sender's a bot.
    pub is_bots: bool,
    /// Its name is the message's own.
    pub webhook: Option<Webhook>,
    pub calls: Calls,
    /// It's a poll that doesn't say yet who chose what: how many people voted. Only our own votes are here then.
    pub hidden_voters: Option<usize>,
    /// What can be pressed and chosen under it, in rows.
    pub parts: Vec<Vec<Part>>,
    /// It's what came of a bot's command.
    pub used: Option<Used>,
    /// What was started from it.
    pub thread: Option<Arc<Thread>>,
    /// What's shown is made from this again when a part of it changes.
    said: Said,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Webhook {
    pub id: i64,
    /// Each message has the picture it was sent with.
    pub picture: Option<Arc<str>>,
}

impl Webhook {
    pub(super) fn new(id: Option<i64>, picture: Option<&str>) -> Option<Self> {
        let picture = picture.filter(|url| !url.is_empty()).map(Arc::from);
        Some(Self { id: id?, picture })
    }
}

/// The command that was used, and who did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Used {
    /// None if it's nobody with an account.
    pub by: Option<i64>,
    pub by_name: Arc<str>,
    pub command: String,
    /// It's typed, after a "/". Others are picked in a menu.
    pub is_typed: bool,
}

impl Used {
    fn read(of: &Value) -> Option<Self> {
        let text = |name: &str| of[name].as_str().filter(|it| !it.is_empty());
        let by = of["user_id"].as_i64().or_else(|| text("user_id")?.parse().ok());
        let name = if by.is_some() { text("user_username") } else { Some(text("user_name")?) };
        Some(Self {
            by,
            by_name: name.unwrap_or_default().into(),
            command: text("name")?.to_owned(),
            is_typed: of["command_type"].as_i64().is_none_or(|kind| kind == 1),
        })
    }
}

/// Who a message calls that isn't named in its text alone: the server says whether its sender may.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Calls {
    pub everyone: bool,
    pub roles: Vec<i64>,
}

impl Calls {
    fn read(everyone: &Value, roles: &Value) -> Self {
        let roles = roles.as_array().into_iter().flatten().filter_map(Value::as_i64);
        Self {
            everyone: *everyone == true || everyone.as_i64().is_some_and(|it| it != 0),
            roles: roles.collect(),
        }
    }
}

/// As the server has it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Said {
    embeds: Value,
    attachments: Value,
    components: Value,
    flags: i64,
}

/// What's new of a message besides its text. None: that's as it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Update {
    embeds: Option<Value>,
    attachments: Option<Value>,
    components: Option<Value>,
    flags: Option<i64>,
    calls: Option<Calls>,
    hidden_voters: Option<Option<usize>>,
    thread: Option<Option<Arc<Thread>>>,
    /// Of the pages its links lead to.
    pub(super) previews: Option<Vec<Embed>>,
}

impl Update {
    /// Of what the server says has happened to it.
    pub(super) fn heard(body: &Value) -> Self {
        let list = |name: &str| body.get(name).filter(|list| list.is_array()).cloned();
        let calls = body.get("mention_everyone");
        Self {
            embeds: list("embeds"),
            attachments: list("attachments"),
            components: list("components"),
            flags: body["flags"].as_i64(),
            calls: calls.map(|everyone| Calls::read(everyone, &body["mention_roles"])),
            hidden_voters: body.get("hidden_voters").map(voters),
            thread: None,
            previews: body["link_embeds"].as_array().map(|all| from_server(all)),
        }
    }

    pub(super) fn flags(flags: i64) -> Self {
        Self { flags: Some(flags), ..Self::default() }
    }

    /// None: it's gone.
    pub(super) fn thread(thread: Option<Thread>) -> Self {
        Self { thread: Some(thread.map(Arc::new)), ..Self::default() }
    }

    pub(super) fn voters(hidden: Option<usize>) -> Self {
        Self { hidden_voters: Some(hidden), ..Self::default() }
    }
}

fn voters(value: &Value) -> Option<usize> {
    value.as_u64().and_then(|count| usize::try_from(count).ok())
}

/// A part of a message in a frame of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Panel {
    /// Red, green and blue.
    pub colour: Option<u32>,
    pub site: Option<Byline>,
    pub author: Option<Byline>,
    pub title: Option<Byline>,
    /// Markdown, as a message's text.
    pub description: Option<String>,
    pub fields: Vec<Field>,
    pub image: Option<Picture>,
    pub thumbnail: Option<Picture>,
    pub footer: Option<Byline>,
    /// In milliseconds.
    pub at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Byline {
    pub words: String,
    pub link: Option<String>,
    /// And how large it's to be, if that's said.
    pub icon: Option<(Picture, Option<u32>)>,
}

/// Its name and value are markdown too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub value: String,
    /// Up to three of them are side by side.
    pub is_inline: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub file: Media,
    /// It was sent with the message. Another site would learn who looks at it.
    pub is_ours: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub address: Arc<Address>,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Deserialize)]
struct FileRow {
    url: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    content_type: String,
    #[serde(default)]
    size: u64,
    width: Option<u32>,
    height: Option<u32>,
    description: Option<String>,
}

impl From<FileRow> for File {
    fn from(row: FileRow) -> Self {
        let shape = row.width.zip(row.height);
        let address = Address {
            url: row.url,
            key: String::new(),
            is_plain: true,
            nonce: None,
            kind: safe(&row.content_type),
            size: Some(row.size),
            shape: shape.filter(|(width, height)| *width > 0 && *height > 0),
            is_spoiler: false,
            poster: None,
            pages: None,
            length: None,
            voice: None,
            here: None,
        };
        let description = row.description.filter(|it| !it.is_empty());
        Self { address: address.into(), name: row.filename, description }
    }
}

impl Plain {
    pub(super) fn of(row: &Row) -> Self {
        let said = Said {
            embeds: row.embeds.clone(),
            attachments: row.attachments.clone(),
            components: row.components.clone(),
            flags: row.flags,
        };
        Self {
            is_bots: row.sender_bot.is_some_and(|it| it != 0),
            webhook: Webhook::new(row.webhook_id, row.webhook_avatar.as_deref()),
            calls: Calls::read(&row.mention_everyone, &row.mention_roles),
            hidden_voters: row.hidden_voters,
            used: Used::read(&row.interaction),
            thread: Thread::deserialize(&row.thread).ok().map(Arc::new),
            ..Self::read(said)
        }
    }

    /// As it is after that.
    pub(super) fn with(&self, new: &Update) -> Self {
        let said = Said {
            embeds: new.embeds.as_ref().unwrap_or(&self.said.embeds).clone(),
            attachments: new.attachments.as_ref().unwrap_or(&self.said.attachments).clone(),
            components: new.components.as_ref().unwrap_or(&self.said.components).clone(),
            flags: new.flags.unwrap_or(self.said.flags),
        };
        Self {
            is_bots: self.is_bots,
            webhook: self.webhook.clone(),
            calls: new.calls.as_ref().unwrap_or(&self.calls).clone(),
            hidden_voters: new.hidden_voters.unwrap_or(self.hidden_voters),
            used: self.used.clone(),
            thread: new.thread.as_ref().unwrap_or(&self.thread).clone(),
            ..Self::read(said)
        }
    }

    /// What the server says otherwise than it should is left out.
    fn read(said: Said) -> Self {
        let Said { embeds, attachments, components, flags } = &said;
        let each = |list: &Value| list.as_array().cloned().unwrap_or_default();
        let files = each(attachments).into_iter();
        let mut files: Vec<File> = files
            .filter_map(|row| Some(serde_json::from_value::<FileRow>(row).ok()?.into()))
            .collect();
        let hides_previews = *flags & SUPPRESS_EMBEDS != 0;
        let panels = if hides_previews { Vec::new() } else { each(embeds) };
        let panels: Vec<_> = panels.iter().map(|embed| Panel::read(embed, &files)).collect();
        let is_shown = |file: &File| {
            let mut shown = panels.iter().flat_map(|panel| [&panel.image, &panel.thumbnail]);
            shown.any(|it| it.as_ref().is_some_and(|it| it.file.url == file.address.url))
        };
        files.retain(|file| !is_shown(file));
        let parts = rows(components);
        Self { panels, files, hides_previews, parts, said, ..Self::default() }
    }

    fn is_empty_yet(&self) -> bool {
        self.said.flags & THINKING != 0 && self.said.embeds.as_array().is_none_or(Vec::is_empty)
    }
}

impl Message {
    /// A bot will say here what it answers.
    pub fn is_thinking(&self) -> bool {
        self.plain.as_ref().is_some_and(|plain| plain.is_empty_yet())
            && self.body.text().is_none_or(|text| text.is_empty())
    }
}

impl Panel {
    fn read(embed: &Value, files: &[File]) -> Self {
        let text = |value: &Value| value.as_str().filter(|it| !it.is_empty()).map(str::to_owned);
        let number = |value: &Value| value.as_u64().and_then(|it| u32::try_from(it).ok());
        let picture = |url: &Value, width: &Value, height: &Value| {
            let url = text(url)?;
            let is_ours = files.iter().any(|file| file.address.url == url);
            Some(Picture {
                file: Media { url, width: number(width), height: number(height) },
                is_ours,
            })
        };
        let whole = |it: &Value| picture(&it["url"], &it["width"], &it["height"]);
        let byline = |it: &Value, words: &str| {
            let size = number(&it["icon_size"]).map(|size| size.clamp(ICON.0, ICON.1));
            let icon = picture(&it["icon_url"], &Value::Null, &Value::Null);
            Some(Byline {
                words: text(&it[words])?,
                link: text(&it["url"]),
                icon: icon.map(|icon| (icon, size)),
            })
        };
        let field = |field: &Value| Field {
            name: text(&field["name"]).unwrap_or_default(),
            value: text(&field["value"]).unwrap_or_default(),
            is_inline: field["inline"] == true,
        };
        let at = embed["timestamp"].as_str().and_then(|at| at.parse::<Timestamp>().ok());
        Self {
            colour: number(&embed["color"]).filter(|colour| *colour <= 0xff_ffff),
            site: byline(&embed["provider"], "name"),
            author: byline(&embed["author"], "name"),
            title: text(&embed["title"]).map(|words| Byline {
                words,
                link: text(&embed["url"]),
                icon: None,
            }),
            description: text(&embed["description"]),
            fields: embed["fields"].as_array().into_iter().flatten().map(field).collect(),
            image: whole(&embed["image"]),
            thumbnail: whole(&embed["thumbnail"]),
            footer: byline(&embed["footer"], "text"),
            at: at.map(Timestamp::as_millisecond),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_panel_is_read_as_the_server_has_it() {
        let files = json!([
            { "id": "1", "filename": "board.png", "url": "https://files.test/1", "size": 9, "content_type": "image/png", "width": 4, "height": 3 },
            { "id": "2", "filename": "a.txt", "url": "https://files.test/2", "size": 5, "content_type": "text/plain; charset=utf-8" },
            { "filename": "nowhere" },
        ]);
        let embeds = json!([{
            "type": "rich", "title": "Chess", "url": "https://a.test/", "color": 0x58_65_f2, "timestamp": "2026-01-02T03:04:05.000Z",
            "author": { "name": "Ann", "icon_url": "https://a.test/ann.png", "icon_size": 500 },
            "image": { "url": "https://files.test/1", "width": 4, "height": 3 },
            "footer": { "text": "Day 2" }, "provider": {},
            "fields": [{ "name": "White", "value": "**Ann**", "inline": true }],
        }]);
        let said = Said { embeds, attachments: files, ..Said::default() };
        let plain = Plain::read(said);
        let Plain { panels, files: rest, hides_previews, .. } = &plain;
        let panel = &panels[0];
        assert_eq!((panel.colour, panel.at), (Some(0x58_65_f2), Some(1_767_323_045_000)));
        assert_eq!(panel.title.as_ref().unwrap().link.as_deref(), Some("https://a.test/"));
        let (icon, size) = panel.author.as_ref().unwrap().icon.as_ref().unwrap();
        assert_eq!((icon.is_ours, *size), (false, Some(128)));
        assert!(panel.image.as_ref().unwrap().is_ours && panel.fields[0].is_inline);
        assert!(panel.site.is_none() && !*hides_previews);
        // The picture's shown in the panel already.
        assert_eq!(rest.iter().map(|file| &*file.address.kind).collect::<Vec<_>>(), ["text/plain"]);

        // They're hidden, and shown again.
        let bare = plain.with(&Update::flags(SUPPRESS_EMBEDS));
        assert_eq!((bare.panels.len(), bare.files.len(), bare.hides_previews), (0, 2, true));
        assert_eq!(bare.with(&Update::flags(0)), plain);
        let odd = Plain::read(Said { attachments: json!("odd"), ..Said::default() });
        assert!(odd.panels.is_empty() && odd.files.is_empty());
    }

    #[test]
    fn whose_command_it_answers() {
        let used = |of: Value| Used::read(&of);
        let one = used(
            json!({ "name": "roll", "user_id": 4, "user_username": "ann", "command_type": 1 }),
        )
        .unwrap();
        assert_eq!(
            (one.by, &*one.by_name, &*one.command, one.is_typed),
            (Some(4), "ann", "roll", true)
        );
        assert!(
            !used(json!({ "name": "Greet", "user_id": 4, "command_type": 2 })).unwrap().is_typed
        );
        assert_eq!(used(json!({ "name": "roll", "user_name": "Ann" })).unwrap().by, None);
        // A button was pressed, or nobody knows who it was.
        assert!(
            used(json!({ "user_id": 4 })).is_none() && used(json!({ "name": "roll" })).is_none()
        );
    }

    #[test]
    fn what_changes_of_a_message() {
        let calls = |body: Value| Update::heard(&body).calls;
        assert_eq!(calls(json!({ "flags": 4 })), None);
        let called = Calls { everyone: true, roles: vec![3, 5] };
        assert_eq!(calls(json!({ "mention_everyone": 1, "mention_roles": [3, 5] })), Some(called));
        assert_eq!(calls(json!({ "mention_everyone": 0 })), Some(Calls::default()));
        // How many voted, and that the votes themselves are there now.
        let voted = Plain::default().with(&Update::heard(&json!({ "hidden_voters": 2 })));
        assert_eq!(voted.hidden_voters, Some(2));
        assert_eq!(voted.with(&Update::flags(0)).hidden_voters, Some(2));
        assert_eq!(voted.with(&Update::voters(None)).hidden_voters, None);
    }
}
