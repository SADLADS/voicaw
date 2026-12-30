//! A message's text on screen (`MessageMarkdown` in `MessageList.jsx`, MESSAGE MARKDOWN in `dms.css`).

mod attached;
mod code;
mod head;
mod lines;
mod notice;
mod preview;
mod stops;
mod words;

use std::collections::{HashMap, HashSet};
use std::iter::Enumerate;
use std::rc::Rc;
use std::slice::Iter;
use std::sync::Arc;

use gpui::{
    AnyElement, AnyView, App, ClickEvent, Context, Div, Entity, EventEmitter, FontWeight, Hsla,
    MouseMoveEvent, Pixels, Render, Role, SharedString, Stateful, Task, Window, div, prelude::*,
    px,
};
use voicaw_client::chat::{self, Forward};
use voicaw_client::dates::Dates;
use voicaw_client::emoji::is_only_emoji;
use voicaw_client::formatted::{Block, What, read};
use voicaw_client::theme::{Colour, Colours, RADIUS_LG, Theme};

use crate::clip::Clip;
use crate::clock::when_changed;
use crate::known::Known;
use crate::look::Looks;
use crate::pictures::PictureView;
use crate::rich_text;
use crate::selecting::{Place, Selection};
use crate::ui::{colour, tip};
use attached::Attached;
use code::Code;
pub use head::{Around, Doubt, Marks, Name};
use lines::Line;
pub use lines::Spot;
pub use notice::{Kind, Line as NoticeLine, Part};
pub use words::{Act, Target};
use words::{Edges, Words, rows};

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

/// What's said of a message, each warning with why.
struct Said {
    edited: SharedString,
    edited_after: SharedString,
    pinned: SharedString,
    unsigned: (SharedString, SharedString),
    forged: (SharedString, SharedString),
    misplaced: (SharedString, SharedString),
}

/// What all of a message's lines are made with.
struct Texts {
    known: Rc<dyn Known>,
    dates: Dates,
    unknown: Unknown,
    said: Said,
    /// Nothing but emoji.
    is_large: bool,
    /// It couldn't be sent.
    is_failed: bool,
    /// Whether `@everyone` in it was told to them.
    tells_everyone: bool,
    /// The spoilers that were opened.
    shown: HashSet<u16>,
    over: Option<Target>,
    here: Arc<[chat::Attached]>,
    /// The files in it by their addresses, and whether each has its row by itself.
    attached: HashMap<String, (Entity<Attached>, bool)>,
    /// The colour of code in a line.
    code: Colour,
}

impl Texts {
    /// What isn't marked.
    fn front(&self, colours: &Colours) -> Hsla {
        colour(if self.is_failed { colours.danger_text } else { colours.fg })
    }
}

/// A block, its lines ready to be drawn.
enum Made {
    Lines {
        rows: Vec<Words>,
        margins: (f32, f32),
        /// Its level, if it's one.
        heading: Option<u8>,
        /// Something else is on its line: what's copied has no empty line after it.
        is_joined: bool,
    },
    /// Who it's from and when it was sent.
    Head(Words),
    /// An empty line between two blocks.
    Blank(Words),
    Quote(Vec<Made>),
    /// Another message that was sent on.
    Forward(Vec<Made>),
    /// In a frame, with what's under it there.
    Card(Vec<Made>, AnyView),
    List {
        first: Option<u32>,
        items: Vec<Vec<Made>>,
    },
    /// What it's edited in.
    Instead(AnyView),
    /// What came of a poll, and whether something won.
    Result(Words, bool),
    /// For a link in it, under all of it.
    Preview(preview::Ready),
    /// Its number among the message's, its lines, and what's behind them.
    Code(usize, Vec<Rc<rich_text::Paragraph>>, Option<Colour>),
}

/// All of a message, and its lines in order.
struct Whole {
    blocks: Vec<Made>,
    lines: Vec<Line>,
}

/// What's told of between messages, in lines, as things are called now.
type Told = Box<dyn Fn(&App) -> Vec<notice::Line>>;

/// What it is.
enum Form {
    Message,
    /// Another one that was sent on, and when that was sent, in seconds.
    Forward(Option<i64>),
    /// It's this, in a frame with something under it.
    Card(Told, AnyView),
    /// It's this instead of a message.
    Notice(Told),
}

/// It was pressed. What's hidden is shown by itself.
pub struct Pressed(pub Target);

