//! Tracked changes: `table:tracked-changes`, that `spreadsheet` writes and reads with the formulas
//! in English, and next to it, in a file of its own that others do not keep, exactly what this
//! program needs to have them back as they were. That file only counts for the `content.xml` it was
//! saved with: with any other, the places in it could be of something else.
use super::{escaped, formulas};
use crate::sheets::read_ods::{date_serial, time_serial};
use ooxml::xml::{Ev, Reader};
use ooxml::{Error, Package};
use std::borrow::Cow;
use std::fmt::Write;

/// Parts of the book in memory, with what goes to the file and what comes from it.
pub(super) const OWN: &str = "customXml/rustyoffice-track.xml";
pub(super) const STANDARD: &str = "customXml/rustyoffice-changes.xml";
/// The file of its own.
pub(super) const FILE: &str = "RustyOffice/changes.xml";
/// Bytes of the changes of a file, once read.
const MAX_BYTES: usize = 256 << 20;
pub(super) const TOO_MANY: &str = "Hay demasiados cambios registrados para que otros programas los vean: solo los tendrá RustyOffice.";
pub(super) const LOST: &str = "Los cambios registrados del archivo no se han podido leer.";
/// A text longer than this one has no more spaces of those that are counted.
const MAX_SPACES: usize = 32_767;
const SUM: &str = " sum=\"";

/// Those of a book that is being written.
#[derive(Default)]
pub(super) struct Written {
    pub standard: String,
    own: String,
}
impl Written {
    pub fn read(q: &mut Package) -> Written {
        let mut part = |n: &str| if q.exists(n) { q.part(n).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_default() } else { String::new() };
        Written { own: part(OWN), standard: part(STANDARD) }
    }
    pub fn are_some(&self) -> bool {
        !self.own.is_empty()
    }
    /// The formats by the name they have in the file: `name` says that of each one.
    pub fn name_formats(&mut self, name: &mut dyn FnMut(usize) -> String) {
        self.own = with_formats(&self.own, &mut |s| s.parse().ok().map(&mut *name));
    }
    /// Each formula as OpenFormula, and the address of its cell. `place`: sheet, row and column.
    pub fn translate(&mut self, place: &dyn Fn(usize, u32, u32) -> Option<String>, formula: &dyn Fn(&str) -> Option<String>) {
        const AT: &str = " table:cell-address=\"";
        const F: &str = " table:formula=\"";
        let mut o = String::with_capacity(self.standard.len());
        let mut s = self.standard.as_str();
        while let Some(i) = s.find(AT) {
            o.push_str(&s[..i]);
            s = &s[i + AT.len()..];
            let Some((at, rest)) = s.split_once('"') else { break };
            let Some((f, rest)) = rest.strip_prefix(F).and_then(|r| r.split_once('"')) else { break };
            s = rest;
            let mut n = at.split('.').map(|n| n.parse::<u32>().ok());
            let at = (|| place(n.next()?? as usize, n.next()??, n.next()??))();
            if let (Some(at), Some(f)) = (at, formula(&ooxml::xml::unescape(f.as_bytes()))) {
                let _ = write!(o, "{AT}{}\"{F}{}\"", escaped(&at), escaped(&f));
            }
        }
        o.push_str(s);
        self.standard = o;
    }
    /// The file of its own, for the `content.xml` whose sum is `sum`.
    pub fn file(&self, sum: u64) -> Option<String> {
        let (a, b) = self.own.split_once(SUM)?;
        let (_, b) = b.split_once('"')?;
        Some(format!("{a}{SUM}{sum:016x}\"{b}"))
    }
}
/// With the format in each attribute `s` or `d` changed: `spreadsheet` escapes the quotes of any
/// text. One that is not known is taken out.
fn with_formats(own: &str, f: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let mut o = String::with_capacity(own.len());
    let mut s = own;
    while let Some(i) = memchr::memmem::find(s.as_bytes(), b"=\"") {
        let (name, rest) = (&s[..i], &s[i + 2..]);
        let Some((v, after)) = rest.split_once('"') else { break };
        if name.ends_with(" s") || name.ends_with(" d") {
            o.push_str(&name[..name.len() - 2]);
            if let Some(x) = f(v) {
                let _ = write!(o, "{}=\"{}\"", &name[name.len() - 2..], escaped(&x));
            }
        } else {
            o.push_str(&s[..i + 2 + v.len() + 1]);
        }
        s = after;
    }
    o.push_str(s);
    o
}
/// The file of its own, if it is of this `content.xml`. `format`: the number of each one.
pub(super) fn own(q: &mut Package, format: &mut dyn FnMut(&str) -> Option<u32>) -> Option<String> {
    if !q.exists(FILE) {
        return None;
    }
    let sum = format!("{SUM}{:016x}\"", q.fingerprint("content.xml")?);
    memchr::memmem::find(&q.head(FILE, 400).ok()?, sum.as_bytes())?;
    let own = String::from_utf8(q.part(FILE).ok()?).ok()?;
    Some(with_formats(&own, &mut |s| format(&ooxml::xml::unescape(s.as_bytes())).map(|n| n.to_string())))
}

