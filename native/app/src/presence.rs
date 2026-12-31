//! Whether somebody's here, on the corner of their picture (`StatusIcon.jsx`, `STATUS ICONS` in voicaw.css): a square on its
//! corner in the status's colour, or a phone. And what they say or do, in a line (`CustomStatus.jsx`, `ActivityLine.jsx`).

use gpui::{
    AnyElement, App, Div, FontWeight, Hsla, ImageSource, Pixels, Role, SharedString, Svg, div,
    prelude::*, px,
};
use voicaw_client::directory::{Activity, Directory, Profile, Status};
use voicaw_client::guilds::Guilds;
use voicaw_client::i18n::Piece;
use voicaw_client::theme::{Colour, Colours};

use crate::assets::icon;
use crate::look::Looks;
use crate::messages::kept_picture;
use crate::pictures::{Small, small};
use crate::ui::{colour, icon, text, tip, with_bold};

/// Which of the sizes there are.
#[derive(Clone, Copy)]
pub enum Mark {
    /// Over a chat.
    Tiny,
    /// Beside a name in a list.
    Small,
    /// Whoever's logged in.
    Large,
    /// The same, in their menu.
    Menu,
    /// On somebody's card.
    Card,
}

impl Mark {
    /// How far its middle is from the picture's right and bottom, and how wide it and the hole are.
    fn sizes(self) -> (f32, f32, f32) {
        match self {
            Self::Tiny => (4., 10., 16.),
            Self::Small => (5., 12., 18.),
            Self::Large => (5.5, 13., 19.),
            Self::Menu => (8., 16., 26.),
            Self::Card => (10., 20., 31.),
        }
    }

    fn icons(self) -> (&'static str, &'static str) {
        match self {
            Self::Tiny => (icon::STATUS_TINY, icon::STATUS_TINY_HOLE),
            Self::Small => (icon::STATUS_SMALL, icon::STATUS_SMALL_HOLE),
            Self::Large => (icon::STATUS_LARGE, icon::STATUS_LARGE_HOLE),
            Self::Menu | Self::Card => (icon::STATUS_MENU, icon::STATUS_MENU_HOLE),
        }
    }

    /// How wide and high a phone is instead, and how far from it the picture begins.
    fn phone(self) -> (f32, f32, f32) {
        match self {
            Self::Tiny => (8., 11., 2.),
            Self::Small | Self::Large => (10., 14., 2.),
            Self::Menu => (13., 17., 3.),
            Self::Card => (15., 20., 4.),
        }
    }
}

/// What's behind a picture, for the hole in it: the toolkit can't cut one.
#[derive(Clone)]
pub struct Behind {
    pub shade: Hsla,
    /// While the pointer's on what has this group.
    pub under: Option<(SharedString, Hsla)>,
}

pub enum Sign {
    Shape(Colour),
    Phone(Colour),
}

/// `colours`: of where it is.
pub fn sign_of(status: Status, colours: &Colours) -> Sign {
    match status {
        Status::Online => Sign::Shape(colours.online),
        Status::Idle => Sign::Shape(colours.idle),
        Status::Offline => Sign::Shape(colours.border_light),
        Status::Mobile => Sign::Phone(colours.online),
    }
}

/// How a picture with a sign on its corner looks.
pub struct Signed {
    /// How wide the picture is.
    pub side: f32,
    pub mark: Mark,
    pub sign: Sign,
    /// Of the picture and the sign.
    pub opacity: f32,
    pub behind: Behind,
}

/// `says`: what the sign means.
pub fn with_sign(
    picture: AnyElement,
    how: Signed,
    says: impl Fn(&mut App) -> SharedString + 'static,
    cx: &mut App,
) -> Div {
    let Signed { side, mark, sign, opacity, behind } = how;
    let (middle, wide, hole) = mark.sizes();
    let placed = |width: f32, height: f32| {
        let (left, top) = (side - middle - width / 2., side - middle - height / 2.);
        div().absolute().left(px(left)).top(px(top)).w(px(width)).h(px(height))
    };
    let Behind { shade, under } = behind;
    let (cut, shown) = match sign {
        Sign::Shape(shade_of_it) => {
            let (shape, cut) = mark.icons();
            let cut = icon(cut).size_full().text_color(shade);
            let cut = match under {
                Some((group, shade)) => cut.group_hover(group, move |it| it.text_color(shade)),
                None => cut,
            };
            let shown = icon(shape).size_full().text_color(colour(shade_of_it));
            (placed(hole, hole).child(cut), placed(wide, wide).child(shown))
        }
        Sign::Phone(shade_of_it) => {
            let (wide, high, gap) = mark.phone();
            let cut = placed(wide + 2. * gap, high + 2. * gap).rounded(px(3.)).bg(shade);
            let cut = match under {
                Some((group, shade)) => cut.group_hover(group, move |it| it.bg(shade)),
                None => cut,
            };
            let phone =
                icon(icon::MOBILE_SCREEN_BUTTON).size_full().text_color(colour(shade_of_it));
            (cut, placed(high, high).child(phone))
        }
    };
    let label = says(cx);
    let shown = shown
        .id("status")
        .role(Role::Image)
        .aria_label(label)
        .opacity(opacity)
        // As it is by then: "5 minutes ago" goes on.
        .tooltip(move |window, cx| {
            let words = says(cx);
            tip(words)(window, cx)
        });
    let picture = div().size_full().opacity(opacity).child(picture);
    div().relative().flex_none().size(px(side)).child(picture).child(cut).child(shown)
}

