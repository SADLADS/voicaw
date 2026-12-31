//! What can be played in the voice channel we're in (`SoundboardPanel.jsx`), and the button that opens it (`SoundboardButton.jsx`).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, App, Bounds, ClickEvent, Context, DismissEvent, Div, Entity,
    EventEmitter, FocusHandle, FontWeight, KeyDownEvent, MouseDownEvent, Pixels, Render, Role,
    ScrollHandle, SharedString, Stateful, Task, Window, anchored, canvas, deferred, div,
    prelude::*, px, relative, size,
};
use voicaw_client::calls::InChannel;
use voicaw_client::pages::Route;
use voicaw_client::permissions::Permissions;
use voicaw_client::problem::Problem;
use voicaw_client::server::Kind;
use voicaw_client::soundboard::{Sound, play_sound};
use voicaw_client::theme::{DURATION_BASE, RADIUS_LG, RADIUS_MD};

use super::Soundboard;
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::calling::Calling;
use crate::calling::controls::{Shades, Size, button, sign};
use crate::calling::room::Stage;
use crate::home::Home;
use crate::look::Looks;
use crate::messages::reactions::kept_picture;
use crate::named::Named;
use crate::pages::go;
use crate::presence::added;
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{colour, ease_out, lifted, placed, text, tip, trouble};

/// Today's `.context-menu` is never wider, whatever the panel's own rule says.
const WIDTH: f32 = 280.;
const HIGHEST: f32 = 440.;
/// From the window's edges.
const MARGIN: f32 = 8.;

type Place = Rc<Cell<Bounds<Pixels>>>;

pub struct SoundboardButton {
    home: Entity<Home>,
    calling: Entity<Calling>,
    size: Size,
    place: Place,
    focus: FocusHandle,
    panel: Option<Entity<Panel>>,
}

impl SoundboardButton {
    pub fn new(
        home: Entity<Home>,
        calling: Entity<Calling>,
        size: Size,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&calling, |this, _, cx| {
            let at = this.at(cx);
            // It's of the channel it was opened in.
            this.panel.take_if(|panel| Some(panel.read(cx).at) != at);
            cx.notify();
        })
        .detach();
        Self { home, calling, size, place: Place::default(), focus: cx.focus_handle(), panel: None }
    }

    /// The voice channel we're connected to, and its guild.
    fn at(&self, cx: &App) -> Option<(i64, i64)> {
        let calling = self.calling.read(cx);
        let InChannel { guild, channel, .. } = calling.channel()?;
        (calling.stage() == Some(Stage::Connected)).then_some((guild, channel))
    }

    pub fn is_shown(&self, cx: &App) -> bool {
        self.at(cx).is_some()
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.panel.take().is_some() {
            return;
        }
        let (Some(at), Some(board)) = (self.at(cx), self.home.read(cx).soundboard().cloned())
        else {
            return;
        };
        let (home, place) = (self.home.clone(), self.place.clone());
        let panel = cx.new(|cx| {
            cx.observe_window_bounds(window, |_, _, cx| cx.emit(DismissEvent)).detach();
            Panel::new(home, board, at, place, cx)
        });
        cx.subscribe_in(&panel, window, |this, panel, _: &DismissEvent, window, cx| {
            if panel.read(cx).focus.contains_focused(window, cx) {
                window.focus(&this.focus, cx);
            }
            this.panel.take_if(|open| open == panel);
            cx.notify();
        })
        .detach();
        window.focus(&panel.read(cx).focus.clone(), cx);
        self.panel = Some(panel);
    }
}

