//! A parser for the compound text encoding used by the X Input Method protocol.
//!
//! Currently only support utf8 mode. This is intended to be used as a building block for
//! higher level libraries. See the [`xim`] crate for an example.
//!
//! [xim]: https://crates.io/crates/xim

// Voicaw: not ours to tidy.
#![allow(warnings)]
#![no_std]
#![allow(clippy::uninlined_format_args)]
#![forbid(unsafe_code, future_incompatible)]

extern crate alloc;

#[cfg(feature = "std")]
extern crate std;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

#[cfg(feature = "std")]
use std::io::{self, Write};

const UTF8_START: &[u8] = &[0x1B, 0x25, 0x47];
const UTF8_END: &[u8] = &[0x1B, 0x25, 0x40];

/// Wrapper for reduce allocation
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct CText<'s> {
    utf8: &'s str,
}

impl<'s> fmt::Debug for CText<'s> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.utf8)
    }
}

impl<'s> fmt::Display for CText<'s> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.utf8)
    }
}

impl<'s> CText<'s> {
    pub const fn new(utf8: &'s str) -> Self {
        Self { utf8 }
    }

    pub const fn len(self) -> usize {
        self.utf8.len() + UTF8_START.len() + UTF8_END.len()
    }

    pub const fn is_empty(self) -> bool {
        self.utf8.is_empty()
    }

    #[cfg(feature = "std")]
    pub fn write(self, mut out: impl Write) -> io::Result<usize> {
        let mut writed = 0;
        writed += out.write(UTF8_START)?;
        writed += out.write(self.utf8.as_bytes())?;
        writed += out.write(UTF8_END)?;
        Ok(writed)
    }
}

/// Encoding utf8 to COMPOUND_TEXT with utf8 escape
pub fn utf8_to_compound_text(text: &str) -> Vec<u8> {
    let mut ret = Vec::with_capacity(text.len() + 6);
    ret.extend_from_slice(UTF8_START);
    ret.extend_from_slice(text.as_bytes());
    ret.extend_from_slice(UTF8_END);
    ret
}

#[derive(Debug, Clone)]
pub enum DecodeError {
    InvalidEncoding,
    UnsupportedEncoding,
    Utf8Error(alloc::string::FromUtf8Error),
}

impl From<alloc::string::FromUtf8Error> for DecodeError {
    fn from(err: alloc::string::FromUtf8Error) -> Self {
        DecodeError::Utf8Error(err)
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding => write!(f, "Invalid compound text"),
            Self::UnsupportedEncoding => write!(f, "This encoding is not supported yet"),
            Self::Utf8Error(e) => write!(f, "Not a valid utf8 {}", e),
        }
    }
}

// Voicaw: written anew after X.Org's "Compound Text Encoding". What was here panicked on bytes it didn't
// expect, and put the escape sequences it didn't know into the text.

/// What the bytes below 0x80 (the left half) or above it (the right one) stand for.
#[derive(Clone, Copy, PartialEq)]
enum Set {
    Ascii,
    /// ISO 8859's part of this number, only ever on the right.
    Latin(u8),
    /// Half-width katakana.
    Katakana,
    /// Two bytes a letter: how their encodings that have ASCII on the left write them.
    Chinese,
    Japanese,
    Korean,
    /// One that isn't known, of so many bytes a letter.
    Unknown(usize),
}

impl Set {
    fn of_one_byte(name: u8, right: bool) -> Self {
        match name {
            b'I' => Self::Katakana,
            // JIS X 0201 differs from ASCII in the yen sign and the overline, which programs mean as \ and ~.
            b'B' | b'J' if !right => Self::Ascii,
            _ => Self::Unknown(1),
        }
    }

    fn of_96(name: u8) -> Self {
        let part = match name {
            b'A' => 1,
            b'B' => 2,
            b'C' => 3,
            b'D' => 4,
            b'L' => 5,
            b'G' => 6,
            b'F' => 7,
            b'H' => 8,
            b'M' => 9,
            b'V' => 10,
            b'Y' => 13,
            b'_' => 14,
            b'b' => 15,
            b'f' => 16,
            _ => return Self::Unknown(1),
        };
        Self::Latin(part)
    }

