//! Small streaming XML reader with limits, and a light tree for small parts. In a crate of its own
//! because it is what takes most of the time of opening a file: it is built for speed while the
//! crates that use it are built for size, and it has no generic code, so it is there only once.
use memchr::{memchr, memmem};
#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::*;
use std::borrow::Cow;
use std::fmt;
use std::io::Read;
use std::ops::Range;

const BLOCK: usize = 64 * 1024;
const MAX_TOKEN: usize = 64 << 20;
/// More than this is not kept: see `Reader::keep`.
const MAX_KEPT: usize = 256 << 10;
pub const MAX_DEPTH: usize = 256;
/// Why something is corrupt: it closes more than it opens.
pub const UNBALANCED: &str = "XML mal cerrado";
/// Elements and attributes kept in trees per part (about 600 MB).
pub const MAX_NODES: usize = 6_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ev {
    Open,
    Close,
    Text,
    End,
}

#[derive(Debug, Clone)]
pub enum Error {
    Corrupt(String),
    Protected,
    Large,
    Io(String),
    /// It could not be written.
    Write(String),
}

impl Error {
    pub fn from_io(e: std::io::Error) -> Error {
        if e.to_string() == TOO_LARGE_MARK {
            Error::Large
        } else {
            Error::Corrupt(format!("no se pudo descomprimir ({e})"))
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Corrupt(d) => write!(f, "El archivo está dañado o no es válido: {d}."),
            Error::Protected => write!(
                f,
                "El archivo tiene contraseña o usa un formato antiguo con otra extensión."
            ),
            Error::Large => write!(f, "El archivo es demasiado grande para abrirlo con seguridad."),
            Error::Io(e) => write!(f, "No se pudo leer el archivo: {e}."),
            Error::Write(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for Error {}

/// The message of the read error that means that a part goes over its limit.
pub const TOO_LARGE_MARK: &str = "oficina: parte demasiado grande";

/// Each `next` invalidates the data of the previous event.
pub struct Reader<'a> {
    r: Box<dyn Read + 'a>,
    buf: Vec<u8>,
    pos: usize,
    eof: bool,
    name: Range<usize>,
    data: Range<usize>,
    cdata: bool,
    pending_end: bool,
    depth: usize,
    nodes: usize,
    /// Where the attributes of a node are gathered, to keep each list with the room it needs.
    gathered: Vec<(Box<str>, Box<str>)>,
    /// Whether the points of a chart go together: see `Node::points`.
    together: bool,
    /// Bytes that have already left `buf`.
    passed: u64,
    /// What there has been since `keep`.
    kept: Option<Vec<u8>>,
}

/// What ends the position of a point, and its value, where they go together. XML has neither.
const VALUE: char = '\u{1}';
const POINT: char = '\u{2}';

/// The same as `str::trim`, for the figures of the cells, which nearly never have a space: if both ends
/// are a printed ASCII character there is nothing to look for.
#[inline]
pub fn trimmed(s: &str) -> &str {
    let printed = |b: Option<&u8>| b.is_some_and(u8::is_ascii_graphic);
    if printed(s.as_bytes().first()) && printed(s.as_bytes().last()) { s } else { s.trim() }
}
/// The number that an attribute says.
pub fn number<T: std::str::FromStr>(v: &[u8]) -> Option<T> {
    trimmed(std::str::from_utf8(v).ok()?).parse().ok()
}
pub fn local(n: &[u8]) -> &[u8] {
    match memchr(b':', n) {
        Some(i) => &n[i + 1..],
        None => n,
    }
}

/// The text, if all of it is ASCII and there is no `&`: nearly all the attributes, which are short. Eight
/// bytes at a time, the last ones seen twice if need be.
#[inline]
fn as_is(b: &[u8]) -> Option<&str> {
    const ONE: u64 = 0x0101_0101_0101_0101;
    // The high bit of some byte, if any of them has it or is `&`.
    let other = |v: u64| {
        let amp = v ^ ONE * b'&' as u64;
        (v | amp.wrapping_sub(ONE) & !amp) & ONE << 7
    };
    let other = if let (Some(first), Some(last)) = (b.first_chunk(), b.last_chunk()) {
        b.chunks_exact(8).skip(1).fold(other(u64::from_le_bytes(*first)) | other(u64::from_le_bytes(*last)), |o, c| o | other(u64::from_le_bytes(c.try_into().unwrap_or_default())))
    } else if let (Some(first), Some(last)) = (b.first_chunk(), b.last_chunk()) {
        other(u32::from_le_bytes(*first) as u64 | (u32::from_le_bytes(*last) as u64) << 32)
    } else {
        b.iter().fold(0, |o, c| o | other(*c as u64))
    };
    // SAFETY: ASCII is UTF-8.
    (other == 0).then(|| unsafe { std::str::from_utf8_unchecked(b) })
}
/// The same, added to `o`: what has nothing to change goes straight in.
pub fn unescape_into(o: &mut String, b: &[u8]) {
    match as_is(b) {
        Some(s) => o.push_str(s),
        None => o.push_str(&unescape(b)),
    }
}

thread_local! {
    static LOOSE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Whether this thread has read some `&` that starts nothing since the last time it was asked: other
/// programs do not open that.
pub fn loose_amps_seen() -> bool {
    LOOSE.take()
}
pub fn unescape(b: &[u8]) -> Cow<'_, str> {
    if let Some(s) = as_is(b) {
        return Cow::Borrowed(s);
    }
    // Nearly always it is right: finding out where it is not takes longer.
    let s = std::str::from_utf8(b).map_or_else(|_| String::from_utf8_lossy(b), Cow::Borrowed);
    if memchr(b'&', b).is_none() {
        return s;
    }
    let mut o = String::with_capacity(s.len());
    let mut rest: &str = &s;
    while let Some(i) = rest.find('&') {
        o.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.bytes().take(12).position(|c| c == b';');
        let c = end.and_then(|f| match &rest[1..f] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            e => {
                let e = e.strip_prefix('#')?;
                let n = match e.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok()?,
                    None => e.parse().ok()?,
                };
                char::from_u32(n)
            }
        });
        match (c, end) {
            (Some(c), Some(f)) => {
                o.push(c);
                rest = &rest[f + 1..];
            }
            _ => {
                LOOSE.set(true);
                o.push('&');
                rest = &rest[1..];
            }
        }
    }
    o.push_str(rest);
    Cow::Owned(o)
}

/// What ends each stretch of a tag, by its byte.
const SPACE: u8 = 1;
const QUOTE: u8 = 2;
const END: u8 = 4;
const COLON: u8 = 8;
const KIND: [u8; 256] = {
    let mut t = [0; 256];
    // The same as `is_ascii_whitespace`.
    (t[b' ' as usize], t[b'\t' as usize], t[b'\n' as usize], t[b'\r' as usize], t[0x0C]) = (SPACE, SPACE, SPACE, SPACE, SPACE);
    (t[b'"' as usize], t[b'\'' as usize]) = (QUOTE, QUOTE);
    t[b'>' as usize] = END;
    t[b':' as usize] = COLON;
    t
};
/// The first byte from `from` on that is one of some: `many` tells them among sixteen, and `one` alone.
/// Sixteen at a time where every processor can (x86-64): one by one, most of the time of reading XML went in this.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn first(b: &[u8], from: usize, many: impl Fn(__m128i) -> __m128i, one: impl Fn(u8) -> bool) -> Option<usize> {
    let mut i = from;
    while let Some(x) = b.get(i..).and_then(|b| b.first_chunk::<16>()) {
        // SAFETY: SSE2 is part of x86-64, and the sixteen bytes read are those of `x`.
        let found = unsafe { _mm_movemask_epi8(many(_mm_loadu_si128(x.as_ptr().cast()))) };
        if found != 0 {
            return Some(i + found.trailing_zeros() as usize);
        }
        i += 16;
    }
    Some(i + b.get(i..)?.iter().position(|c| one(*c))?)
}
/// Which of sixteen bytes are `c`.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn are(x: __m128i, c: u8) -> __m128i {
    // SAFETY: as above.
    unsafe { _mm_cmpeq_epi8(x, _mm_set1_epi8(c as i8)) }
}
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn or(a: __m128i, b: __m128i) -> __m128i {
    // SAFETY: as above.
    unsafe { _mm_or_si128(a, b) }
}
/// Where it is, if it is here.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn byte(c: u8, b: &[u8], from: usize) -> Option<usize> {
    first(b, from, |x| are(x, c), |x| x == c)
}
#[cfg(not(target_arch = "x86_64"))]
#[inline(always)]
fn byte(c: u8, b: &[u8], from: usize) -> Option<usize> {
    Some(from + b.get(from..)?.iter().position(|x| *x == c)?)
}
/// The first quote or `>`.
#[inline(always)]
fn quote_or_end(b: &[u8], from: usize) -> Option<usize> {
    let one = |c| KIND[c as usize] & (QUOTE | END) != 0;
    #[cfg(target_arch = "x86_64")]
    {
        first(b, from, |x| or(or(are(x, b'"'), are(x, b'\'')), are(x, b'>')), one)
    }
    #[cfg(not(target_arch = "x86_64"))]
    Some(from + b.get(from..)?.iter().position(|c| one(*c))?)
}
/// What may end a name or its prefix: a space or anything below it, `:`, `>` or a quote.
#[inline(always)]
fn name_stop(b: &[u8], from: usize) -> Option<usize> {
    let one = |c| c <= b' ' || KIND[c as usize] != 0;
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: SSE2 is part of x86-64. The least of a byte and a space is the byte itself.
        let low = |x| unsafe { _mm_cmpeq_epi8(_mm_min_epu8(x, _mm_set1_epi8(b' ' as i8)), x) };
        first(b, from, |x| or(or(or(are(x, b':'), are(x, b'>')), or(are(x, b'"'), are(x, b'\''))), low(x)), one)
    }
    #[cfg(not(target_arch = "x86_64"))]
    Some(from + b.get(from..)?.iter().position(|c| one(*c))?)
}
/// The same as `byte`: most values and texts are a few letters long, and what searches in long ones takes a while
/// to begin.
#[inline]
fn soon(c: u8, b: &[u8]) -> Option<usize> {
    let near = b.len().min(32);
    match byte(c, &b[..near], 0) {
        Some(i) => Some(i),
        None => memchr(c, &b[near..]).map(|i| near + i),
    }
}
/// A tag that is here whole: where its name begins and ends, without its prefix, and its `>`.
/// `None` for the odd ones too, which are read the slow way.
#[inline]
fn whole_tag(b: &[u8]) -> Option<(usize, usize, usize)> {
    let begin = if b.get(1) == Some(&b'/') { 2 } else { 1 };
    let (mut i, mut name) = (begin, begin);
    let name_end = loop {
        let mut c = *b.get(i)?;
        if KIND[c as usize] == 0 {
            // Many are a letter or two.
            if i < begin + 2 {
                i += 1;
                continue;
            }
            i = name_stop(b, i)?;
            c = b[i];
        }
        if c == b'>' {
            return Some((name, i, i));
        }
        let kind = KIND[c as usize];
        if kind == SPACE {
            break i;
        }
        if kind == QUOTE {
            return None;
        }
        if kind == COLON && name == begin {
            name = i + 1;
        }
        i += 1;
    };
    loop {
        i = quote_or_end(b, i)?;
        match b[i] {
            b'>' => return Some((name, name_end, i)),
            c => i += soon(c, &b[i + 1..])? + 2,
        }
    }
}

