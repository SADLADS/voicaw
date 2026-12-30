//! Pasted links without what follows people around (`services/linkRules.js`, `utils/linkRulesBuiltIn.js`): our own rules, and
//! the server's copy of AdGuard's list, which this device never asks AdGuard for.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use regress::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;
use url::form_urlencoded::byte_serialize;
use voicaw_core::link_cleaner::{
    Param, ParamSpec, ParsedUrl, Pattern, Rule, Rules, clean_links_in_text, parse_param,
};

use crate::device::files;
use crate::server::{Server, heavy};

const FILE: &str = "link-rules.json";
/// How long the server isn't asked again, in milliseconds.
const STAYS: i64 = 12 * 60 * 60 * 1000;

/// Whatever the site.
const EVERYWHERE: [&str; 18] = [
    "/^utm_/", "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "yclid",
    "ttclid", "twclid", "igshid", "mc_cid", "mc_eid", "_hsenc", "_hsmi", "mkt_tok", "_gl",
];
const YOUTUBE: &[&str] = &["youtube.com", "youtu.be"];
const ON_SITES: [(&[&str], &[&str]); 8] = [
    (&["x.com", "twitter.com"], &["s", "t", "a", "ref_src", "ref_url"]),
    (YOUTUBE, &["si", "pp", "feature"]),
    (&["open.spotify.com"], &["si"]),
    (&["instagram.com"], &["igsh"]),
    (&["tiktok.com"], &["_r", "_t", "is_from_webapp", "sender_device", "is_copy_url"]),
    (&["reddit.com"], &["share_id", "rdt"]),
    (&["facebook.com"], &["mibextid", "rdid", "sfnsn"]),
    (&["linkedin.com"], &["trk", "trackingId", "lipi"]),
];
/// What people mean to share of a video, whatever the other rules say.
const KEPT: [&str; 5] = ["v", "t", "list", "index", "start"];

fn built_in() -> Vec<Value> {
    let everywhere = EVERYWHERE.iter().map(|p| json!({ "p": p }));
    let on = |(hosts, names): (&'static [&str], &'static [&str])| {
        names.iter().map(move |p| json!({ "p": p, "h": hosts }))
    };
    let kept = KEPT.iter().map(|p| json!({ "p": p, "h": YOUTUBE, "e": 1 }));
    everywhere.chain(ON_SITES.into_iter().flat_map(on)).chain(kept).collect()
}

/// The list's own, which are JavaScript's.
struct Theirs(Regex);

impl Theirs {
    fn new(source: &str, flags: &str) -> Option<Self> {
        Regex::with_flags(source, flags).ok().map(Self)
    }
}

impl Pattern for Theirs {
    fn test(&self, text: &str) -> bool {
        self.0.find(text).is_some()
    }

    fn parse_url(text: &str) -> Option<ParsedUrl> {
        let url = Url::parse(text).ok()?;
        Some(ParsedUrl {
            protocol: format!("{}:", url.scheme()),
            hostname: url.host_str().unwrap_or_default().to_owned(),
            href: url.into(),
        })
    }
}

/// None if it makes no sense.
fn rule(written: &Value) -> Option<Rule<Theirs>> {
    let hosts = |key: &str| {
        let all = written[key].as_array()?;
        Some(all.iter().filter_map(Value::as_str).map(str::to_owned).collect())
    };
    let param = match parse_param(written["p"].as_str()?) {
        ParamSpec::Any => Param::Any,
        ParamSpec::Regex { source, flags } => Param::Regex(Theirs::new(source, flags)?),
        ParamSpec::Name(name) => Param::Name(name.to_owned()),
    };
    let url = match written["u"].as_str() {
        Some(source) => Some(Theirs::new(source, "i")?),
        None => None,
    };
    let exception = written["e"] == 1;
    Some(Rule { exception, param, hosts: hosts("h"), excluded: hosts("x"), url })
}

fn compiled<'a>(all: impl Iterator<Item = &'a Value>) -> Rules<Theirs> {
    let (keep, remove) = all.filter_map(rule).partition(|rule| rule.exception);
    Rules { remove, keep }
}

