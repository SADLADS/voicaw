//! What a call's panel and a voice channel's page have alike: whose cameras are seen there, which is large, how loud somebody is,
//! and the keys for all that (`useVolumeMenu.js`, `useCameraFocus.js`).

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClickEvent, Context, Corners, Div, Entity, FocusHandle, Focusable, KeystrokeEvent,
    MouseButton, MouseDownEvent, Pixels, Role, SharedString, Stateful, Toggled, Window, prelude::*,
    px,
};
use voicaw_call::What;

use super::room::{self, Now};
use super::show::Show;
use super::stage::{Spot, StageView};
use super::volume::VolumeMenu;
use super::{Calling, streams};
use crate::button::ring;
use crate::frame::Frame;
use crate::full::Leave;
use crate::home::Home;
use crate::look::Looks;
use crate::ui::{placed, tip};
use crate::{menu, message_box};

pub struct People {
    home: Entity<Home>,
    calling: Entity<Calling>,
    /// Of those who can be pressed.
    others: HashMap<i64, Other>,
    /// Somebody's.
    menu: Option<(i64, Entity<VolumeMenu>)>,
    /// Where cameras are in place of pictures, by whose.
    pub cameras: HashMap<i64, Entity<Show>>,
    pub stage: Option<Entity<StageView>>,
    /// A screen that's watched while a camera is large.
    pub small: Option<(String, Entity<Show>)>,
}

#[derive(Clone)]
struct Other {
    focus: FocusHandle,
    place: Rc<Cell<Bounds<Pixels>>>,
}

/// Whatever shows them.
pub trait HasPeople: Sized + 'static {
    fn people(&mut self) -> &mut People;
}

/// `now`, once we're connected.
pub fn connected(now: Option<&Now>) -> Option<&Now> {
    now.filter(|now| now.stage == room::Stage::Connected)
}

impl People {
    pub fn new<V: HasPeople>(
        home: Entity<Home>,
        calling: Entity<Calling>,
        cx: &mut Context<V>,
    ) -> Self {
        let id = cx.entity_id();
        cx.on_release(move |this, cx| {
            let people = this.people();
            people.leaves_full(cx);
            people.calling.update(cx, |calling, cx| calling.on_page(id, false, cx));
        })
        .detach();
        Self {
            home,
            calling,
            others: HashMap::new(),
            menu: None,
            cameras: HashMap::new(),
            stage: None,
            small: None,
        }
    }

    /// Something's different. `is_here`: we're in what's shown, and `now` is how that is; `inside`: who's in it.
    pub fn follow<V: HasPeople>(
        &mut self,
        inside: Vec<i64>,
        (is_here, now): (bool, Option<&Now>),
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        if self.menu.as_ref().is_some_and(|(who, _)| now.is_none() || !inside.contains(who)) {
            self.close_menu(window, cx);
        }
        self.others.retain(|id, _| inside.contains(id));
        for id in inside {
            self.others.entry(id).or_insert_with(|| {
                let focus = cx.focus_handle().tab_stop(true);
                Other { focus, place: Rc::default() }
            });
        }
        let id = cx.entity_id();
        self.calling.clone().update(cx, |calling, cx| calling.on_page(id, is_here, cx));
        self.shows(connected(now), window, cx);
    }

    /// What's to be seen of whom.
    fn shows(&mut self, now: Option<&Now>, window: &mut Window, cx: &mut App) {
        let looking = self.calling.read(cx).looking().clone();
        let is_large = looking.stage().is_some() && now.is_some();
        let is_here = is_large && !self.calling.read(cx).is_in_window();
        if is_here != self.stage.is_some() {
            self.leaves_full(cx);
            self.stage = is_here.then(|| {
                let (home, calling) = (self.home.clone(), self.calling.clone());
                cx.new(|cx| StageView::new(home, calling, Spot::Page, window, cx))
            });
        }
        let small = looking.watching().filter(|_| now.is_some() && looking.focused().is_some());
        if small != self.small.as_ref().map(|(who, _)| who.as_str()) {
            self.small = small.map(|who| (who.to_owned(), self.show(who, What::Screen, cx)));
        }
        let on: Vec<(i64, String)> = now
            .into_iter()
            .flat_map(Now::cameras)
            .filter(|who| looking.focused() != Some(who))
            .filter_map(|who| Some((who.parse().ok()?, who.to_owned())))
            .collect();
        self.cameras.retain(|id, _| on.iter().any(|(one, _)| one == id));
        for (id, who) in on {
            if !self.cameras.contains_key(&id) {
                let show = self.show(&who, What::Camera, cx);
                self.cameras.insert(id, show);
            }
        }
    }

    fn show(&self, who: &str, what: What, cx: &mut App) -> Entity<Show> {
        let calling = self.calling.clone();
        cx.new(|cx| {
            let mut show = Show::new(calling, (who.to_owned(), what), what == What::Camera, cx);
            show.set_corners(Corners::all(px(streams::ROUND)));
            show
        })
    }

    fn leaves_full(&self, cx: &mut App) {
        if let Some(stage) = self.stage.as_ref().filter(|it| it.read(cx).is_full()) {
            stage.update(cx, |_, cx| cx.emit(Leave));
        }
    }

