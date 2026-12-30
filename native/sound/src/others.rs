//! What other programs play, on Linux: each one's sound is recorded by itself and mixed here, so that ours is never
//! in it, and what's heard from the speakers doesn't change.

use std::collections::VecDeque;
use std::fs;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

use crate::devices::Error;
use crate::shared::HearOthers;
use crate::{FRAME, SILENCE, locked};

type Sample = [f32; 2];

/// How often programs that began to play are looked for.
const LOOK: Duration = Duration::from_millis(500);
const TURN: Duration = Duration::from_millis(10);
/// What's kept of each before it's mixed, as sound comes in pieces of up to 40 ms.
const AHEAD: usize = 6 * FRAME;
/// More than this only makes it later than the pictures.
const MOST: usize = 20 * FRAME;

/// A program's stream, by the server's number for it.
pub(crate) struct Program {
    pub number: u32,
    /// None if it doesn't say.
    pub process: Option<u32>,
    /// Passes on what others play, and maybe the call's voices with it.
    pub passes_on: bool,
}

/// A sound server that knows them.
pub(crate) trait Programs: Send + 'static {
    /// One's sound, until this is dropped.
    type Recording: Send;

    fn there(&self) -> Result<Vec<Program>, Error>;
    /// `heard` is dropped when the program stops.
    fn record(&self, number: u32, heard: Heard) -> Result<Self::Recording, Error>;
}

/// Where one program's sound waits to be mixed.
#[derive(Default)]
struct Waiting {
    samples: VecDeque<Sample>,
    /// Enough has come to begin with.
    is_going: bool,
    is_over: bool,
}

/// Takes what one program plays, in pieces of any length.
pub(crate) struct Heard(Arc<Mutex<Waiting>>);

impl Heard {
    pub fn next(&mut self, samples: impl Iterator<Item = Sample>) {
        locked(&self.0).samples.extend(samples);
    }
}

impl Drop for Heard {
    fn drop(&mut self) {
        locked(&self.0).is_over = true;
    }
}

#[derive(Default)]
struct Mix(Vec<Arc<Mutex<Waiting>>>);

impl Mix {
    fn add(&mut self) -> Heard {
        let one = Arc::default();
        self.0.push(Arc::clone(&one));
        Heard(one)
    }

    /// The next 10 ms of them all.
    fn next(&mut self) -> [Sample; FRAME] {
        let mut mixed = [SILENCE; FRAME];
        self.0.retain(|one| {
            let mut one = locked(one);
            let has = one.samples.len();
            if has > MOST {
                one.samples.drain(..has - AHEAD);
            }
            one.is_going = has >= if one.is_going || one.is_over { FRAME } else { AHEAD };
            if one.is_going {
                for (mixed, [left, right]) in mixed.iter_mut().zip(one.samples.drain(..FRAME)) {
                    mixed[0] += left;
                    mixed[1] += right;
                }
            }
            one.is_going || !one.is_over
        });
        mixed
    }
}

/// Ends when it's dropped, and nothing's heard after that.
pub(crate) struct Listening {
    /// The two threads' ends.
    over: Option<(Sender<()>, Sender<()>)>,
    mixing: Option<JoinHandle<()>>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.over = None;
        if let Some(mixing) = self.mixing.take() {
            let _ = mixing.join();
        }
    }
}

pub(crate) fn listen(programs: impl Programs, hear: HearOthers) -> Result<Listening, Error> {
    let mix = Arc::new(Mutex::new(Mix::default()));
    let mut looking = Looking { programs, mix: mix.clone(), recorded: Vec::new() };
    looking.look()?;
    let (end_looking, is_looked) = channel();
    let (end_mixing, is_mixed) = channel();
    let failed = |error: std::io::Error| Error::Other(error.into());
    // Asking the server can take longer than sound may wait.
    let look = move || {
        while is_looked.recv_timeout(LOOK) == Err(RecvTimeoutError::Timeout) {
            // Without a server nothing more comes.
            if looking.look().is_err() {
                return;
            }
        }
    };
    Builder::new().name("others' programs".into()).spawn(look).map_err(failed)?;
    let mixing = Builder::new().name("others' sound".into());
    let mixing = mixing.spawn(move || mixes(&mix, &is_mixed, hear)).map_err(failed)?;
    Ok(Listening { over: Some((end_looking, end_mixing)), mixing: Some(mixing) })
}

