//! A line of a message as a paragraph: how its pieces look, and which of them do something.

use std::f32::consts::PI;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, Entity, FontWeight, Hsla, Pixels, Point, SharedString, Transformation, div,
    prelude::*, px, radians, size,
};
use voicaw_client::attachment::Address;
use voicaw_client::editor::OBJECT;
use voicaw_client::formatted::{Line, Link, Piece, Style, What};
use voicaw_client::theme::Colours;

use super::attached::{Attached, MIDDLE, Sits};
use super::head::{Around, SMALL};
use super::{Look as Whole, Texts};
use crate::assets::icon;
use crate::clock::now;
use crate::pictures::{Chosen, Emoji, Gallery, PictureView, Shot};
use crate::rich_text::{Align, Backdrop, Look, Object, Paragraph, RichText};
use crate::ui::{colour, icon, text, tip};

/// A row of a line that has several, as they were typed.
pub struct Words {
    pub paragraph: Rc<Paragraph>,
    /// Each, and whether it's hidden.
    objects: Vec<(Inline, bool)>,
    pub targets: Vec<(Range<usize>, Target)>,
    /// It's this instead, over the whole row (what's called something has its name as text, only to be copied), and whether it's hidden by a spoiler and by which.
    pub alone: Option<(Entity<Attached>, Option<u16>)>,
}

/// What isn't text in it.
pub(super) enum Inline {
    Gap(f32),
    /// When it was sent, left of where the line starts; and to the second, for the pointer.
    Before(SharedString, SharedString, Hsla),
    /// What's before it, how wide it is, and what it's called.
    Pin(Pixels, Pixels, Hsla, SharedString),
    /// What somebody is, and its colours: behind it and its own.
    Tag(SharedString, (Hsla, Hsla)),
    LargeEmoji(String),
    CustomEmoji {
        id: String,
        name: String,
        size: Pixels,
        is_large: bool,
    },
    /// Of a channel, in the colour and size of its name.
    Icon(&'static str, Pixels, Hsla),
    File(Entity<Attached>, String),
}

/// What's done with a message.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Its menu's wanted, here.
    Menu(Point<Pixels>),
    /// With this, or not any more.
    React(Arc<str>),
    /// With one that's picked, beside this.
    AddReaction(Bounds<Pixels>),
    /// Who reacted, and with this first.
    Reactions(Option<Arc<str>>),
    Reply,
    Forward,
    Edit,
    /// Or unpinned.
    Pin,
    /// Starts a thread from it.
    Thread,
    Copy,
    Versions,
    /// Those of its links, for everybody.
    RemovePreviews {
        asks: bool,
    },
    Delete {
        asks: bool,
    },
    /// To whoever runs the server.
    Report,
}

/// What's under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// Whose message it is.
    Author,
    /// The same, pressed: a name or a picture that's there.
    Card(Bounds<Pixels>),
    /// Somebody it speaks of, who only has a menu.
    Person(i64),
    /// What can be done with them, there. None: with whose message it is.
    PersonMenu(Option<i64>, Point<Pixels>),
    /// What it said before it was edited.
    Versions,
    /// The message it answers, by its id.
    Answered(i64),
    /// All that's pinned in the chat.
    Pins,
    /// All of the channel's threads, or one of them.
    Threads,
    Thread(i64),
    /// For these answers of the poll it is, by their ids. For none: not any more.
    Vote(Vec<String>),
    /// Who chose this answer.
    Voters(String),
    /// To the poll, by anybody.
    AddAnswer(String),
    /// One that was added, by its id.
    RemoveAnswer(String),
    EndPoll,
    Link(Arc<Link>),
    /// One of its pictures, to look at it by itself.
    Picture(Arc<Shot>),
    /// Likewise, with the message's others.
    Gallery(Arc<Gallery>),
    /// What can be done with one of them, there.
    PictureMenu(Arc<Shot>, Point<Pixels>),
    /// A book or PDF to be read, and what it's called.
    Document(Arc<Address>, SharedString),
    /// Hidden so far.
    Spoiler(u16),
    Channel(String),
    /// What a bot's asked with, by its name: a button, or what's chosen of these.
    Ask(Arc<str>, Option<Vec<String>>),
    /// What a bot said to them alone isn't wanted any more.
    Dismiss,
    /// Who chose what in a poll that's over, which the server hasn't said yet.
    Reveal,
    /// A link to a page of the app itself: where in it.
    Page(String),
    /// What was picked beside it, or in its menu.
    Do(Act),
    /// It couldn't be sent: once more, or never.
    Retry,
    Discard,
    /// It only says something of itself.
    Hint(SharedString),
}

