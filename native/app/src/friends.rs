//! The Friends page (`Friends.jsx`): friends who are here, all of them, who asked and was asked, and asking somebody by
//! their name. Admins can see everybody.

use gpui::{
    App, Context, Div, Entity, FocusHandle, Focusable, FontWeight, MouseButton, Pixels, Render,
    Role, ScrollHandle, SharedString, Size, Stateful, Window, div, prelude::*, px, relative, size,
};
use voicaw_client::directory::{Among, Asked, Kept, List, Relation, add_friend_by_name};
use voicaw_client::editor::Field;
use voicaw_client::pages::Route;
use voicaw_client::theme::{Colour, Colours, HEADER_HEIGHT, TEXT_LG};

use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{Button, own_focus, ring};
use crate::directs::badge;
use crate::form;
use crate::home::Home;
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::notices::NoRecoveryCode;
use crate::pages::go;
use crate::person_menu::{ask_to_unfriend, befriend, show_menu, unfriend};
use crate::presence::{
    Behind, Mark, Signed, doing_now, own_status, sign_in_line, sign_of, status_words, with_sign,
};
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{TEXT, colour, icon, text, tip, trouble};

const PICTURE: f32 = 32.;
/// Of what's under names and beside them.
const SMALL: f32 = 13.;
/// Between a field's text and its line.
const PADDING: Size<Pixels> = size(px(12.), px(6.));
const LONGEST_NAME: usize = 64;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    People(Among),
    /// Asking somebody.
    Add,
}

/// What can be done with somebody at the end of their row.
#[derive(Clone, Copy, Debug)]
enum Action {
    Message,
    Add,
    Remove,
    Accept,
    Decline,
    Cancel,
}

impl Action {
    /// What it's called, and its icon.
    fn looks(self) -> (&'static str, &'static str) {
        match self {
            Self::Message => ("friends.message", icon::MESSAGE),
            Self::Add => ("friends.addFriend", icon::USER_PLUS),
            Self::Remove => ("friends.remove", icon::USER_MINUS),
            Self::Accept => ("friends.accept", icon::CHECK),
            Self::Decline => ("friends.decline", icon::XMARK),
            Self::Cancel => ("friends.cancel", icon::XMARK),
        }
    }

    /// While the pointer's on it.
    fn under(self, colours: &Colours) -> Colour {
        match self {
            Self::Message | Self::Add => colours.fg,
            Self::Accept => colours.success,
            Self::Remove | Self::Decline | Self::Cancel => colours.danger,
        }
    }
}

pub struct FriendsPage {
    home: Entity<Home>,
    sessions: Entity<Sessions>,
    tab: Tab,
    search: Entity<MessageBox>,
    /// Why the last thing that was pressed wasn't done.
    trouble: Option<SharedString>,
    /// Whom to ask.
    name: Entity<MessageBox>,
    is_asking: bool,
    /// What came of it.
    asked: Option<Result<SharedString, SharedString>>,
    scroll: ScrollHandle,
    no_code: Entity<NoRecoveryCode>,
    focus: FocusHandle,
}

impl Focusable for FriendsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FriendsPage {
    pub fn new(home: Entity<Home>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sessions = Sessions::of(cx);
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe(&sessions, |_, _, cx| cx.notify()).detach();
        let search = form::field(Field::Line, cx.t("friends.search"), None, window, cx);
        search.update(cx, |field, _| field.set_padding(PADDING));
        cx.subscribe(&search, |this: &mut Self, _, event, cx| {
            if let BoxEvent::Changed { edited: true } = event {
                this.scroll.set_offset(gpui::Point::default());
                cx.notify();
            }
        })
        .detach();
        let label = cx.t("friends.add.placeholder");
        let name = form::field(Field::Line, label, Some(LONGEST_NAME), window, cx);
        name.update(cx, |field, _| field.set_padding(PADDING));
        cx.subscribe(&name, |this: &mut Self, _, event, cx| match event {
            BoxEvent::Changed { edited: true } => {
                this.asked = None;
                cx.notify();
            }
            BoxEvent::Submitted => this.ask(cx),
            _ => {}
        })
        .detach();
        let is_wanted = !home.read(cx).directory().friends().incoming.is_empty();
        Self {
            home,
            sessions,
            tab: Tab::People(if is_wanted { Among::Pending } else { Among::Online }),
            search,
            trouble: None,
            name,
            is_asking: false,
            asked: None,
            scroll: ScrollHandle::new(),
            no_code: cx.new(NoRecoveryCode::new),
            focus: cx.focus_handle(),
        }
    }