    fn of_more_bytes(name: u8) -> Self {
        match name {
            b'A' => Self::Chinese,
            b'B' => Self::Japanese,
            b'C' => Self::Korean,
            _ => Self::Unknown(2),
        }
    }

    fn read(self, bytes: &[u8], into: &mut String) {
        use encoding_rs as known;
        let encoding = match self {
            Self::Ascii => {
                into.extend(bytes.iter().map(|byte| char::from(byte & 0x7f)));
                return;
            }
            Self::Latin(1) => {
                into.extend(bytes.iter().map(|byte| char::from(byte | 0x80)));
                return;
            }
            Self::Katakana => {
                into.extend(bytes.iter().map(|byte| match byte & 0x7f {
                    byte @ 0x21..=0x5f => char::from_u32(0xff40 + u32::from(byte)).unwrap_or('\u{fffd}'),
                    _ => '\u{fffd}',
                }));
                return;
            }
            Self::Unknown(length) => {
                into.extend(bytes.chunks(length).map(|_| '\u{fffd}'));
                return;
            }
            Self::Latin(2) => known::ISO_8859_2,
            Self::Latin(3) => known::ISO_8859_3,
            Self::Latin(4) => known::ISO_8859_4,
            Self::Latin(5) => known::ISO_8859_5,
            Self::Latin(6) => known::ISO_8859_6,
            Self::Latin(7) => known::ISO_8859_7,
            Self::Latin(8) => known::ISO_8859_8,
            Self::Latin(9) => known::WINDOWS_1254,
            Self::Latin(10) => known::ISO_8859_10,
            Self::Latin(13) => known::ISO_8859_13,
            Self::Latin(14) => known::ISO_8859_14,
            Self::Latin(15) => known::ISO_8859_15,
            Self::Latin(_) => known::ISO_8859_16,
            Self::Chinese => known::GBK,
            Self::Japanese => known::EUC_JP,
            Self::Korean => known::EUC_KR,
        };
        let bytes: Vec<u8> = bytes.iter().map(|byte| byte | 0x80).collect();
        into.push_str(&encoding.decode_without_bom_handling(&bytes).0);
    }
}

