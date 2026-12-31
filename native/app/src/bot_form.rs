//! A form that a bot shows for something they did (`BotModal.jsx`): what's typed and chosen there is sent to it.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, Role,
    ScrollHandle, SharedString, Stateful, Toggled, Window, div, prelude::*, px, size,
};
use voicaw_client::bots::{self, Answer, Choice, Field, From, Kind, Select};
use voicaw_client::editor;
use voicaw_client::theme::{RADIUS_MD, TEXT_SM};

use crate::avatar::avatar;
use crate::form::{dot, filled, framed_lines, framed_on_dialog, tick};
use crate::form_dialog::{Form, FormDialog, fill_in, small};
use crate::known::Known;
use crate::look::Looks;
use crate::menu::Picked;
use crate::message_box::{BoxEvent, MessageBox};
use crate::messages::offered;
use crate::named::Named;
use crate::scroll::{Bar, scrolls, show_row};
use crate::session::Sessions;
use crate::ui::{colour, text, trouble};

const HIGHEST: f32 = 220.;

enum Filled {
    Text(Entity<MessageBox>),
    Chosen(List),
}

struct List {
    all: Vec<Choice>,
    chosen: Vec<String>,
    /// The one the keyboard's at.
    at: usize,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

struct BotForm {
    of: bots::Form,
    known: Rc<dyn Known>,
    filled: Vec<Filled>,
    /// What's wrong, and with which.
    problem: Option<(usize, SharedString)>,
}

pub fn show(of: bots::Form, known: Rc<dyn Known>, window: &mut Window, cx: &mut App) {
    let title = of.title.clone().into();
    fill_in(title, |window, cx| BotForm::new(of, known, window, cx), window, cx);
}

impl List {
    fn new(of: &Select, cx: &mut App) -> Self {
        let all = if let From::Options(all) = &of.from { all.clone() } else { Vec::new() };
        let (chosen, focus) = (of.first.clone(), cx.focus_handle());
        Self { all, chosen, at: 0, scroll: ScrollHandle::new(), focus }
    }

    fn press(&mut self, of: &Select, at: usize) {
        let Some(one) = self.all.get(at) else { return };
        self.at = at;
        if !of.is_multiple() {
            self.chosen = vec![one.value.clone()];
        } else if let Some(there) = self.chosen.iter().position(|it| *it == one.value) {
            self.chosen.remove(there);
        } else {
            // Too many are only told of when it's sent.
            self.chosen.push(one.value.clone());
        }
    }
}

impl BotForm {
    fn new(
        of: bots::Form,
        known: Rc<dyn Known>,
        window: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> Self {
        let all = of.fields.iter().map(|one| match &one.kind {
            Kind::Text { is_long, first, placeholder, most, .. } => {
                let kind = if *is_long { editor::Field::Lines } else { editor::Field::Line };
                let hint = placeholder.clone().unwrap_or_default();
                let says = [one.label.clone().into(), hint.into()];
                let made = filled(kind, says, first, Some(*most), window, cx);
                made.update(cx, |field, _| field.set_padding(size(px(12.), px(6.))));
                let sends = !is_long;
                cx.subscribe(&made, move |this: &mut FormDialog<Self>, _, event, cx| match event {
                    BoxEvent::Submitted if sends => this.act(cx),
                    _ => cx.notify(),
                })
                .detach();
                Filled::Text(made)
            }
            Kind::Select(select) => Filled::Chosen(List::new(select, cx)),
        });
        let filled = all.collect();
        Self { of, known, filled, problem: None }
    }

    fn answer(&self, at: usize, cx: &App) -> Answer {
        match &self.filled[at] {
            Filled::Text(typed) => Answer::Text(typed.read(cx).editor().text().to_owned()),
            Filled::Chosen(list) => Answer::Chosen(list.chosen.clone()),
        }
    }

    fn press(&mut self, field: usize, at: Option<usize>) {
        let Kind::Select(select) = &self.of.fields[field].kind else { return };
        if let Filled::Chosen(list) = &mut self.filled[field] {
            list.press(select, at.unwrap_or(list.at));
        }
    }

    fn list(
        &self,
        field: usize,
        select: &Select,
        list: &List,
        window: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> Stateful<gpui::Div> {
        let colours = cx.colours();
        let focus = list.focus.clone().tab_stop(true);
        let is_multiple = select.is_multiple();
        let rows = list.all.iter().enumerate().map(|(at, choice)| {
            let is_chosen = list.chosen.contains(&choice.value);
            // Where the keyboard is, only there.
            let here = (at == list.at).then_some(&focus);
            let mark = if is_multiple {
                let elsewhere = cx.focus_handle();
                tick(is_chosen, 13., here.unwrap_or(&elsewhere), window, cx)
            } else {
                dot(is_chosen, 13., here, window, cx).into_any_element()
            };
            let mark = div().flex_none().child(mark).into_any_element();
            offered(choice, is_chosen, Some(mark), &*self.known, cx)
                .id(("option", at))
                .role(Role::ListBoxOption)
                .aria_label(choice.label.clone())
                .aria_toggled(if is_chosen { Toggled::True } else { Toggled::False })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.form.press(field, Some(at));
                    cx.notify();
                }))
                .named_as(|| format!("option {}", choice.label))
        });
        let rows = div()
            .id(("options", field))
            .role(Role::ListBox)
            .aria_label(self.of.fields[field].label.clone())
            .p(px(4.))
            .children(rows.collect::<Vec<_>>());
        let rows = scrolls("bot-options", &list.scroll, Bar::Page, rows, window, cx);
        div()
            .id(("list", field))
            .track_focus(&focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let Filled::Chosen(list) = &mut this.form.filled[field] else { return };
                match event.keystroke.key.as_str() {
                    "down" => list.at = (list.at + 1).min(list.all.len().saturating_sub(1)),
                    "up" => list.at = list.at.saturating_sub(1),
                    "space" | "enter" => this.form.press(field, None),
                    _ => return,
                }
                if let Filled::Chosen(list) = &this.form.filled[field] {
                    show_row(&list.scroll, list.at);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .max_h(px(HIGHEST))
            .flex()
            .flex_col()
            .border_1()
            .border_color(colour(colours.border_light))
            .rounded(px(4.))
            .child(rows)
    }

    fn field(
        &self,
        at: usize,
        of: &Field,
        window: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> AnyElement {
        let colours = cx.colours();
        let problem = self.problem.as_ref().filter(|(of, _)| *of == at).map(|(_, why)| why);
        let star =
            of.is_required.then(|| div().text_color(colour(colours.danger_text)).child("\u{a0}*"));
        let label = div()
            .flex()
            .mb(px(6.))
            .text_size(px(TEXT_SM))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colour(colours.fg_muted))
            .child(text(of.label.clone()))
            .children(star);
        let filled = match (&self.filled[at], &of.kind) {
            (Filled::Text(typed), Kind::Text { is_long, .. }) => {
                let frame = framed_on_dialog(typed, window, cx);
                let danger = colour(colours.danger);
                let frame = frame.when(problem.is_some(), |it| it.border_color(danger));
                let frame = match is_long {
                    true => framed_lines(frame, typed, 4., 38., window, cx),
                    false => frame,
                };
                let frame = frame.rounded(px(RADIUS_MD));
                Some(frame.named_as(|| format!("field {}", of.label)).into_any_element())
            }
            (Filled::Chosen(list), Kind::Select(select)) => {
                Some(self.list(at, select, list, window, cx).into_any_element())
            }
            _ => None,
        };
        div()
            .mt(px(if at == 0 { 0. } else { 4. }))
            .mb(px(if at + 1 == self.of.fields.len() { 14. } else { 0. }))
            .child(label)
            .children(of.description.clone().map(|words| small(words.into(), cx).mb(px(4.))))
            .children(filled)
            .children(problem.map(|why| trouble(why.clone(), cx).mb(px(2.))))
            .into_any_element()
    }
}

impl Form for BotForm {
    fn button(&self, is_busy: bool, cx: &App) -> SharedString {
        cx.t(if is_busy { "components.modal.sending" } else { "components.modal.submit" })
    }

