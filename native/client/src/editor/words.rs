//! Where characters and words begin and end, for moving and deleting.

use std::ops::Range;

use icu_properties::{CodePointMapData, props::GeneralCategory, props::GeneralCategoryGroup};
use unicode_segmentation::GraphemeCursor;

use super::content::OBJECT;
use crate::{emoji::is_emoji, segment::words};

fn is_in(c: char, group: GeneralCategoryGroup) -> bool {
    group.contains(CodePointMapData::<GeneralCategory>::new().get(c))
}

pub fn is_letter_or_digit(c: char) -> bool {
    is_in(c, GeneralCategoryGroup::Letter.union(GeneralCategoryGroup::Number))
}

/// JavaScript's `\s`.
pub fn is_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

fn is_word(c: char) -> bool {
    is_letter_or_digit(c) || is_in(c, GeneralCategoryGroup::Mark) || matches!(c, '_' | '\'' | '’')
}

/// The start of the character before `at`, as people see characters (a whole 👨‍👩‍👧).
pub fn previous_character(text: &str, at: usize) -> usize {
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
}

pub fn next_character(text: &str, at: usize) -> usize {
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    cursor.next_boundary(text, 0).ok().flatten().unwrap_or(text.len())
}

/// What Backspace deletes, as in a browser: a whole emoji, but only the last mark of a letter with
/// several (a Thai tone mark, not its consonant too).
pub fn before_backspace(text: &str, at: usize) -> usize {
    let start = previous_character(text, at);
    let whole =
        text[start..at].chars().any(|c| is_emoji(c) || ('\u{fe00}'..='\u{fe0f}').contains(&c));
    match text[start..at].char_indices().next_back() {
        Some((last, _)) if !whole => start + last,
        _ => start,
    }
}

/// How much Ctrl+Backspace or Ctrl+Delete takes (`text`: what's beside the cursor on its line,
/// walked away from it): spaces, then letters and digits or a run of other signs. An object only
/// counts as the word when there's no text between it and the cursor.
pub fn word_length(text: impl Iterator<Item = char>) -> usize {
    let mut length = 0;
    let mut kind = None;
    for c in text {
        if kind.is_none() && is_space(c) {
            length += c.len_utf8();
            continue;
        }
        if c == OBJECT {
            return if kind.is_none() { length + c.len_utf8() } else { length };
        }
        if is_space(c) || kind.is_some_and(|word| word != is_word(c)) {
            break;
        }
        kind = Some(is_word(c));
        length += c.len_utf8();
    }
    length
}

/// The word (or the spaces, or the sign) at `at` in one line, for a double click.
pub fn word_at(line: &str, at: usize) -> Range<usize> {
    let starts = words(line);
    let next = starts.partition_point(|start| *start <= at);
    let start = next.checked_sub(1).map_or(0, |before| starts[before]);
    start..starts.get(next).copied().unwrap_or(line.len())
}

/// Ctrl+Left in one line: the start of the word before `at`.
pub fn previous_word(line: &str, at: usize) -> usize {
    let end = line[..at].trim_end_matches(is_space).len();
    words(line).into_iter().rfind(|start| *start < end).unwrap_or(0)
}

/// Ctrl+Right in one line: the end of the word after `at`, or on Windows the start of the next.
pub fn next_word(line: &str, at: usize) -> usize {
    let spaces = |at: usize| line[at..].len() - line[at..].trim_start_matches(is_space).len();
    let start = at + spaces(at);
    let end = words(line).into_iter().find(|end| *end > start).unwrap_or(line.len());
    if cfg!(windows) { end + spaces(end) } else { end }
}
