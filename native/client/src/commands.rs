//! Bots' commands, for whoever writes in a guild's channel (`utils/commandOptions.js`, `services/interactionService.js`):
//! those they can use there, what's asked for each, and using them. See `docs/bots.md`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::attachment::kind_of;
use crate::bots::{Choice, From, NO_ANSWER, Outcome, Sign, length, text};
use crate::encryption::random;
use crate::i18n::Language;
use crate::server::{Failure, Server, network};

/// How long those of a channel needn't be asked for again.
const FRESH: Duration = Duration::from_secs(30);

/// What's asked for, as the server says it.
mod asks {
    pub const COMMAND: u64 = 1;
    pub const GROUP: u64 = 2;
    pub const TEXT: u64 = 3;
    pub const WHOLE: u64 = 4;
    pub const TRUTH: u64 = 5;
    pub const PERSON: u64 = 6;
    pub const CHANNEL: u64 = 7;
    pub const ROLE: u64 = 8;
    pub const BOTH: u64 = 9;
    pub const NUMBER: u64 = 10;
    pub const FILE: u64 = 11;
}

/// What one's used on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// Written, after a "/".
    Nothing,
    Person,
    Message,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bot {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub id: i64,
    pub on: On,
    pub name: String,
    pub bot: Bot,
    /// Each way it can be written.
    entries: Vec<Arc<Entry>>,
}

/// One that's written: a command, or one of those inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub command: i64,
    pub bot: Bot,
    /// Which it is inside the command.
    path: Vec<String>,
    /// All of it, as in "admin ban".
    pub name: String,
    pub description: String,
    pub options: Vec<Asked>,
}

/// Something to be filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub name: String,
    pub description: String,
    pub is_required: bool,
    pub takes: Takes,
    /// Only one of these, if there are any.
    choices: Vec<Choice>,
    /// The bot suggests something while it's typed.
    pub is_suggested: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Takes {
    Text {
        fewest: Option<usize>,
        most: Option<usize>,
    },
    Number {
        is_whole: bool,
        least: Option<f64>,
        most: Option<f64>,
    },
    Truth,
    Person,
    Role,
    PersonOrRole,
    /// Of these kinds, or of the usual ones if there are none.
    Channel(Vec<u64>),
    File,
}

/// What's filled in, by what it's for.
pub type Given = HashMap<String, Filled>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Filled {
    /// Typed, or the value of what's chosen.
    Text(String),
    File(PathBuf),
}

/// As a bot suggests it: what's shown, and what's sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub name: String,
    pub value: String,
}

/// Text, or a number as text.
fn value_of(of: &Value) -> Option<String> {
    of.as_str().map(str::to_owned).or_else(|| of.as_number().map(ToString::to_string))
}

fn list(of: &Value) -> impl Iterator<Item = &Value> {
    of.as_array().into_iter().flatten()
}

impl Command {
    fn read(of: &Value) -> Option<Self> {
        let on = match of["type"].as_u64()? {
            1 => On::Nothing,
            2 => On::Person,
            3 => On::Message,
            _ => return None,
        };
        let bot = &of["bot"];
        let bot = Bot { id: bot["id"].as_i64()?, name: text(&bot["name"]).unwrap_or_default() };
        let (id, name) = (of["id"].as_i64()?, text(&of["name"])?);
        let mut this = Self { id, on, name, bot, entries: Vec::new() };
        if on == On::Nothing {
            this.add_entries(&of["options"], &mut Vec::new(), &of["description"]);
        }
        Some(this)
    }

    /// One, or those inside it if there are any.
    fn add_entries(&mut self, options: &Value, path: &mut Vec<String>, description: &Value) {
        let is_inside =
            |one: &&Value| matches!(one["type"].as_u64(), Some(asks::COMMAND | asks::GROUP));
        let mut inside = list(options).filter(is_inside).peekable();
        if inside.peek().is_none() {
            let name = [&self.name].into_iter().chain(&*path);
            let name = name.map(String::as_str).collect::<Vec<_>>().join(" ");
            self.entries.push(Arc::new(Entry {
                command: self.id,
                bot: self.bot.clone(),
                path: path.clone(),
                name,
                description: text(description).unwrap_or_default(),
                options: list(options).filter_map(Asked::read).collect(),
            }));
            return;
        }
        for one in inside {
            path.push(text(&one["name"]).unwrap_or_default());
            self.add_entries(&one["options"], path, &one["description"]);
            path.pop();
        }
    }
}

