//! A message's text on screen (`MessageMarkdown` in `MessageList.jsx`, MESSAGE MARKDOWN in `dms.css`).

mod code;
mod lines;
mod words;

use std::collections::HashSet;
use std::iter::Enumerate;
use std::rc::Rc;
use std::slice::Iter;

use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, EventEmitter, FontWeight, MouseMoveEvent, Pixels,
    Render, SharedString, Task, Window, div, prelude::*, px,
};
use voicaw_client::dates::Dates;
use voicaw_client::emoji::is_only_emoji;
use voicaw_client::formatted::{Block, What, read};
use voicaw_client::theme::{Colour, Theme};

use crate::clock::when_changed;
use crate::known::Known;
use crate::look::Looks;
use crate::rich_text;
use crate::selecting::{Place, Selection};
use crate::ui::{colour, tip};
use code::Code;
use lines::Line;
pub use words::Target;
use words::{Words, rows};

pub const SIZE: Pixels = px(15.);
pub const LINE_HEIGHT: Pixels = px(24.);

/// How a block's text looks where nothing's marked.
#[derive(Clone, Copy)]
struct Look {
    size: Pixels,
    line_height: Pixels,
    weight: FontWeight,
}

/// `--bs-code-color`: on dark, and on light.
const CODE: [Colour; 2] = [Colour(0xe685_b5ff), Colour(0xd633_84ff)];

const PLAIN: Look = Look { size: SIZE, line_height: LINE_HEIGHT, weight: FontWeight::NORMAL };

/// What mentions of what isn't here any more say.
struct Unknown {
    person: SharedString,
    role: SharedString,
    channel: SharedString,
}

/// What all of a message's lines are made with.
struct Texts {
    known: Rc<dyn Known>,
    dates: Dates,
    unknown: Unknown,
    /// Nothing but emoji.
    is_large: bool,
    /// Whether `@everyone` in it was told to them.
    tells_everyone: bool,
    /// The spoilers that were opened.
    shown: HashSet<u16>,
    over: Option<Target>,
    /// The colour of code in a line.
    code: Colour,
}

/// A block, its lines ready to be drawn.
enum Made {
    Lines {
        rows: Vec<Words>,
        margins: (f32, f32),
        /// Not a heading.
        is_paragraph: bool,
    },
    /// An empty line between two blocks.
    Blank(Words),
    Quote(Vec<Made>),
    List {
        first: Option<u32>,
        items: Vec<Vec<Made>>,
    },
    /// Its number among the message's, its lines, and what's behind them.
    Code(usize, Vec<Rc<rich_text::Paragraph>>, Option<Colour>),
}

/// All of a message, and its lines in order.
struct Whole {
    blocks: Vec<Made>,
    lines: Vec<Line>,
}

/// It was pressed. What's hidden is shown by itself.
pub struct Pressed(pub Target);

pub struct MessageText {
    blocks: Vec<Block>,
    texts: Texts,
    /// With the theme it's made for, and how dates were written.
    made: Option<(Theme, Dates, Rc<Whole>)>,
    codes: Vec<Code>,
    colouring: Option<Task<()>>,
    /// What it can be selected in, and which it is there.
    selecting: Option<(Entity<Selection>, u64)>,
    selected: Option<(Place, Place)>,
    /// Its times that go on counting, and what waits until one reads differently.
    counting: Vec<i64>,
    waiting: Option<Task<()>>,
}

impl EventEmitter<Pressed> for MessageText {}

impl MessageText {
    pub fn new(
        text: &str,
        tells_everyone: bool,
        known: Rc<dyn Known>,
        cx: &mut Context<Self>,
    ) -> Self {
        let unknown = Unknown {
            person: cx.t("chat.mentions.unknownUser"),
            role: cx.t("chat.mentions.deletedRole"),
            channel: cx.t("chat.mentions.unknownChannel"),
        };
        let (is_large, shown) = (is_only_emoji(text), HashSet::new());
        let texts = Texts {
            known,
            dates: cx.dates(),
            unknown,
            is_large,
            tells_everyone,
            shown,
            over: None,
            code: CODE[0],
        };
        let blocks = read(text);
        let mut counting = Vec::new();
        let mut codes = Vec::new();
        find(&blocks, &mut counting, &mut codes);
        let (made, waiting, colouring) = (None, None, None);
        let (selecting, selected) = (None, None);
        let mut this =
            Self { blocks, texts, made, codes, colouring, selecting, selected, counting, waiting };
        this.colour_code(cx);
        this
    }

