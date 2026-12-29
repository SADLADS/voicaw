//! Where the line goes that says which messages are new (`hooks/useNewDivider.js`): where the unread ones started when
//! the chat was opened, then at the first one that comes while nobody's looking. It goes when somebody writes themselves.

use voicaw_client::chat::Message;

#[derive(Default)]
pub struct NewLine {
    /// The message it's over, or that it would be if that were here.
    pub from: Option<i64>,
    /// The newest that was here, to tell new ones from old ones that are loaded.
    newest: Option<i64>,
    /// It's been put where they went away.
    is_placed: bool,
}

impl NewLine {
    pub fn opened(&mut self, first_unread: Option<i64>) {
        self.from = first_unread.or(self.from);
    }

    /// Somebody's looking.
    pub fn is_seen(&mut self) {
        self.is_placed = false;
    }

    pub fn changed<'a>(
        &mut self,
        messages: impl DoubleEndedIterator<Item = &'a Message>,
        me: i64,
        is_away: bool,
    ) {
        let stored = messages.rev().filter_map(|one| Some((one.id.stored()?, one.by == me)));
        let since = self.newest;
        let mut new = stored.take_while(|(id, _)| since.is_none_or(|since| *id > since));
        let Some((newest, is_mine)) = new.next() else { return };
        self.newest = Some(newest);
        if since.is_none() {
            return;
        }
        if is_mine {
            self.from = None;
        } else if is_away && !self.is_placed {
            let first = new.take_while(|(_, is_mine)| !is_mine).last();
            (self.from, self.is_placed) = (Some(first.map_or(newest, |(id, _)| id)), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn line(of: &mut NewLine, messages: &[(i64, i64)], is_away: bool) -> Option<i64> {
        let message = |(id, by): &(i64, i64)| -> Message {
            serde_json::from_value(json!({
                "id": { "Stored": id }, "by": by, "by_name": "", "at": 0, "body": { "Text": "" }, "is_edited": false,
                "reactions": [], "embeds": [], "is_misplaced": false, "is_unsigned": false,
            }))
            .expect("a message")
        };
        let messages: Vec<_> = messages.iter().map(message).collect();
        of.changed(messages.iter(), 1, is_away);
        of.from
    }

    #[test]
    fn it_is_where_somebody_left() {
        let mut new = NewLine::default();
        // What's loaded isn't new, away or not.
        assert_eq!(line(&mut new, &[(5, 2)], true), None);
        new.opened(Some(3));
        assert_eq!(line(&mut new, &[(1, 2), (3, 2), (5, 2)], true), Some(3));
        // Looking at it, it stays.
        assert_eq!(line(&mut new, &[(5, 2), (6, 2)], false), Some(3));
        // The first of those that come while away, once.
        assert_eq!(line(&mut new, &[(6, 2), (7, 2), (8, 2)], true), Some(7));
        assert_eq!(line(&mut new, &[(8, 2), (9, 2)], true), Some(7));
        new.is_seen();
        assert_eq!(line(&mut new, &[(9, 2), (10, 2)], true), Some(10));
        // One of their own from another device.
        assert_eq!(line(&mut new, &[(10, 2), (11, 1)], true), None);
        new.is_seen();
        assert_eq!(line(&mut new, &[(11, 1), (12, 1), (13, 2)], true), Some(13));
        // Deleted: nothing's newer.
        assert_eq!(line(&mut new, &[(11, 1), (12, 1)], true), Some(13));
    }
}