impl Render for SoundboardButton {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.is_shown(cx) {
            return div().into_any_element();
        }
        let colours = self.size.colours(cx);
        let (soft, lit) = (colour(colours.accent_soft), colour(colours.accent_text));
        let front = colour(colours.fg);
        let is_open = self.panel.is_some();
        let shades = match is_open {
            true => Shades { front: lit, behind: Some(soft), front_under: lit, behind_under: soft },
            false => Shades {
                front: if self.size == Size::Round { front } else { colour(colours.fg_muted) },
                behind: Some(colour(colours.bg_elevated)),
                front_under: front,
                behind_under: colour(colours.bg_elevated_hover),
            },
        };
        let id = if self.size == Size::Round { "call-soundboard" } else { "soundboard" };
        let press = cx.listener(|this: &mut Self, _: &ClickEvent, window, cx| {
            this.toggle(window, cx);
        });
        let says = cx.t("voice.soundboard.open");
        let button = button((id, icon::MUSIC), says, self.size, shades, press, window, cx);
        div()
            .track_focus(&self.focus)
            .child(button.aria_expanded(is_open).child(placed(&self.place)))
            .children(self.panel.clone())
            .into_any_element()
    }
}

pub struct Panel {
    home: Entity<Home>,
    board: Entity<Soundboard>,
    /// The guild and its voice channel.
    at: (i64, i64),
    /// The button.
    by: Place,
    place: Place,
    list: ScrollHandle,
    focus: FocusHandle,
    trouble: Option<SharedString>,
    playing: Option<Task<()>>,
}

impl EventEmitter<DismissEvent> for Panel {}

impl Panel {
    fn new(
        home: Entity<Home>,
        board: Entity<Soundboard>,
        at: (i64, i64),
        by: Place,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        cx.observe(&board, |_, _, cx| cx.notify()).detach();
        let this = cx.weak_entity();
        board.update(cx, |board, cx| board.show(at.0, this, cx));
        Self {
            home,
            board,
            at,
            by,
            place: Place::default(),
            list: ScrollHandle::new(),
            focus: cx.focus_handle(),
            trouble: None,
            playing: None,
        }
    }

    fn on_key(&mut self, key: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if key.keystroke.key == "escape" {
            cx.stop_propagation();
            cx.emit(DismissEvent);
        }
    }

