//! What bots add to their messages to be pressed and chosen from, and the forms they show (`utils/botComponents.js`,
//! `services/interactionService.js`). See `docs/bots.md`.

use std::collections::HashMap;
use std::sync::Arc;

use reqwest::Method;
use serde::Serialize;
use serde_json::{Value, json};

use crate::guilds::Layout;
use crate::i18n::Language;
use crate::permissions::ChannelType;
use crate::server::{Failure, Server};
use crate::theme::Colour;

/// The longest that can be typed on a form if the bot doesn't say.
const LONGEST: usize = 4000;
/// Nobody answered in time.
pub(crate) const NO_ANSWER: u16 = 504;

/// What parts are, as the server says it.
mod part {
    pub const ROW: u64 = 1;
    pub const BUTTON: u64 = 2;
    pub const OPTIONS: u64 = 3;
    pub const TEXT: u64 = 4;
    pub const PEOPLE: u64 = 5;
    pub const ROLES: u64 = 6;
    pub const BOTH: u64 = 7;
    pub const CHANNELS: u64 = 8;
    pub const LABEL: u64 = 18;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Primary,
    Secondary,
    Success,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Button(Button),
    Select(Select),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub label: Option<String>,
    /// As in a reaction.
    pub emoji: Option<Arc<str>>,
    pub does: Does,
    pub is_disabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Does {
    /// Tells the bot, by this name.
    Ask(Arc<str>, Style),
    /// Opens another site's page.
    Open(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Select {
    pub id: Arc<str>,
    pub from: From,
    pub placeholder: Option<String>,
    pub fewest: usize,
    pub most: usize,
    /// What's chosen before anybody has.
    pub first: Vec<String>,
    pub is_disabled: bool,
}

/// What's chosen among.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum From {
    Options(Vec<Choice>),
    People,
    Roles,
    PeopleAndRoles,
    /// Of these kinds, or of the usual ones if there are none.
    Channels(Vec<u64>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub description: Option<String>,
    pub sign: Sign,
}

/// What's beside one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sign {
    None,
    Emoji(Arc<str>),
    Person(i64),
    Role(Option<Colour>),
    Channel { is_voice: bool },
}

impl Select {
    fn read(of: &Value) -> Option<Self> {
        let list = |name: &str| of[name].as_array().into_iter().flatten();
        let (from, first) = match of["type"].as_u64()? {
            part::OPTIONS => {
                let first = list("options").filter(|one| one["default"] == true);
                let first = first.filter_map(|one| text(&one["value"])).collect();
                (From::Options(list("options").filter_map(Choice::read).collect()), first)
            }
            kind => {
                let from = match kind {
                    part::PEOPLE => From::People,
                    part::ROLES => From::Roles,
                    part::BOTH => From::PeopleAndRoles,
                    part::CHANNELS => {
                        From::Channels(list("channel_types").filter_map(Value::as_u64).collect())
                    }
                    _ => return None,
                };
                (from, list("default_values").filter_map(|one| text(&one["id"])).collect())
            }
        };
        Some(Self {
            id: text(&of["custom_id"])?.into(),
            from,
            placeholder: text(&of["placeholder"]),
            fewest: count(&of["min_values"]).unwrap_or(1),
            most: count(&of["max_values"]).unwrap_or(1),
            first,
            is_disabled: of["disabled"] == true,
        })
    }

    /// Several can be chosen: they're ticked, and sent together.
    pub fn is_multiple(&self) -> bool {
        self.most > 1
    }

    /// Whether so many may be chosen.
    pub fn takes(&self, chosen: usize) -> bool {
        (self.fewest..=self.most).contains(&chosen)
    }

    /// `chosen` once this one's pressed. No more than may be are added.
    pub fn pressed(&self, chosen: &[String], value: &str) -> Vec<String> {
        let mut chosen = chosen.to_vec();
        if let Some(at) = chosen.iter().position(|one| one == value) {
            chosen.remove(at);
        } else if chosen.len() < self.most {
            chosen.push(value.to_owned());
        }
        chosen
    }
}

impl Choice {
    fn read(of: &Value) -> Option<Self> {
        Some(Self {
            value: text(&of["value"])?,
            label: text(&of["label"])?,
            description: text(&of["description"]),
            sign: emoji(&of["emoji"]).map_or(Sign::None, Sign::Emoji),
        })
    }

    fn of(value: i64, label: String, sign: Sign) -> Self {
        Self { value: value.to_string(), label, description: None, sign }
    }
}

impl From {
    /// All there are. `people`: those in the guild, by what they're called.
    pub fn choices(
        &self,
        layout: Option<&Layout>,
        people: impl IntoIterator<Item = (i64, String)>,
    ) -> Vec<Choice> {
        let people = || {
            let mut all: Vec<_> = people.into_iter().collect();
            all.sort_unstable_by_key(|(id, _)| *id);
            all.into_iter().map(|(id, name)| Choice::of(id, name, Sign::Person(id)))
        };
        let roles = || {
            let all = layout.into_iter().flat_map(|layout| &layout.roles);
            let mut all: Vec<_> = all.filter(|role| !role.is_everyone).collect();
            all.sort_unstable_by_key(|role| role.id);
            all.into_iter().map(|role| {
                Choice::of(role.id, role.name.clone(), Sign::Role(role.color.map(Colour::solid)))
            })
        };
        match self {
            Self::Options(all) => all.clone(),
            Self::People => people().collect(),
            Self::Roles => roles().collect(),
            Self::PeopleAndRoles => people().chain(roles()).collect(),
            Self::Channels(kinds) => {
                let all = layout.into_iter().flat_map(|layout| &layout.channels);
                let mut all: Vec<_> = all.filter(|one| is_offered(one.kind, kinds)).collect();
                all.sort_unstable_by_key(|channel| channel.id);
                let choice = |is_voice| Sign::Channel { is_voice };
                all.into_iter()
                    .map(|one| {
                        let sign = choice(one.kind == ChannelType::Voice);
                        Choice::of(one.id, one.name.clone(), sign)
                    })
                    .collect()
            }
        }
    }
}

/// Whether a channel may be chosen where these kinds are asked for, by the server's numbers. Those that only this app has
/// are left out unless they're named: not every bot knows them.
pub fn is_offered(kind: ChannelType, kinds: &[u64]) -> bool {
    let (number, is_ours) = match kind {
        ChannelType::Text => (0, false),
        ChannelType::Voice => (2, false),
        ChannelType::List => (1000, true),
        ChannelType::Doc => (1001, true),
        ChannelType::Category => return false,
    };
    if kinds.is_empty() { !is_ours } else { kinds.contains(&number) }
}

/// The rows of what's under a message. What isn't known is left out.
pub fn rows(components: &Value) -> Vec<Vec<Part>> {
    let rows = components.as_array().into_iter().flatten();
    let rows = rows.filter(|row| row["type"].as_u64() == Some(part::ROW));
    let rows = rows.map(|row| {
        let parts = row["components"].as_array().into_iter().flatten();
        parts.filter_map(read_part).collect::<Vec<_>>()
    });
    rows.filter(|row| !row.is_empty()).collect()
}

fn read_part(of: &Value) -> Option<Part> {
    if of["type"].as_u64() != Some(part::BUTTON) {
        return Select::read(of).map(Part::Select);
    }
    let style = match of["style"].as_u64() {
        Some(1) => Style::Primary,
        Some(3) => Style::Success,
        Some(4) => Style::Danger,
        _ => Style::Secondary,
    };
    let does = match of["style"].as_u64() {
        Some(5) => Does::Open(text(&of["url"])?),
        _ => Does::Ask(text(&of["custom_id"])?.into(), style),
    };
    let (label, emoji) = (text(&of["label"]), emoji(&of["emoji"]));
    Some(Part::Button(Button { label, emoji, does, is_disabled: of["disabled"] == true }))
}

/// Unicode's, or somebody's own as it is in a text.
fn emoji(of: &Value) -> Option<Arc<str>> {
    let name = text(&of["name"]);
    let Some(id) = text(&of["id"]) else { return name.map(Arc::from) };
    let name = name.unwrap_or_else(|| "emoji".to_owned());
    let mut name = name.replace(|it: char| !it.is_ascii_alphanumeric() && it != '_', "_");
    while name.len() < 2 {
        name.push('_');
    }
    Some(format!("<:{name}:{id}>").into())
}

pub(crate) fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|it| !it.is_empty()).map(str::to_owned)
}

