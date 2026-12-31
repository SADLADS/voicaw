//! What people reacted to a message with (`MessageReactions.jsx`): each emoji once, and how many. Pressing one adds or
//! takes back one's own; who they are is told in a card over it, once the pointer's rested on it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Anchor, AnyElement, Bounds, Context, Div, FontWeight, ImageSource, MouseButton, Pixels, Role,
    SharedString, Task, Toggled, Window, anchored, canvas, deferred, div, point, prelude::*, px,
};
use voicaw_client::chat::{Reacted, reacted};
use voicaw_client::emoji::code_of;
use voicaw_client::formatted::{What, as_emoji};
use voicaw_client::i18n::Piece;

use super::row::MessageRow;
use crate::button::{own_focus, ring};
use crate::known::Known;
use crate::look::Looks;
use crate::message_text::{Act, Pressed, Target};
use crate::named::Named;
use crate::pictures::Emoji;
use crate::ui::{colour, falls, placed, text, tip, with_bold};

/// The card comes and goes only after a while: so that the pointer can go over to it.
const COMES: Duration = Duration::from_millis(250);
const GOES: Duration = Duration::from_millis(150);
/// How many it names.
const NAMED: usize = 3;

/// Who reacted with one of them.
#[derive(Default)]
pub(super) struct Card {
    /// With which, and where that is.
    of: Option<(Arc<str>, Bounds<Pixels>)>,
    /// The pointer's on the card itself.
    is_on_it: bool,
    changes: Option<Task<()>>,
}

/// Somebody, as a list of who reacted names them.
pub(super) fn name_of(person: i64, known: &dyn Known, cx: &gpui::App) -> String {
    let id = person.to_string();
    known.person(&id).unwrap_or_else(|| {
        let name = if known.is_me(&id) { "chat.reactions.you" } else { "chat.reactions.someone" };
        cx.t(name).to_string()
    })
}

/// What a reaction's called: `:pog:`.
pub(super) fn called(reaction: &str) -> String {
    code_of(reaction).map_or_else(|| reaction.to_owned(), |code| format!(":{code}:"))
}

impl MessageRow {
    /// None without any.
    pub(super) fn reactions(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let all = reacted(&self.message().reactions);
        if all.is_empty() {
            return None;
        }
        let shown = self.card.of.as_ref();
        let card = shown.and_then(|(emoji, at)| {
            let of = all.iter().find(|one| one.emoji == *emoji)?;
            Some(self.card(of, *at, cx))
        });
        let chips: Vec<_> = all.iter().map(|one| self.chip(one, window, cx)).collect();
        let add = self.allowed().react.then(|| self.add_chip(window, cx));
        let line = div().flex().flex_wrap().gap(px(4.)).mt(px(4.));
        Some(line.children(chips).children(add).children(card))
    }

