//! What's done with a poll: making and changing one, voting, and adding answers (`client/src/utils/pollMarkup.js`).

use std::collections::HashSet;

use serde::Serialize;

use super::Reaction;
use super::poll::{
    Choice, LONGEST_OPTION, MOST_OPTIONS, Poll, START, Tally, answer, cleaned, is_blank,
};
use crate::encryption::random;
use crate::i18n::Language;

/// How long one can go on, and what that's called: the word, and how many of them.
pub const DURATIONS: [(i64, &str, u64); 7] = [
    (3600, "chat.poll.duration.hours", 1),
    (4 * 3600, "chat.poll.duration.hours", 4),
    (8 * 3600, "chat.poll.duration.hours", 8),
    (24 * 3600, "chat.poll.duration.hours", 24),
    (3 * 86400, "chat.poll.duration.days", 3),
    (7 * 86400, "chat.poll.duration.weeks", 1),
    (14 * 86400, "chat.poll.duration.weeks", 2),
];

/// One of its answers as somebody wants it. `id`: which one it was, if it was there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub id: Option<String>,
    pub text: String,
    pub emoji: Option<String>,
}

#[derive(Serialize)]
struct Written<'a> {
    q: &'a str,
    multi: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    open: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    r: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    h: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    d: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    x: Option<i64>,
    o: Vec<WrittenChoice<'a>>,
}

#[derive(Serialize)]
struct WrittenChoice<'a> {
    id: &'a str,
    t: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    e: Option<&'a str>,
}

impl<'a> WrittenChoice<'a> {
    fn of(one: &'a Choice) -> Self {
        Self { id: &one.id, t: &one.text, e: one.emoji.as_deref() }
    }
}

#[derive(Serialize)]
struct Added<'a> {
    i: &'a str,
    r: &'a str,
    t: &'a str,
}

/// What an answer, or a round, is called.
pub fn new_id() -> String {
    const OF: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    random::<8>().iter().map(|byte| char::from(OF[usize::from(*byte) % OF.len()])).collect()
}

fn same(text: &str) -> String {
    cleaned(text).to_lowercase()
}

/// What can be taken from a poll, and what's to be added.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Votes {
    /// Reactions of ours.
    pub gone: Vec<i64>,
    pub new: Vec<String>,
}

impl Poll {
    /// As it's written in a message.
    pub fn text(&self) -> String {
        // Only those that were there from the start: the others are reactions.
        let options = self.options.iter().filter(|one| one.added.is_none());
        let written = Written {
            q: &self.question,
            multi: self.is_multiple,
            open: self.round.is_some().then_some(true),
            r: self.round.as_deref(),
            h: self.is_hidden.then_some(true),
            d: self.lasts,
            x: self.ended_at,
            // Nothing in it that JSON can't say.
            o: options.map(WrittenChoice::of).collect(),
        };
        format!("{START}{}", serde_json::to_string(&written).unwrap_or_default())
    }

    /// As it is once whoever made it ends it. In seconds.
    pub fn ended(&self, now: i64) -> Self {
        Self { ended_at: Some(now), ..self.clone() }
    }

    fn is_changed(&self, wanted: &Answer) -> bool {
        let before = self.options.iter().find(|one| Some(&one.id) == wanted.id.as_ref());
        before.is_none_or(|one| one.text != wanted.text || one.emoji != wanted.emoji)
    }

    /// Whether all votes and added answers are lost if it's changed to this. If it's hidden who chose what, a changed answer
    /// does that, too: how many voted would tell how many chose it.
    pub fn loses_votes(&self, question: &str, options: &[Answer]) -> bool {
        let stays = |one: &Choice| {
            options.iter().any(|it| it.id.as_ref() == Some(&one.id) && !self.is_changed(it))
        };
        question != self.question || self.is_hidden && !self.options.iter().all(stays)
    }

    /// Votes for an answer that's changed are lost: it gets another id. Nothing else of it can be changed.
    pub fn edited(&self, question: &str, options: &[Answer]) -> Self {
        let is_lost = self.loses_votes(question, options);
        let choice = |one: &Answer| Choice {
            id: one.id.clone().filter(|_| !is_lost && !self.is_changed(one)).unwrap_or_else(new_id),
            text: one.text.clone(),
            emoji: one.emoji.clone(),
            added: None,
        };
        let round = self.round.clone().map(|round| if is_lost { new_id() } else { round });
        let options = options.iter().map(choice).collect();
        Self { question: question.to_owned(), round, options, ..self.clone() }
    }