/// A server's list, as it last was.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct Kept {
    server: String,
    etag: Option<String>,
    rules: Vec<Value>,
    /// In milliseconds since 1970.
    checked: i64,
}

#[derive(Deserialize)]
struct Answer {
    enabled: bool,
    etag: Option<String>,
    #[serde(default)]
    unchanged: bool,
    list: Option<List>,
}

#[derive(Deserialize)]
struct List {
    rules: Vec<Value>,
}

struct Known {
    kept: Kept,
    rules: Rules<Theirs>,
}

impl Known {
    fn new(kept: Kept) -> Self {
        let rules = compiled(built_in().iter().chain(&kept.rules));
        Self { kept, rules }
    }
}

#[derive(Default)]
struct Inner {
    file: Option<PathBuf>,
    /// Read when it's first needed: most people never do.
    known: Mutex<Option<Known>>,
    is_asking: AtomicBool,
}

/// Copies are the same.
#[derive(Clone, Default)]
pub struct LinkRules(Arc<Inner>);

impl LinkRules {
    /// `folder`: the app's own.
    pub fn new(folder: &Path) -> Self {
        Self(Arc::new(Inner { file: Some(folder.join(FILE)), ..Inner::default() }))
    }

    fn with<T>(&self, does: impl FnOnce(&mut Known) -> T) -> T {
        let mut known = self.0.known.lock().unwrap_or_else(PoisonError::into_inner);
        does(known.get_or_insert_with(|| {
            // What can't be read is asked for again.
            let read = self.0.file.as_deref().and_then(|file| files::read(file).ok().flatten());
            let kept = read.and_then(|json| serde_json::from_slice(&json).ok());
            Known::new(kept.unwrap_or_default())
        }))
    }

    /// The text without tracking in its links, but for those in code.
    pub fn clean(&self, text: &str) -> String {
        self.with(|known| clean_links_in_text(text, &known.rules).into_owned())
    }

    /// Asks the server for its list, if that was long ago. Without an answer it stays as it is. `now`: in milliseconds
    /// since 1970.
    pub async fn refresh(&self, server: &Server, now: i64) {
        if self.0.is_asking.swap(true, Ordering::AcqRel) {
            return;
        }
        let place = server.place().api().as_str().to_owned();
        let (etag, is_new_enough) = self.with(|Known { kept, .. }| {
            let is_its = kept.server == place;
            let age = now - kept.checked;
            (kept.etag.clone().filter(|_| is_its), is_its && (0..STAYS).contains(&age))
        });
        if !is_new_enough {
            let have = etag.map(|etag| byte_serialize(etag.as_bytes()).collect::<String>());
            let path = have.map_or("link-rules".into(), |have| format!("link-rules?have={have}"));
            // Older servers have none.
            if let Ok(answer) = server.get(path).send::<Answer>().await {
                let this = self.clone();
                heavy(move || this.take(answer, place, now)).await;
            }
        }
        self.0.is_asking.store(false, Ordering::Release);
    }

    fn take(&self, answer: Answer, server: String, now: i64) {
        let kept = match answer {
            Answer { enabled: false, .. } => Kept { server, checked: now, ..Kept::default() },
            Answer { unchanged: true, .. } => {
                self.with(|known| Kept { checked: now, ..known.kept.clone() })
            }
            Answer { etag, list: Some(List { rules }), .. } => {
                Kept { server, etag, rules, checked: now }
            }
            // The server doesn't have it yet.
            Answer { list: None, .. } => return,
        };
        // It's kept until the app's closed if it can't be for longer.
        let _ = self.save(&kept);
        // Away from the lock, which pasting waits for.
        let known = Known::new(kept);
        self.with(|before| *before = known);
    }

    fn save(&self, kept: &Kept) -> io::Result<()> {
        let Some(file) = &self.0.file else { return Ok(()) };
        if let Some(folder) = file.parent() {
            files::own_folder(folder)?;
        }
        files::write(file, &serde_json::to_vec(kept)?)
    }
}

#[cfg(test)]
mod tests;
