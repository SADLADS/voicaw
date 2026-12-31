//! What somebody is in a guild, on their card (`MemberCard.jsx`, `MemberLevel.jsx`): since when, their level and their roles,
//! which can be changed there.

use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, Focusable, Role as Is, ScrollHandle,
    SharedString, Stateful, Task, Window, div, prelude::*, px, relative,
};
use voicaw_client::dates::Moment;
use voicaw_client::editor::Field;
use voicaw_client::guilds::{Change, Earned, Levels, Roles, ask_earned, change_earned, set_roles};
use voicaw_client::permissions::Role;
use voicaw_client::problem::Problem;
use voicaw_client::server::Failure;
use voicaw_client::theme::{Colour, TEXT_MD, TEXT_SM};

use super::{Card, HINT, Who, hint, label};
use crate::assets::icon;
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::choices::Select;
use crate::form::{framed, small_field};
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{colour, text, trouble};

/// Before any more roles are scrolled to.
const HIGHEST: f32 = 180.;

#[derive(Default)]
pub struct Member {
    /// As the server says it, which knows more than the list does. And what that had when it was asked.
    earned: Option<Earned>,
    had: Option<u64>,
    asking: Option<Task<()>>,
    adding: Option<Adding>,
    changing: Option<Changing>,
    /// Of what they earned, and of the roles and the bots' commands.
    not_earned: Option<SharedString>,
    pub(super) not_changed: Option<SharedString>,
}

/// A role being looked for.
struct Adding {
    search: Entity<MessageBox>,
    scroll: ScrollHandle,
}

/// What they earned being changed.
struct Changing {
    adds: bool,
    in_xp: bool,
    amount: Entity<MessageBox>,
    how: FocusHandle,
    what: FocusHandle,
    is_busy: bool,
}

impl Changing {
    /// None if it isn't one that can be asked for.
    fn change(&self, shows_xp: bool, cx: &App) -> Option<Change> {
        /// The largest that JavaScript knows for certain.
        const MOST: i64 = (1 << 53) - 1;
        let amount: i64 = self.amount.read(cx).editor().text().trim().parse().ok()?;
        let is_one = amount.abs() <= MOST && (self.adds || amount >= 0);
        let in_levels = !(shows_xp && self.in_xp);
        is_one.then_some(Change { adds: self.adds, in_levels, amount })
    }
}

fn dot(role: &Role, cx: &App) -> Div {
    let shade = role.color.map_or(cx.colours().fg_muted, Colour::solid);
    div().flex_none().size(px(12.)).rounded_full().bg(colour(shade))
}

fn or_usual(own: &str, usual: &'static str, cx: &App) -> SharedString {
    if own.is_empty() { cx.t(usual) } else { own.to_owned().into() }
}

impl Card {
    /// Again whenever the list has something else for them.
    pub(super) fn ask_earned(&mut self, cx: &mut Context<Self>) {
        let Who::Person { id, guild: Some(guild) } = self.who else { return };
        let now = {
            let guilds = self.home.read(cx).guilds();
            let is_on = guilds.layout(guild).is_some_and(|it| it.levels.enabled);
            guilds.member(guild, id).filter(|_| is_on).map(|member| member.xp)
        };
        if now.is_none() || now == self.member.had {
            return;
        }
        self.member.had = now;
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        self.member.asking = Some(cx.spawn(async move |this, cx| {
            // What the list has will do otherwise.
            let Ok(earned) = ask_earned(&server, guild, id).await else { return };
            let _ = this.update(cx, |this, cx| {
                this.member.earned = Some(earned);
                cx.notify();
            });
        }));
    }

    /// Says whether a role was being looked for.
    pub(super) fn stop_adding(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.member.adding.take().is_some()
    }

    fn add(&mut self, of: (i64, i64), window: &mut Window, cx: &mut Context<Self>) {
        if self.stop_adding(cx) {
            return;
        }
        let words = cx.t("guilds.memberList.searchRoles");
        let search = small_field(Field::Line, words.clone(), words, None, window, cx);
        cx.subscribe_in(&search, window, move |this, _, event, window, cx| match event {
            BoxEvent::Submitted => {
                if let Some(role) = this.found(of, cx).first().map(|role| role.id) {
                    this.give(of, role, window, cx);
                }
            }
            _ => cx.notify(),
        })
        .detach();
        window.focus(&search.focus_handle(cx), cx);
        self.member.adding = Some(Adding { search, scroll: ScrollHandle::new() });
    }

