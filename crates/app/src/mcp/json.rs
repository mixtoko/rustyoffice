//! JSON, as small as the protocol needs it: what comes in is of anybody, so there are limits to how
//! deep and how long it may be, and nothing in it makes the program stop.
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    List(Vec<Json>),
    /// In the order they are written. Of two with the same name the last one counts.
    Object(Vec<(String, Json)>),
}

/// One inside another. Nobody needs as many.
const DEEPEST: usize = 64;
/// Values in a message: each one takes more memory than what it is written with.
const MOST: usize = 200_000;

pub static NULL: Json = Json::Null;

impl Json {
    pub fn read(s: &str) -> Result<Json, String> {
        let mut r = Reader { s, at: 0, values: 0 };
        let v = r.value(0)?;
        r.space();
        if r.at < s.len() { Err(r.wrong("something after the end")) } else { Ok(v) }
    }
    /// What an object has with that name; null if it has none, or is no object.
    pub fn get(&self, k: &str) -> &Json {
        match self {
            Json::Object(v) => v.iter().rev().find(|x| x.0 == k).map_or(&NULL, |x| &x.1),
            _ => &NULL,
        }
    }
    pub fn str(&self) -> Option<&str> {
        if let Json::Str(s) = self { Some(s) } else { None }
    }
    pub fn int(&self) -> Option<i64> {
        match self {
            Json::Int(n) => Some(*n),
            // Some clients write 3 as 3.0.
            Json::Num(n) if n.fract() == 0. && n.abs() < 9e15 => Some(*n as i64),
            _ => None,
        }
    }
    pub fn bool(&self) -> Option<bool> {
        if let Json::Bool(b) = self { Some(*b) } else { None }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Json::Int(n) => Some(*n as f64),
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn list(&self) -> Option<&[Json]> {
        if let Json::List(v) = self { Some(v) } else { None }
    }
    pub fn is_null(&self) -> bool {
        *self == Json::Null
    }
    pub fn is_object(&self) -> bool {
        matches!(self, Json::Object(_))
    }
    /// In one line, as the protocol wants it.
    pub fn text(&self) -> String {
        let mut o = String::new();
        self.write(&mut o);
        o
    }
    fn write(&self, o: &mut String) {
        match self {
            Json::Null => o.push_str("null"),
            Json::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
            Json::Int(n) => drop(write!(o, "{n}")),
            // There is no other way to say those that are not a number.
            Json::Num(n) if !n.is_finite() => o.push_str("null"),
            Json::Num(n) => drop(write!(o, "{n}")),
            Json::Str(s) => quoted(s, o),
            Json::List(v) => {
                o.push('[');
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    x.write(o);
                }
                o.push(']');
            }
            Json::Object(v) => {
                o.push('{');
                for (i, (k, x)) in v.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    quoted(k, o);
                    o.push(':');
                    x.write(o);
                }
                o.push('}');
            }
        }
    }
}
fn quoted(s: &str, o: &mut String) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            // Those two end a line for some readers, and a message is a line.
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => drop(write!(o, "\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
}

impl From<&str> for Json {
    fn from(s: &str) -> Json {
        Json::Str(s.into())
    }
}
impl From<String> for Json {
    fn from(s: String) -> Json {
        Json::Str(s)
    }
}
impl From<bool> for Json {
    fn from(b: bool) -> Json {
        Json::Bool(b)
    }
}
impl From<usize> for Json {
    fn from(n: usize) -> Json {
        Json::Int(n as i64)
    }
}
impl From<u32> for Json {
    fn from(n: u32) -> Json {
        Json::Int(n.into())
    }
}
impl From<f64> for Json {
    fn from(n: f64) -> Json {
        if n.fract() == 0. && n.abs() < 9e15 { Json::Int(n as i64) } else { Json::Num(n) }
    }
}
impl From<Vec<Json>> for Json {
    fn from(v: Vec<Json>) -> Json {
        Json::List(v)
    }
}
impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(v: Option<T>) -> Json {
        v.map_or(Json::Null, Into::into)
    }
}
/// `object!{"a": 1usize, "b": "x"}`.
macro_rules! object {
    ($($k:literal : $v:expr),* $(,)?) => { $crate::mcp::json::Json::Object(vec![$(($k.to_string(), $crate::mcp::json::Json::from($v))),*]) };
}
pub(super) use object;