fn count(value: &Value) -> Option<usize> {
    value.as_u64().and_then(|count| usize::try_from(count).ok())
}

/// As the server counts.
pub(crate) fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Something to be filled in that a bot shows for what somebody did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub id: String,
    pub title: String,
    pub bot: Option<(i64, String)>,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub is_required: bool,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Text {
        /// It has several lines.
        is_long: bool,
        first: String,
        placeholder: Option<String>,
        fewest: usize,
        most: usize,
    },
    Select(Select),
}

/// What's filled in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Answer {
    Text(String),
    Chosen(Vec<String>),
}

impl Form {
    pub fn read(of: &Value) -> Option<Self> {
        let bot = &of["bot"];
        let id = bot["id"].as_i64().or_else(|| bot["id"].as_str()?.parse().ok());
        let fields = of["components"].as_array().into_iter().flatten();
        Some(Self {
            id: text(&of["id"])?,
            title: text(&of["title"]).unwrap_or_default(),
            bot: id.map(|id| (id, text(&bot["name"]).unwrap_or_default())),
            fields: fields.filter_map(Field::read).collect(),
        })
    }
}

impl Field {
    /// It's in a row, and says itself what it's for, or in a label.
    fn read(around: &Value) -> Option<Self> {
        let is_label = around["type"].as_u64() == Some(part::LABEL);
        let of = if is_label { &around["component"] } else { &around["components"][0] };
        let kind = if of["type"].as_u64() == Some(part::TEXT) {
            Kind::Text {
                is_long: of["style"] == 2,
                first: text(&of["value"]).unwrap_or_default(),
                placeholder: text(&of["placeholder"]),
                fewest: count(&of["min_length"]).unwrap_or(0),
                most: count(&of["max_length"]).unwrap_or(LONGEST),
            }
        } else {
            Kind::Select(Select::read(of)?)
        };
        Some(Self {
            id: text(&of["custom_id"])?,
            label: text(&if is_label { around } else { of }["label"]).unwrap_or_default(),
            description: text(&around["description"]).filter(|_| is_label),
            is_required: of["required"] != false,
            kind,
        })
    }

