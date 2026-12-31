//! The menu of whoever's logged in, over their picture under the list (`UserMenu.jsx`, `StatusEmojiButton.jsx`): what they say
//! of themselves, their id, and logging out.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, App, Bounds, ClickEvent, ClipboardItem, Context,
    DismissEvent, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla,
    KeyDownEvent, MouseDownEvent, Pixels, Render, Role, SharedString, Stateful, Window, anchored,
    canvas, deferred, div, point, prelude::*, px, relative, size,
};
use voicaw_client::directory::{Profile, set_own_status};
use voicaw_client::editor::Field;
use voicaw_client::problem::Problem;
use voicaw_client::theme::{DURATION_BASE, RADIUS_LG, RADIUS_SM, TEXT_LG, TEXT_MD, TEXT_SM};

use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{own_focus, ring};
use crate::emoji_picker::{self, EmojiPicker, Picked};
use crate::home::Home;
use crate::known::Mine;
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::messages::kept_picture;
use crate::named::Named;
use crate::presence::{
    Behind, Mark, Signed, added, sign_in_line, sign_of, status_words, with_sign,
};
use crate::session::Sessions;
use crate::toast;
use crate::ui::{TEXT, colour, ease_out, icon, lifted, placed, text, tip};

const WIDTH: f32 = 300.;
const MARGIN: f32 = 8.;
const PICTURE: f32 = 56.;
const EMOJI: f32 = 20.;
/// As the server counts them.
const LONGEST: usize = 128;

type Place = Rc<Cell<Bounds<Pixels>>>;

/// What they say of themselves, being changed.
struct Editing {
    words: Entity<MessageBox>,
    emoji: Option<String>,
}

pub struct UserMenu {
    home: Entity<Home>,
    sessions: Entity<Sessions>,
    /// What it's opened from: pressed again, that closes it.
    opener: Place,
    bounds: Place,
    /// The words and the emoji's button.
    row: Place,
    emoji_button: Place,
    editing: Option<Editing>,
    picker: Option<Entity<EmojiPicker>>,
    is_saving: bool,
    trouble: Option<SharedString>,
    focus: FocusHandle,
    /// Of [`Self::row`]: the words are being changed until the keyboard leaves it.
    row_focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for UserMenu {}

impl Focusable for UserMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl UserMenu {
    pub fn new(
        home: Entity<Home>,
        opener: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        let row_focus = cx.focus_handle();
        // Going to the emoji's picker isn't leaving it.
        cx.on_focus_out(&row_focus, window, |this, _, _, cx| {
            if this.picker.is_none() {
                this.save_edited(cx);
            }
        })
        .detach();
        Self {
            home,
            sessions: Sessions::of(cx),
            opener,
            bounds: Rc::default(),
            row: Rc::default(),
            emoji_button: Rc::default(),
            editing: None,
            picker: None,
            is_saving: false,
            trouble: None,
            focus: cx.focus_handle(),
            row_focus,
        }
    }

    fn profile(&self, cx: &App) -> Profile {
        let directory = self.home.read(cx).directory();
        directory.profile(directory.me()).cloned().unwrap_or_default()
    }

    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let profile = self.profile(cx);
        let said = profile.custom_status.unwrap_or_default();
        let (label, hint) =
            (cx.t("app.userMenu.customStatus"), cx.t("app.userMenu.statusPlaceholder"));
        let words = cx.new(|cx| {
            let longest = Some(LONGEST);
            let mut it = MessageBox::field(Field::Line, &said, longest, label, hint, window, cx);
            it.set_padding(size(px(6.), px(3.)));
            it.set_text(px(TEXT_MD), px(19.5));
            it
        });
        cx.subscribe(&words, |this, _, event, cx| {
            if let BoxEvent::Submitted = event {
                this.save_edited(cx);
            }
        })
        .detach();
        words.update(cx, |words, cx| words.go_on(window, cx));
        self.editing = Some(Editing { words, emoji: profile.custom_status_emoji });
        self.trouble = None;
        cx.notify();
    }

    /// The keyboard's where it was before something beside the words was pressed.
    fn go_on(&self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.editing {
            Some(editing) => editing.words.update(cx, |words, cx| words.go_on(window, cx)),
            None => window.focus(&self.focus, cx),
        }
    }

    fn save_edited(&mut self, cx: &mut Context<Self>) {
        let Some(Editing { words, emoji }) = &self.editing else { return };
        let (words, emoji) = (words.read(cx).editor().message(), emoji.clone());
        self.save(&words, emoji, cx);
    }

