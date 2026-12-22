//! A small reader of BER and DER (X.690), for certificates, PKCS#12 files and CMS.
//!
//! Inputs are untrusted: every length is checked against what is left, nesting is bounded and
//! nothing panics. BER is accepted where the files in the wild use it (indefinite lengths and
//! constructed strings in PKCS#12 files exported by some programs); certificates are checked
//! against the exact bytes they came in, so this leniency never changes what a signature covers.
use crate::Error;

/// Deepest nesting accepted.
pub const MAX_DEPTH: usize = 32;
/// Pieces of a constructed string, at most.
const MAX_PIECES: usize = 4096;

pub const BOOLEAN: u8 = 0x01;
pub const INTEGER: u8 = 0x02;
pub const BIT_STRING: u8 = 0x03;
pub const OCTET_STRING: u8 = 0x04;
pub const NULL: u8 = 0x05;
pub const OID: u8 = 0x06;
pub const UTF8_STRING: u8 = 0x0C;
pub const PRINTABLE_STRING: u8 = 0x13;
pub const T61_STRING: u8 = 0x14;
pub const IA5_STRING: u8 = 0x16;
pub const UTC_TIME: u8 = 0x17;
pub const GENERALIZED_TIME: u8 = 0x18;
pub const UNIVERSAL_STRING: u8 = 0x1C;
pub const BMP_STRING: u8 = 0x1E;
pub const SEQUENCE: u8 = 0x30;
pub const SET: u8 = 0x31;

/// Context-specific tags: `[n]` constructed and primitive.
pub const fn ctx(n: u8) -> u8 {
    0xA0 | n
}
pub const fn ctx_prim(n: u8) -> u8 {
    0x80 | n
}

fn bad(what: &str) -> Error {
    Error::Malformed(format!("DER: {what}"))
}

/// One element: its tag, its content and the whole encoding (tag, length and content).
#[derive(Clone, Copy, Debug)]
pub struct Tlv<'a> {
    pub tag: u8,
    /// The content octets. For an indefinite length, without the end-of-contents.
    pub value: &'a [u8],
    /// Tag, length and content, as they are in the input.
    pub raw: &'a [u8],
    depth: usize,
}

/// Reads elements one after another from a buffer.
#[derive(Clone, Copy, Debug)]
pub struct Reader<'a> {
    b: &'a [u8],
    depth: usize,
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Reader<'a> {
        Reader { b, depth: 0 }
    }
    pub fn is_empty(&self) -> bool {
        self.b.is_empty()
    }
    /// What is left.
    pub fn rest(&self) -> &'a [u8] {
        self.b
    }
    /// The next element.
    pub fn read(&mut self) -> Result<Tlv<'a>, Error> {
        let (t, n) = parse(self.b, self.depth)?;
        self.b = &self.b[n..];
        Ok(t)
    }
    /// The next element if it has this tag; an error otherwise.
    pub fn expect(&mut self, tag: u8) -> Result<Tlv<'a>, Error> {
        let t = self.read()?;
        if t.tag != tag {
            return Err(bad(&format!("expected tag {tag:#x}, found {:#x}", t.tag)));
        }
        Ok(t)
    }
    /// The next element if it has this tag; nothing (and nothing consumed) otherwise.
    pub fn optional(&mut self, tag: u8) -> Result<Option<Tlv<'a>>, Error> {
        match self.b.first() {
            Some(&t) if t == tag => self.read().map(Some),
            _ => Ok(None),
        }
    }
    pub fn peek_tag(&self) -> Option<u8> {
        self.b.first().copied()
    }
    /// Fails if anything is left.
    pub fn finish(&self) -> Result<(), Error> {
        if self.b.is_empty() {
            Ok(())
        } else {
            Err(bad("trailing data"))
        }
    }
}

