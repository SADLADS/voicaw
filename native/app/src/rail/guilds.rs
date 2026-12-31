//! The guilds on the rail, some of them in folders (`Sidebar.jsx`).

use gpui::{
    AnyElement, App, BoxShadow, Context, CursorStyle, Div, ElementId, Entity, FocusHandle, Hsla,
    MouseButton, MouseDownEvent, Pixels, Point, Role, SharedString, Stateful, Window, deferred,
    div, prelude::*, px,
};
use voicaw_client::guilds::rail::{Folder, Item, Key};
use voicaw_client::guilds::{Guild, Talking};
use voicaw_client::pages::Route;
use voicaw_client::theme::{Colour, RADIUS_LG};

use super::dragging::{Drawn, Mark};
use super::{FACE_MOVES, Marked, Rail, corner_sign, item, under};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clock::now;
use crate::directs::badge;
use crate::guild_icon::{Look, guild_icon};
use crate::guild_menus::{show_folder_menu, show_guild_menu};
use crate::look::Looks;
use crate::named::Named;
use crate::pages::go;
use crate::ui::{colour, falls, icon, moving, placed, tip};

const SIDE: f32 = 48.;
/// Between one and the next.
const GAP: f32 = 8.;
const CORNER: f32 = 16.;
/// How many a closed folder shows.
const SHOWN: usize = 4;

/// What there is to say about a guild, or about all of a closed folder's.
#[derive(Clone, Copy, Default)]
struct Signs {
    is_open: bool,
    is_unread: bool,
    mentions: u64,
    talking: Option<Talking>,
}

impl Signs {
    fn and(self, other: Self) -> Self {
        let talking = match (self.talking, other.talking) {
            (Some(Talking::Us), _) | (_, Some(Talking::Us)) => Some(Talking::Us),
            (one, other) => one.or(other),
        };
        Self {
            is_open: self.is_open || other.is_open,
            is_unread: self.is_unread || other.is_unread,
            mentions: self.mentions + other.mentions,
            talking,
        }
    }
}

/// One that's drawn.
struct Tile {
    key: Key,
    label: SharedString,
    signs: Signs,
    /// Its mentions are, at Christmas.
    is_gold: bool,
    drawn: Drawn,
    /// By a right click.
    menu: ShowMenu,
}

type ShowMenu = Box<dyn Fn(Point<Pixels>, &mut Window, &mut App)>;

/// How large it is by now, its corners, and whether the pointer's over it.
#[derive(Clone, Copy)]
struct Face {
    scale: f32,
    corner: f32,
    is_under: bool,
}

impl Rail {
    pub(super) fn guilds(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let there = self.home.as_ref()?.read(cx).shared_guilds();
        let there = there.borrow();
        let (items, open) = (there.rail(), &cx.settings().open_folders);
        if items.is_empty() {
            return None;
        }
        let (folders, at) = (open.clone(), now() / 1000);
        let is_here = match self.pages.read(cx).now() {
            Some(Route::Guild { guild, .. }) => Some(*guild),
            _ => None,
        };
        let known = |id: i64| {
            let signs = Signs {
                is_open: is_here == Some(id),
                is_unread: there.news(at).any(|it| it.guild == id),
                mentions: there.mentions(id),
                talking: there.talking(id),
            };
            Some((there.guild(id)?.clone(), signs))
        };
        // What's needed of each, as they're drawn with the window's own state.
        let items: Vec<_> = items
            .into_iter()
            .map(|item| match item {
                Item::Guild(id) => (None, known(id).into_iter().collect::<Vec<_>>()),
                Item::Folder(folder) => {
                    let name = there.folder_name(&folder);
                    let inside = folder.guilds.iter().filter_map(|id| known(*id)).collect();
                    (Some((folder, name)), inside)
                }
            })
            .collect();
        let store = self.sessions.read(cx).config().s3_endpoint.clone();
        let is_at_end = self.dragging.is_at_end();
        let mut all = div().relative().w_full().flex().flex_col().gap(px(GAP)).py(px(GAP));
        for (at, (folder, guilds)) in items.into_iter().enumerate() {
            all = match folder {
                Some((folder, name)) => {
                    let is_open = folders.contains(&folder.id);
                    all.child(self.folder((&folder, name), is_open, &guilds, &store, window, cx))
                }
                None => all.children(guilds.iter().map(|(guild, signs)| {
                    self.guild(guild, *signs, !at.is_multiple_of(2), &store, window, cx)
                })),
            };
        }
        let all = all.when(is_at_end, |it| it.pb(px(2. * GAP)).child(line_there(cx).bottom_0()));
        let line = div().flex_none().w(px(32.)).h(px(2.)).my(px(4.)).mx_auto().rounded(px(1.));
        let line = line.bg(colour(cx.side_colours().border_dark));
        Some(div().w_full().flex().flex_col().child(line).child(all))
    }

