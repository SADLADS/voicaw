//! What a command asks for, in the message box's place (`CommandComposer.jsx`): it's run with what's filled in there. What its
//! bot answers comes by itself, as messages do.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, Context, Div, ElementId, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    KeyDownEvent, MouseButton, Render, Role, ScrollHandle, SharedString, Stateful, Task, Window,
    deferred, div, prelude::*, px, size,
};
use voicaw_client::bots::{Choice, Form, From, Outcome, Sign};
use voicaw_client::commands::{Asked, Entry, Filled, Given, Suggestion, Takes};
use voicaw_client::editor;
use voicaw_client::theme::RADIUS_MD;

use super::bot;
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::choices::Select;
use crate::form::filled;
use crate::look::Looks;
use crate::message_box::{Around, BoxEvent, MessageBox};
use crate::messages::OpenChat;
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::ui::{colour, falls, icon, text, tip};

/// Before the bot's asked what it suggests for what's typed.
const PAUSE: Duration = Duration::from_millis(250);

pub enum Told {
    /// It was used, or they'd rather not.
    Over,
    /// Its bot asks for more.
    Form(Form),
}

/// How one of the options is filled in.
enum Field {
    /// `picked`: of what the bot suggested, as long as nothing else is typed.
    Typed {
        typed: Entity<MessageBox>,
        picked: Option<Suggestion>,
    },
    Chosen(List, FocusHandle),
    File(FocusHandle),
}

struct List {
    all: Vec<Choice>,
    /// Which, as a member and a role may have the same number.
    chosen: Option<usize>,
    /// What's over some of them, and over which.
    titles: Vec<(usize, SharedString)>,
    /// Said until one's chosen.
    hint: SharedString,
}

/// For the option that the keyboard's in.
struct Suggested {
    of: usize,
    all: Vec<Suggestion>,
    /// They're being asked for.
    asking: Option<Task<()>>,
}

pub struct Filling {
    chat: Entity<OpenChat>,
    around: Rc<dyn Around>,
    entry: Arc<Entry>,
    fields: Vec<Field>,
    given: Given,
    suggested: Option<Suggested>,
    scroll: ScrollHandle,
    /// They wanted to run it before it was ready.
    has_tried: bool,
    is_busy: bool,
    trouble: Option<SharedString>,
    /// The button's.
    focus: FocusHandle,
}

impl EventEmitter<Told> for Filling {}

impl Focusable for Filling {
    /// What's filled in first.
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        match self.fields.first() {
            Some(Field::Typed { typed, .. }) => typed.focus_handle(cx),
            Some(Field::Chosen(_, focus) | Field::File(focus)) => focus.clone(),
            None => self.focus.clone(),
        }
    }
}

impl Filling {
    pub fn new(
        chat: Entity<OpenChat>,
        around: Rc<dyn Around>,
        entry: Arc<Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let options = entry.options.iter().enumerate();
        let fields = options.map(|(at, of)| match of.from(cx.language()) {
            Some(from) => Field::Chosen(List::new(of, &from, &*around, cx), cx.focus_handle()),
            None if of.takes == Takes::File => Field::File(cx.focus_handle()),
            None => Self::typed(at, of, window, cx),
        });
        let fields = fields.collect();
        Self {
            chat,
            around,
            entry,
            fields,
            given: Given::new(),
            suggested: None,
            scroll: ScrollHandle::new(),
            has_tried: false,
            is_busy: false,
            trouble: None,
            focus: cx.focus_handle(),
        }
    }

    pub fn has_keyboard(&self, window: &Window, cx: &gpui::App) -> bool {
        let is_in = |field: &Field| match field {
            Field::Typed { typed, .. } => typed.focus_handle(cx).is_focused(window),
            Field::Chosen(_, focus) | Field::File(focus) => focus.is_focused(window),
        };
        self.focus.is_focused(window) || self.fields.iter().any(is_in)
    }

