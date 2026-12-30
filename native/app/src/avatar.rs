//! Somebody's picture (`Avatar.jsx`), or, if they have none or it doesn't load, the first letter of their username on a
//! colour of their own (`letterAvatar.js`).

use gpui::{
    AnyElement, FontWeight, ImageSource, ObjectFit, Pixels, StyledImage, div, img, prelude::*,
};
use voicaw_client::theme::Colour;

use crate::ui::{colour, text};

/// White can be read on all of them, in every theme.
const COLOURS: [u32; 12] = [
    0xe052_5bff,
    0xe06c_3cff,
    0xc98a_14ff,
    0x5f9e_32ff,
    0x22a0_6bff,
    0x1d9a_9aff,
    0x2f8f_d8ff,
    0x4f6f_e0ff,
    0x7a5a_e0ff,
    0xa54f_d0ff,
    0xd04f_a0ff,
    0x6b7a_8fff,
];

/// The same for somebody on every device, whatever they're called.
fn own_colour(person: i64) -> Colour {
    // FNV-1a.
    let hash = person
        .to_string()
        .bytes()
        .fold(0x811c_9dc5_u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193));
    Colour(COLOURS[hash as usize % COLOURS.len()])
}

fn letter(person: i64, username: &str, side: Pixels, radius: Pixels) -> AnyElement {
    let letter: String = username.chars().next().into_iter().flat_map(char::to_uppercase).collect();
    div()
        .size(side)
        .rounded(radius)
        .flex()
        .items_center()
        .justify_center()
        .bg(colour(own_colour(person)))
        .text_color(gpui::white())
        .text_size(side * (30. / 64.))
        .line_height(side)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text(letter))
        .into_any_element()
}

/// Round, `side` across.
pub fn avatar(
    person: i64,
    username: String,
    picture: Option<ImageSource>,
    side: Pixels,
) -> AnyElement {
    cornered(person, username, picture, side, side / 2.)
}

/// With corners of `radius`.
pub fn cornered(
    person: i64,
    username: String,
    picture: Option<ImageSource>,
    side: Pixels,
    radius: Pixels,
) -> AnyElement {
    match picture {
        None => letter(person, &username, side, radius),
        Some(picture) => img(picture)
            .size(side)
            .rounded(radius)
            .object_fit(ObjectFit::Cover)
            .with_fallback(move || letter(person, &username, side, radius))
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybodys_colour_is_the_one_todays_app_gives_them() {
        // letterAvatarColour of each.
        for (person, expected) in EXPECTED {
            assert_eq!(own_colour(person), Colour(expected), "{person}");
        }
    }

    const EXPECTED: [(i64, u32); 5] = [
        (1, 0x22a0_6bff),
        (2, 0xe06c_3cff),
        (7, 0x2f8f_d8ff),
        (42, 0x6b7a_8fff),
        (123_456, 0x2f8f_d8ff),
    ];
}