    /// Those that can be given and have what's typed in their names.
    fn found(&self, (guild, person): (i64, i64), cx: &App) -> Vec<Role> {
        let Some(adding) = &self.member.adding else { return Vec::new() };
        let wanted = adding.search.read(cx).editor().text().trim().to_lowercase();
        let mut all = self.home.read(cx).guilds().roles_on_card(guild, person).to_give;
        all.retain(|role| role.name.to_lowercase().contains(&wanted));
        all
    }

    fn give(&mut self, of: (i64, i64), role: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_adding(cx);
        window.focus(&self.focus, cx);
        self.set_roles(of, |roles| roles.push(role), cx);
    }

    fn set_roles(
        &mut self,
        (guild, person): (i64, i64),
        change: impl FnOnce(&mut Vec<i64>),
        cx: &mut Context<Self>,
    ) {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        let mut roles = {
            let guilds = self.home.read(cx).guilds();
            guilds.member(guild, person).map(|it| it.role_ids.clone()).unwrap_or_default()
        };
        change(&mut roles);
        self.member.not_changed = None;
        cx.spawn(async move |this, cx| {
            // The server tells everybody who's in the guild.
            let Err(failure) = set_roles(&server, guild, person, &roles).await else { return };
            let _ = this.update(cx, |this, cx| {
                this.member.not_changed = Some(Self::why(&failure, cx));
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn why(failure: &Failure, cx: &App) -> SharedString {
        Problem::server(failure, cx.language()).text.into()
    }

    fn change(&mut self, of: (i64, i64), window: &mut Window, cx: &mut Context<Self>) {
        let words = cx.t("levels.card.amount");
        let amount = small_field(Field::Line, words, "", None, window, cx);
        cx.subscribe_in(&amount, window, move |this, _, event, window, cx| match event {
            BoxEvent::Submitted => this.save(of, window, cx),
            _ => cx.notify(),
        })
        .detach();
        window.focus(&amount.focus_handle(cx), cx);
        let (how, what) = (cx.focus_handle(), cx.focus_handle());
        self.member.changing =
            Some(Changing { adds: false, in_xp: false, amount, how, what, is_busy: false });
        cx.notify();
    }

    fn save(&mut self, (guild, person): (i64, i64), window: &mut Window, cx: &mut Context<Self>) {
        let shows_xp =
            self.home.read(cx).guilds().layout(guild).is_some_and(|it| it.levels.shows_xp());
        let Some(changing) = self.member.changing.as_mut().filter(|it| !it.is_busy) else { return };
        let Some(change) = changing.change(shows_xp, cx) else { return };
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        changing.is_busy = true;
        self.member.not_earned = None;
        cx.spawn_in(window, async move |this, cx| {
            let done = change_earned(&server, guild, person, change).await;
            let _ = this.update_in(cx, |this, window, cx| {
                match done {
                    Ok(()) => {
                        this.member.changing = None;
                        window.focus(&this.focus, cx);
                    }
                    Err(failure) => {
                        this.member.not_earned = Some(Self::why(&failure, cx));
                        if let Some(changing) = &mut this.member.changing {
                            changing.is_busy = false;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Under who they are. Nothing if they aren't in it any more.
    pub(super) fn member(
        &self,
        of: (i64, i64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (guild, person) = of;
        let (joined, xp, levels, may_change, roles) = {
            let guilds = self.home.read(cx).guilds();
            let (Some(member), Some(layout)) = (guilds.member(guild, person), guilds.layout(guild))
            else {
                return Vec::new();
            };
            let levels = Some(layout.levels.clone()).filter(|levels| levels.enabled);
            let roles = guilds.roles_on_card(guild, person);
            (member.joined_at, member.xp, levels, guilds.may_change_levels(guild), roles)
        };
        let since = joined.map(|at| {
            let date = cx.dates().date(Moment::here(at * 1000));
            hint(cx.t_with("guilds.memberList.memberSince", &[("date", &date)]), cx)
        });
        let levels = levels.map(|levels| self.level(of, xp, &levels, may_change, window, cx));
        let has_roles = !roles.has.is_empty() || roles.may_change;
        let roles = has_roles.then(|| self.roles(of, &roles, window, cx));
        let apps = self.apps(person, cx);
        let trouble = self.member.not_changed.clone().map(|why| trouble(why, cx).mt(px(8.)));
        let all =
            [since, levels, roles, apps].into_iter().flatten().map(IntoElement::into_any_element);
        all.chain(trouble.map(IntoElement::into_any_element)).collect()
    }

    fn level(
        &self,
        of: (i64, i64),
        listed: u64,
        levels: &Levels,
        may_change: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let earned = self.member.earned;
        let xp = earned.map_or(listed, |earned| earned.xp);
        let (level, into, needed) =
            (levels.level_of(xp), levels.into_level(xp), levels.xp_per_level);
        let muted = colour(cx.colours().fg_muted);
        let count = |count: u64, cx: &App| cx.dates().grouped(count);
        let called = or_usual(&levels.level_name, "levels.defaults.level", cx);
        let counted = or_usual(&levels.xp_name, "levels.defaults.xp", cx);
        let title =
            cx.t_with("levels.card.level", &[("name", &called), ("level", &count(level, cx))]);
        let rank = earned.and_then(|earned| earned.rank).map(|rank| {
            let rank = cx.t_with("levels.card.rank", &[("rank", &count(rank, cx))]);
            div()
                .text_size(px(TEXT_SM))
                .line_height(relative(1.5))
                .text_color(muted)
                .child(text(rank))
        });
        let change = (may_change && self.member.changing.is_none()).then(|| {
            let change = Button::new("change-level", cx.t("levels.card.change"))
                .kind(Kind::UnderlinedLink)
                .size(Size::Bare)
                .called("change-level")
                .on_press(cx.listener(move |this, _, window, cx| this.change(of, window, cx)));
            div().flex_1().flex().justify_end().py(px(1.)).text_size(px(TEXT_MD)).child(change)
        });
        let top = div()
            .flex()
            .items_baseline()
            .gap(px(8.))
            .child(label(title, cx))
            .children(rank)
            .children(change);
        let progress = levels.shows_xp().then(|| {
            let said = [
                ("into", &count(into, cx) as &dyn std::fmt::Display),
                ("needed", &count(needed, cx)),
                ("xp", &counted),
            ];
            let words = hint(cx.t_with("levels.card.progress", &said), cx);
            let full = div()
                .h_full()
                .w(relative(into as f32 / needed as f32))
                .rounded(px(3.))
                .bg(colour(cx.colours().accent));
            let bar = div()
                .id("level-progress")
                .role(Is::ProgressIndicator)
                .aria_numeric_value(into as f64)
                .aria_min_numeric_value(0.)
                .aria_max_numeric_value(needed as f64)
                .h(px(6.))
                .mt(px(4.))
                .mb(px(2.))
                .rounded(px(3.))
                .overflow_hidden()
                .bg(colour(cx.colours().bg_hover))
                .child(full);
            div().child(bar).child(words)
        });
        let form = self.member.changing.as_ref().map(|changing| {
            let names = [called, counted];
            self.level_form(of, changing, names, levels.shows_xp(), window, cx)
        });
        let trouble = self.member.not_earned.clone().map(|why| trouble(why, cx).mt(px(8.)));
        div().mt(px(8.)).child(top).children(progress).children(form).children(trouble)
    }

    fn level_form(
        &self,
        of: (i64, i64),
        changing: &Changing,
        names: [SharedString; 2],
        shows_xp: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let picks = |set: fn(&mut Changing, bool), cx: &mut Context<Self>| {
            let this = cx.weak_entity();
            move |at: usize, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    if let Some(changing) = &mut this.member.changing {
                        set(changing, at == 1);
                    }
                    cx.notify();
                });
            }
        };
        let field = |it: AnyElement| div().flex_1().flex_basis(px(70.)).min_w(px(70.)).child(it);
        let how = Select::new(
            "how",
            cx.t("levels.card.change"),
            vec![cx.t("levels.card.set"), cx.t("levels.card.add")],
            usize::from(changing.adds),
            &changing.how,
            picks(|it, adds| it.adds = adds, cx),
        );
        let what = shows_xp.then(|| {
            Select::new(
                "what",
                cx.t("levels.card.amount"),
                names.into(),
                usize::from(changing.in_xp),
                &changing.what,
                picks(|it, in_xp| it.in_xp = in_xp, cx),
            )
        });
        let amount = framed(&changing.amount, window, cx).named("amount");
        let can = changing.change(shows_xp, cx).is_some() && !changing.is_busy;
        let save = Button::new("save-level", cx.t("common.save"))
            .size(Size::Small)
            .disabled(!can)
            .called("save-level")
            .on_press(cx.listener(move |this, _, window, cx| this.save(of, window, cx)));
        let cancel = Button::new("cancel-level", cx.t("levels.card.cancel"))
            .kind(Kind::Secondary)
            .size(Size::Small)
            .on_press(cx.listener(|this, _, window, cx| {
                (this.member.changing, this.member.not_earned) = (None, None);
                window.focus(&this.focus, cx);
                cx.notify();
            }));
        div()
            .mt(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(field(how.small().into_any_element()))
            .child(field(amount.into_any_element()))
            .children(what.map(|what| field(what.small().into_any_element())))
            .child(save)
            .child(cancel)
    }

    fn roles(
        &self,
        of: (i64, i64),
        roles: &Roles,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let has_any = !roles.has.is_empty();
        let title = if has_any { "guilds.memberList.roles" } else { "guilds.memberList.noRoles" };
        let has: Vec<_> = roles
            .has
            .iter()
            .map(|(role, is_ours)| {
                let remove = is_ours.then(|| self.remove_button(of, role, window, cx));
                Self::chip(cx)
                    .id(("role", role.id as u64))
                    .role(Is::ListItem)
                    .px(px(8.))
                    .child(dot(role, cx))
                    .child(div().min_w_0().truncate().child(text(role.name.clone())))
                    .children(remove)
            })
            .collect();
        let add = (roles.may_change && !roles.to_give.is_empty()).then(|| {
            let focus = own_focus("add-role".into(), window, cx).tab_stop(true);
            let (muted, front) = (colour(cx.colours().fg_muted), colour(cx.colours().fg));
            let sign = crate::ui::icon(icon::PLUS).size(px(12. * icon::wide(icon::PLUS)));
            Self::chip(cx)
                .id("add-role")
                .named("add-role")
                .group("add-role")
                .role(Is::Button)
                .aria_label(cx.t("guilds.memberList.addRole"))
                .aria_expanded(self.member.adding.is_some())
                .track_focus(&focus)
                .w(px(24.))
                .justify_center()
                .cursor_pointer()
                .child(
                    sign.text_color(muted).group_hover("add-role", move |it| it.text_color(front)),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.add(of, window, cx)))
                .children(ring(&focus, 4., 0., window, cx))
        });
        let chips = div()
            .id("roles")
            .role(Is::List)
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .children(has)
            .children(add);
        let picker = self.member.adding.as_ref().map(|it| self.picker(of, it, window, cx));
        div().mt(px(10.)).child(label(cx.t(title), cx)).child(chips).children(picker)
    }

    fn chip(cx: &App) -> Div {
        div()
            .relative()
            .max_w_full()
            .h(px(24.))
            .flex()
            .items_center()
            .gap(px(5.))
            .rounded(px(4.))
            .bg(colour(cx.colours().bg_subtle))
            .text_size(px(TEXT_SM))
    }

    fn remove_button(
        &self,
        of: (i64, i64),
        role: &Role,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id: SharedString = format!("remove role {}", role.id).into();
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
        let colours = cx.colours();
        let (muted, under) = (colour(colours.fg_muted), colour(colours.danger_text));
        let sign = crate::ui::icon(icon::XMARK).size(px(LITTLE * icon::wide(icon::XMARK)));
        let taken = role.id;
        div()
            .id(id.clone())
            .named_as(|| format!("remove {}", role.name))
            .group(id.clone())
            .role(Is::Button)
            .aria_label(cx.t_with("guilds.memberList.removeRole", &[("name", &role.name)]))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .w(px(LITTLE * 1.25))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(sign.text_color(muted).group_hover(id, move |it| it.text_color(under)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_roles(of, |roles| roles.retain(|role| *role != taken), cx);
            }))
            .children(ring(&focus, 2., 0., window, cx))
    }

    fn picker(
        &self,
        of: (i64, i64),
        adding: &Adding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let found = self.found(of, cx);
        let empty =
            found.is_empty().then(|| hint(cx.t("guilds.memberList.noRolesMatch"), cx).mx(px(8.)));
        let under = colour(cx.colours().bg_hover);
        let rows: Vec<_> = found
            .iter()
            .map(|role| {
                let id: SharedString = format!("give role {}", role.id).into();
                let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
                let given = role.id;
                div()
                    .id(id)
                    .named_as(|| format!("give {}", role.name))
                    .role(Is::Button)
                    .aria_label(role.name.clone())
                    .track_focus(&focus)
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(4.))
                    .text_size(px(TEXT_MD))
                    .line_height(relative(1.5))
                    .cursor_pointer()
                    .hover(move |it| it.bg(under))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.give(of, given, window, cx)),
                    )
                    .child(dot(role, cx))
                    .child(div().min_w_0().child(text(role.name.clone())))
                    .children(ring(&focus, 4., 0., window, cx))
            })
            .collect();
        let rows = div()
            .id("roles-to-add")
            .role(Is::List)
            .aria_label(cx.t("guilds.memberList.rolesToAdd"))
            .max_h(px(HIGHEST))
            .children(rows);
        let rows = scrolls("roles-to-give", &adding.scroll, Bar::Page, rows, window, cx);
        div()
            .mt(px(6.))
            .p(px(4.))
            .rounded(px(6.))
            .bg(colour(cx.colours().bg_base))
            .child(framed(&adding.search, window, cx).mb(px(4.)).named("search-roles"))
            .child(rows)
            .children(empty)
    }
}

const LITTLE: f32 = HINT - 2.;