    /// Somebody's called something else.
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        self.made = None;
        cx.notify();
    }

    fn made(&mut self, cx: &mut Context<Self>) -> Rc<Whole> {
        let (theme, dates) = (cx.theme(), cx.dates());
        if let Some((of, with, made)) = &self.made
            && (*of, *with) == (theme, dates)
        {
            return made.clone();
        }
        self.texts.dates = dates;
        self.texts.code = CODE[usize::from(theme.is_light())];
        let blocks = make(&self.blocks, &self.texts, &mut self.codes.iter().enumerate(), theme);
        let made = Rc::new(Whole { lines: lines::lines(&blocks), blocks });
        self.made = Some((theme, dates, made.clone()));
        self.waiting = when_changed(self.counting.iter().copied(), cx, Self::changed);
        made
    }

    fn point_at(&mut self, target: Option<Target>, cx: &mut Context<Self>) {
        if self.texts.over != target {
            // Some look different then.
            let is_drawn =
                |it: &Option<Target>| matches!(it, Some(Target::Spoiler(_) | Target::Channel(_)));
            let is_changed = is_drawn(&self.texts.over) || is_drawn(&target);
            self.texts.over = target;
            if is_changed {
                self.made = None;
            }
            cx.notify();
        }
    }

    fn press(&mut self, target: Target, cx: &mut Context<Self>) {
        match target {
            Target::Hint(_) => {}
            Target::Spoiler(spoiler) => {
                self.texts.shown.insert(spoiler);
                self.changed(cx);
            }
            target => cx.emit(Pressed(target)),
        }
    }

    fn column(
        &self,
        blocks: &[Made],
        path: &mut Path<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut below: f32 = 0.;
        let mut column = div().flex().flex_col();
        for (index, block) in blocks.iter().enumerate() {
            let (top, bottom) = margins(block);
            // Two margins are one, as large as the larger. The first and the last are for what it's in.
            let room = if index == 0 { 0. } else { below.max(top) };
            below = bottom;
            column = column.child(div().pt(px(room)).child(self.block(block, path, window, cx)));
        }
        column
    }

    fn block(
        &self,
        block: &Made,
        path: &mut Path<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colours = cx.colours();
        match block {
            Made::Lines { rows, .. } => {
                let rows = rows.iter().map(|words| self.row(words, path, cx)).collect::<Vec<_>>();
                div().children(rows).into_any_element()
            }
            Made::Quote(inside) => self
                .column(inside, path, window, cx)
                .pl(px(12.))
                .border_l(px(4.))
                .border_color(colour(colours.border_light))
                .into_any_element(),
            Made::List { first, items } => {
                self.list(*first, items, path, window, cx).into_any_element()
            }
            Made::Blank(row) => self.row(row, path, cx),
            Made::Code(number, lines, behind) => {
                let at = (path.line, path.lines_of);
                path.line += lines.len();
                self.code(*number, lines, *behind, at, window, cx)
            }
        }
    }

    fn list(
        &self,
        first: Option<u32>,
        items: &[Vec<Made>],
        path: &mut Path<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        const ROOM: f32 = 22.5;
        path.lists += usize::from(first.is_none());
        let depth = path.lists;
        let mut number = first.unwrap_or(0);
        let mut below: f32 = 0.;
        let mut list = div().flex().flex_col().pl(px(ROOM));
        for (index, item) in items.iter().enumerate() {
            let marker = match first {
                Some(_) => number_before(number),
                None => bullet(depth, colour(cx.colours().fg)),
            };
            number = number.saturating_add(1);
            let top = item.first().map_or(0., |block| margins(block).0);
            let room = if index == 0 { 0. } else { below.max(top) };
            below = item.last().map_or(0., |block| margins(block).1);
            let inside = self.column(item, path, window, cx).min_h(LINE_HEIGHT);
            list =
                list.child(div().pt(px(room)).child(div().relative().child(marker).child(inside)));
        }
        path.lists -= usize::from(first.is_none());
        list
    }

    fn row(&self, words: &Words, path: &mut Path<'_>, cx: &mut Context<Self>) -> AnyElement {
        let row = words.draw(&self.texts, cx.colours(), cx);
        let line = path.line;
        path.line += 1;
        let over = self.texts.over.clone();
        let is_pressed =
            matches!(over, Some(Target::Link(_) | Target::Spoiler(_) | Target::Channel(_)));
        let row = self.line(line, path.lines_of, row, !is_pressed, cx);
        if words.targets.is_empty() {
            return row.into_any_element();
        }
        let hint = match &over {
            Some(Target::Hint(hint)) => Some(hint.clone()),
            Some(Target::Link(link)) => link.title.clone().map(Into::into),
            _ => None,
        };
        let paragraph = words.paragraph.clone();
        let targets: Rc<[_]> = words.targets.clone().into();
        let under = move |position| {
            let at = paragraph.character_under(position)?;
            targets.iter().find(|(range, _)| range.contains(&at)).map(|(_, target)| target.clone())
        };
        let moved = Rc::new(under);
        let clicked = moved.clone();
        div()
            .id(("row", line))
            .when(is_pressed, |it| it.cursor_pointer())
            .when_some(hint, |it, hint| it.tooltip(tip(hint)))
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                this.point_at(moved(event.position), cx);
            }))
            .on_hover(cx.listener(|this, is_over: &bool, _, cx| {
                if !is_over {
                    this.point_at(None, cx);
                }
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                // Something was selected, not pressed.
                let is_dragged =
                    this.selecting.as_ref().is_some_and(|(it, _)| it.read(cx).was_dragged());
                if let Some(target) = clicked(event.position()).filter(|_| !is_dragged) {
                    this.press(target, cx);
                }
            }))
            .child(row)
            .into_any_element()
    }
}