impl Target {
    /// What somebody wants with one of its pictures.
    pub(super) fn of(chosen: &Chosen, view: &Entity<PictureView>, cx: &App) -> Self {
        let shot = Arc::new(view.read(cx).shot());
        match chosen {
            Chosen::Look => Self::Picture(shot),
            Chosen::Menu(at) => Self::PictureMenu(shot, *at),
        }
    }
}

/// Of the text around it.
pub(super) const EMOJI: f32 = 1.375;
const EMOJI_MARGIN: f32 = 0.05;
const EMOJI_BELOW: f32 = 0.3;
const LARGE_EMOJI: Pixels = px(48.);
const CODE: f32 = 0.875;

/// Between two pieces, what's still being put together.
#[derive(Default)]
pub(super) struct Row {
    text: String,
    looks: Vec<(usize, Look)>,
    /// Those of spoilers lie under the others.
    under: Vec<Backdrop>,
    pub backdrops: Vec<Backdrop>,
    whole: Vec<Range<usize>>,
    objects: Vec<(Inline, bool)>,
    pub targets: Vec<(Range<usize>, Target)>,
}

impl Row {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn add(&mut self, text: &str, look: Look) -> Range<usize> {
        let start = self.text.len();
        self.text.push_str(text);
        self.looks.push((self.text.len(), look));
        start..self.text.len()
    }

    pub fn object(&mut self, object: Inline, look: Look, is_hidden: bool) -> Range<usize> {
        self.objects.push((object, is_hidden));
        self.add(OBJECT.encode_utf8(&mut [0; 4]), look)
    }

    pub fn done(self, plain: Look, line_height: Pixels) -> Words {
        self.done_as(plain, line_height, Align::Start)
    }

    pub fn done_as(self, plain: Look, line_height: Pixels, align: Align) -> Words {
        let backdrops = [self.under, self.backdrops].concat();
        let paragraph = Paragraph::new(self.text.into(), plain, self.looks, backdrops, line_height)
            .unbroken(&self.whole)
            .aligned(align, px(0.));
        Words {
            paragraph: Rc::new(paragraph),
            objects: self.objects,
            targets: self.targets,
            alone: None,
        }
    }
}

/// Lies behind `range` too if it already does right before it: one that goes on over several pieces is one.
fn lay_behind(all: &mut Vec<Backdrop>, one: Backdrop) {
    match all.last_mut() {
        Some(last) if last.range.end == one.range.start && last.colour == one.colour => {
            last.range.end = one.range.end;
        }
        _ => all.push(one),
    }
}

fn plain_backdrop(range: Range<usize>, colour: Hsla) -> Backdrop {
    Backdrop { range, colour, radius: px(3.), padding: size(px(0.), px(0.)) }
}

