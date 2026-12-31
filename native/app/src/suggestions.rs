//! What's offered for what's being typed (`EditorSuggestions.jsx`), over a message box or over one that's edited in its place.
//! The keyboard stays in the box: whoever has it gives its keys here first, with [`Suggestions::key`].

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Empty, Entity, Focusable, FontWeight, Hsla, KeyDownEvent,
    MouseButton, Pixels, Render, Role, ScrollHandle, SharedString, Stateful, Task, Window,
    deferred, div, prelude::*, px,
};
use voicaw_client::emoji::Used;
use voicaw_client::suggestions::{Item, Kind, Suggested, suggest};
use voicaw_client::theme::RADIUS_LG;

use crate::assets::icon;
use crate::avatar::avatar;
use crate::channels::lock;
use crate::clock::{now, when_changed};
use crate::look::Looks;
use crate::message_box::{Around, BoxEvent, MessageBox};
use crate::messages::picture;
use crate::named::Named;
use crate::presence::sign_in_line;
use crate::scroll::{Bar, scrolls, show_row};
use crate::title_bar;
use crate::ui::{colour, icon, lifted, text, with_bold};

/// Of what's before a name.
pub const SIDE: Pixels = px(22.);

pub struct Suggestions {
    message_box: Entity<MessageBox>,
    around: Rc<dyn Around>,
    /// Over the chat, as wide as the composer. Else it takes room of its own.
    floats: bool,
    shown: Option<Suggested>,
    /// The one that Enter picks.
    at: usize,
    /// What was typed when Escape was pressed.
    dismissed: Option<String>,
    scroll: ScrollHandle,
    /// Until a time that counts reads differently.
    counting: Option<Task<()>>,
}

impl Suggestions {
    pub fn new(
        message_box: Entity<MessageBox>,
        around: Rc<dyn Around>,
        floats: bool,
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
        Self {
            message_box,
            around,
            floats,
            shown: None,
            at: 0,
            dismissed: None,
            scroll: ScrollHandle::new(),
            counting: None,
        }
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let dates = cx.dates();
        let shown = suggest(
            self.message_box.read(cx).editor().before_cursor(),
            self.dismissed.as_deref(),
            |wanted, most| match self.around.guilds() {
                Some(guilds) => guilds.find_emoji(wanted, most),
                None => Vec::new(),
            },
            || self.around.mentionable(),
            |words| dates.read(words, now()),
        );
        if shown != self.shown {
            self.shown = shown;
            cx.notify();
        }
    }

    fn go_to(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.at != at {
            self.at = at;
            cx.notify();
        }
    }