/// Where in the message it's drawing.
struct Path<'a> {
    /// The next line's number, and all of them.
    line: usize,
    lines_of: &'a [Line],
    /// How many lists with bullets it's in.
    lists: usize,
}

/// Above and below a block.
fn margins(block: &Made) -> (f32, f32) {
    let around = |blocks: &[Made]| {
        let top = blocks.first().map_or(0., |block| margins(block).0);
        (top, blocks.last().map_or(0., |block| margins(block).1))
    };
    match block {
        Made::Lines { margins, .. } => *margins,
        Made::Quote(inside) => around(inside),
        Made::List { items, .. } => {
            let top = items.first().map_or(0., |item| around(item).0);
            (top, items.last().map_or(0., |item| around(item).1))
        }
        Made::Blank(_) => (0., 0.),
        Made::Code(..) => (4., 4.),
    }
}

/// The times that are told by how far off they are, and the blocks of code, in their order.
fn find(blocks: &[Block], times: &mut Vec<i64>, codes: &mut Vec<Code>) {
    for block in blocks {
        match block {
            Block::Paragraph(line) | Block::Heading(_, line) => {
                times.extend(line.iter().filter_map(|piece| match piece.what {
                    What::Time { unix, style: Some('R') } => Some(unix),
                    _ => None,
                }));
            }
            Block::Quote(inside) => find(inside, times, codes),
            Block::List { items, .. } => {
                items.iter().for_each(|item| find(item, times, codes));
            }
            Block::Code { language, text } => {
                codes.push(Code::new(language.clone(), text.clone()));
            }
            Block::Blank => {}
        }
    }
}

/// `codes`: those that are still to come.
fn make(
    blocks: &[Block],
    texts: &Texts,
    codes: &mut Enumerate<Iter<Code>>,
    theme: Theme,
) -> Vec<Made> {
    let colours = theme.colours();
    let made = blocks.iter().map(|block| match block {
        Block::Paragraph(line) => {
            let rows = rows(line, PLAIN, texts, colours);
            Made::Lines { rows, margins: (0., 0.), is_paragraph: true }
        }
        Block::Blank => Made::Blank(rows(&Vec::new(), PLAIN, texts, colours).remove(0)),
        Block::Heading(level, line) => {
            let size = px(match level {
                1 => 24.,
                2 => 20.,
                _ => 16.,
            });
            let look = Look { size, line_height: (size * 1.3).round(), weight: FontWeight::BOLD };
            let rows = rows(line, look, texts, colours);
            Made::Lines { rows, margins: (4., 2.), is_paragraph: false }
        }
        Block::Quote(inside) => Made::Quote(make(inside, texts, codes, theme)),
        Block::List { first, items } => {
            let items = items.iter().map(|item| make(item, texts, codes, theme)).collect();
            Made::List { first: *first, items }
        }
        Block::Code { .. } => {
            let (number, (lines, behind)) =
                codes.next().map(|(number, code)| (number, code.made(theme))).unwrap_or_default();
            Made::Code(number, lines, behind)
        }
    });
    made.collect()
}

fn number_before(number: u32) -> Div {
    let words = crate::ui::text(format!("{number}. "));
    div()
        .absolute()
        .right_full()
        .whitespace_nowrap()
        .text_size(SIZE)
        .line_height(LINE_HEIGHT)
        .child(words)
}

/// Full, then a ring, then square, by how many lists it's in.
fn bullet(depth: usize, shade: gpui::Hsla) -> Div {
    const SIDE: Pixels = px(5.);
    let bullet = div().absolute().left(px(-14.)).top((LINE_HEIGHT - SIDE) / 2. + px(1.)).size(SIDE);
    match depth {
        1 => bullet.rounded_full().bg(shade),
        2 => bullet.rounded_full().border_1().border_color(shade),
        _ => bullet.bg(shade),
    }
}

impl Render for MessageText {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let made = self.made(cx);
        let blocks = &made.blocks;
        let mut path = Path { line: 0, lines_of: &made.lines, lists: 0 };
        let above = blocks.first().map_or(0., |block| margins(block).0);
        let below = blocks.last().map_or(0., |block| margins(block).1);
        self.column(blocks, &mut path, window, cx)
            .pt(px(above))
            .pb(px(below))
            .text_size(SIZE)
            .line_height(LINE_HEIGHT)
            .text_color(colour(cx.colours().fg))
    }
}