pub struct MessageText {
    blocks: Vec<Block>,
    form: Form,
    around: Around,
    /// Where its text is written anew.
    instead: Option<AnyView>,
    texts: Texts,
    /// With what it's made for: the theme, how dates are written, and whether other sites' previews are shown.
    made: Option<(Theme, Dates, bool, Rc<Whole>)>,
    /// For the links in it, and all their pictures.
    previews: Vec<preview::Shown>,
    players: Vec<Entity<preview::YouTube>>,
    pictures: Vec<Entity<PictureView>>,
    /// Of links.
    videos: Vec<Entity<Clip>>,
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
        Self::with_files(text, Arc::default(), tells_everyone, known, cx)
    }

    /// `here`: those of its files that aren't sent yet.
    pub fn with_files(
        text: &str,
        here: Arc<[chat::Attached]>,
        tells_everyone: bool,
        known: Rc<dyn Known>,
        cx: &mut Context<Self>,
    ) -> Self {
        let unknown = Unknown {
            person: cx.t("chat.mentions.unknownUser"),
            role: cx.t("chat.mentions.deletedRole"),
            channel: cx.t("chat.mentions.unknownChannel"),
        };
        let said = Said {
            edited: cx.t("chat.message.edited"),
            edited_after: cx.t("chat.message.editedInline"),
            pinned: cx.t("chat.message.pinned"),
            unsigned: (cx.t("chat.message.unsigned"), cx.t("chat.message.unsignedTitle")),
            forged: (cx.t("chat.message.unverified"), cx.t("chat.message.unverifiedTitle")),
            misplaced: (cx.t("chat.message.misplaced"), cx.t("chat.message.misplacedTitle")),
        };
        let (is_large, shown) = (is_only_emoji(text), HashSet::new());
        let forward = Forward::read(text);
        let text = forward.as_ref().map_or(text, |it| it.text);
        let form = forward.as_ref().map_or(Form::Message, |it| Form::Forward(it.at));
        let texts = Texts {
            known,
            dates: cx.dates(),
            unknown,
            said,
            is_large,
            is_failed: false,
            tells_everyone,
            shown,
            over: None,
            here,
            attached: HashMap::new(),
            code: CODE[0],
        };
        let blocks = read(text);
        let mut counting = Vec::new();
        let mut codes = Vec::new();
        let mut files = Vec::new();
        find(&blocks, &mut counting, &mut codes, &mut files);
        let (made, waiting, colouring) = (None, None, None);
        let (selecting, selected) = (None, None);
        let mut this = Self {
            blocks,
            form,
            around: Around::default(),
            instead: None,
            texts,
            made,
            previews: Vec::new(),
            players: Vec::new(),
            pictures: Vec::new(),
            videos: Vec::new(),
            codes,
            colouring,
            selecting,
            selected,
            counting,
            waiting,
        };
        this.attach(files, cx);
        this.colour_code(cx);
        this
    }

    /// Something that's told of between messages. `told`: none if there's nothing to say.
    pub fn notice(
        told: impl Fn(&App) -> Vec<notice::Line> + 'static,
        known: Rc<dyn Known>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self { form: Form::Notice(Box::new(told)), ..Self::new("", false, known, cx) }
    }

    /// A message that's more than text: `told`, and `under` it, in a frame.
    pub fn card(
        told: impl Fn(&App) -> Vec<notice::Line> + 'static,
        under: AnyView,
        known: Rc<dyn Known>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self { form: Form::Card(Box::new(told), under), ..Self::new("", false, known, cx) }
    }

    pub fn is_empty(&mut self, cx: &mut Context<Self>) -> bool {
        self.made(cx).lines.is_empty()
    }

    pub fn is_opened(&self) -> bool {
        !self.texts.shown.is_empty()
    }

    /// Whether it's one that couldn't be sent.
    pub fn set_failed(&mut self, is_failed: bool, cx: &mut Context<Self>) {
        if self.texts.is_failed != is_failed {
            self.texts.is_failed = is_failed;
            self.changed(cx);
        }
    }

    /// Whose it is, when it was sent, and what's said of it.
    pub fn set_around(&mut self, around: Around, cx: &mut Context<Self>) {
        if self.around != around {
            self.around = around;
            self.changed(cx);
        }
    }

    /// While it's edited: this is in its text's place.
    pub fn set_instead(&mut self, view: Option<AnyView>, cx: &mut Context<Self>) {
        self.instead = view;
        self.changed(cx);
    }

    /// Somebody's called something else.
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        let is_waiting = |it: &(Entity<Attached>, bool), cx: &App| it.0.read(cx).is_waiting();
        if self.texts.attached.values().any(|it| is_waiting(it, cx))
            && self.texts.known.store().is_some()
        {
            let mut files = Vec::new();
            find(&self.blocks, &mut Vec::new(), &mut Vec::new(), &mut files);
            self.texts.attached.retain(|_, it| !is_waiting(it, cx));
            self.attach(files, cx);
        }
        self.made = None;
        cx.notify();
    }

    fn made(&mut self, cx: &mut Context<Self>) -> Rc<Whole> {
        let (theme, dates) = (cx.theme(), cx.dates());
        let has_previews = cx.settings().privacy.link_previews;
        if let Some((of, with, had, made)) = &self.made
            && (*of, *with, *had) == (theme, dates, has_previews)
        {
            return made.clone();
        }
        self.texts.dates = dates;
        self.texts.code = CODE[usize::from(theme.is_light())];
        let (texts, colours) = (&self.texts, theme.colours());
        let codes = &mut self.codes.iter().enumerate();
        let inside = match &self.form {
            _ if let Some(view) = &self.instead => Some(Made::Instead(view.clone())),
            Form::Message | Form::Notice(_) => None,
            Form::Card(told, under) => {
                Some(Made::Card(notice::made(&told(cx), texts, colours), under.clone()))
            }
            Form::Forward(at) => {
                let mut all = vec![notice::forwarded(&cx.t("chat.forward.label"), colours)];
                all.extend(make(&self.blocks, texts, codes, theme));
                all.extend(at.map(|at| notice::first_sent(at, texts, colours)));
                Some(Made::Forward(all))
            }
        };
        let mut blocks = match (&self.form, inside) {
            (Form::Notice(told), _) => notice::made(&told(cx), texts, colours),
            (_, Some(inside)) => whole(&[], Some(inside), &self.around, texts, codes, theme),
            (_, None) => whole(&self.blocks, None, &self.around, texts, codes, theme),
        };
        let previews = self.previews.iter().filter(|_| has_previews);
        blocks.extend(previews.map(|it| Made::Preview(it.ready(texts, colours))));
        let made = Rc::new(Whole { lines: lines::lines(&blocks), blocks });
        self.made = Some((theme, dates, has_previews, made.clone()));
        self.waiting = when_changed(self.counting.iter().copied(), cx, Self::changed);
        made
    }

    fn point_at(&mut self, target: Option<Target>, cx: &mut Context<Self>) {
        if self.texts.over != target {
            // Some look different then.
            let is_drawn = |it: &Option<Target>| {
                use Target::{Answered, Author, Channel, Link, Pins, Spoiler, Versions};
                let it = it.as_ref();
                it.is_some_and(|it| {
                    matches!(
                        it,
                        Link(_) | Spoiler(_) | Channel(_) | Author | Versions | Answered(_) | Pins
                    )
                })
            };
            let is_changed = is_drawn(&self.texts.over) || is_drawn(&target);
            self.texts.over = target;
            if is_changed {
                self.made = None;
            }
            cx.notify();
        }
    }

    /// `is_outside`: a link is wanted in the browser, whatever it's to.
    fn press(&mut self, target: Target, is_outside: bool, cx: &mut Context<Self>) {
        match target {
            Target::Hint(_) => {}
            Target::Spoiler(spoiler) => {
                self.texts.shown.insert(spoiler);
                self.changed(cx);
            }
            Target::Link(link) => {
                let page = self.texts.known.own_page(&link.address).filter(|_| !is_outside);
                cx.emit(Pressed(page.map_or(Target::Link(link), Target::Page)));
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
            Made::Lines { rows, heading, .. } => {
                let rows = rows.iter().map(|words| self.row(words, *heading, path, window, cx));
                let rows = rows.collect::<Vec<_>>();
                div().children(rows).into_any_element()
            }
            Made::Quote(inside) => {
                let id = ("quote", path.line);
                self.column(inside, path, window, cx)
                    .id(id)
                    .role(Role::Blockquote)
                    .pl(px(12.))
                    .border_l(px(4.))
                    .border_color(colour(colours.border_light))
                    .into_any_element()
            }
            Made::Forward(inside) => {
                let below = inside.last().map_or(0., |block| margins(block).1);
                self.column(inside, path, window, cx)
                    .pt(px(2.))
                    .pb(px(2. + below))
                    .pl(px(10.))
                    .border_l(px(3.))
                    .border_color(colour(colours.border_light))
                    .into_any_element()
            }
            Made::Card(inside, under) => {
                let words = self.column(inside, path, window, cx);
                div()
                    .w_full()
                    .max_w(px(440.))
                    .p(px(12.))
                    .border_1()
                    .border_color(colour(colours.border_dark))
                    .rounded(px(RADIUS_LG))
                    .bg(colour(colours.bg_card))
                    .child(words)
                    .child(div().pt(px(10.)).child(under.clone()))
                    .into_any_element()
            }
            Made::Instead(view) => view.clone().into_any_element(),
            Made::Preview(ready) => {
                let words = match ready {
                    preview::Ready::Card { words, .. } => {
                        Some(self.column(words, path, window, cx))
                    }
                    preview::Ready::Alone(..) => None,
                };
                self.preview(ready, words, cx).into_any_element()
            }
            Made::List { first, items } => {
                self.list(*first, items, path, window, cx).into_any_element()
            }
            Made::Head(row) => self.row(row, None, path, window, cx),
            Made::Result(row, is_won) => {
                let row = self.row(row, None, path, window, cx);
                notice::result(row, *is_won, colours).into_any_element()
            }
            Made::Blank(row) => {
                path.line += 1;
                row.draw(&self.texts).into_any_element()
            }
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
    ) -> Stateful<Div> {
        const ROOM: f32 = 22.5;
        path.lists += usize::from(first.is_none());
        let depth = path.lists;
        let mut number = first.unwrap_or(0);
        let mut below: f32 = 0.;
        let mut list =
            div().id(("list", path.line)).role(Role::List).flex().flex_col().pl(px(ROOM));
        for (index, item) in items.iter().enumerate() {
            let marker = match first {
                Some(_) => number_before(number),
                None => bullet(depth, colour(cx.colours().fg)),
            };
            number = number.saturating_add(1);
            let top = item.first().map_or(0., |block| margins(block).0);
            let room = if index == 0 { 0. } else { below.max(top) };
            below = item.last().map_or(0., |block| margins(block).1);
            let id = ("item", path.line);
            path.number = first.map(|_| number.saturating_sub(1));
            let inside = self.column(item, path, window, cx).min_h(LINE_HEIGHT);
            list = list.child(
                div()
                    .id(id)
                    .role(Role::ListItem)
                    .pt(px(room))
                    .child(div().relative().child(marker).child(inside)),
            );
        }
        path.lists -= usize::from(first.is_none());
        list
    }

    fn row(
        &self,
        words: &Words,
        heading: Option<u8>,
        path: &mut Path<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some((view, hidden)) = &words.alone {
            return self.alone(view, *hidden, cx);
        }
        let row = words.draw(&self.texts);
        let line = path.line;
        path.line += 1;
        let over = self.texts.over.clone();
        let is_pressed = over.as_ref().is_some_and(|over| !matches!(over, Target::Hint(_)));
        let number = path.number.take();
        let spoken = window.is_a11y_active().then(|| path.lines_of.get(line)).flatten().map(|it| {
            let text = it.spoken(0..it.length(), &cx.t("chat.message.spoiler"));
            number.map_or_else(|| text.clone(), |number| format!("{number}. {text}"))
        });
        let stops = self.stops(line, words, path, cx);
        let row = self.line(line, path.lines_of, row, !is_pressed, cx);
        let row = row.over(stops);
        let told = div().id(("row", line)).when_some(spoken, |it, spoken| {
            let it = it.role(heading.map_or(Role::Paragraph, |_| Role::Heading)).aria_label(spoken);
            it.when_some(heading, |it, level| it.aria_level(level.into()))
        });
        if words.targets.is_empty() {
            return told.child(row).into_any_element();
        }
        let hint = match &over {
            Some(Target::Hint(hint)) => Some(hint.clone()),
            Some(Target::Versions) => Some(cx.t("chat.message.showEdits")),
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
        let (clicked, elsewhere) = (moved.clone(), moved.clone());
        told.when(is_pressed, |it| it.cursor_pointer())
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
                    this.press(target, held(event), cx);
                }
            }))
            // The middle button opens a link outside.
            .on_aux_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if let Some(link @ Target::Link(_)) =
                    elsewhere(event.position()).filter(|_| event.is_middle_click())
                {
                    this.press(link, true, cx);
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
    /// The number of the item that starts with the next line.
    number: Option<u32>,
    /// What the last line ended with, to know if it goes on.
    goes_on: Option<Target>,
    /// How many lists with bullets it's in.
    lists: usize,
}

