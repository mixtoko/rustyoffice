//! A message too long to be read still goes by: what its first level says is kept, for the answer to say
//! to which request it is.
use super::json::Json;

/// What is kept of it at most. Whoever writes a longer first level gets an answer without a name.
const MOST: usize = 4096;

/// The first level of an object, with a null instead of each list and object that it has inside.
#[derive(Debug, Default, PartialEq)]
pub struct Outline {
    kept: Vec<u8>,
    depth: usize,
    in_text: bool,
    escaped: bool,
    lost: bool,
}
impl Outline {
    pub fn add(&mut self, part: &[u8]) {
        for &b in part {
            let first = self.depth <= 1;
            if self.in_text {
                self.keep(first, &[b]);
                (self.in_text, self.escaped) = (self.escaped || b != b'"', !self.escaped && b == b'\\');
                continue;
            }
            match b {
                b' ' | b'\t' | b'\r' => {}
                b'{' | b'[' => {
                    self.keep(first, if self.depth == 0 { &[b'{'] } else { b"null" });
                    self.lost |= self.depth == 0 && b == b'[';
                    self.depth += 1;
                }
                b'}' | b']' => {
                    self.lost |= self.depth == 0;
                    self.keep(first, b"}");
                    self.depth = self.depth.saturating_sub(1);
                }
                _ => {
                    self.in_text = b == b'"';
                    self.keep(first, &[b]);
                }
            }
        }
    }
    fn keep(&mut self, first: bool, b: &[u8]) {
        if first && !self.lost {
            self.lost = self.kept.len() + b.len() > MOST;
            self.kept.extend_from_slice(b);
        }
    }
    /// The message without what is inside, if it was one.
    pub fn read(&self) -> Option<Json> {
        let whole = !self.lost && !self.in_text && self.depth == 0;
        Json::read(std::str::from_utf8(&self.kept).ok().filter(|_| whole)?).ok()
    }
}
