//! Walks through XML without turning it into a tree, to copy what does not change as it is.
use ooxml::Error;

/// An element inside a larger text. Positions are relative to the whole text.
#[derive(Clone, Copy, Debug)]
pub struct Chunk<'a> {
    pub name: &'a str,
    pub attrs: &'a str,
    pub inside: &'a str,
    pub begin: usize,
    pub end: usize,
}
impl<'a> Chunk<'a> {
    pub fn local(&self) -> &'a str {
        self.name.rsplit(':').next().unwrap_or("")
    }
    pub fn attr(&self, n: &str) -> Option<&'a str> {
        attributes(self.attrs).find(|a| a.0 == n).map(|a| a.1)
    }
    pub fn all(&self, s: &'a str) -> &'a str {
        &s[self.begin..self.end]
    }
}
/// Name and value pairs, without decoding the entities.
pub fn attributes(a: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut r = a;
    std::iter::from_fn(move || {
        let i = r.find('=')?;
        let k = r[..i].trim();
        let q = r[i + 1..].find(['"', '\''])? + i + 1;
        let c = r.as_bytes()[q] as char;
        let f = r[q + 1..].find(c)? + q + 1;
        let v = &r[q + 1..f];
        r = &r[f + 1..];
        Some((k, v))
    })
}
/// The attributes with those changed, added or removed (no value).
pub fn with_attrs(a: &str, changes: &[(&str, Option<String>)]) -> String {
    let mut o = String::with_capacity(a.len() + 16);
    for (k, v) in attributes(a).filter(|x| !changes.iter().any(|c| c.0 == x.0)) {
        let q = if v.contains('"') { '\'' } else { '"' };
        o += &format!(" {k}={q}{v}{q}");
    }
    for (k, v) in changes {
        if let Some(v) = v {
            o += &format!(" {k}=\"{}\"", ooxml::tree::escape(v));
        }
    }
    o
}

fn bad() -> Error {
    Error::Corrupt("XML mal formado".into())
}
/// End of the tag that starts at `i`, including the `>`.
fn tag(b: &[u8], i: usize) -> Result<usize, Error> {
    let mut q = 0u8;
    for (k, c) in b[i..].iter().enumerate() {
        match c {
            _ if q != 0 => {
                if *c == q {
                    q = 0
                }
            }
            b'"' | b'\'' => q = *c,
            b'>' => return Ok(i + k + 1),
            _ => {}
        }
    }
    Err(bad())
}
fn skip(s: &str, i: usize) -> Result<Option<usize>, Error> {
    let r = &s[i..];
    let until = |x: &str| r.find(x).map(|k| Some(i + k + x.len())).ok_or_else(bad);
    if r.starts_with("<!--") {
        until("-->")
    } else if r.starts_with("<![CDATA[") {
        until("]]>")
    } else if r.starts_with("<?") {
        until("?>")
    } else if r.starts_with("<!") {
        Err(bad())
    } else {
        Ok(None)
    }
}

/// Next element from `i` on, with everything it has inside. `None` at the end or on
/// reaching the parent's closing tag.
pub fn next(s: &str, mut i: usize) -> Result<Option<Chunk<'_>>, Error> {
    let b = s.as_bytes();
    loop {
        let Some(k) = s[i..].find('<') else { return Ok(None) };
        i += k;
        if let Some(f) = skip(s, i)? {
            i = f;
            continue;
        }
        if b.get(i + 1) == Some(&b'/') {
            return Ok(None);
        }
        break;
    }
    let begin = i;
    let e = tag(b, i)?;
    let is_blank = b[e - 2] == b'/';
    let t = &s[i + 1..e - 1 - is_blank as usize];
    let k = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
    let (name, attrs) = (&t[..k], t[k..].trim_end());
    if is_blank {
        return Ok(Some(Chunk { name, attrs, inside: "", begin, end: e }));
    }
    let (mut p, mut depth) = (e, 1);
    loop {
        p += s[p..].find('<').ok_or_else(bad)?;
        if let Some(f) = skip(s, p)? {
            p = f;
            continue;
        }
        let f = tag(b, p)?;
        if b[p + 1] == b'/' {
            depth -= 1;
            if depth == 0 {
                return Ok(Some(Chunk { name, attrs, inside: &s[e..p], begin, end: f }));
            }
        } else if b[f - 2] != b'/' {
            depth += 1;
        }
        p = f;
    }
}
/// Direct children of a fragment.
pub fn children(s: &str) -> Result<Vec<Chunk<'_>>, Error> {
    let mut v = vec![];
    let mut i = 0;
    while let Some(t) = next(s, i)? {
        i = t.end;
        v.push(t);
    }
    Ok(v)
}