/// Whether a key says that a link is wanted elsewhere.
fn held(event: &ClickEvent) -> bool {
    let held = event.modifiers();
    held.control || held.shift || held.alt || held.platform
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
        Made::Head(_) | Made::Blank(_) | Made::Instead(_) => (0., 0.),
        Made::Result(..) => (4., 0.),
        Made::Forward(_) => (2., 2.),
        Made::Card(..) => (4., 4.),
        Made::Preview(preview::Ready::Alone(_, preview::Kind::YouTube)) => (10., 10.),
        Made::Preview(_) => (4., 0.),
        Made::Code(..) => (4., 4.),
    }
}

/// The times that are told by how far off they are, the blocks of code and the files, in their order.
fn find(
    blocks: &[Block],
    times: &mut Vec<i64>,
    codes: &mut Vec<Code>,
    files: &mut Vec<(String, String)>,
) {
    for block in blocks {
        match block {
            Block::Paragraph(line) | Block::Heading(_, line) => {
                times.extend(line.iter().filter_map(|piece| match piece.what {
                    What::Time { unix, style: Some('R') } => Some(unix),
                    _ => None,
                }));
                files.extend(line.iter().filter_map(|piece| match &piece.what {
                    What::Attached { address, name } => Some((address.clone(), name.clone())),
                    _ => None,
                }));
            }
            Block::Quote(inside) => find(inside, times, codes, files),
            Block::List { items, .. } => {
                items.iter().for_each(|item| find(item, times, codes, files));
            }
            Block::Code { language, text } => {
                codes.push(Code::new(language.clone(), text.clone()));
            }
            Block::Blank => {}
        }
    }
}