/// What is left to read of the changes of a file. Each element takes some of it, and so do the texts
/// while they are put together: a few letters may ask for thousands of spaces.
struct Room(std::cell::Cell<usize>);
impl Room {
    const ELEMENT: usize = 20;
    /// Whether there was so much. If not, there is nothing left for the rest.
    fn take(&self, n: usize) -> bool {
        let left = self.0.get().checked_sub(n);
        self.0.set(left.unwrap_or(0));
        left.is_some()
    }
    /// Nothing else is kept once there is as much as this.
    fn check(&self, written: usize) {
        if written > MAX_BYTES {
            self.0.set(0);
        }
    }
    fn is_over(&self) -> bool {
        self.0.get() == 0
    }
    /// The text as it goes in the file, or nothing if there is no room for it.
    fn escaped(&self, s: &str) -> String {
        let more = s.bytes().filter(|b| matches!(b, b'<' | b'>' | b'&' | b'"')).count();
        if self.take(s.len() + 5 * more) { escaped(s).to_string() } else { String::new() }
    }
}
/// Whatever prefix the file gives it.
fn attr<'a>(l: &'a Reader, name: &str) -> Option<Cow<'a, str>> {
    let (_, v) = l.attributes().find(|(k, _)| ooxml::xml::local(k) == name.as_bytes() && !k.starts_with(b"xml:"))?;
    Some(ooxml::xml::unescape(v))
}
/// After the `Open` of `table:tracked-changes`, what `spreadsheet` wants of it. `None` if it is
/// too much.
pub(super) fn standard(l: &mut Reader, formula: &mut dyn FnMut(&str) -> Option<String>) -> Result<Option<String>, Error> {
    let on = attr(l, "track-changes").as_deref() != Some("false");
    let mut o = format!("<tracked-changes on=\"{}\"", on as u8);
    if let Some(k) = attr(l, "protection-key").filter(|k| !k.is_empty()) {
        let how = attr(l, "protection-key-digest-algorithm").unwrap_or_default();
        let _ = write!(o, " key=\"{}\"", escaped(&format!("{k}\n{how}")).replace('\n', "&#10;"));
    }
    o.push('>');
    let room = Room(MAX_BYTES.into());
    loop {
        match l.next()? {
            Ev::Open => {
                let name = match l.name() {
                    b"cell-content-change" => "cell-content-change",
                    b"insertion" => "insertion",
                    b"deletion" => "deletion",
                    b"movement" => "movement",
                    b"rejection" => "rejection",
                    _ => {
                        super::read_ods::skip(l)?;
                        continue;
                    }
                };
                change(l, name, &mut o, formula, &room)?;
            }
            Ev::Close => break,
            Ev::End => return Err(Error::Corrupt("XML incompleto".into())),
            Ev::Text => {}
        }
    }
    o.push_str("</tracked-changes>");
    Ok((!room.is_over()).then_some(o))
}
fn copy(l: &Reader, names: &[&str], room: &Room, o: &mut String) {
    for n in names {
        if let Some(v) = attr(l, n) {
            let _ = write!(o, " {n}=\"{}\"", room.escaped(&v));
        }
    }
}
/// The children of an element, one after another; what `f` does not read is skipped.
fn each(l: &mut Reader, room: &Room, f: &mut dyn FnMut(&mut Reader) -> Result<bool, Error>) -> Result<(), Error> {
    loop {
        match l.next()? {
            Ev::Open => {
                // With no more room, it is only gone through.
                if !room.take(Room::ELEMENT) || !f(l)? {
                    super::read_ods::skip(l)?;
                }
            }
            Ev::Close => return Ok(()),
            Ev::End => return Err(Error::Corrupt("XML incompleto".into())),
            Ev::Text => {}
        }
    }
}
fn change(l: &mut Reader, name: &str, o: &mut String, formula: &mut dyn FnMut(&str) -> Option<String>, room: &Room) -> Result<(), Error> {
    // The author and the date come in an element, and go as attributes.
    let mut head = format!("<{name}");
    copy(l, &["id", "type", "position", "count", "table", "multi-deletion-spanned"], room, &mut head);
    if let Some(s) = attr(l, "acceptance-state") {
        let _ = write!(head, " state=\"{}\"", escaped(&s));
    }
    if let Some(s) = attr(l, "rejecting-change-id") {
        let _ = write!(head, " rejects=\"{}\"", escaped(&s));
    }
    let mut body = String::new();
    let size = o.len();
    // A broken file may say them more than once.
    let (mut signed, mut dated) = (false, false);
    each(l, room, &mut |l| {
        room.check(size + body.len());
        match l.name() {
            b"cell-address" => {
                body.push_str("<cell-address");
                copy(l, &["table", "row", "column"], room, &mut body);
                body.push_str("/>");
                return Ok(false);
            }
            n @ (b"source-range-address" | b"target-range-address") => {
                body.push_str(if n[0] == b's' { "<source-range-address" } else { "<target-range-address" });
                // One of a single cell may say it like that.
                for (own, short) in [("start-table", "table"), ("start-row", "row"), ("start-column", "column"), ("end-table", "table"), ("end-row", "row"), ("end-column", "column")] {
                    if let Some(v) = attr(l, own).or_else(|| attr(l, short)) {
                        let _ = write!(body, " {own}=\"{}\"", room.escaped(&v));
                    }
                }
                body.push_str("/>");
                return Ok(false);
            }
            b"change-info" => {
                let mut note: Vec<String> = vec![];
                each(l, room, &mut |l| {
                    match l.name() {
                        b"creator" if !std::mem::replace(&mut signed, true) => {
                            let _ = write!(head, " author=\"{}\"", room.escaped(&l.text_until_end()?));
                        }
                        b"date" if !std::mem::replace(&mut dated, true) => {
                            let _ = write!(head, " date=\"{}\"", room.escaped(&l.text_until_end()?));
                        }
                        b"p" => note.push(paragraph(l, room)?),
                        _ => return Ok(false),
                    }
                    Ok(true)
                })?;
                if !note.is_empty() {
                    let _ = write!(body, "<note>{}</note>", room.escaped(&note.join("\n")));
                }
            }
            b"previous" => {
                body.push_str("<previous");
                copy(l, &["id"], room, &mut body);
                body.push('>');
                each(l, room, &mut |l| cell(l, &mut body, formula, room))?;
                body.push_str("</previous>");
            }
            b"dependencies" => {
                body.push_str("<dependencies>");
                each(l, room, &mut |l| {
                    if l.name() == b"dependency" {
                        body.push_str("<dependency");
                        copy(l, &["id"], room, &mut body);
                        body.push_str("/>");
                    }
                    Ok(false)
                })?;
                body.push_str("</dependencies>");
            }
            b"cut-offs" => {
                body.push_str("<cut-offs>");
                each(l, room, &mut |l| {
                    if l.name() == b"insertion-cut-off" {
                        body.push_str("<insertion-cut-off");
                        copy(l, &["id"], room, &mut body);
                        body.push_str("/>");
                    }
                    Ok(false)
                })?;
                body.push_str("</cut-offs>");
            }
            b"deletions" => {
                body.push_str("<deletions>");
                each(l, room, &mut |l| {
                    room.check(size + body.len());
                    match l.name() {
                        b"change-deletion" => {
                            body.push_str("<change-deletion");
                            copy(l, &["id"], room, &mut body);
                            body.push_str("/>");
                            Ok(false)
                        }
                        b"cell-content-deletion" => {
                            body.push_str("<cell-content-deletion");
                            copy(l, &["id"], room, &mut body);
                            body.push('>');
                            each(l, room, &mut |l| {
                                if l.name() == b"cell-address" {
                                    body.push_str("<cell-address");
                                    copy(l, &["table", "row", "column"], room, &mut body);
                                    body.push_str("/>");
                                    return Ok(false);
                                }
                                cell(l, &mut body, formula, room)
                            })?;
                            body.push_str("</cell-content-deletion>");
                            Ok(true)
                        }
                        _ => Ok(false),
                    }
                })?;
                body.push_str("</deletions>");
            }
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    if room.take(Room::ELEMENT) {
        let _ = write!(o, "{head}>{body}</{name}>");
    }
    Ok(())
}
/// What a cell had.
fn cell(l: &mut Reader, o: &mut String, formula: &mut dyn FnMut(&str) -> Option<String>, room: &Room) -> Result<bool, Error> {
    if l.name() != b"change-track-table-cell" {
        return Ok(false);
    }
    o.push_str("<cell");
    let number = |n: &str| attr(l, n)?.trim().parse::<f64>().ok();
    let kind = attr(l, "value-type").map(|k| k.into_owned()).unwrap_or_default();
    let v = match kind.as_str() {
        "float" | "percentage" | "currency" => number("value"),
        // Which date is the first one is said later.
        "date" => attr(l, "date-value").and_then(|d| date_serial(&d, false)),
        "time" => attr(l, "time-value").and_then(|d| time_serial(&d)),
        _ => None,
    };
    let text = kind == "string";
    if let Some(v) = v.filter(|v| v.is_finite()) {
        let _ = write!(o, " y=\"n\" v=\"{v}\"");
        if kind == "date" {
            o.push_str(" dated=\"1\"");
        }
    } else if kind == "boolean" {
        let _ = write!(o, " y=\"b\" v=\"{}\"", attr(l, "boolean-value").as_deref() == Some("true"));
    } else if text {
        o.push_str(" y=\"t\"");
    }
    let count = |n: &str| attr(l, n)?.trim().parse::<u32>().ok().filter(|n| *n > 0);
    if attr(l, "matrix-covered").as_deref() == Some("true") {
        o.push_str(" covered=\"1\"");
    } else if let Some(f) = attr(l, "formula").and_then(|f| formula(&f)) {
        let _ = write!(o, " f=\"{}\"", room.escaped(&f));
        if let (Some(c), Some(r)) = (count("number-matrix-columns-spanned"), count("number-matrix-rows-spanned")) {
            let _ = write!(o, " rows=\"{r}\" cols=\"{c}\"");
        }
    }
    o.push('>');
    each(l, room, &mut |l| {
        if !text || l.name() != b"p" {
            return Ok(false);
        }
        let t = paragraph(l, room)?;
        let _ = write!(o, "<p>{}</p>", room.escaped(&t));
        Ok(true)
    })?;
    o.push_str("</cell>");
    Ok(true)
}
/// The text of a paragraph.
fn paragraph(l: &mut Reader, room: &Room) -> Result<String, Error> {
    let (mut t, mut depth) = (String::new(), 1);
    loop {
        match l.next()? {
            Ev::Open => {
                let some = room.take(Room::ELEMENT);
                match l.name() {
                    b"s" => {
                        let n = attr(l, "c").and_then(|n| n.parse().ok()).unwrap_or(1).min(MAX_SPACES.saturating_sub(t.len()));
                        // Those that are not written, only counted, take more of it.
                        t.extend(std::iter::repeat_n(' ', if some && room.take(4 * n) { n } else { 0 }));
                    }
                    b"tab" => t.push('\t'),
                    b"line-break" => t.push('\n'),
                    _ => {}
                }
                depth += 1;
            }
            Ev::Close => {
                depth -= 1;
                if depth == 0 {
                    return Ok(t);
                }
            }
            Ev::Text => {
                let x = l.text();
                if room.take(x.len()) {
                    t.push_str(&x);
                }
            }
            Ev::End => return Err(Error::Corrupt("XML incompleto".into())),
        }
    }
}
/// A formula of theirs in English, without the equals sign.
pub(super) fn english(f: &str, far: &mut dyn FnMut(&str) -> Option<Result<formulas::Ref, String>>) -> Option<String> {
    formulas::to_excel_with(f, far).ok().filter(|f| !f.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A few letters that ask for many spaces take from what there is for all the texts.
    #[test]
    fn texts_share_their_room() {
        let one = "<text:p><text:s text:c=\"32767\"/>a</text:p>";
        let xml = format!("<a>{}</a>", one.repeat(2_000));
        let mut l = Reader::new(xml.as_bytes()).unwrap();
        assert!(matches!(l.next(), Ok(Ev::Open)));
        let room = Room((1 << 20).into());
        let mut all = vec![];
        each(&mut l, &room, &mut |l| {
            all.push(paragraph(l, &room)?);
            Ok(true)
        })
        .unwrap();
        assert!(room.is_over());
        assert_eq!(all[0].len(), 32_768);
        assert!(all.iter().map(|t| t.len()).sum::<usize>() <= 1 << 20);
        // With all of them in one note, nothing is read.
        let xml = format!("<a><table:insertion table:id=\"ct1\" table:type=\"row\" table:position=\"0\" table:table=\"0\"><office:change-info>{}</office:change-info></table:insertion></a>", one.repeat(20_000));
        let time = testdir::CpuTimer::start();
        let mut l = Reader::new(xml.as_bytes()).unwrap();
        assert!(matches!(l.next(), Ok(Ev::Open)));
        assert_eq!(standard(&mut l, &mut |_| None).unwrap(), None);
        assert!(time.elapsed().as_secs() < 5, "{:?}", time.elapsed());
    }
}
