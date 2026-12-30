//! A call, as it's told of in a chat (`client/src/utils/callLog.js`). It's the server that says so: never somebody's message.

use serde::Deserialize;

use crate::i18n::Language;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Ended,
    Missed,
    Declined,
}

pub struct CallLog {
    outcome: Outcome,
    /// In seconds.
    lasted: u64,
    /// Who was in it.
    joined: Vec<i64>,
}

#[derive(Deserialize)]
struct Written {
    v: u64,
    outcome: Outcome,
    #[serde(default)]
    duration: serde_json::Value,
    #[serde(default)]
    joined: serde_json::Value,
}

/// Who called, and who was, unless that's a group.
pub struct Called<'a> {
    pub by: &'a str,
    pub is_mine: bool,
    pub other: Option<&'a str>,
}

impl CallLog {
    /// None if it's something newer than this app.
    pub fn read(content: &str) -> Option<Self> {
        let written: Written =
            serde_json::from_str(content).ok().filter(|it: &Written| it.v == 1)?;
        let lasted = written.duration.as_f64().unwrap_or(0.).max(0.);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "never below 0"
        )]
        let lasted = lasted as u64;
        let joined = written.joined.as_array().into_iter().flatten();
        let joined = joined.filter_map(serde_json::Value::as_i64).collect();
        Some(Self { outcome: written.outcome, lasted, joined })
    }

    pub(crate) fn was_joined_by(&self, person: i64) -> bool {
        self.outcome == Outcome::Ended && self.joined.contains(&person)
    }

    pub fn is_missed(&self, called: &Called) -> bool {
        self.outcome != Outcome::Ended && !called.is_mine
    }

    pub fn text(&self, called: &Called, language: Language) -> String {
        let Called { by, is_mine, other } = called;
        match (self.outcome, other) {
            (Outcome::Ended, _) => {
                let length = length(self.lasted, language);
                language.text("chat.callLog.ended", &[("caller", by), ("length", &length)])
            }
            _ if !is_mine => language.text("chat.callLog.missed", &[("caller", by)]),
            (_, None) => language.text("chat.callLog.nobodyAnswered", &[]),
            (Outcome::Declined, Some(other)) => {
                language.text("chat.callLog.declined", &[("callee", other)])
            }
            (_, Some(other)) => language.text("chat.callLog.noAnswer", &[("callee", other)]),
        }
    }
}

/// "a few seconds", "an hour and 5 minutes".
fn length(seconds: u64, language: Language) -> String {
    let of = |key, count| language.plural_text(key, count, &[]);
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    match (hours, minutes) {
        (0, 0) => language.text("chat.callLog.length.seconds", &[]),
        (0, minutes) => of("chat.callLog.length.minutes", minutes),
        (hours, 0) => of("chat.callLog.length.hours", hours),
        (hours, minutes) => {
            let hours = of("chat.callLog.length.hours", hours);
            let minutes = of("chat.callLog.length.restMinutes", minutes);
            let values: &crate::i18n::Values = &[("hours", &hours), ("minutes", &minutes)];
            language.text("chat.callLog.length.hoursAndMinutes", values)
        }
    }
}