    fn guild(
        &self,
        guild: &Guild,
        signs: Signs,
        is_gold: bool,
        store: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = guild.id;
        let key = Key::Guild(id);
        let drawn = self.dragging.drawn(key);
        let menu: ShowMenu = Box::new(move |at, window, cx| show_guild_menu(id, at, window, cx));
        let dragged = drawn.dragged;
        let label = guild.name.clone().into();
        let tile = Tile { key, label, signs, is_gold, drawn, menu };
        let colours = cx.side_colours();
        let shades = (colour(colours.fg), colour(colours.bg_elevated));
        let (name, is_click) = (guild.name.clone(), self.dragging.is_click());
        let tile = tile.draw(window, cx, |face, Face { scale, corner, .. }, _| {
            let look = Look { side: SIDE * scale, corner, letters: 15. * scale, shades };
            face.named_as(|| format!("guild {name}"))
                .role(Role::Link)
                .on_click(move |_, _, cx| {
                    // Where they are already, nothing happens.
                    if is_click() && !signs.is_open {
                        go(Route::guild(id, None), cx);
                    }
                })
                .child(guild_icon(guild, look, store))
        });
        over_others(tile, dragged)
    }

    /// Closed, it stands for its guilds. Open, they're under it.
    fn folder(
        &self,
        (folder, name): (&Folder, String),
        is_open: bool,
        guilds: &[(Guild, Signs)],
        store: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colours = cx.side_colours();
        let own = folder.color.map(|own| colour(Colour(own << 8 | 0xff)));
        let muted = own.unwrap_or(colour(colours.fg_muted));
        let elevated = colour(colours.bg_elevated);
        let all = guilds.iter().map(|(_, signs)| *signs);
        let signs = if is_open { Signs::default() } else { all.fold(Signs::default(), Signs::and) };
        let (id, key) = (folder.id, Key::Folder(folder.id));
        let drawn = self.dragging.drawn(key);
        let dragged = drawn.dragged;
        let menu: ShowMenu = {
            let (folder, name) = (folder.clone(), name.clone());
            Box::new(move |at, window, cx| show_folder_menu(&folder, name.clone(), at, window, cx))
        };
        let label = name.clone().into();
        let tile = Tile { key, label, signs, is_gold: false, drawn, menu };
        let is_click = self.dragging.is_click();
        let top = tile.draw(window, cx, |face, Face { is_under, .. }, cx| {
            let behind = if is_open {
                gpui::transparent_black()
            } else if is_under {
                colour(colours.bg_elevated_hover)
            } else {
                elevated.blend(muted.opacity(0.3))
            };
            face.named_as(|| format!("folder {name}"))
                .role(Role::Button)
                .aria_expanded(is_open)
                .bg(behind)
                .on_click(move |_, _, cx| {
                    if !is_click() {
                        return;
                    }
                    cx.change_settings(|settings| {
                        if !settings.open_folders.remove(&id) {
                            settings.open_folders.insert(id);
                        }
                    });
                })
                .child(if is_open {
                    let shade = own.unwrap_or(colour(cx.side_colours().accent));
                    icon(icon::FOLDER).size(px(22.4)).text_color(shade).into_any_element()
                } else {
                    let shades = (colour(colours.fg), elevated);
                    few(guilds.iter().map(|(guild, _)| guild), shades, store)
                })
        });
        let place = div().relative().w_full().flex().flex_col().gap(px(GAP));
        let place = place.child(placed(&self.dragging.folder_place(id)));
        if !is_open {
            return over_others(place.child(top), dragged);
        }
        let behind = div()
            .absolute()
            .top(px(-4.))
            .bottom(px(-4.))
            .left(px((super::WIDTH - 56.) / 2.))
            .w(px(56.))
            .rounded(px(20.))
            .bg(muted.opacity(0.18));
        let inside: Vec<_> = guilds
            .iter()
            .map(|(guild, signs)| self.guild(guild, *signs, false, store, window, cx))
            .collect();
        over_others(place.child(behind).child(top).children(inside), dragged)
    }
}

/// So far from its place, over all the others.
fn over_others<E: IntoElement + Styled>(what: E, dragged: Option<f32>) -> AnyElement {
    match dragged {
        None => what.into_any_element(),
        Some(down) => deferred(what.top(px(down)).opacity(0.85)).into_any_element(),
    }
}

/// Where what's dragged would land.
fn line_there(cx: &App) -> Div {
    let line = div().absolute().left(px(16.)).right(px(16.)).h(px(3.)).rounded(px(2.));
    line.bg(colour(cx.side_colours().accent))
}

