//! What two people compare, in person or on a call, to know that the server hasn't given them keys of its own
//! (`SafetyNumberDialog.jsx`).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, FontWeight,
    Pixels, Render, Role, SharedString, Task, WeakEntity, Window, div, prelude::*, px, relative,
};
use voicaw_client::problem::Problem;

use crate::assets::code_font;
use crate::button::{Button, Kind, Size};
use crate::dialog::{Dialog, open};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::spaced::spaced;
use crate::ui::{colour, text, trouble};

const WIDTH: f32 = 420.;
/// Between the digits.
const SPACE: Pixels = px(1.);

/// Told whether it's been compared, once that's another.
type Changed = Rc<dyn Fn(bool, &mut Window, &mut App)>;

struct SafetyNumber {
    person: i64,
    name: SharedString,
    /// None until it's been worked out.
    number: Option<Result<String, SharedString>>,
    is_verified: bool,
    /// Why that couldn't be kept.
    trouble: Option<SharedString>,
    doing: Option<Task<()>>,
    changed: Changed,
    focus: FocusHandle,
}

/// `name`: their username, which is what's theirs alone.
pub fn show_safety_number(
    person: i64,
    name: SharedString,
    is_verified: bool,
    changed: impl Fn(bool, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let title = cx.t_with("chat.safetyNumber.title", &[("name", &name)]);
    let chats = Home::of(cx).and_then(|home| Some(home.read(cx).chats()?.chats.clone()));
    // They've just logged out.
    let Some(chats) = chats else { return };
    let number = cx.new(|cx| {
        let working = cx.spawn(async move |this: WeakEntity<SafetyNumber>, cx| {
            let number = chats.safety_number(person).await;
            // It may have been closed meanwhile.
            let _ = this.update(cx, |this, cx| {
                this.doing = None;
                let why = |trouble| Problem::chat(&trouble, cx.language()).text.into();
                this.number = Some(number.map_err(why));
                cx.notify();
            });
        });
        SafetyNumber {
            person,
            name,
            number: None,
            is_verified,
            trouble: None,
            doing: Some(working),
            changed: Rc::new(changed),
            focus: cx.focus_handle(),
        }
    });
    let dialog = cx.new(|cx| Dialog::new(title, number, cx).width(WIDTH).plain());
    open(dialog, window, cx);
}

impl EventEmitter<DismissEvent> for SafetyNumber {}

impl Focusable for SafetyNumber {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SafetyNumber {
    fn turn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.doing.is_some() {
            return;
        }
        let (person, is_verified) = (self.person, !self.is_verified);
        let keeping = Home::change_chats(
            async move |chats| chats.set_verified(person, is_verified).await,
            |(), _| {},
            cx,
        );
        self.trouble = None;
        self.doing = Some(cx.spawn_in(window, async move |this, cx| {
            let kept = keeping.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.doing = None;
                match kept {
                    Ok(()) => {
                        this.is_verified = is_verified;
                        (this.changed)(is_verified, window, cx);
                    }
                    Err(why) => this.trouble = Some(why),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn number(&self, cx: &App) -> AnyElement {
        let number = match &self.number {
            Some(Err(why)) => return trouble(why.clone(), cx).mb(px(16.)).into_any_element(),
            Some(Ok(number)) => Some(number),
            None => None,
        };
        let said = number.map_or_else(|| cx.t("chat.safetyNumber.calculating"), Into::into);
        // Four beside each other, as they're read out.
        let rows = number.map(|number| {
            let groups: Vec<_> = number.split(' ').collect();
            let group = |at: usize, group: &str| {
                let place = div().child(spaced(group.to_owned(), SPACE));
                place.named_as(|| format!("number {at} {group}"))
            };
            let row = |(row, groups): (usize, &[&str])| {
                let groups = groups.iter().enumerate().map(|(at, it)| group(row * 4 + at, it));
                div().flex().justify_center().gap(px(16.)).children(groups)
            };
            groups.chunks(4).enumerate().map(row).collect::<Vec<_>>()
        });
        let is_there = rows.is_some();
        div()
            .id("safety-number")
            .named_as(move || if is_there { "safety-number" } else { "no-number" }.into())
            .role(Role::Label)
            .aria_label(cx.t("chat.safetyNumber.label"))
            .aria_description(said.clone())
            .my(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .font_family(code_font(cx))
            .text_size(px(18.))
            .map(|it| match rows {
                Some(rows) => it.children(rows),
                None => it.child(div().flex().justify_center().child(spaced(said, SPACE))),
            })
            .into_any_element()
    }
}

impl Render for SafetyNumber {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name: &[(&str, &dyn std::fmt::Display)] = &[("name", &self.name)];
        let title = div()
            .mb(px(8.))
            .text_size(px(20.))
            .line_height(relative(1.2))
            .font_weight(FontWeight::MEDIUM)
            .child(text(cx.t_with("chat.safetyNumber.title", name)));
        let body = div()
            .mb(px(16.))
            .text_size(px(14.))
            .text_color(colour(cx.colours().fg_muted))
            .child(text(cx.t_with("chat.safetyNumber.body", name)));
        let turn = matches!(self.number, Some(Ok(_))).then(|| {
            let (words, kind) = match self.is_verified {
                true => ("chat.safetyNumber.markNotVerified", Kind::Secondary),
                false => ("chat.safetyNumber.markVerified", Kind::Success),
            };
            Button::new("verify", cx.t(words))
                .kind(kind)
                .size(Size::Small)
                .called("verify")
                .on_press(cx.listener(|this, _, window, cx| this.turn(window, cx)))
        });
        let close = Button::new("close", cx.t("common.close"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("close-number")
            .on_press(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        let why = self.trouble.clone().map(|why| trouble(why, cx).mb(px(16.)));
        div()
            .track_focus(&self.focus)
            .p(px(20.))
            .child(title)
            .child(body)
            .child(self.number(cx))
            .children(why)
            .child(div().flex().justify_end().gap(px(8.)).children(turn).child(close))
    }
}