    fn is_ready(&self, _: &App) -> bool {
        true
    }

    fn first(&self, cx: &App) -> Option<FocusHandle> {
        match self.filled.first()? {
            Filled::Text(typed) => Some(typed.focus_handle(cx)),
            Filled::Chosen(list) => Some(list.focus.clone()),
        }
    }

    fn check(&mut self, cx: &App) -> bool {
        let problem = |(at, field): (usize, &Field)| {
            Some((at, field.problem(&self.answer(at, cx), cx.language())?.into()))
        };
        self.problem = self.of.fields.iter().enumerate().find_map(problem);
        self.problem.is_none()
    }

    fn parts(
        &self,
        _: bool,
        window: &mut Window,
        cx: &mut Context<FormDialog<Self>>,
    ) -> Vec<AnyElement> {
        let from = self.of.bot.as_ref().map(|(id, name)| {
            let person = id.to_string();
            let known = &self.known;
            let called = known.username(&person).unwrap_or_else(|| name.clone());
            let muted = colour(cx.colours().fg_muted);
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .mb(px(4.))
                .text_size(px(13.))
                .text_color(muted)
                .child(avatar(*id, called, known.picture(&person), px(20.)))
                .child(text(cx.t_with("components.modal.from", &[("name", name)])))
                .into_any_element()
        });
        let fields = self.of.fields.iter().enumerate();
        let fields: Vec<_> = fields.map(|(at, of)| self.field(at, of, window, cx)).collect();
        from.into_iter().chain(fields).collect()
    }

    fn act(&mut self, cx: &mut App) -> Picked {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else {
            return gpui::Task::ready(Ok(()));
        };
        let ids = self.of.fields.iter().enumerate();
        let answers: HashMap<_, _> =
            ids.map(|(at, field)| (field.id.clone(), self.answer(at, cx))).collect();
        let (id, language) = (self.of.id.clone(), cx.language());
        cx.spawn(async move |_| {
            // A form is never answered with another one.
            let sent = bots::fill_in(&server, &id, &answers).await;
            sent.map(drop).map_err(|why| bots::refused(&why, language).into())
        })
    }
}
