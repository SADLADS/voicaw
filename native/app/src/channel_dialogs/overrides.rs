//! Who may do what in a channel, or in those of a category (`guild/ChannelPermissions.jsx`). What's changed is so at once.

use std::collections::VecDeque;

use gpui::{
    AnyElement, App, Context, Div, FocusHandle, Render, Role as Part, SharedString, Stateful,
    Toggled, Window, div, prelude::*, px,
};
use voicaw_client::guilds::{Overrides, Whose, ask_overrides, set_override, sync_channel};
use voicaw_client::permissions::{ChannelType, Override, Permissions, Role, Says, Target};
use voicaw_client::theme::Colour;

use super::boxed;
use crate::assets::icon;
use crate::button::{Button, Kind, Size, own_focus, ring};
use crate::choices::{Select, Toggle};
use crate::form_dialog::{hint, small};
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::presence::sign_in_line;
use crate::ui::{colour, text, tip, trouble};

/// What's still to be told to the server.
enum Step {
    Set(Override),
    /// It's to be as its category.
    Sync,
}

pub(super) struct Page {
    guild: i64,
    whose: Whose,
    /// As they're shown. None: they haven't come yet.
    shown: Option<Overrides>,
    /// As the server has them.
    saved: Overrides,
    /// The category that it's in, and that one's.
    category: Option<i64>,
    of_category: Option<Overrides>,
    chosen: Option<Target>,
    waiting: VecDeque<Step>,
    is_sending: bool,
    /// How many channels were changed with their category just now.
    followed: u64,
    trouble: Option<SharedString>,
    private: FocusHandle,
    add: FocusHandle,
}

/// What it's drawn from.
struct There {
    roles: Vec<Role>,
    rank: i64,
    /// What whoever's looking may in it, who can give nothing else.
    mine: Permissions,
    kind: ChannelType,
    category: Option<(i64, String)>,
}

impl Page {
    pub fn new(guild: i64, whose: Whose, cx: &mut Context<Self>) -> Self {
        if let Some(home) = Home::of(cx) {
            cx.observe(&home, |this, _, cx| {
                this.ask_of_category(cx);
                cx.notify();
            })
            .detach();
        }
        let mut this = Self {
            guild,
            whose,
            shown: None,
            saved: Overrides::default(),
            category: None,
            of_category: None,
            chosen: None,
            waiting: VecDeque::new(),
            is_sending: false,
            followed: 0,
            trouble: None,
            private: cx.focus_handle(),
            add: cx.focus_handle(),
        };
        let page = cx.weak_entity();
        let asking = Home::ask_there(
            async move |server| ask_overrides(&server, guild, whose).await,
            move |_, all, cx| {
                let _ = page.update(cx, |this, cx| {
                    this.saved = all.clone();
                    this.shown = Some(all);
                    cx.notify();
                });
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            if let Err(why) = asking.await {
                let _ = this.update(cx, |this, cx| {
                    this.trouble = Some(why);
                    cx.notify();
                });
            }
        })
        .detach();
        this.ask_of_category(cx);
        this
    }

    /// If it's in another than before. Without them there's only nothing said about it.
    fn ask_of_category(&mut self, cx: &mut Context<Self>) {
        let now = self.there(cx).and_then(|there| there.category).map(|(id, _)| id);
        if now == self.category {
            return;
        }
        (self.category, self.of_category) = (now, None);
        let (Some(id), guild, page) = (now, self.guild, cx.weak_entity()) else { return };
        let asking = Home::ask_there(
            async move |server| ask_overrides(&server, guild, Whose::Category(id)).await,
            move |_, all, cx| {
                let _ = page.update(cx, |this, cx| {
                    if this.category == Some(id) {
                        this.of_category = Some(all);
                    }
                    cx.notify();
                });
            },
            cx,
        );
        asking.detach();
    }

