//! A video that goes on away from its message (`FloatingVideo.jsx`): in a corner of the page once its chat's left, or in a
//! window of its own. There's one at a time, as only one plays. Its message has it back once it's seen again.

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, Bounds, ClickEvent, Context, DispatchPhase, Div, Entity, EntityId,
    FontWeight, Global, Hitbox, HitboxBehavior, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Render, Role, SharedString, Stateful, WeakEntity, Window, canvas,
    div, point, prelude::*, px, relative,
};
use voicaw_client::pages::Route;
use voicaw_client::server::News;
use voicaw_client::settings::Corner;
use voicaw_client::theme::HEADER_HEIGHT;

use super::{Film, Spot, window};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clip::{Clip, Place};
use crate::look::Looks;
use crate::named::Named;
use crate::pages::{self, Pages};
use crate::ui::{colour, falls, icon, placed, text, tip, under_pointer};
use crate::video::Plays;

const WIDEST: f32 = 320.;
const HIGHEST: f32 = 240.;
const NARROWEST: f32 = 120.;
const MARGIN: Pixels = px(16.);
/// Moved less than this, it was pressed, not dragged.
const DRAGS: f64 = 6.;
/// How many deleted messages are remembered.
const GONE: usize = 500;

/// The message it's from.
#[derive(Clone)]
pub struct Origin {
    pub route: Route,
    pub chat: SharedString,
    /// None if it isn't stored yet.
    pub message: Option<i64>,
}

/// What goes on away from its message.
pub struct Going {
    pub film: Entity<Film>,
    pub file: Place,
    pub shape: Option<(u32, u32)>,
    pub origin: Option<Origin>,
}

/// Messages' ids are only different within a kind.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Direct,
    Group,
    Guild,
    Bot,
}

impl Kind {
    fn of(route: &Route) -> Option<Self> {
        Some(match route {
            Route::Direct(_) | Route::Notes => Self::Direct,
            Route::Group(_) => Self::Group,
            Route::Guild { .. } => Self::Guild,
            Route::Bot(_) => Self::Bot,
            Route::Friends | Route::Settings => return None,
        })
    }
}

#[derive(Debug, PartialEq)]
enum Gone {
    Message(Kind, i64),
    Chat(Route),
}

impl Gone {
    fn is_of(&self, origin: &Origin) -> bool {
        match self {
            Self::Message(kind, id) => {
                Kind::of(&origin.route) == Some(*kind) && origin.message == Some(*id)
            }
            Self::Chat(route) => origin.route == *route,
        }
    }
}

struct Dragged {
    from: Point<Pixels>,
    was_at: Bounds<Pixels>,
    /// Its top left corner by now, once it's moved.
    at: Option<Point<Pixels>>,
}

/// To be observed. It's also what's in the corner.
pub struct Away {
    going: Option<Going>,
    window: Option<AnyWindowHandle>,
    /// What messages show of videos, in the order they were made.
    clips: Vec<(EntityId, WeakEntity<Clip>, Place)>,
    /// The newest last. A message that's deleted goes like one that was left, and its video mustn't go on.
    gone: VecDeque<Gone>,
    room: Rc<Cell<Bounds<Pixels>>>,
    place: Rc<Cell<Bounds<Pixels>>>,
    dragged: Option<Dragged>,
}

struct Shared(Entity<Away>);
impl Global for Shared {}

impl Away {
    /// The one there is.
    pub fn of(cx: &mut App) -> Entity<Self> {
        if let Some(Shared(away)) = cx.try_global() {
            return away.clone();
        }
        let pages = Pages::of(cx);
        let away = cx.new(|cx| {
            // Another one was started.
            cx.observe_global::<Plays>(|this: &mut Self, cx| {
                let is_other = |it: &Going| !it.film.read(cx).is_the_one(cx);
                if this.going.as_ref().is_some_and(is_other) {
                    this.close(cx);
                }
            })
            .detach();
            cx.observe(&pages, |this, pages, cx| {
                // They've logged out.
                if pages.read(cx).now().is_none() {
                    this.close(cx);
                }
            })
            .detach();
            Self {
                going: None,
                window: None,
                clips: Vec::new(),
                gone: VecDeque::new(),
                room: Rc::default(),
                place: Rc::default(),
                dragged: None,
            }
        });
        cx.set_global(Shared(away.clone()));
        away
    }

    /// What a message shows of it, if it's that file.
    pub fn film_of(&self, file: &Place) -> Option<&Entity<Film>> {
        self.going.as_ref().filter(|it| it.file == *file).map(|it| &it.film)
    }

