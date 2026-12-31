//! The commands that can be written, for "/" in an empty message box (`CommandSuggestions.jsx`), each bot's under its name.
//! The keyboard stays in the box: whoever has it gives its keys here first, with [`CommandList::key`].

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Context, Div, Empty, Entity, EventEmitter, FontWeight, KeyDownEvent, MouseButton, Render, Role,
    ScrollHandle, Stateful, Window, div, prelude::*, px,
};
use voicaw_client::commands::{Bot, Entry, find, wanted};

use super::bot;
use crate::look::Looks;
use crate::message_box::{Around, BoxEvent, MessageBox};
use crate::messages::OpenChat;
use crate::named::Named;
use crate::suggestions::{over_box, title_of};
use crate::ui::{colour, text, with_bold};

/// Of a bot's name.
const HEAD: f32 = 26.;
/// How far from the top it stays while its commands go by.
const STAYS: f32 = 2.;
/// Round the rows.
const PADDING: f32 = 6.;

/// This one's to be filled in.
pub struct Picked(pub Arc<Entry>);

pub struct CommandList {
    chat: Entity<OpenChat>,
    message_box: Entity<MessageBox>,
    around: Rc<dyn Around>,
    /// What's typed after the "/", if nothing else is.
    wanted: Option<String>,
    /// What that was when Escape was pressed.
    dismissed: Option<String>,
    found: Vec<Arc<Entry>>,
    /// The one that Enter picks.
    at: usize,
    scroll: ScrollHandle,
}

impl EventEmitter<Picked> for CommandList {}

