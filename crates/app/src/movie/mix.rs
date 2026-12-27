//! The sounds of a video in one: each one is known by where it begins and ends, so what is heard at a
//! moment does not depend on how the frames were asked for. What together would be too loud is turned down
//! for as long as it is, instead of being cut at the top.
use super::{Sound, HZ};
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

/// Samples that are turned down together: a twentieth of a second.
const BLOCK: u64 = HZ as u64 / 20;
/// Something shorter is not started again and again.
const MIN_LOOP: u64 = HZ as u64 / 5;

/// A sound in its place. Everything is in samples of the video.
#[derive(Clone)]
pub struct Voice {
    pub sound: Arc<Sound>,
    pub from: u64,
    pub until: Option<u64>,
    /// How much of the sound had been heard before.
    pub skip: u64,
    pub again: bool,
}
impl Voice {
    fn long(&self) -> u64 {
        self.sound.samples.len() as u64 * HZ as u64 / self.sound.hz as u64
    }
    fn loops(&self) -> bool {
        self.again && self.long() >= MIN_LOOP
    }
    fn at(&self, n: u64) -> f32 {
        let Some(mut t) = n.checked_sub(self.from).filter(|_| self.until.is_none_or(|u| n < u)) else { return 0. };
        t += self.skip;
        if self.loops() {
            t %= self.long();
        }
        self.sound.at(t).unwrap_or(0.)
    }
    /// Nothing more is heard of it from there on.
    fn over(&self, n: u64) -> bool {
        self.until.is_some_and(|u| u <= n) || !self.loops() && n.saturating_sub(self.from) + self.skip > self.long()
    }
}
/// A moment of the video as a sample.
pub fn sample(ms: f64) -> u64 {
    (ms.max(0.) * HZ as f64 / 1000.).round() as u64
}

/// A piece already added up, and how much it has to be turned down.
struct Block {
    n: u64,
    sum: Vec<f32>,
    most: f32,
}
#[derive(Default)]
pub struct Mixer {
    /// Each voice with the number of whoever put it.
    voices: Vec<(u64, Voice)>,
    ready: VecDeque<Block>,
    /// Samples already given.
    given: u64,
}
impl Mixer {
    /// The voices of that number are these from now on, instead of the ones it had.
    pub fn set(&mut self, whose: u64, v: Vec<Voice>) {
        self.voices.retain(|x| x.0 != whose);
        self.voices.extend(v.into_iter().map(|v| (whose, v)));
        let now = self.given / BLOCK;
        self.ready.retain(|b| b.n < now);
    }
    pub fn add(&mut self, v: Voice) {
        // Nobody has this number.
        self.voices.push((u64::MAX, v));
        let now = self.given / BLOCK;
        self.ready.retain(|b| b.n < now);
    }
    fn block(&mut self, n: u64) -> &Block {
        if let Some(i) = self.ready.iter().position(|b| b.n == n) {
            return &self.ready[i];
        }
        let at = n * BLOCK;
        let mut sum = vec![0f32; BLOCK as usize];
        for (_, v) in self.voices.iter().filter(|v| v.1.from < at + BLOCK && !v.1.over(at)) {
            sum.iter_mut().zip(at..).for_each(|(s, n)| *s += v.at(n));
        }
        let loud = sum.iter().fold(0f32, |m, s| m.max(s.abs()));
        let most = if loud > i16::MAX as f32 { i16::MAX as f32 / loud } else { 1. };
        self.ready.push_back(Block { n, sum, most });
        if self.ready.len() > 4 {
            self.ready.pop_front();
        }
        &self.ready[self.ready.len() - 1]
    }
    /// The samples that go on: always the ones after the last ones given.
    pub fn take(&mut self, to: u64) -> Vec<i16> {
        let all: Range<u64> = self.given..to.max(self.given);
        let mut out = Vec::with_capacity((all.end - all.start) as usize);
        let mut at = all.start;
        while at < all.end {
            let n = at / BLOCK;
            let end = ((n + 1) * BLOCK).min(all.end);
            // Between two blocks, what the quieter one needs: in each one it is never more than its own.
            let before = if n == 0 { 1. } else { self.block(n - 1).most };
            let after = self.block(n + 1).most;
            let b = self.block(n);
            let (a, z) = (before.min(b.most), after.min(b.most));
            for t in at..end {
                let i = (t - n * BLOCK) as usize;
                let k = if a == 1. && z == 1. { 1. } else { a + (z - a) * i as f32 / BLOCK as f32 };
                out.push((b.sum[i] * k) as i16);
            }
            at = end;
        }
        self.given = all.end;
        self.voices.retain(|v| !v.1.over(at));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(v: i16, long: usize, from: u64) -> Voice {
        Voice { sound: Arc::new(Sound { hz: HZ, samples: vec![v; long] }), from, until: None, skip: 0, again: false }
    }
    #[test]
    fn what_is_too_loud_together_is_turned_down_and_not_cut() {
        let long = HZ as usize;
        let wave = |hz: f32| Voice { sound: Arc::new(Sound { hz: HZ, samples: (0..long).map(|i| ((i as f32 * hz * std::f32::consts::TAU / HZ as f32).sin() * 30_000.) as i16).collect() }), ..voice(0, 1, 0) };
        let mut m = Mixer::default();
        m.add(wave(440.));
        m.add(wave(660.));
        let v = m.take(HZ as u64);
        // Cut, many of them would be at the very top.
        assert!(v.iter().filter(|s| s.unsigned_abs() >= 32_766).count() < 200);
        assert!(v.iter().any(|s| *s > 30_000));
        // Alone, it is as it was.
        let mut m = Mixer::default();
        m.add(voice(1234, 100, 10));
        assert_eq!(m.take(200), (0..200).map(|i| if (10..110).contains(&i) { 1234 } else { 0 }).collect::<Vec<i16>>());
    }
    #[test]
    fn it_does_not_matter_how_it_is_asked_for() {
        let made = |step: u64| {
            let mut m = Mixer::default();
            m.add(voice(20_000, 30_000, 5_000));
            m.set(7, vec![Voice { until: Some(25_000), again: true, ..voice(25_000, 9_700, 11_111) }]);
            let mut v = vec![];
            for t in (0..40_000).step_by(step as usize) {
                v.extend(m.take(t + step));
            }
            v.truncate(40_000);
            v
        };
        assert!(made(1600) == made(12_000) && made(1600) == made(777));
    }
    #[test]
    fn voices_end_start_again_and_are_replaced() {
        let mut m = Mixer::default();
        let short = Voice { again: true, ..voice(5, MIN_LOOP as usize, 0) };
        m.set(1, vec![short.clone()]);
        assert!(m.take(50_000).iter().all(|s| *s == 5));
        m.set(1, vec![Voice { until: Some(50_010), ..short }]);
        assert_eq!(m.take(50_100).iter().filter(|s| **s == 5).count(), 10);
        assert!(m.voices.is_empty());
        // One that is almost nothing sounds once.
        m.set(1, vec![Voice { again: true, ..voice(5, 100, 60_000) }]);
        assert_eq!(m.take(90_000).iter().filter(|s| **s == 5).count(), 100);
        assert!(m.voices.is_empty());
        // From the middle of it.
        m.set(2, vec![Voice { skip: 90, ..voice(5, 100, 90_000) }]);
        assert_eq!(m.take(100_000).iter().filter(|s| **s == 5).count(), 10);
    }
}