impl<'a> Reader<'a> {
    pub fn new(r: impl Read + 'a) -> Result<Reader<'a>, Error> {
        Reader::with(Box::new(r), Vec::new(), false)
    }
    /// Of something that is in memory. A short one is there from the beginning.
    pub fn of(b: &'a [u8]) -> Result<Reader<'a>, Error> {
        if b.len() > BLOCK {
            return Reader::new(b);
        }
        Reader::with(Box::new(std::io::empty()), b.to_vec(), true)
    }
    fn with(r: Box<dyn Read + 'a>, buf: Vec<u8>, eof: bool) -> Result<Reader<'a>, Error> {
        let mut l = Reader {
            r,
            buf,
            pos: 0,
            eof,
            name: 0..0,
            data: 0..0,
            cdata: false,
            pending_end: false,
            depth: 0,
            nodes: 0,
            gathered: vec![],
            together: false,
            passed: 0,
            kept: None,
        };
        if !eof {
            l.read_more()?;
        }
        match l.buf.get(..2) {
            Some([0xFF, 0xFE]) => l.from_utf16(u16::from_le_bytes)?,
            Some([0xFE, 0xFF]) => l.from_utf16(u16::from_be_bytes)?,
            _ => {}
        }
        if l.buf.starts_with(&[0xEF, 0xBB, 0xBF]) {
            l.pos = 3;
        }
        Ok(l)
    }

    fn from_utf16(&mut self, f: fn([u8; 2]) -> u16) -> Result<(), Error> {
        while !self.eof {
            self.read_more()?;
            if self.buf.len() > MAX_TOKEN {
                return Err(Error::Large);
            }
        }
        let u: Vec<u16> = self.buf[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect();
        self.buf = String::from_utf16_lossy(&u).into_bytes();
        // It is not what there is in the file.
        self.passed = 1;
        Ok(())
    }

    /// Appends data at the end without moving what was already read.
    fn read_more(&mut self) -> Result<(), Error> {
        let n = self.buf.len();
        if n - self.pos.min(n) > MAX_TOKEN {
            return Err(Error::Large);
        }
        self.buf.resize(n + BLOCK, 0);
        let mut read = 0;
        while read < BLOCK {
            match self.r.read(&mut self.buf[n + read..]) {
                Ok(0) => {
                    self.eof = true;
                    break;
                }
                Ok(k) => read += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    self.buf.truncate(n);
                    return Err(Error::from_io(e));
                }
            }
        }
        self.buf.truncate(n + read);
        if self.kept.as_ref().is_some_and(|k| k.len() > MAX_KEPT) {
            self.kept = None;
        }
        if let Some(k) = &mut self.kept {
            k.extend_from_slice(&self.buf[n..]);
        }
        Ok(())
    }

    /// How many bytes come before what is next. Only of what is not converted when it is read.
    pub fn place(&self) -> u64 {
        self.passed + self.pos as u64
    }
    /// All that has been read, while it is still here: the beginning, if it is not very long.
    pub fn so_far(&self) -> Option<&[u8]> {
        (self.passed == 0 && self.pos <= MAX_KEPT).then(|| &self.buf[..self.pos])
    }
    /// What comes from here on is kept as it is, as well as being read: see `take_kept`.
    pub fn keep(&mut self) {
        self.kept = Some(self.buf[self.pos..].to_vec());
    }
    /// What has been read since `keep`.
    pub fn take_kept(&mut self) -> Option<Vec<u8>> {
        self.kept.take()
    }

    fn find(&mut self, from: usize, needle: &[u8]) -> Result<usize, Error> {
        let mut d = from;
        loop {
            if d <= self.buf.len() {
                if let Some(i) = memmem::find(&self.buf[d..], needle) {
                    return Ok(d + i);
                }
            }
            if self.eof {
                return Err(Error::Corrupt("XML incompleto".into()));
            }
            d = self.buf.len().saturating_sub(needle.len()).max(from);
            self.read_more()?;
        }
    }

    /// Position of the `>` that closes the tag, without being fooled by quotes.
    fn tag_end(&mut self) -> Result<usize, Error> {
        let mut i = self.pos + 1;
        let mut quote = 0u8;
        loop {
            while i < self.buf.len() {
                let c = self.buf[i];
                if quote != 0 {
                    match memchr(quote, &self.buf[i..]) {
                        Some(k) => {
                            i += k;
                            quote = 0;
                        }
                        None => {
                            i = self.buf.len();
                            continue;
                        }
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = c;
                } else if c == b'>' {
                    return Ok(i);
                }
                i += 1;
            }
            if self.eof {
                return Err(Error::Corrupt("XML incompleto".into()));
            }
            self.read_more()?;
        }
    }

    pub fn next(&mut self) -> Result<Ev, Error> {
        if self.pending_end {
            self.pending_end = false;
            self.depth -= 1;
            return Ok(Ev::Close);
        }
        loop {
            if self.pos >= BLOCK {
                let p = self.pos;
                self.buf.copy_within(p.., 0);
                self.buf.truncate(self.buf.len() - p);
                self.pos = 0;
                self.passed += p as u64;
            }
            while self.buf.len() - self.pos < 9 && !self.eof {
                self.read_more()?;
            }
            if self.pos >= self.buf.len() {
                if self.depth > 0 {
                    return Err(Error::Corrupt("XML incompleto".into()));
                }
                return Ok(Ev::End);
            }
            if self.buf[self.pos] != b'<' {
                let begin = self.pos;
                let mut d = begin;
                let end = loop {
                    if let Some(i) = soon(b'<', &self.buf[d..]) {
                        break d + i;
                    }
                    if self.eof {
                        break self.buf.len();
                    }
                    d = self.buf.len();
                    self.read_more()?;
                };
                self.pos = end;
                self.data = begin..end;
                self.cdata = false;
                return Ok(Ev::Text);
            }
            let r = &self.buf[self.pos..];
            if !matches!(r.get(1), Some(b'!' | b'?')) {
                if let Some((name, name_end, f)) = whole_tag(r) {
                    let (closes, p) = (r[1] == b'/', self.pos);
                    let is_blank = !closes && f > 1 && r[f - 1] == b'/';
                    let end = if is_blank { f - 1 } else { f };
                    let name_end = name_end.min(end);
                    self.name = p + name.min(name_end)..p + name_end;
                    self.data = p + name_end..p + end;
                    self.pos = p + f + 1;
                    return self.at_tag(closes, is_blank);
                }
                return self.long_tag();
            }
            if r.starts_with(b"<!--") {
                self.pos = self.find(self.pos + 4, b"-->")? + 3;
            } else if r.starts_with(b"<![CDATA[") {
                let begin = self.pos + 9;
                let f = self.find(begin, b"]]>")?;
                self.data = begin..f;
                self.cdata = true;
                self.pos = f + 3;
                return Ok(Ev::Text);
            } else if r.starts_with(b"<?") {
                self.pos = self.find(self.pos + 2, b"?>")? + 2;
            } else if r.starts_with(b"<!") {
                // OOXML forbids DOCTYPE: this avoids entity expansion.
                return Err(Error::Corrupt("XML con DOCTYPE".into()));
            }
            // Only `<!` and `<?` come this far, and all of them are above.
        }
    }
    /// A tag that is not in memory whole, or with something odd.
    #[inline(never)]
    fn long_tag(&mut self) -> Result<Ev, Error> {
        let f = self.tag_end()?;
        let mut begin = self.pos + 1;
        self.pos = f + 1;
        let closes = self.buf.get(begin) == Some(&b'/');
        if closes {
            begin += 1;
        }
        let begin = begin.min(f);
        let is_blank = !closes && f > begin && self.buf[f - 1] == b'/';
        let end = if is_blank { f - 1 } else { f };
        let name_end = self.buf[begin..end]
            .iter()
            .position(|c| c.is_ascii_whitespace())
            .map_or(end, |i| begin + i);
        let l = local(&self.buf[begin..name_end]).len();
        self.name = name_end - l..name_end;
        self.data = name_end..end;
        self.at_tag(closes, is_blank)
    }
    fn at_tag(&mut self, closes: bool, is_blank: bool) -> Result<Ev, Error> {
        if closes {
            if self.depth == 0 {
                return Err(Error::Corrupt(UNBALANCED.into()));
            }
            self.depth -= 1;
            return Ok(Ev::Close);
        }
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::Corrupt("XML demasiado profundo".into()));
        }
        self.pending_end = is_blank;
        Ok(Ev::Open)
    }

    /// Whether what follows starts with `b`.
    pub fn is_next(&mut self, b: &[u8]) -> Result<bool, Error> {
        self.bring(b.len())?;
        Ok(self.buf[self.pos..].starts_with(b))
    }
    fn bring(&mut self, n: usize) -> Result<(), Error> {
        while self.buf.len() - self.pos < n && !self.eof {
            self.read_more()?;
        }
        Ok(())
    }
    /// After an `Open`, the XML up to its end tag, `end`, if it is at most `max` long and nothing
    /// inside it (another one of the same name, a comment, a CDATA) could take that tag.
    pub fn until(&mut self, end: &[u8], max: usize) -> Result<Option<&[u8]>, Error> {
        if self.pending_end {
            return Ok(None);
        }
        // Nearly always it is already here.
        let mut at = memmem::find(&self.buf[self.pos..self.buf.len().min(self.pos + max)], end);
        if at.is_none() {
            self.bring(max)?;
            at = memmem::find(&self.buf[self.pos..self.buf.len().min(self.pos + max)], end);
        }
        let Some(n) = at else { return Ok(None) };
        let inside = &self.buf[self.pos..self.pos + n];
        let another = [b"<", &end[2..end.len() - 1]].concat();
        if [b"<!", b"<?", &another[..]].iter().any(|x| memmem::find(inside, x).is_some()) {
            return Ok(None);
        }
        Ok(Some(&self.buf[self.pos..self.pos + n + end.len()]))
    }
    /// After an `Open`: if `b`, which goes up to its end tag, comes next, it is skipped and the element is over.
    pub fn skip_if(&mut self, b: &[u8]) -> Result<bool, Error> {
        let same = !self.pending_end && self.is_next(b)?;
        if same {
            self.pos += b.len();
            self.depth -= 1;
        }
        Ok(same)
    }

    /// Name without prefix.
    pub fn name(&self) -> &[u8] {
        &self.buf[self.name.clone()]
    }

    pub fn text(&self) -> Cow<'_, str> {
        let b = &self.buf[self.data.clone()];
        if self.cdata {
            String::from_utf8_lossy(b)
        } else {
            unescape(b)
        }
    }

    /// The same, added to `o`. What needs no change, as numbers do not, is only copied.
    pub fn text_into(&self, o: &mut Vec<u8>) {
        let b = &self.buf[self.data.clone()];
        if b.iter().all(|c| c.is_ascii() && *c != b'&') {
            o.extend_from_slice(b);
        } else {
            o.extend_from_slice(self.text().as_bytes());
        }
    }

    pub fn attributes(&self) -> Attrs<'_> {
        let Range { start, end } = self.data;
        Attrs { b: &self.buf[start..self.buf.len().min(end + 16)], at: 0, end: end - start }
    }

