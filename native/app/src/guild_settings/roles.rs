//! The guild's roles, the highest first, and what there is to change about the one that's picked (`RolesSettings.jsx`).
//! Those as high as somebody's own are locked, and nobody can allow what they may not do themselves.

use gpui::{
    App, Context, Div, Entity, FontWeight, Render, Role as Is, SharedString, Stateful, WeakEntity,
    Window, div, prelude::*, px, rgb,
};
use voicaw_client::guilds::{
    LONGEST_ROLE_NAME, RoleDraft, change_role, create_role, delete_role, order_roles, with_role_at,
};
use voicaw_client::permissions::{GROUPS, Permissions, Role};
use voicaw_client::server::{Failure, Server};
use voicaw_client::theme::TEXT_SM;

use super::{about, ask, heading};
use crate::assets::icon;
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::choices::Toggle;
use crate::colour_row::{ColourRow, Names, Picked};
use crate::form::framed_on_dialog;
use crate::form_dialog::hint;
use crate::guild_dialogs::field;
use crate::home::Home;
use crate::look::Looks;
use crate::message_box::MessageBox;
use crate::named::Named;
use crate::ui::{colour, icon, text, tip, trouble};

/// How wide the list is, and how far from what's beside it.
const LIST: f32 = 210.;
const GAP: f32 = 16.;
/// Of the buttons' bar.
pub const BAR: f32 = 55.;
/// In a narrower window the list is over the rest: the page has less than 520 px then.
const NARROW: f32 = 802.;

const COLOURS: Names = Names {
    all: "guildAdmin.roles.colour",
    usual: "guildAdmin.roles.defaultColour",
    custom: "guildAdmin.roles.customColour",
};

pub(super) struct Roles {
    guild: i64,
    /// None: the last one, everybody's.
    picked: Option<i64>,
    /// The one that's picked, as the server has it.
    kept: Option<Role>,
    draft: Option<RoleDraft>,
    name: Entity<MessageBox>,
    colours: Entity<ColourRow>,
    trouble: Option<SharedString>,
    is_saving: bool,
    /// The one that's dragged.
    dragged: Option<i64>,
}

/// A role on its way to another place.
#[derive(Clone)]
struct Carried(Role);

/// What's seen of it at the pointer.
struct Ghost(Role);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let behind = colour(cx.colours().bg_elevated_hover);
        let line = words(&self.0, true, false, cx);
        div().w(px(LIST)).rounded(px(4.)).bg(behind).opacity(0.7).child(line)
    }
}

/// What's in a line of the list.
fn words(role: &Role, is_movable: bool, is_locked: bool, cx: &App) -> Div {
    let colours = cx.colours();
    let muted = colour(colours.fg_muted);
    let shade = role.color.map_or(muted, |own| rgb(own).into());
    let small = |sign| icon(sign).flex_none().size(px(11.)).text_color(muted);
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .py(px(6.))
        .px(px(8.))
        .text_color(colour(colours.fg))
        .child(
            div()
                .flex_none()
                .w(px(10.))
                .flex()
                .justify_center()
                .children(is_movable.then(|| small(icon::GRIP_VERTICAL))),
        )
        .child(div().flex_none().size(px(12.)).rounded_full().bg(shade))
        .child(div().flex_1().min_w_0().truncate().child(text(role.name.clone())))
        .children(is_locked.then(|| small(icon::LOCK)))
}

