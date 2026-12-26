//! Another document inside the text (`w:altChunk`): a DOCX, an RTF, a web page or plain text, which is
//! seen in its place. It is not written in, and the file goes on having it as it was, until its text
//! becomes that of the document.
use crate::plain::{self, Format};
use crate::{edit::Editor, Block, Document, Error};
use ooxml::xml::Node;
use ooxml::Package;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

/// Who reads RTF, as a DOCX.
pub static RTF: OnceLock<fn(&[u8]) -> Option<Vec<u8>>> = OnceLock::new();

/// One inside another.
const MAX_DEPTH: u32 = 3;
/// In a whole document, with those inside of others.
const MAX_CHUNKS: u32 = 200;
const MAX_BYTES: usize = 64 << 20;
/// Files of a message, and the depth of its parts.
const MAX_PARTS: usize = 1000;

/// What is left to read of the documents inside of one, for all of them.
#[derive(Clone)]
pub(crate) struct Left(Rc<(Cell<u32>, Cell<usize>)>, u32);
impl Default for Left {
    fn default() -> Left {
        Left(Rc::new((Cell::new(MAX_CHUNKS), Cell::new(MAX_BYTES))), MAX_DEPTH)
    }
}
impl Left {
    /// What is left for one more, inside of this.
    pub(crate) fn one_more(&self, bytes: usize) -> Option<Left> {
        let (count, most) = &*self.0;
        let (n, b) = (count.get().checked_sub(1)?, most.get().checked_sub(bytes)?);
        let depth = self.1.checked_sub(1)?;
        count.set(n);
        most.set(b);
        Some(Left(self.0.clone(), depth))
    }
}

/// A document inside of another one, as a DOCX.
pub(crate) struct Read {
    pub bytes: Arc<Vec<u8>>,
    /// It takes the usual letters of the document it is in.
    pub plain: bool,
}

/// The type that the package gives to a part.
fn type_of(q: &mut Package, part: &str) -> String {
    let Ok(x) = q.xml("[content_types].xml") else { return String::new() };
    let named = |x: &&Node| x.is("Override") && x.attr("PartName").is_some_and(|n| n.trim_start_matches('/').eq_ignore_ascii_case(part));
    let ext = part.rsplit_once('.').map_or("", |x| x.1);
    let usual = |x: &&Node| x.is("Default") && x.attr("Extension").is_some_and(|e| e.eq_ignore_ascii_case(ext));
    x.children.iter().find(named).or_else(|| x.children.iter().find(usual)).and_then(|x| x.attr("ContentType")).unwrap_or("").to_ascii_lowercase()
}

fn page(html: &str) -> Option<Vec<u8>> {
    if html.len() > crate::html::MAX || crate::html::read(html).len() >= crate::html::MAX_BLOCKS {
        return None;
    }
    let mut e = Editor::blank();
    let at = e.start();
    // One with nothing in it is seen as nothing.
    let _ = e.paste_html((at, at), html);
    e.bytes().ok()
}

/// The text of one part of a message, by how it is written there.
fn uncoded(body: &str, how: &str) -> Option<Vec<u8>> {
    match how {
        "base64" => ooxml::key::from_base64(&body.split_ascii_whitespace().collect::<String>()),
        "quoted-printable" => {
            let (b, mut v, mut i) = (body.as_bytes(), Vec::with_capacity(body.len()), 0);
            while i < b.len() {
                let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16)).map(|d| d as u8);
                if b[i] != b'=' {
                    v.push(b[i]);
                    i += 1;
                } else if let (Some(x), Some(y)) = (hex(i + 1), hex(i + 2)) {
                    v.push(x * 16 + y);
                    i += 3;
                } else {
                    // The line goes on in the next one.
                    i += b[i..].iter().position(|c| *c == b'\n').map_or(1, |n| n + 1);
                }
            }
            Some(v)
        }
        _ => Some(body.as_bytes().to_vec()),
    }
}
/// The web page of a message (`mht`): the first one of its parts.
fn of_message(s: &str, depth: usize) -> Option<Vec<u8>> {
    let s = s.trim_start();
    let end = [s.find("\r\n\r\n").map(|i| (i, 4)), s.find("\n\n").map(|i| (i, 2))].into_iter().flatten().min()?;
    let (head, body) = (&s[..end.0], &s[end.0 + end.1..]);
    // A line that begins with a space goes on with the one before.
    let head = head.replace("\r\n", "\n").replace("\n ", " ").replace("\n\t", " ");
    let field = |k: &str| head.lines().filter_map(|l| l.split_once(':')).find(|l| l.0.trim().eq_ignore_ascii_case(k)).map(|l| l.1.trim());
    let kind = field("content-type").unwrap_or("").to_string();
    let low = kind.to_ascii_lowercase();
    if low.starts_with("multipart/") {
        let from = low.find("boundary=").filter(|_| depth < 4)? + 9;
        let mark = kind[from..].trim_start_matches('"').split(['"', ';']).next().filter(|m| !m.trim().is_empty())?;
        return body.split(&format!("--{}", mark.trim())).skip(1).take(MAX_PARTS).find_map(|p| of_message(p, depth + 1));
    }
    if !low.starts_with("text/html") && !low.starts_with("application/xhtml") {
        return None;
    }
    uncoded(body, &field("content-transfer-encoding").unwrap_or("").to_ascii_lowercase())
}