    fn typed(at: usize, of: &Asked, window: &mut Window, cx: &mut Context<Self>) -> Field {
        let says = [of.name.clone().into(), SharedString::default()];
        let typed = filled(editor::Field::Line, says, "", of.longest(), window, cx);
        typed.update(cx, |typed, _| {
            typed.set_padding(size(px(8.), px(4.)));
            typed.set_text(px(14.), px(21.));
        });
        cx.subscribe(&typed, move |this, _, event, cx| match event {
            BoxEvent::Submitted => this.run(cx),
            BoxEvent::Changed { edited: true } => this.changed(at, cx),
            _ => {}
        })
        .detach();
        if of.is_suggested {
            let focus = typed.focus_handle(cx);
            cx.on_focus(&focus, window, move |this, _, cx| this.ask(at, cx)).detach();
            cx.on_blur(&focus, window, |this, _, cx| {
                this.suggested = None;
                cx.notify();
            })
            .detach();
        }
        Field::Typed { typed, picked: None }
    }

    /// Something else is typed.
    fn changed(&mut self, at: usize, cx: &mut Context<Self>) {
        let Field::Typed { typed, picked } = &mut self.fields[at] else { return };
        let said = typed.read(cx).editor().text().to_owned();
        // It's only what was picked, put there.
        if picked.as_ref().is_some_and(|picked| picked.name == said) {
            return;
        }
        *picked = None;
        self.give(at, Filled::Text(said), cx);
        if self.entry.options[at].is_suggested {
            self.ask(at, cx);
        }
    }

    fn give(&mut self, at: usize, what: Filled, cx: &mut Context<Self>) {
        self.given.insert(self.entry.options[at].name.clone(), what);
        self.trouble = None;
        cx.notify();
    }

