//! A time for a message, that everybody reads in their own time zone (`TimestampDialog.jsx`).

use std::rc::Rc;

use gpui::{
    App, ClipboardItem, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyDownEvent, Render, Role, ScrollHandle, SharedString, Task, Toggled, Window, div,
    prelude::*, px,
};
use voicaw_client::theme::{TEXT_SM, Theme};

use crate::assets::code_font;
use crate::button::{Button, Kind, Size};
use crate::clock::{now, when_changed};
use crate::dialog::{self, Dialog, actions, body};
use crate::form::dot;
use crate::look::Looks;
use crate::named::Named;
use crate::suggestions::style_name;
use crate::ui::{colour, text, under_pointer};
use crate::when::{When, WhenEvent};

const STYLES: [char; 7] = ['t', 'T', 'd', 'D', 'f', 'F', 'R'];
const HOUR: i64 = 3600;

/// What's to be inserted: in seconds, and how it reads.
type Insert = Rc<dyn Fn(i64, char, &mut App)>;

struct TimestampDialog {
    when: Entity<When>,
    style: char,
    insert: Insert,
    scroll: ScrollHandle,
    styles: FocusHandle,
    code: FocusHandle,
    /// Until the relative one reads differently.
    counting: Option<Task<()>>,
}

impl EventEmitter<DismissEvent> for TimestampDialog {}

impl Focusable for TimestampDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.when.focus_handle(cx)
    }
}

pub fn show_timestamp_dialog(
    insert: impl Fn(i64, char, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let inside = cx.new(|cx| {
        // The next full hour.
        let at = (now() + HOUR * 1000 - 1).div_euclid(HOUR * 1000) * HOUR;
        let when = cx.new(|cx| When::new(at, cx));
        cx.subscribe(&when, |this: &mut TimestampDialog, _, event, cx| match event {
            WhenEvent::Changed => cx.notify(),
            WhenEvent::Submitted => this.insert(cx),
        })
        .detach();
        TimestampDialog {
            when,
            style: 'f',
            insert: Rc::new(insert),
            scroll: ScrollHandle::new(),
            styles: cx.focus_handle(),
            code: cx.focus_handle(),
            counting: None,
        }
    });
    let when = inside.read(cx).when.clone();
    let title = cx.t("chat.timestampDialog.title");
    let dialog = cx.new(|cx| {
        Dialog::new(title, inside, cx)
            .unless(move |window, cx| when.update(cx, |when, cx| when.close_calendar(window, cx)))
    });
    dialog::open(dialog, window, cx);
}

impl TimestampDialog {
    fn insert(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.when.read(cx).at() else { return };
        (self.insert.clone())(at, self.style, cx);
        cx.emit(DismissEvent);
    }

    fn style(&self, at: Option<i64>, style: char, window: &Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let is_chosen = self.style == style;
        let reads: SharedString = match at {
            Some(at) => cx.dates().timestamp(at, Some(style), now()).into(),
            None => "—".into(),
        };
        let name = cx.t(style_name(style));
        let words =
            div().min_w_0().child(div().line_height(px(22.)).child(text(reads.clone()))).child(
                div()
                    .text_size(px(TEXT_SM))
                    .line_height(px(18.))
                    .text_color(colour(colours.fg_muted))
                    .child(text(name.clone())),
            );
        // 52.5 of today's, which would be 52 here.
        let is_even = STYLES.iter().position(|one| *one == style).is_some_and(|at| at % 2 == 0);
        let high = if is_even { 53. } else { 52. };
        let lit = colour(colours.bg_hover);
        let row = div()
            .id(("style", style as usize))
            .role(Role::RadioButton)
            .aria_label(format!("{reads} {name}"))
            .aria_toggled(if is_chosen { Toggled::True } else { Toggled::False })
            .relative()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(high))
            .px(px(8.))
            .rounded(px(6.))
            .text_size(px(15.))
            .cursor_pointer()
            .hover(|it| it.bg(lit))
            .when(is_chosen, |it| it.bg(lit))
            .child(under_pointer())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.style = style;
                window.focus(&this.styles, cx);
                cx.notify();
            }))
            .child(dot(is_chosen, 13., is_chosen.then_some(&self.styles), window, cx))
            .child(words);
        div().child(row)
    }

    /// From one to another: all of them are one stop for Tab.
    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let by = match event.keystroke.key.as_str() {
            "down" | "right" => 1,
            "up" | "left" => STYLES.len() - 1,
            "enter" => {
                cx.stop_propagation();
                return self.insert(cx);
            }
            _ => return,
        };
        let at = STYLES.iter().position(|one| *one == self.style).unwrap_or(0);
        self.style = STYLES[(at + by) % STYLES.len()];
        cx.stop_propagation();
        cx.notify();
    }

    /// As it's written. A press selects all of it, to be copied.
    fn code(&self, at: i64, window: &Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let code: SharedString = format!("<t:{at}:{}>", self.style).into();
        // Bootstrap's.
        let is_light = matches!(cx.theme(), Theme::Light | Theme::Slack);
        let pink = if is_light { 0xd6_3384 } else { 0xe6_85b5 };
        let copied = code.to_string();
        let is_selected = self.code.is_focused(window);
        let focus = self.code.clone();
        let shown = div()
            .id("code")
            .track_focus(&self.code)
            .cursor_text()
            .text_color(gpui::rgb(pink))
            .font_family(code_font(cx))
            .text_size(px(13. * 0.875))
            .when(is_selected, |it| it.bg(colour(colours.accent).opacity(0.4)))
            .on_click(move |_, window, cx| window.focus(&focus, cx))
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.key == "c" && key.modifiers.secondary(cx) {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                    cx.stop_propagation();
                }
            })
            .child(code);
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .my(px(4.))
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(colour(colours.fg_muted))
            .child(text(cx.t("chat.timestampDialog.code")))
            .child(shown.named("code"))
    }
}