/// `whole`: how what isn't marked looks.
/// `around`: what's before and after it, on its own rows.
pub(super) fn rows(
    line: &Line,
    whole: Whole,
    texts: &Texts,
    colours: &Colours,
    around: Edges<'_>,
) -> Vec<Words> {
    let plain = Look { weight: whole.weight, ..Look::plain(whole.size, texts.front(colours)) };
    let mut rows = Vec::new();
    let mut row = Row::default();
    if let Some(before) = around.before {
        before.before(&mut row, texts, colours);
    }
    for (index, Piece { what, style }) in line.iter().enumerate() {
        // A link that's only its own address, to a channel they can see, is a mention of it.
        let channel = style.link.as_ref().filter(|link| {
            let is_it = |piece: Option<&Piece>| {
                piece.and_then(|it| it.style.link.as_ref()).is_some_and(|it| Arc::ptr_eq(it, link))
            };
            let is_alone = !is_it(line.get(index + 1))
                && !is_it(index.checked_sub(1).and_then(|before| line.get(before)));
            is_alone && matches!(what, What::Text(text) if *text == link.address)
        });
        let channel = channel.and_then(|link| texts.known.linked_channel(&link.address));
        let mention = channel.map(|id| (What::Channel(id), Style { link: None, ..style.clone() }));
        let (what, style) = mention.as_ref().map_or((what, style), |(what, style)| (what, style));
        let look = look(style, plain, texts, colours);
        let hidden = style.spoiler.filter(|spoiler| !texts.shown.contains(spoiler));
        let mut done = |row: &mut Row| {
            rows.push(std::mem::take(row).done(plain, whole.line_height));
        };
        let attached = match what {
            What::Attached { address, .. } => texts.attached.get(address),
            _ => None,
        };
        if let Some((view, sits)) = attached.filter(|it| it.1 != Sits::InLine) {
            if !row.is_empty() {
                done(&mut row);
            }
            let mut named = Row::default();
            if *sits == Sits::AloneNamed {
                let range =
                    thing(&mut named, what, look, texts, colours, (hidden.is_some(), false));
                finish(&mut named, range, style, hidden, texts, colours);
            }
            let words = named.done(plain, whole.line_height);
            rows.push(Words { alone: Some((view.clone(), hidden)), ..words });
        } else if let What::Text(text) = what {
            let is_alone = |piece: Option<&Piece>| match piece.map(|it| &it.what) {
                Some(What::Attached { address, .. }) => {
                    texts.attached.get(address).is_some_and(|it| it.1 != Sits::InLine)
                }
                _ => false,
            };
            let is_after = is_alone(index.checked_sub(1).and_then(|before| line.get(before)));
            let text = beside(text, is_after, is_alone(line.get(index + 1)));
            let mut lines = text.split('\n').peekable();
            while let Some(line) = lines.next() {
                let range = row.add(line, look);
                finish(&mut row, range, style, hidden, texts, colours);
                if lines.peek().is_some() {
                    done(&mut row);
                }
            }
        } else {
            let range =
                thing(&mut row, what, look, texts, colours, (hidden.is_some(), whole.is_large));
            finish(&mut row, range, style, hidden, texts, colours);
        }
    }
    if let Some(after) = around.after {
        after.after(&mut row, texts, colours);
    }
    // Nothing's under what has its row by itself, unless something's said there.
    if !row.is_empty() || rows.last().is_none_or(|last: &Words| last.alone.is_none()) {
        rows.push(row.done(plain, whole.line_height));
    }
    rows
}

/// Without the space or line break beside what has its row by itself, which would draw an empty one (`rehypeOwnLines.js`).
fn beside(text: &str, is_after: bool, is_before: bool) -> &str {
    let is_space = |it: char| it == ' ' || it == '\t';
    let mut text = text;
    if is_after {
        text = text.trim_start_matches(is_space);
        text = text.strip_prefix('\n').unwrap_or(text).trim_start_matches(is_space);
    }
    if is_before {
        text = text.trim_end_matches(is_space);
        text = text.strip_suffix('\n').unwrap_or(text).trim_end_matches(is_space);
    }
    text
}

/// What's on a line besides its own text.
#[derive(Clone, Copy, Default)]
pub(super) struct Edges<'a> {
    pub before: Option<&'a Around>,
    pub after: Option<&'a Around>,
}

impl Edges<'_> {
    /// Whether anything's really there.
    pub fn is_joined(&self) -> bool {
        self.before.is_some() || self.after.is_some_and(Around::is_marked_after)
    }
}

