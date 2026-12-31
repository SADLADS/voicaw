//! Dragging guilds and folders on the rail into another order, onto one another and out of folders (`hooks/useRailDrag.js`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, DispatchPhase, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Window, canvas, prelude::*,
};
use voicaw_client::encryption::random;
use voicaw_client::guilds::rail::{Item, Key, Landing, Row, dropped, landing};

use super::Rail;
use crate::look::Looks;

/// How far the pointer has to go before it's not a click.
const MOVES: f64 = 5.;

type Place = Rc<Cell<Bounds<Pixels>>>;

struct Held {
    key: Key,
    from: Point<Pixels>,
    now: Point<Pixels>,
    /// Once it's gone far enough.
    lands: Option<Landing>,
}

/// What's dragged, and where all of them are.
#[derive(Default)]
pub(super) struct Dragging {
    held: Option<Held>,
    /// A guild's row, or a folder's own.
    rows: RefCell<HashMap<Key, Place>>,
    /// All of a folder, its guilds too.
    folders: RefCell<HashMap<i64, Place>>,
    /// Something was dropped by the click that comes next, which isn't one.
    has_dropped: Rc<Cell<bool>>,
}

/// Where something would land beside a row, or on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Before,
    After,
    Onto,
}

/// How one row is drawn meanwhile.
#[derive(Clone)]
pub(super) struct Drawn {
    /// How far down it's been dragged.
    pub dragged: Option<f32>,
    /// This one or another is.
    pub is_going_on: bool,
    /// It would go into what's under it.
    pub is_joining: bool,
    pub mark: Option<Mark>,
    pub place: Place,
}

impl Dragging {
    /// Whether a click is one, and not the end of dragging something.
    pub fn is_click(&self) -> impl Fn() -> bool + use<> {
        let has_dropped = self.has_dropped.clone();
        move || !has_dropped.take()
    }

    /// Then nothing shows that the pointer's over it.
    pub fn is_going_on(&self) -> bool {
        self.lands().is_some()
    }

    fn lands(&self) -> Option<Landing> {
        self.held.as_ref()?.lands
    }

    /// It would go after all the others.
    pub fn is_at_end(&self) -> bool {
        self.lands() == Some(Landing::End)
    }

    pub fn folder_place(&self, folder: i64) -> Place {
        self.folders.borrow_mut().entry(folder).or_default().clone()
    }

    pub fn drawn(&self, key: Key) -> Drawn {
        let lands = self.lands();
        let mark = match lands {
            Some(Landing::Before(beside)) if beside == key => Some(Mark::Before),
            Some(Landing::After(beside)) if beside == key => Some(Mark::After),
            Some(Landing::Combine(guild)) if key == Key::Guild(guild) => Some(Mark::Onto),
            Some(Landing::Into { folder, .. }) if key == Key::Folder(folder) => Some(Mark::Onto),
            _ => None,
        };
        let held = self.held.as_ref().filter(|held| held.key == key && lands.is_some());
        Drawn {
            dragged: held.map(|held| f32::from(held.now.y - held.from.y)),
            is_going_on: self.is_going_on(),
            is_joining: matches!(lands, Some(Landing::Combine(_) | Landing::Into { .. })),
            mark,
            place: self.rows.borrow_mut().entry(key).or_default().clone(),
        }
    }

    /// Those that `key` could land beside, as they're drawn.
    fn rows(&self, items: &[Item], key: Key, is_open: impl Fn(i64) -> bool) -> Vec<Row> {
        let row = |key, is_inside, is_open, place: Option<&Place>| {
            let place = place?.get();
            let (top, bottom) = (place.top().into(), place.bottom().into());
            Some(Row { key, is_inside, is_open, top, bottom })
        };
        let (rows, folders) = (self.rows.borrow(), self.folders.borrow());
        let mut all = Vec::new();
        for item in items.iter().filter(|item| item.key() != key) {
            let Item::Folder(folder) = item else {
                all.extend(row(item.key(), false, false, rows.get(&item.key())));
                continue;
            };
            let is_open = is_open(folder.id);
            if matches!(key, Key::Folder(_)) {
                all.extend(row(item.key(), false, is_open, folders.get(&folder.id)));
                continue;
            }
            all.extend(row(item.key(), false, is_open, rows.get(&item.key())));
            if is_open {
                let inside = folder.guilds.iter().map(|id| Key::Guild(*id));
                let inside = inside.filter(|guild| *guild != key);
                all.extend(inside.filter_map(|guild| row(guild, true, false, rows.get(&guild))));
            }
        }
        all
    }
}

/// Another than their others: that's all it has to be.
fn new_folder_id() -> i64 {
    let bytes: [u8; 4] = random();
    1 + i64::from(u32::from_le_bytes(bytes) >> 1)
}

impl Rail {
    fn items(&self, cx: &App) -> Vec<Item> {
        self.home.as_ref().map_or_else(Vec::new, |home| home.read(cx).guilds().rail())
    }

    /// It may be to drag it.
    pub(super) fn press(&mut self, key: Key, at: Point<Pixels>, cx: &App) {
        self.dragging.has_dropped.set(false);
        let can = self.home.as_ref().is_some_and(|home| home.read(cx).guilds().all().len() > 1);
        self.dragging.held = can.then_some(Held { key, from: at, now: at, lands: None });
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(held) = &self.dragging.held else { return };
        // Let go where nobody told us.
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragging.held = None;
            return cx.notify();
        }
        let (key, was_dragged) = (held.key, held.lands.is_some());
        if !was_dragged && (event.position - held.from).magnitude() < MOVES {
            return;
        }
        let open = &cx.settings().open_folders;
        let rows = self.dragging.rows(&self.items(cx), key, |id| open.contains(&id));
        let lands = landing(&rows, event.position.y.into(), matches!(key, Key::Folder(_)));
        if let Some(held) = &mut self.dragging.held {
            (held.now, held.lands) = (event.position, Some(lands));
        }
        cx.notify();
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        let Some(Held { key, lands, .. }) = self.dragging.held.take() else { return };
        let Some(lands) = lands else { return };
        self.dragging.has_dropped.set(true);
        if let (Some(home), Some(items)) =
            (&self.home, dropped(&self.items(cx), key, lands, new_folder_id()))
        {
            home.update(cx, |home, cx| home.set_rail(&items, cx));
        }
        cx.notify();
    }

    /// Hears where the pointer goes, outside the rail too.
    pub(super) fn follow(cx: &Context<Self>) -> impl IntoElement + use<> {
        let rail = cx.entity();
        let listen = move |_: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let moved = rail.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && moved.read(cx).dragging.held.is_some() {
                    moved.update(cx, |rail, cx| rail.drag(event, cx));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    rail.update(cx, |rail, cx| rail.let_go(cx));
                }
            });
        };
        canvas(|_, _, _| {}, listen).absolute()
    }
}
