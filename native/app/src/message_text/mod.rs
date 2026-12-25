//! A message's text on screen (`MessageMarkdown` in `MessageList.jsx`, MESSAGE MARKDOWN in `dms.css`).

mod words;

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, EventEmitter, FontWeight, MouseMoveEvent, Pixels,
    Render, SharedString, Task, Window, div, prelude::*, px, relative,
};
use voicaw_client::dates::Dates;
use voicaw_client::emoji::is_only_emoji;
use voicaw_client::formatted::{Block, What, read};
use voicaw_client::theme::{Colour, Colours, Theme};

use crate::assets::code_font;
use crate::clock::when_changed;
use crate::known::Known;
use crate::look::Looks;
use crate::rich_text;
use crate::ui::{colour, tip};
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
    Lines { rows: Vec<Words>, margins: (f32, f32) },
    Quote(Vec<Made>),
    List { first: Option<u32>, items: Vec<Vec<Made>> },
    Code(Vec<Rc<rich_text::Paragraph>>),
}

/// It was pressed. What's hidden is shown by itself.
pub struct Pressed(pub Target);

pub struct MessageText {
    blocks: Vec<Block>,
    texts: Texts,
    /// With the theme it's made for, and how dates were written.
    made: Option<(Theme, Dates, Rc<Vec<Made>>)>,
    /// Its times that go on counting, and what waits until one reads differently.
    counting: Vec<i64>,
    waiting: Option<Task<()>>,
}

impl EventEmitter<Pressed> for MessageText {}

impl MessageText {
    pub fn new(text: &str, tells_everyone: bool, known: Rc<dyn Known>, cx: &App) -> Self {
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
        find_counting(&blocks, &mut counting);
        Self { blocks, texts, made: None, counting, waiting: None }
    }

    /// Somebody's called something else.
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        self.made = None;
        cx.notify();
    }

    fn made(&mut self, cx: &mut Context<Self>) -> Rc<Vec<Made>> {
        let (theme, dates) = (cx.theme(), cx.dates());
        if let Some((of, with, made)) = &self.made
            && (*of, *with) == (theme, dates)
        {
            return made.clone();
        }
        self.texts.dates = dates;
        self.texts.code = CODE[usize::from(theme.is_light())];
        let made = Rc::new(make(&self.blocks, &self.texts, theme.colours()));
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

    fn column(&self, blocks: &[Made], path: &mut Path, cx: &mut Context<Self>) -> Div {
        let mut below: f32 = 0.;
        let mut column = div().flex().flex_col();
        for (index, block) in blocks.iter().enumerate() {
            let (top, bottom) = margins(block);
            // Two margins are one, as large as the larger. The first and the last are around the whole.
            let room = if index == 0 { 0. } else { below.max(top) };
            below = bottom;
            column = column.child(div().pt(px(room)).child(self.block(block, path, cx)));
        }
        column
    }

    fn block(&self, block: &Made, path: &mut Path, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        match block {
            Made::Lines { rows, .. } => {
                let rows = rows.iter().map(|words| self.row(words, path, cx)).collect::<Vec<_>>();
                div().children(rows).into_any_element()
            }
            Made::Quote(inside) => self
                .column(inside, path, cx)
                .pl(px(12.))
                .border_l(px(4.))
                .border_color(colour(colours.border_light))
                .into_any_element(),
            Made::List { first, items } => self.list(*first, items, path, cx).into_any_element(),
            Made::Code(lines) => {
                path.next += 1;
                let lines = lines.iter().map(|line| rich_text::RichText::new(line.clone(), vec![]));
                let code = div()
                    .id(("code", path.next))
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .py(px(8.))
                            .pl(px(8.))
                            .pr(px(40.))
                            .children(lines),
                    );
                let block = div()
                    .max_w(relative(0.9))
                    .border_1()
                    .border_color(colour(colours.border_dark))
                    .rounded(px(4.))
                    .bg(colour(colours.bg_base))
                    .font_family(code_font(cx))
                    .child(code);
                block.into_any_element()
            }
        }
    }

    fn list(
        &self,
        first: Option<u32>,
        items: &[Vec<Made>],
        path: &mut Path,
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
            let inside = self.column(item, path, cx).min_h(LINE_HEIGHT);
            list =
                list.child(div().pt(px(room)).child(div().relative().child(marker).child(inside)));
        }
        path.lists -= usize::from(first.is_none());
        list
    }

    fn row(&self, words: &Words, path: &mut Path, cx: &mut Context<Self>) -> AnyElement {
        let row = words.draw(&self.texts, cx.colours(), cx);
        if words.targets.is_empty() {
            return row.into_any_element();
        }
        path.next += 1;
        let over = self.texts.over.clone();
        let is_pressed =
            matches!(over, Some(Target::Link(_) | Target::Spoiler(_) | Target::Channel(_)));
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
            .id(("row", path.next))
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
                if let Some(target) = clicked(event.position()) {
                    this.press(target, cx);
                }
            }))
            .child(row)
            .into_any_element()
    }
}

/// Where in the message it's drawing.
#[derive(Default)]
struct Path {
    next: usize,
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
        Made::Code(_) => (4., 4.),
    }
}

/// The times that are told by how far off they are.
fn find_counting(blocks: &[Block], found: &mut Vec<i64>) {
    for block in blocks {
        match block {
            Block::Paragraph(line) | Block::Heading(_, line) => {
                found.extend(line.iter().filter_map(|piece| match piece.what {
                    What::Time { unix, style: Some('R') } => Some(unix),
                    _ => None,
                }));
            }
            Block::Quote(inside) => find_counting(inside, found),
            Block::List { items, .. } => {
                items.iter().for_each(|item| find_counting(item, found));
            }
            Block::Blank | Block::Code { .. } => {}
        }
    }
}

fn make(blocks: &[Block], texts: &Texts, colours: &Colours) -> Vec<Made> {
    let made = blocks.iter().map(|block| match block {
        Block::Paragraph(line) => {
            Made::Lines { rows: rows(line, PLAIN, texts, colours), margins: (0., 0.) }
        }
        Block::Blank => {
            Made::Lines { rows: rows(&Vec::new(), PLAIN, texts, colours), margins: (0., 0.) }
        }
        Block::Heading(level, line) => {
            let size = px(match level {
                1 => 24.,
                2 => 20.,
                _ => 16.,
            });
            let look = Look { size, line_height: (size * 1.3).round(), weight: FontWeight::BOLD };
            Made::Lines { rows: rows(line, look, texts, colours), margins: (4., 2.) }
        }
        Block::Quote(inside) => Made::Quote(make(inside, texts, colours)),
        Block::List { first, items } => {
            let items = items.iter().map(|item| make(item, texts, colours)).collect();
            Made::List { first: *first, items }
        }
        Block::Code { text, .. } => {
            let look = rich_text::Look {
                code: true,
                ..rich_text::Look::plain(px(13.125), colour(colours.fg))
            };
            let lines = text.split('\n').map(|line| {
                let looks = vec![(line.len(), look)];
                let line = line.to_owned().into();
                Rc::new(rich_text::Paragraph::new(line, look, looks, vec![], px(21.)).in_one_row())
            });
            Made::Code(lines.collect())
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let made = self.made(cx);
        self.column(&made, &mut Path::default(), cx)
            .text_size(SIZE)
            .line_height(LINE_HEIGHT)
            .text_color(colour(cx.colours().fg))
    }
}