    fn chip(
        &self,
        of: &Reacted,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (colours, known) = (cx.colours(), self.known());
        let is_me = |id: &i64| known.is_me(&id.to_string());
        let name = |id: &i64| match is_me(id) {
            true => cx.t("chat.reactions.you").to_string(),
            false => name_of(*id, known, cx),
        };
        let names = of.by.iter().map(name).collect::<Vec<_>>().join(", ");
        let count = of.by.len();
        let label = cx.t_with(
            "chat.reactions.chipLabel",
            &[("emoji", &of.emoji), ("number", &count), ("names", &names)],
        );
        let is_mine = of.by.iter().any(is_me);
        let (edge, behind, words) = if is_mine {
            (colour(colours.accent), colours.accent_soft, colours.accent_text)
        } else {
            (gpui::transparent_black(), colours.bg_elevated, colours.fg_muted)
        };
        let id = SharedString::from(format!("reaction-{}", of.emoji));
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
        // Theirs they can always take back.
        let can_react = self.allowed().react || is_mine && self.allowed().take_back;
        let place = Rc::new(Cell::new(Bounds::default()));
        let press = of.emoji.clone();
        let (emoji, at) = (of.emoji.clone(), place.clone());
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .aria_toggled(if is_mine { Toggled::True } else { Toggled::False })
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap(px(5.))
            .min_h(px(26.))
            .py(px(2.))
            .px(px(8.))
            .border_1()
            .border_color(edge)
            .rounded(px(8.))
            .bg(colour(behind))
            .text_color(colour(words))
            .text_size(px(12.))
            .line_height(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .when(!is_mine, |it| {
                it.hover(|it| {
                    it.border_color(colour(colours.border_light))
                        .bg(colour(colours.bg_elevated_hover))
                        .text_color(colour(colours.fg))
                })
            })
            .on_hover(cx.listener(move |row, is_over: &bool, _, cx| {
                let of = is_over.then(|| (emoji.clone(), at.get()));
                row.over_reaction(of, cx);
            }))
            // Whoever types goes on.
            .on_mouse_down(MouseButton::Left, |_, window: &mut Window, _| window.prevent_default())
            .when(can_react, |it| {
                it.cursor_pointer().on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(Pressed(Target::Do(Act::React(press.clone()))));
                }))
            })
            .child(self.placed(of.emoji.clone(), place, cx))
            .child(picture(&of.emoji, px(18.), known))
            .child(div().min_w(px(7.8)).child(text(count.to_string())))
            .children(ring(&focus, 8., 1., window, cx))
            .named("reaction")
    }

    /// Another one: only seen while the pointer's on the message, or the keyboard here.
    fn add_chip(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let colours = cx.colours();
        let focus = own_focus("another".into(), window, cx).tab_stop(true);
        let is_seen = self.is_pointed() || focus.is_focused(window);
        let place = Rc::new(Cell::new(Bounds::default()));
        let at = placed(&place);
        let words = cx.t("chat.reactions.add");
        div()
            .id("another")
            .role(Role::Button)
            .aria_label(words.clone())
            .tooltip(tip(words))
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .min_h(px(26.))
            .py(px(2.))
            .px(px(8.))
            .border_1()
            .border_color(gpui::transparent_black())
            .rounded(px(8.))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg_muted))
            .text_size(px(16.))
            .line_height(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|it| {
                it.border_color(colour(colours.border_light))
                    .bg(colour(colours.bg_elevated_hover))
                    .text_color(colour(colours.fg))
            })
            .when(!is_seen, |it| it.opacity(0.))
            .cursor_pointer()
            // Whoever types goes on.
            .on_mouse_down(MouseButton::Left, |_, window: &mut Window, _| window.prevent_default())
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(Pressed(Target::Do(Act::AddReaction(place.get()))));
            }))
            .child(at)
            .child("+")
            .children(ring(&focus, 8., 1., window, cx))
            .named("another")
            .into_any_element()
    }

    /// Knows where a chip is. The card goes when that isn't where it was: it'd be beside something else.
    fn placed(
        &self,
        emoji: Arc<str>,
        place: Rc<Cell<Bounds<Pixels>>>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = cx.entity();
        canvas(
            move |bounds, window, cx| {
                place.set(bounds);
                let of = row.read(cx).card.of.as_ref();
                if of.is_some_and(|(shown, at)| *shown == emoji && *at != bounds) {
                    // Nothing asks to be drawn again while it's being drawn.
                    window.defer(cx, move |_, cx| row.update(cx, |row, cx| row.no_card(cx)));
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        // To its outer edges.
        .inset(px(-1.))
    }

    fn no_card(&mut self, cx: &mut Context<Self>) {
        self.card = Card::default();
        cx.notify();
    }

    /// The pointer came onto one, or left it or the card.
    fn over_reaction(&mut self, of: Option<(Arc<str>, Bounds<Pixels>)>, cx: &mut Context<Self>) {
        // From one straight to the next.
        if self.card.of.is_some() && of.is_some() {
            self.card = Card { of, ..Card::default() };
            return cx.notify();
        }
        let timer = cx.background_executor().timer(if of.is_some() { COMES } else { GOES });
        self.card.changes = Some(cx.spawn(async move |row, cx| {
            timer.await;
            let _ = row.update(cx, |row, cx| {
                // It's told of leaving the one and coming onto the other in any order.
                if of.is_some() || !row.card.is_on_it {
                    row.card = Card { of, ..Card::default() };
                    cx.notify();
                }
            });
        }));
    }

    /// ":pog: reacted by Otto, Harry, Isaac and 275 others". Pressed, it's all of them.
    fn card(
        &self,
        of: &Reacted,
        at: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (colours, known) = (cx.colours(), self.known());
        let others = of.by.len().saturating_sub(NAMED);
        let names: Vec<_> = of.by.iter().take(NAMED).map(|id| name_of(*id, known, cx)).collect();
        let emoji = called(&of.emoji);
        let (key, count) = match others {
            0 => ("chat.reactions.card", None),
            _ => ("chat.reactions.cardOthers", Some(others as u64)),
        };
        let mut words = Vec::new();
        for piece in cx.language().pieces(key, count, &[("emoji", &emoji)]) {
            if piece.tag != Some("names") {
                words.push(piece);
                continue;
            }
            for (index, name) in names.iter().enumerate() {
                if index > 0 {
                    let is_last = index + 1 == names.len() && others == 0;
                    let between = if is_last {
                        "chat.reactions.lastSeparator"
                    } else {
                        "chat.reactions.separator"
                    };
                    words.push(Piece { tag: None, text: cx.t(between).to_string() });
                }
                words.push(Piece { tag: Some("names"), text: name.clone() });
            }
        }
        let label: String = words.iter().map(|piece| &*piece.text).collect();
        let words = with_bold(&words, FontWeight::SEMIBOLD, Some(colour(colours.fg)));
        let emoji = of.emoji.clone();
        let card = div()
            .id("reaction-card")
            .role(Role::Button)
            .aria_label(label)
            .occlude()
            .max_w(px(280.))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(8.))
            .bg(colour(colours.popup))
            .shadow(vec![falls(colours.popup_shadow, 8., 16.)])
            .text_color(colour(colours.fg_muted))
            .text_size(px(13.))
            .line_height(px(17.55))
            .font_weight(FontWeight::NORMAL)
            .cursor_pointer()
            .hover(|it| it.text_color(colour(colours.fg)))
            .on_hover(cx.listener(|row, is_over: &bool, _, cx| {
                row.card.is_on_it = *is_over;
                if !is_over {
                    row.over_reaction(None, cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, window: &mut Window, _| window.prevent_default())
            .on_click(cx.listener(move |row, _, _, cx| {
                row.no_card(cx);
                cx.emit(Pressed(Target::Do(Act::Reactions(Some(emoji.clone())))));
            }))
            .child(div().flex_none().child(picture(&of.emoji, px(32.), known)))
            .child(div().min_w_0().child(words))
            .named("reaction-card");
        // Over it, or under it if there's no room.
        let placed = anchored().attach(at, Anchor::TopCenter).anchor(Anchor::BottomCenter);
        let placed = placed.offset(point(px(0.), px(-6.))).snap_to_window_with_margin(px(8.));
        deferred(placed.child(card)).with_priority(1)
    }
}

/// An emoji by itself, one of those there are or one that somebody added.
pub fn picture(one: &str, side: Pixels, known: &dyn Known) -> Div {
    kept_picture(one, side, &|id| known.emoji(id, side))()
}

/// The same, to be drawn again and again. `added`: the picture of one that somebody added, by its id.
pub fn kept_picture(
    one: &str,
    side: Pixels,
    added: &dyn Fn(&str) -> ImageSource,
) -> impl Fn() -> Div + use<> {
    let what = as_emoji(one);
    let added = match &what {
        What::CustomEmoji { id, name } => Some((added(id), name.clone())),
        _ => None,
    };
    let one = one.to_owned();
    move || match (&added, &what) {
        (Some((picture, name)), _) => {
            let (picture, name) = (picture.clone(), name.clone());
            div().child(Emoji { picture, name, side, beside: px(0.) })
        }
        (_, What::Emoji { text: one, .. }) => {
            div().size(side).text_size(side).line_height(side).child(text(one.clone()))
        }
        _ => div().child(text(one.clone())),
    }
}