    /// Why this can't be added to its answers (with those that were added).
    pub fn answer_trouble(&self, text: &str, language: Language) -> Option<String> {
        let text = cleaned(text);
        let is_there = |one: &Choice| same(&one.text) == same(&text);
        if text.is_empty() {
            Some(language.text("chat.poll.answerEmpty", &[]))
        } else if text.encode_utf16().count() > LONGEST_OPTION {
            Some(language.plural_text("chat.poll.answerTooLong", LONGEST_OPTION as u64, &[]))
        } else if self.options.iter().any(is_there) {
            Some(language.text("chat.poll.answerDuplicate", &[]))
        } else if self.is_full() {
            Some(language.plural_text("chat.poll.answersFull", MOST_OPTIONS as u64, &[]))
        } else {
            None
        }
    }

    pub fn is_full(&self) -> bool {
        self.options.len() >= MOST_OPTIONS
    }

    /// The reaction that adds an answer. None if nobody can.
    pub fn adds(&self, id: &str, text: &str) -> Option<String> {
        let added = Added { i: id, r: self.round.as_deref()?, t: &cleaned(text) };
        Some(format!("poll:+{}", serde_json::to_string(&added).ok()?))
    }

    /// Whether they may take that answer out of `author`'s poll: whoever added it, the author, and who `moderates` if the
    /// author didn't add it, as long as nobody else chose it. While that's hidden, as long as nobody else voted at all, or it
    /// would tell: `hidden` says whether anybody did.
    pub fn can_take_out(
        &self,
        at: usize,
        author: i64,
        is_me: impl Fn(i64) -> bool,
        moderates: bool,
        tally: &Tally,
        hidden: Option<bool>,
    ) -> bool {
        let Some(added) = self.options.get(at).and_then(|one| one.added.as_ref()) else {
            return false;
        };
        let is_ours = |by: &i64| is_me(*by);
        (is_me(added.by) || is_me(author) || moderates && added.by != author)
            && match hidden {
                Some(have_others_voted) => !have_others_voted,
                None => tally.voters[at].iter().all(|by| *by == added.by || is_ours(by)),
            }
    }

    /// What makes these their votes, and only these. What they once chose or added that isn't in it any more goes, too.
    pub fn votes(&self, reactions: &[Reaction], me: i64, chosen: &[String]) -> Votes {
        let is_there = |id: &&String| self.options.iter().any(|one| one.id == **id);
        let most = if self.is_multiple { usize::MAX } else { 1 };
        let mut new: Vec<String> = Vec::new();
        for id in chosen.iter().filter(is_there).take(most) {
            if !new.contains(id) {
                new.push(id.clone());
            }
        }
        let ours = || reactions.iter().filter(|one| one.by == me);
        let is_old = |one: &&Reaction| {
            let round = answer(&one.emoji).map(|(_, round, _)| round);
            self.round.is_some() && round.is_some() && round != self.round
        };
        let mut gone: Vec<_> = ours().filter(is_old).map(|one| one.id).collect();
        let mut kept = HashSet::new();
        for (one, id) in ours().filter_map(|one| Some((one, voted(&one.emoji)?))) {
            if !(new.iter().any(|it| it == id) && kept.insert(id)) {
                gone.push(one.id);
            }
        }
        new.retain(|id| !kept.contains(id.as_str()));
        Votes { gone, new }
    }

    /// Whether it can be sent as this: something's asked, and there's something to answer.
    pub fn is_whole(question: &str, options: &[Answer]) -> bool {
        !is_blank(question) && !options.is_empty() && options.iter().all(|one| !is_blank(&one.text))
    }
}