    fn there(&self, cx: &App) -> Option<There> {
        let home = Home::of(cx)?;
        let there = home.read(cx).guilds();
        let layout = there.layout(self.guild)?;
        let of = |id| layout.categories.iter().find(|it| it.id == id);
        let (mine, kind, category) = match self.whose {
            Whose::Channel(id) => {
                let channel = layout.channel(id)?;
                let category = channel.category_id.and_then(of);
                let category = category.map(|it| (it.id, it.name.clone()));
                (channel.my_permissions, channel.kind, category)
            }
            Whose::Category(id) => (of(id)?.my_permissions, ChannelType::Category, None),
        };
        let rank = there.my_rank(self.guild);
        Some(There { roles: layout.roles.clone(), rank, mine, kind, category })
    }

    /// From what's said now, which may be newer than what's drawn.
    fn say(&mut self, target: Target, of: Permissions, says: Says, cx: &mut Context<Self>) {
        let Some(now) = self.shown.as_ref().map(|shown| shown.of(target)) else { return };
        if now.says(of) != says {
            self.change(Step::Set(now.saying(of, says)), cx);
        }
    }

    fn change(&mut self, step: Step, cx: &mut Context<Self>) {
        let Some(shown) = &mut self.shown else { return };
        match &step {
            Step::Set(one) => shown.put(one.clone()),
            Step::Sync => shown.clone_from(self.of_category.as_ref().unwrap_or(&self.saved)),
        }
        (self.trouble, self.followed) = (None, 0);
        self.waiting.push_back(step);
        if !self.is_sending {
            self.send_next(cx);
        }
        cx.notify();
    }

