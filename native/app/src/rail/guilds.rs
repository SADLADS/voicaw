//! The guilds on the rail, some of them in folders (`Sidebar.jsx`).

use std::time::Duration;

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, FocusHandle, Hsla, Role, SharedString,
    Stateful, Window, div, prelude::*, px,
};
use voicaw_client::guilds::rail::{Folder, Item};
use voicaw_client::guilds::{Guild, Talking};
use voicaw_client::pages::Route;
use voicaw_client::theme::{Colour, DURATION_FAST, RADIUS_LG};

use super::{Rail, corner_sign, item, under};
use crate::assets::icon;
use crate::button::{own_focus, ring};
use crate::clock::now;
use crate::directs::badge;
use crate::guild_icon::{Look, guild_icon};
use crate::look::Looks;
use crate::named::Named;
use crate::pages::go;
use crate::ui::{Moves, colour, icon, moving, tip};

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
    id: SharedString,
    label: SharedString,
    signs: Signs,
    /// Its mentions are, at Christmas.
    is_gold: bool,
}

impl Rail {
    pub(super) fn guilds(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let home = self.home.clone()?;
        let there = home.read(cx).guilds();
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
        let mut all = div().w_full().flex().flex_col().gap(px(GAP)).py(px(GAP));
        for (at, (folder, guilds)) in items.into_iter().enumerate() {
            all = match folder {
                Some((folder, name)) => {
                    let is_open = folders.contains(&folder.id);
                    all.child(self.folder((&folder, name), is_open, &guilds, &store, window, cx))
                }
                None => all.children(guilds.iter().map(|(guild, signs)| {
                    Self::guild(guild, *signs, !at.is_multiple_of(2), &store, window, cx)
                })),
            };
        }
        let line = div().flex_none().w(px(32.)).h(px(2.)).my(px(4.)).mx_auto().rounded(px(1.));
        let line = line.bg(colour(cx.side_colours().border_dark));
        Some(div().w_full().flex().flex_col().child(line).child(all))
    }

    fn guild(
        guild: &Guild,
        signs: Signs,
        is_gold: bool,
        store: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let id = guild.id;
        let tile = Tile {
            id: format!("guild {id}").into(),
            label: guild.name.clone().into(),
            signs,
            is_gold,
        };
        let colours = cx.side_colours();
        let shades = (colour(colours.fg), colour(colours.bg_elevated));
        let name = guild.name.clone();
        tile.draw(window, cx, |face, corner, _, _| {
            let look = Look { side: SIDE, corner, letters: 15., shades };
            face.named_as(|| format!("guild {name}"))
                .role(Role::Link)
                // Where they are already, nothing happens.
                .when(!signs.is_open, |it| {
                    it.on_click(move |_, _, cx| {
                        go(Route::Guild { guild: id, channel: None }, cx);
                    })
                })
                .child(guild_icon(guild, look, store))
        })
    }

    /// Closed, it stands for its guilds. Open, they're under it.
    fn folder(
        &self,
        (folder, name): (&Folder, String),
        is_open: bool,
        guilds: &[(Guild, Signs)],
        store: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let colours = cx.side_colours();
        let own = folder.color.map(|own| colour(Colour(own << 8 | 0xff)));
        let muted = own.unwrap_or(colour(colours.fg_muted));
        let elevated = colour(colours.bg_elevated);
        let all = guilds.iter().map(|(_, signs)| *signs);
        let signs = if is_open { Signs::default() } else { all.fold(Signs::default(), Signs::and) };
        let id = folder.id;
        let tile = Tile {
            id: format!("folder {id}").into(),
            label: name.clone().into(),
            signs,
            is_gold: false,
        };
        let top = tile.draw(window, cx, |face, _, is_under, cx| {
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
        if !is_open {
            return place.child(top);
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
            .map(|(guild, signs)| Self::guild(guild, *signs, false, store, window, cx))
            .collect();
        place.child(behind).child(top).children(inside)
    }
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
    /// `fills` is given the face with its corners, and whether the pointer's over it.
    fn draw(
        self,
        window: &mut Window,
        cx: &mut App,
        fills: impl FnOnce(Stateful<Div>, f32, bool, &mut App) -> Stateful<Div>,
    ) -> Stateful<Div> {
        const MOVES: Moves = Moves {
            lasts: Duration::from_millis(DURATION_FAST as u64),
            ease: [0.23, 1., 0.32, 1.],
        };
        let Self { id, label, signs, is_gold } = self;
        let of = label.clone();
        let key = |what: u64| ElementId::NamedInteger(format!("{id} face").into(), what);
        let under: Entity<bool> = under(id.clone(), window, cx);
        let is_under = *under.read(cx);
        let corner = if is_under || signs.is_open { RADIUS_LG } else { CORNER };
        let corner = moving(key(0), corner, MOVES, window, cx);
        let focus: FocusHandle = own_focus(key(1), window, cx).tab_stop(true);
        let face = div()
            .id(key(2))
            .aria_label(label.clone())
            .tooltip(tip(label))
            .track_focus(&focus)
            .relative()
            .size(px(SIDE))
            .rounded(px(corner))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer();
        let face = fills(face, corner, is_under, cx).children(ring(&focus, corner, 0., window, cx));
        item(id, (signs.is_unread, signs.is_open), &under, window, cx)
            .flex_none()
            .child(face)
            .children(speaker(signs, &of, cx))
            .children((signs.mentions > 0).then(|| mentions(signs.mentions, &of, is_gold, cx)))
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
