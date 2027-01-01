//! Marking a chat as read while the app's in front, or once it is again (`hooks/useInFront.js`).

/// How often it's tried, if the server can't be reached.
const TRIES: u32 = 6;

/// Up to a message.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Read {
    pub to: i64,
    /// The first since the chat was opened: that says where the line goes over what's new.
    pub is_opening: bool,
    tries: u32,
}

#[derive(Default)]
pub struct Reading {
    /// The newest one of somebody else's that's been seen to, sent or not.
    to: Option<i64>,
    /// What's still to be sent.
    waiting: Option<Read>,
}

impl Reading {
    /// Whether it's the first.
    pub fn is_new(&self) -> bool {
        self.to.is_none()
    }

    /// Everything up to this one was shown. Only the latest is sent. Says whether there's anything to send.
    pub fn wants(&mut self, to: i64) -> bool {
        if self.to.is_some_and(|before| before >= to) {
            return false;
        }
        let was_opening = self.waiting.is_some_and(|waiting| waiting.is_opening);
        let is_opening = self.to.replace(to).is_none() || was_opening;
        self.waiting = Some(Read { to, is_opening, tries: 0 });
        true
    }

    /// Somebody's looking: it's sent now.
    pub fn take(&mut self) -> Option<Read> {
        self.waiting.take()
    }

    /// It couldn't be sent. Says whether it's to be tried again in a while: a newer one marks it too.
    pub fn failed(&mut self, read: Read) -> bool {
        let tries = read.tries + 1;
        let is_latest = self.waiting.is_none() && self.to == Some(read.to);
        let again = is_latest && tries < TRIES;
        if again {
            self.waiting = Some(Read { tries, ..read });
        }
        again
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_waits_and_knows_if_it_is_the_first() {
        let mut reading = Reading::default();
        assert!(reading.is_new() && reading.wants(5) && reading.wants(7));
        assert!(!reading.wants(7) && !reading.wants(6) && !reading.is_new());
        assert_eq!(reading.take(), Some(Read { to: 7, is_opening: true, tries: 0 }));
        assert_eq!(reading.take(), None);
        assert!(reading.wants(8));
        assert_eq!(reading.take(), Some(Read { to: 8, is_opening: false, tries: 0 }));
    }

    #[test]
    fn one_that_failed_is_tried_six_times_unless_there_is_a_newer_one() {
        let mut reading = Reading::default();
        reading.wants(5);
        let mut tries = 0;
        while let Some(read) = reading.take() {
            assert!(read.is_opening);
            tries += 1;
            reading.failed(read);
        }
        assert_eq!(tries, 6);
        reading.wants(6);
        let older = reading.take().unwrap_or_else(|| unreachable!("it was wanted"));
        reading.wants(7);
        assert!(!reading.failed(older));
        assert_eq!(reading.take().map(|read| read.to), Some(7));
    }
}