    /// Unescaped raw value; for numbers and references.
    pub fn attr_bool(&self, n: &[u8]) -> Option<&[u8]> {
        self.attributes().find(|(k, _)| *k == n).map(|(_, v)| v)
    }

    /// The same of several, going over the element once.
    #[inline]
    pub fn attrs<const N: usize>(&self, names: [&[u8]; N]) -> [Option<&[u8]>; N] {
        let mut o = [None; N];
        self.fill_attrs(&names, &mut o);
        o
    }
    fn fill_attrs<'b>(&'b self, names: &[&[u8]], o: &mut [Option<&'b [u8]>]) {
        for (k, v) in self.attributes() {
            // Names are a few bytes long: without a call to compare them.
            if let Some(i) = names.iter().position(|n| n.len() == k.len() && n.iter().zip(k).all(|(a, b)| a == b)) {
                o[i].get_or_insert(v);
            }
        }
    }

    pub fn attr(&self, n: &str) -> Option<Cow<'_, str>> {
        self.attr_bool(n.as_bytes()).map(unescape)
    }

    pub fn attr_num<T: std::str::FromStr>(&self, n: &str) -> Option<T> {
        number(self.attr_bool(n.as_bytes())?)
    }

    /// After an `Open`, gathers the text up to its end tag.
    pub fn text_until_end(&mut self) -> Result<String, Error> {
        let mut o = String::new();
        let mut p = 1;
        while p > 0 {
            match self.next()? {
                Ev::Open => p += 1,
                Ev::Close => p -= 1,
                Ev::Text => o.push_str(&self.text()),
                Ev::End => return Err(Error::Corrupt("XML incompleto".into())),
            }
        }
        Ok(o)
    }

    /// The tree of an element that is not going to be kept: it does not count for those that are, but whoever
    /// keeps something of it has to count that.
    pub fn passing_node(&mut self) -> Result<Node, Error> {
        let kept = self.nodes;
        let n = self.node();
        self.nodes = kept;
        n
    }
    /// After an `Open`, builds the tree of that element.
    pub fn node(&mut self) -> Result<Node, Error> {
        let mut gathered = std::mem::take(&mut self.gathered);
        gathered.extend(self.attributes().map(|(k, v)| (String::from_utf8_lossy(k).into(), unescape(v).into())));
        let attributes = gathered.drain(..).collect();
        self.gathered = gathered;
        let mut n = Node {
            name: String::from_utf8_lossy(self.name()).into(),
            attributes,
            children: Vec::new(),
            text: String::new(),
            id: 0,
        };
        self.nodes += 1 + n.attributes.len();
        if self.nodes > MAX_NODES {
            return Err(Error::Large);
        }
        let mut together = self.together;
        loop {
            match self.next()? {
                Ev::Open => {
                    if together && self.plain(&mut n.text)? {
                        continue;
                    }
                    let c = self.node()?;
                    // They go before the others: not after one that could not.
                    together &= !matches!(&*c.name, "pt" | "table-cell" | "covered-table-cell");
                    // Most have only one, and a vector starts with room for four.
                    if n.children.is_empty() {
                        n.children.reserve_exact(1);
                    }
                    n.children.push(c);
                }
                Ev::Close => return Ok(n),
                Ev::Text => n.text.push_str(&self.text()),
                Ev::End => return Err(Error::Corrupt("XML incompleto".into())),
            }
        }
    }
}