    /// The bot, once nothing's typed for a moment. What it said before stays until then.
    fn ask(&mut self, at: usize, cx: &mut Context<Self>) {
        let (chat, entry) = (self.chat.read(cx).chat().clone(), self.entry.clone());
        let given = self.given.clone();
        let asking = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let all = chat.suggest(&entry, &given, &entry.options[at].name).await;
            // Fails when they've left it.
            let _ = this.update(cx, |this, cx| {
                this.suggested = Some(Suggested { of: at, all, asking: None });
                cx.notify();
            });
        });
        let before = self.suggested.take().filter(|it| it.of == at);
        let all = before.map(|it| it.all).unwrap_or_default();
        self.suggested = Some(Suggested { of: at, all, asking: Some(asking) });
        cx.notify();
    }

    fn pick(&mut self, one: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(suggested) = self.suggested.take() else { return };
        let Some(one) = suggested.all.into_iter().nth(one) else { return };
        self.give(suggested.of, Filled::Text(one.value.clone()), cx);
        let Field::Typed { typed, picked } = &mut self.fields[suggested.of] else { return };
        let name = one.name.clone();
        *picked = Some(one);
        typed.update(cx, |typed, cx| {
            typed.edit(window, cx, |editor| {
                editor.select_all();
                editor.insert(&editor::Content::plain(&name));
            });
        });
    }

    fn pick_file(at: usize, cx: &mut Context<Self>) {
        let picked = crate::file_dialog::which(false, cx);
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.give(at, Filled::File(path), cx);
                    }
                }
                Ok(Ok(None)) | Err(_) => {}
                // There's nothing that asks.
                Ok(Err(_)) => {
                    this.trouble = Some(cx.t("media.upload.failed"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn problem(&self, of: &Asked, cx: &gpui::App) -> Option<String> {
        of.problem(self.given.get(&of.name), cx.language())
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        self.has_tried = true;
        cx.notify();
        let is_wrong = self.entry.options.iter().any(|of| self.problem(of, cx).is_some());
        if is_wrong || self.is_busy || !self.entry.missing(&self.given).is_empty() {
            return;
        }
        self.is_busy = true;
        self.trouble = None;
        let (chat, entry) = (self.chat.read(cx).chat().clone(), self.entry.clone());
        let (given, language) = (self.given.clone(), cx.language());
        cx.spawn(async move |this, cx| {
            let done = chat.run(&entry, &given, language).await;
            // Fails when they've left it.
            let _ = this.update(cx, |this, cx| match done {
                Ok(outcome) => {
                    // The keyboard goes back to the box before the form takes it.
                    cx.emit(Told::Over);
                    if let Outcome::Form(form) = outcome {
                        cx.emit(Told::Form(form));
                    }
                }
                Err(why) => {
                    (this.is_busy, this.trouble) = (false, Some(why.into()));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        cx.stop_propagation();
        // What's over it goes first.
        if self.suggested.take().is_some_and(|it| !it.all.is_empty()) {
            cx.notify();
        } else {
            cx.emit(Told::Over);
        }
    }

    // ---- drawing

    fn head(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (name, face) = bot(&self.entry.bot, px(22.), &*self.around);
        let muted = colour(cx.colours().fg_muted);
        let front = colour(cx.colours().fg);
        let focus = own_focus("leave".into(), window, cx).tab_stop(true);
        let leave = div()
            .id("leave")
            .group("leave")
            .role(Role::Button)
            .aria_label(cx.t("commands.mode.leave"))
            .track_focus(&focus)
            .relative()
            .ml_auto()
            .flex_none()
            .h(px(24.))
            .px(px(6.))
            .flex()
            .items_center()
            .cursor_pointer()
            .child(
                icon(icon::XMARK)
                    .size(px(16.))
                    .text_color(muted)
                    .group_hover("leave", move |it| it.text_color(front)),
            )
            .children(ring(&focus, 4., 0., window, cx))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Told::Over)))
            .named("leave-command");
        let written = text(format!("/{}", self.entry.name));
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_none().child(face))
            .child(div().flex_none().font_weight(FontWeight::BOLD).child(written))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(muted)
                    .child(text(name)),
            )
            .child(leave)
    }

    /// Round what's filled in.
    fn framed(focus: &FocusHandle, is_wrong: bool, window: &Window, cx: &gpui::App) -> Div {
        let colours = cx.colours();
        let line = match focus.is_focused(window) {
            _ if is_wrong => colours.danger,
            true => colours.accent,
            false => colours.border_light,
        };
        div()
            .w_full()
            .min_h(px(32.))
            .border_1()
            .border_color(colour(line))
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.bg_base))
            .text_size(px(14.))
            .line_height(px(21.))
    }

    fn field(
        &self,
        at: usize,
        is_wrong: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let of = &self.entry.options[at];
        match &self.fields[at] {
            Field::Typed { typed, .. } => {
                let frame = Self::framed(&typed.focus_handle(cx), is_wrong, window, cx);
                frame.child(typed.clone()).into_any_element()
            }
            Field::Chosen(list, focus) => {
                let labels = list.all.iter().map(|one| one.label.clone().into());
                let labels = [list.hint.clone()].into_iter().chain(labels).collect();
                let this = cx.weak_entity();
                let choose = move |one: usize, _: &mut Window, cx: &mut gpui::App| {
                    // Fails when they've left it.
                    let _ = this.update(cx, |this, cx| {
                        let Field::Chosen(list, _) = &mut this.fields[at] else { return };
                        list.chosen = one.checked_sub(1);
                        let one = list.chosen.and_then(|one| list.all.get(one));
                        let value = one.map(|one| one.value.clone()).unwrap_or_default();
                        this.give(at, Filled::Text(value), cx);
                    });
                };
                let chosen = list.chosen.map_or(0, |at| at + 1);
                Select::new(("option", at), of.name.clone().into(), labels, chosen, focus, choose)
                    .in_composer(is_wrong)
                    .titled(list.titles.clone())
                    .disabled(self.is_busy)
                    .into_any_element()
            }
            Field::File(focus) => {
                let name = match self.given.get(&of.name) {
                    Some(Filled::File(path)) => {
                        path.file_name().map(|name| name.to_string_lossy().into_owned().into())
                    }
                    _ => None,
                };
                let name = name.unwrap_or_else(|| cx.t("native.files.none"));
                let focus = focus.clone().tab_stop(!self.is_busy);
                let behind = colour(cx.colours().bg_elevated_hover);
                let button = div().flex_none().px(px(8.)).py(px(3.)).rounded(px(3.)).bg(behind);
                Self::framed(&focus, is_wrong, window, cx)
                    .id(("file", at))
                    .role(Role::Button)
                    .aria_label(format!("{}: {name}", of.name))
                    .track_focus(&focus)
                    .px(px(8.))
                    .py(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .cursor_pointer()
                    .child(button.child(text(cx.t("native.files.choose"))))
                    .child(div().min_w_0().truncate().child(text(name)))
                    .when(!self.is_busy, |it| {
                        it.on_click(cx.listener(move |_, _, _, cx| Self::pick_file(at, cx)))
                    })
                    .into_any_element()
            }
        }
    }

    fn option(
        &self,
        at: usize,
        is_missing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let of = &self.entry.options[at];
        let problem = self.problem(of, cx);
        let field = self.field(at, problem.is_some() || is_missing, window, cx);
        let colours = cx.colours();
        let star = of
            .is_required
            .then(|| div().ml(px(2.)).text_color(colour(colours.danger_text)).child("*"));
        let name = div()
            .flex()
            .text_size(px(11.))
            .line_height(px(16.5))
            .font_weight(FontWeight::BOLD)
            .text_color(colour(colours.fg_muted))
            .child(text(of.name.to_uppercase()))
            .children(star);
        let problem = problem.map(|why| {
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(colour(colours.danger_text))
                .child(text(why))
        });
        let id = ElementId::from(("asked", at));
        div()
            .id(id)
            .flex()
            .flex_col()
            .gap(px(2.))
            .min_w(px(140.))
            .max_w_full()
            .flex_grow(1.)
            .flex_shrink(1.)
            .flex_basis(px(180.))
            .when(!of.description.is_empty(), |it| it.tooltip(tip(of.description.clone())))
            .child(name)
            .child(div().child(field).named_as(|| format!("asked {}", of.name)))
            .children(problem)
    }

    /// Over all of it.
    fn suggestions(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let suggested = self.suggested.as_ref()?;
        let colours = cx.colours();
        let row = || div().px(px(8.)).py(px(5.)).rounded(px(4.));
        let waits = suggested.all.is_empty().then(|| {
            row().text_color(colour(colours.fg_muted)).child(text(cx.t("commands.mode.loading")))
        });
        if waits.is_some() && suggested.asking.is_none() {
            return None;
        }
        let given = self.given.get(&self.entry.options[suggested.of].name);
        let rows = suggested.all.iter().enumerate().map(|(at, one)| {
            let is_it = matches!(given, Some(Filled::Text(value)) if *value == one.value);
            let under = colour(colours.bg_elevated_hover);
            row()
                .id(("suggestion", at))
                .role(Role::ListBoxOption)
                .aria_selected(is_it)
                .when(is_it, |it| it.bg(under))
                .hover(move |it| it.bg(under))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                        this.pick(at, window, cx);
                    }),
                )
                .child(text(one.name.clone()))
                .named_as(|| format!("suggestion {}", one.name))
        });
        let rows = div()
            .id("bot-suggestions")
            .role(Role::ListBox)
            .aria_label(cx.t("commands.mode.suggestions"))
            .p(px(4.))
            .children(waits)
            .children(rows.collect::<Vec<_>>());
        let rows = scrolls("bot-suggestions", &self.scroll, Bar::Page, rows, window, cx);
        let colours = cx.colours();
        let over = div()
            .absolute()
            .left(px(-1.))
            .right(px(-1.))
            .bottom_full()
            .mb(px(6.))
            .occlude()
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS_MD))
            .bg(colour(colours.bg_elevated))
            .shadow(vec![falls(colours.shadow, 8., 24.)])
            .child(rows.max_h(px(238.)).named("bot-suggestions"));
        Some(deferred(over).with_priority(1).into_any_element())
    }

    fn run_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let focus = self.focus.clone().tab_stop(!self.is_busy);
        let (muted, front) = (colour(cx.colours().fg_muted), colour(cx.colours().fg));
        div()
            .id("run")
            .role(Role::Button)
            .aria_label(cx.t("commands.mode.run"))
            .track_focus(&focus)
            .relative()
            .p(px(8.))
            .text_size(px(22.))
            .line_height(px(22.))
            .text_color(muted)
            .when(!self.is_busy, |it| {
                it.cursor_pointer()
                    .hover(move |it| it.text_color(front))
                    .on_click(cx.listener(|this, _, _, cx| this.run(cx)))
            })
            .child(text(cx.t("commands.mode.run")))
            .children(ring(&focus, RADIUS_MD, 0., window, cx))
            .named("run-command")
    }
}