/// Those that can be written whose name starts with `wanted`, then those that have it somewhere, each bot's together: the bot
/// with the best first.
pub fn find(commands: &[Command], wanted: &str) -> Vec<Arc<Entry>> {
    let wanted = wanted.trim().to_lowercase();
    let all = || commands.iter().flat_map(|one| &one.entries);
    let starts = |one: &&Arc<Entry>| one.name.to_lowercase().starts_with(&wanted);
    let has = |one: &&Arc<Entry>| !starts(one) && one.name.to_lowercase().contains(&wanted);
    let found: Vec<_> = all().filter(starts).chain(all().filter(has)).collect();
    let mut bots = Vec::new();
    for one in &found {
        if !bots.contains(&one.bot.id) {
            bots.push(one.bot.id);
        }
    }
    let of = |bot| found.iter().filter(move |one| one.bot.id == bot).map(|one| Arc::clone(one));
    bots.into_iter().flat_map(of).collect()
}

/// What's typed of a command's name, if a message is nothing else so far.
pub fn wanted(message: &str) -> Option<&str> {
    let name = message.strip_prefix('/')?;
    let is_name = |it: char| !it.is_whitespace() && it != '/';
    (length(name) <= 32 && name.chars().all(is_name)).then_some(name)
}

impl Asked {
    fn read(of: &Value) -> Option<Self> {
        let count = |name: &str| of[name].as_u64().and_then(|count| usize::try_from(count).ok());
        let number = |is_whole| Takes::Number {
            is_whole,
            least: of["min_value"].as_f64(),
            most: of["max_value"].as_f64(),
        };
        let takes = match of["type"].as_u64()? {
            asks::TEXT => Takes::Text { fewest: count("min_length"), most: count("max_length") },
            asks::WHOLE => number(true),
            asks::NUMBER => number(false),
            asks::TRUTH => Takes::Truth,
            asks::PERSON => Takes::Person,
            asks::ROLE => Takes::Role,
            asks::BOTH => Takes::PersonOrRole,
            asks::CHANNEL => {
                Takes::Channel(list(&of["channel_types"]).filter_map(Value::as_u64).collect())
            }
            asks::FILE => Takes::File,
            _ => return None,
        };
        let choice = |one: &Value| {
            let (value, label) = (value_of(&one["value"])?, value_of(&one["name"])?);
            Some(Choice { value, label, description: None, sign: Sign::None })
        };
        Some(Self {
            name: text(&of["name"])?,
            description: text(&of["description"]).unwrap_or_default(),
            is_required: of["required"] == true,
            takes,
            choices: list(&of["choices"]).filter_map(choice).collect(),
            is_suggested: of["autocomplete"] == true,
        })
    }

    fn number(&self) -> u64 {
        match self.takes {
            Takes::Text { .. } => asks::TEXT,
            Takes::Number { is_whole: true, .. } => asks::WHOLE,
            Takes::Number { is_whole: false, .. } => asks::NUMBER,
            Takes::Truth => asks::TRUTH,
            Takes::Person => asks::PERSON,
            Takes::Role => asks::ROLE,
            Takes::PersonOrRole => asks::BOTH,
            Takes::Channel(_) => asks::CHANNEL,
            Takes::File => asks::FILE,
        }
    }

    /// What it's chosen from, if it isn't typed.
    pub fn from(&self, language: Language) -> Option<From> {
        if !self.choices.is_empty() {
            return Some(From::Options(self.choices.clone()));
        }
        match &self.takes {
            Takes::Text { .. } | Takes::Number { .. } | Takes::File => None,
            Takes::Truth => {
                let truth = [("true", "commands.mode.true"), ("false", "commands.mode.false")];
                let truth = truth.map(|(value, label)| Choice {
                    value: value.to_owned(),
                    label: language.text(label, &[]),
                    description: None,
                    sign: Sign::None,
                });
                Some(From::Options(truth.into()))
            }
            Takes::Person => Some(From::People),
            Takes::Role => Some(From::Roles),
            Takes::PersonOrRole => Some(From::PeopleAndRoles),
            Takes::Channel(kinds) => Some(From::Channels(kinds.clone())),
        }
    }