/// See `Reader::plain_cell`: where each thing is, for `Reader::at`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlainCell {
    pub place: Range<usize>,
    /// Empty if it does not say it, as `kind`.
    pub style: Range<usize>,
    pub kind: Range<usize>,
    /// With what it has to unescape.
    pub formula: Option<Range<usize>>,
    pub value: Option<Range<usize>>,
}
impl Reader<'_> {
    /// If what comes next is a whole cell of a sheet as nearly every program writes nearly all of them,
    /// `<c r="B2" s="1" t="s"><f>A1</f><v>0</v></c>` with nothing to unescape in the value, goes past it: reading its five
    /// or six tags one by one takes several times longer. `None`, without moving, for anything else.
    pub fn plain_cell(&mut self) -> Option<PlainCell> {
        // What `next` has still to say comes before.
        if self.pending_end {
            return None;
        }
        let b = self.buf.get(self.pos..)?;
        let quoted = |i: &mut usize| {
            let from = *i;
            while *b.get(*i)? != b'"' {
                *i += 1;
            }
            *i += 1;
            Some(self.pos + from..self.pos + *i - 1)
        };
        let skip = |i: &mut usize, x: &[u8]| {
            let is = b.get(*i..).is_some_and(|b| b.starts_with(x));
            *i += if is { x.len() } else { 0 };
            is
        };
        let mut i = 0;
        if !skip(&mut i, b"<c r=\"") {
            return None;
        }
        let place = quoted(&mut i)?;
        let style = if skip(&mut i, b" s=\"") { quoted(&mut i)? } else { 0..0 };
        let kind = if skip(&mut i, b" t=\"") { quoted(&mut i)? } else { 0..0 };
        let (mut formula, mut value) = (None, None);
        if !skip(&mut i, b"/>") {
            if !skip(&mut i, b">") {
                return None;
            }
            if skip(&mut i, b"<f>") {
                let from = i;
                i += soon(b'<', b.get(i..)?)?;
                if !skip(&mut i, b"</f>") {
                    return None;
                }
                formula = Some(self.pos + from..self.pos + i - 4);
            }
            if skip(&mut i, b"<v>") {
                let from = i;
                loop {
                    match *b.get(i)? {
                        b'<' => break,
                        b'&' | 0x80.. => return None,
                        _ => i += 1,
                    }
                }
                value = Some(self.pos + from..self.pos + i);
                if !skip(&mut i, b"</v>") {
                    return None;
                }
            }
            if !skip(&mut i, b"</c>") {
                return None;
            }
        }
        self.pos += i;
        Some(PlainCell { place, style, kind, formula, value })
    }
    /// What there is in a range of a `PlainCell`, until something else is read.
    pub fn at(&self, r: &Range<usize>) -> &[u8] {
        &self.buf[r.clone()]
    }
    /// From here on, the plain points of the charts, and the plain cells of their tables in ODF, go
    /// together in the text of what has them: a chart has thousands, and each one apart takes
    /// several nodes. Only for what asks `Node::points` or `Node::cells`.
    pub fn join_points(&mut self) {
        self.together = true;
    }
    /// After an `Open`, adds the element to `o` and goes past it, if it is a point or a cell with
    /// just its value: `<c:pt idx="1"><c:v>2</c:v></c:pt>`, or
    /// `<table:table-cell office:value-type="float" office:value="2"><text:p>2</text:p></table:table-cell>`.
    fn plain(&mut self, o: &mut String) -> Result<bool, Error> {
        let cell = match self.name() {
            b"pt" => false,
            b"table-cell" => true,
            _ => return Ok(false),
        };
        if self.pending_end {
            return Ok(false);
        }
        // More than nearly any of them takes.
        self.bring(200)?;
        let was = o.len();
        let Some(end) = self.joined(cell, o) else {
            o.truncate(was);
            return Ok(false);
        };
        o.push(POINT);
        self.nodes += 3;
        if self.nodes > MAX_NODES {
            return Err(Error::Large);
        }
        self.pos = end;
        self.depth -= 1;
        Ok(true)
    }
    /// Where the element ends, if it is one of those.
    fn joined(&self, cell: bool, o: &mut String) -> Option<usize> {
        let mut said = None;
        for (k, v) in self.attributes() {
            match local(k) {
                b"idx" if !cell && said.is_none() => said = Some(v),
                b"value" if cell && said.is_none() => said = Some(v),
                b"value-type" if cell => {}
                _ => return None,
            }
        }
        let said = said.unwrap_or(b"");
        // The position of a point is a number, and the value of a cell is looked at later.
        if !cell && !((1..=9).contains(&said.len()) && said.iter().all(u8::is_ascii_digit)) {
            return None;
        }
        let b = &self.buf[..];
        // `<x:v>` or `<x:p>`, with whatever its prefix is, and nothing else until its end.
        let open = b.get(self.pos..)?.strip_prefix(b"<")?;
        let len = open.iter().take(40).position(|c| KIND[*c as usize] & (SPACE | QUOTE | END) != 0 || *c == b'/')?;
        let inner = &open[..len];
        if open[len] != b'>' || local(inner) != if cell { b"p" } else { b"v" } {
            return None;
        }
        let from = self.pos + len + 2;
        let to = from + soon(b'<', b.get(from..)?)?;
        let at = self.name.start;
        let outer = &b[b[..at].iter().rposition(|c| *c == b'<')? + 1..self.name.end];
        let mut end = to;
        for name in [inner, outer] {
            for p in [&b"</"[..], name, b">"] {
                end = b.get(end..)?.starts_with(p).then_some(end + p.len())?;
            }
        }
        // The spaces of before are not of it.
        if !o.is_empty() && !o.ends_with(POINT) {
            o.push(POINT);
        }
        for (i, v) in [said, &b[from..to]].into_iter().enumerate() {
            if i > 0 {
                o.push(VALUE);
            }
            let begin = o.len();
            unescape_into(o, v);
            if o.as_bytes()[begin..].iter().any(|c| [VALUE as u8, POINT as u8].contains(c)) {
                return None;
            }
        }
        Some(end)
    }
}