    /// A message shows that one from now on. If it goes on in the corner, it's back in its message.
    pub fn came(
        &mut self,
        clip: WeakEntity<Clip>,
        file: Place,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Film>> {
        let film = self.film_of(&file).cloned();
        self.clips.push((clip.entity_id(), clip, file));
        if film.as_ref().is_some_and(|film| film.read(cx).spot() == Spot::Corner) {
            self.back(cx);
        }
        film
    }

    /// Its message is gone from the screen. While it plays it goes on, unless they don't want that.
    pub fn left(&mut self, clip: EntityId, going: Going, cx: &mut Context<Self>) {
        let later = self.clips.iter().skip_while(|(id, ..)| *id != clip).skip(1);
        let mut later = later.filter(|(.., file)| *file == going.file);
        // The message is only shown anew, as when it was edited.
        let anew = later.find_map(|(_, clip, _)| clip.upgrade());
        self.clips.retain(|(id, one, _)| *id != clip && one.upgrade().is_some());
        let film = going.film.read(cx);
        if film.spot() != Spot::Message || !film.is_playing(cx) {
            return;
        }
        if let Some(anew) = anew {
            return anew.update(cx, |clip, cx| clip.take(going.film, cx));
        }
        let is_in = Pages::of(cx).read(cx).now().is_some();
        if is_in && cx.settings().pip.on_leave {
            self.goes(going, Spot::Corner, cx);
        }
    }

    /// Into the corner, or a window.
    pub fn goes(&mut self, going: Going, to: Spot, cx: &mut Context<Self>) {
        let is_gone =
            |origin: &Origin| to == Spot::Corner && self.gone.iter().any(|it| it.is_of(origin));
        if going.origin.as_ref().is_some_and(is_gone) {
            return;
        }
        if self.going.as_ref().is_some_and(|now| now.film != going.film) {
            self.close(cx);
        }
        let film = going.film.clone();
        self.going = Some(going);
        film.update(cx, |film, cx| film.goes_to(to, cx));
        if to == Spot::Window {
            self.open_window(film, cx);
        }
        cx.notify();
    }

    fn open_window(&mut self, film: Entity<Film>, cx: &mut Context<Self>) {
        let opened = window::open(film.clone(), cx);
        cx.spawn(async move |this, cx| {
            let window = opened.await;
            // It may have been brought back before it was there.
            let is_wanted = this.update(cx, |this, cx| {
                let is_it = this.going.as_ref().is_some_and(|it| it.film == film);
                if !is_it || this.window.is_some() || film.read(cx).spot() != Spot::Window {
                    return false;
                }
                match &window {
                    Ok(window) => this.window = Some(*window),
                    Err(_) => this.bring_back(cx),
                }
                true
            });
            if let Ok(window) = window
                && !is_wanted.unwrap_or(false)
            {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
    }

    fn close_window(&mut self, cx: &mut App) {
        if let Some(window) = self.window.take() {
            // Not while it's being drawn. It may be closed already.
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            });
        }
    }

    /// To its message, which shows it already.
    pub fn back(&mut self, cx: &mut Context<Self>) {
        if let Some(going) = self.going.take() {
            going.film.update(cx, |film, cx| film.goes_to(Spot::Message, cx));
            self.close_window(cx);
            self.dragged = None;
            cx.notify();
        }
    }

    /// To its message if that's on the page, or else into the corner.
    pub fn bring_back(&mut self, cx: &mut Context<Self>) {
        let Some(going) = &self.going else { return };
        let mut clips = self.clips.iter().filter(|(.., file)| *file == going.file);
        if clips.any(|(_, clip, _)| clip.upgrade().is_some()) {
            return self.back(cx);
        }
        going.film.update(cx, |film, cx| film.goes_to(Spot::Corner, cx));
        self.close_window(cx);
        cx.notify();
    }

    /// Stops it.
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(going) = &self.going {
            going.film.update(cx, Film::stop);
            self.back(cx);
        }
    }

    fn is_gone(&mut self, gone: Gone, cx: &mut Context<Self>) {
        let going = self.going.as_ref().and_then(|it| it.origin.as_ref());
        if going.is_some_and(|origin| gone.is_of(origin)) {
            self.close(cx);
        }
        if !self.gone.contains(&gone) {
            self.gone.push_back(gone);
        }
        if self.gone.len() > GONE {
            self.gone.pop_front();
        }
    }

    /// By them, on this device. The others are heard of.
    pub fn message_deleted(&mut self, of: &Route, message: i64, cx: &mut Context<Self>) {
        if let Some(kind) = Kind::of(of) {
            self.is_gone(Gone::Message(kind, message), cx);
        }
    }

    pub fn chat_deleted(&mut self, chat: Route, cx: &mut Context<Self>) {
        self.is_gone(Gone::Chat(chat), cx);
    }

    /// Whatever the server tells, before the chats hear of it.
    pub fn hear(&mut self, news: &News, cx: &mut Context<Self>) {
        let News::Event { kind, body } = news else { return };
        let kind = match &**kind {
            "delete_dm" => Kind::Direct,
            "group_dm_message_delete" => Kind::Group,
            "guild_message_delete" => Kind::Guild,
            "bot_dm_message_delete" => Kind::Bot,
            _ => return,
        };
        if let Some(id) = body["messageId"].as_i64() {
            self.is_gone(Gone::Message(kind, id), cx);
        }
    }

    fn press(&mut self, event: &MouseDownEvent) {
        let (from, was_at) = (event.position, self.place.get());
        self.dragged = Some(Dragged { from, was_at, at: None });
    }

    /// Whether it's dragged.
    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        // Let go where nobody told us.
        if event.pressed_button != Some(MouseButton::Left) {
            self.let_go(cx);
            return false;
        }
        let room = self.room.get();
        let Some(dragged) = &mut self.dragged else { return false };
        let by = event.position - dragged.from;
        if dragged.at.is_none() && by.magnitude() < DRAGS {
            return false;
        }
        let to = dragged.was_at.origin + by;
        let last =
            room.bottom_right() - point(dragged.was_at.size.width, dragged.was_at.size.height);
        dragged.at = Some(to.min(&last).max(&room.origin));
        cx.notify();
        true
    }

