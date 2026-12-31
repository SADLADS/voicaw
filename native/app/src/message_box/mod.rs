//! The message box: typing, the cursor, selecting, the clipboard and input methods, on
//! `voicaw_client::editor` (client/src/editor/MessageEditor.jsx).

use std::{borrow::Cow, ops::Range, rc::Rc, time::Duration};

use gpui::{
    AccessibleAction, App, Bounds, ClipboardEntry, ClipboardItem, Context, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, Global, ImageSource, KeyDownEvent,
    MouseDownEvent, Pixels, Point, Render, Role, SharedString, Size, Subscription, Task,
    UTF16Selection, WeakFocusHandle, Window, WindowId, accesskit::ActionData, div, point,
    prelude::*, px, size,
};
use voicaw_client::{
    editor::{
        By, Content, Direction, Editor, Field, Names, NoNames, OBJECT, Object, Selection,
        from_utf16,
        preview::{Line, preview},
        to_utf16,
        words::word_at,
    },
    emoji::Used,
    spelling::Misspelled,
    suggestions::{Item, named_emoji},
    theme::{Colour, Theme},
};

use dragging::Dragging;

use crate::links;
use crate::{
    clock::when_changed,
    known::Known,
    look::Looks,
    rich_text::{Cursor, Paragraph, RichText, Selected, Spot},
    scroll::{Bar, Place, around},
    spelling::Spelling,
    ui::{colour, text},
};

mod area;
mod dragging;
pub mod look;
mod right_click;
mod spoken;

/// Around every key that's typed into one of these.
pub const TYPING: &str = "Typing";

const MAX_HEIGHT: Pixels = px(200.);
/// Of a password.
const DOT: char = '•';
/// Longer than any line.
const ENDLESS: Pixels = px(1_000_000.);
/// How many rows Page Up and Page Down go: as many as fit.
const PAGE: isize = 8;
const BLINK: Duration = Duration::from_millis(500);
/// How long after typing the spelling is checked.
const CHECK_AFTER: Duration = Duration::from_millis(250);

/// What the box can't know by itself, from the chat it's in.
pub trait Around: Known {
    /// What a screen reader calls the box.
    fn label(&self) -> SharedString;
}

/// A form's field: nobody's mentioned in it.
struct Label(SharedString);

impl Names for Label {
    fn person(&self, id: &str) -> Option<String> {
        NoNames.person(id)
    }
    fn role(&self, id: &str) -> Option<(String, Option<Colour>)> {
        NoNames.role(id)
    }
    fn channel(&self, id: &str) -> Option<String> {
        NoNames.channel(id)
    }
}

impl Known for Label {
    fn emoji(&self, _: &str, _: Pixels) -> ImageSource {
        SharedString::default().into()
    }
}

impl Around for Label {
    fn label(&self) -> SharedString {
        self.0.clone()
    }
}

pub enum BoxEvent {
    /// The text (`edited`) or only the cursor changed.
    Changed {
        edited: bool,
    },
    Submitted,
    /// Files or a picture were pasted.
    Files(ClipboardItem),
}

struct ShownLine {
    range: Range<usize>,
    text: SharedString,
    line: Line,
    composing: Option<Range<usize>>,
    paragraph: Rc<Paragraph>,
}

/// What dragging the mouse selects by, and what was selected first.
struct Selecting {
    by: Unit,
    first: Range<usize>,
    mouse: Point<Pixels>,
    _scrolling: Task<()>,
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Character,
    Word,
    Line,
}

pub struct MessageBox {
    editor: Editor,
    /// One of a form (field.rs).
    field: Option<Field>,
    /// The room left and right of the text, and above and under it.
    padding: Size<Pixels>,
    /// Of its words.
    size: Pixels,
    line_height: Pixels,
    /// Else as high as its text, up to a point.
    height: Option<Pixels>,
    around: Rc<dyn Around>,
    /// What a screen reader calls it, if not as `around` says.
    label: Option<SharedString>,
    /// The one its lines are made for.
    theme: Theme,
    placeholder: SharedString,
    lines: Vec<ShownLine>,
    focus: FocusHandle,
    /// It's getting the keyboard by [`Self::go_on`].
    goes_on: bool,
    /// Where between two rows the cursor is.
    at_row_end: bool,
    /// Where up and down aim for, while only they're pressed.
    aim: Option<Pixels>,
    /// How far down it's scrolled.
    place: Place,
    /// And to the side, if it's one line.
    across: Pixels,
    /// The cursor should be scrolled to.
    reveal: bool,
    selecting: Option<Selecting>,
    /// What's selected, while the mouse is held on it.
    dragging: Option<Dragging>,
    cursor_shows: bool,
    blinking: Option<Task<()>>,
    /// Until a time in it that goes on counting reads differently.
    counting: Option<Task<()>>,
    misspelled: Misspelled,
    checking: Option<Task<()>>,
    /// Until it's known what a word may have been meant to be.
    right_clicked: Option<Task<()>>,
    rows: spoken::Rows,
    _spelling: Subscription,
    /// The window it's in, and what it's told by it.
    window: Option<(WindowId, [Subscription; 3])>,
}