impl List {
    /// Of those who see the channel, and of the channels as they're listed.
    fn new(of: &Asked, from: &From, around: &dyn Around, cx: &gpui::App) -> Self {
        let there = around.mentionable();
        let mut all = around.choices(from);
        all.retain(|one| match one.sign {
            Sign::Person(id) => there.people.iter().any(|person| person.id == id),
            _ => true,
        });
        if matches!(from, From::Channels(_)) {
            let place = |one: &Choice| there.channels.iter().position(|it| it.id == one.value);
            all.sort_by_key(|one| place(one).unwrap_or(usize::MAX));
        }
        for one in &mut all {
            match one.sign {
                Sign::Role(_) => one.label.insert(0, '@'),
                Sign::Channel { .. } => one.label.insert(0, '#'),
                _ => {}
            }
        }
        let hint = match (from, &of.takes) {
            (From::People, _) => "commands.mode.chooseMember",
            (From::Roles, _) => "commands.mode.chooseRole",
            (From::PeopleAndRoles, _) => "commands.mode.chooseMentionable",
            (From::Channels(_), _) => "commands.mode.chooseChannel",
            (From::Options(_), _) => "commands.mode.choose",
        };
        let titles = if *from == From::PeopleAndRoles {
            let people = all.iter().filter(|one| matches!(one.sign, Sign::Person(_))).count();
            let titles = [(1, "commands.mode.members"), (people + 1, "commands.mode.roles")];
            titles.map(|(at, title)| (at, cx.t(title))).into()
        } else {
            Vec::new()
        };
        Self { all, chosen: None, titles, hint: cx.t(hint) }
    }
}

