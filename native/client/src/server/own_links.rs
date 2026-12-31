//! Links to the app's own pages, which open in it (`appPathOf` and `parseChannelLink` in `client/src/utils/guildDisplay.js`).

use std::sync::LazyLock;

use regex::Regex;
use url::Url;

use super::Place;

static PAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^/(?:guild/\d+(?:/\d+)?|invite/[A-Za-z0-9-]+|dm(?:/[^/]+){0,2}|settings(?:/[^/]+)*|developers(?:/applications/\d+)?)/?$")
        .expect("it's one")
});
static CHANNEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(https?://[^/]+)/guild/([0-9]+)/([0-9]+)/?$").expect("it's one")
});

static INVITE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:/invite/|^)([A-Za-z0-9-]{1,32})(/?)$").expect("it's one"));

/// The code of an invite in what's pasted: its link, whatever it's in front of, or only the code.
pub fn invite_code(text: &str) -> Option<&str> {
    let found = INVITE.captures(text.trim())?;
    let is_link = found[0].starts_with('/');
    found.get(1).filter(|_| is_link || found[2].is_empty()).map(|code| code.as_str())
}

impl Place {
    /// `https://app.voicaw.com/guild/12?event=34` as `/guild/12?event=34`.
    pub fn own_page(&self, link: &str) -> Option<String> {
        let url = Url::parse(link).ok()?;
        let is_own = url.origin() == self.api().origin() && PAGE.is_match(url.path());
        is_own.then(|| url[url::Position::BeforePath..].to_owned())
    }

    fn page(&self, path: &str) -> String {
        format!("{}/{path}", self.api().origin().ascii_serialization())
    }

    /// To share for an invite's code.
    pub fn invite_link(&self, code: &str) -> String {
        self.page(&format!("invite/{code}"))
    }

    pub fn guild_link(&self, guild: i64) -> String {
        self.page(&format!("guild/{guild}"))
    }

    pub fn channel_link(&self, guild: i64, channel: i64) -> String {
        self.page(&format!("guild/{guild}/{channel}"))
    }

    /// Where a webhook's messages are sent to.
    pub fn webhook_link(&self, id: &str, token: &str) -> String {
        format!("{}/webhooks/{id}/{token}", self.api().as_str().trim_end_matches('/'))
    }

    /// The guild and the channel in a link to one.
    pub fn own_channel<'a>(&self, link: &'a str) -> Option<(&'a str, &'a str)> {
        let (_, [origin, guild, channel]) = CHANNEL.captures(link)?.extract();
        (origin == self.api().origin().ascii_serialization()).then_some((guild, channel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // guildDisplay.test.js's.
    #[test]
    fn only_the_apps_own_pages_are() {
        let ours = Place::ours();
        let page = |link: &str| ours.own_page(link);
        for path in [
            "/guild/7?event=34",
            "/guild/7/12",
            "/invite/cool-guild",
            "/dm/g/5",
            "/settings/privacy",
            "/dm#x",
        ] {
            assert_eq!(page(&format!("https://app.voicaw.com{path}")).as_deref(), Some(path));
        }
        for link in [
            "https://app.voicaw.com/privacy",
            "https://app.voicaw.com/api/guilds",
            "https://voicaw.com/guild/7",
            "https://example.com/guild/7",
            "not a link",
        ] {
            assert_eq!(page(link), None, "{link}");
        }
        let other =
            Place::new("http://localhost:5199/api/", "ws://localhost:5199/api/socket").unwrap();
        assert_eq!(
            other.own_page("http://localhost:5199/guild/7?event=34").as_deref(),
            Some("/guild/7?event=34")
        );
        assert_eq!(other.own_page("https://app.voicaw.com/guild/7"), None);
    }

    #[test]
    fn an_invites_code_is_found_in_its_link_or_by_itself() {
        let ours = Place::ours();
        let link = ours.invite_link("hTKzmak");
        assert_eq!(link, "https://app.voicaw.com/invite/hTKzmak");
        assert_eq!(ours.guild_link(7), "https://app.voicaw.com/guild/7");
        for text in [&link, " hTKzmak ", "https://chat.example.com/invite/hTKzmak/"] {
            assert_eq!(invite_code(text), Some("hTKzmak"), "{text}");
        }
        for text in ["", "not an invite", "hTKzmak/", "https://example.com/hTKzmak", "a_b"] {
            assert_eq!(invite_code(text), None, "{text}");
        }
        assert_eq!(invite_code(&"a".repeat(33)), None);
    }

    #[test]
    fn a_link_to_a_channel_says_which() {
        let ours = Place::ours();
        assert_eq!(ours.own_channel("https://app.voicaw.com/guild/7/12"), Some(("7", "12")));
        assert_eq!(ours.own_channel("https://app.voicaw.com/guild/7/12/"), Some(("7", "12")));
        assert_eq!(ours.own_channel("https://example.com/guild/7/12"), None);
        assert_eq!(ours.own_channel("https://app.voicaw.com/guild/7"), None);
        assert_eq!(ours.own_channel("https://app.voicaw.com/guild/7/12?x=1"), None);
    }
}