/// The form's field that was last written in.
struct InForm(WeakFocusHandle);
impl Global for InForm {}

/// Whether the keyboard's in a field that isn't a chat's box.
pub fn is_writing_elsewhere(window: &Window, cx: &App) -> bool {
    let field = cx.try_global::<InForm>().and_then(|InForm(field)| field.upgrade());
    field.is_some_and(|field| field.is_focused(window))
}

impl EventEmitter<BoxEvent> for MessageBox {}

impl Focusable for MessageBox {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MessageBox {
    pub fn new(
        message: &str,
        max_length: Option<usize>,
        placeholder: SharedString,
        around: Rc<dyn Around>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = Editor::with(message, max_length, &*around);
        Self::with(editor, None, placeholder, around, window, cx)
    }

    /// One of a form. `label`: what a screen reader calls it.
    pub fn field(
        field: Field,
        text: &str,
        max_length: Option<usize>,
        label: SharedString,
        placeholder: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = Editor::field(field, text, max_length);
        Self::with(editor, Some(field), placeholder, Rc::new(Label(label)), window, cx)
    }

    fn with(
        editor: Editor,
        field: Option<Field>,
        placeholder: SharedString,
        around: Rc<dyn Around>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let spelling = Spelling::shared(cx);
        let checked = cx.observe(&spelling, |this, _, cx| this.check_spelling(cx));
        let mut this = Self {
            editor,
            field,
            padding: size(px(8.), px(8.)),
            size: look::FONT_SIZE,
            line_height: look::LINE_HEIGHT,
            height: None,
            around,
            label: None,
            theme: cx.theme(),
            placeholder,
            lines: Vec::new(),
            focus,
            goes_on: false,
            at_row_end: false,
            aim: None,
            place: Place::default(),
            across: px(0.),
            reveal: true,
            selecting: None,
            dragging: None,
            cursor_shows: false,
            blinking: None,
            counting: None,
            misspelled: Misspelled::default(),
            checking: None,
            right_clicked: None,
            rows: spoken::Rows::default(),
            _spelling: checked,
            window: None,
        };
        this.follow(window, cx);
        this.show_lines();
        this.check_spelling(cx);
        this
    }

    /// The window may be another than before: it was closed, and what's in it was kept.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = window.window_handle().window_id();
        if self.window.as_ref().is_some_and(|(now, _)| *now == id) {
            return;
        }
        let told = [
            cx.on_focus(&self.focus, window, Self::focused),
            cx.on_blur(&self.focus, window, |this, window, cx| {
                // One line shows its start again.
                this.across = px(0.);
                this.blink(window, cx);
            }),
            cx.observe_window_activation(window, |this, window, cx| this.blink(window, cx)),
        ];
        self.window = Some((id, told));
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// Changes it from outside: a picked emoji, a draft, a sent message leaving it empty.
    pub fn edit(&mut self, window: &Window, cx: &mut Context<Self>, how: impl FnOnce(&mut Editor)) {
        how(&mut self.editor);
        self.changed(true, window, cx);
    }

    /// Its message was sent.
    pub fn empty(&mut self, cx: &mut Context<Self>) {
        self.editor.set("", &*self.around);
        (self.at_row_end, self.aim, self.reveal) = (false, None, true);
        self.show_lines();
        self.check_spelling(cx);
        cx.emit(BoxEvent::Changed { edited: true });
        cx.notify();
    }

    /// A form's done with it. Nothing brings it back.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.editor.clear_field();
        self.show_lines();
        cx.notify();
    }

    pub fn set_label(&mut self, label: SharedString) {
        self.label = Some(label);
    }

    pub fn set_placeholder(&mut self, placeholder: SharedString) {
        self.placeholder = placeholder;
    }

    /// Of a field: what it's for, which it says until something's typed.
    pub fn rename(&mut self, label: SharedString, says: SharedString, cx: &mut Context<Self>) {
        self.set_placeholder(says);
        self.set_label(label);
        cx.notify();
    }