    /// Whether it was for this, and not for the box.
    pub fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(shown) = &self.shown else { return false };
        let many = shown.items.len();
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.dismissed = Some(shown.typed.clone());
            self.look(cx);
            return true;
        }
        if many == 0 {
            return false;
        }
        let at = self.at.min(many - 1);
        match key {
            "down" | "up" => {
                self.go_to((at + if key == "down" { 1 } else { many - 1 }) % many, cx);
                // After what they are.
                show_row(&self.scroll, self.at + 1);
            }
            "enter" | "tab" => self.pick(at, window, cx),
            _ => return false,
        }
        true
    }

    fn pick(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = &self.shown else { return };
        let Some(item) = shown.items.get(at) else { return };
        let item = match item {
            // "In 2 hours" is from when it's picked.
            Item::Time(then, style) => {
                Item::Time(cx.dates().read(&shown.query, now()).unwrap_or(*then), *style)
            }
            item => item.clone(),
        };
        let used = self.around.used();
        match (&item, used) {
            (Item::Emoji(one), Some(used)) => used.used(one.id),
            (Item::Added(one), Some(used)) => used.used(&Used::custom_id(&one.id)),
            _ => {}
        }
        let (long, written) = (shown.typed.len(), item.written(used.map_or(0, Used::tone)));
        window.focus(&self.message_box.focus_handle(cx), cx);
        self.message_box.update(cx, |it, cx| {
            it.edit(window, cx, |editor| {
                // Undoing it gives back what was typed.
                editor.end_step();
                editor.complete(long, &written);
            });
        });
    }

    // ---- drawing

    fn title(shown: &Suggested, cx: &App) -> AnyElement {
        let query = &shown.query;
        let with = |key, query: &str| {
            let words = cx.language().pieces(key, None, &[("query", &query)]);
            with_bold(&words, FontWeight::BOLD, None).into_any_element()
        };
        let plain = |key| text(cx.t(key)).into_any_element();
        let title = match shown.kind {
            Kind::Emoji => with("chat.suggestions.emojiTitle", query),
            Kind::Time if query.is_empty() => plain("chat.suggestions.time"),
            Kind::Time => with("chat.suggestions.timeFor", query),
            Kind::Mention if query.is_empty() => plain("common.members"),
            Kind::Mention => with("chat.suggestions.matching", &shown.typed),
            Kind::Channel if query.is_empty() => plain("chat.suggestions.channels"),
            Kind::Channel => with("chat.suggestions.matching", &shown.typed),
        };
        title_of(title, cx).into_any_element()
    }

    fn label(shown: &Suggested, cx: &App) -> SharedString {
        match shown.kind {
            Kind::Emoji => cx.t_with("chat.suggestions.emojiLabel", &[("query", &shown.query)]),
            Kind::Mention => cx.t("chat.suggestions.mentions"),
            Kind::Channel => cx.t("chat.suggestions.channels"),
            Kind::Time => cx.t("chat.suggestions.time"),
        }
    }

    /// What's in a row.
    fn inside(&self, item: &Item, cx: &App) -> Vec<AnyElement> {
        let muted = colour(cx.colours().fg_muted);
        let name = |name: SharedString| div().min_w_0().truncate().child(text(name));
        // Before it, as wide as a picture.
        let sign = |inside: AnyElement| {
            let sign = div().flex_none().w(SIDE).flex().justify_center();
            sign.font_weight(FontWeight::BOLD).text_color(muted).child(inside)
        };
        let small = |path| icon(path).size(px(16.)).text_color(muted).into_any_element();
        let all = match item {
            Item::Emoji(one) => {
                let drawn = one.in_tone(self.around.used().map_or(0, Used::tone));
                let drawn = div().flex_none().child(picture(drawn, SIDE, &*self.around));
                [Some(drawn), Some(name(format!(":{}:", one.id).into())), None]
            }
            Item::Added(one) => {
                let written = format!("<:{}:{}>", one.name, one.id);
                let drawn = div().flex_none().child(picture(&written, SIDE, &*self.around));
                let guild = note(&one.guild, muted);
                [Some(drawn), Some(name(format!(":{}:", one.name).into())), Some(guild)]
            }
            Item::Person(one) => {
                let shown = self.around.picture(&one.id.to_string());
                let shown = avatar(one.id, one.username.clone(), shown, SIDE);
                let shown = div().flex_none().child(shown);
                let other = (one.username != one.name).then(|| note(&one.username, muted));
                [Some(shown), Some(name(one.name.clone().into())), other]
            }
            Item::Role(one) => {
                let shade = one.colour.map(colour);
                let tinted = |it: Div| it.when_some(shade, |it, shade| it.text_color(shade));
                let at = tinted(sign(text("@").into_any_element()));
                [Some(at), Some(tinted(name(one.name.clone().into()))), None]
            }
            Item::Everyone(who) => {
                let about = if *who == "here" {
                    cx.t("chat.mentions.here")
                } else {
                    cx.t("chat.mentions.everyone")
                };
                let at = sign(text("@").into_any_element());
                [Some(at), Some(name(format!("@{who}").into())), Some(note(&about, muted))]
            }
            Item::Channel(one) => {
                let path = self.around.channel_icon(&one.id).unwrap_or(icon::HASHTAG);
                let under = one.category.as_ref().map(|category| note(category, muted));
                let drawn = div().relative().child(sign_in_line(path, 16., muted));
                let drawn = drawn.children(one.is_private.then(|| lock(muted, cx)));
                [Some(sign(drawn.into_any_element())), Some(name(one.name.clone().into())), under]
            }
            Item::Time(at, style) => {
                let reads = cx.dates().timestamp(*at, Some(*style), now());
                let kind = note(&cx.t(style_name(*style)), muted);
                [Some(sign(small(icon::CLOCK))), Some(name(reads.into())), Some(kind)]
            }
            Item::TimeWords => {
                let about = note(&cx.t("chat.suggestions.timeShortcut"), muted);
                [Some(sign(small(icon::CLOCK))), Some(name("@time".into())), Some(about)]
            }
        };
        all.into_iter().flatten().map(IntoElement::into_any_element).collect()
    }

    fn row(&self, at: usize, item: &Item, is_at: bool, cx: &Context<Self>) -> Stateful<Div> {
        div()
            .id(("suggestion", at))
            .role(Role::ListBoxOption)
            .aria_selected(is_at)
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(6.))
            .py(px(3.))
            .rounded(px(4.))
            .when(is_at, |it| it.bg(colour(cx.colours().bg_elevated_hover)))
            .cursor_pointer()
            .on_hover(cx.listener(move |this, is_over: &bool, _, cx| {
                if *is_over {
                    this.go_to(at, cx);
                }
            }))
            // Whoever types goes on.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.pick(at, window, cx);
                }),
            )
            .children(self.inside(item, cx))
    }
}

