use serde_json::{Value, json};

use super::{
    preview::{Block, Style, preview},
    *,
};
use crate::theme::Colour;

/// Made by vectors/editor.mjs: what today's message box does.
const VECTORS: &str = include_str!("../../../vectors/data/editor.json");

struct People;

impl Names for People {
    fn person(&self, id: &str) -> Option<String> {
        Some(match id {
            "7" => "Ann".into(),
            "12" => "Bob Smith".into(),
            _ => return None,
        })
    }
    fn role(&self, id: &str) -> Option<(String, Option<Colour>)> {
        Some(match id {
            "3" => ("Admins".into(), Some(Colour(0xff88_00ff))),
            "4" => ("Plain".into(), None),
            _ => return None,
        })
    }
    fn channel(&self, id: &str) -> Option<String> {
        (id == "5").then(|| "general".into())
    }
}

fn vectors(kind: &str) -> Vec<Value> {
    let all: Value = serde_json::from_str(VECTORS).unwrap();
    let cases = all[kind].as_array().unwrap().clone();
    assert!(cases.len() > 20, "{kind}");
    cases
}

fn as_today(object: &Object) -> Value {
    match object {
        Object::Attachment { id, name } => json!({ "type": "attachment", "id": id, "name": name }),
        Object::SentAttachment { name, markup } => {
            json!({ "type": "sentAttachment", "name": name, "markup": markup })
        }
        Object::CustomEmoji { id, name } => {
            json!({ "type": "customEmoji", "id": id, "name": name, "url": "x" })
        }
        Object::Person { id, name } => json!({ "type": "mention", "id": id, "name": name }),
        Object::Role { id, name, colour } => {
            let colour = colour.map(|colour| format!("#{:06x}", colour.0 >> 8));
            json!({ "type": "roleMention", "id": id, "name": name, "color": colour })
        }
        Object::Channel { id, name } => json!({ "type": "channelMention", "id": id, "name": name }),
        Object::Time { unix, style } => {
            let style = style.map(String::from).unwrap_or_default();
            json!({ "type": "timestamp", "unix": unix, "style": style })
        }
    }
}

#[test]
fn reads_and_writes_messages_as_today() {
    for case in vectors("documents") {
        let message = case["message"].as_str().unwrap();
        let content = Content::parse(message, &People);
        assert_eq!(content.text(), case["text"], "{message}");
        let objects: Vec<_> =
            content.objects(0..content.text().len()).iter().map(as_today).collect();
        assert_eq!(json!(objects), case["objects"], "{message}");
        assert_eq!(content.message(), case["back"], "{message}");
    }
}

#[test]
fn deletes_words_as_today() {
    for case in vectors("deletions") {
        let mut editor = Editor::new(None);
        editor.set(case["text"].as_str().unwrap(), &People);
        editor.move_to(case["before"].as_str().unwrap().len(), false);
        assert_eq!(editor.before_cursor(), case["beforeCaret"], "{case}");
        let direction =
            if case["direction"] == "back" { Direction::Back } else { Direction::Forward };
        editor.delete(direction, By::Word);
        assert_eq!(editor.message(), case["left"], "{case}");
        assert_eq!(&editor.text()[..editor.selection().head], case["leftBefore"], "{case}");
    }
}

#[test]
fn previews_markdown_as_today() {
    for case in vectors("previews") {
        let text = case["text"].as_str().unwrap();
        let ours: Vec<_> = text
            .split('\n')
            .zip(preview(text))
            .map(|(line, shown)| {
                let block = shown.block.map(|block| match block {
                    Block::Quote => "md-quote".to_owned(),
                    Block::Code { starts, ends } => format!(
                        "md-code-block{}{}",
                        if starts { " md-code-block-start" } else { "" },
                        if ends { " md-code-block-end" } else { "" },
                    ),
                });
                let mut all = vec![json!(block)];
                for (range, style) in shown.spans.into_iter().filter(|(range, _)| !range.is_empty())
                {
                    let class = match style {
                        Style::Syntax => "md-syntax",
                        Style::Bold => "md-bold",
                        Style::Italic => "md-italic",
                        Style::Underline => "md-underline",
                        Style::Strike => "md-strike",
                        Style::Spoiler => "md-spoiler",
                        Style::Code => "md-code",
                    };
                    all.push(json!([
                        to_utf16(line, range.start),
                        to_utf16(line, range.end),
                        class
                    ]));
                }
                Value::from(all)
            })
            .collect();
        assert_eq!(json!(ours), case["lines"], "{text:?}");
    }
}