    fn play(&mut self, sound: i64, cx: &mut Context<Self>) {
        self.trouble = None;
        cx.notify();
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        let at = self.at;
        // Whatever comes of those before isn't said any more.
        self.playing = Some(cx.spawn(async move |this, cx| {
            let Err(why) = play_sound(&server, at, sound).await else { return };
            // Played too often: that one just isn't.
            if why.kind == Kind::Rate {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                this.trouble = Some(Problem::server(&why, cx.language()).text.into());
                cx.notify();
            });
        }));
    }

    /// Whether we may play some, and may add some to the guild.
    fn may(&self, cx: &App) -> (bool, bool) {
        let guilds = self.home.read(cx).guilds();
        let layout = guilds.layout(self.at.0);
        let channel = layout.and_then(|it| it.channel(self.at.1));
        let needed = [Permissions::SPEAK, Permissions::USE_SOUNDBOARD];
        // The server decides if it isn't known.
        let plays = channel.is_none_or(|it| needed.iter().all(|one| it.my_permissions.has(*one)));
        (plays, layout.is_some_and(|it| it.my_permissions.has(Permissions::MANAGE_EMOJIS)))
    }

    fn sound(
        &self,
        sound: &Sound,
        is_off: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let (id, name) = (sound.id, sound.name.as_str());
        let store = Sessions::of(cx).read(cx).config().s3_endpoint.clone();
        let colours = cx.colours();
        let (front, muted) = (colour(colours.fg), colour(colours.fg_muted));
        let (under, pressed) = (colour(colours.bg_elevated_hover), colour(colours.accent_soft));
        let side = px(20.);
        let emoji = sound.emoji.as_deref();
        let emoji = emoji.map(|it| kept_picture(it, side, &|id| added(id, side, &store))());
        let key = SharedString::from(format!("play {id}"));
        let focus = own_focus(key.clone().into(), window, cx).tab_stop(!is_off);
        let says = cx.t_with("voice.soundboard.play", &[("name", &name)]);
        let play = div()
            .id(key)
            .named_as(|| format!("play {name}"))
            .role(Role::Button)
            .aria_label(says.clone())
            .tooltip(tip(says))
            .track_focus(&focus)
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(40.))
            .pl(px(10.))
            .pr(px(34.))
            .rounded(px(RADIUS_MD))
            .flex()
            .items_center()
            .gap(px(6.))
            .bg(colour(colours.bg_elevated))
            .text_size(px(14.))
            .map(|it| match is_off {
                true => it.text_color(muted).cursor_not_allowed(),
                false => it
                    .text_color(front)
                    .cursor_pointer()
                    .hover(move |it| it.bg(under))
                    .active(move |it| it.bg(pressed))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.play(id, cx))),
            })
            .children(emoji.map(|it| it.flex_none()))
            .child(div().min_w_0().truncate().child(text(name.to_owned())))
            .children(ring(&focus, RADIUS_MD, 0., window, cx));
        let key = SharedString::from(format!("preview {id}"));
        let focus = own_focus(key.clone().into(), window, cx).tab_stop(true);
        let says = cx.t_with("voice.soundboard.preview", &[("name", &name)]);
        let (board, tried) = (self.board.clone(), sound.clone());
        let preview = Self::small(key, icon::VOLUME_HIGH, (12., 4.), says, cx)
            .named_as(|| format!("preview {name}"))
            .track_focus(&focus)
            // Not the sound itself.
            .occlude()
            .absolute()
            .top(px(6.))
            .right(px(4.))
            .on_click(move |_: &ClickEvent, _, cx| {
                board.update(cx, |_, cx| Soundboard::preview(&tried, cx));
            })
            .children(ring(&focus, 4., 0., window, cx));
        div().relative().flex().min_w_0().child(play).child(preview)
    }

    /// Only a sign, `of` its size and corners.
    fn small(
        id: SharedString,
        path: &'static str,
        (of, round): (f32, f32),
        says: SharedString,
        cx: &App,
    ) -> Stateful<Div> {
        let colours = cx.colours();
        let (front, behind) = (colour(colours.fg), colour(colours.bg_hover));
        let sign = sign(path, of).text_color(colour(colours.fg_muted));
        div()
            .id(id.clone())
            .group(id.clone())
            .role(Role::Button)
            .aria_label(says.clone())
            .tooltip(tip(says))
            .flex_none()
            .size(px(28.))
            .rounded(px(round))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |it| it.bg(behind))
            .child(sign.group_hover(id, move |it| it.text_color(front)))
    }

    /// All there are, the guild's own first. Their guilds are named if there's more than one.
    fn all(&self, is_off: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (guild, _) = self.at;
        let hint = |words, cx: &App| {
            let it = div().my(px(8.)).text_size(px(13.));
            it.text_color(colour(cx.colours().fg_muted)).child(text(cx.t(words)))
        };
        let board = self.board.read(cx);
        let Some(own) = board.sounds(guild).map(<[Sound]>::to_vec) else {
            return hint("common.loading", cx);
        };
        let others: Vec<_> = board.others(guild).cloned().collect();
        let empty = own.is_empty().then(|| {
            let (_, adds) = self.may(cx);
            let words =
                if adds { "voice.soundboard.emptyManage" } else { "voice.soundboard.empty" };
            hint(words, cx)
        });
        if others.is_empty() && empty.is_some() {
            return div().children(empty);
        }
        let mut grid = |sounds: &[Sound], cx: &mut Context<Self>| {
            let each = sounds.iter().map(|it| self.sound(it, is_off, window, cx));
            div().flex().flex_col().gap(px(6.)).children(each.collect::<Vec<_>>())
        };
        let own = match empty {
            Some(empty) => empty,
            None => grid(&own, cx),
        };
        if others.is_empty() {
            return own;
        }
        let name = |name: String, cx: &App| {
            div()
                .mb(px(6.))
                .truncate()
                .text_size(px(12.))
                .line_height(relative(1.2))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colour(cx.colours().fg_muted))
                .child(text(name.to_uppercase()))
        };
        let called = self.home.read(cx).guilds().guild(guild).map(|it| it.name.clone());
        let first = div().child(name(called.unwrap_or_default(), cx)).child(own);
        let others = others.into_iter().map(|it| {
            let grid = grid(&it.sounds, cx);
            div().mt(px(10.)).child(name(it.name, cx)).child(grid)
        });
        let others: Vec<_> = others.collect();
        div().child(first).children(others)
    }

    fn settings(&self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let focus = own_focus("soundboard-settings".into(), window, cx).tab_stop(true);
        let says = cx.t("voice.soundboard.settings");
        Self::small("soundboard-settings".into(), icon::GEAR, (16., 4.), says, cx)
            .named("soundboard-settings")
            .role(Role::Link)
            .track_focus(&focus)
            .relative()
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                cx.emit(DismissEvent);
                go(Route::Settings, cx);
            }))
            .children(ring(&focus, 4., 0., window, cx))
    }

    /// A press anywhere else closes it. Its button does that itself.
    fn presses(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |press: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() {
                        // Gone with it.
                        let _ = this.update(cx, |this, cx| {
                            let at = &press.position;
                            if !this.place.get().contains(at) && !this.by.get().contains(at) {
                                cx.emit(DismissEvent);
                            }
                        });
                    }
                });
            },
        )
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (plays, _) = self.may(cx);
        let is_deafened = cx.settings().muting.is_deafened();
        let note = match (plays, is_deafened) {
            (false, _) => Some("voice.soundboard.noPermission"),
            (_, true) => Some("voice.soundboard.deafened"),
            _ => None,
        };
        let all = self.all(note.is_some(), window, cx);
        let all = div().id("sounds").w_full().child(all);
        let all = scrolls("soundboard", &self.list, Bar::Page, all, window, cx);
        let settings = self.settings(window, cx);
        let colours = cx.colours();
        let (muted, line) = (colour(colours.fg_muted), colour(colours.border_dark));
        let note = note.map(|words| {
            let it = div().mb(px(8.)).text_size(px(13.)).text_color(muted);
            it.named("soundboard-note").child(text(cx.t(words)))
        });
        let room = window.viewport_size();
        let title = cx.t("voice.soundboard.title");
        let head = div().mb(px(8.)).font_weight(FontWeight::SEMIBOLD).child(text(title.clone()));
        let footer = div().flex().justify_end().mt(px(10.)).pt(px(10.)).border_t_1();
        let menu = div()
            .id("soundboard-panel")
            .named("soundboard-panel")
            .role(Role::Dialog)
            .aria_label(title)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .occlude()
            .w(px(WIDTH))
            .max_h((room.height - px(32.)).min(px(HIGHEST)))
            .flex()
            .flex_col()
            .pt(px(10.))
            .px(px(12.))
            .pb(px(12.))
            .border_1()
            .border_color(line)
            .rounded(px(RADIUS_LG))
            .bg(colour(colours.popup))
            .text_color(colour(colours.fg))
            .shadow(lifted(colours))
            .child(placed(&self.place))
            .child(head.flex_none())
            .children(note.map(|it| it.flex_none()))
            .child(all.min_h_0())
            .children(self.trouble.clone().map(|why| trouble(why, cx).flex_none()))
            .child(footer.flex_none().border_color(line).child(settings))
            .child(self.presses(cx))
            .with_animation(
                "comes",
                Animation::new(Duration::from_secs_f32(DURATION_BASE / 1000.))
                    .with_easing(ease_out),
                |it, done| it.opacity(done).top(px(-4. * (1. - done))),
            );
        // Over the button, or above it once there isn't room for that.
        let (by, high) = (self.by.get(), self.place.get().size.height);
        let has_room = by.top() + high <= room.height - px(MARGIN);
        let corner = if has_room { Anchor::TopLeft } else { Anchor::BottomLeft };
        let top = Bounds::new(by.origin, size(by.size.width, px(0.)));
        let over = anchored()
            .attach(top, Anchor::TopLeft)
            .anchor(corner)
            .snap_to_window_with_margin(px(MARGIN));
        deferred(over.child(div().relative().child(menu))).with_priority(1)
    }
}