/// The picture of an emoji somebody added, `side` across.
pub fn added(id: &str, side: Pixels, store: &str) -> ImageSource {
    small(Small::Stored(format!("{store}/emojis/{id}")), side)
}

/// What they say of themselves. None if they don't.
pub fn own_status(profile: &Profile, size: f32, store: &str) -> Option<Div> {
    let words = profile.custom_status.as_ref();
    let emoji = profile.custom_status_emoji.as_ref();
    if words.is_none() && emoji.is_none() {
        return None;
    }
    let side = px(size * 1.25);
    let emoji = emoji.map(|emoji| {
        let picture = kept_picture(emoji, side, &|id| added(id, side, store))();
        div().flex_none().mr(px(4.)).child(picture)
    });
    let words = words.map(|words| div().min_w_0().truncate().child(text(words.clone())));
    Some(div().min_w_0().flex().items_center().text_size(px(size)).children(emoji).children(words))
}

/// An icon as high as letters of `size`, in the room that every icon has beside them.
pub fn sign_in_line(path: &'static str, size: f32, shade: Hsla) -> Div {
    changing_sign_in_line(path, size, |it| it.text_color(shade))
}

/// One whose looks aren't always the same.
pub fn changing_sign_in_line(path: &'static str, size: f32, looks: impl FnOnce(Svg) -> Svg) -> Div {
    let place = div().flex_none().w(px(size * 1.25)).h(px(size)).flex();
    let place = place.items_center().justify_center();
    place.child(looks(icon(path).size(px(size * icon::wide(path)))))
}

/// What they're doing, "Playing **Hades**": the latest of it. `shade`: of its sign.
fn doing(activity: &Activity, size: f32, shade: Hsla, cx: &App) -> Div {
    line(sign_of_doing(activity.kind), &activity.line(cx.language()), size, shade)
}

/// `kind`: of an [`Activity`].
pub fn sign_of_doing(kind: i64) -> Option<&'static str> {
    match kind {
        1 => Some(icon::TOWER_BROADCAST),
        2 => Some(icon::MUSIC),
        3 => Some(icon::TV),
        // A bot's own words.
        4 => None,
        5 => Some(icon::TROPHY),
        _ => Some(icon::GAMEPAD),
    }
}

fn line(sign: Option<&'static str>, words: &[Piece], size: f32, shade: Hsla) -> Div {
    let sign = sign.map(|path| sign_in_line(path, size * 0.9, shade).mr(px(4.)));
    let words = with_bold(words, FontWeight::SEMIBOLD, None);
    let words = div().min_w_0().truncate().child(words);
    div().min_w_0().flex().items_center().text_size(px(size)).children(sign).child(words)
}

/// Whether there's a line of [`doing_now`].
pub fn is_doing(person: i64, directory: &Directory, guilds: &Guilds) -> bool {
    guilds.stream_of(person).is_some() || !directory.activities(person).is_empty()
}

/// That they share their screen in a guild, or else what they're doing. `shades`: of the sign, as it is and for a share.
pub fn doing_now(
    person: i64,
    directory: &Directory,
    guilds: &Guilds,
    size: f32,
    shades: (Hsla, Colour),
    cx: &App,
) -> Option<Div> {
    let Some(stream) = guilds.stream_of(person) else {
        return directory.activities(person).first().map(|it| doing(it, size, shades.0, cx));
    };
    let unknown = cx.t("activities.unknownChannel");
    let channel = Some(stream.channel_name.as_str()).filter(|name| !name.is_empty());
    let values = [("channel", &channel.unwrap_or(&unknown) as &dyn std::fmt::Display)];
    let words = cx.language().pieces("activities.streamingIn", None, &values);
    Some(line(Some(icon::TOWER_BROADCAST), &words, size, colour(shades.1)))
}

/// "Online", or "Last seen 5 minutes ago".
pub fn status_words(status: Status, last_online: Option<i64>, cx: &App) -> SharedString {
    match (status, last_online) {
        (Status::Online, _) => cx.t("app.presence.online"),
        (Status::Mobile, _) => cx.t("app.presence.mobile"),
        (Status::Idle, _) => cx.t("app.presence.idle"),
        (Status::Offline, Some(at)) => cx.dates().last_seen(at, crate::clock::now() / 1000).into(),
        (Status::Offline, None) => cx.t("app.presence.offline"),
    }
}
