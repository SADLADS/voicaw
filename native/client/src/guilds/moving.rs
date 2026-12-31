//! Dragging channels and categories to another place in their list (`hooks/useChannelDrag.js`).

use reqwest::Method;
use serde_json::json;

use super::Layout;
use crate::server::{Failure, Server};

/// What's dragged, or what it's dragged past.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Moving {
    Channel(i64),
    /// With all its channels.
    Category(i64),
}

/// A channel or the head of a category, as it's drawn. Never the one that's dragged.
#[derive(Clone, Copy, Debug)]
pub struct Beside {
    pub what: Moving,
    /// The one a channel's in.
    pub category: Option<i64>,
    pub top: f32,
    pub bottom: f32,
}

/// A category with its channels, as it's drawn. Never the one that's dragged.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub id: i64,
    pub top: f32,
    pub bottom: f32,
    /// The middle of its head.
    pub middle: f32,
}

/// Where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goes {
    /// The one a channel's in then. A category is in none.
    pub category: Option<i64>,
    /// None: after all the others there.
    pub before: Option<i64>,
    /// Where that's shown.
    pub line: f32,
}

/// Where a channel goes that's dragged to `y`: before a channel is into its category, before a category's head is to the end of
/// what's over it.
pub fn channel_goes(rows: &[Beside], y: f32) -> Goes {
    let is_in = |row: Option<&Beside>| match row?.what {
        Moving::Category(id) => Some(id),
        Moving::Channel(_) => row?.category,
    };
    let Some(at) = rows.iter().position(|row| y < f32::midpoint(row.top, row.bottom)) else {
        let last = rows.last();
        return Goes { category: is_in(last), before: None, line: last.map_or(0., |it| it.bottom) };
    };
    let row = &rows[at];
    match row.what {
        Moving::Channel(id) => Goes { category: row.category, before: Some(id), line: row.top },
        Moving::Category(_) => {
            Goes { category: is_in(rows[..at].last()), before: None, line: row.top }
        }
    }
}

pub fn category_goes(blocks: &[Block], y: f32) -> Goes {
    let next = blocks.iter().find(|block| y < block.middle);
    let line = next.map(|it| it.top).or(blocks.last().map(|it| it.bottom));
    Goes { category: None, before: next.map(|it| it.id), line: line.unwrap_or_default() }
}

impl Layout {
    /// As the server does it. False: it's there already, or not there any more.
    pub(super) fn shift(&mut self, what: Moving, goes: &Goes) -> bool {
        match what {
            Moving::Channel(id) => {
                let mut all = self.channels.clone();
                all.sort_by_key(|channel| (channel.position, channel.id));
                let Some(from) = all.iter().position(|channel| channel.id == id) else {
                    return false;
                };
                let mut moved = all.remove(from);
                let last = || all.iter().rposition(|it| it.category_id == goes.category);
                let before = all.iter().position(|it| Some(it.id) == goes.before);
                let to = before.or_else(|| Some(last()? + 1)).unwrap_or(all.len());
                if to == from && moved.category_id == goes.category {
                    return false;
                }
                moved.category_id = goes.category;
                all.insert(to, moved);
                for (position, channel) in (0..).zip(&mut all) {
                    channel.position = position;
                }
                self.channels = all;
            }
            Moving::Category(id) => {
                let mut all = self.categories.clone();
                all.sort_by_key(|category| (category.position, category.id));
                let Some(from) = all.iter().position(|category| category.id == id) else {
                    return false;
                };
                let moved = all.remove(from);
                let to = all.iter().position(|it| Some(it.id) == goes.before).unwrap_or(all.len());
                if to == from {
                    return false;
                }
                all.insert(to, moved);
                for (position, category) in (0..).zip(&mut all) {
                    category.position = position;
                }
                self.categories = all;
            }
        }
        true
    }
}

