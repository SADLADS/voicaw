//! Who a message's from and when it was sent, as its first line, or in compact chats before its text; and what's said of it
//! after that: edited, pinned, a warning.

use gpui::{FontWeight, SharedString, px};
use voicaw_client::dates::Moment;
use voicaw_client::theme::{Colour, Colours};

use super::Texts;
use super::words::{Inline, Row, Target, Words};
use crate::rich_text::Look;
use crate::ui::{TEXT, colour};

/// Why nobody can be sure of a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// It's signed, but not by who the server says.
    Forged,
    /// The server delivered it again, or somewhere else.
    Misplaced,
}

/// What's said of a message beside its time, or after its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub is_edited: bool,
    /// What it said before can be looked at.
    pub has_versions: bool,
    pub is_pinned: bool,
    /// From before messages in groups were signed.
    pub is_unsigned: bool,
    pub doubt: Option<Doubt>,
}

/// What's around a message's text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Around {
    /// Whose it is. None if that's said above another one of theirs.
    pub name: Option<Name>,
    /// It's after the name, unless there's none or the text is on the same line. In milliseconds.
    pub at: Option<i64>,
    pub marks: Marks,
    /// The name is on the text's own line.
    pub is_compact: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub words: SharedString,
    /// None: as all text.
    pub shade: Option<Colour>,
    /// What it is if it's not a person, and what the pointer's told of that.
    pub tag: Option<(SharedString, SharedString)>,
    /// There's more to see of whoever it is.
    pub is_pressed: bool,
}

pub(super) const SMALL: f32 = 11.;
const NAME: f32 = 15.;

impl Around {
    /// Marks go after the text of one that has nothing above it.
    pub(super) fn is_marked_after(&self) -> bool {
        self.at.is_none() && (self.marks.is_edited || self.marks.is_pinned)
    }

    /// The line above the text, if there's one.
    pub(super) fn line(&self, texts: &Texts, colours: &Colours) -> Option<Words> {
        let mut row = Row::default();
        self.before(&mut row, texts, colours);
        let is_any = !row.is_empty();
        is_any.then(|| row.done(Look::plain(px(TEXT), colour(colours.fg)), super::LINE_HEIGHT))
    }

    /// What stands before the text.
    pub(super) fn before(&self, row: &mut Row, texts: &Texts, colours: &Colours) {
        let Some(name) = &self.name else { return };
        let muted = Look::plain(px(SMALL), colour(colours.fg_muted));
        let small = Look { tabular: true, ..muted };
        if self.is_compact
            && let Some(at) = self.at
        {
            let time = texts.dates.time(Moment::here(at)).into();
            row.object(Inline::Before(time, exactly(texts, at), small.colour), small, false);
        }
        let is_over = texts.over == Some(Target::Author);
        let shade = colour(name.shade.unwrap_or(colours.fg));
        let look = Look { weight: FontWeight::SEMIBOLD, ..Look::plain(px(NAME), shade) };
        let range = row.add(&name.words, Look { underline: is_over, ..look });
        if name.is_pressed {
            row.targets.push((range, Target::Author));
        }
        row.add(" ", Look::plain(px(TEXT), shade));
        if let Some((words, hint)) = &name.tag {
            let shades = (colour(colours.accent), colour(colours.on_accent));
            let range = row.object(Inline::Tag(words.clone(), shades), small, false);
            row.targets.push((range, Target::Hint(hint.clone())));
            row.add(" ", Look::plain(px(TEXT), shade));
        }
        if let Some(at) = self.at {
            let moment = Moment::here(at);
            if !self.is_compact {
                row.object(Inline::Gap(5.), small, false);
                let range = row.add(&texts.dates.date_and_time(moment), small);
                row.targets.push((range, Target::Hint(exactly(texts, at))));
            }
            if self.is_compact && self.marks != Marks::default() {
                row.object(Inline::Gap(5.), small, false);
            }
            self.marks(row, small, if self.is_compact { 0. } else { 6. }, texts, colours);
            if self.is_compact && self.marks != Marks::default() {
                // Nothing's seen between it and the text, but it isn't one word with it.
                row.object(Inline::Gap(0.), small, false);
            }
        }
    }

    /// What stands after the text.
    pub(super) fn after(&self, row: &mut Row, texts: &Texts, colours: &Colours) {
        if !self.is_marked_after() {
            return;
        }
        let muted = colour(colours.fg_muted);
        let Marks { is_edited, has_versions, is_pinned, .. } = self.marks;
        if is_edited {
            let small = Look { tabular: true, ..Look::plain(px(NAME * 0.7), muted) };
            row.object(Inline::Gap(9.), small, false);
            edited(row, &texts.said.edited_after, small, has_versions, texts);
        }
        if is_pinned {
            pin(row, 6., NAME * 0.75, Look::plain(px(NAME), muted), texts);
        }
    }

    fn marks(&self, row: &mut Row, small: Look, gap: f32, texts: &Texts, colours: &Colours) {
        let Marks { is_edited, has_versions, is_pinned, is_unsigned, doubt } = self.marks;
        if is_edited {
            row.object(Inline::Gap(gap), small, false);
            edited(row, &texts.said.edited, Look { italic: true, ..small }, has_versions, texts);
        }
        if is_pinned {
            pin(row, 6., SMALL * 0.75, small, texts);
        }
        let mut warn = |(words, why): &(SharedString, SharedString), look: Look| {
            row.object(Inline::Gap(6.), small, false);
            let range = row.add(words, Look { italic: true, ..look });
            row.targets.push((range, Target::Hint(why.clone())));
        };
        if is_unsigned {
            warn(&texts.said.unsigned, small);
        }
        if let Some(doubt) = doubt {
            let words = match doubt {
                Doubt::Forged => &texts.said.forged,
                Doubt::Misplaced => &texts.said.misplaced,
            };
            let colour = colour(colours.danger_text);
            warn(words, Look { weight: FontWeight::SEMIBOLD, colour, ..small });
        }
    }
}

/// To the second, for the pointer.
pub fn exactly(texts: &Texts, at: i64) -> SharedString {
    let at = Moment::here(at);
    format!("{}, {}", texts.dates.date(at), texts.dates.time_with_seconds(at)).into()
}

fn edited(row: &mut Row, words: &str, look: Look, has_versions: bool, texts: &Texts) {
    let is_over = has_versions && texts.over == Some(Target::Versions);
    let range = row.add(words, Look { underline: is_over, ..look });
    if has_versions {
        row.targets.push((range, Target::Versions));
    }
}

fn pin(row: &mut Row, gap: f32, side: f32, look: Look, texts: &Texts) {
    let range = row.object(
        Inline::Pin(px(gap), px(side), look.colour, texts.said.pinned.clone()),
        look,
        false,
    );
    row.targets.push((range, Target::Hint(texts.said.pinned.clone())));
}
