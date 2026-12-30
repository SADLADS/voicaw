//! A poll, as it's written in a message's text (`client/src/utils/pollMarkup.js`).

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;

use super::Reaction;
use crate::editor::from_utf16;
use crate::editor::words::is_space;
use crate::i18n::Language;

pub(super) const START: &str = "poll:v1:";
pub const MOST_OPTIONS: usize = 20;
/// In UTF-16.
pub const LONGEST_QUESTION: usize = 300;
pub const LONGEST_OPTION: usize = 110;
const LONGEST_EMOJI: usize = 64;
const LONGEST: i64 = 14 * 86400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Poll {
    pub question: String,
    /// More than one can be chosen.
    pub is_multiple: bool,
    /// Anybody can add answers, to this round of it: another question starts another one.
    pub round: Option<String>,
    /// Who chose what isn't shown until it's over.
    pub is_hidden: bool,
    /// How long it goes on, in seconds.
    pub lasts: Option<i64>,
    /// When whoever made it ended it early.
    pub ended_at: Option<i64>,
    pub options: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub text: String,
    pub emoji: Option<String>,
    /// None: it was there from the start.
    pub added: Option<Added>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    pub by: i64,
    /// Those it is, to take it back.
    pub reactions: Vec<i64>,
}

/// Who chose what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tally {
    /// For each of the options.
    pub voters: Vec<Vec<i64>>,
    /// How many people voted.
    pub people: usize,
    /// How many votes that is: one person can have several.
    pub cast: usize,
}

impl Tally {
    /// Of all the votes, in percent.
    pub fn share(&self, votes: usize) -> u32 {
        if self.cast == 0 {
            return 0;
        }
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to 100")]
        #[expect(clippy::cast_precision_loss, reason = "never that many")]
        let share = (votes as f64 / self.cast as f64 * 100.).round() as u32;
        share
    }

    /// Those with the most, and how many that is. None if nobody voted.
    pub fn winners(&self) -> (Vec<usize>, usize) {
        let most = self.voters.iter().map(Vec::len).max().unwrap_or(0);
        let has_most = |(at, voters): (usize, &Vec<i64>)| (voters.len() == most).then_some(at);
        let winners = self.voters.iter().enumerate().filter_map(has_most);
        (if most == 0 { Vec::new() } else { winners.collect() }, most)
    }
}

/// An answer somebody added.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    i: Value,
    r: Value,
    t: String,
}