    pub fn padding(&self) -> Size<Pixels> {
        self.padding
    }

    pub fn set_padding(&mut self, padding: Size<Pixels>) {
        self.padding = padding;
    }

    /// Of a field: other words than a message has.
    pub fn set_text(&mut self, size: Pixels, line_height: Pixels) {
        (self.size, self.line_height) = (size, line_height);
        self.lines.clear();
        self.show_lines();
    }

    pub fn set_height(&mut self, height: Pixels, cx: &mut Context<Self>) {
        self.height = Some(height);
        cx.notify();
    }

    /// Gives it the keyboard with the cursor where it was, whatever was pressed for it.
    pub fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.goes_on = !self.focus.is_focused(window);
        window.focus(&self.focus, cx);
    }

    fn focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::selecting::let_go(cx);
        if self.field.is_some() {
            cx.set_global(InForm(self.focus.downgrade()));
        }
        // As a browser does with a line that Tab comes to.
        let goes_on = std::mem::take(&mut self.goes_on);
        if !goes_on
            && self.is_one_line()
            && self.selecting.is_none()
            && window.last_input_was_keyboard()
        {
            self.editor.select_all();
        }
        self.reveal = true;
        self.blink(window, cx);
    }

    fn is_one_line(&self) -> bool {
        matches!(self.field, Some(Field::Line | Field::Secret))
    }

    fn is_secret(&self) -> bool {
        self.field == Some(Field::Secret)
    }

    // ---- showing it

    /// Where a place in the text is in what's seen of it.
    fn seen_place(&self, at: usize) -> usize {
        if !self.is_secret() {
            return at;
        }
        self.editor.text()[..at].chars().count() * DOT.len_utf8()
    }

    /// And back.
    fn place_seen(&self, at: usize) -> usize {
        if !self.is_secret() {
            return at;
        }
        let text = self.editor.text();
        text.char_indices().nth(at / DOT.len_utf8()).map_or(text.len(), |(at, _)| at)
    }

    fn seen_range(&self, range: &Range<usize>) -> Range<usize> {
        self.seen_place(range.start)..self.seen_place(range.end)
    }

    /// Works out what the lines look like, keeping the ones that are as they were.
    fn show_lines(&mut self) {
        // Where it would have gone may not be there any more.
        self.dragging = None;
        let composing = self.editor.composing().map(|range| self.seen_range(&range));
        if self.checks_spelling() {
            self.misspelled.follow(self.editor.text());
        }
        let content = seen(&self.editor, self.field);
        let shown = match self.field {
            None => preview(content.text()),
            Some(_) => content.text().split('\n').map(|_| Line::default()).collect(),
        };
        let mut old: Vec<_> = std::mem::take(&mut self.lines).into_iter().map(Some).collect();
        // Lines that came or went moved the ones after them.
        let moved = old.len().cast_signed() - shown.len().cast_signed();
        let mut start = 0;
        for (index, (text, line)) in content.text().split('\n').zip(shown).enumerate() {
            let range = start..start + text.len();
            start = range.end + 1;
            let composing = composing
                .as_ref()
                .filter(|part| part.start >= range.start && part.end <= range.end)
                .map(|part| part.start - range.start..part.end - range.start);
            let same = |one: &mut ShownLine| {
                *one.text == *text && one.line == line && one.composing == composing
            };
            // As it was before this edit.
            let before = old.get(index).and_then(Option::as_ref).map(|one| one.paragraph.clone());
            // Each only once: a paragraph knows where it's drawn.
            let kept = [Some(index), index.checked_add_signed(moved)]
                .into_iter()
                .flatten()
                .find_map(|at| old.get_mut(at)?.take_if(same));
            self.lines.push(match kept {
                Some(kept) => ShownLine { range, ..kept },
                None => {
                    let colours = self.theme.colours();
                    let part = composing.clone();
                    let paragraph = look::paragraph(
                        &content,
                        range.clone(),
                        &line,
                        part,
                        (self.size, self.line_height),
                        colours,
                    );
                    let (text, paragraph) =
                        (text.to_owned().into(), Rc::new(paragraph.edited_from(before)));
                    ShownLine { range, text, line, composing, paragraph }
                }
            });
        }
    }

    /// After every edit and move of the cursor.
    fn changed(&mut self, edited: bool, window: &Window, cx: &mut Context<Self>) {
        self.at_row_end = false;
        self.aim = None;
        self.reveal = true;
        if edited {
            self.show_lines();
        }
        self.checking = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CHECK_AFTER).await;
            // It fails only when the box is gone.
            let _ = this.update(cx, |this, cx| this.check_spelling(cx));
        }));
        self.blink(window, cx);
        window.invalidate_character_coordinates();
        cx.emit(BoxEvent::Changed { edited });
    }

    fn checks_spelling(&self) -> bool {
        matches!(self.field, None | Some(Field::Lines | Field::Wrapped))
    }

    fn check_spelling(&mut self, cx: &mut Context<Self>) {
        self.checking = None;
        if !self.checks_spelling() {
            return;
        }
        let checker = Spelling::shared(cx).update(cx, |spelling, cx| spelling.checker(cx));
        let is_right = checker.map(|checker| move |word: &str| checker.is_right(word));
        let is_right = is_right.as_ref().map(|is_right| is_right as &dyn Fn(&str) -> bool);
        let selection = self.editor.selection();
        let cursor = selection.is_empty().then_some(selection.head);
        let lines = self.lines.iter().map(|shown| &shown.line);
        if self.misspelled.check(lines, cursor, is_right) {
            cx.notify();
        }
    }

    /// Places in the text that are underlined.
    pub fn misspelled(&self) -> impl Iterator<Item = &Range<usize>> {
        self.misspelled.ranges()
    }

    /// Shows the cursor, and starts it blinking; or stops it when typing goes elsewhere.
    fn blink(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.cursor_shows = self.focus.is_focused(window) && window.is_window_active();
        self.blinking = self.cursor_shows.then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(BLINK).await;
                    let blinked = this.update(cx, |this, cx| {
                        this.cursor_shows = !this.cursor_shows;
                        cx.notify();
                    });
                    if blinked.is_err() {
                        return;
                    }
                }
            })
        });
        cx.notify();
    }

    // ---- places

    fn line_of(&self, at: usize) -> usize {
        self.lines.partition_point(|line| line.range.end < at).min(self.lines.len() - 1)
    }

    fn cursor_spot(&self) -> (usize, Spot) {
        let at = self.seen_place(self.editor.selection().head);
        let line = self.line_of(at);
        let at = at - self.lines[line].range.start;
        (line, Spot { at, at_row_end: self.at_row_end })
    }

    /// The cursor's line, and where it is in that line's element.
    fn cursor_in_line(&self, cx: &App) -> Option<(usize, Bounds<Pixels>)> {
        let (line, spot) = self.cursor_spot();
        let ShownLine { line: Line { block, .. }, paragraph, .. } = &self.lines[line];
        let cursor = paragraph.cursor_inside(spot, cx)?;
        Some((line, cursor + point(px(0.), look::room_above(*block))))
    }

    /// The character that `position` is on.
    fn character_under(&self, position: Point<Pixels>) -> Option<usize> {
        self.lines.iter().find_map(|line| {
            let under = line.paragraph.bounds()?.contains(&position);
            let at = under.then(|| line.paragraph.character_under(position))??;
            Some(self.place_seen(line.range.start + at))
        })
    }

    /// The place nearest to `position`; above all the text its start, and below it its end.
    fn place_at(&self, position: Point<Pixels>) -> (usize, bool) {
        let ends = self.lines.last().and_then(|line| line.paragraph.bounds());
        if ends.is_some_and(|bounds| position.y >= bounds.bottom()) {
            return (self.editor.text().len(), false);
        }
        let starts = self.lines.first().and_then(|line| line.paragraph.bounds());
        if starts.is_some_and(|bounds| position.y < bounds.top()) {
            return (0, false);
        }
        let starts_above = |line: &ShownLine| {
            line.paragraph.bounds().is_some_and(|bounds| bounds.top() <= position.y)
        };
        let line = &self.lines[self.lines.iter().rposition(starts_above).unwrap_or(0)];
        let spot = line.paragraph.spot_at(position);
        (self.place_seen(line.range.start + spot.at), spot.at_row_end)
    }

    // ---- moving the cursor

    fn move_to(
        &mut self,
        place: (usize, bool),
        extend: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.editor.stop_composing();
        self.editor.move_to(place.0, extend);
        self.changed(false, window, cx);
        self.at_row_end = place.1;
        self.keep_selected(cx);
    }

    /// Up or down by rows, over the lines.
    fn move_rows(
        &mut self,
        mut rows: isize,
        extend: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let (mut line, spot) = self.cursor_spot();
        let mut row = self.lines[line].paragraph.row_of(spot);
        let cursor = self.lines[line].paragraph.cursor(spot, cx);
        let aim = self.aim.or(cursor.map(|bounds| bounds.left())).unwrap_or_default();
        while rows != 0 {
            let down = rows > 0;
            if down && row + 1 < self.lines[line].paragraph.rows() {
                row += 1;
            } else if down && line + 1 < self.lines.len() {
                line += 1;
                row = 0;
            } else if !down && row > 0 {
                row -= 1;
            } else if !down && line > 0 {
                line -= 1;
                row = self.lines[line].paragraph.rows() - 1;
            } else {
                // Past the first or the last row: to the start or the end.
                let end = if down { self.editor.text().len() } else { 0 };
                self.move_to((end, false), extend, window, cx);
                return;
            }
            rows -= rows.signum();
        }
        let shown = &self.lines[line];
        let spot = shown.paragraph.nearest(row, aim);
        let at = self.place_seen(shown.range.start + spot.at);
        self.move_to((at, spot.at_row_end), extend, window, cx);
        self.aim = Some(aim);
    }

    fn move_to_row_edge(
        &mut self,
        end: bool,
        extend: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let (line, spot) = self.cursor_spot();
        let shown = &self.lines[line];
        let row = shown.paragraph.row_of(spot);
        let spot = if end { shown.paragraph.row_end(row) } else { shown.paragraph.row_start(row) };
        let at = self.place_seen(shown.range.start + spot.at);
        self.move_to((at, spot.at_row_end), extend, window, cx);
    }

    /// Ctrl and an arrow up or down: to the line above or below, in the same column.
    fn move_lines(&mut self, down: bool, extend: bool, window: &Window, cx: &mut Context<Self>) {
        let (line, spot) = self.cursor_spot();
        let paragraph = &self.lines[line].paragraph;
        let row = paragraph.row_of(spot);
        let rows = if down { paragraph.rows() - row } else { row + 1 };
        let rows = isize::try_from(rows).unwrap_or(isize::MAX);
        self.move_rows(if down { rows } else { -rows }, extend, window, cx);
    }

    // ---- keys

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.key == "escape" && self.dragging.take().is_some() {
            cx.stop_propagation();
            return cx.notify();
        }
        let held = key.modifiers;
        if held.alt || held.platform || held.function {
            return;
        }
        let by = if held.control { By::Word } else { By::Character };
        match (key.key.as_str(), held.control, held.shift) {
            // In reading order, also in text that goes from right to left.
            ("left", _, extend) => self.step(Direction::Back, by, extend, window, cx),
            ("right", _, extend) => self.step(Direction::Forward, by, extend, window, cx),
            ("up", false, extend) => self.move_rows(-1, extend, window, cx),
            ("down", false, extend) => self.move_rows(1, extend, window, cx),
            ("up", true, extend) => self.move_lines(false, extend, window, cx),
            ("down", true, extend) => self.move_lines(true, extend, window, cx),
            ("home", false, extend) => self.move_to_row_edge(false, extend, window, cx),
            ("end", false, extend) => self.move_to_row_edge(true, extend, window, cx),
            ("home", true, extend) => self.move_to((0, false), extend, window, cx),
            ("end", true, extend) => {
                self.move_to((self.editor.text().len(), false), extend, window, cx);
            }
            ("pageup", false, extend) => self.move_rows(-PAGE, extend, window, cx),
            ("pagedown", false, extend) => self.move_rows(PAGE, extend, window, cx),
            ("delete", false, true) | ("x", true, false) => self.cut(window, cx),
            ("insert", true, false) | ("c", true, false) => self.copy(cx),
            ("insert", false, true) | ("v", true, _) => {
                if let Some(item) = cx.read_from_clipboard() {
                    self.paste_item(&item, window, cx);
                }
            }
            ("backspace", _, _) => {
                self.editor.delete(Direction::Back, by);
                self.changed(true, window, cx);
            }
            ("delete", _, _) => {
                self.editor.delete(Direction::Forward, by);
                self.changed(true, window, cx);
            }
            ("a", true, false) => {
                self.select_all(window, cx);
            }
            ("z", true, false) => {
                self.editor.undo();
                self.changed(true, window, cx);
            }
            ("z", true, true) | ("y", true, false) => {
                self.editor.redo();
                self.changed(true, window, cx);
            }
            ("enter", false, shift)
                if self.is_one_line()
                    || self.field == Some(Field::Wrapped)
                    || (self.field.is_none() && !shift) =>
            {
                cx.emit(BoxEvent::Submitted);
            }
            ("enter", false, _) => {
                self.editor.type_text("\n");
                self.changed(true, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn object_at(&self, at: usize) -> Option<Range<usize>> {
        self.editor.text()[at..].starts_with(OBJECT).then(|| at..at + OBJECT.len_utf8())
    }

    fn object_ending_at(&self, at: usize) -> Option<Range<usize>> {
        self.editor.text()[..at].ends_with(OBJECT).then(|| at - OBJECT.len_utf8()..at)
    }

    fn step(
        &mut self,
        to: Direction,
        by: By,
        extend: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let selection = self.editor.selection();
        let beside = match to {
            Direction::Back => self.object_ending_at(selection.head),
            Direction::Forward => self.object_at(selection.head),
        };
        match beside {
            // Onto a mention or the like: it's selected, and the next press goes past it.
            Some(object) if by == By::Character && !extend && selection.is_empty() => {
                self.editor.select(Selection { anchor: object.start, head: object.end });
            }
            _ => self.editor.move_by(to, by, extend),
        }
        self.changed(false, window, cx);
        self.keep_selected(cx);
    }

    fn select_all(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.editor.select_all();
        self.changed(false, window, cx);
        // The whole of it is selected: nothing to scroll to.
        self.reveal = false;
        self.keep_selected(cx);
    }

    // ---- the clipboard

    fn copy(&self, cx: &App) {
        if let Some(text) = self.editor.copy() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn cut(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(text) = self.editor.cut() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.changed(true, window, cx);
        }
    }

    fn paste_item(&mut self, item: &ClipboardItem, window: &Window, cx: &mut Context<Self>) {
        let is_file = |entry: &ClipboardEntry| !matches!(entry, ClipboardEntry::String(_));
        if item.entries().iter().any(is_file) {
            cx.emit(BoxEvent::Files(item.clone()));
        } else if let Some(text) = item.text() {
            let cleaned = match self.field {
                Some(_) => text.clone(),
                None => links::cleaned(&text, cx),
            };
            self.editor.paste(&text, &cleaned, &*self.around);
            self.name_to_emoji();
            self.changed(true, window, cx);
        }
    }

    /// `:smile:` that was just written becomes the emoji. Undoing it gives its name back.
    fn name_to_emoji(&mut self) {
        if self.field.is_some() || !self.editor.selection().is_empty() {
            return;
        }
        let added = |name: &str| self.around.guilds()?.emoji_named(name);
        let Some((long, item)) = named_emoji(self.editor.before_cursor(), added) else { return };
        let used = self.around.used();
        let (written, id) = match &item {
            Item::Emoji(one) => {
                (Content::plain(one.in_tone(used.map_or(0, Used::tone))), one.id.to_owned())
            }
            Item::Added(one) => (item.written(0), Used::custom_id(&one.id)),
            _ => return,
        };
        self.editor.end_step();
        self.editor.complete(long, &written);
        self.editor.end_step();
        if let Some(used) = used {
            used.used(&id);
        }
    }

    /// Linux keeps what was last selected for the middle mouse button.
    #[cfg(target_os = "linux")]
    fn keep_selected(&self, cx: &App) {
        if let Some(text) = self.editor.copy() {
            cx.write_to_primary(ClipboardItem::new_string(text));
        }
    }

    #[cfg(target_os = "linux")]
    fn paste_selected(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let item = cx.read_from_primary();
        window.focus(&self.focus, cx);
        self.move_to(self.place_at(at), false, window, cx);
        if let Some(item) = item {
            self.paste_item(&item, window, cx);
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn keep_selected(&self, _: &App) {}

    #[cfg(not(target_os = "linux"))]
    fn paste_selected(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) {}

    // ---- the mouse

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        window.prevent_default();
        if event.click_count == 1 && !event.modifiers.shift && self.is_selected(event.position) {
            self.dragging = Some(Dragging::new(event.position));
            return;
        }
        let (at, at_row_end) = self.place_at(event.position);
        let by = match event.click_count {
            2 => Unit::Word,
            count if count > 2 => Unit::Line,
            _ => Unit::Character,
        };
        let extend = by == Unit::Character && event.modifiers.shift;
        let first = if extend {
            let anchor = self.editor.selection().anchor;
            anchor..anchor
        } else {
            // A click on a mention or the like selects it.
            let on = self.character_under(event.position).and_then(|at| self.object_at(at));
            on.unwrap_or_else(|| self.unit_at(at, by))
        };
        // While the mouse is held past an edge, it keeps scrolling that way.
        let scrolling = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let again = this.update_in(cx, |this, window, cx| {
                    if let Some(selecting) = &this.selecting {
                        this.mouse_dragged(selecting.mouse, window, cx);
                    }
                });
                if again.is_err() {
                    return;
                }
            }
        });
        let selecting =
            Selecting { by, first: first.clone(), mouse: event.position, _scrolling: scrolling };
        self.selecting = Some(selecting);
        self.editor.stop_composing();
        self.editor
            .select(Selection { anchor: first.start, head: if extend { at } else { first.end } });
        self.changed(false, window, cx);
        self.at_row_end = at_row_end && by == Unit::Character;
        self.keep_selected(cx);
    }

    fn unit_at(&self, at: usize, by: Unit) -> Range<usize> {
        let line = self.editor.line_at(at);
        match by {
            Unit::Character => at..at,
            Unit::Word if self.is_secret() => line,
            Unit::Word => {
                let word = word_at(&self.editor.text()[line.clone()], at - line.start);
                line.start + word.start..line.start + word.end
            }
            Unit::Line => line,
        }
    }

    fn mouse_dragged(&mut self, mouse: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let Some(selecting) = &mut self.selecting else { return };
        selecting.mouse = mouse;
        let (by, first) = (selecting.by, selecting.first.clone());
        let (at, at_row_end) = self.place_at(mouse);
        let unit = self.unit_at(at, by);
        let selection = if unit.start < first.start {
            Selection { anchor: first.end, head: unit.start }
        } else {
            Selection { anchor: first.start, head: unit.end.max(first.end) }
        };
        if selection != self.editor.selection() {
            self.editor.select(selection);
            self.changed(false, window, cx);
            self.at_row_end = at_row_end && by == Unit::Character;
            self.keep_selected(cx);
        }
    }
}