fn look(style: &Style, plain: Look, texts: &Texts, colours: &Colours) -> Look {
    let mut look = plain;
    if style.is_bold {
        // In a heading it's bolder still.
        let is_bold = plain.weight == FontWeight::BOLD;
        look.weight = if is_bold { FontWeight::EXTRA_BOLD } else { FontWeight::BOLD };
    }
    look.italic = style.is_italic;
    look.strike = style.is_struck;
    look.underline = style.is_underlined;
    if let Some(link) = &style.link {
        look.colour = colour(colours.link);
        look.underline |=
            matches!(&texts.over, Some(Target::Link(over)) if Arc::ptr_eq(over, link));
    }
    if style.is_code {
        look.code = true;
        look.colour = colour(texts.code);
        look.size *= CODE;
    }
    look
}

/// What's behind a piece, whatever it is, and what it does.
fn finish(
    row: &mut Row,
    range: Range<usize>,
    style: &Style,
    hidden: Option<u16>,
    texts: &Texts,
    colours: &Colours,
) {
    if range.is_empty() {
        return;
    }
    if let Some(spoiler) = hidden {
        if let Some((_, look)) = row.looks.last_mut() {
            look.colour = gpui::transparent_black();
        }
        // Nothing in it shows, or does anything: only that it's there.
        for one in row.backdrops.iter_mut().filter(|one| one.range.start >= range.start) {
            one.colour = gpui::transparent_black();
        }
        row.targets.retain(|(one, _)| one.start < range.start);
        let is_over = texts.over == Some(Target::Spoiler(spoiler));
        let shade = if is_over { colours.spoiler_hover } else { colours.spoiler };
        lay_behind(&mut row.under, plain_backdrop(range.clone(), colour(shade)));
        row.targets.push((range, Target::Spoiler(spoiler)));
        return;
    }
    if style.spoiler.is_some() {
        let shade = colour(colours.bg_elevated_hover);
        lay_behind(&mut row.under, plain_backdrop(range.clone(), shade));
    }
    if style.is_code {
        let padding = size(px(4.), px(1.));
        let shade = colour(colours.bg_elevated);
        let behind = Backdrop { range: range.clone(), colour: shade, radius: px(4.), padding };
        lay_behind(&mut row.backdrops, behind);
    }
    if let Some(link) = style.link.as_ref().filter(|link| !link.address.is_empty()) {
        row.targets.push((range, Target::Link(link.clone())));
    }
}