impl Render for TimestampDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let at = self.when.read(cx).at();
        self.counting = when_changed(at, cx, |_, cx| cx.notify());
        let muted = colour(cx.colours().fg_muted);
        let intro = div()
            .my(px(4.))
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(muted)
            .child(text(cx.t("chat.timestampDialog.intro")));
        let label = cx.t("chat.timestampDialog.format");
        let legend = div()
            .mb(px(4.))
            .text_size(px(15.))
            .line_height(px(22.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(text(label.clone()));
        let rows: Vec<_> = STYLES
            .iter()
            .map(|style| {
                let row = self.style(at, *style, window, cx);
                if self.style == *style {
                    row.named("style").into_any_element()
                } else {
                    row.into_any_element()
                }
            })
            .collect();
        let rows = div()
            .id("styles")
            .role(Role::RadioGroup)
            .aria_label(label)
            .track_focus(&self.styles.clone().tab_stop(true))
            .on_key_down(cx.listener(Self::key))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(rows);
        let styles = div().mt(px(12.)).mb(px(8.)).child(legend).child(rows.named("styles"));
        let code = at.map(|at| self.code(at, window, cx));
        let form = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .mb(px(12.))
            .child(intro)
            .child(self.when.clone())
            .child(styles)
            .children(code);
        let cancel = Button::new("cancel", cx.t("common.cancel"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("cancel")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        let insert = Button::new("insert", cx.t("chat.timestampDialog.insert"))
            .size(Size::Small)
            .called("insert")
            .disabled(at.is_none())
            .on_press(cx.listener(|this, _, _, cx| this.insert(cx)));
        div()
            .min_h_0()
            .flex()
            .flex_col()
            .child(body(&self.scroll, [form.into_any_element()], window, cx))
            .child(actions(cx).child(cancel).child(insert))
    }
}
