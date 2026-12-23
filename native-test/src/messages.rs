//! Made-up messages of the kinds a real chat has.
use std::{path::PathBuf, sync::Arc};

use gpui::SharedString;

pub struct Message {
    pub author: &'static str,
    pub colour: u32,
    pub time: SharedString,
    pub text: SharedString,
    pub picture: Option<Arc<std::path::Path>>,
}

const PEOPLE: [(&str, u32); 3] = [
    ("Alex", 0x5865f2),
    ("Test friend", 0x23a55a),
    ("Sam", 0xf0b232),
];

const TEXTS: [&str; 10] = [
    "ok",
    "Are we still on for tonight? 🎉 I can bring the **big** speaker and *maybe* snacks 🍕",
    "Have a look at https://example.com/a/long/link?with=things and tell me what you think",
    "今日はとても寒いですね。明日は雪が降るかもしれません。❄️",
    "สวัสดีครับ วันนี้อากาศดีมาก ไปกินข้าวกันไหม 🍜",
    "Привет! Как дела? Давно не виделись 👋🏽",
    "```rust\nfn main() {\n    println!(\"hello\");\n}\n```",
    "> what time was it again?\n\nEight, I think. ~~Seven~~ Eight. `20:00` 👨‍👩‍👧‍👦",
    "- milk\n- eggs\n- bread\n\nand whatever else you can think of",
    "This one is a longer message, the kind somebody writes when they have a lot to say about \
     their day and none of it fits on one line. It should wrap over several lines, and the list \
     has to work out how tall it is before it can be scrolled past, which is the slow part.",
];

impl Message {
    pub fn mine(ix: usize, text: String) -> Self {
        Self::new(ix, 0, text.into(), None)
    }

    fn new(ix: usize, who: usize, text: SharedString, picture: Option<PathBuf>) -> Self {
        let (author, colour) = PEOPLE[who];
        Self {
            author,
            colour,
            time: format!("{:02}:{:02}", (ix / 60) % 24, ix % 60).into(),
            text,
            picture: picture.map(Arc::from),
        }
    }
}

/// `count` messages, one in twenty with a picture from VOICAW_PICTURES (a folder), if it's set.
pub fn sample(count: usize) -> Vec<Message> {
    let mut pictures: Vec<PathBuf> = std::env::var_os("VOICAW_PICTURES")
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .collect();
    pictures.sort();
    (0..count)
        .map(|ix| {
            let picture = (ix % 20 == 7 && !pictures.is_empty())
                .then(|| pictures[(ix / 20) % pictures.len()].clone());
            Message::new(
                ix,
                (ix / 3) % 3,
                TEXTS[(ix * 7 + ix / 10) % 10].into(),
                picture,
            )
        })
        .collect()
}