    /// Into the nearest corner. Whether it was dragged.
    fn let_go(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(Dragged { was_at, at: Some(at), .. }) = self.dragged.take() else { return false };
        let (middle, room) = (Bounds::new(at, was_at.size).center(), self.room.get().center());
        let corner = Corner::of(middle.x < room.x, middle.y < room.y);
        cx.change_settings(|settings| settings.pip.corner = corner);
        cx.notify();
        true
    }

    fn bar(&self, going: &Going, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let colours = cx.colours();
        let name = going.film.read(cx).name().clone();
        let line = |words: SharedString| div().truncate().child(text(words));
        let words = div()
            .flex_1()
            .min_w_0()
            .line_height(relative(1.2))
            .child(line(name).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD))
            .children(going.origin.as_ref().map(|it| {
                line(it.chat.clone()).text_size(px(11.)).text_color(colour(colours.fg_muted))
            }));
        let there = going.origin.clone().map(|Origin { route, message, .. }| {
            let sign = (icon::ARROW_RIGHT, "media.video.goToMessage");
            tool("to-message", sign, window, cx).on_click(
                move |_: &ClickEvent, _, cx| match message {
                    Some(message) => pages::go_to_message(route.clone(), message, cx),
                    None => pages::go(route.clone(), cx),
                },
            )
        });
        let sign = (icon::ARROW_UP_RIGHT_FROM_SQUARE, "media.video.popOut");
        let out = tool("corner-out", sign, window, cx).on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| {
                if let Some(going) = this.going.take() {
                    this.goes(going, Spot::Window, cx);
                }
            },
        ));
        let close = tool("corner-close", (icon::XMARK, "media.video.close"), window, cx)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx)));
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .py(px(2.))
            .pl(px(10.))
            .pr(px(4.))
            .child(words)
            .children(there)
            .child(out)
            .child(close)
    }
}

fn tool(
    id: &'static str,
    (path, label): (&'static str, &'static str),
    window: &mut Window,
    cx: &mut Context<Away>,
) -> Stateful<Div> {
    let focus = own_focus(id.into(), window, cx).tab_stop(true);
    let colours = cx.colours();
    let behind = colour(colours.bg_hover);
    div()
        .id(id)
        .named(id)
        .role(Role::Button)
        .aria_label(cx.t(label))
        .tooltip(tip(cx.t(label)))
        .track_focus(&focus)
        .relative()
        // It isn't dragged by it.
        .occlude()
        .flex_none()
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |it| it.bg(behind))
        .child(under_pointer())
        .child(icon(path).size(px(15.)).text_color(colour(colours.fg)))
        .children(ring(&focus, 6., 0., window, cx))
}