    /// While a camera is large: Escape is everybody again, and left and right are the others'. `now`: once we're connected.
    pub fn key(
        &self,
        event: &KeystrokeEvent,
        now: Option<&Now>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let key = &event.keystroke;
        let held = key.modifiers;
        let is_typing = event.context_stack.iter().any(|it| it.contains(message_box::TYPING));
        let frame = window.root::<Frame>().flatten();
        // What's open has its own keys, and so has another window.
        let is_covered = frame.is_none_or(|frame| {
            let frame = frame.read(cx);
            frame.has_dialog() || frame.has_menu()
        });
        let is_elsewhere = !window.is_window_active() || is_covered || self.menu.is_some();
        if held.control || held.alt || held.platform || is_typing || is_elsewhere {
            return;
        }
        let Some(now) = now else { return };
        let looking = self.calling.read(cx).looking().clone();
        let Some(focused) = looking.focused() else { return };
        let on: Vec<_> = now.cameras().collect();
        let at = on.iter().position(|id| *id == focused).unwrap_or(0);
        let next = match key.key.as_str() {
            "escape" => None,
            "left" if on.len() > 1 => Some(on[(at + on.len() - 1) % on.len()]),
            "right" if on.len() > 1 => Some(on[(at + 1) % on.len()]),
            _ => return,
        };
        self.calling.update(cx, |calling, cx| calling.focus(next, cx));
    }

    pub fn menu(&self) -> Option<Entity<VolumeMenu>> {
        self.menu.as_ref().map(|(_, menu)| menu.clone())
    }

    fn open_menu<V: HasPeople>(
        &mut self,
        who: (i64, SharedString),
        by: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) {
        let person = who.0;
        let closes = |this: &mut V, menu: &_, window: &mut _, cx: &mut Context<V>| {
            let people = this.people();
            if people.menu.as_ref().is_some_and(|(_, open)| open == menu) {
                people.close_menu(window, cx);
                cx.notify();
            }
        };
        self.menu = Some((person, VolumeMenu::open(who, by, closes, window, cx)));
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut App) {
        let Some((person, menu)) = self.menu.take() else { return };
        if menu.focus_handle(cx).is_focused(window)
            && let Some(them) = self.others.get(&person)
        {
            window.focus(&them.focus, cx);
        }
    }

    /// Their camera's the large one.
    pub fn is_large(&self, id: i64, cx: &App) -> bool {
        self.calling.read(cx).looking().focused() == Some(id.to_string().as_str())
    }

    /// Their camera's shown, large or not.
    pub fn is_seen(&self, id: i64, cx: &App) -> bool {
        self.cameras.contains_key(&id) || self.is_large(id, cx)
    }

    /// While we're there: nobody sets how loud they are for themselves.
    pub fn can_press(&self, id: i64, cx: &App) -> bool {
        self.is_seen(id, cx) || id != self.home.read(cx).directory().me()
    }

    /// `one`, to be pressed: somebody else is how loud they are, and whose camera is on, ours too, is large from then on, or
    /// not any more. `round`: its corners; `has_tip`: it says so under the pointer.
    pub fn pressed<V: HasPeople>(
        &self,
        one: Stateful<Div>,
        (id, name): (i64, SharedString),
        (round, has_tip): (f32, bool),
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Stateful<Div> {
        let Some(Other { focus, place }) = self.others.get(&id) else { return one };
        let (is_large, is_seen) = (self.is_large(id, cx), self.is_seen(id, cx));
        let is_ours = id == self.home.read(cx).directory().me();
        let says = match is_seen {
            _ if is_large => cx.t("voice.camera.backToEveryone"),
            true if is_ours => cx.t("voice.camera.focusOwnHint"),
            true => cx.t_with("voice.camera.focusHint", &[("name", &name)]),
            false => cx.t_with("voice.userVolume.dialogLabel", &[("name", &name)]),
        };
        let (whose, by) = (name.clone(), place.clone());
        let at_pointer = cx.listener(move |this: &mut V, press: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            window.prevent_default();
            let at = menu::at(press.position);
            this.people().open_menu((id, whose.clone()), at, window, cx);
        });
        one.role(Role::Button)
            .aria_label(says.clone())
            .when(has_tip, |it| it.tooltip(tip(says)))
            .track_focus(focus)
            .cursor_pointer()
            .when(is_seen, |it| {
                it.aria_toggled(if is_large { Toggled::True } else { Toggled::False })
            })
            .on_click(cx.listener(move |this: &mut V, click: &ClickEvent, window, cx| {
                let people = this.people();
                // The first of two has made it large by now.
                match click.click_count() {
                    1 if is_seen => people.calling.update(cx, |calling, cx| {
                        let who = id.to_string();
                        calling.focus((!is_large).then_some(who.as_str()), cx);
                    }),
                    1 => people.open_menu((id, name.clone()), by.get(), window, cx),
                    2 if is_seen => {
                        if let Some(stage) = &people.stage {
                            stage.update(cx, |stage, cx| stage.toggle_full(window, cx));
                        }
                    }
                    _ => {}
                }
            }))
            .when(!is_ours, |it| it.on_mouse_down(MouseButton::Right, at_pointer))
            .child(placed(place))
            .children(ring(focus, round, 0., window, cx))
    }
}
