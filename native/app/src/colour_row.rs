//! A row of colours to pick one of, or any other, or none (`.role-colors`): of a role, and of a folder of guilds.

use gpui::{
    Context, Div, Entity, EventEmitter, Render, Role, SharedString, Stateful, Window, div,
    prelude::*, px, rgb,
};
use voicaw_client::permissions::SWATCHES;

use crate::button::{own_focus, ring};
use crate::colour_picker::{Chosen, ColourPicker, written};
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, tip};

/// Today's own, until there's one.
const FIRST_OWN: u32 = 0x99_aa_b5;

/// What the row, none, and any other are called.
#[derive(Clone, Copy)]
pub struct Names {
    pub all: &'static str,
    pub usual: &'static str,
    pub custom: &'static str,
}

/// Another one. None: the usual.
pub struct Picked(pub Option<u32>);

pub struct ColourRow {
    names: Names,
    now: Option<u32>,
    is_disabled: bool,
    /// While any other colour is chosen.
    picker: Option<Entity<ColourPicker>>,
}

impl EventEmitter<Picked> for ColourRow {}

impl ColourRow {
    pub fn new(names: Names, now: Option<u32>, is_disabled: bool) -> Self {
        Self { names, now, is_disabled, picker: None }
    }

    fn choose(&mut self, to: Option<u32>, window: &Window, cx: &mut Context<Self>) {
        self.now = to;
        if let (Some(picker), Some(to)) = (&self.picker, to) {
            picker.update(cx, |picker, cx| picker.show(to, window, cx));
        }
        cx.emit(Picked(to));
        cx.notify();
    }

    fn open_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.picker.take().is_some() {
            return;
        }
        let first = self.now.unwrap_or(FIRST_OWN);
        let label = cx.t(self.names.custom);
        let picker = cx.new(|cx| ColourPicker::new(label, first, window, cx));
        cx.subscribe(&picker, |this, _, Chosen(chosen), cx| {
            this.now = Some(*chosen);
            cx.emit(Picked(this.now));
            cx.notify();
        })
        .detach();
        self.picker = Some(picker);
    }

    /// One of the colours to pick from. `name`: to find it by, and its id.
    fn swatch(
        &self,
        name: SharedString,
        label: SharedString,
        is_chosen: bool,
        press: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let is_disabled = self.is_disabled;
        let focus = own_focus(name.clone().into(), window, cx).tab_stop(!is_disabled);
        let called = name.clone();
        let colours = cx.colours();
        div()
            .id(name)
            .named_as(|| called.to_string())
            .role(Role::RadioButton)
            .aria_label(label.clone())
            .aria_selected(is_chosen)
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .size(px(28.))
            .rounded(px(4.))
            .border_2()
            .border_color(gpui::transparent_black())
            .when(is_chosen, |it| {
                let inner = div().absolute().inset_0().rounded(px(2.)).border_2();
                it.border_color(colour(colours.fg))
                    .child(inner.border_color(colour(colours.bg_elevated)))
            })
            .children(ring(&focus, 4., 2., window, cx))
            .map(|it| match is_disabled {
                true => it.opacity(0.5),
                false => it
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| press(this, window, cx))),
            })
    }
}

impl Render for ColourRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (fg_muted, line) = {
            let colours = cx.colours();
            (colour(colours.fg_muted), colour(colours.border_light))
        };
        let usual = cx.t(self.names.usual);
        let none = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.choose(None, window, cx);
        };
        let usual =
            self.swatch("colour default".into(), usual, self.now.is_none(), none, window, cx);
        let all: Vec<_> = SWATCHES
            .into_iter()
            .map(|one| {
                let code = written(one);
                let name = format!("colour {code}").into();
                let press = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.choose(Some(one), window, cx);
                };
                let is_it = self.now == Some(one);
                self.swatch(name, code.into(), is_it, press, window, cx).bg(rgb(one))
            })
            .collect();
        let is_own = self.now.is_some_and(|own| !SWATCHES.contains(&own));
        let label = cx.t(self.names.custom);
        let own = self.swatch("colour custom".into(), label, is_own, Self::open_picker, window, cx);
        let row = div()
            .id("colours")
            .role(Role::RadioGroup)
            .aria_label(cx.t(self.names.all))
            .max_w(px(360.))
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .child(usual.w(px(62.)).bg(fg_muted))
            .children(all)
            .child(
                own.border_dashed()
                    .border_color(line)
                    .opacity(1.)
                    .child(div().absolute().inset_0().bg(rgb(self.now.unwrap_or(FIRST_OWN)))),
            );
        div().child(row).children(self.picker.clone().map(|it| div().mt(px(12.)).child(it)))
    }
}
