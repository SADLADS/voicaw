//! Who's in a guild, beside its channel (`guild/MemberList.jsx`): those with a role that's shown by itself under it, then
//! whoever else is here, then the others.

use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, MouseButton, Render, Role, ScrollHandle,
    SharedString, Stateful, Window, div, prelude::*, px, relative,
};
use voicaw_client::directory::Status;
use voicaw_client::guilds::{Levels, Listed, Together, compact};

use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{own_focus, ring};
use crate::card::{Opened, Place};
use crate::directs::bot_tag;
use crate::home::Home;
use crate::look::Looks;
use crate::named::Named;
use crate::person_menu::show_menu;
use crate::presence::{
    Behind, Mark, Signed, doing_now, is_doing, sign_in_line, sign_of, status_words, with_sign,
};
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{colour, placed, text, tip};

const WIDTH: f32 = 240.;
const PICTURE: f32 = 32.;
const SMALL: f32 = 12.;
const CALLED: f32 = 15.;
/// How high they are: a heading with what's around it, a name, what they're doing, and their level.
const HEADING: f32 = 14.4;
const ABOVE_HEADING: f32 = 16.;
const BELOW_HEADING: f32 = 4.;
const NAME: f32 = 22.5;
const DOING: f32 = 15.6;
const LEVEL: f32 = 16.;
/// Above and below what's in a row.
const AROUND: f32 = 6.;
/// Above the first of them.
const TOP: f32 = 8.;
/// How far out of sight they're drawn already.
const BEYOND: f32 = 300.;

/// "12 lvl", as the guild calls it.
fn level_words(level: u64, levels: &Levels, cx: &gpui::App) -> SharedString {
    let short = match levels.level_short.as_str() {
        "" => cx.t("levels.defaults.levelShort"),
        own => own.to_owned().into(),
    };
    cx.t_with("levels.badge", &[("level", &compact(level)), ("short", &short)])
}

fn full_level_words(level: u64, levels: &Levels, cx: &gpui::App) -> SharedString {
    let name = match levels.level_name.as_str() {
        "" => cx.t("levels.defaults.level"),
        own => own.to_owned().into(),
    };
    cx.t_with("levels.card.level", &[("name", &name), ("level", &level)])
}

pub struct MemberList {
    home: Entity<Home>,
    guild: i64,
    channel: i64,
    scroll: ScrollHandle,
    /// The one the pointer's on: whoever isn't here is faint until then.
    over: Option<i64>,
    opened: Opened,
    at: Place,
}

impl MemberList {
    pub fn new(home: Entity<Home>, guild: i64, channel: i64, cx: &mut Context<Self>) -> Self {
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        Self {
            home,
            guild,
            channel,
            scroll: ScrollHandle::new(),
            over: None,
            opened: Opened::default(),
            at: Place::default(),
        }
    }

    /// How high somebody's row is, whether it's drawn or not.
    fn height(&self, person: i64, cx: &Context<Self>) -> f32 {
        let home = self.home.read(cx);
        let (directory, guilds) = (home.directory(), home.guilds());
        let is_here = directory.status(person) != Status::Offline;
        let doing = if is_here && is_doing(person, &directory, &guilds) { DOING } else { 0. };
        let level = if guilds.shown_level(self.guild, person).is_some() { LEVEL } else { 0. };
        (NAME + doing + level).max(PICTURE) + 2. * AROUND
    }

    fn inside(&self, person: i64, is_lit: bool, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let colours = cx.colours();
        let muted = colour(colours.fg_muted);
        let store = Sessions::of(cx).read(cx).config().s3_endpoint.clone();
        let home = self.home.read(cx);
        let (directory, guilds) = (home.directory(), home.guilds());
        let name: SharedString = directory.name(person).to_owned().into();
        let profile = directory.profile(person).cloned().unwrap_or_default();
        let status = directory.status(person);
        let opacity = if status == Status::Offline && !is_lit { 0.45 } else { 1. };
        let face = home.picture(person, px(PICTURE), &store);
        let face = avatar(person, profile.username, face, px(PICTURE));
        let doing = (status != Status::Offline)
            .then(|| doing_now(person, &directory, &guilds, SMALL, (muted, colours.danger), cx))
            .flatten();
        let doing = doing.map(|it| it.max_w_full().line_height(px(DOING)).text_color(muted));
        let shade = guilds.shade(self.guild, person);
        let level = guilds.shown_level(self.guild, person).zip(guilds.layout(self.guild));
        let level = level.map(|(level, layout)| {
            div()
                .id("level")
                .max_w(px(64.))
                .mt(px(1.))
                .px(px(6.))
                .rounded_full()
                .bg(colour(colours.accent_soft))
                .text_color(colour(colours.accent_text))
                .text_size(px(11.))
                .line_height(px(LEVEL - 1.))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .tooltip(tip(full_level_words(level, &layout.levels, cx)))
                .child(text(level_words(level, &layout.levels, cx)))
        });
        let is_owner = guilds.guild(self.guild).is_some_and(|guild| guild.owner == person);
        drop((directory, guilds));

        let base = colour(colours.bg_base);
        let base = if is_lit { base.blend(colour(colours.bg_hover)) } else { base };
        let how = Signed {
            side: PICTURE,
            mark: Mark::Small,
            sign: sign_of(status, colours),
            opacity,
            behind: Behind { shade: base, under: None },
        };
        let tag = profile.is_bot.then(|| {
            let tag = bot_tag(colours, cx).id("bot-tag").flex_none().ml(px(4.));
            tag.tooltip(tip(cx.t("chat.message.botTitle")))
        });
        let crown = is_owner.then(|| {
            let says = cx.t("guilds.memberList.owner");
            div()
                .id("owner")
                .flex_none()
                .role(Role::Image)
                .aria_label(says.clone())
                .tooltip(tip(says))
                .child(sign_in_line(icon::CROWN, SMALL, colour(colours.action_text)))
        });
        let home = self.home.clone();
        let words = move |cx: &mut gpui::App| {
            let directory = home.read(cx).directory();
            let (status, last) = (directory.status(person), directory.last_online(person));
            drop(directory);
            status_words(status, last, cx)
        };
        let face = with_sign(face, how, words, cx);
        let name = div()
            .max_w_full()
            .flex()
            .items_center()
            .text_size(px(CALLED))
            .line_height(px(NAME))
            .text_color(colour(shade.unwrap_or(colours.fg)))
            .child(div().min_w_0().truncate().child(text(name)))
            .children(tag);
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_start()
            .child(name)
            .children(doing)
            .children(level);
        let words = div().flex_1().min_w_0().flex().items_center().gap(px(10.)).child(words);
        [face.into_any_element(), words.opacity(opacity).children(crown).into_any_element()]
    }