struct Reader<'a> {
    s: &'a str,
    at: usize,
    values: usize,
}
impl Reader<'_> {
    fn wrong(&self, what: &str) -> String {
        format!("{what}, at byte {}", self.at)
    }
    fn byte(&self) -> Option<u8> {
        self.s.as_bytes().get(self.at).copied()
    }
    fn space(&mut self) {
        while matches!(self.byte(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }
    fn word(&mut self, w: &str, v: Json) -> Result<Json, String> {
        if self.s[self.at..].starts_with(w) {
            self.at += w.len();
            return Ok(v);
        }
        Err(self.wrong("not a value"))
    }
    fn value(&mut self, depth: usize) -> Result<Json, String> {
        self.values += 1;
        if depth >= DEEPEST || self.values > MOST {
            return Err(self.wrong("too many values, or too deep"));
        }
        self.space();
        match self.byte() {
            Some(b'{') => {
                self.at += 1;
                let mut v = vec![];
                loop {
                    self.space();
                    match self.byte() {
                        Some(b'}') if v.is_empty() => break,
                        Some(b'"') => {}
                        _ => return Err(self.wrong("a name was expected")),
                    }
                    let k = self.string()?;
                    self.space();
                    if self.byte() != Some(b':') {
                        return Err(self.wrong("a colon was expected"));
                    }
                    self.at += 1;
                    v.push((k, self.value(depth + 1)?));
                    self.space();
                    match self.byte() {
                        Some(b',') => self.at += 1,
                        Some(b'}') => break,
                        _ => return Err(self.wrong("an object that does not end")),
                    }
                }
                self.at += 1;
                Ok(Json::Object(v))
            }
            Some(b'[') => {
                self.at += 1;
                let mut v = vec![];
                self.space();
                while v.is_empty() && self.byte() != Some(b']') || !v.is_empty() {
                    v.push(self.value(depth + 1)?);
                    self.space();
                    match self.byte() {
                        Some(b',') => self.at += 1,
                        Some(b']') => break,
                        _ => return Err(self.wrong("a list that does not end")),
                    }
                }
                self.at += 1;
                Ok(Json::List(v))
            }
            Some(b'"') => self.string().map(Json::Str),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(self.wrong("not a value")),
        }
    }
    fn digits(&mut self) -> usize {
        let from = self.at;
        while matches!(self.byte(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        self.at - from
    }
    fn number(&mut self) -> Result<Json, String> {
        let from = self.at;
        if self.byte() == Some(b'-') {
            self.at += 1;
        }
        let zero = self.byte() == Some(b'0');
        let n = self.digits();
        let (mut good, mut whole) = (n == 1 || n > 1 && !zero, true);
        if self.byte() == Some(b'.') {
            self.at += 1;
            whole = false;
            good &= self.digits() > 0;
        }
        if matches!(self.byte(), Some(b'e' | b'E')) {
            self.at += 1;
            whole = false;
            if matches!(self.byte(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            good &= self.digits() > 0;
        }
        let s = &self.s[from..self.at];
        if !good {
            return Err(self.wrong("not a number"));
        }
        if let (true, Ok(n)) = (whole, s.parse()) {
            return Ok(Json::Int(n));
        }
        s.parse().ok().filter(|n: &f64| n.is_finite()).map(Json::from).ok_or_else(|| self.wrong("not a number"))
    }
    /// Four digits of an escape.
    fn four(&mut self) -> Result<u32, String> {
        let h = self.s.as_bytes().get(self.at..self.at + 4).filter(|b| b.iter().all(u8::is_ascii_hexdigit)).ok_or_else(|| self.wrong("a wrong escape"))?;
        self.at += 4;
        Ok(h.iter().fold(0, |n, b| n * 16 + (*b as char).to_digit(16).unwrap_or(0)))
    }
    fn string(&mut self) -> Result<String, String> {
        self.at += 1;
        let mut o = String::new();
        loop {
            let rest = &self.s[self.at..];
            let n = rest.bytes().position(|b| matches!(b, b'"' | b'\\' | 0..=0x1f)).ok_or_else(|| self.wrong("a text that does not end"))?;
            o.push_str(&rest[..n]);
            self.at += n + 1;
            match rest.as_bytes()[n] {
                b'"' => return Ok(o),
                b'\\' => {}
                _ => return Err(self.wrong("a control character in a text")),
            }
            let e = self.byte();
            self.at += 1;
            o.push(match e {
                Some(c @ (b'"' | b'\\' | b'/')) => c as char,
                Some(b'n') => '\n',
                Some(b't') => '\t',
                Some(b'r') => '\r',
                Some(b'b') => '\u{8}',
                Some(b'f') => '\u{c}',
                Some(b'u') => {
                    let mut c = self.four()?;
                    if (0xD800..0xDC00).contains(&c) && self.s.as_bytes()[self.at..].starts_with(b"\\u") {
                        let back = self.at;
                        self.at += 2;
                        let low = self.four()?;
                        if (0xDC00..0xE000).contains(&low) {
                            c = 0x10000 + ((c - 0xD800) << 10) + (low - 0xDC00);
                        } else {
                            self.at = back;
                        }
                    }
                    // Half a letter is none.
                    char::from_u32(c).unwrap_or(char::REPLACEMENT_CHARACTER)
                }
                _ => {
                    self.at -= 1;
                    return Err(self.wrong("a wrong escape"));
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_read_and_written() {
        let s = r#"{"a":[1,-2.5,1e3,true,false,null,[],{}],"b":"x\"\\\n\u0001ñ😀","a b":{"c":""}}"#;
        let v = Json::read(s).unwrap();
        assert_eq!(v.text(), s.replace("1e3", "1000"));
        assert_eq!(Json::read(&v.text()).unwrap(), v);
        assert_eq!(v.get("a").list().unwrap().len(), 8);
        assert_eq!(Json::read(r#""\ud83d\ude00\ud83dx\ude00\/\u2028""#).unwrap(), Json::from("😀\u{fffd}x\u{fffd}/\u{2028}"));
        assert_eq!(Json::from("\u{2028}\u{85}").text(), r#""\u2028\u0085""#);
        assert_eq!(Json::read(r#"{"a":1,"a":2}"#).unwrap().get("a").int(), Some(2));
        assert_eq!((Json::read("3.0").unwrap().int(), Json::read("3.5").unwrap().int()), (Some(3), None));
        assert_eq!(Json::read("123456789012345678").unwrap().text(), "123456789012345678");
    }
    #[test]
    fn what_is_wrong_is_an_error() {
        for s in ["", " ", "{", "[", "[1,]", "[,]", "{,}", "{\"a\"}", "{\"a\":}", "{\"a\":1,}", "01", "-", "1.", ".5", "1e", "1e999", "+1", "tru", "nul", "\"", "\"\\", "\"\\x\"", "\"\\u12\"", "\"\\u12é4\"", "\"\\ud83d\\u\"", "\"\n\"", "1 2", "{1:2}", "'a'", "\u{feff}1", "NaN", "é"] {
            assert!(Json::read(s).is_err(), "{s:?}");
        }
        assert!(Json::read(&"[".repeat(1 << 20)).is_err());
        assert!(Json::read(&format!("{}{}", "[".repeat(65), "]".repeat(65))).is_err());
        assert!(Json::read(&format!("{}{}", "[".repeat(64), "]".repeat(64))).is_ok());
        assert!(Json::read(&format!("[{}0]", "0,".repeat(MOST))).is_err());
    }
}