/// Never fails: what can't be read is a replacement character.
pub fn compound_text_to_utf8(bytes: &[u8]) -> Result<String, DecodeError> {
    let mut text = String::with_capacity(bytes.len());
    let (mut left, mut right) = (Set::Ascii, Set::Latin(1));
    let mut rest = bytes;
    while let Some(&first) = rest.first() {
        // How long this part is, with what introduces it.
        let length = match rest {
            // UTF-8, up to the sequence that ends it.
            [0x1b, b'%', b'G', in_utf8 @ ..] => {
                let end = in_utf8.windows(3).position(|at| at == UTF8_END).unwrap_or(in_utf8.len());
                text.push_str(&String::from_utf8_lossy(&in_utf8[..end]));
                3 + end
            }
            // Text in an encoding by its name, which few write: only its length matters.
            [0x1b, b'%', b'/', _, high, low, ..] => {
                text.push('\u{fffd}');
                6 + usize::from(high & 0x7f) * 128 + usize::from(low & 0x7f)
            }
            [0x1b, b'$', b'(', name, ..] => {
                left = Set::of_more_bytes(*name);
                4
            }
            [0x1b, b'$', b')', name, ..] => {
                right = Set::of_more_bytes(*name);
                4
            }
            [0x1b, b'(', name, ..] => {
                left = Set::of_one_byte(*name, false);
                3
            }
            [0x1b, b')', name, ..] => {
                right = Set::of_one_byte(*name, true);
                3
            }
            [0x1b, b'-', name, ..] => {
                right = Set::of_96(*name);
                3
            }
            // Any other: up to two bytes of 0x20 to 0x2f, and one that ends it.
            [0x1b, other @ ..] => {
                let between = other.iter().take_while(|byte| matches!(byte, 0x20..=0x2f)).count();
                2 + between
            }
            // Which way the text goes, which its letters say themselves.
            [0x9b, other @ ..] => {
                let between = other.iter().take_while(|byte| matches!(byte, 0x20..=0x3f)).count();
                2 + between
            }
            // Spaces, line breaks and tabs are the same in all of them.
            [byte @ (0..=0x20 | 0x7f), ..] => {
                if matches!(byte, b'\t' | b'\n' | b' ') {
                    text.push(char::from(*byte));
                }
                1
            }
            [0x80..=0x9f, ..] => 1,
            _ => {
                let same_half = |byte: &u8| match byte {
                    0x21..=0x7e => first < 0x80,
                    0xa0..=0xff => first >= 0x80,
                    _ => false,
                };
                let length = rest.iter().take_while(|byte| same_half(byte)).count().max(1);
                let set = if first < 0x80 { left } else { right };
                set.read(&rest[..length], &mut text);
                length
            }
        };
        rest = rest.get(length..).unwrap_or_default();
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    #[test]
    fn korean() {
        const UTF8: &str = "가나다";
        const COMP: &[u8] = &[
            27, 37, 71, 234, 176, 128, 235, 130, 152, 235, 139, 164, 27, 37, 64,
        ];
        assert_eq!(crate::utf8_to_compound_text(UTF8), COMP);
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn iso_2022_jp() {
        const UTF8: &str = "東京";
        const COMP: &[u8] = &[27, 36, 40, 66, 69, 108, 53, 126];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn iso_2022_jp_long() {
        const UTF8: &str = "知ってるつもり";
        const COMP: &[u8] = &[
            27, 36, 40, 66, 67, 78, 36, 67, 36, 70, 36, 107, 36, 68, 36, 98, 36, 106, 27, 40, 66,
        ];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn gb2312_cn() {
        const UTF8: &str = "很高兴认识你";
        const COMP: &[u8] = &[
            0x1b, 0x24, 0x28, 0x41, 0x3a, 0x5c, 0x38, 0x5f, 0x50, 0x4b, 0x48, 0x4f, 0x4a, 0x36,
            0x44, 0x63,
        ];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn gb2312_cn_mixed() {
        const UTF8: &str = "炸哦你";
        const COMP: &[u8] = &[
            0x1b, 0x24, 0x28, 0x42, 0x5f, 0x5a, 0x53, 0x28, 0x1b, 0x24, 0x28, 0x41, 0x44, 0x63,
        ];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn ks_c_5601() {
        const UTF8: &str = "넌최고야";
        const COMP: &[u8] = &[
            0x1b, 0x24, 0x28, 0x43, 0x33, 0x4d, 0x43, 0x56, 0x30, 0x6d, 0x3e, 0x5f,
        ];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn iso_8859_1() {
        const UTF8: &str = "¡¸ÀÑâó";
        const COMP: &[u8] = &[0x1b, 0x2d, 0x41, 0xa1, 0xb8, 0xc0, 0xd1, 0xe2, 0xf3];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn iso_8859_2() {
        const UTF8: &str = "ĄŁĽŚŠŤ";
        const COMP: &[u8] = &[0x1b, 0x2d, 0x42, 0xa1, 0xa3, 0xa5, 0xa6, 0xa9, 0xab];
        assert_eq!(crate::compound_text_to_utf8(COMP).unwrap(), UTF8);
    }

    #[test]
    fn goes_back_to_ascii() {
        let mixed = b"a\x1b$(B$\"\x1b(Bb \x1b$)B\xa4\xa2\x1b)I\xb1c";
        assert_eq!(crate::compound_text_to_utf8(mixed).unwrap(), "aあb あｱc");
    }

    #[test]
    fn utf8_then_more() {
        assert_eq!(crate::compound_text_to_utf8("\x1b%Gไทย\x1b%@ok".as_bytes()).unwrap(), "ไทยok");
    }

    /// Whatever comes, it's read to its end.
    #[test]
    fn anything_at_all() {
        let mut state = 1u32;
        for length in 0..20_000 {
            let bytes: std::vec::Vec<u8> = (0..length % 24)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let byte = (state >> 24) as u8;
                    // Often what means something.
                    if state & 0x300 == 0 { b"\x1b%G@$()-/AB"[usize::from(byte) % 11] } else { byte }
                })
                .collect();
            crate::compound_text_to_utf8(&bytes).unwrap();
        }
    }
}
