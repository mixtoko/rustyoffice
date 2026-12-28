//! A bounded randomized fuzzer for the parsers of untrusted files, in stable Rust (no
//! nightly, no cargo-fuzz): seeds made with the suite's own writers, mutated as bytes, XML,
//! ZIP packages and compound files, fed to the same entry points the app uses. The binary
//! (`main.rs`) adds the supervision: panics caught per input, hangs and memory blow-ups
//! detected, crashing inputs saved. See `docs/fuzzing.md`.
pub mod cfb;
#[cfg(feature = "typing")]
pub mod convert;
#[cfg(feature = "typing")]
pub mod mcp;
#[cfg(feature = "typing")]
pub mod updates;
pub mod mutate;
pub mod redact;
pub mod rng;
pub mod seeds;
pub mod targets;
#[cfg(feature = "typing")]
pub mod typing;

use rng::Rng;
use targets::{Runner, Target};

/// Inputs that were read as valid files, kept to mutate them further.
const POOL: usize = 64;

pub struct Fuzzer {
    pub target: Target,
    pub rng: Rng,
    seeds: Vec<Vec<u8>>,
    pool: Vec<Vec<u8>>,
    pub runner: Runner,
}

impl Fuzzer {
    pub fn new(target: Target, seed: u64) -> Fuzzer {
        Fuzzer { target, rng: Rng::new(seed), seeds: target.seeds(), pool: vec![], runner: Runner::default() }
    }
    pub fn num_seeds(&self) -> usize {
        self.seeds.len()
    }
    pub fn pool_len(&self) -> usize {
        self.pool.len()
    }
    /// The next input: a seed or a kept input, with one to a few mutations on top.
    pub fn input(&mut self) -> Vec<u8> {
        let r = &mut self.rng;
        #[cfg(feature = "typing")]
        if self.target == Target::Typing && !r.one_in(4) {
            return typing::script(r);
        }
        let from_pool = !self.pool.is_empty() && r.below(5) < 2;
        let base = if from_pool { r.pick(&self.pool) } else { r.pick(&self.seeds) };
        let mut b = base.clone();
        let other = if self.pool.is_empty() || r.one_in(2) { r.pick(&self.seeds) } else { r.pick(&self.pool) };
        let n = 1 + r.below(4);
        for _ in 0..n {
            self.target.mutate_once(r, &mut b, other);
        }
        b
    }
    /// Keeps an input that was read as a valid file (sometimes: the pool stays varied).
    pub fn keep(&mut self, b: Vec<u8>) {
        if !self.rng.one_in(3) {
            return;
        }
        if self.pool.len() < POOL {
            self.pool.push(b);
        } else {
            let i = self.rng.below(POOL);
            self.pool[i] = b;
        }
    }
    /// One input through the target, without any protection (the binary adds it).
    pub fn step(&mut self) -> bool {
        let b = self.input();
        let ok = self.runner.run(self.target, &b);
        if ok {
            self.keep(b);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    //! A few hundred inputs per target with a fixed seed, so that `cargo test` keeps
    //! exercising the parsers with broken files. A panic here is a bug in a parser: run the
    //! fuzzer binary with the same target to get the input saved.
    use super::*;

    fn quick(t: Target, n: usize) {
        let mut f = Fuzzer::new(t, 0x5EED);
        assert!(f.num_seeds() > 0);
        // The seeds themselves are valid files.
        let seeds = t.seeds();
        let valid = seeds.iter().filter(|s| f.runner.run(t, s)).count();
        assert!(valid > 0, "no seed of {} is read", t.name());
        for _ in 0..n {
            f.step();
        }
    }

    #[test]
    fn plain() {
        quick(Target::Plain, 300);
    }
    #[test]
    fn svg() {
        quick(Target::Svg, 400);
    }
    #[test]
    fn encryption() {
        quick(Target::Encryption, 300);
    }
    #[test]
    fn slides() {
        quick(Target::Slides, 200);
    }
    #[test]
    fn sheets() {
        quick(Target::Sheets, 300);
    }
    #[test]
    fn docx() {
        quick(Target::Docx, 200);
    }
    #[test]
    fn binary() {
        quick(Target::Binary, 200);
    }
    #[test]
    fn embedded() {
        quick(Target::Embedded, 200);
    }
    #[test]
    fn metafile() {
        quick(Target::Metafile, 300);
    }
    #[test]
    fn picture() {
        quick(Target::Picture, 300);
    }
    #[test]
    fn clipboard() {
        quick(Target::Clipboard, 100);
    }
    #[test]
    fn pdf() {
        quick(Target::Pdf, 300);
    }
    #[test]
    fn redact() {
        quick(Target::Redact, 100);
    }
    #[cfg(feature = "typing")]
    #[test]
    fn typing() {
        quick(Target::Typing, 60);
    }
    /// A few steps of a day with the program open, with each kind of document.
    #[cfg(feature = "typing")]
    #[test]
    fn short_days() {
        struct Nobody;
        impl rustyoffice::typing::Watch for Nobody {
            fn begin(&mut self) {}
            fn end(&mut self, _: &str, _: &str) {}
            fn look(&mut self, _: usize, _: &str) {}
        }
        for ext in ["docx", "odt", "rtf", "xlsx", "ods", "csv", "tsv", "pptx", "odp", "odg"] {
            let home = crate::targets::Home::new();
            let p = rustyoffice::typing::Plan { ext: ext.into(), seed: 5, steps: 60, every: 20, menus: false, reopen: true, only: None, minutes: None, file: None };
            rustyoffice::typing::Typist::default().day(&p, &home.0, &mut Nobody);
            let _ = std::fs::remove_dir_all(&home.0);
        }
    }
    #[cfg(feature = "typing")]
    #[test]
    fn convert() {
        quick(Target::Convert, 60);
    }
    #[cfg(feature = "typing")]
    #[test]
    fn mcp() {
        quick(Target::Mcp, 300);
    }
    #[cfg(feature = "typing")]
    #[test]
    fn updates() {
        quick(Target::Updates, 300);
    }
    #[test]
    fn signatures() {
        quick(Target::Signatures, 150);
    }
}
