//! The PDF object syntax (ISO 32000-2, 7.2 and 7.3): a lexer over bytes and the objects it
//! builds. Everything is bounded: nesting depth, array and dictionary sizes, string lengths.
use ooxml::light_sort::LightSort as _;
use std::rc::Rc;

/// Deepest nesting of arrays and dictionaries.
pub const MAX_DEPTH: usize = 64;
/// Most entries in one array or dictionary.
const MAX_ITEMS: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Obj {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Str(Vec<u8>),
    Name(Vec<u8>),
    Array(Vec<Obj>),
    Dict(Dict),
    Stream(Rc<Stream>),
    Ref(u32, u16),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Dict(pub Vec<(Vec<u8>, Obj)>);

#[derive(Debug, PartialEq)]
pub struct Stream {
    pub dict: Dict,
    /// The data as it is in the file (already decrypted), still encoded by its filters.
    pub raw: Vec<u8>,
}

/// Most keys kept from one dictionary: most have a few dozen, but the images or fonts of a
/// scanned book may be one dictionary with one per page.
pub const MAX_KEYS: usize = 1 << 17;
/// Dictionaries with more keys than this are kept sorted, and searched by halves.
const SORTED: usize = 32;

impl Dict {
    /// The value of `k`; with the key repeated, the last one.
    pub fn get(&self, k: &[u8]) -> Option<&Obj> {
        if self.0.len() > SORTED {
            return self.0.binary_search_by(|(n, _)| n.as_slice().cmp(k)).ok().map(|i| &self.0[i].1);
        }
        self.0.iter().rev().find(|(n, _)| n == k).map(|x| &x.1)
    }
    pub fn insert(&mut self, k: &[u8], v: Obj) {
        if self.0.len() > SORTED {
            match self.0.binary_search_by(|(n, _)| n.as_slice().cmp(k)) {
                Ok(i) => self.0[i].1 = v,
                Err(i) => self.0.insert(i, (k.to_vec(), v)),
            }
            return;
        }
        match self.0.iter_mut().rev().find(|(n, _)| n == k) {
            Some(x) => x.1 = v,
            None => self.0.push((k.to_vec(), v)),
        }
        self.settle();
    }
    /// Once it has more than `SORTED` keys: sorted, each key once (the last value).
    fn settle(&mut self) {
        if self.0.len() <= SORTED {
            return;
        }
        // Stable: of the same key, the last one read stays last, and is the one kept.
        self.0.light_sort_by(|a, b| a.0.cmp(&b.0));
        let v = std::mem::take(&mut self.0);
        for e in v {
            match self.0.last_mut() {
                Some(l) if l.0 == e.0 => *l = e,
                _ => self.0.push(e),
            }
        }
    }
}

impl Obj {
    pub fn as_dict(&self) -> Option<&Dict> {
        match self {
            Obj::Dict(d) => Some(d),
            Obj::Stream(s) => Some(&s.dict),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Obj::Int(i) => Some(i as f64),
            Obj::Real(r) if r.is_finite() => Some(r),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Obj::Int(i) => Some(i),
            Obj::Real(r) if r.is_finite() && r.abs() < 9e15 => Some(r as i64),
            _ => None,
        }
    }
    pub fn as_name(&self) -> Option<&[u8]> {
        match self {
            Obj::Name(n) => Some(n),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&[u8]> {
        match self {
            Obj::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[Obj]> {
        match self {
            Obj::Array(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_stream(&self) -> Option<&Rc<Stream>> {
        match self {
            Obj::Stream(s) => Some(s),
            _ => None,
        }
    }
}

pub fn is_white(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'\0')
}
pub fn is_delim(c: u8) -> bool {
    matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}
fn is_regular(c: u8) -> bool {
    !is_white(c) && !is_delim(c)
}

/// A number as nearly all are written (a sign, some digits, perhaps a point among them): up to 15
/// digits, the division of two exact numbers gives the nearest one, as reading it slowly does.
fn plain(t: &[u8]) -> Option<Obj> {
    let (minus, d) = match t {
        [b'-', d @ ..] => (true, d),
        [b'+', d @ ..] => (false, d),
        d => (false, d),
    };
    if !(1..=16).contains(&d.len()) {
        return None;
    }
    let (mut n, mut digits, mut point) = (0i64, 0, None);
    for c in d {
        match c {
            b'0'..=b'9' => {
                n = n * 10 + (c - b'0') as i64;
                digits += 1;
            }
            b'.' if point.is_none() => point = Some(digits),
            _ => return None,
        }
    }
    if !(1..=15).contains(&digits) {
        return None;
    }
    Some(match point {
        None => Obj::Int(if minus { -n } else { n }),
        Some(p) => {
            const TENS: [f64; 16] = [1., 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15];
            let v = n as f64 / TENS[digits - p];
            Obj::Real(if minus { -v } else { v })
        }
    })
}

/// A token: an object, or a keyword (`obj`, `R`, an operator of a content stream…).
#[derive(Debug, PartialEq)]
pub enum Tok<'a> {
    Obj(Obj),
    Keyword(&'a [u8]),
    ArrayStart,
    ArrayEnd,
    DictStart,
    DictEnd,
}

pub struct Lexer<'a> {
    pub b: &'a [u8],
    pub pos: usize,
    /// A dictionary had more keys than are kept.
    pub cut: bool,
    /// Something was dropped or guessed: what other readers make of these bytes may differ.
    pub lossy: bool,
    /// A number or a string is written in a way the syntax does not allow.
    pub odd: bool,
}

impl<'a> Lexer<'a> {
    pub fn new(b: &'a [u8], pos: usize) -> Lexer<'a> {
        Lexer { b, pos: pos.min(b.len()), cut: false, lossy: false, odd: false }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }
    #[inline]
    pub fn skip_white(&mut self) {
        while let Some(c) = self.peek() {
            if is_white(c) {
                self.pos += 1;
            } else if c == b'%' {
                while let Some(c) = self.peek() {
                    if c == b'\n' || c == b'\r' {
                        break;
                    }
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }
    /// The next token, or `None` at the end.
    pub fn token(&mut self) -> Option<Tok<'a>> {
        self.skip_white();
        let c = self.peek()?;
        match c {
            b'[' => {
                self.pos += 1;
                Some(Tok::ArrayStart)
            }
            b']' => {
                self.pos += 1;
                Some(Tok::ArrayEnd)
            }
            b'<' if self.b.get(self.pos + 1) == Some(&b'<') => {
                self.pos += 2;
                Some(Tok::DictStart)
            }
            b'>' if self.b.get(self.pos + 1) == Some(&b'>') => {
                self.pos += 2;
                Some(Tok::DictEnd)
            }
            b'<' => Some(Tok::Obj(Obj::Str(self.hex_string()))),
            b'(' => Some(Tok::Obj(Obj::Str(self.literal_string()))),
            b'/' => Some(Tok::Obj(Obj::Name(self.name()))),
            b'0'..=b'9' | b'+' | b'-' | b'.' => Some(Tok::Obj(self.number())),
            _ => {
                let s = self.pos;
                while self.peek().is_some_and(is_regular) {
                    self.pos += 1;
                }
                if self.pos == s {
                    // A stray delimiter (`)`, `>`, `{`, `}`): taken as a keyword of one byte.
                    self.pos += 1;
                }
                let w = &self.b[s..self.pos];
                Some(match w {
                    b"true" => Tok::Obj(Obj::Bool(true)),
                    b"false" => Tok::Obj(Obj::Bool(false)),
                    b"null" => Tok::Obj(Obj::Null),
                    _ => Tok::Keyword(w),
                })
            }
        }
    }
    fn number(&mut self) -> Obj {
        let s = self.pos;
        self.pos += 1;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == b'.' || c == b'-' || c == b'+') {
            self.pos += 1;
        }
        let t = &self.b[s..self.pos];
        if let Some(n) = plain(t) {
            return n;
        }
        let digits = t.strip_prefix(b"-").or(t.strip_prefix(b"+")).unwrap_or(t);
        self.odd |= !digits.iter().any(u8::is_ascii_digit) || digits.iter().any(|c| matches!(c, b'-' | b'+')) || digits.iter().filter(|c| **c == b'.').count() > 1;
        let t = std::str::from_utf8(t).unwrap_or("0");
        if !t.contains('.') {
            // Signs in the middle (`1-2`) are an error some writers make: what parses is kept.
            if let Ok(i) = t.parse::<i64>() {
                return Obj::Int(i);
            }
        }
        // `--5`, `5.-`... the leading part that is a number.
        let mut t = t.trim_start_matches('+');
        if t.starts_with("--") {
            t = &t[1..];
        }
        let end = t.char_indices().skip(1).find(|(_, c)| *c == '-' || *c == '+').map_or(t.len(), |x| x.0);
        match t[..end].parse::<f64>() {
            Ok(v) if v.is_finite() => Obj::Real(v),
            _ => Obj::Int(0),
        }
    }
    fn name(&mut self) -> Vec<u8> {
        self.pos += 1;
        let mut o = vec![];
        while let Some(c) = self.peek().filter(|c| is_regular(*c)) {
            self.pos += 1;
            if c == b'#' {
                let h = |k: usize| self.b.get(k).and_then(|x| (*x as char).to_digit(16));
                if let (Some(a), Some(b)) = (h(self.pos), h(self.pos + 1)) {
                    o.push((a * 16 + b) as u8);
                    self.pos += 2;
                    continue;
                }
                self.odd = true;
            }
            if o.len() < 4096 {
                o.push(c);
            } else {
                self.lossy = true;
            }
        }
        o
    }
    fn hex_string(&mut self) -> Vec<u8> {
        self.pos += 1;
        let mut o = vec![];
        let mut half: Option<u32> = None;
        let mut closed = false;
        while let Some(c) = self.peek() {
            self.pos += 1;
            if c == b'>' {
                closed = true;
                break;
            }
            self.odd |= !c.is_ascii_hexdigit() && !is_white(c);
            if let Some(d) = (c as char).to_digit(16) {
                match half.take() {
                    Some(h) => o.push((h * 16 + d) as u8),
                    None => half = Some(d),
                }
            }
        }
        self.lossy |= !closed;
        if let Some(h) = half {
            o.push((h * 16) as u8);
        }
        o
    }
    fn literal_string(&mut self) -> Vec<u8> {
        self.pos += 1;
        let mut o = vec![];
        let mut depth = 1usize;
        while let Some(c) = self.peek() {
            self.pos += 1;
            match c {
                b'(' => {
                    depth += 1;
                    o.push(c);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    o.push(c);
                }
                b'\\' => {
                    let Some(e) = self.peek() else { break };
                    self.pos += 1;
                    match e {
                        b'n' => o.push(b'\n'),
                        b'r' => o.push(b'\r'),
                        b't' => o.push(b'\t'),
                        b'b' => o.push(8),
                        b'f' => o.push(12),
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut v = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(d @ b'0'..=b'7') => {
                                        v = v * 8 + (d - b'0') as u32;
                                        self.pos += 1;
                                    }
                                    _ => break,
                                }
                            }
                            o.push(v as u8);
                        }
                        x => o.push(x),
                    }
                }
                b'\r' => {
                    // An end of line in a string is a line feed, whatever its bytes.
                    if self.peek() == Some(b'\n') {
                        self.pos += 1;
                    }
                    o.push(b'\n');
                }
                _ => o.push(c),
            }
        }
        self.lossy |= depth > 0;
        o
    }

    /// One object (with `N G R` references); `None` if the bytes do not start one.
    pub fn object(&mut self, depth: usize) -> Option<Obj> {
        let t = self.token()?;
        self.object_from(t, depth)
    }
    pub fn object_from(&mut self, t: Tok<'a>, depth: usize) -> Option<Obj> {
        if depth > MAX_DEPTH {
            self.lossy = true;
            return None;
        }
        match t {
            Tok::Obj(Obj::Int(n)) => {
                // `N G R`?
                let save = self.pos;
                if let (Some(Tok::Obj(Obj::Int(g))), Some(Tok::Keyword(k))) = (self.token(), self.token()) {
                    if k == b"R" && (0..=u32::MAX as i64).contains(&n) && (0..=65535).contains(&g) {
                        return Some(Obj::Ref(n as u32, g as u16));
                    }
                }
                self.pos = save;
                Some(Obj::Int(n))
            }
            Tok::Obj(o) => Some(o),
            Tok::ArrayStart => {
                let mut v = vec![];
                loop {
                    match self.token() {
                        Some(Tok::ArrayEnd) => break,
                        None | Some(Tok::DictEnd) => {
                            self.lossy = true;
                            break;
                        }
                        Some(Tok::Keyword(_)) => self.lossy = true,
                        Some(t) => {
                            if let Some(o) = self.object_from(t, depth + 1) {
                                if v.len() < MAX_ITEMS {
                                    v.push(o);
                                } else {
                                    self.lossy = true;
                                }
                            } else {
                                self.lossy = true;
                                break;
                            }
                        }
                    }
                }
                Some(Obj::Array(v))
            }
            Tok::DictStart => Some(Obj::Dict(self.dict_rest(depth))),
            Tok::Keyword(_) | Tok::ArrayEnd | Tok::DictEnd => None,
        }
    }
    /// The rest of a dictionary after `<<`.
    pub fn dict_rest(&mut self, depth: usize) -> Dict {
        let mut d = Dict::default();
        loop {
            match self.token() {
                Some(Tok::DictEnd) => break,
                None => {
                    self.lossy = true;
                    break;
                }
                Some(Tok::Obj(Obj::Name(k))) => match self.token() {
                    Some(Tok::DictEnd) | None => {
                        self.lossy = true;
                        break;
                    }
                    // A keyword where a value should be is skipped.
                    Some(t) => {
                        if let Some(v) = self.object_from(t, depth + 1) {
                            if d.0.len() < MAX_KEYS {
                                d.0.push((k, v));
                            } else {
                                self.cut = true;
                            }
                        } else {
                            self.lossy = true;
                        }
                    }
                },
                Some(Tok::Keyword(k)) if k == b"stream" || k == b"endobj" => {
                    // Missing `>>`: stop before what follows.
                    self.pos -= k.len();
                    self.lossy = true;
                    break;
                }
                Some(_) => self.lossy = true,
            }
        }
        let read = d.0.len();
        d.settle();
        // A key was there twice, and one of its values is gone.
        self.lossy |= d.0.len() < read;
        d
    }
}

/// Parses one object from bytes.
#[cfg(test)]
pub fn parse(b: &[u8]) -> Option<Obj> {
    Lexer::new(b, 0).object(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects() {
        let o = parse(b"<< /Type /Page /Kids [1 0 R 2 0 R] /N -3.5 /S (a\\(b\\)\\101\\\nc) /H <48 69 9> /E true /Z null /A#20b 5 >>").unwrap();
        let d = o.as_dict().unwrap();
        assert_eq!(d.get(b"Type").unwrap().as_name(), Some(&b"Page"[..]));
        assert_eq!(d.get(b"Kids"), Some(&Obj::Array(vec![Obj::Ref(1, 0), Obj::Ref(2, 0)])));
        assert_eq!(d.get(b"N"), Some(&Obj::Real(-3.5)));
        assert_eq!(d.get(b"S").unwrap().as_str(), Some(&b"a(b)Ac"[..]));
        assert_eq!(d.get(b"H").unwrap().as_str(), Some(&b"Hi\x90"[..]));
        assert_eq!(d.get(b"E"), Some(&Obj::Bool(true)));
        assert_eq!(d.get(b"Z"), Some(&Obj::Null));
        assert_eq!(d.get(b"A b"), Some(&Obj::Int(5)));
        assert_eq!(parse(b"[1 2 R 3]"), Some(Obj::Array(vec![Obj::Ref(1, 2), Obj::Int(3)])));
        assert_eq!(parse(b"--5"), Some(Obj::Real(-5.)));
        assert_eq!(parse(b"1e400"), Some(Obj::Int(1)));
        assert_eq!(parse(b"( (nested) )").unwrap().as_str(), Some(&b" (nested) "[..]));
    }

    #[test]
    fn plain_numbers_are_the_same() {
        for t in ["0", "7", "-12", "+3", "1.5", "-.5", "5.", "-0.0", "0.1", "123456789.123456", "0.00000000000001", "999999999999999", "99999999999999.9", "595.276", "+0.3"] {
            let v: f64 = t.trim_start_matches('+').parse().unwrap();
            match plain(t.as_bytes()).unwrap() {
                Obj::Int(i) => assert!(!t.contains('.') && i as f64 == v, "{t}"),
                Obj::Real(r) => assert!(t.contains('.') && r.to_bits() == v.to_bits(), "{t}"),
                o => panic!("{t}: {o:?}"),
            }
        }
        let mut seed = 7u64;
        for i in 0..200_000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let t = format!("{}.{:0w$}", seed >> 44, (seed >> 8) % 10u64.pow(1 + i % 8), w = 1 + i as usize % 8);
            assert_eq!(plain(t.as_bytes()), Some(Obj::Real(t.parse().unwrap())), "{t}");
        }
        for t in ["", "-", ".", "1.2.3", "1-2", "--5", "1234567890123456", "1e5"] {
            assert_eq!(plain(t.as_bytes()), None, "{t}");
        }
    }
    #[test]
    fn broken_input_ends() {
        for b in [&b"<< /A [1 2"[..], b"[[[[[[", b"<< /A >>", b"(unterminated", b"<abc", b"/", b"]]>>", b"<< /A /B /C >>", b"\xff\xfe"] {
            let _ = parse(b);
        }
        let deep = "[".repeat(10_000);
        assert!(parse(deep.as_bytes()).is_some());
        let deep = "<< /A ".repeat(10_000);
        let _ = parse(deep.as_bytes());
    }
}