pub fn escape(s: &str) -> String {
    let b = s.as_bytes();
    // Most of it has nothing to change: without leaving halfway, many bytes are looked at together.
    if !b.iter().fold(false, |o, c| o | (*c < b' ') | (*c == b'&') | (*c == b'<') | (*c == b'>') | (*c == b'"') | (*c == 0xEF)) {
        return s.to_string();
    }
    let mut o = String::with_capacity(s.len() + 8);
    // What needs nothing is copied at once.
    let mut from = 0;
    for (i, c) in b.iter().enumerate() {
        let (new, len) = match c {
            b'&' => ("&amp;", 1),
            b'<' => ("&lt;", 1),
            b'>' => ("&gt;", 1),
            b'"' => ("&quot;", 1),
            b'\r' => ("&#13;", 1),
            b'\t' | b'\n' => continue,
            // XML 1.0 does not allow the other control characters, nor U+FFFE and U+FFFF.
            0..32 => ("", 1),
            0xEF if matches!(b[i..], [_, 0xBF, 0xBE | 0xBF, ..]) => ("", 3),
            _ => continue,
        };
        o.push_str(&s[from..i]);
        o.push_str(new);
        from = i + len;
    }
    o.push_str(&s[from..]);
    o
}

pub struct Attrs<'a> {
    /// Some of what comes after them too, to look at it sixteen bytes at a time.
    b: &'a [u8],
    at: usize,
    end: usize,
}