/// What's seen of what's in it: of a password, dots.
fn seen(editor: &Editor, field: Option<Field>) -> Cow<'_, Content> {
    if field != Some(Field::Secret) {
        return Cow::Borrowed(editor.content());
    }
    let dots = editor.text().chars().map(|_| DOT);
    Cow::Owned(Content::plain(&dots.collect::<String>()))
}

impl Render for MessageBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow(window, cx);
        if self.theme != cx.theme() {
            self.theme = cx.theme();
            self.lines.clear();
            self.show_lines();
        }
        let counting = self.editor.content().counting().collect::<Vec<_>>();
        self.counting = when_changed(counting, cx, |_, cx| cx.notify());
        let colours = self.theme.colours();
        let selection = self.seen_range(&self.editor.selection().range());
        let dropping = self.dropping_at();
        let (cursor_line, spot) = dropping.unwrap_or_else(|| self.cursor_spot());
        let is_active = self.focus.is_focused(window) && window.is_window_active();
        let lines = self.lines.iter().enumerate().map(|(index, shown)| {
            let ShownLine { range, line, paragraph, .. } = shown;
            let objects = match self.field {
                None => self.editor.content().objects(range.clone()),
                Some(_) => &[],
            };
            let objects = objects.iter();
            let objects = objects.map(|one: &Object| look::object(one, colours, &*self.around, cx));
            let selected = (!selection.is_empty()
                && selection.start <= range.end
                && selection.end >= range.start)
                .then(|| Selected {
                    range: selection.start.max(range.start) - range.start
                        ..selection.end.min(range.end) - range.start,
                    goes_on: selection.end > range.end,
                    colour: colour(colours.accent_soft),
                });
            let inside =
                |place: &&Range<usize>| place.start >= range.start && place.end <= range.end;
            let misspelled = self.misspelled.ranges().filter(inside);
            let misspelled = misspelled.map(|one| one.start - range.start..one.end - range.start);
            let misspelled = (misspelled.collect(), colour(colours.danger));
            let shows =
                dropping.is_some() || (is_active && self.cursor_shows && selection.is_empty());
            let cursor = (index == cursor_line)
                .then(|| Cursor { spot, colour: shows.then(|| colour(colours.accent_text)) });
            let text = RichText::new(paragraph.clone(), objects.collect());
            let line = {
                let text = text.misspelled(misspelled).selected(selected).cursor(cursor);
                look::line(text, line.block, colours)
            };
            if self.is_one_line() {
                // As long as it is: it's never on two rows.
                let line = div().w(ENDLESS).child(line).absolute();
                return line.left(self.padding.width).top(self.padding.height).into_any_element();
            }
            line.into_any_element()
        });
        let lines = lines.collect();
        let placeholder = self.editor.text().is_empty().then(|| {
            let line = div().absolute().left(self.padding.width).right(self.padding.width);
            let line = line.top(self.padding.height).truncate();
            let shade = if self.field.is_some() { colours.placeholder } else { colours.fg_muted };
            line.text_color(colour(shade)).child(text(self.placeholder.clone())).into_any_element()
        });
        let this = cx.entity();
        let area = div().child(area::Area { message_box: this.clone(), lines, placeholder });
        let spoken = window
            .is_a11y_active()
            .then(|| spoken::Spoken::new(self, cx.dates(), window.scale_factor()));
        div()
            .id("message-box")
            .track_focus(&self.focus)
            .key_context(TYPING)
            .when_some(spoken, |it, spoken| {
                let role = match self.field {
                    None | Some(Field::Lines | Field::Wrapped) => Role::MultilineTextInput,
                    Some(Field::Line) => Role::TextInput,
                    Some(Field::Secret) => Role::PasswordInput,
                };
                it.role(role)
                    .aria_label(self.label.clone().unwrap_or_else(|| self.around.label()))
                    .aria_placeholder(self.placeholder.clone())
                    .a11y_synthetic_children(|to| spoken.tell(to))
                    .on_a11y_action(AccessibleAction::SetTextSelection, asked(&this, false))
                    .on_a11y_action(AccessibleAction::ReplaceSelectedText, asked(&this, false))
                    .on_a11y_action(AccessibleAction::SetValue, asked(&this, true))
            })
            .on_key_down(cx.listener(Self::key_down))
            .text_size(self.size)
            .line_height(self.line_height)
            .text_color(colour(colours.fg))
            .child(around("lines", &self.place, Bar::Page, area, window, cx))
    }
}