/// `.vc-label`.
fn label(words: SharedString, cx: &App) -> Div {
    div()
        .mt(px(14.))
        .mb(px(6.))
        .text_size(px(TEXT_SM))
        .line_height(px(18.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colour(cx.colours().fg_muted))
        .child(text(words))
}

impl Roles {
    pub fn new(guild: i64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        if let Some(home) = Home::of(cx) {
            cx.observe_in(&home, window, |this: &mut Self, _, window, cx| {
                this.check(window, cx);
                cx.notify();
            })
            .detach();
        }
        let (name, colours) = Self::fields(None, true, window, cx);
        let mut this = Self {
            guild,
            picked: None,
            kept: None,
            draft: None,
            name,
            colours,
            trouble: None,
            is_saving: false,
            dragged: None,
        };
        let (roles, mine) = this.roles(cx);
        this.picked =
            roles.iter().find(|role| !role.is_everyone && role.position < mine).map(|role| role.id);
        this.check(window, cx);
        this
    }

    /// The highest first, and how high somebody's own is.
    fn roles(&self, cx: &App) -> (Vec<Role>, i64) {
        let Some(home) = Home::of(cx) else { return Default::default() };
        let guilds = home.read(cx).guilds();
        let roles = guilds.layout(self.guild).map(|layout| layout.roles.clone());
        (roles.unwrap_or_default(), guilds.my_rank(self.guild))
    }

    fn fields(
        role: Option<&Role>,
        is_locked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<MessageBox>, Entity<ColourRow>) {
        let name = field(Some(LONGEST_ROLE_NAME), cx.t("guildAdmin.roles.name"), "", window, cx);
        let called = role.map(|role| role.name.clone()).unwrap_or_default();
        name.update(cx, |name, cx| {
            name.edit(window, cx, |editor| match is_locked {
                true => editor.fix(&called),
                false => editor.type_text(&called),
            });
        });
        cx.observe(&name, |this, name, cx| {
            let typed = name.read(cx).editor().text().to_owned();
            if let Some(draft) = &mut this.draft
                && draft.name != typed
            {
                draft.name = typed;
            }
            cx.notify();
        })
        .detach();
        let color = role.and_then(|role| role.color);
        let colours = cx.new(|_| ColourRow::new(COLOURS, color, is_locked));
        cx.subscribe(&colours, |this, _, Picked(color), cx| {
            if let Some(draft) = &mut this.draft {
                draft.color = *color;
                cx.notify();
            }
        })
        .detach();
        (name, colours)
    }

    /// Starts again from what the server has, if that's another one or has changed.
    fn check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (roles, mine) = self.roles(cx);
        let now = roles.iter().find(|role| Some(role.id) == self.picked).or(roles.last()).cloned();
        // How high it is isn't changed here, but it may be locked by it.
        let same = |before: &Role, now: &Role| {
            before.id == now.id
                && RoleDraft::of(before) == RoleDraft::of(now)
                && (before.position < mine) == (now.position < mine)
        };
        match (&self.kept, &now) {
            (Some(before), Some(now)) if same(before, now) => self.kept = Some(now.clone()),
            _ => {
                self.kept = now;
                self.start_again(window, cx);
            }
        }
    }

    fn start_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (_, mine) = self.roles(cx);
        self.draft = self.kept.as_ref().map(RoleDraft::of);
        self.trouble = None;
        let is_locked = self.kept.as_ref().is_none_or(|role| role.position >= mine);
        (self.name, self.colours) = Self::fields(self.kept.as_ref(), is_locked, window, cx);
        cx.notify();
    }

    fn pick(&mut self, role: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        self.picked = role;
        self.check(window, cx);
        cx.notify();
    }

    /// One thing at a time.
    fn run<T: 'static, F: Future<Output = Result<T, Failure>> + 'static>(
        &mut self,
        how: impl FnOnce(Server) -> F,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        (self.trouble, self.is_saving) = (None, true);
        let window = window.window_handle();
        let take = move |this: &mut Self, answer, cx: &mut Context<Self>| {
            this.is_saving = false;
            match answer {
                Ok(answer) => {
                    let this = cx.weak_entity();
                    cx.defer(move |cx| {
                        // Fails when the window or the dialog's been closed.
                        let _ = window.update(cx, |_, window, cx| {
                            this.update(cx, |this, cx| then(this, answer, window, cx))
                        });
                    });
                }
                Err(why) => this.trouble = Some(why),
            }
        };
        ask(how, take, cx);
        cx.notify();
    }

    fn create(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (guild, name) = (self.guild, cx.t("guildAdmin.roles.newRoleName"));
        let create = async move |server| create_role(&server, guild, &name).await;
        let then = |this: &mut Self, made, window: &mut Window, cx: &mut Context<Self>| {
            this.pick(Some(made), window, cx);
        };
        self.run(create, then, window, cx);
    }

    fn delete(&mut self, role: i64, window: &Window, cx: &mut Context<Self>) {
        let guild = self.guild;
        let delete = async move |server| delete_role(&server, guild, role).await;
        let then = |this: &mut Self, (), window: &mut Window, cx: &mut Context<Self>| {
            this.pick(None, window, cx);
        };
        self.run(delete, then, window, cx);
    }

    fn save(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (Some(role), Some(draft)) = (self.kept.clone(), self.draft.clone()) else { return };
        let guild = self.guild;
        let save = async move |server| change_role(&server, guild, &role, &draft).await;
        self.run(save, |_, (), _, _| {}, window, cx);
    }

    /// Puts it where another one is, or the nearest it can go.
    fn put(&mut self, role: i64, to: usize, window: &Window, cx: &mut Context<Self>) {
        let (roles, _) = self.roles(cx);
        let all: Vec<_> = roles.iter().filter(|it| !it.is_everyone).map(|it| it.id).collect();
        let Some(order) = with_role_at(&all, role, to) else { return };
        let guild = self.guild;
        let put = async move |server| order_roles(&server, guild, &order).await;
        self.run(put, |_, (), _, _| {}, window, cx);
    }

    /// Up or down by one.
    fn arrow(
        &self,
        (name, sign, label): (&'static str, &'static str, SharedString),
        can: bool,
        (role, to): (i64, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let focus = own_focus(name.into(), window, cx).tab_stop(can);
        let colours = cx.colours();
        let (muted, fg) = (colour(colours.fg_muted), colour(colours.fg));
        let sign = icon(sign).size(px(11.)).text_color(muted);
        div()
            .id(name)
            .named(name)
            .group(name)
            .role(Is::Button)
            .aria_label(label)
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .children(ring(&focus, 4., 0., window, cx))
            .map(|it| match can {
                true => it
                    .cursor_pointer()
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.put(role, to, window, cx)),
                    )
                    .child(sign.group_hover(name, move |it| it.text_color(fg))),
                false => it.opacity(0.3).child(sign),
            })
    }

    fn line(
        &self,
        role: &Role,
        // Among those that aren't everybody's.
        (at, all): (usize, &[Role]),
        mine: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = role.id;
        let is_picked = self.kept.as_ref().is_some_and(|kept| kept.id == id);
        let is_locked = role.position >= mine;
        let is_movable = !role.is_everyone && !is_locked;
        let focus = own_focus(("role", id as u64).into(), window, cx).tab_stop(true);
        let under = colour(cx.colours().bg_elevated_hover);
        let inside = words(role, is_movable, is_locked && !role.is_everyone, cx);
        let says = cx.t("guildAdmin.roles.aboveYours");
        let press = div()
            .id(("role", id as u64))
            .role(Is::Button)
            .aria_label(role.name.clone())
            .aria_selected(is_picked)
            .track_focus(&focus)
            .relative()
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .when(is_locked && !role.is_everyone, |it| it.tooltip(tip(says)))
            .on_click(cx.listener(move |this, _, window, cx| this.pick(Some(id), window, cx)))
            .child(inside)
            .children(ring(&focus, 4., 0., window, cx));
        let arrows = (is_movable && is_picked).then(|| {
            let called = [("name", &role.name as &dyn std::fmt::Display)];
            let up = cx.t_with("guildAdmin.roles.moveUp", &called);
            let down = cx.t_with("guildAdmin.roles.moveDown", &called);
            let can_rise = at.checked_sub(1).is_some_and(|over| all[over].position < mine);
            let can_sink = at + 1 < all.len();
            div()
                .flex()
                .child(self.arrow(
                    ("role-up", icon::ARROW_UP, up),
                    can_rise,
                    (id, at.saturating_sub(1)),
                    window,
                    cx,
                ))
                .child(self.arrow(
                    ("role-down", icon::ARROW_DOWN, down),
                    can_sink,
                    (id, at + 1),
                    window,
                    cx,
                ))
        });
        let is_dragged = self.dragged == Some(id) && cx.has_active_drag();
        let this = cx.weak_entity();
        div()
            .id(("role-line", id as u64))
            .named_as(|| format!("role {}", role.name))
            .flex()
            .items_center()
            .rounded(px(4.))
            .when(is_picked, |it| it.bg(under))
            .hover(move |it| it.bg(under))
            .when(is_dragged, |it| it.opacity(0.4))
            .when(is_movable, |it| {
                it.on_drag(Carried(role.clone()), move |Carried(role), _, _, cx| {
                    Self::takes(&this, role.id, cx);
                    cx.new(|_| Ghost(role.clone()))
                })
                .on_drop(cx.listener(
                    move |this, Carried(carried): &Carried, window, cx| {
                        this.dragged = None;
                        if carried.id != id {
                            this.put(carried.id, at, window, cx);
                        }
                        cx.notify();
                    },
                ))
            })
            .child(press)
            .children(arrows)
    }

    fn takes(this: &WeakEntity<Self>, role: i64, cx: &mut App) {
        // Fails when the dialog's been closed.
        let _ = this.update(cx, |this, cx| {
            this.dragged = Some(role);
            cx.notify();
        });
    }

    fn list(&self, roles: &[Role], mine: i64, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let create = Button::new("create-role", cx.t("guildAdmin.roles.create"))
            .size(Size::Small)
            .filling()
            .called("create-role")
            .disabled(self.is_saving)
            .on_press(cx.listener(|this, _, window, cx| this.create(window, cx)));
        let others: Vec<_> = roles.iter().filter(|role| !role.is_everyone).cloned().collect();
        let lines: Vec<_> = roles
            .iter()
            .enumerate()
            .map(|(at, role)| self.line(role, (at, &others), mine, window, cx))
            .collect();
        div().child(create).child(hint(cx.t("guildAdmin.roles.listHint"), cx)).child(
            div()
                .id("roles")
                .role(Is::List)
                .aria_label(cx.t("guildAdmin.guildSettings.tabs.roles"))
                .mt(px(8.))
                .children(lines),
        )
    }

    fn toggle(
        id: impl Into<SharedString>,
        words: [SharedString; 2],
        is_on: bool,
        can: bool,
        change: impl Fn(&mut RoleDraft, bool) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = id.into();
        let focus = own_focus(id.clone().into(), window, cx);
        let this = cx.weak_entity();
        let called = id.to_string();
        let toggle = Toggle::new(id, is_on, words, &focus, move |is_on, _, cx| {
            // Fails when the dialog's been closed.
            let _ = this.update(cx, |this, cx| {
                if let Some(draft) = &mut this.draft {
                    change(draft, is_on);
                    cx.notify();
                }
            });
        });
        div().named_as(|| called).my(px(10.)).child(toggle.large().disabled(!can))
    }

    fn permissions(
        draft: &RoleDraft,
        mine: Permissions,
        can: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let line = colour(cx.colours().border_dark);
        let mut all = Vec::with_capacity(GROUPS.len());
        for (at, (group, those)) in GROUPS.iter().enumerate() {
            let title =
                cx.language().text(&format!("guildAdmin.permissionGroups.{group}"), &[]).into();
            // What's under a label is as far from it as it is from what's over it.
            let title = label(title, cx).mb(px(0.)).line_height(px(14.4));
            let mut part = div().border_t_1().border_color(line).child(title);
            part = match at {
                0 => part.mt(px(12.)).pt(px(4.)),
                _ => part.mt(px(20.)).pt(px(16.)),
            };
            for (place, one) in those.iter().enumerate() {
                let one = *one;
                let Some(name) = one.name() else { continue };
                let words = ["label", "description"]
                    .map(|what| format!("guildAdmin.permissions.{name}.{what}"))
                    .map(|key| cx.language().text(&key, &[]).into());
                let is_on = draft.permissions.has(one);
                // What's allowed already can be taken away by whoever's above it.
                let can = can && (is_on || mine.has(one));
                let change = move |draft: &mut RoleDraft, is_on| {
                    draft.permissions = draft.permissions.with(one, is_on);
                };
                let toggle = Self::toggle(name, words, is_on, can, change, window, cx);
                // Two margins are as large as the larger one.
                let is_last = place + 1 == those.len();
                part = part.child(
                    toggle.mb(px(0.)).when(is_last && at + 1 == GROUPS.len(), |it| it.mb(px(10.))),
                );
            }
            all.push(part);
        }
        all
    }

    fn editor(&self, mine: i64, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let (role, draft) = (self.kept.as_ref()?, self.draft.as_ref()?);
        let can = role.position < mine;
        let allowed = about(self.guild, cx)?.1.my_permissions;
        let title = match role.is_everyone {
            true => cx.t("guildAdmin.roles.everyoneTitle"),
            false => cx.t_with("guildAdmin.roles.editTitle", &[("name", &role.name)]),
        };
        let locked = (!can).then(|| hint(cx.t("guildAdmin.roles.locked"), cx));
        let everyone = role.is_everyone.then(|| hint(cx.t("guildAdmin.roles.everyoneHint"), cx));
        let bot = role.bot_id.map(|bot| {
            let home = Home::of(cx);
            let known = home.map(|home| home.read(cx).directory().name(bot).to_owned());
            let name = known.filter(|name| !name.is_empty()).unwrap_or_else(|| role.name.clone());
            hint(cx.t_with("guildAdmin.roles.botRoleHint", &[("name", &name)]), cx)
        });
        let own = (!role.is_everyone).then(|| {
            let name = framed_on_dialog(&self.name, window, cx).named("role-name");
            let hoist = [cx.t("guildAdmin.roles.hoist"), SharedString::default()];
            let hoist = Self::toggle(
                "hoist",
                hoist,
                draft.hoist,
                can,
                |draft, is_on| draft.hoist = is_on,
                window,
                cx,
            );
            let mentionable =
                [cx.t("guildAdmin.roles.mentionable"), cx.t("guildAdmin.roles.mentionableHint")];
            let mentionable = Self::toggle(
                "mentionable",
                mentionable,
                draft.mentionable,
                can,
                |draft, is_on| draft.mentionable = is_on,
                window,
                cx,
            );
            div()
                .child(label(cx.t("guildAdmin.roles.name"), cx))
                .child(name)
                .child(label(cx.t("guildAdmin.roles.colour"), cx))
                .child(self.colours.clone())
                .child(hoist)
                .child(mentionable.mt(px(0.)))
        });
        let all = Self::permissions(draft, allowed, can, window, cx);
        let why = self.trouble.clone().map(|why| trouble(why, cx).mb(px(16.)));
        Some(
            div()
                .child(heading(title))
                .children(locked)
                .children(everyone)
                .children(bot)
                .children(own)
                .children(all)
                .children(why)
                // The buttons' place.
                .when(can, |it| it.pb(px(BAR))),
        )
    }

    /// The buttons, which stay at the page's end however far it's scrolled. None: it's locked.
    pub fn bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let (_, mine) = self.roles(cx);
        let role = self.kept.as_ref().filter(|role| role.position < mine)?;
        let draft = self.draft.as_ref()?;
        let id = role.id;
        let can = *draft != RoleDraft::of(role) && !self.is_saving;
        let delete = (!role.is_everyone && role.bot_id.is_none()).then(|| {
            Button::new("delete-role", cx.t("guildAdmin.roles.delete"))
                .kind(Kind::DangerLine)
                .size(Size::Small)
                .called("delete-role")
                .disabled(self.is_saving)
                .on_press(cx.listener(move |this, _, window, cx| this.delete(id, window, cx)))
        });
        let reset = Button::new("reset-role", cx.t("common.reset"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .called("reset-role")
            .disabled(!can)
            .on_press(cx.listener(|this, _, window, cx| this.start_again(window, cx)));
        let save = Button::new("save-role", cx.t("common.saveChanges"))
            .size(Size::Small)
            .called("save-role")
            .disabled(!can || draft.name.trim().is_empty())
            .on_press(cx.listener(|this, _, window, cx| this.save(window, cx)));
        let from = if is_narrow(window) { 0. } else { LIST + GAP };
        Some(
            div()
                .ml(px(from))
                .h(px(BAR))
                .flex()
                .items_center()
                .gap(px(8.))
                .bg(colour(cx.colours().bg_elevated))
                .occlude()
                .children(delete)
                .child(div().flex_1())
                .child(reset)
                .child(save),
        )
    }
}

fn is_narrow(window: &Window) -> bool {
    window.viewport_size().width <= px(NARROW)
}

impl Render for Roles {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (roles, mine) = self.roles(cx);
        let list = self.list(&roles, mine, window, cx);
        let editor = self.editor(mine, window, cx).map(|it| it.flex_1().min_w_0());
        let all = div().flex().gap(px(GAP));
        match is_narrow(window) {
            true => all.flex_col().child(list).children(editor),
            false => all.items_start().child(list.flex_none().w(px(LIST))).children(editor),
        }
    }
}
