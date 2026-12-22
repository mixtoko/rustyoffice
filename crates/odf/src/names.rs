//! Names that must not repeat, given out without comparing each with all the others: a file may
//! have thousands of sheets, columns or styles with the same one.
use std::collections::{HashMap, HashSet};

/// The names taken so far; `a` and `A` are the same one.
#[derive(Debug, Default)]
pub(crate) struct Names {
    taken: HashSet<String>,
    /// The next number to try, by what the names made from one have in common.
    next: HashMap<String, u32>,
}

impl Names {
    pub fn new<S: AsRef<str>>(taken: impl IntoIterator<Item = S>) -> Names {
        Names { taken: taken.into_iter().map(|s| s.as_ref().to_ascii_lowercase()).collect(), next: HashMap::new() }
    }
    /// `name` if it is free; if not, `numbered` with the first number from 2 that is. Names once
    /// taken stay so, and what `numbered` makes depends only on `numbered(0)` and the number.
    pub fn free(&mut self, name: String, numbered: impl Fn(u32) -> String) -> String {
        if self.taken.insert(name.to_ascii_lowercase()) {
            return name;
        }
        let k = self.next.entry(numbered(0).to_ascii_lowercase()).or_insert(2);
        loop {
            let x = numbered(*k);
            *k += 1;
            if self.taken.insert(x.to_ascii_lowercase()) {
                return x;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_free_number() {
        let mut n = Names::new(["Default"]);
        let mut free = |s: &str| n.free(s.into(), |k| format!("{s}_{k}"));
        assert_eq!(["a", "b_2", "A", "b", "b", "a_4", "a", "a", "default"].map(&mut free), ["a", "b_2", "A_2", "b", "b_3", "a_4", "a_3", "a_5", "default_2"]);
    }
}