    /// How much may be typed.
    pub fn longest(&self) -> Option<usize> {
        if let Takes::Text { most, .. } = self.takes { most } else { None }
    }

    /// What's wrong with what's typed, if anything is. That there's nothing isn't.
    pub fn problem(&self, given: Option<&Filled>, language: Language) -> Option<String> {
        let Some(Filled::Text(said)) = given.filter(|it| !it.is_empty()) else { return None };
        let says = |key: &str| Some(language.text(key, &[]));
        match self.takes {
            Takes::Number { is_whole, least, most } => {
                let Some(number) = number(said) else { return says("commands.mode.notNumber") };
                if is_whole && number.fract() != 0. {
                    return says("commands.mode.notWhole");
                }
                if let Some(least) = least.filter(|least| number < *least) {
                    return Some(language.text("commands.mode.tooSmall", &[("min", &least)]));
                }
                let most = most.filter(|most| number > *most)?;
                Some(language.text("commands.mode.tooBig", &[("max", &most)]))
            }
            Takes::Text { fewest, most } if self.choices.is_empty() && !self.is_suggested => {
                let long = length(said);
                if let Some(fewest) = fewest.filter(|fewest| long < *fewest) {
                    return Some(language.text("commands.mode.tooShort", &[("min", &fewest)]));
                }
                let most = most.filter(|most| long > *most)?;
                Some(language.text("commands.mode.tooLong", &[("max", &most)]))
            }
            _ => None,
        }
    }

    fn sent(&self, said: &str) -> Value {
        match self.takes {
            Takes::Number { .. } => number(said).map_or(Value::Null, |it| json!(it)),
            Takes::Truth => json!(said == "true"),
            _ => json!(said),
        }
    }
}

fn number(said: &str) -> Option<f64> {
    said.trim().parse().ok().filter(|it: &f64| it.is_finite())
}

impl Filled {
    fn is_empty(&self) -> bool {
        matches!(self, Self::Text(text) if text.is_empty())
    }
}

impl Entry {
    /// What still has to be filled in.
    pub fn missing(&self, given: &Given) -> Vec<&str> {
        let is_missing =
            |one: &&Asked| one.is_required && given.get(&one.name).is_none_or(Filled::is_empty);
        self.options.iter().filter(is_missing).map(|one| &*one.name).collect()
    }

    /// As the server takes it, and the files among it. `typed`: the one something's to be suggested for.
    fn sent(&self, given: &Given, typed: Option<&str>) -> (Value, Vec<PathBuf>) {
        let mut files = Vec::new();
        let options = self.options.iter().filter_map(|one| {
            let filled = given.get(&one.name);
            let (name, kind) = (&one.name, one.number());
            if typed == Some(name) {
                let said = if let Some(Filled::Text(said)) = filled { said } else { "" };
                return Some(json!({ "name": name, "type": kind, "value": said, "focused": true }));
            }
            let value = match filled.filter(|it| !it.is_empty())? {
                Filled::Text(said) => one.sent(said),
                Filled::File(path) => {
                    files.push(path.clone());
                    json!(files.len() - 1)
                }
            };
            Some(json!({ "name": name, "type": kind, "value": value }))
        });
        let mut options = Value::from_iter(options);
        for (deep, name) in self.path.iter().rev().enumerate() {
            let kind = if deep == 0 { asks::COMMAND } else { asks::GROUP };
            options = json!([{ "name": name, "type": kind, "options": options }]);
        }
        (options, files)
    }
}

/// All of a channel's, and when they were asked for.
type OfChannel = (Instant, Arc<[Command]>);

/// What the channels' commands were when they were last asked for.
#[derive(Default)]
pub(crate) struct Kept(Mutex<HashMap<i64, OfChannel>>);

