//! What a version is worth against another. Only the versions that this project gives are read, so
//! that a text from outside never becomes part of an address or of a file name.
use std::cmp::Ordering;
use std::fmt;

/// From less to more finished. `Other` is a build of one's own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Stage {
    Other,
    Alpha,
    Beta,
    Candidate,
    Release,
}
const STAGES: [(&str, Stage); 3] = [("alpha", Stage::Alpha), ("beta", Stage::Beta), ("rc", Stage::Candidate)];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Version {
    number: [u32; 3],
    stage: Stage,
    /// The `1` of `rc.1`.
    after: Vec<u32>,
}

/// As it is written: digits, without a sign nor zeros before.
fn number(s: &str) -> Option<u32> {
    (!s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit()) && (s.len() == 1 || !s.starts_with('0'))).then(|| s.parse().ok())?
}

impl Version {
    /// `1.0.0`, `0.14.1-beta`, `1.0.0-rc.1`; nothing else.
    pub fn read(s: &str) -> Option<Version> {
        let (n, stage) = s.split_once('-').map_or((s, None), |(n, x)| (n, Some(x)));
        let mut parts = n.split('.');
        let number3 = [number(parts.next()?)?, number(parts.next()?)?, number(parts.next()?)?];
        if parts.next().is_some() {
            return None;
        }
        let Some(stage) = stage else { return Some(Version { number: number3, stage: Stage::Release, after: vec![] }) };
        let mut parts = stage.split('.');
        let word = parts.next()?;
        let stage = STAGES.iter().find(|x| x.0 == word)?.1;
        let after: Vec<u32> = parts.map(number).collect::<Option<_>>()?;
        (after.len() <= 3).then_some(Version { number: number3, stage, after })
    }
    /// That of this program, which may be a build of one's own (`0.14.1-dev`): before all the others with its number.
    pub fn own(s: &str) -> Option<Version> {
        Version::read(s).or_else(|| Version::read(s.split_once('-')?.0).map(|v| Version { stage: Stage::Other, ..v }))
    }
    pub fn is_release(&self) -> bool {
        self.stage == Stage::Release
    }
}
impl Ord for Version {
    fn cmp(&self, o: &Version) -> Ordering {
        (self.number, self.stage, &self.after).cmp(&(o.number, o.stage, &o.after))
    }
}
impl PartialOrd for Version {
    fn partial_cmp(&self, o: &Version) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [a, b, c] = self.number;
        write!(f, "{a}.{b}.{c}")?;
        match STAGES.iter().find(|x| x.1 == self.stage) {
            Some(x) => write!(f, "-{}", x.0)?,
            None if self.stage == Stage::Other => write!(f, "-dev")?,
            None => {}
        }
        self.after.iter().try_for_each(|n| write!(f, ".{n}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn their_order() {
        let v = ["0.9.0", "0.10.0-dev", "0.10.0-alpha", "0.10.0-alpha.1", "0.10.0-beta", "0.10.0-beta.2", "0.10.0-beta.10", "0.10.0-rc.1", "0.10.0", "0.10.1-alpha", "0.11.0-alpha", "1.0.0-rc.1", "1.0.0", "1.0.1", "10.0.0"];
        let all: Vec<Version> = v.iter().map(|s| Version::own(s).unwrap()).collect();
        for (i, a) in all.iter().enumerate() {
            assert_eq!(a.to_string(), v[i]);
            for (j, b) in all.iter().enumerate() {
                assert_eq!(a.cmp(b), i.cmp(&j), "{a} {b}");
            }
        }
        assert!(Version::own(crate::support::VERSION).is_some());
    }
    #[test]
    fn what_is_no_version() {
        for s in ["", "v1.0.0", "1.0", "1.0.0.0", "1..0", "01.0.0", "+1.0.0", "-1.0.0", "1.0.0-", "1.0.0-dev", "1.0.0-beta.", "1.0.0-beta.x", "1.0.0-beta/../..", "1.0.0 ", "1.0.0-beta.1.2.3.4", "1234567.0.0", "1.0.0+1", "١.0.0"] {
            assert_eq!(Version::read(s), None, "{s:?}");
        }
        assert_eq!(Version::own("nothing"), None);
    }
}