impl<'a> Tlv<'a> {
    /// The elements inside a constructed one.
    pub fn reader(&self) -> Result<Reader<'a>, Error> {
        if self.tag & 0x20 == 0 {
            return Err(bad("primitive element where a constructed one was expected"));
        }
        if self.depth + 1 > MAX_DEPTH {
            return Err(bad("too deep"));
        }
        Ok(Reader { b: self.value, depth: self.depth + 1 })
    }
    /// A non-negative INTEGER, without leading zeros.
    pub fn unsigned(&self) -> Result<&'a [u8], Error> {
        if self.tag != INTEGER || self.value.is_empty() {
            return Err(bad("not an integer"));
        }
        if self.value[0] & 0x80 != 0 {
            return Err(bad("negative integer"));
        }
        let mut v = self.value;
        while v.len() > 1 && v[0] == 0 {
            v = &v[1..];
        }
        Ok(v)
    }
    /// A small non-negative INTEGER.
    pub fn small(&self) -> Result<u64, Error> {
        let v = self.unsigned()?;
        if v.len() > 8 {
            return Err(bad("integer too large"));
        }
        Ok(v.iter().fold(0u64, |a, &b| a << 8 | b as u64))
    }
    /// The bytes of a BIT STRING with no unused bits.
    pub fn bits(&self) -> Result<&'a [u8], Error> {
        if self.tag != BIT_STRING || self.value.first() != Some(&0) {
            return Err(bad("not a whole bit string"));
        }
        Ok(&self.value[1..])
    }
    /// The bits of a BIT STRING as flags (bit 0 is the first one), for key usage.
    pub fn flags(&self) -> Result<u16, Error> {
        if self.tag != BIT_STRING || self.value.is_empty() || self.value[0] > 7 {
            return Err(bad("not a bit string"));
        }
        let mut f = 0u16;
        for (i, &b) in self.value[1..].iter().take(2).enumerate() {
            for j in 0..8 {
                if b & (0x80 >> j) != 0 {
                    f |= 1 << (i * 8 + j);
                }
            }
        }
        Ok(f)
    }
    /// The content of an OCTET STRING, primitive or (in BER) constructed.
    pub fn octets(&self) -> Result<std::borrow::Cow<'a, [u8]>, Error> {
        string(self, OCTET_STRING)
    }
    /// An OBJECT IDENTIFIER, as its content bytes (compare with the constants of `oid`).
    pub fn oid(&self) -> Result<&'a [u8], Error> {
        if self.tag != OID || self.value.is_empty() || self.value.last().is_some_and(|b| b & 0x80 != 0) {
            return Err(bad("not an object identifier"));
        }
        Ok(self.value)
    }
}

/// The content of a string type that BER may split into pieces.
pub fn string<'a>(t: &Tlv<'a>, tag: u8) -> Result<std::borrow::Cow<'a, [u8]>, Error> {
    if t.tag == tag {
        return Ok(t.value.into());
    }
    if t.tag != tag | 0x20 {
        return Err(bad("not the string expected"));
    }
    let mut out = vec![];
    let mut pieces = 0;
    let mut stack = vec![t.reader()?];
    while let Some(r) = stack.last_mut() {
        if r.is_empty() {
            stack.pop();
            continue;
        }
        let p = r.read()?;
        pieces += 1;
        if pieces > MAX_PIECES {
            return Err(bad("too many pieces"));
        }
        if p.tag == tag {
            out.extend_from_slice(p.value);
        } else if p.tag == tag | 0x20 {
            let inner = p.reader()?;
            stack.push(inner);
        } else {
            return Err(bad("strange piece of a string"));
        }
    }
    Ok(out.into())
}

/// Reads one element at the start of `b`: the element and how many bytes it takes.
fn parse(b: &[u8], depth: usize) -> Result<(Tlv<'_>, usize), Error> {
    let tag = *b.first().ok_or_else(|| bad("unexpected end"))?;
    if tag & 0x1F == 0x1F {
        return Err(bad("tags of more than one byte are not used here"));
    }
    let l = *b.get(1).ok_or_else(|| bad("unexpected end"))?;
    let (len, head) = if l < 0x80 {
        (Some(l as usize), 2)
    } else if l == 0x80 {
        (None, 2)
    } else {
        let n = (l & 0x7F) as usize;
        if n > 4 || b.len() < 2 + n {
            return Err(bad("bad length"));
        }
        let v = b[2..2 + n].iter().fold(0usize, |a, &x| a << 8 | x as usize);
        (Some(v), 2 + n)
    };
    match len {
        Some(len) => {
            let end = head.checked_add(len).filter(|&e| e <= b.len()).ok_or_else(|| bad("length beyond the end"))?;
            Ok((Tlv { tag, value: &b[head..end], raw: &b[..end], depth }, end))
        }
        None => {
            // Indefinite: only for constructed elements; ends at a matching end-of-contents.
            if tag & 0x20 == 0 {
                return Err(bad("indefinite length of a primitive element"));
            }
            if depth + 1 > MAX_DEPTH {
                return Err(bad("too deep"));
            }
            let mut at = head;
            loop {
                if b.len() < at + 2 {
                    return Err(bad("unterminated indefinite length"));
                }
                if b[at] == 0 && b[at + 1] == 0 {
                    return Ok((Tlv { tag, value: &b[head..at], raw: &b[..at + 2], depth }, at + 2));
                }
                let (_, n) = parse(&b[at..], depth + 1)?;
                at += n;
            }
        }
    }
}