impl Render for Filling {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entry = self.entry.clone();
        let missing: Vec<_> = if self.has_tried { entry.missing(&self.given) } else { Vec::new() };
        let options = entry
            .options
            .iter()
            .enumerate()
            .map(|(at, of)| self.option(at, missing.contains(&&*of.name), window, cx));
        let options: Vec<_> = options.collect();
        let has_options = !options.is_empty();
        let danger = colour(cx.colours().danger_text);
        let muted = colour(cx.colours().fg_muted);
        let missing = (!missing.is_empty())
            .then(|| cx.t_with("commands.mode.missing", &[("names", &missing.join(", "))]));
        let troubles = [missing, self.trouble.clone()].into_iter().flatten().enumerate();
        let troubles = troubles.map(|(at, why)| {
            div()
                .id(("command-trouble", at))
                .role(Role::Alert)
                .mt(px(6.))
                .text_size(px(13.))
                .line_height(px(19.5))
                .text_color(danger)
                .child(text(why))
                .named("command-trouble")
        });
        let description = (!entry.description.is_empty()).then(|| {
            div()
                .mt(px(2.))
                .ml(px(32.))
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(muted)
                .child(text(entry.description.clone()))
        });
        let sending = self.is_busy.then(|| {
            div().text_size(px(13.)).text_color(muted).child(text(cx.t("commands.mode.sending")))
        });
        let actions = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(10.))
            .mt(px(8.))
            .children(sending)
            .child(self.run_button(window, cx));
        div()
            .id("filling")
            .role(Role::Form)
            .aria_label(cx.t_with("commands.mode.label", &[("name", &entry.name)]))
            .relative()
            .px(px(10.))
            .py(px(8.))
            .on_key_down(cx.listener(Self::key))
            .child(self.head(window, cx))
            .children(description)
            .when(has_options, |it| {
                it.child(div().flex().flex_wrap().gap(px(8.)).mt(px(8.)).children(options))
            })
            .children(troubles)
            .child(actions)
            .children(self.suggestions(window, cx))
            .named("filling")
    }
}