impl Kept {
    pub(crate) fn of(&self, channel: i64) -> Option<Arc<[Command]>> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.get(&channel).map(|(_, all)| all.clone())
    }

    /// `afresh`: even if they were asked for just now. None if they don't come.
    pub(crate) async fn ask(
        &self,
        server: &Server,
        channel: i64,
        afresh: bool,
    ) -> Option<Arc<[Command]>> {
        let is_fresh =
            |(at, all): &OfChannel| (!afresh && at.elapsed() < FRESH).then(|| all.clone());
        let kept = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(all) = kept().get(&channel).and_then(is_fresh) {
            return Some(all);
        }
        let all: Value = server.get(format!("channels/{channel}/commands")).send().await.ok()?;
        let all: Arc<[Command]> = list(&all).filter_map(Command::read).collect();
        kept().insert(channel, (Instant::now(), all.clone()));
        Some(all)
    }
}

/// Uses one with what's filled in. What it couldn't be is told in words.
pub(crate) async fn run(
    server: &Server,
    channel: i64,
    entry: &Entry,
    given: &Given,
    language: Language,
) -> Result<Outcome, String> {
    let (options, files) = entry.sent(given, None);
    let body = json!({ "command_id": entry.command, "options": options });
    let path = format!("channels/{channel}/command-interactions");
    let request = server.post(path, &body);
    let request = if files.is_empty() {
        request
    } else {
        let read = network().spawn_blocking(move || form(&body, &files)).await;
        let form = read.ok().and_then(Result::ok);
        let (boundary, form) = form.ok_or_else(|| language.text("media.upload.failed", &[]))?;
        request.with_form(&boundary, form)
    };
    let answer = request.send().await.map_err(|why| failed(&why, language))?;
    Ok(Outcome::read(&answer))
}

/// Uses one on a message or on somebody.
pub(crate) async fn run_on(
    server: &Server,
    channel: i64,
    command: i64,
    target: i64,
    language: Language,
) -> Result<Outcome, String> {
    let body = json!({ "command_id": command, "target_id": target.to_string() });
    let path = format!("channels/{channel}/command-interactions");
    let answer = server.post(path, &body).send().await.map_err(|why| failed(&why, language))?;
    Ok(Outcome::read(&answer))
}

/// What the bot suggests for the one that's being typed. Nothing if it doesn't answer.
pub(crate) async fn suggest(
    server: &Server,
    channel: i64,
    entry: &Entry,
    given: &Given,
    typed: &str,
) -> Vec<Suggestion> {
    let (options, _) = entry.sent(given, Some(typed));
    let body = json!({ "command_id": entry.command, "options": options });
    let asked = server.post(format!("channels/{channel}/autocomplete"), &body);
    let answer: Value = asked.send().await.unwrap_or_default();
    let read = |one: &Value| {
        Some(Suggestion { name: value_of(&one["name"])?, value: value_of(&one["value"])? })
    };
    list(&answer["choices"]).filter_map(read).collect()
}

fn failed(failure: &Failure, language: Language) -> String {
    if failure.status == Some(NO_ANSWER) {
        return language.text("commands.errors.noResponse", &[]);
    }
    failure.text(language, None)
}

