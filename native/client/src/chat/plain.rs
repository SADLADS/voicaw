//! What's in a message besides its text where the server reads along: what a bot sends with it (`MessageEmbeds.jsx`,
//! `MessageFiles.jsx`).

use std::sync::Arc;

use jiff::Timestamp;
use serde::Deserialize;
use serde_json::Value;

use crate::attachment::{Address, safe};
use crate::encryption::Media;

/// Discord's: neither panels nor previews are shown.
const SUPPRESS_EMBEDS: i64 = 1 << 2;
/// How large its icons may be made.
const ICON: (u32, u32) = (12, 128);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plain {
    pub panels: Vec<Panel>,
    /// But for those that a panel shows.
    pub files: Vec<File>,
    /// Nothing's shown for the links in its text.
    pub hides_previews: bool,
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
    /// As the server has them. What it says otherwise than it should is left out.
    pub(super) fn read(embeds: &Value, attachments: &Value, flags: i64) -> Self {
        let each = |list: &Value| list.as_array().cloned().unwrap_or_default();
        let files = each(attachments).into_iter();
        let mut files: Vec<File> = files
            .filter_map(|row| Some(serde_json::from_value::<FileRow>(row).ok()?.into()))
            .collect();
        let hides_previews = flags & SUPPRESS_EMBEDS != 0;
        let panels = if hides_previews { Vec::new() } else { each(embeds) };
        let panels: Vec<_> = panels.iter().map(|embed| Panel::read(embed, &files)).collect();
        let is_shown = |file: &File| {
            let mut shown = panels.iter().flat_map(|panel| [&panel.image, &panel.thumbnail]);
            shown.any(|it| it.as_ref().is_some_and(|it| it.file.url == file.address.url))
        };
        files.retain(|file| !is_shown(file));
        Self { panels, files, hides_previews }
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
        let Plain { panels, files: rest, hides_previews } = Plain::read(&embeds, &files, 0);
        let panel = &panels[0];
        assert_eq!((panel.colour, panel.at), (Some(0x58_65_f2), Some(1_767_323_045_000)));
        assert_eq!(panel.title.as_ref().unwrap().link.as_deref(), Some("https://a.test/"));
        let (icon, size) = panel.author.as_ref().unwrap().icon.as_ref().unwrap();
        assert_eq!((icon.is_ours, *size), (false, Some(128)));
        assert!(panel.image.as_ref().unwrap().is_ours && panel.fields[0].is_inline);
        assert!(panel.site.is_none() && !hides_previews);
        // The picture's shown in the panel already.
        assert_eq!(rest.iter().map(|file| &*file.address.kind).collect::<Vec<_>>(), ["text/plain"]);

        let bare = Plain::read(&embeds, &files, SUPPRESS_EMBEDS);
        assert_eq!((bare.panels.len(), bare.files.len(), bare.hides_previews), (0, 2, true));
        assert_eq!(Plain::read(&Value::Null, &json!("odd"), 0), Plain::default());
    }
}