/// Of a time's styles.
pub(crate) fn style_name(style: char) -> &'static str {
    match style {
        't' => "chat.timestampDialog.styles.t",
        'T' => "chat.timestampDialog.styles.T",
        'd' => "chat.timestampDialog.styles.d",
        'D' => "chat.timestampDialog.styles.D",
        'F' => "chat.timestampDialog.styles.F",
        'R' => "chat.timestampDialog.styles.R",
        _ => "chat.timestampDialog.styles.f",
    }
}

/// At the end of a row.
pub fn note(words: &str, shade: Hsla) -> Div {
    let words = text(words.to_owned());
    div()
        .ml_auto()
        .pl(px(12.))
        .min_w_0()
        .truncate()
        .text_size(px(12.))
        .text_color(shade)
        .child(words)
}

pub fn title_of(words: AnyElement, cx: &App) -> Div {
    div()
        .px(px(6.))
        .pt(px(2.))
        .pb(px(4.))
        .text_size(px(11.))
        .text_color(colour(cx.colours().fg_muted))
        .child(words)
}

impl Render for Suggestions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(shown) = &self.shown else {
            self.counting = None;
            return Empty.into_any_element();
        };
        let counting = shown.items.iter().find_map(|item| match item {
            Item::Time(at, _) => Some(*at),
            _ => None,
        });
        let colours = cx.colours();
        let at = self.at.min(shown.items.len().saturating_sub(1));
        let hint = (shown.kind == Kind::Time && shown.items.is_empty()).then(|| {
            let hint = div().px(px(6.)).pt(px(3.)).pb(px(4.)).text_size(px(13.));
            hint.text_color(colour(colours.fg_muted)).child(text(cx.t("chat.suggestions.timeHint")))
        });
        let rows = shown.items.iter().enumerate().map(|(index, item)| {
            let row = self.row(index, item, index == at, cx);
            let row = match index {
                _ if index == at => row.named("suggested"),
                0 => row.named("first-suggestion"),
                1 => row.named("second-suggestion"),
                _ => row,
            };
            // The first of those who are called "time".
            let is_person = |item: &Item| matches!(item, Item::Person(_));
            let is_first = shown.kind == Kind::Time
                && is_person(item)
                && index.checked_sub(1).is_none_or(|before| !is_person(&shown.items[before]));
            let who = is_first
                .then(|| title_of(text(cx.t("common.members")).into_any_element(), cx).mt(px(4.)));
            // One child for each, which is what's scrolled to.
            div().children(who).child(row)
        });
        let rows = div()
            .id("suggested")
            .role(Role::ListBox)
            .aria_label(Self::label(shown, cx))
            .child(Self::title(shown, cx))
            .children(hint)
            .children(rows.collect::<Vec<_>>());
        self.counting = when_changed(counting, cx, |_, cx| cx.notify());
        let colours = cx.colours();
        let edge = colour(colours.border_dark);
        if !self.floats {
            let rows = rows.p(px(4.)).border_b_1().border_color(edge);
            return rows.named("suggestions").into_any_element();
        }
        over_box("suggestions", &self.scroll, rows, None, window, cx).into_any_element()
    }
}

/// A list over the composer, as wide as it. `staying`: over its rows, wherever they're scrolled to.
pub fn over_box(
    name: &'static str,
    scroll: &ScrollHandle,
    rows: Stateful<Div>,
    staying: Option<Stateful<Div>>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let page = window.viewport_size().height - px(title_bar::HEIGHT);
    // Without its edges.
    let highest = px(360.).min(page * 0.45) - px(2.);
    let rows = scrolls(name, scroll, Bar::Page, rows.p(px(6.)), window, cx);
    let colours = cx.colours();
    let over = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_full()
        .mb(px(8.))
        .occlude()
        .border_1()
        .border_color(colour(colours.border_dark))
        .rounded(px(RADIUS_LG))
        .bg(colour(colours.bg_elevated))
        .shadow(lifted(colours))
        .text_color(colour(colours.fg))
        .child(rows.max_h(highest).named(name))
        .children(staying);
    deferred(over).with_priority(1)
}