/// Adds something that isn't just text. `is_large`: there's nothing but emoji.
fn thing(
    row: &mut Row,
    what: &What,
    look: Look,
    texts: &Texts,
    colours: &Colours,
    (is_hidden, is_large): (bool, bool),
) -> Range<usize> {
    let known = &texts.known;
    let accent = (colour(colours.accent_text), colour(colours.accent_soft));
    let mine = (colour(colours.fg), colour(colours.action).opacity(0.3));
    let start = row.text.len();
    let (words, (words_colour, behind)) = match what {
        What::Text(_) => return start..start,
        What::Emoji { text, .. } if is_large => {
            return row.object(Inline::LargeEmoji(text.clone()), look, is_hidden);
        }
        What::Emoji { text, id } => {
            let picture_below = Some(look.size * EMOJI_BELOW);
            let (large, underline, strike) = (look.size * EMOJI, false, false);
            let look = Look { size: large, underline, strike, picture_below, ..look };
            let range = row.add(text, look);
            let padding = size(look.size / EMOJI * EMOJI_MARGIN, px(0.));
            let colour = gpui::transparent_black();
            row.backdrops.push(Backdrop { padding, ..plain_backdrop(range.clone(), colour) });
            row.targets.push((range.clone(), Target::Hint(format!(":{id}:").into())));
            return range;
        }
        What::CustomEmoji { id, name } => {
            let size = look.size;
            let emoji = Inline::CustomEmoji { id: id.clone(), name: name.clone(), size, is_large };
            let range = row.object(emoji, look, is_hidden);
            row.targets.push((range.clone(), Target::Hint(format!(":{name}:").into())));
            return range;
        }
        What::Attached { address, name } => {
            let Some((view, _)) = texts.attached.get(address) else { return start..start };
            return row.object(Inline::File(view.clone(), name.clone()), look, is_hidden);
        }
        What::Everyone(who) if !texts.tells_everyone => return row.add(&format!("@{who}"), look),
        What::Everyone(who) => (format!("@{who}"), mine),
        What::Person(id) => {
            let name = known.person(id).unwrap_or_else(|| texts.unknown.person.to_string());
            (format!("@{name}"), if known.is_me(id) { mine } else { accent })
        }
        What::Role(id) => {
            let role = known.role(id);
            let shade = role.as_ref().and_then(|(_, shade)| *shade).map(colour);
            let coloured = shade.map(|shade| (shade, shade.opacity(0.18)));
            let plain = if known.is_my_role(id) { mine } else { accent };
            let name = role.map_or_else(|| texts.unknown.role.to_string(), |(name, _)| name);
            (format!("@{name}"), coloured.unwrap_or(plain))
        }
        What::Channel(id) => match known.channel(id) {
            Some(name) => (name, accent),
            None => (texts.unknown.channel.to_string(), (colour(colours.fg_muted), accent.1)),
        },
        What::Time { unix, style } => {
            let words = colour(colours.fg);
            (texts.dates.timestamp(*unix, *style, now()), (look.colour, words.opacity(0.1)))
        }
    };
    let is_time = matches!(what, What::Time { .. });
    let weight = if is_time { look.weight } else { FontWeight::MEDIUM };
    let is_over = |id: &String| texts.over == Some(Target::Channel(id.clone()));
    let underline = look.underline || matches!(what, What::Channel(id) if is_over(id));
    if let What::Channel(id) = what {
        let icon = known.channel_icon(id).unwrap_or(icon::HASHTAG);
        row.object(Inline::Icon(icon, look.size * 0.85, words_colour), look, is_hidden);
    }
    row.add(&words, Look { colour: words_colour, weight, underline, ..look });
    let range = start..row.text.len();
    let padding = size(px(2.), px(0.));
    row.backdrops.push(Backdrop { padding, ..plain_backdrop(range.clone(), behind) });
    row.whole.push(range.clone());
    match what {
        What::Channel(id) if known.channel(id).is_some() => {
            row.targets.push((range.clone(), Target::Channel(id.clone())));
        }
        What::Person(id) => {
            let whom = id.parse().ok().map(|id| (range.clone(), Target::Person(id)));
            row.targets.extend(whom);
        }
        What::Time { unix, .. } => {
            let full = texts.dates.timestamp(*unix, Some('F'), 0).into();
            row.targets.push((range.clone(), Target::Hint(full)));
        }
        _ => {}
    }
    range
}

impl Words {
    pub fn is_any(&self) -> bool {
        !self.paragraph.text().is_empty()
    }

    /// What's copied for each: icons are only seen.
    pub fn objects_copied(&self) -> Vec<String> {
        let copied = self.objects.iter().map(|(object, _)| match object {
            Inline::LargeEmoji(emoji) => emoji.clone(),
            Inline::CustomEmoji { name, .. } => format!(":{name}:"),
            // What's seen apart is copied apart.
            Inline::Gap(_) => " ".into(),
            Inline::Before(time, ..) => format!("{time} "),
            Inline::Pin(..) | Inline::Icon(..) => String::new(),
            Inline::Tag(words, _) => words.to_string(),
            Inline::File(_, name) => name.clone(),
        });
        copied.collect()
    }

    /// What a screen reader says for each.
    pub fn objects_spoken(&self) -> Vec<String> {
        let mut spoken = self.objects_copied();
        for (said, (object, _)) in spoken.iter_mut().zip(&self.objects) {
            if let Inline::Pin(.., called) = object {
                *said = format!(" {called}");
            }
        }
        spoken
    }