    fn row(
        &self,
        person: i64,
        height: f32,
        is_seen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id: SharedString = format!("member {person}").into();
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
        let is_open = self.opened.is(person);
        let is_lit = self.over == Some(person) || is_open;
        let place = if is_open { self.opened.at().clone() } else { Place::default() };
        let at = placed(&place);
        let name: SharedString = self.home.read(cx).directory().name(person).to_owned().into();
        let inside = is_seen.then(|| self.inside(person, is_lit, cx));
        let (home, guild) = (self.home.clone(), self.guild);
        let under = colour(cx.colours().bg_hover);
        div()
            .id(id)
            .named_as(|| format!("member {name}"))
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_expanded(is_open)
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(height))
            .px(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .when(is_lit, |it| it.bg(under))
            .on_hover(cx.listener(move |this, is_over: &bool, _, cx| {
                if *is_over {
                    this.over = Some(person);
                } else {
                    this.over.take_if(|over| *over == person);
                }
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, move |press, window, cx| {
                show_menu(&home, person, Some(guild), press.position, window, cx);
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                let (who, left) = ((person, Some(this.guild)), this.at.get().left());
                this.opened.press(who, place.get(), left, window, cx);
            }))
            .child(at)
            .children(inside.into_iter().flatten())
            .children(ring(&focus, 6., 0., window, cx))
    }

    fn heading(why: &Together, count: usize, cx: &Context<Self>) -> (SharedString, Div) {
        let title: SharedString = match why {
            Together::Role(name) => name.clone().into(),
            Together::Online => cx.t("guilds.memberList.online"),
            Together::Offline => cx.t("guilds.memberList.offline"),
        };
        let words = [("title", &title as &dyn std::fmt::Display), ("count", &count)];
        let words = cx.t_with("guilds.memberList.groupHeading", &words);
        let heading = div()
            .mt(px(ABOVE_HEADING))
            .mx(px(8.))
            .mb(px(BELOW_HEADING))
            .text_size(px(SMALL))
            .line_height(relative(HEADING / SMALL))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colour(cx.colours().fg_muted))
            .child(text(words));
        (title, heading)
    }
}

impl Render for MemberList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = {
            let home = self.home.read(cx);
            let (directory, guilds) = (home.directory(), home.guilds());
            guilds.listed(self.guild, self.channel, &directory)
        };
        // Everybody has a row, but only those in sight have something in it.
        let from = -f32::from(self.scroll.offset().y);
        let seen = match f32::from(self.scroll.bounds().size.height) {
            0. => f32::from(window.viewport_size().height),
            seen => seen,
        };
        let seen = from - BEYOND..from + seen + BEYOND;
        let mut at = TOP;
        let mut groups = Vec::new();
        for (index, Listed { why, people }) in all.iter().enumerate() {
            let (title, heading) = Self::heading(why, people.len(), cx);
            // Where it was, as a long heading takes several lines.
            let was = self.scroll.bounds_for_item(index);
            at = was.map_or(at, |was| f32::from(was.top() - self.scroll.bounds().top()));
            at += ABOVE_HEADING + HEADING + BELOW_HEADING;
            let mut rows = Vec::new();
            for person in people {
                let height = self.height(*person, cx);
                let is_seen = at + height > seen.start && at < seen.end;
                rows.push(self.row(*person, height, is_seen, window, cx));
                at += height;
            }
            let rows = div().id("rows").role(Role::List).aria_label(title).children(rows);
            groups.push(div().id(("group", index)).child(heading).child(rows));
        }
        let colours = cx.colours();
        let (line, behind) = (colour(colours.border_dark), colour(colours.bg_base));
        let inside =
            div().id("inside").size_full().pt(px(TOP)).px(px(8.)).pb(px(16.)).children(groups);
        let all = scrolls("guild-members", &self.scroll, Bar::Page, inside, window, cx);
        div()
            .id("member-list")
            .role(Role::Complementary)
            .aria_label(cx.t("common.members"))
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .border_l_1()
            .border_color(line)
            .bg(behind)
            .relative()
            .child(placed(&self.at))
            .child(all.size_full().named("guild-members"))
    }
}