/// The first of a folder's, small.
fn few<'a>(
    guilds: impl Iterator<Item = &'a Guild>,
    shades: (Hsla, Hsla),
    store: &str,
) -> AnyElement {
    let look = Look { side: 16., corner: 8., letters: 6., shades };
    div()
        .w(px(36.))
        .flex()
        .flex_wrap()
        .gap(px(4.))
        .children(guilds.take(SHOWN).map(|guild| guild_icon(guild, look, store)))
        .into_any_element()
}

impl Tile {
    /// `fills` puts in its face what's shown there.
    fn draw(
        self,
        window: &mut Window,
        cx: &mut Context<Rail>,
        fills: impl FnOnce(Stateful<Div>, Face, &mut App) -> Stateful<Div>,
    ) -> Stateful<Div> {
        let Self { key, label, signs, is_gold, drawn, menu } = self;
        let id: SharedString = match key {
            Key::Guild(id) => format!("guild {id}").into(),
            Key::Folder(id) => format!("folder {id}").into(),
        };
        let part = |what: u64| ElementId::NamedInteger(format!("{id} face").into(), what);
        let under: Entity<bool> = under(id.clone(), window, cx);
        let is_onto = drawn.mark == Some(Mark::Onto);
        let is_dragged = drawn.dragged.is_some();
        // Small enough for the ring round what it would go into to be seen.
        let scale = if is_dragged && drawn.is_joining { 0.7 } else { 1. };
        let is_under = *under.read(cx) && !drawn.is_going_on;
        let is_round = !is_under && !signs.is_open && !is_onto;
        let corner = if is_round { CORNER } else { RADIUS_LG };
        let corner = moving(part(0), corner, FACE_MOVES, window, cx) * scale;
        let focus: FocusHandle = own_focus(part(1), window, cx).tab_stop(true);
        let accent = colour(cx.side_colours().accent);
        let face = div()
            .id(part(2))
            .aria_label(label.clone())
            .when(!drawn.is_going_on, |it| it.tooltip(tip(label.clone())))
            .track_focus(&focus)
            .relative()
            .size(px(SIDE * scale))
            .rounded(px(corner))
            .flex()
            .items_center()
            .justify_center()
            .cursor(if is_dragged { CursorStyle::ClosedHand } else { CursorStyle::PointingHand })
            .when(is_onto, |it| {
                let shadow = falls(cx.side_colours().shadow, 0., 0.);
                it.shadow(vec![BoxShadow { color: accent, spread_radius: px(3.), ..shadow }])
            });
        let face = fills(face, Face { scale, corner, is_under }, cx);
        let face = face.children(ring(&focus, corner, 0., window, cx));
        let is = (!is_dragged).then_some(Marked {
            is_unread: signs.is_unread,
            is_open: signs.is_open,
            is_under,
        });
        let line = match drawn.mark {
            Some(Mark::Before) => Some(line_there(cx).top(px(-6.))),
            Some(Mark::After) => Some(line_there(cx).bottom(px(-6.))),
            _ => None,
        };
        item(id, is, &under, window, cx)
            .flex_none()
            .h(px(SIDE))
            .items_center()
            .child(placed(&drawn.place))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |rail, press: &MouseDownEvent, _, cx| {
                    rail.press(key, press.position, cx);
                }),
            )
            .on_mouse_down(MouseButton::Right, move |press, window, cx| {
                menu(press.position, window, cx);
            })
            .child(face)
            .children(speaker(signs, &label, cx))
            .children((signs.mentions > 0).then(|| mentions(signs.mentions, &label, is_gold, cx)))
            .children(line)
    }
}

/// Somebody's in a voice channel there. A count of mentions takes its place, and it's over it then.
fn speaker(signs: Signs, of: &str, cx: &App) -> Option<impl IntoElement + use<>> {
    let colours = cx.side_colours();
    let (label, shade, behind) = match signs.talking? {
        Talking::Us => ("app.sidebar.inVoice", colours.bg_base, colours.online),
        Talking::Others => ("app.sidebar.othersInVoice", colours.fg_muted, colours.bg_elevated),
    };
    let sign = div()
        .named_as(|| format!("speaker of {of}"))
        .size(px(18.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(colour(behind))
        // As high as its letters: it's wider than it's high.
        .child(icon(icon::VOLUME_HIGH).size(px(11.25)).text_color(colour(shade)));
    let place = corner_sign(div(), colour(colours.bg_rail));
    let place = if signs.mentions > 0 { place.bottom_auto().top(px(-3.)) } else { place };
    Some(place.id("speaker").aria_label(cx.t(label)).child(sign))
}

fn mentions(count: u64, of: &str, is_gold: bool, cx: &App) -> impl IntoElement + use<> {
    let shown = if count > 99 { "99+".to_owned() } else { count.to_string() };
    corner_sign(div(), colour(cx.side_colours().bg_rail))
        .id("mentions")
        .aria_label(cx.t_count("app.sidebar.mentions", count, &[]))
        .child(div().named_as(|| format!("mentions of {of}")).child(badge(shown, 11., is_gold, cx)))
}
