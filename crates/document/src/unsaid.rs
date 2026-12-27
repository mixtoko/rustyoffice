//! What a document has and a web page made from it does not say: how its paragraphs and its tables are
//! placed, their lines, and some effects of the letters. It is said before it is lost.
use crate::{Align, Block, BorderStyle, Cell, Document, LetterFx, LineRule, Paragraph, PropC, RunContent, Side, Table, Underline, UnionV, Vertical};
use std::collections::HashMap;

/// The lines of the tables of a page that is opened, in points and with their colour.
const OURS: (f32, u32) = (0.5, 0xA6_A6A6);

/// The spaces of the first paragraph of each kind: what a kind has is its look, and not a format of its own.
type Kind = (Option<u8>, bool, bool, bool, bool);
struct Look {
    /// It was opened as a page, and is saved as it was.
    page: bool,
    /// It has been saved as a page already: its tables have the lines that it was given.
    again: bool,
    /// By `export`, that says some more.
    export: bool,
    spaces: HashMap<Kind, (f32, f32, LineRule)>,
    /// The last paragraph was in a list.
    listed: bool,
    lines: Option<Option<(f32, u32)>>,
}
/// Whether some format is lost when it is saved as a page; `again`: that already is there.
pub(crate) fn by_a_page(d: &Document, again: bool) -> bool {
    lost(d, d.of_page, again && !d.of_page, false)
}
/// The same when it is exported.
pub(crate) fn by_an_export(d: &Document) -> bool {
    lost(d, false, false, true)
}
fn lost(d: &Document, page: bool, again: bool, export: bool) -> bool {
    let mut l = Look { page, again, export, spaces: HashMap::new(), listed: false, lines: None };
    d.sections.iter().any(|s| s.blocks.iter().any(|b| l.block(b, false)))
}
/// An empty paragraph with a line under it, or over it, is the line that a page has a tag for. Thicker or with a colour,
/// that is lost.
pub(crate) fn is_rule(p: &Paragraph) -> bool {
    let edge = |k: usize| p.prop.borders[k].is_some_and(|s| s.thickness > 0.);
    p.chunks.is_empty() && p.prop.num.is_none() && p.prop.outline.is_none() && edge(0) != edge(2) && !edge(1) && !edge(3) && p.prop.background.is_none() && p.prop.frame.is_none()
}
fn is_usual_rule(p: &Paragraph) -> bool {
    is_rule(p) && p.prop.borders.iter().flatten().all(|s| s.thickness < 2. && is_grey(s.color))
}
/// Or black.
fn is_grey(c: u32) -> bool {
    c.to_le_bytes()[..3].iter().all(|x| x.abs_diff(c as u8) < 8)
}
/// The lines of the first table, if it has them and they are the same all over: thickness and colour.
pub(crate) fn grid(d: &Document) -> Option<(f32, u32)> {
    let t = d.sections.iter().flat_map(|s| &s.blocks).find_map(|b| if let Block::Table(t) = b { Some(t) } else { None })?;
    lines(t)?
}
/// Those of a table: `None` if they are not the same all over, and `Some(None)` if there are none.
fn lines(t: &Table) -> Option<Option<(f32, u32)>> {
    let one = |s: &Option<Side>| s.filter(|s| s.thickness > 0.).map(|s| (s.thickness, s.color & 0xFF_FFFF, s.style));
    let mut all = t.rows.iter().filter(|r| !r.deleted).flat_map(|r| &r.cells).flat_map(|c| {
        // The parts of one that is merged have no line between them.
        let inner = [c.union == UnionV::Continue, false, c.union != UnionV::No, false];
        c.borders.iter().zip(inner).filter(|x| !x.1).map(|x| one(x.0)).collect::<Vec<_>>()
    });
    let first = all.next()?;
    all.all(|s| s == first).then_some(())?;
    match first {
        None => Some(None),
        Some((w, c, BorderStyle::Simple)) => Some(Some((w, c))),
        _ => None,
    }
}
fn far(a: f32, b: f32) -> bool {
    (a - b).abs() > 0.6
}
impl Look {
    fn block(&mut self, b: &Block, cell: bool) -> bool {
        match b {
            _ if b.is_deleted() => false,
            Block::Paragraph(p) => self.paragraph(p, cell),
            Block::Table(t) => {
                self.listed = false;
                self.table(t) || t.rows.iter().filter(|r| !r.deleted).flat_map(|r| &r.cells).any(|c| self.cell(c))
            }
        }
    }
    fn paragraph(&mut self, p: &Paragraph, cell: bool) -> bool {
        let q = &p.prop;
        if is_usual_rule(p) {
            self.listed = false;
            return false;
        }
        // How our own styles look is not something that is lost: a page that is opened has them.
        let ours = self.page && ["SourceCode", "SourceMarkup", "HorizontalRule", "TableCaption", "Quote", "ListParagraph"].iter().any(|s| q.style.starts_with(s));
        let item = q.num.is_some();
        let was_listed = self.listed;
        self.listed = item || was_listed && q.left > 0.5;
        if ours {
            return self.letters(p, true);
        }
        let framed = q.borders.iter().chain([&q.border_between]).any(Option::is_some) || q.background.is_some() && !self.export || q.frame.is_some() || q.drop_cap.is_some();
        let placed = !item && (q.first_line.abs() > 0.5 || q.left > 0.5 && !was_listed && q.left > q.right) || q.rtl;
        let own = (q.before, q.after, q.line_spacing);
        let kind = (q.outline, item, q.left > 0.5, q.right > 0.5, cell);
        // One without text shows little of its spaces.
        let known = if p.chunks.is_empty() { own } else { *self.spaces.entry(kind).or_insert(own) };
        framed || placed || far(own.0, known.0) || far(own.1, known.1) || !same_lines(own.2, known.2) || self.letters(p, false)
    }
    fn letters(&self, p: &Paragraph, ours: bool) -> bool {
        p.chunks.iter().any(|r| (!ours && matches!(r.content, RunContent::Tab)) || self.effects(&r.prop))
    }
    fn effects(&self, c: &PropC) -> bool {
        let line = c.underline.is_some_and(|u| u != Underline::Simple) && c.link.is_none() || c.underline_color.is_some() && c.underline.is_some();
        let fx = if self.export { LetterFx { emphasis: c.fx.emphasis, ..Default::default() } } else { LetterFx::default() };
        let more = !self.export && (c.overline.is_some() || c.caps || c.small_caps);
        line || more || c.fx != fx || c.hidden || c.double_strike || c.raise.abs() > 0.5 || c.char_spacing.abs() > 0.05
    }
    fn table(&mut self, t: &Table) -> bool {
        let lines = lines(t);
        // Those of all the tables are said once.
        let known = *self.lines.get_or_insert(if self.page { Some(OURS) } else { lines.flatten() });
        // A new one has the thin lines of any table.
        let same = |a: (f32, u32), b: (f32, u32)| (a.0 - b.0).abs() < 0.1 && a.1 == b.1 || self.page && is_thin(a);
        let other = match (lines, known) {
            (None, _) => true,
            // A table without them is told in its tag.
            (Some(None), k) => k.is_some() && !self.page,
            (Some(Some(a)), Some(b)) => !same(a, b),
            (Some(Some(_)), None) => true,
        };
        let v = t.column_widths(400.);
        let uneven = v.iter().any(|w| (w - v[0]).abs() > 3.);
        // The exported one always has the same lines.
        (if self.export { lines.is_none_or(|l| l.is_none()) } else if self.again { lines.is_none() } else { other }) || uneven || t.align != Align::Left && t.float.is_none()
    }
    fn cell(&mut self, c: &Cell) -> bool {
        c.turn != 0 || c.vertical != Vertical::Top || c.blocks.iter().any(|b| self.block(b, true))
    }
}
/// As the lines that any program gives to a table.
fn is_thin(a: (f32, u32)) -> bool {
    a.0 <= 1. && is_grey(a.1)
}
pub(crate) fn has_lines(t: &Table) -> bool {
    lines(t) != Some(None)
}
/// The lines of a table of a page are not those that it was opened with, nor any that its tag can say.
pub(crate) fn has_other_lines(t: &Table) -> bool {
    let bare = t.web.as_deref().is_some_and(|w| !crate::plain::Told::of(w).drawn);
    !matches!(lines(t), Some(None | Some(OURS))) && !(bare && matches!(lines(t), Some(Some(l)) if is_thin(l)))
}
fn same_lines(a: LineRule, b: LineRule) -> bool {
    match (a, b) {
        (LineRule::Multiple(a), LineRule::Multiple(b)) => (a - b).abs() < 0.03,
        _ => a == b,
    }
}