impl<'a> Iterator for Attrs<'a> {
    type Item = (&'a [u8], &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let (b, end) = (self.b, self.end);
        let mut name = self.at;
        while name < end && KIND[b[name] as usize] == SPACE {
            name += 1;
        }
        let equal = byte(b'=', b, name).filter(|i| *i < end)?;
        let mut from = equal + 1;
        while from < end && KIND[b[from] as usize] != QUOTE {
            from += 1;
        }
        let to = from + 1 + soon(*b.get(from)?, &b[from + 1..])?;
        if to >= end {
            return None;
        }
        self.at = to + 1;
        Some((b[name..equal].trim_ascii_end(), &b[from + 1..to]))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub name: Box<str>,
    attributes: Vec<(Box<str>, Box<str>)>,
    pub children: Vec<Node>,
    pub text: String,
    /// Of the editable element it comes from, or zero.
    pub id: u32,
}

impl Node {
    pub fn from_parts(name: &[u8], attributes: Vec<(Box<str>, Box<str>)>, children: Vec<Node>, text: String, id: u32) -> Node {
        Node { name: String::from_utf8_lossy(name).into(), attributes, children, text, id }
    }
    pub fn read(b: &[u8]) -> Result<Node, Error> {
        let mut l = Reader::of(b)?;
        loop {
            match l.next()? {
                Ev::Open => return l.node(),
                Ev::End => return Err(Error::Corrupt("XML vacío".into())),
                _ => {}
            }
        }
    }
    /// The same for the part of a chart, with its points together.
    pub fn read_chart(b: &[u8]) -> Result<Node, Error> {
        let mut l = Reader::of(b)?;
        l.join_points();
        loop {
            match l.next()? {
                Ev::Open => return l.node(),
                Ev::End => return Err(Error::Corrupt("XML vacío".into())),
                _ => {}
            }
        }
    }
    /// The position and the value of the points that a chart keeps here, however it was read. That
    /// of those without a value is empty.
    pub fn points(&self) -> impl Iterator<Item = (usize, &str)> {
        self.cells().filter_map(|(i, v)| Some((i.parse().ok()?, v))).chain(self.children.iter().filter(|p| p.is("pt")).filter_map(|p| Some((p.num("idx")?, p.child("v").map_or("", |v| &v.text)))))
    }
    /// The value and the text of the cells of a row that go together: they are before those that are
    /// among its children.
    pub fn cells(&self) -> impl Iterator<Item = (&str, &str)> {
        self.text.split_terminator(POINT).filter_map(|p| p.split_once(VALUE))
    }
    pub fn is(&self, n: &str) -> bool {
        &*self.name == n
    }
    pub fn child(&self, n: &str) -> Option<&Node> {
        self.children.iter().find(|h| h.is(n))
    }
    pub fn all_items<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |h| h.is(n))
    }
    pub fn path(&self, p: &[&str]) -> Option<&Node> {
        p.iter().try_fold(self, |n, x| n.child(x))
    }
    /// First descendant with that name, in document order.
    pub fn find(&self, n: &str) -> Option<&Node> {
        self.children.iter().find_map(|h| if h.is(n) { Some(h) } else { h.find(n) })
    }
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Node)) {
        f(self);
        self.children.iter().for_each(|h| h.walk(f));
    }
    /// Its attributes, as they are written.
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.attributes.iter().map(|(k, v)| (&**k, &**v))
    }
    /// Whether it has attributes, besides the declarations of its namespaces.
    pub fn has_attributes(&self) -> bool {
        self.attributes.iter().any(|a| !a.0.starts_with("xmlns"))
    }
    /// Attribute by name, with or without prefix (`val` finds `w:val`).
    pub fn attr(&self, n: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| &**k == n)
            .or_else(|| self.attributes.iter().find(|(k, _)| local(k.as_bytes()) == n.as_bytes()))
            .map(|(_, v)| &**v)
    }
    pub fn set_attr(&mut self, n: &str, v: &str) {
        self.attributes.retain(|a| &*a.0 != n);
        self.attributes.push((n.into(), v.into()));
    }
    /// How many times it is written: more than once, and other programs do not read the file.
    pub fn times(&self, n: &str) -> usize {
        self.attributes.iter().filter(|a| &*a.0 == n).count()
    }
    /// Attribute written exactly so, without prefix (`Id` does not find `x:Id`).
    pub fn plain_attr(&self, n: &str) -> Option<&str> {
        self.attributes.iter().find(|(k, _)| &**k == n).map(|(_, v)| &**v)
    }
    /// Relationship id: only prefixed attributes (`r:id`, not `id`).
    pub fn rel(&self, n: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| k.contains(':') && local(k.as_bytes()) == n.as_bytes())
            .map(|(_, v)| &**v)
    }
    pub fn num<T: std::str::FromStr>(&self, n: &str) -> Option<T> {
        self.attr(n)?.trim().parse().ok()
    }
    /// Writes it again, with the prefix `own` for its name and `a:` for those inside, which are
    /// taken as DrawingML.
    pub fn write_as(&self, own: &str, o: &mut String) {
        use std::fmt::Write;
        let _ = write!(o, "<{own}:{}", self.name);
        for (k, v) in self.attributes.iter().filter(|a| !a.0.starts_with("xmlns")) {
            let name = local(k.as_bytes());
            let of_rel = k.contains(':') && matches!(name, b"embed" | b"link" | b"id");
            let _ = write!(o, " {}{}=\"{}\"", if of_rel { "r:" } else { "" }, String::from_utf8_lossy(name), escape(v));
        }
        if self.children.is_empty() && self.text.is_empty() {
            *o += "/>";
            return;
        }
        *o += ">";
        *o += &escape(&self.text);
        self.children.iter().for_each(|c| c.write_as("a", o));
        let _ = write!(o, "</{own}:{}>", self.name);
    }
    /// OOXML-style boolean: an element present without `val` is true.
    pub fn active(&self) -> bool {
        !matches!(self.attr("val"), Some("0" | "false" | "off" | "none"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trimmed_is_trim() {
        let ends = ["", " ", "\t", "\n", "\u{b}", "\u{1c}", "\u{7f}", "\u{85}", "\u{a0}", "\u{2003}", "\u{3000}", "\u{200b}", "!", "~", "-", "1", "é", "€"];
        for a in ends {
            for b in ends {
                for m in ["", "7", "1 2", " "] {
                    let t = format!("{a}{m}{b}");
                    assert_eq!(trimmed(&t), t.trim(), "{t:?}");
                }
            }
        }
    }
    #[test]
    fn reads_tree_and_entities() {
        let n = Node::read("<?xml version='1.0'?><a:x r:id='k' id='3'><b v=\"1 &gt; 0\"/>a&amp;&#241;<![CDATA[<z>]]></a:x>".as_bytes()).unwrap();
        assert_eq!((&*n.name, n.rel("id"), n.attr("id")), ("x", Some("k"), Some("3")));
        assert_eq!(n.child("b").unwrap().attr("v"), Some("1 > 0"));
        assert_eq!(n.text, "a&ñ<z>");
    }
    /// Together or apart, the points of a chart say the same, and the rest is the same tree.
    #[test]
    fn what_was_read_is_kept_only_if_short() {
        let go = |start: usize, rest: usize| {
            let x = format!("<a><b x='{}'/><c/>{}</a>", "s".repeat(start), "r".repeat(rest));
            let mut b = x.as_bytes();
            let mut l = Reader::new(&mut b).unwrap();
            while l.next().unwrap() != Ev::Open || l.name() != b"c" {}
            let (begin, at) = (l.so_far().map(<[u8]>::to_vec), l.place() as usize);
            l.keep();
            while l.next().unwrap() != Ev::End {}
            let end = l.take_kept();
            assert!(begin.as_deref().is_none_or(|b| b == &x.as_bytes()[..at]) && end.as_deref().is_none_or(|e| e == &x.as_bytes()[at..]));
            (begin.is_some(), end.is_some())
        };
        assert_eq!(go(10, 10), (true, true));
        assert_eq!(go(10, 200_000), (true, true));
        assert_eq!(go(10, 2_000_000), (true, false));
        assert!(!go(2_000_000, 10).0);
    }
    /// The same when it is the tag that opens the rows what is long.
    #[test]
    fn a_long_tag_is_not_kept() {
        let x = format!("<a x='{}'></a>", "s".repeat(2_000_000));
        let mut b = x.as_bytes();
        let mut l = Reader::new(&mut b).unwrap();
        l.next().unwrap();
        assert!(l.so_far().is_none());
    }
    #[test]
    fn points_go_together() {
        fn tree(n: &Node) -> String {
            let inner: String = n.children.iter().filter(|c| !c.is("pt")).map(tree).collect();
            format!("{}{:?}[{:?}{inner}]", n.name, n.attributes, n.points().collect::<Vec<_>>())
        }
        let many: String = (0..20_000).map(|i| format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", i * 7)).collect();
        for (points, together, all) in [
            ("<c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"3\"><c:v>a &amp; b</c:v></c:pt>", true, 2),
            ("\n <c:pt idx=\"0\"><c:v>1</c:v></c:pt>\n <c:pt idx=\"1\"><c:v></c:v></c:pt>\n", true, 2),
            (&many, true, 20_000),
            // Not as plain: they are still there, in their order.
            ("<c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\" formatCode=\"0\"><c:v>2</c:v></c:pt><c:pt idx=\"1\"><c:v>3</c:v></c:pt>", false, 3),
            ("<c:pt idx='0'><c:v>1</c:v></c:pt>", true, 1),
            ("<pt idx='0'><v>1</v></pt>", true, 1),
            ("<c:pt idx='0'><c:v a='>'>1</c:v></c:pt>", false, 1),
            ("<c:pt idx='0'><c:v>1</c:v><c:v>2</c:v></c:pt>", false, 1),
            ("<c:pt idx=\"0\"> <c:v>1</c:v></c:pt>", false, 1),
            ("<c:pt idx=\"0\"><c:v>1<!-- --></c:v></c:pt>", false, 1),
            ("<c:pt idx=\"0\"><c:v>&#1;5&#2;</c:v></c:pt>", false, 1),
            ("<c:pt idx=\"0\"/><c:pt idx=\"1\"></c:pt>", false, 2),
            ("<c:pt idx=\"99999999999\"><c:v>1</c:v></c:pt>", false, 1),
            ("<c:pt idx=\"-1\"><c:v>1</c:v></c:pt><c:pt><c:v>1</c:v></c:pt>", false, 0),
        ] {
            let x = format!("<c:a xmlns:c=\"c\"><c:numCache><c:ptCount val=\"9\"/>{points}</c:numCache><c:b c=\"1\"/></c:a>");
            let (a, b) = (Node::read(x.as_bytes()).unwrap(), Node::read_chart(x.as_bytes()).unwrap());
            assert_eq!(tree(&a), tree(&b));
            let c = b.child("numCache").unwrap();
            assert_eq!((c.points().count(), c.child("pt").is_none()), (all, together), "{}", &points[..points.len().min(200)]);
        }
        // Cut anywhere, it is as wrong as always.
        let x = "<c:a><c:pt idx=\"0\"><c:v>1</c:v></c:pt></c:a>";
        assert!((1..x.len()).all(|n| Node::read_chart(&x.as_bytes()[..n]).is_err()));
    }
    #[test]
    fn cells_of_a_chart_go_together() {
        let float = |v: &str| format!("<t:table-cell o:value-type=\"float\" o:value=\"{v}\"><x:p>{v}</x:p></t:table-cell>");
        let x = format!("<t:table-row>{}<t:table-cell o:value-type=\"string\"><x:p>a &lt; b</x:p></t:table-cell><t:table-cell><x:p/></t:table-cell>{}</t:table-row>", float("1.5"), float("2"));
        let n = Node::read_chart(x.as_bytes()).unwrap();
        assert_eq!(n.cells().collect::<Vec<_>>(), [("1.5", "1.5"), ("", "a < b")]);
        assert_eq!((n.children.len(), n.children[1].attr("value")), (2, Some("2")));
        // With anything else they are apart.
        for odd in [" t:number-columns-repeated=\"2\"", " o:value=\"3\""] {
            let n = Node::read_chart(x.replacen(" o:value-type", &format!("{odd} o:value-type"), 1).as_bytes()).unwrap();
            assert_eq!((n.cells().count(), n.children.len()), (0, 4), "{odd}");
        }
        let n = Node::read_chart(x.replacen("</x:p>", "<x:s/></x:p>", 1).as_bytes()).unwrap();
        assert_eq!((n.cells().count(), n.children.len()), (0, 4));
        assert!((1..x.len()).all(|n| Node::read_chart(&x.as_bytes()[..n]).is_err()));
    }
    #[test]
    fn deep_xml_errors() {
        let s = "<a>".repeat(5000);
        assert!(Node::read(s.as_bytes()).is_err());
    }
    #[test]
    fn rejects_doctype_and_truncated() {
        assert!(Node::read(b"<!DOCTYPE a><a/>").is_err());
        assert!(Node::read(b"<a><b>").is_err());
        assert!(Node::read(b"<a b='").is_err());
        assert!(Node::read(b"").is_err());
    }
    #[test]
    fn escaped_text() {
        assert_eq!(escape("a<b>&\"ñ\"\r\n\t\u{1}\u{FFFE}é\u{FFFF}\u{FFFD}\u{F000}\0"), "a&lt;b&gt;&amp;&quot;ñ&quot;&#13;\n\té\u{FFFD}\u{F000}");
        assert_eq!((escape(""), escape("solo")), (String::new(), "solo".into()));
    }
    #[test]
    fn several_attributes_at_once() {
        let mut l = Reader::of(b"<c s='7' r = \"A1\" s='8' t=''/>").unwrap();
        assert_eq!(l.next().unwrap(), Ev::Open);
        let v = l.attrs([b"r", b"s", b"t", b"cm"]);
        assert_eq!(v, [Some(&b"A1"[..]), Some(b"7"), Some(b""), None]);
        assert_eq!(v, [b"r", b"s", b"t", b"cm".as_slice()].map(|n| l.attr_bool(n)));
        assert_eq!((number::<u32>(b" 12 "), number::<u32>(b"x")), (Some(12), None));
    }
    /// A tag read at once is what the slow way says, whatever is in it.
    #[test]
    fn whole_tags_and_long_ones() {
        let mut q = 9u32;
        let mut next = |n: usize| {
            q = q.wrapping_mul(1664525).wrapping_add(1013904223);
            (q >> 16) as usize % n
        };
        let (mut whole, mut odd) = (0, 0);
        for _ in 0..60_000 {
            let mut b = vec![b'<'];
            for _ in 0..next(14) {
                b.extend_from_slice([&b"a"[..], b"b", b":", b"/", b" ", b"\n", b"=", b"\"", b"'", b"=\"v\"", b"\x0C", b"='a long value of an attribute'"][next(12)]);
            }
            b.extend_from_slice(b">text</a><b c='d'>");
            let read = |slow: bool| {
                let mut l = Reader::of(&b).unwrap();
                l.depth = 3;
                let e = if slow { l.long_tag() } else { l.next() };
                let attributes: Vec<_> = l.attributes().map(|(k, v)| (k.to_vec(), v.to_vec())).collect();
                (format!("{e:?}"), l.name().to_vec(), l.data.clone(), l.pos, l.depth, l.pending_end, attributes)
            };
            assert_eq!(read(false), read(true), "{:?}", String::from_utf8_lossy(&b));
            *(if whole_tag(&b).is_some() { &mut whole } else { &mut odd }) += 1;
        }
        assert!(whole > 10_000 && odd > 1000, "{whole} {odd}");
    }
    #[test]
    fn text_as_bytes() {
        for (x, text) in [("<a>12.5</a>", "12.5"), ("<a>1&lt;2</a>", "1<2"), ("<a>\u{f1}</a>", "\u{f1}"), ("<a><![CDATA[a&amp;]]></a>", "a&amp;")] {
            let mut l = Reader::of(x.as_bytes()).unwrap();
            l.next().unwrap();
            assert_eq!(l.next().unwrap(), Ev::Text);
            let mut o = b">".to_vec();
            l.text_into(&mut o);
            assert_eq!(o, format!(">{text}").as_bytes());
            assert_eq!(l.text(), text);
        }
    }
    #[test]
    fn text_as_is() {
        for len in 0..40 {
            for at in 0..len.max(1) {
                for c in 0..=255u8 {
                    let mut b = vec![b'a'; len];
                    b.iter_mut().skip(at).take(1).for_each(|x| *x = c);
                    assert_eq!(as_is(&b).map(str::as_bytes), (b.is_ascii() && !b.contains(&b'&')).then_some(&b[..]), "{b:?}");
                }
            }
        }
    }
    /// Looked at sixteen bytes at a time, tags and attributes are the same as byte by byte.
    #[test]
    fn tags_as_byte_by_byte() {
        fn tag(b: &[u8]) -> Option<(usize, usize, usize)> {
            let begin = if b.get(1) == Some(&b'/') { 2 } else { 1 };
            let end = begin + b[begin..].iter().position(|c| c.is_ascii_whitespace() || b"\"'>".contains(c))?;
            if b[end] == b'"' || b[end] == b'\'' {
                return None;
            }
            let name = b[begin..end].iter().position(|c| *c == b':').map_or(begin, |i| begin + i + 1);
            let (mut i, mut quote) = (end, None);
            loop {
                match (quote, *b.get(i)?) {
                    (None, b'>') => return Some((name, end, i)),
                    (None, c @ (b'"' | b'\'')) => quote = Some(c),
                    (Some(q), c) if c == q => quote = None,
                    _ => {}
                }
                i += 1;
            }
        }
        fn attributes(mut b: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
            let mut v = vec![];
            while let Some((k, rest)) = b.iter().position(|c| *c == b'=').map(|i| (&b[..i], &b[i + 1..])) {
                let Some(q) = rest.iter().position(|c| *c == b'"' || *c == b'\'') else { break };
                let Some(n) = rest[q + 1..].iter().position(|c| *c == rest[q]) else { break };
                v.push((k.trim_ascii().to_vec(), rest[q + 1..q + 1 + n].to_vec()));
                b = &rest[q + n + 2..];
            }
            v
        }
        let mut n = 7u64;
        let mut next = |m: usize| {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (n >> 33) as usize % m
        };
        let (mut whole, mut with) = (0, 0);
        for k in 0..60_000 {
            let few: &[&str] = if k % 2 == 0 { &["a", "b", "c", "d", ":", "=", "\"", "'", " ", ">", "/", "\t", "\x01", "\x0b", "\u{f1}"] } else { &["a", "office:value-type", "=\"", "\" ", "\" b=\"", " ", "='"] };
            let mut b = b"<".to_vec();
            (0..next(30)).for_each(|_| b.extend(few[next(few.len())].bytes()));
            b.extend((next(3) > 0).then_some(b'>'));
            (0..next(9)).for_each(|_| b.extend(few[next(few.len())].bytes()));
            let t = whole_tag(&b);
            assert_eq!(t, tag(&b), "{:?}", String::from_utf8_lossy(&b));
            let Some((_, end, close)) = t else { continue };
            whole += 1;
            let l = Reader { data: end..close, ..Reader::of(&b).unwrap() };
            let v: Vec<_> = l.attributes().map(|(k, v)| (k.to_vec(), v.to_vec())).collect();
            with += usize::from(v.len() > 1);
            assert_eq!(v, attributes(&b[end..close]), "{:?}", String::from_utf8_lossy(&b));
        }
        assert!(whole > 10_000 && with > 500, "{whole} {with}");
    }
    /// Only what is written as usual, whole and with nothing to unescape is read in one go.
    #[test]
    fn plain_cells() {
        let read = |x: &str| {
            let mut l = Reader::of(x.as_bytes()).unwrap();
            let r = l.plain_cell().map(|c| {
                let of = |r: &Range<usize>| String::from_utf8(l.at(r).to_vec()).unwrap();
                (of(&c.place), of(&c.style), of(&c.kind), c.formula.as_ref().map(of), c.value.as_ref().map(of))
            });
            // It is after the cell, or where it was.
            assert_eq!(&x[l.place() as usize..], if r.is_some() { "<z/>" } else { x });
            r
        };
        let some = |p: &str, s: &str, t: &str, f: Option<&str>, v: Option<&str>| Some((p.to_string(), s.to_string(), t.to_string(), f.map(String::from), v.map(String::from)));
        assert_eq!(read("<c r=\"B2\" s=\"1\" t=\"s\"><f>A1</f><v>0</v></c><z/>"), some("B2", "1", "s", Some("A1"), Some("0")));
        assert_eq!(read("<c r=\"B2\"><v>-1.5</v></c><z/>"), some("B2", "", "", None, Some("-1.5")));
        assert_eq!(read("<c r=\"B2\" s=\"3\"/><z/>"), some("B2", "3", "", None, None));
        assert_eq!(read("<c r=\"B2\" t=\"b\"><f>\u{f1}</f></c><z/>"), some("B2", "", "b", Some("\u{f1}"), None));
        assert_eq!(read("<c r=\"B2\"><f>A1&amp;A2</f></c><z/>"), some("B2", "", "", Some("A1&amp;A2"), None));
        for x in [
            "", "<c", "<z/>", "<c r=\"B2", "<c r=\"B2\"", "<c r=\"B2\"><v>1", "<c r=\"B2\"><v>1</v>", "<c r='B2'><v>1</v></c>", "<c t=\"s\" r=\"B2\"/>", "<c r=\"B2\" cm=\"1\"/>", "<x:c r=\"B2\"/>",
            "<c r=\"B2\"><v>1&lt;2</v></c>", "<c r=\"B2\"><v>\u{f1}</v></c>", "<c r=\"B2\"><f t=\"shared\" si=\"0\"/></c>", "<c r=\"B2\"><v>1<!-- --></v></c>", "<c r=\"B2\"><is/></c>",
        ] {
            assert_eq!(read(x), None, "{x}");
        }
        // The end of the element before it is still to be said.
        let mut l = Reader::of(b"<a/><c r=\"B2\"/>").unwrap();
        l.next().unwrap();
        assert!(l.plain_cell().is_none() && l.next().unwrap() == Ev::Close && l.plain_cell().is_some() && l.next().unwrap() == Ev::End);
    }
    #[test]
    fn utf16() {
        let mut b = vec![0xFF, 0xFE];
        "<a>ñ</a>".encode_utf16().for_each(|u| b.extend(u.to_le_bytes()));
        assert_eq!(Node::read(&b).unwrap().text, "ñ");
    }
    #[test]
    fn tags_across_chunks() {
        let mut s = String::from("<r>");
        for i in 0..20000 {
            s += &format!("<c v='{i}'>t{i}</c>");
        }
        s += "</r>";
        let n = Node::read(s.as_bytes()).unwrap();
        assert_eq!(n.children.len(), 20000);
        assert!(n.children.iter().enumerate().all(|(i, c)| c.num("v") == Some(i) && c.text == format!("t{i}")));
    }
}