/// Writing DER, for what this crate signs.
pub mod write {
    fn len(out: &mut Vec<u8>, n: usize) {
        if n < 0x80 {
            out.push(n as u8);
        } else {
            let b = n.to_be_bytes();
            let skip = b.iter().take_while(|&&x| x == 0).count();
            out.push(0x80 | (b.len() - skip) as u8);
            out.extend_from_slice(&b[skip..]);
        }
    }
    /// An element with this tag and content.
    pub fn tlv(tag: u8, value: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(value.len() + 6);
        out.push(tag);
        len(&mut out, value.len());
        out.extend_from_slice(value);
        out
    }
    pub fn seq(parts: &[&[u8]]) -> Vec<u8> {
        tlv(super::SEQUENCE, &parts.concat())
    }
    /// A non-negative INTEGER from big-endian bytes.
    pub fn unsigned(v: &[u8]) -> Vec<u8> {
        let mut v = v;
        while v.len() > 1 && v[0] == 0 {
            v = &v[1..];
        }
        if v.first().is_some_and(|b| b & 0x80 != 0) || v.is_empty() {
            let mut x = vec![0];
            x.extend_from_slice(v);
            return tlv(super::INTEGER, &x);
        }
        tlv(super::INTEGER, v)
    }
    pub fn oid(content: &[u8]) -> Vec<u8> {
        tlv(super::OID, content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_definite_and_indefinite() {
        // SEQUENCE { INTEGER 5, OCTET STRING "ab" }
        let d = [0x30, 0x07, 0x02, 0x01, 0x05, 0x04, 0x02, b'a', b'b'];
        let t = Reader::new(&d).read().unwrap();
        let mut r = t.reader().unwrap();
        assert_eq!(r.read().unwrap().small().unwrap(), 5);
        assert_eq!(&*r.read().unwrap().octets().unwrap(), b"ab");
        assert!(r.is_empty());
        // The same in BER: indefinite length and a constructed octet string.
        let b = [0x30, 0x80, 0x02, 0x01, 0x05, 0x24, 0x80, 0x04, 0x01, b'a', 0x04, 0x01, b'b', 0, 0, 0, 0];
        let t = Reader::new(&b).read().unwrap();
        assert_eq!(t.raw.len(), b.len());
        let mut r = t.reader().unwrap();
        r.read().unwrap();
        assert_eq!(&*r.read().unwrap().octets().unwrap(), b"ab");
    }

    #[test]
    fn broken_input_never_panics() {
        for d in [&[][..], &[0x30], &[0x30, 0x85, 1, 1, 1, 1, 1], &[0x30, 0x05, 0x02], &[0x04, 0x80, 0, 0], &[0x1F, 0x01, 0x00]] {
            assert!(Reader::new(d).read().is_err());
        }
        // Nesting beyond the limit, definite and indefinite.
        let mut deep = vec![];
        for _ in 0..100 {
            deep.extend_from_slice(&[0x30, 0x80]);
        }
        assert!(Reader::new(&deep).read().is_err());
        let mut d = vec![0x05, 0x00];
        for _ in 0..100 {
            d = write::tlv(SEQUENCE, &d);
        }
        let mut t = Reader::new(&d).read().unwrap();
        let mut ok = 0;
        while let Ok(mut r) = t.reader() {
            match r.read() {
                Ok(x) => t = x,
                Err(_) => break,
            }
            ok += 1;
        }
        assert!(ok <= MAX_DEPTH);
    }

    #[test]
    fn writes_integers() {
        assert_eq!(write::unsigned(&[0x80]), vec![0x02, 0x02, 0x00, 0x80]);
        assert_eq!(write::unsigned(&[0, 0, 1]), vec![0x02, 0x01, 0x01]);
        assert_eq!(write::tlv(0x04, &[0; 200])[..3], [0x04, 0x81, 200]);
    }
}
