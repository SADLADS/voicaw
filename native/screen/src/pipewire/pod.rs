//! What PipeWire's sides tell each other of formats and buffers: objects with numbered properties ("pods").

use std::ffi::c_void;

use super::library::Pod;

const OBJECT: u32 = 15;
const CHOICE: u32 = 19;

/// One of the kinds of value here, with its number there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Id(u32),
    Int(i32),
    Size(u32, u32),
    /// So many, of how many.
    Fraction(u32, u32),
}

impl Value {
    fn kind(self) -> u32 {
        match self {
            Self::Id(_) => 3,
            Self::Int(_) => 4,
            Self::Size(..) => 10,
            Self::Fraction(..) => 11,
        }
    }

    fn words(self) -> impl Iterator<Item = u32> {
        let (first, second) = match self {
            Self::Id(it) => (it, None),
            Self::Int(it) => (it.cast_unsigned(), None),
            Self::Size(it, other) | Self::Fraction(it, other) => (it, Some(other)),
        };
        std::iter::once(first).chain(second)
    }

    fn read(kind: u32, words: &[u32]) -> Option<Self> {
        Some(match (kind, words) {
            (3, [it, ..]) => Self::Id(*it),
            (4, [it, ..]) => Self::Int(it.cast_signed()),
            (10, [width, height, ..]) => Self::Size(*width, *height),
            (11, [it, other, ..]) => Self::Fraction(*it, *other),
            _ => return None,
        })
    }
}

/// What a property may be.
pub enum Allowed<'a> {
    Only(Value),
    /// The one that's best, and from which to which.
    Between(Value, [Value; 2]),
    /// The best first.
    One(&'a [Value]),
    /// Any of these bits.
    Bits(i32),
}

/// One that's made here.
pub struct Object(Vec<u64>);

impl Object {
    /// `kind`: which sort of object. `about`: which of the stream's parameters.
    pub fn new(kind: u32, about: u32, properties: &[(u32, Allowed<'_>)]) -> Self {
        let mut words = vec![0, OBJECT, kind, about];
        for (key, allowed) in properties {
            words.extend([*key, 0]);
            let (choice, values) = match allowed {
                Allowed::Only(value) => (None, vec![*value]),
                Allowed::Between(best, [from, to]) => (Some(1), vec![*best, *from, *to]),
                Allowed::One(all) => (Some(3), [&all[..1], all].concat()),
                Allowed::Bits(bits) => (Some(4), vec![Value::Int(*bits)]),
            };
            let kind = values[0].kind();
            let each = values[0].words().count() as u32 * 4;
            let all = each * values.len() as u32;
            if let Some(choice) = choice {
                words.extend([16 + all, CHOICE, choice, 0]);
            }
            words.extend([each, kind]);
            words.extend(values.into_iter().flat_map(Value::words));
            words.resize(words.len().next_multiple_of(2), 0);
        }
        words[0] = words.len() as u32 * 4 - 8;
        let (pairs, _) = words.as_chunks::<2>();
        let both = |[first, second]: &[u32; 2]| {
            let mut bytes = [0; 8];
            bytes[..4].copy_from_slice(&first.to_ne_bytes());
            bytes[4..].copy_from_slice(&second.to_ne_bytes());
            u64::from_ne_bytes(bytes)
        };
        Self(pairs.iter().map(both).collect())
    }

    /// For as long as this is there.
    pub fn as_pod(&self) -> Pod {
        self.0.as_ptr().cast::<c_void>()
    }
}

/// The value of each property, of a choice the best.
///
/// # Safety
///
/// `pod` is one, as PipeWire gives it, or null.
pub unsafe fn read(pod: Pod) -> Vec<(u32, Value)> {
    if pod.is_null() {
        return Vec::new();
    }
    let from = pod.cast::<u32>();
    // SAFETY: it says how long it is itself, and its parts are aligned.
    let words = unsafe { std::slice::from_raw_parts(from, 2 + *from as usize / 4) };
    properties(words).unwrap_or_default()
}

fn properties(words: &[u32]) -> Option<Vec<(u32, Value)>> {
    let mut found = Vec::new();
    let [_, OBJECT, _, _, rest @ ..] = words else { return None };
    let mut rest = rest;
    while let [key, _, size, kind, after @ ..] = rest {
        let long = (*size as usize).div_ceil(8) * 2;
        let value = after.get(..long.min(after.len()))?;
        let value = match (*kind, value) {
            (CHOICE, [_, _, _, kind, best @ ..]) => Value::read(*kind, best),
            (kind, only) => Value::read(kind, only),
        };
        found.extend(value.map(|value| (*key, value)));
        rest = after.get(long..).unwrap_or_default();
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_it_writes() {
        let one = [Value::Id(8), Value::Id(7)];
        let object = Object::new(
            5,
            6,
            &[
                (1, Allowed::Only(Value::Id(2))),
                (2, Allowed::One(&one)),
                (
                    3,
                    Allowed::Between(Value::Size(640, 480), [Value::Size(1, 1), Value::Size(9, 9)]),
                ),
                (4, Allowed::Only(Value::Fraction(30, 1))),
                (5, Allowed::Bits(6)),
            ],
        );
        // SAFETY: it was just made.
        let read = unsafe { read(object.as_pod()) };
        let right = [
            (1, Value::Id(2)),
            (2, Value::Id(8)),
            (3, Value::Size(640, 480)),
            (4, Value::Fraction(30, 1)),
            (5, Value::Int(6)),
        ];
        assert_eq!(read, right);
    }
}