/// Does what a screen reader or a program that listens to speech asks of `message_box`. `of_all`: what's to be put in goes in
/// place of all of it, not of what's selected.
fn asked(
    message_box: &Entity<MessageBox>,
    of_all: bool,
) -> impl FnMut(Option<&ActionData>, &mut Window, &mut App) + 'static {
    let message_box = message_box.clone();
    move |data, window, cx| {
        message_box.update(cx, |this, cx| match data {
            Some(ActionData::SetTextSelection(wanted)) => {
                if let Some(seen) = this.rows.selection(wanted) {
                    let (anchor, head) = (this.place_seen(seen.anchor), this.place_seen(seen.head));
                    let selection = Selection { anchor, head };
                    this.editor.stop_composing();
                    this.editor.select(selection);
                    this.changed(false, window, cx);
                }
            }
            Some(ActionData::Value(text)) => {
                if of_all {
                    this.editor.select_all();
                }
                this.editor.paste(text, text, &*this.around);
                this.changed(true, window, cx);
            }
            _ => {}
        });
    }
}

/// Typing, and what an input method composes. Places come and go in UTF-16 units.
impl EntityInputHandler for MessageBox {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        // An input method would learn a password.
        if self.is_secret() {
            return None;
        }
        let range = self.places(&range);
        *adjusted = Some(self.units(&range));
        Some(self.editor.text()[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.editor.selection();
        let reversed = selection.head < selection.anchor;
        Some(UTF16Selection { range: self.units(&selection.range()), reversed })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.editor.composing().map(|range| self.units(&range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.stop_composing();
        self.changed(true, window, cx);
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        self.paste_item(&item, window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.places(&range));
        self.editor.commit(range, text);
        self.name_to_emoji();
        self.changed(true, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|range| self.places(&range));
        let selected = selected.map(|one| from_utf16(text, one.start)..from_utf16(text, one.end));
        self.editor.compose(range, text, selected);
        self.changed(true, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.seen_range(&self.places(&range));
        let shown = &self.lines[self.line_of(range.start)];
        let spot = |at: usize| Spot { at: at - shown.range.start, at_row_end: false };
        let start = shown.paragraph.cursor(spot(range.start), cx)?;
        let end = shown.paragraph.cursor(spot(range.end.min(shown.range.end)), cx)?;
        // On more than one row: only where it starts.
        if end.top() > start.top() { Some(start) } else { Some(start.union(&end)) }
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(to_utf16(self.editor.text(), self.place_at(position).0))
    }
}

impl MessageBox {
    fn places(&self, range: &Range<usize>) -> Range<usize> {
        let text = self.editor.text();
        from_utf16(text, range.start)..from_utf16(text, range.end)
    }

    fn units(&self, range: &Range<usize>) -> Range<usize> {
        let text = self.editor.text();
        to_utf16(text, range.start)..to_utf16(text, range.end)
    }
}
