//! Today's app with somebody logged in, for as long as the test lasts.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

use super::Throwaway;

pub(crate) struct Today {
    process: Child,
    asks: ChildStdin,
    says: BufReader<ChildStdout>,
    pub(crate) id: i64,
}

impl Drop for Today {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Throwaway {
    pub(crate) fn todays_app(&self, username: &str, password: &str) -> Today {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/throwaway/chats.mjs");
        let mut process = Command::new("node")
            .args([script, &self.address(), username, password])
            .env("NODE_NO_WARNINGS", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let asks = process.stdin.take().unwrap();
        let says = BufReader::new(process.stdout.take().unwrap());
        let mut today = Today { process, asks, says, id: 0 };
        today.id = today.answer().unwrap().as_i64().unwrap();
        today
    }
}

impl Today {
    fn answer(&mut self) -> Result<Value, String> {
        loop {
            let mut line = String::new();
            assert_ne!(self.says.read_line(&mut line).unwrap(), 0, "today's app stopped");
            // Whatever else is written is some library's.
            let Some(answer) = line.strip_prefix('\u{1}') else { continue };
            let mut answer: Value = serde_json::from_str(answer).unwrap();
            return match answer["error"].as_str() {
                Some(error) => Err(error.to_owned()),
                None => Ok(answer["ok"].take()),
            };
        }
    }

    /// `[what, ...]`, as `chats.mjs` has them.
    pub(crate) fn try_to(&mut self, what: Value) -> Result<Value, String> {
        writeln!(self.asks, "{what}").unwrap();
        self.answer()
    }

    pub(crate) fn does(&mut self, what: Value) -> Value {
        let asked = what.to_string();
        self.try_to(what).unwrap_or_else(|error| panic!("{asked}: {error}"))
    }

    pub(crate) fn number(&mut self, what: Value) -> i64 {
        self.does(what).as_i64().unwrap()
    }

    /// What it reads in a chat: `[id, text]` of each.
    pub(crate) fn texts(&mut self, with: &Value) -> Vec<Value> {
        let (what, text) =
            if with.is_string() { ("readGroup", "text") } else { ("read", "plaintext") };
        let rows = self.does(json!([what, with]));
        rows.as_array().unwrap().iter().map(|row| json!([row["id"], row[text]])).collect()
    }
}
