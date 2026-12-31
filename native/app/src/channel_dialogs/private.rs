//! Who sees a new channel or category (`guild/PrivateChoice.jsx`).

use std::collections::BTreeSet;

use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, Role as Part, SharedString, Window,
    accesskit::Toggled, div, prelude::*, px,
};
use voicaw_client::guilds::roles_below;
use voicaw_client::permissions::Role;
use voicaw_client::theme::Colour;

use super::boxed;
use crate::button::own_focus;
use crate::choices::Toggle;
use crate::form::tick;
use crate::form_dialog::{Form, FormDialog};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::ui::{colour, text};

pub(super) struct Private {
    is_on: bool,
    /// Those they can let in.
    roles: Vec<Role>,
    chosen: BTreeSet<i64>,
    focus: FocusHandle,
}

impl Private {
    pub fn new<F: Form>(guild: i64, cx: &mut Context<FormDialog<F>>) -> Self {
        let roles = Home::of(cx).map(|home| {
            let home = home.read(cx);
            let there = home.guilds();
            let is_owner = there.guild(guild).is_some_and(|it| it.owner == home.directory().me());
            let below = there.layout(guild).map(|layout| {
                roles_below(&layout.roles, &layout.my_role_ids, is_owner).cloned().collect()
            });
            below.unwrap_or_default()
        });
        let roles = roles.unwrap_or_default();
        Self { is_on: false, roles, chosen: BTreeSet::new(), focus: cx.focus_handle() }
    }

    /// The roles that see it. None: everybody does.
    pub fn only(&self) -> Option<Vec<i64>> {
        self.is_on.then(|| self.chosen.iter().copied().collect())
    }

    /// `says`: what it is and what that means. `it`: where the form has this.
    pub fn parts<F: Form>(
        &self,
        says: [SharedString; 2],
        it: fn(&mut F) -> Option<&mut Self>,
        window: &mut Window,
        cx: &mut Context<FormDialog<F>>,
    ) -> Vec<AnyElement> {
        let change = cx.listener(move |this, is_on: &bool, _, cx| {
            if let Some(private) = it(&mut this.form) {
                private.is_on = *is_on;
            }
            cx.notify();
        });
        let change = move |is_on, window: &mut Window, cx: &mut _| change(&is_on, window, cx);
        let toggle = Toggle::new("private", self.is_on, says, &self.focus, change);
        let mut parts = vec![boxed(toggle, cx).named("private").into_any_element()];
        if self.is_on && !self.roles.is_empty() {
            let legend = cx.t("guildAdmin.channelDialog.private.whoCanSee");
            let words = div()
                .mb(px(8.))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colour(cx.colours().fg_muted))
                .child(text(legend.clone()));
            let roles: Vec<_> =
                self.roles.iter().map(|role| self.role(role, it, window, cx)).collect();
            let list = div()
                .id("who-can-see")
                .role(Part::Group)
                .aria_label(legend)
                .ml(px(26.))
                .mb(px(6.))
                .child(words)
                .child(div().flex().flex_col().gap(px(6.)).children(roles));
            parts.push(list.into_any_element());
        }
        parts
    }

    fn role<F: Form>(
        &self,
        role: &Role,
        it: fn(&mut F) -> Option<&mut Self>,
        window: &mut Window,
        cx: &mut Context<FormDialog<F>>,
    ) -> impl IntoElement + use<F> {
        let (id, name) = (role.id, SharedString::from(role.name.clone()));
        let is_on = self.chosen.contains(&id);
        let key = ("role", id.unsigned_abs());
        let focus = own_focus(key.into(), window, cx).tab_stop(true);
        let shade = role.color.map_or(cx.colours().fg_muted, Colour::solid);
        let called = name.clone();
        div()
            .id(key)
            .named_as(|| format!("role {called}"))
            .role(Part::CheckBox)
            .aria_label(name.clone())
            .aria_toggled(if is_on { Toggled::True } else { Toggled::False })
            .track_focus(&focus)
            .flex()
            .items_center()
            .gap(px(10.))
            .text_size(px(15.))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(private) = it(&mut this.form)
                    && !private.chosen.remove(&id)
                {
                    private.chosen.insert(id);
                }
                cx.notify();
            }))
            .child(div().flex_none().child(tick(is_on, 16., &focus, window, cx)))
            .child(div().flex_none().size(px(12.)).rounded_full().bg(colour(shade)))
            .child(div().min_w_0().child(text(name)))
    }
}
