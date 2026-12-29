//! The shapes that show the text of a cell: what they say is what the cell says now, not what the file remembers.
use crate::cameras::Camera;
use crate::edit::{err, Editor, R};
use crate::shapes::{Shape, Written};
use crate::Workbook;
use ooxml::tree::{Child, Elem, Tree};
use ooxml::xml::Node;

/// Cells do not say more than this.
const MOST: usize = 32_767;

fn is_run(name: &str) -> bool {
    matches!(name, "r" | "fld")
}
/// The text of a `txBody`, as `Shape` says it.
pub(crate) fn text(body: &Elem) -> String {
    ooxml::chart::dml_text(&body.to_node())
}
/// Leaves a shape with one paragraph that says `s`, with the letters of the first one. One without letters stays as
/// it is.
pub(crate) fn put(sp: &mut Elem, s: &str) {
    let Some(body) = sp.child_mut("txBody") else { return };
    let run = |e: &Elem| is_run(e.local()) && e.child("t").is_some();
    let Some(at) = body.elems().filter(|e| e.is("p")).position(|p| p.elems().any(run)) else { return };
    let mut n = 0;
    body.children.retain(|c| !matches!(c, Child::E(e) if e.is("p")) || { n += 1; n - 1 == at });
    let Some(p) = body.child_mut("p") else { return };
    let mut first = true;
    p.children.retain_mut(|c| {
        let Child::E(e) = c else { return true };
        if !is_run(e.local()) && !e.is("br") {
            return true;
        }
        if !first || !run(e) {
            return false;
        }
        first = false;
        if let Some(t) = e.child_mut("t") {
            t.set_text(s);
        }
        true
    });
}
/// The same in what was read of it.
fn put_read(body: &mut Node, s: &str) -> bool {
    let run = |e: &Node| (e.is("r") || e.is("fld")) && e.child("t").is_some();
    let Some(at) = body.all_items("p").position(|p| p.children.iter().any(run)) else { return false };
    let mut n = 0;
    body.children.retain(|e| !e.is("p") || { n += 1; n - 1 == at });
    let mut first = true;
    for p in body.children.iter_mut().filter(|e| e.is("p")) {
        p.children.retain_mut(|e| {
            if !(e.is("r") || e.is("fld")) && !e.is("br") {
                return true;
            }
            if !first || !run(e) {
                return false;
            }
            first = false;
            e.children.iter_mut().filter(|t| t.is("t")).for_each(|t| t.text = s.into());
            true
        });
    }
    true
}
/// It has its own text from now on.
pub(crate) fn unlink(sp: &mut Elem) {
    if sp.attr("textlink").is_none_or(|t| t.is_empty()) {
        return;
    }
    sp.set_attr("textlink", "");
    sp.walk_mut(&mut |e| {
        if e.is("fld") && e.attr("type").as_deref() == Some("TxLink") {
            e.name = e.name.replace("fld", "r").into();
            e.remove_attr("type");
            e.remove_attr("id");
            e.remove("pPr");
        }
    });
}

impl Workbook {
    /// What the cell that `source` names says now, seen from sheet `i`. `None` if there is no such cell.
    pub(crate) fn said_by(&self, i: usize, source: &str) -> Option<String> {
        let (j, r) = self.seen_by(i, &Camera { source: source.into() })?;
        let s = self.visible(&self.sheets[j], r.f0, r.c0);
        Some(s.chars().take(MOST).collect())
    }
    /// A shape of sheet `i` with what its cell says now, if it is not what it has.
    pub fn with_its_cell(&self, i: usize, s: &Shape) -> Option<Shape> {
        let now = self.said_by(i, s.cell.as_deref()?).filter(|t| *t != s.text)?;
        let w = s.written.as_ref()?;
        let mut body = w.body.clone();
        put_read(&mut body, &now).then(|| {
            let written = Written { body, links: w.links.clone(), color: w.color, major: w.major };
            Shape { text: now, written: Some(written.into()), ..s.clone() }
        })
    }
}
impl Editor {
    /// Leaves in the file what the shapes say now, for those that do not look at the cells.
    pub(crate) fn refresh_linked_texts(&mut self, l: &Workbook) -> R<()> {
        if self.stale.is_empty() {
            return Ok(());
        }
        let own: Vec<Option<String>> = (0..self.parts.len()).map(|i| self.drawing(i)).collect();
        // Also those that are drawn on a chart, that always say the sheet.
        let all: Vec<String> = self.package.names().filter(|n| n.starts_with("xl/drawings/") && n.ends_with(".xml")).map(String::from).collect();
        for p in all {
            if !self.package.shared(&p).is_ok_and(|b| crate::followers::shows_cells(&b)) {
                continue;
            }
            let i = own.iter().position(|d| d.as_ref().is_some_and(|d| d.trim_start_matches('/').eq_ignore_ascii_case(&p))).unwrap_or(0);
            // One that is damaged stays as it came.
            let Ok(mut t) = Tree::read(&self.package.part(&p).map_err(err)?) else { continue };
            let mut any = false;
            t.root.walk_mut(&mut |e| {
                let Some(source) = e.attr("textlink").filter(|t| !t.is_empty()) else { return };
                let Some((j, r)) = l.seen_by(i, &Camera { source: source.to_string() }) else { return };
                if !self.stale.touched(self.parts.get(j).map_or("", |p| p), crate::Range::single(r.f0, r.c0)) {
                    return;
                }
                let Some((now, was)) = l.said_by(i, &source).zip(e.child("txBody").map(text)) else { return };
                if now != was {
                    put(e, &now);
                    any = true;
                }
            });
            if any {
                self.package.set(&p, t.write());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "linked_text_tests.rs"]
mod tests;