    fn save(&mut self, words: &str, emoji: Option<String>, cx: &mut Context<Self>) {
        if self.is_saving {
            return;
        }
        let words = Some(words.trim().to_owned()).filter(|words| !words.is_empty());
        let now = self.profile(cx);
        if words == now.custom_status && emoji == now.custom_status_emoji {
            self.editing = None;
            return cx.notify();
        }
        let Some(server) = self.sessions.read(cx).server().cloned() else { return };
        self.is_saving = true;
        self.trouble = None;
        let home = self.home.clone();
        // It goes on if the menu's closed meanwhile.
        cx.spawn(async move |this, cx| {
            let saved = set_own_status(&server, words.as_deref(), emoji.as_deref()).await;
            if let Ok(profile) = &saved {
                home.update(cx, |home, cx| home.change(|directory| directory.meet(profile), cx));
            }
            let told = this.update(cx, |this, cx| {
                this.is_saving = false;
                match &saved {
                    Ok(_) => this.editing = None,
                    Err(failure) => {
                        this.trouble = Some(Problem::server(failure, cx.language()).text.into());
                    }
                }
                cx.notify();
            });
            if let (Err(_), Err(failure)) = (told, saved) {
                cx.update(|cx| {
                    let problem = Problem::server(&failure, cx.language());
                    toast::error(cx.t("app.userMenu.statusSaveFailed"), problem, cx);
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn set_emoji(&mut self, emoji: Option<String>, cx: &mut Context<Self>) {
        if let Some(editing) = &mut self.editing {
            editing.emoji = emoji;
            return cx.notify();
        }
        let words = self.profile(cx).custom_status.unwrap_or_default();
        self.save(&words, emoji, cx);
    }

    fn pick_emoji(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.picker.clone() {
            return open.update(cx, |picker, cx| picker.close(window, cx));
        }
        if self.is_saving {
            return;
        }
        let used = self.home.read(cx).chats().map(|opened| opened.used.clone());
        let store = self.sessions.read(cx).config().s3_endpoint.clone();
        let guilds = self.home.read(cx).shared_guilds();
        let known = Rc::new(Mine { used, store, guilds });
        let opener = self.emoji_button.clone();
        let picker = cx.new(|cx| EmojiPicker::new(known, opener, window, cx));
        cx.subscribe_in(&picker, window, |this, _, picked, window, cx| match picked {
            Picked::Emoji(emoji) => this.set_emoji(Some(emoji.clone()), cx),
            // It was made without them.
            Picked::Gif(_) => {}
            Picked::Closed => {
                this.picker = None;
                // Not to the button it came from: the Enter that picked would press it.
                if this.row_focus.contains_focused(window, cx) {
                    this.go_on(window, cx);
                }
                cx.notify();
            }
        })
        .detach();
        self.picker = Some(picker);
        cx.notify();
    }

    /// Before whatever's there hears of it.
    fn pressed(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let is_on_picker = self.picker.as_ref().is_some_and(|open| open.read(cx).contains(at));
        if is_on_picker {
            return;
        }
        if self.editing.is_some() && !self.row.get().contains(&at) {
            self.save_edited(cx);
        }
        if !self.bounds.get().contains(&at) && !self.opener.get().contains(&at) {
            cx.emit(DismissEvent);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        cx.stop_propagation();
        if self.editing.take().is_some() {
            self.trouble = None;
            window.focus(&self.focus, cx);
            cx.notify();
        } else {
            cx.emit(DismissEvent);
        }
    }

    /// Something small to press beside the words. `lit`: what's behind it under the pointer.
    fn small(
        id: &'static str,
        says: SharedString,
        lit: Option<Hsla>,
        press: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let focus = own_focus(id.into(), window, cx).tab_stop(true);
        let colours = cx.colours();
        div()
            .id(id)
            .named(id)
            .role(Role::Button)
            .aria_label(says.clone())
            .tooltip(tip(says))
            .track_focus(&focus)
            .relative()
            .rounded(px(RADIUS_SM))
            .text_color(colour(colours.fg_muted))
            .cursor_pointer()
            .hover(|it| {
                let it = it.text_color(colour(colours.fg));
                match lit {
                    Some(lit) => it.bg(lit),
                    None => it,
                }
            })
            .on_click(cx.listener(press))
            .children(ring(&focus, RADIUS_SM, 0., window, cx))
    }

    fn emoji(&self, now: Option<&str>, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let says = if now.is_some() { "app.userMenu.changeEmoji" } else { "app.userMenu.addEmoji" };
        let (muted, behind) = (colour(cx.colours().fg_muted), colour(cx.colours().bg_hover));
        let shown: AnyElement = match now {
            Some(emoji) => {
                let store = self.sessions.read(cx).config().s3_endpoint.clone();
                let side = px(EMOJI);
                kept_picture(emoji, side, &|id| added(id, side, &store))().into_any_element()
            }
            None => icon(icon::FACE_SMILE).size(px(16.)).text_color(muted).into_any_element(),
        };
        let press = |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<_>| {
            this.pick_emoji(window, cx);
        };
        let button = Self::small("status-emoji", cx.t(says), Some(behind), press, window, cx)
            .aria_expanded(self.picker.is_some())
            .size(px(30.))
            .flex()
            .items_center()
            .justify_center()
            .child(placed(&self.emoji_button))
            .child(shown);
        let clear = (now.is_some() && self.editing.is_some()).then(|| {
            let press =
                |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                    this.set_emoji(None, cx);
                    // What was pressed is gone.
                    this.go_on(window, cx);
                };
            let says = cx.t("app.userMenu.removeEmoji");
            Self::small("no-status-emoji", says, None, press, window, cx)
                .px(px(4.))
                .py(px(2.))
                .child(sign_in_line(icon::XMARK, 11., muted))
        });
        div().flex_none().ml(px(-7.)).flex().items_center().child(button).children(clear)
    }

    fn status(&self, profile: &Profile, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let row = div().mt(px(4.)).relative().flex().items_center().gap(px(2.));
        let row = row.track_focus(&self.row_focus).child(placed(&self.row));
        if let Some(Editing { words, emoji }) = &self.editing {
            let colours = cx.colours();
            let words = div()
                .flex_1()
                .min_w_0()
                .border_1()
                .border_color(colour(colours.accent))
                .rounded(px(RADIUS_SM))
                .bg(colour(colours.bg_base))
                .text_color(colour(colours.fg))
                .when(self.is_saving, |it| it.opacity(0.65))
                .child(words.clone())
                .named("status-words");
            return row.child(self.emoji(emoji.as_deref(), window, cx)).child(words);
        }
        let emoji = self.emoji(profile.custom_status_emoji.as_deref(), window, cx);
        let has_any = profile.custom_status.is_some() || profile.custom_status_emoji.is_some();
        let shown = profile.custom_status.clone().map(SharedString::from);
        let is_empty = shown.is_none();
        let shown = shown.unwrap_or_else(|| cx.t("app.userMenu.setStatus"));
        let (front, behind) = (colour(cx.colours().fg), colour(cx.colours().bg_hover));
        let press = |this: &mut Self, _: &ClickEvent, window: &mut Window, cx: &mut Context<_>| {
            this.edit(window, cx);
        };
        let says = cx.t("app.userMenu.changeStatus");
        let words = Self::small("status", says, Some(behind), press, window, cx)
            .aria_label(shown.clone())
            .min_w_0()
            .px(px(6.))
            .py(px(2.))
            .text_size(px(TEXT_MD))
            .when(!is_empty, |it| it.text_color(front))
            .child(div().truncate().child(text(shown)));
        let clear = has_any.then(|| {
            let press =
                |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.save("", None, cx);
                };
            let muted = colour(cx.colours().fg_muted);
            Self::small("clear-status", cx.t("app.userMenu.clear"), None, press, window, cx)
                .aria_label(cx.t("app.userMenu.clearStatus"))
                .flex_none()
                .px(px(6.))
                .py(px(2.))
                .child(sign_in_line(icon::XMARK, TEXT_SM, muted))
        });
        row.child(emoji).child(words).children(clear)
    }

    fn top(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let store = self.sessions.read(cx).config().s3_endpoint.clone();
        let profile = self.profile(cx);
        let home = self.home.read(cx);
        let me = home.directory().me();
        let status = home.directory().status(me);
        let face = home.picture(me, px(PICTURE), &store);
        let face = avatar(me, profile.username.clone(), face, px(PICTURE));
        let colours = cx.colours();
        let how = Signed {
            side: PICTURE,
            mark: Mark::Menu,
            sign: sign_of(status, colours),
            opacity: 1.,
            behind: Behind { shade: colour(colours.bg_elevated), under: None },
        };
        let (muted, danger) = (colour(colours.fg_muted), colour(colours.danger_text));
        let face = with_sign(face, how, move |cx| status_words(status, None, cx), cx);
        let name = div()
            .truncate()
            .text_size(px(TEXT_LG))
            .line_height(relative(1.2))
            .font_weight(FontWeight::BOLD)
            .child(text(profile.name().to_owned()));
        let username = profile.display_name.as_ref().map(|_| {
            let name = div().truncate().text_size(px(TEXT_MD)).text_color(muted);
            name.child(text(profile.username.clone()))
        });
        let trouble = self.trouble.clone().map(|trouble| {
            div()
                .id("trouble")
                .named("status-trouble")
                .role(Role::Alert)
                .aria_label(trouble.clone())
                .mt(px(4.))
                .text_size(px(TEXT_SM))
                .text_color(danger)
                .child(text(trouble))
        });
        let names = div().flex_1().min_w_0().child(name).children(username);
        let names = names.child(self.status(&profile, window, cx)).children(trouble);
        div().flex().items_center().gap(px(12.)).child(face).child(names)
    }

    fn item(
        id: &'static str,
        path: &'static str,
        label: SharedString,
        is_danger: bool,
        press: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let focus = own_focus(id.into(), window, cx).tab_stop(true);
        let colours = cx.colours();
        let front = colour(if is_danger { colours.danger_text } else { colours.fg });
        div()
            .id(id)
            .named(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&focus)
            .relative()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(RADIUS_SM))
            .text_color(front)
            .cursor_pointer()
            .hover(|it| it.bg(colour(colours.bg_hover)))
            .on_click(cx.listener(press))
            .child(icon(path).size(px(16.)).text_color(front))
            .child(text(label))
            .children(ring(&focus, RADIUS_SM, 0., window, cx))
    }
}

impl Render for UserMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let top = self.top(window, cx);
        let copy = |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            let me = this.home.read(cx).directory().me();
            cx.write_to_clipboard(ClipboardItem::new_string(me.to_string()));
            cx.emit(DismissEvent);
        };
        let leave = |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            cx.emit(DismissEvent);
            this.sessions.update(cx, |sessions, cx| sessions.log_out(cx));
        };
        let label = cx.t("common.copyId.user");
        let copy = Self::item("copy-id", icon::ID_CARD, label, false, copy, window, cx);
        let label = cx.t("app.userMenu.logOut");
        let leave = Self::item("log-out", icon::RIGHT_FROM_BRACKET, label, true, leave, window, cx);
        let picker = self.picker.as_ref();
        let picker = picker.map(|open| emoji_picker::beside(self.emoji_button.get(), open, window));
        let colours = cx.colours();
        let items = div()
            .mt(px(12.))
            .pt(px(8.))
            .border_t_1()
            .border_color(colour(colours.border_dark))
            .flex()
            .flex_col()
            .child(copy)
            .child(leave);
        let this = cx.weak_entity();
        let presses = canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                window.on_mouse_event(move |press: &MouseDownEvent, phase, _, cx| {
                    if phase.capture() {
                        // Gone with the menu.
                        let _ = this.update(cx, |this, cx| this.pressed(press.position, cx));
                    }
                });
            },
        );
        let menu = div()
            .id("user-menu")
            .named("user-menu")
            .role(Role::Dialog)
            .aria_label(cx.t("app.userMenu.yourAccount"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .occlude()
            .w(px(WIDTH).min(window.viewport_size().width - px(2. * MARGIN)))
            .p(px(12.))
            .border_1()
            .border_color(colour(colours.border_dark))
            .rounded(px(RADIUS_LG))
            .bg(colour(colours.bg_elevated))
            .text_color(colour(colours.fg))
            .text_size(px(TEXT))
            .shadow(lifted(colours))
            .child(placed(&self.bounds))
            .child(top)
            .child(items)
            .child(presses)
            .children(picker)
            .with_animation(
                "comes",
                Animation::new(Duration::from_secs_f32(DURATION_BASE / 1000.))
                    .with_easing(ease_out),
                |it, done| it.opacity(done).top(px(4. * (1. - done))),
            );
        let over = anchored()
            .attach(self.opener.get(), Anchor::TopLeft)
            .anchor(Anchor::BottomLeft)
            .offset(point(px(0.), px(-MARGIN)))
            .snap_to_window_with_margin(px(MARGIN));
        deferred(over.child(div().relative().child(menu))).with_priority(1)
    }
}