fn typed(text: &str) -> Editor {
    let mut editor = Editor::new(None);
    editor.type_text(text);
    editor
}

#[test]
fn undoes_typing_together_and_pauses_apart() {
    let mut editor = Editor::new(None);
    for letter in ["H", "i", " ", "🎉"] {
        editor.type_text(letter);
    }
    editor.end_step();
    editor.type_text("!");
    editor.undo();
    assert_eq!((editor.text(), editor.selection()), ("Hi 🎉", Selection::at(7)));
    editor.undo();
    assert_eq!((editor.text(), editor.selection()), ("", Selection::at(0)));
    editor.undo();
    editor.redo();
    editor.redo();
    editor.redo();
    assert_eq!((editor.text(), editor.selection()), ("Hi 🎉!", Selection::at(8)));
    editor.undo();
    editor.type_text("?");
    editor.redo();
    assert_eq!(editor.text(), "Hi 🎉?");
}

#[test]
fn undoes_typing_somewhere_else_apart() {
    let mut editor = typed("one two");
    editor.end_step();
    editor.type_text("!");
    editor.move_to(0, false);
    editor.type_text("x");
    editor.undo();
    assert_eq!((editor.text(), editor.selection()), ("one two!", Selection::at(0)));
}

#[test]
fn keeps_objects_when_undoing() {
    let mut editor = Editor::new(None);
    editor.set("Hi <@7> and <@12>", &People);
    editor.select_all();
    editor.type_text("x");
    editor.undo();
    assert_eq!(editor.message(), "Hi <@7> and <@12>");
    assert_eq!(editor.selection().range(), 0..editor.text().len());
}

#[test]
fn backspace_takes_a_whole_emoji_but_one_thai_mark() {
    for (text, left) in [
        ("a👨‍👩‍👧‍👦", "a"),
        ("a👋🏽", "a"),
        ("a🇯🇵", "a"),
        ("a❤️", "a"),
        ("ที่", "ที"),
        ("e\u{301}", "e"),
        ("a\n", "a"),
        ("", ""),
    ] {
        let mut editor = typed(text);
        editor.delete(Direction::Back, By::Character);
        assert_eq!(editor.text(), left, "{text}");
    }
    let mut editor = typed("ที่x");
    editor.move_to(0, false);
    editor.delete(Direction::Forward, By::Character);
    assert_eq!(editor.text(), "x");
}

#[test]
fn moves_by_characters_and_words() {
    let mut editor = typed("one 👨‍👩‍👧 two");
    editor.move_by(Direction::Back, By::Word, false);
    assert_eq!(&editor.text()[editor.selection().head..], "two");
    editor.move_by(Direction::Back, By::Character, false);
    editor.move_by(Direction::Back, By::Character, true);
    assert_eq!(editor.copy().unwrap(), "👨‍👩‍👧");
    editor.move_by(Direction::Back, By::Character, false);
    assert_eq!(editor.selection(), Selection::at(4));
    editor.move_to(0, false);
    editor.move_by(Direction::Forward, By::Word, false);
    assert_eq!(editor.selection(), Selection::at(if cfg!(windows) { 4 } else { 3 }));
    let thai = "ไปกินข้าว กัน";
    assert_eq!(&thai[words::word_at(thai, 7)], "กิน");
    let mut editor = typed(&format!("{thai}\nx"));
    editor.move_by(Direction::Back, By::Word, false);
    editor.move_by(Direction::Back, By::Word, false);
    editor.move_by(Direction::Back, By::Word, true);
    assert_eq!(editor.copy().unwrap(), "กัน");
    let mut editor = typed("one 👨‍👩‍👧 two");
    editor.move_to(0, false);
    assert_eq!(words::word_at(editor.text(), 1), 0..3);
    // Past the end of the line: its last word.
    assert_eq!(words::word_at(editor.text(), editor.text().len()), 23..26);
}