    /// What's wrong with this, if anything is.
    pub fn problem(&self, answer: &Answer, language: Language) -> Option<String> {
        let says = |key: &str| language.text(key, &[("label", &self.label)]);
        let counts = |key: &str, count: usize| {
            language.plural_text(key, count as u64, &[("label", &self.label)])
        };
        match (&self.kind, answer) {
            (Kind::Text { fewest, most, .. }, Answer::Text(text)) => match length(text) {
                _ if self.is_required && text.trim().is_empty() => {
                    Some(says("components.modal.required"))
                }
                1.. if length(text) < *fewest => Some(counts("components.modal.tooShort", *fewest)),
                long if long > *most => Some(counts("components.modal.tooLong", *most)),
                _ => None,
            },
            (Kind::Select(select), Answer::Chosen(chosen)) => match chosen.len() {
                count if count < select.fewest && (self.is_required || count > 0) => {
                    Some(counts("components.modal.choose", select.fewest))
                }
                count if count > select.most => {
                    Some(counts("components.modal.tooMany", select.most))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

/// What came of something that was asked of a bot. What it says comes by itself, as messages do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Form(Form),
}

impl Outcome {
    pub(crate) fn read(answer: &Value) -> Self {
        Form::read(&answer["modal"]).map_or(Self::Done, Self::Form)
    }
}

/// Presses a button of a message, or chooses `values` in it.
pub async fn press(
    server: &Server,
    message: i64,
    part: &str,
    values: Option<&[String]>,
) -> Result<Outcome, Failure> {
    let mut body = json!({ "custom_id": part });
    if let Some(values) = values {
        body["values"] = json!(values);
    }
    let path = format!("guild-messages/{message}/component-interactions");
    let answer: Value = server.post(path, &body).send().await?;
    Ok(Outcome::read(&answer))
}

pub async fn fill_in(
    server: &Server,
    form: &str,
    answers: &HashMap<String, Answer>,
) -> Result<Outcome, Failure> {
    let body = json!({ "answers": answers });
    let answer: Value = server.post(format!("modals/{form}"), &body).send().await?;
    Ok(Outcome::read(&answer))
}

/// The server needn't keep what a bot said to them alone any longer.
pub async fn dismiss(server: &Server, message: i64) -> Result<(), Failure> {
    server.ask(Method::DELETE, format!("ephemeral-messages/{message}")).done().await
}

/// Said under a message of what couldn't be done with it.
pub fn failed(failure: &Failure, language: Language) -> String {
    let is_silent = failure.status == Some(NO_ANSWER);
    let key = if is_silent { "components.notResponding" } else { "components.failed" };
    language.text(key, &[])
}

/// Said on a form that wasn't taken.
pub fn refused(failure: &Failure, language: Language) -> String {
    let is_silent = failure.status == Some(NO_ANSWER);
    let said = text(&failure.answer["error"]).filter(|_| !is_silent);
    said.unwrap_or_else(|| failed(failure, language))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_under_a_message() {
        let of = json!([
            { "type": 1, "components": [
                { "type": 2, "style": 1, "label": "Join", "custom_id": "join", "emoji": { "name": "🎲" } },
                { "type": 2, "style": 4, "custom_id": "leave", "emoji": { "id": "12", "name": "a-b" }, "disabled": true },
                { "type": 2, "style": 5, "label": "Rules", "url": "https://a.test/" },
                { "type": 2, "style": 1, "label": "Nowhere" },
            ] },
            { "type": 1, "components": [{
                "type": 3, "custom_id": "side", "placeholder": "A side", "min_values": 0, "max_values": 2,
                "options": [
                    { "label": "White", "value": "w", "description": "First", "default": true },
                    { "label": "Black", "value": "b", "emoji": { "name": "♟" } },
                    { "label": "Neither", "value": "n" },
                ],
            }] },
            { "type": 1, "components": [{ "type": 5, "custom_id": "who", "default_values": [{ "id": "7", "type": "user" }] }] },
            { "type": 9, "components": [{ "type": 5, "custom_id": "newer" }] },
        ]);
        let rows = rows(&of);
        assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [3, 1, 1]);
        let button = |at: usize| match &rows[0][at] {
            Part::Button(button) => button.clone(),
            Part::Select(_) => panic!(),
        };
        assert_eq!(button(0).does, Does::Ask("join".into(), Style::Primary));
        assert_eq!(button(0).emoji.as_deref(), Some("🎲"));
        assert_eq!((button(1).emoji.as_deref(), button(1).is_disabled), (Some("<:a_b:12>"), true));
        assert_eq!(button(2).does, Does::Open("https://a.test/".into()));

        let Part::Select(side) = &rows[1][0] else { panic!() };
        assert_eq!((&side.first[..], side.is_multiple()), (&["w".to_owned()][..], true));
        assert!(side.takes(0) && side.takes(2) && !side.takes(3));
        let both = side.pressed(&side.first, "b");
        assert_eq!(both, ["w", "b"]);
        // No more than two.
        assert_eq!(side.pressed(&both, "n"), both);
        assert_eq!(side.pressed(&both, "w"), ["b"]);
        let Part::Select(who) = &rows[2][0] else { panic!() };
        assert_eq!(
            (&who.from, &who.first[..], who.takes(0)),
            (&From::People, &["7".to_owned()][..], false)
        );
        assert!(super::rows(&Value::Null).is_empty());
    }

    #[test]
    fn what_can_be_chosen() {
        let channel = |id: i64, name: &str, kind: &str| json!({ "id": id, "name": name, "type": kind, "position": 0, "my_permissions": 0 });
        let layout = Layout::read(&json!({
            "categories": [],
            "channels": [channel(4, "talk", "voice"), channel(3, "general", "text"), channel(5, "tasks", "list")],
            "roles": [
                { "id": 9, "name": "Mods", "color": 0xff_0000, "permissions": 0, "position": 2 },
                { "id": 1, "name": "everyone", "is_everyone": 1, "permissions": 0, "position": 0 },
            ],
        }))
        .unwrap();
        let people = || [(8, "Ben".to_owned()), (2, "Ann".to_owned())];
        let labels = |from: From| -> Vec<String> {
            let all = from.choices(Some(&layout), people());
            all.into_iter().map(|one| one.label).collect()
        };
        assert_eq!(labels(From::PeopleAndRoles), ["Ann", "Ben", "Mods"]);
        assert_eq!(labels(From::Roles), ["Mods"]);
        assert_eq!(labels(From::Channels(Vec::new())), ["general", "talk"]);
        assert_eq!(labels(From::Channels(vec![2, 1000])), ["talk", "tasks"]);
        assert!(From::Roles.choices(None, people()).is_empty());
    }

    #[test]
    fn a_form() {
        let english = Language::English;
        let form = json!({
            "id": "m1", "title": "Report", "bot": { "id": 5, "name": "Helper" },
            "components": [
                { "type": 1, "components": [{ "type": 4, "custom_id": "what", "style": 1, "label": "What", "min_length": 3, "max_length": 5 }] },
                { "type": 18, "label": "How bad", "description": "Honestly", "component": {
                    "type": 3, "custom_id": "bad", "required": false, "min_values": 2, "max_values": 2,
                    "options": [{ "label": "A", "value": "a", "default": true }, { "label": "B", "value": "b" }],
                } },
            ],
        });
        let Outcome::Form(form) = Outcome::read(&json!({ "modal": form })) else { panic!() };
        assert_eq!((form.bot, form.fields.len()), (Some((5, "Helper".into())), 2));
        let [what, bad] = &form.fields[..] else { panic!() };
        let typed = |text: &str| what.problem(&Answer::Text(text.into()), english);
        assert_eq!(typed(" ").as_deref(), Some("What is required"));
        assert_eq!(typed("ab").as_deref(), Some("What needs at least 3 characters"));
        assert_eq!(typed("abcdef").as_deref(), Some("What can be at most 5 characters"));
        assert_eq!(typed("abc"), None);
        assert_eq!((&*bad.label, bad.description.as_deref()), ("How bad", Some("Honestly")));
        let chosen = |all: &[&str]| {
            let all = all.iter().map(|one| (*one).to_owned()).collect();
            bad.problem(&Answer::Chosen(all), english)
        };
        assert_eq!((chosen(&[]), chosen(&["a", "b"])), (None, None));
        assert_eq!(chosen(&["a"]).as_deref(), Some("Choose at least 2 for How bad"));
        assert_eq!(Outcome::read(&json!({ "ok": true })), Outcome::Done);
    }
}
