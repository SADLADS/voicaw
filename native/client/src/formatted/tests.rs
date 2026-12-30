use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;
use crate::emoji::is_only_emoji;

/// Made by vectors/formatted.mjs: what today's app makes of them.
const VECTORS: &str = include_str!("../../../vectors/data/formatted.json");

/// What the two parsers don't read alike, all of it nothing anybody means: a second `#` in a heading, marks right after
/// a quote's `>`, escapes in an address after a `[` that's never closed.
const DIFFERENT: &[&str] = &[
    "[<`__1. https://x.y/zhttps://x.y/z\\!é**",
    "# # > \n  ||",
    "> ||&amp;\\[\\<b>\\~~\n`",
    "# # @here<:cat_1:1>q@x.yz||**1. ",
    "1. éwww.x.y:smile:\\  \n  ` `awww.x.y",
    "\n<<@7>b c[<é](www.x.y<:cat_1:1>",
    "[__https://x.y/z>```js\n@hereb c  ```js\n><t:1>",
    ">__<t:1>_",
    "<:cat_1:1>*🎉> ](<> \n\n1. \\\n  \\~~",
    "q@x.yz_www.x.y\n\n\\> > <t:1>",
];

fn line_as_today(line: &Line) -> Value {
    let pieces = line.iter().map(|Piece { what, style }| {
        let what = match what {
            What::Text(text) => json!({ "text": text }),
            What::Person(id) => json!({ "person": id }),
            What::Role(id) => json!({ "role": id }),
            What::Channel(id) => json!({ "channel": id }),
            What::CustomEmoji { id, name } => json!({ "custom": [name, id] }),
            What::Emoji { text, id } => json!({ "emoji": [text, id] }),
            What::Everyone(who) => json!({ "everyone": who }),
            What::Time { unix, style } => {
                json!({ "time": [unix.to_string(), style.map(String::from).unwrap_or_default()] })
            }
            What::Attached { address, name } => json!({ "picture": [address, name] }),
        };
        let styles = [
            (style.is_bold, 'b'),
            (style.is_code, 'c'),
            (style.is_italic, 'i'),
            (style.is_struck, 's'),
            (style.is_underlined, 'u'),
        ];
        let styles: String = styles.iter().filter(|(is, _)| *is).map(|(_, name)| name).collect();
        let link = style.link.as_ref().map(|link| json!([link.address, link.title]));
        json!([what, styles, link, style.spoiler])
    });
    pieces.collect()
}

fn as_today(blocks: &[Block]) -> Value {
    let blocks = blocks.iter().map(|block| match block {
        Block::Paragraph(line) => json!({ "p": line_as_today(line) }),
        Block::Blank => json!("blank"),
        Block::Heading(level, line) => json!({ format!("h{level}"): line_as_today(line) }),
        Block::Quote(inside) => json!({ "quote": as_today(inside) }),
        Block::List { first, items } => {
            let items: Value = items.iter().map(|item| as_today(item)).collect();
            json!({ "list": [first, items] })
        }
        Block::Code { language, text } => json!({ "code": [language, text] }),
    });
    blocks.collect()
}

#[test]
fn reads_messages_as_todays_app_does() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    let texts = vectors["texts"].as_array().unwrap();
    let (mut different, mut shown) = (Vec::new(), String::new());
    for case in texts {
        let text = case[0].as_str().unwrap();
        let ours = as_today(&read(text));
        if ours != case[1] {
            shown += &format!("{text:?}\n  today {}\n  ours  {ours}\n", case[1]);
            different.push(text);
        }
    }
    assert_eq!(different, DIFFERENT, "of {}:\n{shown}", texts.len());
    for case in vectors["only"].as_array().unwrap() {
        assert_eq!(is_only_emoji(case[0].as_str().unwrap()), case[1], "{}", case[0]);
    }
}

#[test]
fn ones_own_emoji_can_be_called_as_a_standard_one() {
    let line = |text: &str| match &read(text)[..] {
        [Block::Paragraph(line)] => line_as_today(line),
        other => panic!("{other:?}"),
    };
    assert_eq!(line("<:cat:12>"), json!([[{ "custom": ["cat", "12"] }, "", null, null]]));
    assert_eq!(line(":cat:"), json!([[{ "emoji": ["🐱", "cat"] }, "", null, null]]));
}

#[test]
fn no_message_takes_long_or_breaks_it() {
    let marks = [
        ">", "> ", "- ", "*", "**a ", "_a", "[", "![", "||", "`", "``a", "<", "1. ", "[a](", "~~",
        "\\", "&", ":a", "@", "www.", "<@", "a@", "🎉", "\n",
    ];
    for mark in marks {
        let started = Instant::now();
        // As long as a message can be.
        read(&mark.repeat(4000 / mark.len()));
        assert!(started.elapsed() < Duration::from_secs(2), "{mark:?}: {:?}", started.elapsed());
    }
}

#[test]
fn a_messages_texts_have_spoilers_of_their_own() {
    let mut count = 0;
    let mut numbers = |text| {
        let blocks = read_on(text, &mut count);
        let [Block::Paragraph(pieces)] = &*blocks else { panic!("a line") };
        pieces.iter().filter_map(|piece| piece.style.spoiler).collect::<Vec<_>>()
    };
    let (first, second) = (numbers("||a|| ||b||"), numbers("||c||"));
    assert_eq!((first.len(), second.len()), (2, 1));
    assert!(!first.contains(&second[0]) && first[0] != first[1]);
}