#[test]
fn copies_message_text_and_pastes_it_back() {
    let mut editor = Editor::new(None);
    editor.set("Hi <@7> <:cat:12>\n<t:5:R>", &People);
    editor.select_all();
    let cut = editor.cut().unwrap();
    assert_eq!((cut.as_str(), editor.text()), ("Hi <@7> <:cat:12>\n<t:5:R>", ""));
    assert_eq!(editor.cut(), None);
    editor.paste(&cut, &cut, &People);
    assert_eq!(editor.content().objects(0..editor.text().len()).len(), 3);
    assert_eq!(editor.message(), cut);
}

#[test]
fn undoing_a_cleaned_link_gives_it_back_as_pasted() {
    let mut editor = typed("see ");
    editor.paste("https://a.example/?utm_source=x", "https://a.example/", &NoNames);
    assert_eq!(editor.text(), "see https://a.example/");
    editor.undo();
    assert_eq!(editor.text(), "see https://a.example/?utm_source=x");
    editor.undo();
    assert_eq!(editor.text(), "see ");
}

#[test]
fn a_typed_time_becomes_one() {
    let mut editor = Editor::new(None);
    for c in "<t:x> at <t:1766534400:R> <t:".chars() {
        editor.type_text(&c.to_string());
    }
    assert_eq!(editor.text(), "<t:x> at \u{fffc} <t:");
    assert_eq!(editor.selection(), Selection::at(editor.text().len()));
    assert_eq!(editor.message(), "<t:x> at <t:1766534400:R> <t:");
}

#[test]
fn refuses_what_makes_it_too_long() {
    let mut editor = Editor::new(Some(5));
    editor.type_text("123🎉");
    editor.type_text("4");
    assert_eq!(editor.text(), "123🎉");
    editor.insert_attachments([(1, "a.png".into()), (2, "b.png".into())]);
    assert_eq!(editor.message(), "123🎉![a.png](attachment:1) ![b.png](attachment:2)");
    editor.type_text("x");
    editor.delete(Direction::Back, By::Character);
    assert_eq!(editor.message(), "123🎉![a.png](attachment:1) ");
    editor.remove_attachment(1);
    assert_eq!((editor.text(), editor.selection()), ("123🎉 ", Selection::at(8)));
}

#[test]
fn completes_what_is_being_typed() {
    let mut editor = typed("one\nhi @an");
    let mut ann = Content::from(Object::Person { id: "7".into(), name: "Ann".into() });
    ann.push(&Content::plain(" "));
    editor.complete(3, &ann);
    assert_eq!(editor.message(), "one\nhi <@7> ");
    editor.complete(500, &ann);
    assert_eq!(editor.message(), "one\n<@7> ");
}

#[test]
fn composes_with_an_input_method() {
    let mut editor = typed("a b");
    editor.move_to(2, false);
    editor.compose(None, "k", Some(1..1));
    editor.compose(None, "か", Some(3..3));
    editor.compose(None, "漢字", Some(0..6));
    assert_eq!((editor.text(), editor.composing()), ("a 漢字b", Some(2..8)));
    assert_eq!(editor.selection().range(), 2..8);
    editor.commit(None, "感じ");
    assert_eq!(
        (editor.text(), editor.composing(), editor.selection()),
        ("a 感じb", None, Selection::at(8))
    );
    editor.undo();
    assert_eq!((editor.text(), editor.selection()), ("a b", Selection::at(2)));
    editor.compose(None, "か", None);
    editor.compose(None, "", None);
    assert_eq!((editor.text(), editor.composing()), ("a b", None));
}