/// A part of the package, as a DOCX. `None` if it is of a kind that is not known.
fn as_docx(b: Vec<u8>, kind: &str) -> Option<Read> {
    let head = String::from_utf8_lossy(&b[..b.len().min(1024)]).trim_start_matches('\u{feff}').trim_start().to_ascii_lowercase();
    let of_page = |b: &[u8]| page(&plain::web_text(b));
    let (bytes, plain) = if b.starts_with(b"PK") {
        return Some(Read { bytes: b.into(), plain: false });
    } else if head.starts_with("{\\rtf") {
        (RTF.get().and_then(|f| f(&b))?, false)
    } else if kind == "message/rfc822" || head.starts_with("mime-version:") {
        (of_page(&of_message(&String::from_utf8_lossy(&b), 0)?)?, true)
    } else if kind.contains("html") || head.starts_with("<!doctype html") || head.starts_with("<html") {
        (of_page(&b)?, true)
    } else if kind.starts_with("text/plain") {
        (plain::to_docx(&b, Format::Text).ok()?.0, false)
    } else {
        return None;
    };
    Some(Read { bytes: bytes.into(), plain })
}

/// The one of this part, and what is left for those inside it.
pub(crate) fn read(q: &mut Package, part: &str, left: &Left) -> Option<(Read, Left)> {
    let b = q.part(part).ok()?;
    let left = left.one_more(b.len())?;
    let kind = type_of(q, part);
    Some((as_docx(b, &kind)?, left))
}

/// A package with limits for what it takes once open.
pub(crate) fn package(b: Arc<Vec<u8>>) -> Result<Package, Error> {
    let mut q = Package::from_shared(b)?;
    q.limit(MAX_BYTES as u64 * 2);
    Ok(q)
}

/// The styles of a page, with the usual letters of the document it is in.
pub(crate) fn styles_with(mut own: Node, host: &Node) -> Node {
    let usual = |x: &Node| x.is("docDefaults") || x.is("style") && x.attr("type") == Some("paragraph") && x.attr("default").is_some_and(|d| matches!(d, "1" | "true"));
    for of_host in host.children.iter().filter(|x| usual(x)).take(2) {
        if let Some(x) = own.children.iter_mut().find(|x| usual(x) && x.name == of_host.name) {
            x.children = of_host.children.clone();
        }
    }
    own
}

/// What a document inside of another one leaves in it: its text, one section after another.
pub(crate) fn blocks(d: Document) -> Vec<Block> {
    d.sections.into_iter().flat_map(|s| s.blocks).collect()
}

/// Whether a DOCX has some in its text.
pub fn any(b: &[u8]) -> bool {
    let Ok(mut q) = Package::from_bytes(b.to_vec()) else { return false };
    q.primary().is_ok_and(|p| q.relationships(&p).values().any(|r| r.kind == "aFChunk"))
}
/// The document with the text of those inside it as its own, to give it to who does not know them.
/// `None` if it has none.
pub fn dissolved(b: &[u8]) -> Option<Vec<u8>> {
    if !any(b) {
        return None;
    }
    let mut e = Editor::new(b.to_vec()).ok()?;
    let at = e.start();
    e.dissolve_chunks((at, at)).ok()?;
    e.bytes().ok()
}
