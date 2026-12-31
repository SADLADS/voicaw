//! Searching a guild: the server does it, as it reads along there.

use serde::Deserialize;
use serde_json::Value;
use url::form_urlencoded::Serializer;

use super::conversation::odd_answer;
use super::reader::Reader;
use super::{Chats, HAS, Message, Result, Wanted, read};

/// Previews and what bots draw, which only the server knows of.
pub const EMBED: u32 = 2;

/// `has:` in a guild, in the order it's offered in.
pub fn has_in_guild() -> impl Iterator<Item = (&'static str, u32)> {
    let [first, others @ ..] = HAS;
    [first, ("embed", EMBED)].into_iter().chain(others)
}

#[derive(Clone, Debug, Default)]
pub struct InGuild {
    /// Of all there are.
    pub count: usize,
    /// Some of them, each with its channel.
    pub messages: Vec<(i64, Message)>,
}

fn asked(guild: i64, wanted: &Wanted, newest_first: bool, after: usize) -> String {
    let ids = |all: &[i64]| all.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let has: Vec<_> =
        has_in_guild().filter(|(_, bit)| wanted.has & bit != 0).map(|(name, _)| name).collect();
    let time = |time: Option<i64>| time.map(|it| it.to_string()).unwrap_or_default();
    let all = [
        ("content", wanted.words.clone()),
        ("author_id", ids(&wanted.by)),
        ("mentions", ids(&wanted.mentions)),
        ("channel_id", ids(&wanted.channels)),
        ("has", has.join(",")),
        ("before_time", time(wanted.before)),
        ("after_time", time(wanted.after)),
        ("sort_order", if newest_first { "desc" } else { "asc" }.to_owned()),
        ("offset", if after == 0 { String::new() } else { after.to_string() }),
    ];
    let said = all.iter().filter(|(_, value)| !value.is_empty());
    let query = Serializer::new(String::new()).extend_pairs(said).finish();
    format!("guilds/{guild}/messages/search?{query}")
}

impl Chats {
    /// The next ones `after` so many, in every channel they can see.
    pub async fn search_guild(
        &self,
        guild: i64,
        wanted: &Wanted,
        newest_first: bool,
        after: usize,
    ) -> Result<InGuild> {
        #[derive(Deserialize)]
        struct Answer {
            total_results: usize,
            messages: Vec<Value>,
        }
        let asks = self.0.server.get(asked(guild, wanted, newest_first, after));
        let answer: Answer = asks.send().await?;
        let open = |row: &Value| {
            let channel = row["channel_id"].as_i64()?;
            Some((channel, Reader::Plain.message(read(row)?)))
        };
        let messages: Option<_> = answer.messages.iter().map(open).collect();
        Ok(InGuild { count: answer.total_results, messages: messages.ok_or_else(odd_answer)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_looked_for_is_asked() {
        let wanted = Wanted {
            words: "\"a & b\" é".into(),
            by: vec![1, 2],
            channels: vec![7],
            has: EMBED | HAS[0].1,
            before: Some(50),
            ..Wanted::default()
        };
        let path = "guilds/3/messages/search?content=%22a+%26+b%22+%C3%A9&author_id=1%2C2&channel_id=7\
            &has=link%2Cembed&before_time=50&sort_order=asc&offset=25";
        assert_eq!(asked(3, &wanted, false, 25), path);
        let wanted = Wanted { words: "pizza".into(), ..Wanted::default() };
        let path = "guilds/3/messages/search?content=pizza&sort_order=desc";
        assert_eq!(asked(3, &wanted, true, 0), path);
    }
}