/// All of a message: `blocks`, or `inside` by itself. `codes`: those that are still to come.
fn whole(
    blocks: &[Block],
    inside: Option<Made>,
    around: &Around,
    texts: &Texts,
    codes: &mut Enumerate<Iter<Code>>,
    theme: Theme,
) -> Vec<Made> {
    let colours = theme.colours();
    let line =
        |row| Made::Lines { rows: vec![row], margins: (0., 0.), heading: None, is_joined: true };
    let is_text = |block: Option<&Block>| matches!(block, Some(Block::Paragraph(_)));
    // In a compact chat the text goes on after the name.
    let is_before = around.is_compact && is_text(blocks.first());
    let is_after = is_text(blocks.last());
    let mut made = Vec::with_capacity(blocks.len() + 2);
    if !is_before && let Some(head) = around.line(texts, colours) {
        made.push(if around.is_compact { line(head) } else { Made::Head(head) });
    }
    made.extend(inside);
    let last = blocks.len().saturating_sub(1);
    for (index, block) in blocks.iter().enumerate() {
        let edges = Edges {
            before: (is_before && index == 0).then_some(around),
            after: (is_after && index == last).then_some(around),
        };
        made.push(make_one(block, edges, texts, codes, theme));
    }
    if !is_after {
        let edges = Edges { before: None, after: Some(around) };
        let rows = rows(&Vec::new(), PLAIN, texts, colours, edges);
        made.extend(rows.into_iter().filter(Words::is_any).map(line));
    }
    made
}