    /// One after another, as each says all that's said of somebody. The rest is sent too if the dialog's closed meanwhile.
    fn send_next(&mut self, cx: &mut Context<Self>) {
        let Some(step) = self.waiting.pop_front() else {
            self.is_sending = false;
            return;
        };
        self.is_sending = true;
        let (guild, whose, page) = (self.guild, self.whose, cx.entity());
        let after = match &step {
            Step::Set(one) => {
                let mut after = self.saved.clone();
                after.put(one.clone());
                after
            }
            Step::Sync => self.of_category.clone().unwrap_or_default(),
        };
        let ask = async move |server| match (step, whose) {
            (Step::Set(one), _) => set_override(&server, guild, whose, &one).await,
            (Step::Sync, Whose::Channel(id)) => sync_channel(&server, guild, id).await.map(|()| 0),
            (Step::Sync, Whose::Category(_)) => Ok(0),
        };
        let done = page.clone();
        let then = move |_: &mut Home, followed, cx: &mut Context<Home>| {
            done.update(cx, |this, _| (this.saved, this.followed) = (after, followed));
        };
        let asking = Home::ask_there(ask, then, cx);
        cx.spawn(async move |_, cx| {
            let done = asking.await;
            page.update(cx, |this, cx| {
                if let Err(why) = done {
                    // What came after it was on top of it.
                    this.waiting.clear();
                    this.shown = Some(this.saved.clone());
                    this.trouble = Some(why);
                }
                this.send_next(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// `.permissions-sync`.
    fn sync(&self, name: &str, is_synced: bool, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let (behind, front, words) = match is_synced {
            true => (colours.bg_subtle, colours.fg_muted, "sync.synced"),
            false => (colours.warning_soft, colours.fg, "sync.notSynced"),
        };
        let words = said(words, &[("category", &name)], cx);
        let now = (!is_synced).then(|| {
            Button::new("sync-now", cx.t("guildAdmin.channelPermissions.sync.now"))
                .kind(Kind::Secondary)
                .size(Size::Small)
                .called("sync-now")
                .on_press(cx.listener(|this, _, _, cx| this.change(Step::Sync, cx)))
        });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .mb(px(12.))
            .py(px(8.))
            .px(px(12.))
            .rounded(px(6.))
            .bg(colour(behind))
            .text_color(colour(front))
            .child(div().min_w_0().child(text(words)))
            .children(now)
            .named(if is_synced { "synced" } else { "not-synced" })
    }

    /// Whether everybody sees it.
    fn private(&self, everyone: &Override, mine: Permissions, cx: &mut Context<Self>) -> Div {
        const VIEW: Permissions = Permissions::VIEW_CHANNEL;
        let says = match self.whose {
            Whose::Category(_) => [
                "guildAdmin.categoryDialog.private.label",
                "guildAdmin.categoryDialog.private.hint",
            ],
            Whose::Channel(_) => [
                "guildAdmin.channelDialog.private.label",
                "guildAdmin.channelPermissions.privateHint",
            ],
        };
        let target = everyone.target;
        let change = cx.listener(move |this, is_on: &bool, _, cx| {
            let says = if *is_on { Says::Deny } else { Says::Inherit };
            this.say(target, VIEW, says, cx);
        });
        let change = move |is_on, window: &mut Window, cx: &mut App| change(&is_on, window, cx);
        let (is_on, says) = (everyone.says(VIEW) == Says::Deny, says.map(|key| cx.t(key)));
        let toggle = Toggle::new("private", is_on, says, &self.private, change);
        boxed(toggle.disabled(!mine.has(VIEW)), cx).named("private")
    }

    /// Those that something's said of, and a way to add another.
    fn targets(
        &self,
        all: &[(Target, SharedString)],
        chosen: Target,
        there: &There,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let lines = all.iter().map(|(target, name)| {
            let (target, name) = (*target, name.clone());
            let id = SharedString::from(format!("target {name}"));
            let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
            let dot = match target {
                Target::Member(_) => None,
                Target::Role(id) => {
                    let role = there.roles.iter().find(|role| role.id == id);
                    let shade = role.and_then(|role| role.color).filter(|_| all[0].0 != target);
                    let shade = shade.map_or(cx.colours().fg_muted, Colour::solid);
                    Some(div().flex_none().size(px(12.)).rounded_full().bg(colour(shade)))
                }
            };
            let under = colour(cx.colours().bg_elevated_hover);
            div()
                .id(id.clone())
                .named_as(|| id.to_string())
                .role(Part::Button)
                .aria_label(name.clone())
                .aria_selected(target == chosen)
                .track_focus(&focus)
                .relative()
                .flex()
                .items_center()
                .gap(px(8.))
                .py(px(6.))
                .px(px(8.))
                .rounded(px(4.))
                .cursor_pointer()
                .when(target == chosen, |it| it.bg(under))
                .hover(|it| it.bg(under))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.chosen = Some(target);
                    cx.notify();
                }))
                .children(dot)
                .child(div().min_w_0().truncate().child(text(name)))
                .children(ring(&focus, 4., 0., window, cx))
        });
        let lines: Vec<_> = lines.collect();
        let words = small(cx.t("guildAdmin.channelPermissions.targets"), cx)
            .mt(px(14.))
            .mb(px(6.))
            .text_size(px(12.))
            .line_height(px(18.))
            .font_weight(gpui::FontWeight::SEMIBOLD);
        div()
            .flex_none()
            .w(px(180.))
            .child(words)
            .child(div().mb(px(8.)).children(lines))
            .children(self.adding(all, there, cx))
    }

    /// The roles below theirs, and everybody in the guild.
    fn adding(
        &self,
        all: &[(Target, SharedString)],
        there: &There,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let is_new = |target: &Target| all.iter().all(|(one, _)| one != target);
        let roles = there.roles.iter().filter(|it| !it.is_everyone && it.position < there.rank);
        let roles = roles.map(|role| (Target::Role(role.id), role.name.clone().into()));
        let people = people(self.guild, cx);
        let people = people.into_iter().map(|(id, name)| (Target::Member(id), name));
        let (ids, names): (Vec<Target>, Vec<SharedString>) =
            roles.chain(people).filter(|(target, _)| is_new(target)).unzip();
        if ids.is_empty() {
            return None;
        }
        let first = cx.t("guildAdmin.channelPermissions.addOption");
        let names = [first].into_iter().chain(names).collect();
        let choose = cx.listener(move |this, at: &usize, _, cx| {
            // The first is only what's shown.
            let Some(target) = at.checked_sub(1).and_then(|at| ids.get(at)) else { return };
            this.saved.list(*target);
            if let Some(shown) = &mut this.shown {
                shown.list(*target);
            }
            this.chosen = Some(*target);
            cx.notify();
        });
        let choose = move |at, window: &mut Window, cx: &mut App| choose(&at, window, cx);
        let label = cx.t("guildAdmin.channelPermissions.add");
        let select = Select::new("add-target", label, names, 0, &self.add, choose);
        Some(div().child(select).named("add-target"))
    }

    fn row(
        &self,
        (of, name): (Permissions, &'static str),
        now: &Override,
        is_disabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = said(&format!("items.{name}"), &[], cx);
        let line = colour(cx.colours().border_light);
        let ways = [
            (Says::Deny, "deny", icon::XMARK),
            (Says::Inherit, "inherit", icon::SLASH),
            (Says::Allow, "allow", icon::CHECK),
        ];
        let ways = ways.map(|(says, key, path)| {
            let is_chosen = now.says(of) == says;
            let id = SharedString::from(format!("{key} {name}"));
            let focus = own_focus(id.clone().into(), window, cx).tab_stop(!is_disabled);
            let colours = cx.colours();
            let (behind, front) = match (is_chosen, says) {
                (false, _) => (None, colours.fg_muted),
                (true, Says::Deny) => (Some(colours.danger), colours.on_accent),
                (true, Says::Inherit) => (Some(colours.border_light), colours.fg),
                (true, Says::Allow) => (Some(colours.success), colours.on_accent),
            };
            let target = now.target;
            div()
                .id(id.clone())
                .named_as(|| id.to_string())
                .role(Part::RadioButton)
                .aria_label(said(&format!("states.{key}.aria"), &[("permission", &label)], cx))
                .aria_toggled(if is_chosen { Toggled::True } else { Toggled::False })
                .tooltip(tip(said(&format!("states.{key}.label"), &[], cx)))
                .track_focus(&focus)
                .relative()
                .w(px(32.))
                .h(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .when(says != Says::Deny, |it| it.border_l_1().border_color(line))
                // What's round them doesn't cut them off at its corners.
                .when(says == Says::Deny, |it| it.rounded_l(px(3.)))
                .when(says == Says::Allow, |it| it.rounded_r(px(3.)))
                .when_some(behind, |it, behind| it.bg(colour(behind)))
                .when(is_disabled, |it| it.opacity(0.4))
                .when(!is_disabled, |it| {
                    it.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                        this.say(target, of, says, cx);
                    }))
                })
                .child(sign_in_line(path, 13., colour(front)))
                .children(ring(&focus, 3., 0., window, cx))
        });
        let ways = div()
            .id(SharedString::from(format!("states of {name}")))
            .role(Part::RadioGroup)
            .aria_label(label.clone())
            .flex_none()
            .flex()
            .rounded(px(4.))
            .border_1()
            .border_color(line)
            .children(ways);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .py(px(10.))
            .border_b_1()
            .border_color(colour(cx.colours().border_dark))
            .child(div().min_w_0().child(text(label)))
            .child(ways)
    }

    /// What `target` may, one line for each.
    fn grid(
        &self,
        now: &Override,
        name: &SharedString,
        is_locked: bool,
        there: &There,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let rows = there.kind.permissions().into_iter().map(|item| {
            let is_disabled = is_locked || !there.mine.has(item.0);
            self.row(item, now, is_disabled, window, cx)
        });
        let rows: Vec<_> = rows.collect();
        let locked = is_locked.then(|| hint(cx.t("guildAdmin.channelPermissions.locked"), cx));
        div()
            .id("permissions-grid")
            .role(Part::Group)
            .aria_label(said("gridLabel", &[("name", name)], cx))
            .flex_1()
            .min_w_0()
            .children(locked)
            .children(rows)
    }

    fn parts(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (Some(shown), Some(there)) = (&self.shown, self.there(cx)) else {
            let is_waiting = self.trouble.is_none();
            return is_waiting.then(|| hint(cx.t("common.loading"), cx)).into_iter().collect();
        };
        let lines = shown.lines(&there.roles, there.rank);
        let Some(chosen) = lines.iter().find(|it| Some(it.target) == self.chosen).or(lines.first())
        else {
            return Vec::new();
        };
        let known = people(self.guild, cx);
        let named = lines.iter().map(|line| {
            let name = match line.target {
                Target::Role(id) => {
                    let role = there.roles.iter().find(|role| role.id == id);
                    role.map_or_else(SharedString::default, |role| match role.is_everyone {
                        true => "@everyone".into(),
                        false => role.name.clone().into(),
                    })
                }
                Target::Member(id) => {
                    let name = known.iter().find(|(one, _)| *one == id);
                    name.map(|(_, name)| name.clone()).unwrap_or_else(|| {
                        format!("@{}", cx.t("guildAdmin.channelPermissions.member")).into()
                    })
                }
            };
            (line.target, name)
        });
        let named: Vec<_> = named.collect();
        let of_category = there.category.as_ref().zip(self.of_category.as_ref());
        let sync = of_category.map(|((_, name), theirs)| self.sync(name, shown.are_as(theirs), cx));
        let about = matches!(self.whose, Whose::Category(_))
            .then(|| hint(cx.t("guildAdmin.channelPermissions.categoryHint"), cx));
        // Everybody's always the first.
        let private = self.private(&shown.of(lines[0].target), there.mine, cx);
        let name = named.iter().find(|(target, _)| *target == chosen.target);
        let name = name.map(|(_, name)| name.clone()).unwrap_or_default();
        let now = shown.of(chosen.target);
        let targets = self.targets(&named, chosen.target, &there, window, cx);
        let grid = self.grid(&now, &name, chosen.is_locked, &there, window, cx);
        let editor = div().flex().items_start().gap(px(16.)).mt(px(12.));
        let editor = editor.child(targets).child(grid);
        let followed = (self.followed > 0).then(|| {
            let words = "guildAdmin.channelPermissions.syncedChannels";
            div().child(hint(cx.t_count(words, self.followed, &[]), cx)).named("followed")
        });
        let parts = sync.map(Div::into_any_element).into_iter().chain(about);
        let parts = parts.chain([private.into_any_element(), editor.into_any_element()]);
        parts.chain(followed.map(Div::into_any_element)).collect()
    }
}

/// Everybody in the guild by their usernames, which are what's asked for here.
fn people(guild: i64, cx: &App) -> Vec<(i64, SharedString)> {
    let Some(home) = Home::of(cx) else { return Vec::new() };
    let home = home.read(cx);
    let (there, directory) = (home.guilds(), home.directory());
    let name = |id| directory.profile(id).map(|it| (id, it.username.clone()));
    let mut all: Vec<_> = there.members(guild).filter_map(name).collect();
    all.sort_by_cached_key(|(_, name)| name.to_lowercase());
    all.into_iter().map(|(id, name)| (id, format!("@{name}").into())).collect()
}

fn said(key: &str, values: &[(&str, &dyn std::fmt::Display)], cx: &App) -> SharedString {
    cx.language().text(&format!("guildAdmin.channelPermissions.{key}"), values).into()
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let parts = self.parts(window, cx);
        div().children(parts).children(self.trouble.clone().map(|why| trouble(why, cx)))
    }
}
