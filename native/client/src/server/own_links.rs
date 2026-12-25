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

impl Place {
    /// `https://app.voicaw.com/guild/12?event=34` as `/guild/12?event=34`.
    pub fn own_page(&self, link: &str) -> Option<String> {
        let url = Url::parse(link).ok()?;
        let is_own = url.origin() == self.api().origin() && PAGE.is_match(url.path());
        is_own.then(|| url[url::Position::BeforePath..].to_owned())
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
    fn a_link_to_a_channel_says_which() {
        let ours = Place::ours();
        assert_eq!(ours.own_channel("https://app.voicaw.com/guild/7/12"), Some(("7", "12")));
        assert_eq!(ours.own_channel("https://app.voicaw.com/guild/7/12/"), Some(("7", "12")));
        assert_eq!(ours.own_channel("https://example.com/guild/7/12"), None);
        assert_eq!(ours.own_channel("https://app.voicaw.com/guild/7"), None);
        assert_eq!(ours.own_channel("https://app.voicaw.com/guild/7/12?x=1"), None);
    }
}
