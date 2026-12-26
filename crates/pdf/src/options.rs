//! Export options: metadata, bookmarks, links, comments and images.
use crate::{string, n, Writer};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

/// How images are stored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quality {
    /// As they come; JPEGs pass through untouched.
    Lossless,
    /// Recompressed as JPEG with this quality (1 to 100).
    Jpeg(u8),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Images {
    pub quality: Quality,
    /// Maximum dots per inch, relative to the size they are shown at.
    pub dpi: u32,
}
impl Default for Images {
    fn default() -> Self {
        // More than 300 dots per inch is not noticeable.
        Images { quality: Quality::Lossless, dpi: 300 }
    }
}

/// Comment on part of a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub page: usize,
    /// x, y, width and height of what is commented; y from the top.
    pub bbox: [f32; 4],
    /// Who wrote it, or nothing.
    pub author: String,
    pub text: String,
}

/// Entry of the PDF reader's side outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    pub title: String,
    /// 1 is the top level.
    pub level: u8,
    pub page: usize,
    /// From the top edge, in points.
    pub y: f32,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub bookmarks: Vec<Bookmark>,
    /// Clickable links, to the web and within the document.
    pub links: bool,
    /// Target of internal links (`#name`): page and height from the top.
    pub targets: HashMap<String, (usize, f32)>,
    /// Comments, which go as PDF notes.
    pub notes: Vec<Note>,
    pub images: Images,
    pub keywords: String,
    /// When it was made, in seconds since 1970 (UTC).
    pub created: Option<u64>,
    /// Everything in greys.
    pub grey: bool,
    /// PDF/A-2b, to keep for years. Not together with `lock`, which wins.
    pub archive: bool,
    /// Password and permissions.
    pub lock: Option<Arc<crate::lock::Keys>>,
    /// Tagged PDF, with this structure (`tags::from_document` or `Structure::plain`).
    pub tags: Option<Arc<crate::Structure>>,
    /// Fillable fields (`forms::from_fields`); left out of an archive.
    pub forms: Arc<Vec<crate::FormField>>,
    /// Nothing that is not seen on the pages: no fonts as they were, nor the colours of pixels
    /// that are not seen. For a redacted file.
    pub only_seen: bool,
    /// How it is shown when it is opened.
    pub view: crate::View,
    /// What each page does in full screen; those that are not there, nothing.
    pub show: Vec<crate::PageShow>,
    /// A text across every page.
    pub watermark: Option<Arc<render::Shape>>,
}
impl Default for Options {
    fn default() -> Self {
        Options { title: String::new(), author: String::new(), subject: String::new(), bookmarks: vec![], links: true, targets: HashMap::new(), notes: vec![], images: Images::default(), keywords: String::new(), created: None, grey: false, archive: false, lock: None, tags: None, forms: Arc::default(), only_seen: false, view: Default::default(), show: vec![], watermark: None }
    }
}
impl Options {
    pub fn with_title(t: &str) -> Options {
        Options { title: t.into(), ..Default::default() }
    }
}

/// Info dictionary.
pub(crate) fn info(op: &Options) -> String {
    let mut s = format!("<</Title {}/Producer(RustyOffice)", string(&op.title));
    for (k, v) in [("Author", &op.author), ("Subject", &op.subject), ("Keywords", &op.keywords)] {
        if !v.trim().is_empty() {
            let _ = write!(s, "/{k} {}", string(v.trim()));
        }
    }
    if let Some([y, m, d, h, min, sec]) = op.created.map(date) {
        let _ = write!(s, "/CreationDate(D:{y:04}{m:02}{d:02}{h:02}{min:02}{sec:02}Z)");
    }
    s + ">>"
}
/// Year, month, day, hour, minute and second.
pub(crate) fn date(t: u64) -> [u64; 6] {
    // Years that start in March, in cycles of 400.
    let z = t / 86_400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    [yoe + era * 400 + (m <= 2) as u64, m, doy - (153 * mp + 2) / 5 + 1, t % 86_400 / 3600, t % 3600 / 60, t % 60]
}

/// Target within the document.
pub(crate) fn target(pages: &[(usize, f32)], page: usize, y: f32) -> Option<String> {
    let (id, height) = *pages.get(page)?;
    Some(format!("[{id} 0 R/XYZ null {} null]", n((height - y).clamp(0., height))))
}

/// Writes the bookmark tree and returns its object. `pages`: object and height of each one.
pub(crate) fn outline(w: &mut Writer, m: &[Bookmark], pages: &[(usize, f32)]) -> Option<usize> {
    // Only those that lead to a page that exists; 10,000 at most.
    let m: Vec<&Bookmark> = m.iter().filter(|x| x.page < pages.len() && !x.title.trim().is_empty()).take(10_000).collect();
    if m.is_empty() {
        return None;
    }
    let root = w.reserve();
    let ids: Vec<usize> = m.iter().map(|_| w.reserve()).collect();
    // Parent of each one: the previous one with a lower level. Level jumps leave no gaps.
    let mut parent: Vec<Option<usize>> = vec![None; m.len()];
    let mut stack: Vec<usize> = vec![];
    for i in 0..m.len() {
        while stack.last().is_some_and(|&j| m[j].level >= m[i].level) {
            stack.pop();
        }
        parent[i] = stack.last().copied();
        stack.push(i);
    }
    let mut by_parent: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    for i in 0..m.len() {
        by_parent.entry(parent[i]).or_default().push(i);
    }
    for i in 0..m.len() {
        let siblings = &by_parent[&parent[i]];
        let k = siblings.iter().position(|x| *x == i).unwrap_or(0);
        let mut s = format!("<</Title {}/Parent {} 0 R", string(m[i].title.trim()), parent[i].map_or(root, |p| ids[p]));
        if k > 0 {
            let _ = write!(s, "/Prev {} 0 R", ids[siblings[k - 1]]);
        }
        if let Some(x) = siblings.get(k + 1) {
            let _ = write!(s, "/Next {} 0 R", ids[*x]);
        }
        if let Some(h) = by_parent.get(&Some(i)) {
            // Negative: the reader shows it collapsed. Only the first level is expanded.
            let _ = write!(s, "/First {} 0 R/Last {} 0 R/Count -{}", ids[h[0]], ids[h[h.len() - 1]], h.len());
        }
        if let Some(d) = target(pages, m[i].page, m[i].y) {
            let _ = write!(s, "/Dest{d}");
        }
        s.push_str(">>");
        w.set(ids[i], &s);
    }
    let top = &by_parent[&None];
    w.set(root, &format!("<</Type/Outlines/First {} 0 R/Last {} 0 R/Count {}>>", ids[top[0]], ids[top[top.len() - 1]], top.len()));
    Some(root)
}

/// Note with a comment, at the corner of what is commented.
pub(crate) fn note(c: &Note, height: f32, drawn: Option<usize>) -> String {
    let (x, y) = (c.bbox[0] + c.bbox[2], height - c.bbox[1]);
    let t: String = c.text.chars().take(4000).collect();
    let author = match c.author.trim() {
        "" => String::new(),
        a => format!("/T {}", string(&a.chars().take(200).collect::<String>())),
    };
    // Not zoomed nor turned, and with its own drawing: what an archive asks for.
    let (flags, look) = drawn.map_or((4, String::new()), |i| (28, format!("/AP<</N {i} 0 R>>")));
    format!("<</Type/Annot/Subtype/Text/F {flags}{look}/Name/Comment/C[1 .82 .2]/Rect[{} {} {} {}]{author}/Contents {}>>", n(x), n(y - 16.), n(x + 16.), n(y), string(&t))
}