pub async fn save_move(
    server: &Server,
    guild: i64,
    what: Moving,
    goes: Goes,
) -> Result<(), Failure> {
    let (path, body) = match what {
        Moving::Channel(id) => (
            format!("channels/{id}"),
            json!({ "categoryId": goes.category, "beforeId": goes.before }),
        ),
        Moving::Category(id) => (format!("categories/{id}"), json!({ "beforeId": goes.before })),
    };
    server.ask(Method::PUT, format!("guilds/{guild}/{path}/move")).with(&body).done().await
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: [Beside; 5] = [
        channel(10, None, 0.),
        category(1, 20.),
        channel(11, Some(1), 40.),
        channel(12, Some(1), 60.),
        category(2, 80.),
    ];

    const fn channel(id: i64, category: Option<i64>, top: f32) -> Beside {
        Beside { what: Moving::Channel(id), category, top, bottom: top + 20. }
    }

    const fn category(id: i64, top: f32) -> Beside {
        Beside { what: Moving::Category(id), category: None, top, bottom: top + 20. }
    }

    fn goes(category: Option<i64>, before: Option<i64>, line: f32) -> Goes {
        Goes { category, before, line }
    }

    #[test]
    fn a_channel_goes_before_the_first_whose_middle_is_under_the_pointer() {
        assert_eq!(channel_goes(&ROWS, 5.), goes(None, Some(10), 0.));
        assert_eq!(channel_goes(&ROWS, 55.), goes(Some(1), Some(12), 60.));
        // Either half of a category's head.
        assert_eq!(channel_goes(&ROWS, 25.), goes(None, None, 20.));
        assert_eq!(channel_goes(&ROWS, 35.), goes(Some(1), Some(11), 40.));
        assert_eq!(channel_goes(&ROWS, 85.), goes(Some(1), None, 80.));
        // Under all of them, also into an empty one.
        assert_eq!(channel_goes(&ROWS, 95.), goes(Some(2), None, 100.));
        assert_eq!(channel_goes(&ROWS[..4], 500.), goes(Some(1), None, 80.));
        assert_eq!(channel_goes(&[], 5.), goes(None, None, 0.));
    }

    #[test]
    fn a_category_goes_before_the_first_whose_head_is_under_the_pointer() {
        let blocks = [
            Block { id: 1, top: 20., middle: 30., bottom: 80. },
            Block { id: 2, top: 80., middle: 90., bottom: 100. },
        ];
        assert_eq!(category_goes(&blocks, 0.), goes(None, Some(1), 20.));
        assert_eq!(category_goes(&blocks, 50.), goes(None, Some(2), 80.));
        assert_eq!(category_goes(&blocks, 95.), goes(None, None, 100.));
    }

    #[test]
    fn what_was_moved_is_where_it_went() {
        let one = |id: i64, category: Option<i64>| {
            json!({ "id": id, "name": "", "type": "text", "category_id": category, "topic": null,
                    "position": id, "my_permissions": 1 })
        };
        let category =
            |id: i64| json!({ "id": id, "name": "", "position": id, "my_permissions": 1 });
        let layout = Layout::read(&json!({
            "categories": [category(1), category(2)],
            "channels": [one(10, None), one(11, Some(1)), one(12, Some(1)), one(13, Some(2))],
        }));
        let layout = layout.unwrap();
        let moved = |what, category, before| {
            let mut layout = layout.clone();
            let is_moved = layout.shift(what, &goes(category, before, 0.));
            let of = |it: &super::super::Channel| (it.id, it.category_id.unwrap_or(0));
            let channels: Vec<_> = layout.channels.iter().map(of).collect();
            is_moved.then_some(channels)
        };
        let channel = |id, category, before| moved(Moving::Channel(id), category, before);
        let is = |all: [(i64, i64); 4]| Some(all.to_vec());
        assert_eq!(channel(12, Some(1), Some(11)), is([(10, 0), (12, 1), (11, 1), (13, 2)]));
        assert_eq!(channel(10, Some(2), None), is([(11, 1), (12, 1), (13, 2), (10, 2)]));
        assert_eq!(channel(13, None, Some(10)), is([(13, 0), (10, 0), (11, 1), (12, 1)]));
        // Into the category it's next to, without going past any other.
        assert_eq!(channel(10, Some(1), Some(11)), is([(10, 1), (11, 1), (12, 1), (13, 2)]));
        // Where it is, or was.
        assert_eq!(channel(11, Some(1), Some(12)), None);
        assert_eq!(channel(12, Some(1), None), None);
        assert_eq!(channel(99, None, None), None);
        let categories = |id, before| {
            let mut layout = layout.clone();
            let is_moved = layout.shift(Moving::Category(id), &goes(None, before, 0.));
            is_moved.then(|| layout.categories.iter().map(|it| it.id).collect::<Vec<_>>())
        };
        assert_eq!(categories(2, Some(1)), Some(vec![2, 1]));
        assert_eq!(categories(1, None), Some(vec![2, 1]));
        assert_eq!(categories(1, Some(2)), None);
    }
}