    fn written(field: &Entity<MessageBox>, cx: &App) -> String {
        field.read(cx).editor().text().trim().to_owned()
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        let name = Self::written(&self.name, cx);
        let Some(server) = self.sessions.read(cx).server().cloned() else { return };
        if name.is_empty() || self.is_asking {
            return;
        }
        self.is_asking = true;
        self.asked = None;
        cx.spawn(async move |this, cx| {
            let answer = add_friend_by_name(&server, &name).await;
            let _ = this.update(cx, |this, cx| {
                this.is_asking = false;
                this.asked = Some(match answer {
                    Ok((asked, lists)) => {
                        this.home.update(cx, |home, cx| {
                            home.change(|it| it.take(List::Friends, &lists, Kept(false)), cx);
                        });
                        this.name.update(cx, MessageBox::clear);
                        let key = match asked {
                            Asked::Requested => "friends.add.requested",
                            Asked::Accepted => "friends.add.accepted",
                            Asked::Friends => "friends.add.friends",
                        };
                        Ok(cx.t_with(key, &[("name", &name)]))
                    }
                    Err(failure) => Err(cx.t(match failure.code() {
                        Some("not_found") => "friends.add.notFound",
                        Some("self") => "friends.add.self",
                        Some("blocked") => "friends.add.blocked",
                        _ => "friends.add.failed",
                    })),
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn tab(
        &self,
        (name, tab): (&'static str, Tab),
        waiting: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colours = cx.colours();
        let label = cx.t(match tab {
            Tab::People(Among::Online) => "friends.tabs.online",
            Tab::People(Among::All) => "friends.tabs.all",
            Tab::People(Among::Pending) => "friends.tabs.pending",
            Tab::People(Among::Everyone) => "friends.tabs.everyone",
            Tab::Add => "friends.tabs.add",
        });
        let is_open = self.tab == tab;
        let (front, behind, under) = match (tab, is_open) {
            (Tab::Add, true) => (colours.action_text, None, None),
            (Tab::Add, false) => {
                let under = (colours.on_action, colours.action_hover);
                (colours.on_action, Some(colours.action), Some(under))
            }
            (_, true) => (colours.fg, Some(colours.bg_elevated), None),
            (_, false) => (colours.fg_muted, None, Some((colours.fg, colours.bg_hover))),
        };
        let focus = own_focus(name.into(), window, cx).tab_stop(true);
        let count = (waiting > 0 && tab == Tab::People(Among::Pending))
            .then(|| badge(waiting.to_string(), 12., false, cx));
        div()
            .id(name)
            .named(name)
            .role(Role::Tab)
            .aria_label(label.clone())
            .aria_selected(is_open)
            .track_focus(&focus)
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(10.))
            .py(px(3.))
            .rounded(px(4.))
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colour(front))
            .when_some(behind, |it, behind| it.bg(colour(behind)))
            .when_some(under, |it, (front, behind)| {
                it.hover(|it| it.bg(colour(behind)).text_color(colour(front)))
            })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tab = tab;
                this.scroll.set_offset(gpui::Point::default());
                cx.notify();
            }))
            .child(text(label))
            .children(count)
            .children(ring(&focus, 4., 0., window, cx))
    }

    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let title = cx.t("friends.title");
        let sign = sign_in_line(icon::USER_GROUP, TEXT_LG, colour(colours.fg_muted));
        let title = div()
            .id("title")
            .role(Role::Heading)
            .aria_level(4)
            .aria_label(title.clone())
            .flex_none()
            .mr(px(12.))
            .child(text(title));
        let friends = self.home.read(cx).directory().friends().clone();
        let mut all = vec![
            ("tab-online", Tab::People(Among::Online)),
            ("tab-all", Tab::People(Among::All)),
            ("tab-pending", Tab::People(Among::Pending)),
        ];
        all.extend(friends.is_admin.then_some(("tab-everyone", Tab::People(Among::Everyone))));
        all.push(("tab-add", Tab::Add));
        let waiting = friends.incoming.len();
        let all = all.into_iter().map(|tab| self.tab(tab, waiting, window, cx)).collect::<Vec<_>>();
        let tabs = div().id("tabs").role(Role::TabList).min_w_0().flex().items_center();
        div()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .pl(px(16.))
            .pr(px(12.))
            .flex()
            .items_center()
            .gap(px(4.))
            .border_b_1()
            .border_color(colour(colours.border_dark))
            .text_size(px(TEXT_LG))
            .line_height(relative(1.2))
            .font_weight(FontWeight::SEMIBOLD)
            .child(sign.mr(px(8.)))
            .child(title)
            .child(tabs.gap(px(4.)).children(all))
    }

    fn act(&mut self, action: Action, person: i64, window: &mut Window, cx: &mut Context<Self>) {
        let picked = match action {
            Action::Message => return go(Route::Direct(person), cx),
            Action::Remove => {
                let name = self.home.read(cx).directory().name(person).to_owned();
                return ask_to_unfriend(person, &name, window, cx);
            }
            Action::Add | Action::Accept => befriend(person, cx),
            Action::Decline | Action::Cancel => unfriend(person, cx),
        };
        self.trouble = None;
        cx.spawn(async move |this, cx| {
            if let Err(trouble) = picked.await {
                let _ = this.update(cx, |this, cx| {
                    this.trouble = Some(trouble);
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    /// One of the round buttons at a row's end.
    fn button(
        action: Action,
        person: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colours = cx.colours();
        let (key, path) = action.looks();
        let label = cx.t(key);
        let id: SharedString = format!("{action:?} {person}").into();
        let focus = own_focus(id.clone().into(), window, cx).tab_stop(true);
        let (behind, under) = (colour(colours.bg_elevated_hover), colour(action.under(colours)));
        let sign =
            icon(path).size(px(TEXT * icon::wide(path))).text_color(colour(colours.fg_muted));
        div()
            .id(id.clone())
            .named_as(|| id.to_string())
            .group(id.clone())
            .role(Role::Button)
            .aria_label(label.clone())
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .flex_none()
            .size(px(36.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(colour(colours.bg_elevated))
            .hover(move |it| it.bg(behind))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                // Not the row as well.
                cx.stop_propagation();
                this.act(action, person, window, cx);
            }))
            .child(sign.group_hover(id, move |it| it.text_color(under)))
            .children(ring(&focus, 18., 0., window, cx))
    }

    fn row(
        &self,
        (person, is): (i64, Option<Relation>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colours = cx.colours();
        let muted = colour(colours.fg_muted);
        let store = self.sessions.read(cx).config().s3_endpoint.clone();
        let home = self.home.read(cx);
        let directory = home.directory();
        let name: SharedString = directory.name(person).to_owned().into();
        let profile = directory.profile(person).cloned().unwrap_or_default();
        let (status, last_online) = (directory.status(person), directory.last_online(person));
        let line = |words: SharedString| div().truncate().child(text(words));
        let says = match is {
            Some(Relation::Incoming) => line(cx.t("friends.incoming")),
            Some(Relation::Outgoing) => line(cx.t("friends.outgoing")),
            _ => own_status(&profile, SMALL, &store)
                .or_else(|| {
                    let shades = (muted, colours.danger);
                    doing_now(person, &directory, &home.guilds(), SMALL, shades, cx)
                })
                .unwrap_or_else(|| line(status_words(status, last_online, cx))),
        };
        let face = home.picture(person, px(PICTURE), &store);
        let face = avatar(person, profile.username.clone(), face, px(PICTURE));
        drop(directory);

        let group: SharedString = format!("friend {person}").into();
        let focus = own_focus(group.clone().into(), window, cx).tab_stop(true);
        let is_reached = focus.is_focused(window) && window.last_input_was_keyboard();
        let page = colour(colours.bg_subtle);
        let under = page.blend(colour(colours.bg_hover));
        let how = Signed {
            side: PICTURE,
            mark: Mark::Small,
            sign: sign_of(status, colours),
            opacity: 1.,
            behind: Behind {
                shade: if is_reached { under } else { page },
                under: Some((group.clone(), under)),
            },
        };
        let words = {
            let home = self.home.clone();
            move |cx: &mut App| {
                let directory = home.read(cx).directory();
                let (status, last) = (directory.status(person), directory.last_online(person));
                drop(directory);
                status_words(status, last, cx)
            }
        };
        let face = with_sign(face, how, words, cx);
        // What they're really called, while they're looked at.
        let username = profile.display_name.is_some().then(|| {
            div()
                .flex_none()
                .ml(px(6.))
                .text_size(px(SMALL))
                .font_weight(FontWeight::NORMAL)
                .text_color(muted)
                .when(!is_reached, |it| it.opacity(0.))
                .group_hover(group.clone(), |it| it.opacity(1.))
                .child(text(profile.username.clone()))
        });
        let title = div()
            .flex()
            .items_baseline()
            .overflow_hidden()
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().min_w_0().truncate().child(text(name.clone())))
            .children(username);
        let says = div().min_w_0().text_size(px(SMALL)).text_color(muted).child(says);
        let words = div().flex_1().min_w_0().flex().flex_col().child(title).child(says);
        let actions: &[Action] = match is {
            Some(Relation::Friend) => &[Action::Message, Action::Remove],
            Some(Relation::Incoming) => &[Action::Accept, Action::Decline],
            Some(Relation::Outgoing) => &[Action::Cancel],
            None => &[Action::Message, Action::Add],
        };
        let actions: Vec<_> =
            actions.iter().map(|action| Self::button(*action, person, window, cx)).collect();
        let home = self.home.clone();
        div()
            .id(group.clone())
            .named_as(|| format!("friend {name}"))
            .group(group)
            .role(Role::Button)
            .aria_label(name.clone())
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(8.))
            .py(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(is_reached, |it| it.bg(under))
            .hover(move |it| it.bg(under))
            .on_click(move |_, _, cx| go(Route::Direct(person), cx))
            .on_mouse_down(MouseButton::Right, move |press, window, cx| {
                show_menu(&home, person, None, press.position, window, cx);
            })
            .child(face)
            .child(words)
            .child(div().flex_none().flex().gap(px(8.)).children(actions))
            .children(ring(&focus, 8., 0., window, cx))
    }

    fn people(&self, which: Among, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let muted = colour(colours.fg_muted);
        let wanted = Self::written(&self.search, cx).to_lowercase();
        let directory = self.home.read(cx).directory();
        let mut all = directory.among(which);
        let count = all.len() as u64;
        if !wanted.is_empty() {
            all.retain(|(person, _)| directory.is_called(*person, &wanted));
        }
        drop(directory);
        let (count_key, empty_key) = match which {
            Among::Online => ("friends.count.online", Some("friends.empty.online")),
            Among::All => ("friends.count.all", Some("friends.empty.all")),
            Among::Pending => ("friends.count.pending", Some("friends.empty.pending")),
            Among::Everyone => ("friends.count.everyone", None),
        };
        let empty_key = if wanted.is_empty() { empty_key } else { Some("friends.empty.search") };
        let search = div().mb(px(16.)).child(form::framed(&self.search, window, cx));
        let count = div()
            .mb(px(8.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(muted)
            .child(text(cx.t_with(count_key, &[("count", &count)])));
        let small = |words: SharedString| {
            div().my(px(4.)).text_size(px(SMALL)).text_color(muted).child(text(words))
        };
        let hint = (which == Among::Everyone).then(|| small(cx.t("friends.everyoneHint")));
        let trouble = self.trouble.clone().map(|why| trouble(why, cx).mb(px(16.)));
        let empty = empty_key
            .filter(|_| all.is_empty())
            .map(|key| small(cx.t(key)).mt(px(24.)).text_center().named("nobody"));
        let line = colour(colours.border_light);
        let rows: Vec<_> = all
            .into_iter()
            .enumerate()
            .map(|(at, one)| {
                let row = self.row(one, window, cx);
                div().when(at > 0, |it| it.border_t_1().border_color(line)).child(row)
            })
            .collect();
        div()
            .child(search.named("search"))
            .child(count)
            .children(hint)
            .children(trouble)
            .children(empty)
            .child(div().id("people").role(Role::List).children(rows))
    }

    fn asking(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let title = cx.t("friends.add.title");
        let title = div()
            .id("add-title")
            .role(Role::Heading)
            .aria_level(5)
            .aria_label(title.clone())
            .mb(px(8.))
            .text_size(px(20.))
            .line_height(relative(1.2))
            .font_weight(FontWeight::MEDIUM)
            .child(text(title));
        let hint = div()
            .my(px(4.))
            .text_size(px(SMALL))
            .text_color(colour(colours.fg_muted))
            .child(text(cx.t("friends.add.hint")));
        let send = Button::new("send", cx.t("friends.add.send"))
            .called("send-request")
            .disabled(self.is_asking || Self::written(&self.name, cx).is_empty())
            .on_press(cx.listener(|this, _, _, cx| this.ask(cx)));
        let field = div().flex_1().min_w_0().child(form::framed(&self.name, window, cx));
        let field = div().flex().gap(px(8.)).child(field.named("username")).child(send);
        let asked = self.asked.clone().map(|asked| match asked {
            Ok(words) => div()
                .id("asked")
                .named("asked")
                .role(Role::Status)
                .aria_label(words.clone())
                .mt(px(8.))
                .text_color(colour(colours.success))
                .child(text(words)),
            Err(why) => trouble(why, cx),
        });
        div().max_w(px(640.)).child(title).child(hint).child(field).children(asked)
    }
}

impl Render for FriendsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_admin = self.home.read(cx).directory().friends().is_admin;
        if self.tab == Tab::People(Among::Everyone) && !is_admin {
            self.tab = Tab::People(Among::Online);
        }
        let inside = match self.tab {
            Tab::People(which) => self.people(which, window, cx),
            Tab::Add => self.asking(window, cx),
        };
        let inside =
            div().id("inside").size_full().child(div().px(px(20.)).py(px(16.)).child(inside));
        div()
            .size_full()
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .bg(colour(cx.colours().bg_subtle))
            .text_size(px(TEXT))
            .line_height(relative(1.5))
            .child(self.header(window, cx))
            .child(self.no_code.clone())
            .child(
                scrolls("friends", &self.scroll, Bar::Page, inside, window, cx).flex_1().min_h_0(),
            )
    }
}