/// A form with files, as a browser sends one, and what's between its parts.
fn form(body: &Value, files: &[PathBuf]) -> std::io::Result<(String, Vec<u8>)> {
    let between = random::<16>().map(|byte| format!("{byte:02x}")).concat();
    let mut form = format!(
        "--{between}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\n\r\n{body}\r\n"
    )
    .into_bytes();
    for (at, path) in files.iter().enumerate() {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let kind = kind_of(&name);
        let name = name.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A");
        let head = format!(
            "--{between}\r\nContent-Disposition: form-data; name=\"files[{at}]\"; filename=\"{name}\"\r\n\
             Content-Type: {kind}\r\n\r\n"
        );
        form.extend(head.into_bytes());
        form.extend(std::fs::read(path)?);
        form.extend(b"\r\n");
    }
    form.extend(format!("--{between}--\r\n").into_bytes());
    Ok((between, form))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(all: &Value) -> Vec<Command> {
        list(all).filter_map(Command::read).collect()
    }

    fn some() -> Vec<Command> {
        let (weather, helper) =
            (json!({ "id": 5, "name": "Weather" }), json!({ "id": 6, "name": "Helper" }));
        read(&json!([
            { "id": 1, "type": 1, "name": "forecast", "description": "Tomorrow", "bot": weather, "options": [
                { "type": 3, "name": "city", "description": "Where", "required": true, "autocomplete": true, "min_length": 9 },
                { "type": 4, "name": "days", "min_value": 1, "max_value": 7 },
                { "type": 5, "name": "metric" },
                { "type": 11, "name": "map" },
                { "type": 99, "name": "newer" },
            ] },
            { "id": 2, "type": 1, "name": "admin", "description": "All of it", "bot": helper, "options": [
                { "type": 1, "name": "ban", "description": "Out", "options": [{ "type": 6, "name": "who", "required": true }] },
                { "type": 2, "name": "role", "options": [{ "type": 1, "name": "add", "options": [
                    { "type": 4, "name": "size", "choices": [{ "name": "Big", "value": 10 }] },
                ] }] },
            ] },
            { "id": 3, "type": 3, "name": "Quote", "bot": helper },
            { "id": 4, "type": 1, "name": "broadcast", "bot": weather, "options": [] },
        ]))
    }

    fn typed(all: &[(&str, &str)]) -> Given {
        let all = all.iter();
        all.map(|(name, said)| ((*name).to_owned(), Filled::Text((*said).to_owned()))).collect()
    }

    #[test]
    fn those_that_are_found() {
        let all = some();
        assert_eq!((all[2].on, all[2].entries.len()), (On::Message, 0));
        let names = |wanted: &str| -> Vec<String> {
            find(&all, wanted).iter().map(|one| one.name.clone()).collect()
        };
        assert_eq!(names(""), ["forecast", "broadcast", "admin ban", "admin role add"]);
        assert_eq!(names("ad"), ["admin ban", "admin role add", "broadcast"]);
        // The best one's bot is first, with all of its own.
        assert_eq!(names("CAST"), ["forecast", "broadcast"]);
        assert_eq!(names("b"), ["broadcast", "admin ban"]);
        assert!(names("nothing").is_empty());
        let ban = &find(&all, "admin ban")[0];
        assert_eq!((&*ban.description, ban.command, &*ban.bot.name), ("Out", 2, "Helper"));

        assert_eq!((wanted("/"), wanted("/we")), (Some(""), Some("we")));
        for other in ["", "we", "/we ather", "/a/b", &format!("/{}", "a".repeat(33))] {
            assert_eq!(wanted(other), None, "{other}");
        }
    }

    #[test]
    fn what_is_filled_in() {
        let (all, english) = (some(), Language::English);
        let forecast = &find(&all, "forecast")[0];
        assert_eq!(forecast.options.len(), 4);
        assert_eq!(forecast.missing(&typed(&[("city", "")])), ["city"]);
        assert!(forecast.missing(&typed(&[("city", "Rome")])).is_empty());
        let problem = |at: usize, said: &str| {
            forecast.options[at].problem(Some(&Filled::Text(said.into())), english)
        };
        // The bot knows better how long it may be.
        assert_eq!((problem(0, "Rome"), problem(1, ""), problem(1, "7")), (None, None, None));
        assert_eq!(problem(1, "x").as_deref(), Some("Not a number"));
        assert_eq!(problem(1, "inf").as_deref(), Some("Not a number"));
        assert_eq!(problem(1, "1.5").as_deref(), Some("Must be a whole number"));
        assert_eq!(problem(1, "0").as_deref(), Some("At least 1"));
        assert_eq!(problem(1, "8").as_deref(), Some("At most 7"));
        let mut name = forecast.options[0].clone();
        name.is_suggested = false;
        let short = name.problem(Some(&Filled::Text("Rome".into())), english);
        assert_eq!(short.as_deref(), Some("At least 9 characters"));
        let Some(From::Options(truth)) = forecast.options[2].from(english) else { panic!() };
        assert_eq!(truth.iter().map(|it| &*it.label).collect::<Vec<_>>(), ["True", "False"]);
        assert_eq!(forecast.options[1].from(english), None);

        let mut given = typed(&[("city", "Rome"), ("days", "3"), ("metric", "false")]);
        given.insert("map".into(), Filled::File("/a/map.png".into()));
        let (sent, files) = forecast.sent(&given, None);
        assert_eq!(files, [PathBuf::from("/a/map.png")]);
        assert_eq!(
            sent,
            json!([
                { "name": "city", "type": 3, "value": "Rome" },
                { "name": "days", "type": 4, "value": 3.0 },
                { "name": "metric", "type": 5, "value": false },
                { "name": "map", "type": 11, "value": 0 },
            ])
        );
        let (sent, _) = forecast.sent(&typed(&[("days", "2")]), Some("city"));
        assert_eq!(sent[0], json!({ "name": "city", "type": 3, "value": "", "focused": true }));

        let add = &find(&all, "admin role")[0];
        assert!(
            matches!(add.options[0].from(english), Some(From::Options(all)) if all[0].value == "10")
        );
        assert_eq!(
            add.sent(&typed(&[("size", "10")]), None).0,
            json!([{ "name": "role", "type": 2, "options": [{ "name": "add", "type": 1, "options": [
                { "name": "size", "type": 4, "value": 10.0 },
            ] }] }])
        );
        assert_eq!(
            find(&all, "admin ban")[0].sent(&Given::new(), None).0,
            json!([{ "name": "ban", "type": 1, "options": [] }])
        );
    }

    /// With the real server, and a bot that isn't there.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_server_takes_the_same() {
        use crate::server::wait_for;
        use crate::throwaway::Throwaway;

        const PASSWORD: &str = "correct horse";
        let throwaway = Throwaway::start();
        throwaway.register("ann", PASSWORD);
        let (ann, _) = throwaway.log_in("ann", PASSWORD).unwrap();
        let post =
            |path: &str, body: Value| -> Value { wait_for(ann.post(path, &body).send()).unwrap() };
        let guild = post("guilds", json!({ "name": "Test Guild" }));
        let channel = guild["channels"][0]["id"].as_i64().unwrap();
        let bot = post("applications", json!({ "name": "Weather" }));
        let joins =
            json!({ "client_id": bot["id"], "guild_id": guild["id"], "permissions": "3072" });
        post("oauth2/authorize", joins);
        let kept = Kept::default();
        assert_eq!(wait_for(kept.ask(&ann, channel, false)).as_deref(), Some(&[][..]));
        let commands = json!([
            { "name": "draw", "description": "On it", "options": [
                { "type": 11, "name": "map", "description": "What", "required": true },
            ] },
            { "name": "Quote", "type": 3 },
        ]);
        let address = throwaway.address();
        let as_bot = reqwest::Client::new()
            .put(format!("{address}/api/v10/applications/{}/commands", bot["id"]))
            .header("authorization", format!("Bot {}", bot["token"].as_str().unwrap()))
            .header("content-type", "application/json")
            .body(commands.to_string());
        assert!(network().block_on(as_bot.send()).unwrap().status().is_success());
        // They're still as they were a moment ago, unless that's not enough.
        assert_eq!(wait_for(kept.ask(&ann, channel, false)).unwrap().len(), 0);
        let all = wait_for(kept.ask(&ann, channel, true)).unwrap();
        assert_eq!(kept.of(channel).as_ref(), Some(&all));
        assert_eq!(all.iter().map(|one| one.on).collect::<Vec<_>>(), [On::Message, On::Nothing]);

        let folder = std::env::temp_dir().join(format!("voicaw-commands-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a \"map\".txt");
        std::fs::write(&file, "here").unwrap();
        let draw = &find(&all, "draw")[0];
        let run = |file: PathBuf| {
            let given = Given::from([("map".to_owned(), Filled::File(file))]);
            wait_for(super::run(&ann, channel, draw, &given, Language::English)).unwrap_err()
        };
        // It got as far as the bot: the server had the file.
        assert_eq!(run(file), "The application did not respond");
        assert_eq!(run(folder.join("gone")), "Upload failed");
        assert_eq!(wait_for(suggest(&ann, channel, draw, &Given::new(), "map")), []);
        let quote = wait_for(run_on(&ann, channel, all[0].id, 999, Language::English));
        assert!(quote.is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