#[test]
fn counts_places_as_windowing_systems_do() {
    let text = "a🎉é";
    assert_eq!([0, 1, 5, 7].map(|at| to_utf16(text, at)), [0, 1, 3, 4]);
    assert_eq!([0, 1, 2, 3, 4, 9].map(|units| from_utf16(text, units)), [0, 1, 1, 5, 7, 7]);
}

#[test]
fn a_field_keeps_what_was_typed() {
    let mut line = Editor::field(Field::Line, "<@7>", None);
    line.paste(" a\r\nb <t:0>", "", &NoNames);
    line.commit(None, "<t:1:R>");
    assert_eq!(line.message(), "<@7> ab <t:0><t:1:R>");
    line.undo();
    assert_eq!(line.message(), "<@7> ab <t:0>");
    line.undo();
    line.undo();
    assert_eq!(line.message(), "<@7>");
    let mut lines = Editor::field(Field::Lines, "", None);
    lines.type_text("a\nb");
    assert_eq!(lines.message(), "a\nb");
    let mut wrapped = Editor::field(Field::Wrapped, "", Some(6));
    wrapped.paste("a\r\n\nb\nc and more", "", &NoNames);
    assert_eq!(wrapped.message(), "a b c ");
}

#[test]
fn a_field_takes_as_much_as_fits() {
    let mut line = Editor::field(Field::Line, "ab", Some(5));
    line.paste("cd🎉e", "", &NoNames);
    assert_eq!(line.message(), "abcd");
    line.type_text("efg");
    assert_eq!(line.message(), "abcde");
    line.select_all();
    line.type_text("123456");
    assert_eq!(line.message(), "12345");
}

#[test]
fn dragging_moves_or_copies() {
    let mut editor = Editor::with("one <:cat:12> two", Some(20), &NoNames);
    let whole = editor.text().len();
    editor.select(Selection { anchor: 4, head: whole - 3 });
    editor.drag_to(5, false);
    assert_eq!(editor.message(), "one <:cat:12> two");
    editor.drag_to(whole, false);
    assert_eq!(editor.message(), "one two<:cat:12> ");
    assert_eq!(editor.selection().range(), 7..whole);
    editor.undo();
    assert_eq!(editor.message(), "one <:cat:12> two");
    assert_eq!(editor.selection().range(), 4..whole - 3);
    // Too long with another of it.
    editor.drag_to(0, true);
    assert_eq!(editor.message(), "one <:cat:12> two");
    editor.select(Selection { anchor: 3, head: 0 });
    editor.drag_to(whole, true);
    assert_eq!(editor.message(), "one <:cat:12> twoone");
    editor.drag_to(0, false);
    assert_eq!(editor.message(), "oneone <:cat:12> two");
}

#[test]
fn a_secret_stays_one() {
    let mut secret = Editor::field(Field::Secret, "two words", None);
    secret.move_by(Direction::Back, By::Word, true);
    assert_eq!(secret.selection(), Selection { anchor: 9, head: 0 });
    assert_eq!((secret.copy(), secret.cut()), (None, None));
    assert_eq!(secret.text(), "two words");
    secret.type_text("x");
    secret.undo();
    assert_eq!(secret.text(), "x");
    secret.type_text(" y z");
    secret.delete(Direction::Back, By::Word);
    assert_eq!(secret.text(), "");
}

#[test]
fn what_is_fixed_is_only_read_and_copied() {
    let mut editor = Editor::field(Field::Line, "", None);
    editor.fix("a link");
    editor.select_all();
    editor.type_text("x");
    editor.paste("y", "y", &People);
    editor.delete(Direction::Back, By::Word);
    editor.compose(None, "z", None);
    editor.commit(None, "z");
    editor.undo();
    editor.drag_to(0, true);
    assert_eq!(editor.cut(), None);
    assert_eq!(editor.text(), "a link");
    assert_eq!(editor.copy().as_deref(), Some("a link"));
    editor.fix("another");
    assert_eq!(editor.text(), "another");
}