/// What's in the list, from the top.
enum Line<'a> {
    Title,
    Bot(&'a Bot),
    Entry(usize, &'a Entry),
}

impl CommandList {
    pub fn new(
        chat: Entity<OpenChat>,
        message_box: Entity<MessageBox>,
        around: Rc<dyn Around>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&message_box, |this, _, event, cx| {
            if let BoxEvent::Changed { edited } = event {
                if *edited {
                    this.go_to(0, cx);
                }
                this.look(cx);
            }
        })
        .detach();
        let this = Self {
            chat,
            message_box,
            around,
            wanted: None,
            dismissed: None,
            found: Vec::new(),
            at: 0,
            scroll: ScrollHandle::new(),
        };
        // Ready before they're wanted.
        this.ask(false, cx);
        this
    }

    fn ask(&self, afresh: bool, cx: &mut Context<Self>) {
        let chat = self.chat.read(cx).chat().clone();
        cx.spawn(async move |this, cx| {
            if chat.ask_commands(afresh).await.is_some() {
                // Fails when the chat's been left.
                let _ = this.update(cx, Self::look);
            }
        })
        .detach();
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let editor = self.message_box.read(cx).editor();
        let is_at_end = editor.before_cursor() == editor.text();
        let now = wanted(editor.text()).filter(|_| is_at_end).map(str::to_owned);
        if now.is_some() && self.wanted.is_none() {
            // They may have changed.
            self.ask(true, cx);
        }
        let commands = self.chat.read(cx).chat().commands();
        let shown = now.as_ref().filter(|now| self.dismissed.as_ref() != Some(now));
        let found = match shown.zip(commands) {
            Some((wanted, commands)) => find(&commands, wanted),
            None => Vec::new(),
        };
        if now != self.wanted || found != self.found {
            (self.wanted, self.found) = (now, found);
            cx.notify();
        }
    }

    pub fn is_open(&self) -> bool {
        !self.found.is_empty()
    }

    fn go_to(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.at != at {
            self.at = at;
            cx.notify();
        }
    }

    /// Whether it was for this, and not for the box.
    pub fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let many = self.found.len();
        if many == 0 {
            return false;
        }
        let at = self.at.min(many - 1);
        match event.keystroke.key.as_str() {
            key @ ("down" | "up") => {
                self.go_to((at + if key == "down" { 1 } else { many - 1 }) % many, cx);
                self.show();
            }
            "enter" | "tab" => self.pick(at, cx),
            "escape" => {
                self.dismissed.clone_from(&self.wanted);
                self.look(cx);
            }
            _ => return false,
        }
        true
    }

    fn pick(&self, at: usize, cx: &mut Context<Self>) {
        if let Some(entry) = self.found.get(at) {
            cx.emit(Picked(entry.clone()));
        }
    }

    fn lines(&self) -> Vec<Line<'_>> {
        let mut lines = vec![Line::Title];
        let mut before = None;
        for (at, entry) in self.found.iter().enumerate() {
            if before.replace(entry.bot.id) != Some(entry.bot.id) {
                lines.push(Line::Bot(&entry.bot));
            }
            lines.push(Line::Entry(at, entry));
        }
        lines
    }

    /// Scrolls to the one that Enter picks, no further than it takes to see it under its bot's name.
    fn show(&self) {
        let is_it = |line: &Line<'_>| matches!(line, Line::Entry(at, _) if *at == self.at);
        let Some(row) = self.lines().iter().position(is_it) else { return };
        let Some(it) = self.scroll.bounds_for_item(row) else { return };
        let (seen, mut offset) = (self.scroll.bounds(), self.scroll.offset());
        if it.top() + offset.y < seen.top() + px(HEAD) {
            offset.y = (seen.top() + px(HEAD) - it.top()).min(px(0.));
        } else if it.bottom() + offset.y > seen.bottom() {
            offset.y = seen.bottom() - it.bottom();
        }
        self.scroll.set_offset(offset);
    }

    // ---- drawing

    /// Over the head in this line: none if it's right under the title.
    fn before(row: usize) -> f32 {
        if row > 1 { 4. } else { 0. }
    }

    fn head(&self, of: &Bot, cx: &Context<Self>) -> Div {
        let (name, face) = bot(of, px(18.), &*self.around);
        div()
            .h(px(HEAD))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(6.))
            .bg(colour(cx.colours().bg_elevated))
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colour(cx.colours().fg_muted))
            .child(div().flex_none().child(face))
            .child(div().min_w_0().truncate().child(text(name)))
    }

    /// The name of the bot whose commands go by at the top stays there, until its last is gone.
    fn staying(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let (seen, offset) = (self.scroll.bounds(), self.scroll.offset().y);
        let lines = self.lines();
        let top = |row: usize| Some(self.scroll.bounds_for_item(row)?.top() + offset - seen.top());
        let heads = lines.iter().enumerate().filter_map(|(row, line)| match line {
            Line::Bot(of) => Some((row, *of, top(row)? + px(Self::before(row)))),
            _ => None,
        });
        let (row, of, _) = heads.take_while(|(.., top)| *top < px(STAYS)).last()?;
        let last = (row + 1..lines.len()).take_while(|row| matches!(lines[*row], Line::Entry(..)));
        let last = self.scroll.bounds_for_item(last.last()?)?;
        let at = (last.bottom() + offset - seen.top() - px(HEAD)).min(px(STAYS));
        let head = self.head(of, cx).ml(px(PADDING)).w(last.size.width).mt(at);
        // Whatever's under it isn't what's pressed there.
        let over = div().id("staying").absolute().top_0().left_0().right_0();
        let over = over.h(at + px(HEAD)).overflow_hidden().child(head);
        Some(over.block_mouse_except_scroll())
    }

    fn row(&self, at: usize, entry: &Entry, is_at: bool, cx: &Context<Self>) -> Stateful<Div> {
        let colours = cx.colours();
        let description = (!entry.description.is_empty()).then(|| {
            div()
                .truncate()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(colour(colours.fg_muted))
                .child(text(entry.description.clone()))
        });
        let name = div().font_weight(FontWeight::SEMIBOLD).child(text(format!("/{}", entry.name)));
        div()
            .id(("command", at))
            .role(Role::ListBoxOption)
            .aria_selected(is_at)
            .aria_label(format!("/{} {}", entry.name, entry.description))
            .px(px(6.))
            .py(px(5.))
            .rounded(px(4.))
            .when(is_at, |it| it.bg(colour(colours.bg_elevated_hover)))
            .cursor_pointer()
            // Not when it's scrolled under a pointer that rests.
            .on_mouse_move(cx.listener(move |this, _, _, cx| this.go_to(at, cx)))
            // Whoever types goes on.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.pick(at, cx);
                }),
            )
            .child(name)
            .children(description)
            .named_as(|| format!("command {}", entry.name))
    }
}

impl Render for CommandList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.found.is_empty() {
            return Empty.into_any_element();
        }
        let at = self.at.min(self.found.len() - 1);
        let wanted = self.wanted.as_deref().unwrap_or_default();
        let title = if wanted.is_empty() {
            text(cx.t("commands.picker.title")).into_any_element()
        } else {
            let written = format!("/{wanted}");
            let pieces =
                cx.language().pieces("commands.picker.matching", None, &[("query", &written)]);
            with_bold(&pieces, FontWeight::BOLD, None).into_any_element()
        };
        let mut title = Some(title_of(title, cx));
        let lines = self.lines().into_iter().enumerate().map(|(row, line)| match line {
            Line::Title => div().children(title.take()),
            Line::Bot(of) => div().pt(px(Self::before(row))).child(self.head(of, cx)),
            Line::Entry(index, entry) => div().child(self.row(index, entry, index == at, cx)),
        });
        let rows = div()
            .id("commands")
            .role(Role::ListBox)
            .aria_label(cx.t("commands.picker.label"))
            .children(lines.collect::<Vec<_>>());
        let staying = self.staying(cx);
        over_box("commands", &self.scroll, rows, staying, window, cx).into_any_element()
    }
}