fn make(
    blocks: &[Block],
    texts: &Texts,
    codes: &mut Enumerate<Iter<Code>>,
    theme: Theme,
) -> Vec<Made> {
    let made = blocks.iter().map(|block| make_one(block, Edges::default(), texts, codes, theme));
    made.collect()
}

fn make_one(
    block: &Block,
    edges: Edges<'_>,
    texts: &Texts,
    codes: &mut Enumerate<Iter<Code>>,
    theme: Theme,
) -> Made {
    let colours = theme.colours();
    match block {
        Block::Paragraph(line) => {
            let rows = rows(line, PLAIN, texts, colours, edges);
            let is_joined = edges.is_joined();
            Made::Lines { rows, margins: (0., 0.), heading: None, is_joined }
        }
        Block::Blank => Made::Blank(rows(&Vec::new(), PLAIN, texts, colours, edges).remove(0)),
        Block::Heading(level, line) => {
            let size = px(match level {
                1 => 24.,
                2 => 20.,
                _ => 16.,
            });
            let look = Look { size, line_height: (size * 1.3).round(), weight: FontWeight::BOLD };
            let rows = rows(line, look, texts, colours, edges);
            Made::Lines { rows, margins: (4., 2.), heading: Some(*level), is_joined: false }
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
    }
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
        let mut path =
            Path { line: 0, lines_of: &made.lines, number: None, goes_on: None, lists: 0 };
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