/// Which answer a reaction is a vote for.
fn voted(emoji: &str) -> Option<&str> {
    let is_one = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    emoji.strip_prefix("poll:").filter(|id| id.len() == 8 && id.bytes().all(is_one))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn poll(text: &Value) -> Poll {
        Poll::read(text.as_str().unwrap()).unwrap()
    }

    /// New ids are random: which are, in their place.
    fn plain(poll: &Poll, before: &Poll) -> Value {
        let known = |id: &String| before.options.iter().any(|one| one.id == *id);
        let options = poll.options.iter();
        let options =
            options.map(|one| json!([known(&one.id).then_some(&one.id), one.text, one.emoji]));
        let round = poll.round.as_ref().map(|round| Some(round) == before.round.as_ref());
        json!([
            poll.question,
            poll.is_multiple,
            round,
            poll.is_hidden,
            poll.lasts,
            poll.ended_at,
            options.collect::<Vec<_>>()
        ])
    }

    #[test]
    fn whats_done_with_one_is_as_in_todays_app() {
        let recorded: Value =
            serde_json::from_str(include_str!("../../../vectors/data/polling.json")).unwrap();
        for case in recorded["votes"].as_array().unwrap() {
            let reaction = |one: &Value| Reaction {
                id: one["id"].as_i64().unwrap(),
                by: one["user_id"].as_i64().unwrap(),
                emoji: one["emoji"].as_str().unwrap().into(),
                at: one["timestamp"].as_i64(),
            };
            let reactions = case["reactions"].as_array().unwrap().iter().map(reaction);
            let reactions: Vec<_> = reactions.collect();
            let written = poll(&case["text"]);
            assert_eq!(written.text(), case["text"]);
            assert_eq!(written.ended(900).text(), case["ended"]);
            let full = written.with_added(&reactions, 1, None);
            assert_eq!(full.text(), case["text"]);
            let chosen: Vec<String> = serde_json::from_value(case["chosen"].clone()).unwrap();
            let votes = full.votes(&reactions, 2, &chosen);
            let mut gone = votes.gone;
            gone.sort_unstable();
            assert_eq!(json!([gone, votes.new]), case["plan"], "{case}");
            let tally = full.tally(&reactions, None);
            let can = |(me, is_hidden): (i64, bool)| -> Vec<bool> {
                let have_others = tally.voters.iter().flatten().any(|by| *by != me);
                let (hidden, all) = (is_hidden.then_some(have_others), 0..full.options.len());
                let can = |at| full.can_take_out(at, 1, |by| by == me, false, &tally, hidden);
                all.map(can).collect()
            };
            assert_eq!(json!([(1, false), (2, false), (1, true), (2, true)].map(can)), case["can"]);
            let said = case["said"].as_array().unwrap().iter().map(|one| {
                let text = one[0].as_str().unwrap();
                json!([
                    text,
                    full.answer_trouble(text, Language::English),
                    full.adds("aaaaaaa9", text)
                ])
            });
            assert_eq!(json!(said.collect::<Vec<_>>()), case["said"]);
        }
        for case in recorded["edits"].as_array().unwrap() {
            let (before, question) = (poll(&case["text"]), case["question"].as_str().unwrap());
            let wanted = case["options"].as_array().unwrap().iter().map(|one| Answer {
                id: one["id"].as_str().map(String::from),
                text: one["text"].as_str().unwrap().into(),
                emoji: one["emoji"].as_str().map(String::from),
            });
            let wanted: Vec<_> = wanted.collect();
            assert_eq!(before.loses_votes(question, &wanted), case["loses"]);
            assert_eq!(plain(&before.edited(question, &wanted), &before), case["edited"], "{case}");
        }
        for (seconds, key, count) in DURATIONS {
            let called = Language::English.plural_text(key, count, &[]);
            assert!(recorded["durations"].as_array().unwrap().contains(&json!([seconds, called])));
        }
        assert_eq!(recorded["durations"].as_array().unwrap().len(), DURATIONS.len());
    }

    #[test]
    fn an_id_can_be_read() {
        let poll = Poll::read(r#"poll:v1:{"q":"?","o":[{"id":"aaaaaaa1","t":"a"}]}"#).unwrap();
        let edited = poll.edited("!", &[Answer { text: "b".into(), ..Answer::default() }]);
        assert_eq!(Poll::read(&edited.text()), Some(edited));
        assert!(
            !Poll::is_whole(" ", &[])
                && Poll::is_whole("a", &[Answer { text: "b".into(), ..Answer::default() }])
        );
    }
}
