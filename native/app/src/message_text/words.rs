//! A line of a message as a paragraph: how its pieces look, and which of them do something.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, FontWeight, Hsla, Pixels, SharedString, div, img, prelude::*, px, size};
use voicaw_client::editor::OBJECT;
use voicaw_client::formatted::{Line, Link, Piece, Style, What};
use voicaw_client::theme::Colours;

use super::{Look as Whole, Texts};
use crate::assets::icon;
use crate::clock::now;
use crate::rich_text::{Backdrop, Look, Object, Paragraph, RichText};
use crate::ui::{colour, icon, text};

/// A row of a line that has several, as they were typed.
pub struct Words {
    pub paragraph: Rc<Paragraph>,
    /// Each, and whether it's hidden.
    objects: Vec<(Inline, bool)>,
    pub targets: Vec<(Range<usize>, Target)>,
}

/// What isn't text in it.
enum Inline {
    LargeEmoji(String),
    CustomEmoji {
        id: String,
        name: String,
        size: Pixels,
        is_large: bool,
    },
    /// Of a channel, in the colour and size of its name.
    Icon(&'static str, Pixels, Hsla),
    File(String),
}

/// What's under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Link(Arc<Link>),
    /// Hidden so far.
    Spoiler(u16),
    Channel(String),
    /// A link to a page of the app itself: where in it.
    Page(String),
    /// It only says something of itself.
    Hint(SharedString),
}

/// Of the text around it.
const EMOJI: f32 = 1.375;
const EMOJI_MARGIN: f32 = 0.05;
const EMOJI_BELOW: f32 = 0.3;
const LARGE_EMOJI: Pixels = px(48.);
const CODE: f32 = 0.875;

/// Between two pieces, what's still being put together.
#[derive(Default)]
struct Row {
    text: String,
    looks: Vec<(usize, Look)>,
    /// Those of spoilers lie under the others.
    under: Vec<Backdrop>,
    backdrops: Vec<Backdrop>,
    whole: Vec<Range<usize>>,
    objects: Vec<(Inline, bool)>,
    targets: Vec<(Range<usize>, Target)>,
}

impl Row {
    fn add(&mut self, text: &str, look: Look) -> Range<usize> {
        let start = self.text.len();
        self.text.push_str(text);
        self.looks.push((self.text.len(), look));
        start..self.text.len()
    }

    fn object(&mut self, object: Inline, look: Look, is_hidden: bool) -> Range<usize> {
        self.objects.push((object, is_hidden));
        self.add(OBJECT.encode_utf8(&mut [0; 4]), look)
    }

    fn done(self, plain: Look, line_height: Pixels) -> Words {
        let backdrops = [self.under, self.backdrops].concat();
        let paragraph = Paragraph::new(self.text.into(), plain, self.looks, backdrops, line_height)
            .unbroken(&self.whole);
        Words { paragraph: Rc::new(paragraph), objects: self.objects, targets: self.targets }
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
pub fn rows(line: &Line, whole: Whole, texts: &Texts, colours: &Colours) -> Vec<Words> {
    let plain = Look { weight: whole.weight, ..Look::plain(whole.size, colour(colours.fg)) };
    let mut rows = Vec::new();
    let mut row = Row::default();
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
        if let What::Text(text) = what {
            let mut lines = text.split('\n').peekable();
            while let Some(line) = lines.next() {
                let range = row.add(line, look);
                finish(&mut row, range, style, hidden, texts, colours);
                if lines.peek().is_some() {
                    done(&mut row);
                }
            }
        } else {
            let range = thing(&mut row, what, look, texts, colours, hidden.is_some());
            finish(&mut row, range, style, hidden, texts, colours);
        }
    }
    rows.push(row.done(plain, whole.line_height));
    rows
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
    if style.link.is_some() {
        look.colour = colour(colours.link);
        look.underline = true;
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

/// Adds something that isn't just text.
fn thing(
    row: &mut Row,
    what: &What,
    look: Look,
    texts: &Texts,
    colours: &Colours,
    is_hidden: bool,
) -> Range<usize> {
    let known = &texts.known;
    let accent = (colour(colours.accent_text), colour(colours.accent_soft));
    let mine = (colour(colours.fg), colour(colours.action).opacity(0.3));
    let start = row.text.len();
    let (words, (words_colour, behind)) = match what {
        What::Text(_) => return start..start,
        What::Emoji { text, .. } if texts.is_large => {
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
            let (size, is_large) = (look.size, texts.is_large);
            let emoji = Inline::CustomEmoji { id: id.clone(), name: name.clone(), size, is_large };
            let range = row.object(emoji, look, is_hidden);
            row.targets.push((range.clone(), Target::Hint(format!(":{name}:").into())));
            return range;
        }
        What::Attached { name, .. } => {
            return row.object(Inline::File(name.clone()), look, is_hidden);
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
        What::Time { unix, .. } => {
            let full = texts.dates.timestamp(*unix, Some('F'), 0).into();
            row.targets.push((range.clone(), Target::Hint(full)));
        }
        _ => {}
    }
    range
}

impl Words {
    /// What's copied for each: icons are only seen.
    pub fn objects_copied(&self) -> Vec<String> {
        let copied = self.objects.iter().map(|(object, _)| match object {
            Inline::LargeEmoji(emoji) => emoji.clone(),
            Inline::CustomEmoji { name, .. } => format!(":{name}:"),
            Inline::Icon(..) => String::new(),
            Inline::File(name) => name.clone(),
        });
        copied.collect()
    }

    pub fn draw(&self, texts: &Texts, colours: &Colours, cx: &App) -> RichText {
        let objects = self.objects.iter().map(|(object, is_hidden)| {
            let object = object.draw(texts, colours, cx);
            let element = div().when(*is_hidden, |it| it.invisible()).child(object.element);
            Object { element: element.into_any_element(), ..object }
        });
        RichText::new(self.paragraph.clone(), objects.collect())
    }
}

impl Inline {
    fn draw(&self, texts: &Texts, colours: &Colours, cx: &App) -> Object {
        match self {
            Self::LargeEmoji(emoji) => {
                let emoji = div()
                    .size(LARGE_EMOJI)
                    .mx(px(1.))
                    .my(px(2.))
                    .text_size(LARGE_EMOJI)
                    .line_height(LARGE_EMOJI)
                    .child(text(emoji.clone()));
                let below = super::SIZE * EMOJI_BELOW;
                Object { element: div().child(emoji).into_any_element(), below }
            }
            Self::CustomEmoji { id, size, is_large, .. } => {
                let image = img(texts.known.emoji(id)).object_fit(gpui::ObjectFit::Contain);
                let image = if *is_large {
                    image.size(LARGE_EMOJI).mx(px(1.)).my(px(2.))
                } else {
                    image.size(*size * EMOJI).mx(*size * EMOJI_MARGIN)
                };
                Object {
                    element: div().child(image).into_any_element(),
                    below: *size * EMOJI_BELOW,
                }
            }
            Self::Icon(name, side, shade) => {
                let icon = icon(name).size(*side).text_color(*shade);
                let icon = div().w(*side * 1.25).mr(px(2.)).flex().justify_center().child(icon);
                // As icons stand in a text: a little below the baseline.
                Object { element: icon.into_any_element(), below: *side * 0.125 }
            }
            Self::File(name) => {
                crate::message_box::look::attachment(format!("📎 {name}"), colours, cx)
            }
        }
    }
}