/// How large it is there: as wide as anything in the corner, and never higher than one of 4 to 3.
fn fitted(shape: Option<(u32, u32)>) -> (f32, f32) {
    let shape = shape.filter(|(width, height)| *width > 0 && *height > 0);
    let ratio = shape.map_or(16. / 9., |(width, height)| width as f32 / height as f32);
    if ratio >= WIDEST / HIGHEST {
        (WIDEST, (WIDEST / ratio).round())
    } else {
        ((HIGHEST * ratio).round().max(NARROWEST), HIGHEST)
    }
}

/// It's dragged by whatever of it isn't a button. Its first child, so that this hears of the mouse before what's in it.
fn drags(away: Entity<Away>) -> impl IntoElement {
    let listen = move |_: Bounds<Pixels>, area: Hitbox, window: &mut Window, _: &mut App| {
        let pressed = away.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            let is_it = event.button == MouseButton::Left && area.is_hovered(window);
            if phase == DispatchPhase::Bubble && is_it {
                pressed.update(cx, |away, _| away.press(event));
            }
        });
        let moved = away.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            let is_held = moved.read(cx).dragged.is_some();
            if phase == DispatchPhase::Capture
                && is_held
                && moved.update(cx, |away, cx| away.drag(event, cx))
            {
                cx.stop_propagation();
            }
        });
        let let_go = away.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            // It isn't a click on what's under it then.
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Left
                && let_go.update(cx, Away::let_go)
            {
                cx.stop_propagation();
            }
        });
    };
    canvas(|bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal), listen)
        .absolute()
        .inset_0()
}

impl Render for Away {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = div().absolute().inset_0().child(placed(&self.room));
        let is_here = |it: &&Going| {
            let film = it.film.read(cx);
            film.spot() == Spot::Corner && !film.is_full()
        };
        let Some(going) = self.going.as_ref().filter(is_here) else { return all };
        let film = going.film.clone();
        let colours = cx.colours();
        let (width, height) = fitted(going.shape.or(film.read(cx).shape(cx)));
        let top = px(HEADER_HEIGHT) + MARGIN;
        let to = self.dragged.as_ref().and_then(|it| it.at);
        let corner = div().absolute().w(px(width));
        let corner = match (to, cx.settings().pip.corner) {
            (Some(at), _) => {
                let at = at - self.room.get().origin;
                corner.left(at.x).top(at.y).cursor_grabbing()
            }
            (None, Corner::TopLeft) => corner.top(top).left(MARGIN),
            (None, Corner::TopRight) => corner.top(top).right(MARGIN),
            (None, Corner::BottomLeft) => corner.bottom(MARGIN).left(MARGIN),
            (None, Corner::BottomRight) => corner.bottom(MARGIN).right(MARGIN),
        };
        let label = cx.t_with("media.video.floatingLabel", &[("name", film.read(cx).name())]);
        all.child(
            corner
                .id("corner")
                .role(Role::Region)
                .aria_label(label)
                .occlude()
                .when(to.is_none(), |it| it.cursor_grab())
                .rounded(px(8.))
                .bg(colour(colours.popup))
                .text_color(colour(colours.fg))
                .shadow(vec![falls(colours.popup_shadow, 2., 8.)])
                .child(placed(&self.place))
                // Naming it would take it out of its corner.
                .child(div().absolute().inset_0().child(div().size_full().named("corner")))
                .child(drags(cx.entity()))
                .child(self.bar(going, window, cx))
                .child(div().w_full().h(px(height)).child(film)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_has_its_shape_in_the_corner() {
        assert_eq!(fitted(None), (320., 180.));
        assert_eq!(fitted(Some((0, 90))), (320., 180.));
        assert_eq!(fitted(Some((640, 480))), (320., 240.));
        assert_eq!(fitted(Some((1000, 1000))), (240., 240.));
        assert_eq!(fitted(Some((90, 1600))), (120., 240.));
        assert_eq!(fitted(Some((3200, 100))), (320., 10.));
    }

    #[test]
    fn it_knows_what_was_deleted() {
        let origin = |route, message| Origin { route, chat: "Ann".into(), message };
        let gone = Gone::Message(Kind::Direct, 7);
        assert!(gone.is_of(&origin(Route::Direct(1), Some(7))));
        assert!(gone.is_of(&origin(Route::Notes, Some(7))));
        assert!(!gone.is_of(&origin(Route::Group("g".to_owned()), Some(7))));
        assert!(!gone.is_of(&origin(Route::Direct(1), None)));
        assert!(Gone::Chat(Route::Bot(3)).is_of(&origin(Route::Bot(3), Some(7))));
    }
}