    pub fn draw(&self, texts: &Texts) -> RichText {
        let objects = self.objects.iter().map(|(object, is_hidden)| {
            let object = object.draw(texts);
            let element = div().when(*is_hidden, |it| it.invisible()).child(object.element);
            Object { element: element.into_any_element(), ..object }
        });
        RichText::new(self.paragraph.clone(), objects.collect())
    }
}

impl Inline {
    fn draw(&self, texts: &Texts) -> Object {
        match self {
            Self::Gap(wide) => Object {
                element: div().w(px(*wide)).h(px(1.)).into_any_element(),
                below: px(0.),
                middle: None,
            },
            Self::Before(time, exactly, shade) => {
                let tall = px(SMALL * 1.2);
                let time = div()
                    .id("time")
                    .absolute()
                    .right(px(6.))
                    .whitespace_nowrap()
                    .text_size(px(SMALL))
                    .line_height(tall)
                    .text_color(*shade)
                    .tooltip(tip(exactly.clone()))
                    .child(text(time.clone()));
                let nowhere = div().relative().w(px(0.)).h(tall).child(time);
                // As far as its letters go below the line.
                Object {
                    element: nowhere.into_any_element(),
                    below: px(SMALL * 0.25),
                    middle: None,
                }
            }
            Self::Pin(gap, side, shade, _) => {
                let turned = Transformation::rotate(radians(PI / 6.));
                let pin = icon(icon::THUMBTACK).size(*side).text_color(*shade);
                let pin = pin.with_transformation(turned);
                let room = div().ml(*gap).w(*side * 1.25).flex().justify_center().child(pin);
                Object { element: room.into_any_element(), below: *side * 0.125, middle: None }
            }
            Self::Tag(words, (behind, front)) => {
                let tag = div().px(px(4.)).rounded(px(3.)).bg(*behind).text_color(*front);
                let tag = tag.text_size(px(10.)).line_height(px(15.)).whitespace_nowrap();
                let tag = tag.font_weight(FontWeight::BOLD).child(text(words.clone()));
                Object { element: tag.into_any_element(), below: px(2.), middle: None }
            }
            Self::LargeEmoji(emoji) => {
                let emoji = div()
                    .size(LARGE_EMOJI)
                    .mx(px(1.))
                    .my(px(2.))
                    .text_size(LARGE_EMOJI)
                    .line_height(LARGE_EMOJI)
                    .child(text(emoji.clone()));
                let below = super::SIZE * EMOJI_BELOW;
                Object { element: div().child(emoji).into_any_element(), below, middle: None }
            }
            Self::CustomEmoji { id, name, size, is_large } => {
                let (side, beside, above) = match is_large {
                    true => (LARGE_EMOJI, px(1.), px(2.)),
                    false => (*size * EMOJI, *size * EMOJI_MARGIN, px(0.)),
                };
                let (picture, name) = (texts.known.emoji(id, side), name.clone());
                Object {
                    element: div()
                        .py(above)
                        .child(Emoji { picture, name, side, beside })
                        .into_any_element(),
                    below: *size * EMOJI_BELOW,
                    middle: None,
                }
            }
            Self::Icon(name, side, shade) => {
                let icon = icon(name).size(*side).text_color(*shade);
                let icon = div().w(*side * 1.25).mr(px(2.)).flex().justify_center().child(icon);
                // As icons stand in a text: a little below the baseline.
                Object { element: icon.into_any_element(), below: *side * 0.125, middle: None }
            }
            Self::File(view, _) => Object {
                element: view.clone().into_any_element(),
                below: px(0.),
                middle: Some(px(MIDDLE)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_space_or_line_break_beside_a_file_goes() {
        assert_eq!(beside("above \n ", false, true), "above");
        assert_eq!(beside(" \n below", true, false), "below");
        assert_eq!(beside(" ", true, true), "");
        assert_eq!(beside("\n\nbelow", true, false), "\nbelow");
        assert_eq!(beside(" as it is ", false, false), " as it is ");
    }
}
