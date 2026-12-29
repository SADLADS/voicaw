//! Sound faster or slower at the same pitch, as browsers play it: short pieces, taken from further on (or less far), each
//! where it goes on most like the one before, and faded into it.

use std::collections::VecDeque;

/// Of each piece that's heard, and that it fades in over: 10 ms.
const STEP: usize = 480;
/// How far from its place it may be taken: more than a deep voice's longest wave.
const AROUND: usize = 720;
/// Every how many samples are compared at first, and every how many places.
const COARSE: usize = 4;

type Sample = [f32; 2];

#[derive(Default)]
pub struct Stretch {
    /// How the last piece goes on, to fade out.
    before: Vec<Sample>,
    /// Made, but not played yet.
    made: VecDeque<Sample>,
    /// Where the next piece's place is in what isn't played yet.
    at: f64,
}

/// How alike they are, from -1 to 1, by every `every`th sample.
fn alike(one: &[Sample], other: &[Sample], every: usize) -> f32 {
    let (mut both, mut of_one) = (0., f32::EPSILON);
    for (one, other) in one.iter().step_by(every).zip(other.iter().step_by(every)) {
        let (one, other) = (one[0] + one[1], other[0] + other[1]);
        both += one * other;
        of_one += one * one;
    }
    // By the other's loudness too, which is the same for all it's compared with.
    both / of_one.sqrt()
}

impl Stretch {
    /// Whether it's at work: once it is, it stays so to the end, as going back would be heard.
    pub fn is_on(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn made(&self) -> usize {
        self.made.len()
    }

    /// Whether nothing more is made of so many samples of the file.
    pub fn is_past(&self, count: usize) -> bool {
        self.at >= count as f64
    }

    /// How far what's played next is from the first of what isn't, in samples of the file.
    pub fn next(&self, speed: f64) -> f64 {
        self.at - self.made.len() as f64 * speed
    }

    pub fn take(&mut self) -> Option<Sample> {
        self.made.pop_front()
    }

    /// Leaves out so many samples of the file.
    pub fn skip(&mut self, count: f64) {
        self.made.clear();
        self.at += count.max(0.);
    }

    /// Makes the next piece from what isn't played yet. False if there isn't enough, unless that's `all` there is.
    pub fn step(&mut self, from: &[Sample], speed: f64, all: bool) -> bool {
        let place = self.at as usize;
        if place >= from.len() || !all && from.len() < place + AROUND + 2 * STEP {
            return false;
        }
        let start = if self.is_on() { self.best(from, place) } else { place };
        let part = |from_here: usize| {
            let part = from.iter().skip(from_here).copied();
            part.chain(std::iter::repeat([0.; 2])).take(STEP)
        };
        if self.is_on() {
            for (index, (new, old)) in part(start).zip(&self.before).enumerate() {
                let there = (index as f32 + 0.5) / STEP as f32;
                let mix = |new: f32, old: f32| old + (new - old) * there;
                self.made.push_back([mix(new[0], old[0]), mix(new[1], old[1])]);
            }
        } else {
            self.made.extend(part(start));
        }
        self.before = part(start + STEP).collect();
        self.at += STEP as f64 * speed;
        true
    }

    /// Where near `place` it goes on most like what's to fade out.
    fn best(&self, from: &[Sample], place: usize) -> usize {
        let last = (place + AROUND).min(from.len().saturating_sub(STEP));
        let first = place.saturating_sub(AROUND).min(last);
        let find = |places: &mut dyn Iterator<Item = usize>, every| {
            let how =
                |at: usize| (alike(from.get(at..).unwrap_or_default(), &self.before, every), at);
            places.map(how).max_by(|one, other| one.0.total_cmp(&other.0)).map(|(_, at)| at)
        };
        let near = find(&mut (first..=last).step_by(COARSE), COARSE).unwrap_or(first);
        let close = near.saturating_sub(COARSE).max(first)..=(near + COARSE).min(last);
        find(&mut close.into_iter(), 1).unwrap_or(near)
    }

    /// How many of the file's samples aren't needed any more. They're to be taken away.
    pub fn done(&mut self, there: usize) -> usize {
        let done = (self.at as usize).saturating_sub(AROUND).min(there);
        self.at -= done as f64;
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RATE;

    fn tone(pitch: f32, count: usize) -> Vec<Sample> {
        let wave = |n: usize| (n as f32 * pitch * std::f32::consts::TAU / RATE as f32).sin() * 0.5;
        (0..count).map(|n| [wave(n); 2]).collect()
    }

    fn stretched(mut from: Vec<Sample>, speed: f64) -> Vec<Sample> {
        let mut stretch = Stretch::default();
        let mut made = Vec::new();
        while stretch.step(&from, speed, true) {
            made.extend(std::iter::from_fn(|| stretch.take()));
            let done = stretch.done(from.len());
            from.drain(..done);
        }
        made
    }

    #[test]
    fn it_is_faster_but_no_higher() {
        for speed in [0.5, 1., 1.5, 2.] {
            for pitch in [90., 220., 1000.] {
                let second = RATE as usize;
                let made = stretched(tone(pitch, second), speed);
                let expected = second as f64 / speed;
                assert!(
                    (made.len() as f64 - expected).abs() <= STEP as f64,
                    "{speed} {}",
                    made.len()
                );
                // Away from the end, which runs into silence.
                let made = &made[..made.len() - 3 * STEP];
                let ups = made.windows(2).filter(|two| two[0][0] < 0. && two[1][0] >= 0.).count();
                let found = ups as f32 * RATE as f32 / made.len() as f32;
                assert!((found - pitch).abs() < pitch * 0.02 + 2., "{speed} {pitch} {found}");
                // Nothing clicks: no step is larger than the wave's own, or nearly.
                let steepest = 0.5 * pitch * std::f32::consts::TAU / RATE as f32;
                let step =
                    made.windows(2).map(|two| (two[1][0] - two[0][0]).abs()).fold(0., f32::max);
                assert!(step < steepest * 1.3 + 0.002, "{speed} {pitch} {step} {steepest}");
            }
        }
    }

    #[test]
    fn it_waits_for_enough() {
        let mut stretch = Stretch::default();
        let from = tone(220., AROUND + 2 * STEP);
        assert!(!stretch.step(&from[1..], 2., false) && !stretch.is_on());
        assert!(stretch.step(&from, 2., false) && stretch.is_on());
        assert_eq!((stretch.made(), stretch.next(2.)), (STEP, 0.));
        assert!(!stretch.step(&[], 2., true));
    }
}