/// Until it's over, or the looking is: it has the only other hold of the mix.
fn mixes(mix: &Arc<Mutex<Mix>>, over: &Receiver<()>, mut hear: HearOthers) {
    let mut due = Instant::now();
    while Arc::strong_count(mix) > 1 {
        due += TURN;
        let wait = due.saturating_duration_since(Instant::now());
        if over.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
            return;
        }
        let mixed = locked(mix).next();
        hear(&mixed);
    }
}

struct Looking<P: Programs> {
    programs: P,
    mix: Arc<Mutex<Mix>>,
    recorded: Vec<(u32, Arc<Mutex<Waiting>>, P::Recording)>,
}

impl<P: Programs> Looking<P> {
    fn look(&mut self) -> Result<(), Error> {
        let there = self.programs.there()?;
        // One that moved to other speakers is over, and there as before.
        self.recorded.retain(|(number, waiting, _)| {
            !locked(waiting).is_over && there.iter().any(|it| it.number == *number)
        });
        for program in there {
            let is_known = self.recorded.iter().any(|(number, ..)| *number == program.number);
            if is_known || program.passes_on || program.process.is_some_and(is_ours) {
                continue;
            }
            let heard = locked(&self.mix).add();
            let waiting = heard.0.clone();
            // It may have stopped meanwhile.
            if let Ok(recording) = self.programs.record(program.number, heard) {
                self.recorded.push((program.number, waiting, recording));
            }
        }
        Ok(())
    }
}

/// This process, or one that it started, or that one did.
fn is_ours(process: u32) -> bool {
    let mut process = Some(process);
    while let Some(now) = process.filter(|it| *it > 1) {
        if now == std::process::id() {
            return true;
        }
        process = started_by(now);
    }
    false
}

fn started_by(process: u32) -> Option<u32> {
    let about = fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
    // Its name, in brackets, can have anything in it. After it: its state, and who started it.
    about.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(heard: &mut Heard, samples: usize, left: f32) {
        heard.next(std::iter::repeat_n([left, 0.5], samples));
    }

    #[test]
    fn programs_are_mixed_as_they_come_and_go() {
        let mut mix = Mix::default();
        assert_eq!(mix.next(), [SILENCE; FRAME]);
        let (mut one, mut other) = (mix.add(), mix.add());
        // Not before there's enough of it.
        heard(&mut one, AHEAD - 1, 0.25);
        assert_eq!(mix.next(), [SILENCE; FRAME]);
        heard(&mut one, 1, 0.25);
        assert_eq!(mix.next(), [[0.25, 0.5]; FRAME]);
        heard(&mut other, AHEAD, 0.5);
        assert_eq!(mix.next(), [[0.75, 1.]; FRAME]);
        // The rest of one that stopped is still heard, and then it's forgotten.
        drop(other);
        for _ in 0..4 {
            assert_eq!(mix.next(), [[0.75, 1.]; FRAME]);
        }
        assert_eq!(mix.next()[0], [0.5, 0.5]);
        assert_eq!(mix.next(), [SILENCE; FRAME]);
        assert_eq!(mix.0.len(), 1);
        // Too much of it at once is caught up with.
        heard(&mut one, MOST + 1, 0.25);
        mix.next();
        assert_eq!(locked(&mix.0[0]).samples.len(), AHEAD - FRAME);
    }

    #[test]
    fn what_we_started_is_ours() {
        let mut child = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        assert!(is_ours(std::process::id()) && is_ours(child.id()));
        assert!(!is_ours(1) && !is_ours(started_by(std::process::id()).unwrap()));
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