/// For telling answers apart, and how one's stored: on one line.
pub(super) fn cleaned(text: &str) -> String {
    let is_between = |c: char| is_space(c) || c.is_ascii_control();
    let words: Vec<_> = text.split(is_between).filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// Its id, round and text. Only just as the app makes them.
pub(super) fn answer(emoji: &str) -> Option<(String, String, String)> {
    let Answer { i, r, t } = serde_json::from_str(emoji.strip_prefix("poll:+")?).ok()?;
    let is_right = !t.is_empty() && t.encode_utf16().count() <= LONGEST_OPTION && cleaned(&t) == t;
    is_right.then_some((id(&i)?, id(&r)?, t))
}

#[derive(Deserialize)]
struct Written {
    q: String,
    o: Vec<Value>,
    #[serde(default)]
    multi: Value,
    #[serde(default)]
    open: Value,
    #[serde(default)]
    r: Value,
    #[serde(default)]
    h: Value,
    #[serde(default)]
    d: Value,
    #[serde(default)]
    x: Value,
}

pub(super) fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

fn first(text: &str, units: usize) -> String {
    text[..from_utf16(text, units)].to_owned()
}

fn id(value: &Value) -> Option<String> {
    let is_plain = |id: &&str| {
        id.len() == 8 && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    };
    value.as_str().filter(is_plain).map(str::to_owned)
}

/// Whole and more than nothing, also if it's written as 5.0.
fn seconds(value: &Value) -> Option<i64> {
    #[expect(clippy::cast_possible_truncation, reason = "it's whole, and too large is as good")]
    let whole = |number: f64| (number.fract() == 0.).then_some(number as i64);
    value.as_i64().or_else(|| value.as_f64().and_then(whole)).filter(|seconds| *seconds > 0)
}

fn choice(value: &Value) -> Option<Choice> {
    let text = value["t"].as_str().filter(|text| !is_blank(text))?;
    let is_emoji = |emoji: &&str| {
        let length = emoji.encode_utf16().count();
        (1..=LONGEST_EMOJI).contains(&length) && !emoji.contains(is_space)
    };
    Some(Choice {
        id: id(&value["id"])?,
        text: first(text, LONGEST_OPTION),
        emoji: value["e"].as_str().filter(is_emoji).map(str::to_owned),
        added: None,
    })
}

impl Poll {
    /// None if it's any other text, or a poll that isn't written as it should be.
    pub fn read(text: &str) -> Option<Self> {
        let written: Written = serde_json::from_str(text.strip_prefix(START)?).ok()?;
        let mut options: Vec<Choice> = Vec::new();
        for value in written.o.iter().take(MOST_OPTIONS) {
            let option = choice(value)?;
            if options.iter().any(|one| one.id == option.id) {
                return None;
            }
            options.push(option);
        }
        if options.is_empty() || is_blank(&written.q) {
            return None;
        }
        Some(Self {
            question: first(&written.q, LONGEST_QUESTION),
            is_multiple: written.multi == true,
            round: id(&written.r).filter(|_| written.open == true),
            is_hidden: written.h == true,
            lasts: seconds(&written.d).filter(|lasts| *lasts <= LONGEST),
            ended_at: seconds(&written.x),
            options,
        })
    }

    /// "3 days left".
    pub fn time_left(seconds: i64, language: Language) -> String {
        let (key, unit) = match seconds {
            86400.. => ("chat.poll.timeLeft.days", 86400),
            3600.. => ("chat.poll.timeLeft.hours", 3600),
            60.. => ("chat.poll.timeLeft.minutes", 60),
            _ => return language.text("chat.poll.timeLeft.lessThanMinute", &[]),
        };
        language.plural_text(key, (seconds / unit).unsigned_abs(), &[])
    }

    /// When it closes, or did. All of these are in seconds.
    pub fn ends_at(&self, sent_at: Option<i64>) -> Option<i64> {
        let by_itself =
            self.lasts.zip(sent_at).map(|(lasts, sent_at)| lasts.saturating_add(sent_at));
        by_itself.into_iter().chain(self.ended_at).min()
    }

    pub fn is_over(&self, sent_at: Option<i64>, now: i64) -> bool {
        self.ended_at.is_some() || self.ends_at(sent_at).is_some_and(|ends_at| now >= ends_at)
    }

    /// Whether it can have ended by `told_at`: it's the server that says so, and it isn't believed.
    pub fn is_over_when(&self, sent_at: Option<i64>, told_at: i64) -> bool {
        self.ended_at.is_some()
            || self.lasts.is_some()
                && self.ends_at(sent_at.filter(|at| *at > 0)).is_some_and(|at| at <= told_at + 60)
    }

    /// With the answers people added. `author`: whose poll it is, who can take any of them out.
    pub fn with_added(&self, reactions: &[Reaction], author: i64, ends_at: Option<i64>) -> Self {
        let mut poll = self.clone();
        let Some(round) = &self.round else { return poll };
        let gone = reactions.iter().filter(|one| one.by == author);
        let gone: HashSet<_> = gone.filter_map(|one| one.emoji.strip_prefix("poll:-")).collect();
        let same = |text: &str| cleaned(text).to_lowercase();
        let mut ids: HashSet<_> = self.options.iter().map(|one| one.id.clone()).collect();
        let mut texts: HashSet<_> = self.options.iter().map(|one| same(&one.text)).collect();
        let mut in_order: Vec<_> = reactions.iter().collect();
        in_order.sort_by_key(|one| (one.at.unwrap_or(i64::MAX), one.id));
        for one in in_order {
            let Some((id, _, text)) = answer(&one.emoji).filter(|(_, of, _)| of == round) else {
                continue;
            };
            if is_late(one, ends_at) {
                continue;
            }
            // Two of somebody's devices can have been as quick as each other.
            let is_it = |option: &&mut Choice| {
                let is_theirs = option.added.as_ref().is_some_and(|added| added.by == one.by);
                option.id == id && is_theirs && option.text == text
            };
            if let Some(added) =
                poll.options.iter_mut().find(is_it).and_then(|it| it.added.as_mut())
            {
                added.reactions.push(one.id);
                continue;
            }
            if ids.contains(&id) || texts.contains(&same(&text)) {
                continue;
            }
            ids.insert(id.clone());
            texts.insert(same(&text));
            if !gone.contains(&*id) && poll.options.len() < MOST_OPTIONS {
                let added = Some(Added { by: one.by, reactions: vec![one.id] });
                poll.options.push(Choice { id, text, emoji: None, added });
            }
        }
        poll
    }

    /// Of a poll that has its added answers.
    pub fn tally(&self, reactions: &[Reaction], ends_at: Option<i64>) -> Tally {
        let mut votes: Vec<(i64, usize)> = Vec::new();
        for one in reactions.iter().filter(|one| !is_late(one, ends_at)) {
            let Some(id) = one.emoji.strip_prefix("poll:") else { continue };
            let Some(option) = self.options.iter().position(|option| option.id == id) else {
                continue;
            };
            match votes.iter_mut().find(|(by, _)| *by == one.by) {
                // Only the latest counts.
                Some(vote) if !self.is_multiple => vote.1 = option,
                _ => votes.push((one.by, option)),
            }
        }
        let mut voters = vec![Vec::new(); self.options.len()];
        let mut people = HashSet::new();
        for (by, option) in votes {
            if !voters[option].contains(&by) {
                voters[option].push(by);
            }
            people.insert(by);
        }
        Tally { cast: voters.iter().map(Vec::len).sum(), voters, people: people.len() }
    }
}

/// The server got it after the poll had closed. One without a time was made here just now.
fn is_late(reaction: &Reaction, ends_at: Option<i64>) -> bool {
    reaction.at.zip(ends_at).is_some_and(|(at, ends_at)| at > ends_at)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::chat::{CallLog, Called, reacted};

    fn recorded() -> Value {
        serde_json::from_str(include_str!("../../../vectors/data/polls.json")).unwrap()
    }

    #[test]
    fn what_came_of_it_is_as_in_todays_app() {
        for case in recorded()["cases"].as_array().unwrap() {
            let text = case["text"].as_str().unwrap();
            let reaction = |one: &Value| Reaction {
                id: one["id"].as_i64().unwrap(),
                by: one["user_id"].as_i64().unwrap(),
                emoji: one["emoji"].as_str().unwrap().into(),
                at: one["timestamp"].as_i64(),
            };
            let reactions: Vec<_> =
                case["reactions"].as_array().unwrap().iter().map(reaction).collect();
            let (sent_at, told_at) = (case["sentAt"].as_i64(), case["postedAt"].as_i64().unwrap());
            let poll = Poll::read(text).unwrap();
            let ends_at = poll.ends_at(sent_at);
            let full = poll.with_added(&reactions, 1, ends_at);
            let tally = full.tally(&reactions, ends_at);
            let (winners, votes) = tally.winners();
            let option = |one: &Choice| {
                let added = one.added.as_ref();
                json!([one.id, one.text, added.map(|it| it.by), added.map(|it| &it.reactions)])
            };
            let chips = reacted(&reactions);
            let chips: Vec<_> = chips.iter().map(|one| json!([&*one.emoji, one.by])).collect();
            let ours = json!({
                "text": text, "reactions": case["reactions"], "sentAt": sent_at, "postedAt": told_at, "endsAt": ends_at,
                "fits": poll.is_over_when(sent_at, told_at), "over": poll.is_over(sent_at, told_at),
                "options": full.options.iter().map(option).collect::<Vec<_>>(), "voters": tally.voters,
                "total": tally.people, "cast": tally.cast, "winners": winners, "votes": votes,
                "share": tally.share(votes), "chips": chips,
            });
            assert_eq!(&ours, case);
        }
    }

    #[test]
    fn how_long_is_left_is_said_as_in_todays_app() {
        for case in recorded()["left"].as_array().unwrap() {
            let ours = Poll::time_left(case[0].as_i64().unwrap(), Language::English);
            assert_eq!(ours, case[1]);
        }
    }

    #[test]
    fn calls_are_told_of_as_in_todays_app() {
        for case in recorded()["calls"].as_array().unwrap() {
            let (content, is_mine) = (case[0].as_str().unwrap(), case[1] == true);
            let called = Called { by: "Ann", is_mine, other: (case[2] == false).then_some("Bob") };
            let ours = CallLog::read(content).map(|log| {
                let text = log.text(&called, Language::English);
                json!({ "missed": log.is_missed(&called), "text": text })
            });
            assert_eq!(ours.unwrap_or_default(), case[3], "{content} {is_mine}");
        }
    }
}
