//! Pages of different sizes. In ODF the size belongs to the master page of each page: a master used
//! with several sizes is written once for each, and the copies say which one they repeat. PPTX has
//! one size for all: the in-memory one carries that of each page that differs in an extension of
//! its `p:sldId`.
use super::dom::El;
use super::extras::URI;
use super::model::{Emu, Pres, Slide};
use super::read_odp::length;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::fmt::Write;

pub(crate) type Size = (Emu, Emu);
/// Sides the engine takes: from 1 to 56 inches.
const SIDES: (Emu, Emu) = (914_400, 51_206_400);

fn clamp((w, h): Size) -> Size {
    (w.clamp(SIDES.0, SIDES.1), h.clamp(SIDES.0, SIDES.1))
}

/// The end of a `p:sldId`, with its size if it has one of its own.
pub(crate) fn to_pptx(size: Option<Size>) -> String {
    size.map_or("/>".into(), |(w, h)| format!("><p:extLst><p:ext uri=\"{URI}\"><ro:page xmlns:ro=\"{URI}\" cx=\"{w}\" cy=\"{h}\"/></p:ext></p:extLst></p:sldId>"))
}
pub(crate) fn from_pptx(sld_id: &Node) -> Option<Size> {
    let e = sld_id.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(URI))?.child("page")?;
    let side = |k: &str| e.num::<Emu>(k).filter(|v| *v > 0);
    Some(clamp((side("cx")?, side("cy")?)))
}

/// A master page of the file.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    /// Among the masters that are kept.
    index: usize,
    size: Option<Size>,
    /// It only repeats another one with another size.
    pub repeated: bool,
}
pub(crate) struct Places<'a> {
    pub list: Vec<Place>,
    names: HashMap<&'a str, usize>,
}
pub(crate) struct Pages {
    pub document: Size,
    /// Master of each page, and its size if it is not that of the document.
    pub pages: Vec<(usize, Option<Size>)>,
}

/// The margins of the first one, if they leave some page.
pub(crate) fn margins(styles: &El, first: Option<&El>) -> [Emu; 4] {
    let name = first.and_then(|m| m.attr("style:page-layout-name"));
    let layouts = styles.path(&["office:automatic-styles"]).into_iter().flat_map(|s| s.all_items("style:page-layout"));
    let Some(l) = layouts.into_iter().find(|l| l.attr("style:name") == name).and_then(|l| l.child("style:page-layout-properties")) else { return [0; 4] };
    let of = |k: &str| l.attr(k).and_then(length).unwrap_or(0);
    let m = ["left", "top", "right", "bottom"].map(|k| of(&format!("fo:margin-{k}")).clamp(0, 100_000_000));
    if m[0] + m[2] < of("fo:page-width") && m[1] + m[3] < of("fo:page-height") { m } else { [0; 4] }
}

pub(crate) fn masters<'a>(styles: &'a El, pages: &[&'a El]) -> Places<'a> {
    let mut layouts: HashMap<&str, Size> = HashMap::new();
    for l in styles.path(&["office:automatic-styles"]).into_iter().flat_map(|s| s.all_items("style:page-layout")) {
        let side = |k: &str| l.child("style:page-layout-properties")?.attr(k).and_then(length).filter(|v| *v > 0);
        if let (Some(n), Some(w), Some(h)) = (l.attr("style:name"), side("fo:page-width"), side("fo:page-height")) {
            layouts.entry(n).or_insert((w, h));
        }
    }
    let mut own: HashMap<&str, usize> = HashMap::new();
    for m in pages.iter().filter(|m| m.attr("ro:repeats").is_none()) {
        let k = own.len();
        own.entry(m.attr("style:name").unwrap_or_default()).or_insert(k);
    }
    let (mut names, mut list, mut kept) = (HashMap::new(), vec![], 0);
    for (k, m) in pages.iter().enumerate() {
        let size = m.attr("style:page-layout-name").and_then(|n| layouts.get(n)).copied();
        let origin = m.attr("ro:repeats").and_then(|n| own.get(n)).copied();
        list.push(Place { index: origin.unwrap_or(kept), size, repeated: origin.is_some() });
        kept += origin.is_none() as usize;
        names.entry(m.attr("style:name").unwrap_or_default()).or_insert(k);
    }
    Places { list, names }
}
impl Places<'_> {
    /// Masters and sizes of the pages, by the names of their masters, and whether some size was
    /// out of what the engine takes. With several sizes, that of the document is the widest by the
    /// tallest: a program that knows only that one cuts nothing.
    pub fn of_pages<'n>(&self, pages: impl Iterator<Item = Option<&'n str>>, usual: Size) -> (Pages, bool) {
        let usual = self.list.iter().find_map(|p| p.size).unwrap_or(usual);
        let mut clamped = false;
        let mut fit = |s: Size| {
            clamped |= clamp(s) != s;
            clamp(s)
        };
        let v: Vec<(usize, Size)> = pages
            .map(|n| {
                let k = n.and_then(|n| self.names.get(n)).copied().unwrap_or(0);
                let p = self.list.get(k);
                (p.map_or(0, |p| p.index), fit(p.and_then(|p| p.size).unwrap_or(usual)))
            })
            .collect();
        let document = v.iter().map(|p| p.1).reduce(|a, b| (a.0.max(b.0), a.1.max(b.1))).unwrap_or_else(|| fit(usual));
        (Pages { document, pages: v.into_iter().map(|(m, s)| (m, Some(s).filter(|s| *s != document))).collect() }, clamped)
    }
}