/// A sheet split into what comes before and after the cells, and its rows.
pub struct Parts<'a> {
    /// Prefix of the names, with the colon.
    pub pre: &'a str,
    pub before: &'a str,
    pub attrs: &'a str,
    pub rows: &'a str,
    pub after: &'a str,
}
pub fn split(s: &str) -> Result<Parts<'_>, Error> {
    let mut i = 0;
    let b = s.as_bytes();
    loop {
        i += s[i..].find('<').ok_or_else(bad)?;
        match skip(s, i)? {
            Some(f) => i = f,
            None => break,
        }
    }
    let e = tag(b, i)?;
    let n = s[i + 1..e - 1].split(|c: char| c.is_ascii_whitespace() || c == '/').next().unwrap_or("");
    let pre = n.rfind(':').map_or("", |k| &n[..=k]);
    let mut p = e;
    while let Some(k) = s[p..].find('<') {
        let a = p + k;
        if let Some(f) = skip(s, a)? {
            p = f;
            continue;
        }
        if b.get(a + 1) == Some(&b'/') {
            break;
        }
        let f = tag(b, a)?;
        let t = &s[a + 1..f - 1];
        if t.split(|c: char| c.is_ascii_whitespace() || c == '/').next() == Some(&format!("{pre}sheetData")[..]) {
            let is_blank = t.ends_with('/');
            let attrs = t[pre.len() + 9..].trim_end_matches('/').trim_end();
            if is_blank {
                return Ok(Parts { pre, before: &s[..a], attrs, rows: "", after: &s[f..] });
            }
            let c = format!("</{pre}sheetData");
            let z = s[f..].rfind(&c).ok_or_else(bad)? + f;
            return Ok(Parts { pre, before: &s[..a], attrs, rows: &s[f..z], after: &s[tag(b, z)?..] });
        }
        p = next(s, a)?.ok_or_else(bad)?.end;
    }
    Err(Error::Corrupt("la hoja no tiene celdas".into()))
}
/// Text of a part, whatever its encoding.
pub fn text(b: &[u8]) -> Result<String, Error> {
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        return Ok(String::from_utf8_lossy(&ooxml::tree::Tree::read(b)?.write()).into_owned());
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    std::str::from_utf8(b).map(String::from).map_err(|_| Error::Corrupt("codificación no compatible para editar".into()))
}
/// The same without a copy, for what is nearly always UTF-8.
pub fn into_text(b: Vec<u8>) -> Result<String, Error> {
    if b.first().is_some_and(|x| *x >= 0xEF) {
        return text(&b);
    }
    String::from_utf8(b).map_err(|_| Error::Corrupt("codificación no compatible para editar".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walks() {
        let s = "<?xml?><x:a b='1'><x:p/><!-- <x:sheetData> --><x:sheetData k=\"2\"><x:row r=\"1\" s='>'><x:c><![CDATA[</x:row>]]></x:c></x:row><x:row/></x:sheetData><x:z/></x:a>";
        let p = split(s).unwrap();
        assert_eq!((p.pre, p.attrs, p.after), ("x:", " k=\"2\"", "<x:z/></x:a>"));
        let h = children(p.rows).unwrap();
        assert_eq!((h.len(), h[0].attr("s"), h[0].local(), children(h[0].inside).unwrap().len()), (2, Some(">"), "row", 1));
        assert_eq!(with_attrs(" a=\"1\" b='x\"y'", &[("a", None), ("c", Some("<".into()))]), " b='x\"y' c=\"&lt;\"");
        assert_eq!(split("<a><sheetData/></a>").unwrap().rows, "");
        for m in ["", "<", "<a>", "<a><sheetData>", "<a><b></a>", "<a><sheetData><row></a>"] {
            assert!(split(m).is_err(), "{m}");
        }
    }
}