/// A master page to write.
pub(crate) struct Used {
    pub master: usize,
    pub name: String,
    pub shown: String,
    /// In `sizes`.
    pub layout: usize,
    /// The one it repeats with another size.
    pub repeats: Option<String>,
}
pub(crate) struct AllUsed {
    pub list: Vec<Used>,
    pub sizes: Vec<Size>,
    by_page: HashMap<(usize, Size), usize>,
}

fn place_of(l: &Slide, p: &Pres) -> (usize, Size) {
    (l.master.min(p.masters.len().saturating_sub(1)), l.size.unwrap_or((p.width, p.height)))
}
/// Each master with the sizes of the pages that use it; those without pages, with that of the document.
pub(crate) fn used(p: &Pres) -> AllUsed {
    let mut sizes_of: Vec<Vec<Size>> = vec![vec![]; p.masters.len()];
    let mut by_page: HashMap<(usize, Size), usize> = HashMap::new();
    for l in &p.slides {
        let (m, s) = place_of(l, p);
        if by_page.insert((m, s), 0).is_none() {
            if let Some(v) = sizes_of.get_mut(m) {
                v.push(s);
            }
        }
    }
    let mut taken: std::collections::HashSet<String> = p.masters.iter().map(|m| m.name.clone()).collect();
    // Last number given to each title: every one is tried once, however many masters share it.
    let mut numbers: HashMap<&str, usize> = HashMap::new();
    let (mut list, mut sizes, mut index) = (vec![], vec![], HashMap::new());
    for (m, mut v) in sizes_of.into_iter().enumerate() {
        if v.is_empty() {
            v.push((p.width, p.height));
        }
        let base = format!("Patron{}", m + 1);
        for (k, s) in v.into_iter().enumerate() {
            let layout = *index.entry(s).or_insert_with(|| {
                sizes.push(s);
                sizes.len() - 1
            });
            by_page.insert((m, s), list.len());
            let title = &p.masters[m].name;
            let u = if k == 0 {
                Used { master: m, name: base.clone(), shown: title.clone(), layout, repeats: None }
            } else {
                let last = numbers.entry(title).or_insert(1);
                let shown = loop {
                    *last += 1;
                    let n = format!("{title} ({last})");
                    if taken.insert(n.clone()) {
                        break n;
                    }
                };
                Used { master: m, name: format!("{base}_{}", k + 1), shown, layout, repeats: Some(base.clone()) }
            };
            list.push(u);
        }
    }
    AllUsed { list, sizes, by_page }
}
impl AllUsed {
    /// The master page of a page.
    pub fn name_of(&self, l: &Slide, p: &Pres) -> &str {
        self.by_page.get(&place_of(l, p)).and_then(|k| self.list.get(*k)).map_or("Patron1", |u| &u.name)
    }
    /// The page layouts: `PM1`, `PM2`…
    pub fn layouts(&self, cm: fn(Emu) -> String, margins: [Emu; 4]) -> String {
        let [left, top, right, bottom] = margins.map(cm);
        let mut o = String::new();
        for (k, (w, h)) in self.sizes.iter().enumerate() {
            let orient = if w >= h { "landscape" } else { "portrait" };
            let _ = write!(o, "<style:page-layout style:name=\"PM{}\"><style:page-layout-properties fo:margin-top=\"{top}\" fo:margin-bottom=\"{bottom}\" fo:margin-left=\"{left}\" fo:margin-right=\"{right}\" fo:page-width=\"{}\" fo:page-height=\"{}\" style:print-orientation=\"{orient}\"/></style:page-layout>", k + 1, cm(*w), cm(*h));
        }
        o
    }
}

#[cfg(test)]
#[path = "page_sizes_tests.rs"]
mod tests;
