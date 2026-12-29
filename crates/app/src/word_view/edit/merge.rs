//! Mail merge in the view: preview with a record's data, and access to the editor.
use super::*;
use document::merge::{comes_out_empty, replace_blocks, FieldView, Data, Origin, Template};
use document::{paragraphs, Block, Document};
use crate::Arc;
use std::collections::HashMap;

/// Pages showing a record's data. The document's own pages wait aside, untouched.
pub(crate) struct Preview {
    originals: Vec<Page>,
    sel: Option<(Pos, Pos)>,
    /// What the ribbon said where the cursor was left.
    look: Box<Appearance>,
    doc: Document,
    checkpoints: layout::Checkpoints,
    fields: HashMap<u32, Vec<FieldView>>,
    /// Body blocks that hold fields, as they are: section, index and content.
    blocks: Vec<(usize, usize, Block)>,
    /// Those of the notes, the headers and the footers.
    beside: Beside,
    /// Those of them that are not in `doc`, because they come out empty.
    gone: Vec<(usize, usize)>,
    /// The record shown, and the next ones for `NEXT` fields.
    rows: Vec<usize>,
    /// Where the values are in the text that is seen.
    places: Places,
}
/// The notes, the headers and the footers that hold fields, as they are.
#[derive(Default)]
struct Beside {
    notes: Vec<(usize, Vec<Block>)>,
    /// With its section, and which one it is: the three headers and the three footers.
    stories: Vec<(usize, usize, Arc<Vec<Block>>)>,
}
impl Beside {
    fn of(doc: &Document, fields: &HashMap<u32, Vec<FieldView>>) -> Beside {
        let any = |b: &[Block]| {
            let mut any = false;
            paragraphs(b, &mut |p| any |= fields.contains_key(&p.id));
            any
        };
        let notes = doc.notes.iter().enumerate().filter(|n| any(&n.1.blocks)).map(|(i, n)| (i, n.blocks.clone())).collect();
        let stories = doc.sections.iter().enumerate().flat_map(|(i, s)| s.headers.iter().chain(&s.footers).enumerate().filter_map(move |(k, z)| Some((i, k, z.clone()?)))).filter(|x| any(&x.2)).collect();
        Beside { notes, stories }
    }
    fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.stories.is_empty()
    }
    /// Puts them in `doc` with what goes in the place of their fields.
    fn fill(&self, doc: &mut Document, c: &HashMap<u32, Vec<(u32, u32, String)>>) {
        for (i, b) in &self.notes {
            let mut b = b.clone();
            replace_blocks(&mut b, c);
            doc.notes[*i].blocks = b;
        }
        for (i, k, z) in &self.stories {
            let mut b = Vec::clone(z);
            replace_blocks(&mut b, c);
            let s = &mut doc.sections[*i];
            if let Some(x) = s.headers.iter_mut().chain(&mut s.footers).nth(*k) {
                *x = Some(b.into());
            }
        }
    }
}
pub(crate) type Places = HashMap<u32, Vec<(u32, u32)>>;
/// Where each value goes once it is in the place of its field.
fn places(c: &HashMap<u32, Vec<(u32, u32, String)>>) -> Places {
    c.iter().map(|(p, v)| {
        let mut moved = 0i64;
        let at = |(a, b, s): &(u32, u32, String)| {
            let long = s.bytes().filter(|c| *c != b'\r').count() as i64;
            let from = *a as i64 + moved;
            moved += long - (*b as i64 - *a as i64);
            (from.max(0) as u32, (from + long).max(0) as u32)
        };
        (*p, v.iter().map(at).collect())
    }).collect()
}

/// Replacements for one record (or several, with `NEXT`), by paragraph.
fn changes(c: &HashMap<u32, Vec<FieldView>>, d: &Data, rows: &[usize]) -> HashMap<u32, Vec<(u32, u32, String)>> {
    c.iter().map(|(p, v)| (*p, v.iter().map(|x| (x.a, x.b, rows.get(x.ahead as usize).map(|r| x.field.value_in(d, *r)).unwrap_or_default())).collect())).collect()
}

/// The blocks that only have fields and come out empty. The last one of a section stays, as in the
/// merged document.
fn empty_ones(doc: &Document, gone: &[(usize, usize)], blocks: &[(usize, usize, Block)], c: &HashMap<u32, Vec<(u32, u32, String)>>) -> Vec<(usize, usize)> {
    let all = |s: usize| doc.sections[s].blocks.len() + gone.iter().filter(|g| g.0 == s).count();
    blocks.iter().filter(|(s, b, x)| b + 1 < all(*s) && matches!(x, Block::Paragraph(p) if comes_out_empty(p, c))).map(|x| (x.0, x.1)).collect()
}

impl WordView {
    /// Shows the document with the data of the first of `rows` without changing it, and of the
    /// following ones after each `NEXT`. Only blocks holding fields
    /// are laid out again, starting where they begin.
    pub fn set_preview(&mut self, f: &mut Fonts, d: &Data, rows: &[usize]) -> Result<(), String> {
        if let Some(p) = &mut self.preview {
            let n = 1 + p.fields.values().flatten().map(|x| x.ahead as usize).max().unwrap_or(0);
            let rows = &rows[..rows.len().min(n)];
            if p.rows == rows {
                return Ok(());
            }
            p.rows = rows.to_vec();
            let c = changes(&p.fields, d, rows);
            p.places = places(&c);
            let mut page_list = std::mem::take(&mut self.pages);
            let gone = empty_ones(&p.doc, &p.gone, &p.blocks, &c);
            let mut all = gone != p.gone;
            p.beside.fill(&mut p.doc, &c);
            if all {
                // Back to all of them, from first to last, and out with those of this record.
                for (s, b, x) in p.blocks.iter().filter(|x| p.gone.contains(&(x.0, x.1))) {
                    p.doc.sections[*s].blocks.insert(*b, x.clone());
                }
                gone.iter().rev().for_each(|(s, b)| drop(p.doc.sections[*s].blocks.remove(*b)));
                p.gone = gone;
            }
            for (s, b, x) in p.blocks.iter().filter(|x| !p.gone.contains(&(x.0, x.1))) {
                let mut x = x.clone();
                replace_blocks(std::slice::from_mut(&mut x), &c);
                let b = &(b - p.gone.iter().filter(|g| g.0 == *s && g.1 < *b).count());
                p.doc.sections[*s].blocks[*b] = x;
                // If a partial relayout fails, lay out everything at the end.
                all = all || !p.beside.is_empty() || !layout::relayout(&p.doc, f, *s, *b, &mut page_list, &mut p.checkpoints);
            }
            if all || !p.beside.is_empty() {
                (page_list, p.checkpoints) = layout::layout_editable(&p.doc, f);
            }
            let (x, y) = (self.x, self.y);
            self.set_pages(page_list);
            (self.x, self.y) = (x, y);
            return Ok(());
        }
        let look = Box::new(self.appearance());
        let e = self.editing.as_mut().ok_or("Pon el cursor en el documento para poder combinarlo")?;
        let mut fields: HashMap<u32, Vec<FieldView>> = HashMap::new();
        for c in e.ed.merge_fields_now() {
            fields.entry(c.p).or_default().push(c);
        }
        if fields.is_empty() {
            return Err("El documento no tiene campos de combinación: ponlos con los botones del panel".into());
        }
        let mut doc = e.ed.doc.clone();
        // The data are seen, by pages: it is what will be printed.
        doc.screen = None;
        let mut blocks = vec![];
        for (s, sec) in doc.sections.iter().enumerate() {
            for (b, x) in sec.blocks.iter().enumerate() {
                let mut any = false;
                paragraphs(std::slice::from_ref(x), &mut |p| any |= fields.contains_key(&p.id));
                if any {
                    blocks.push((s, b, x.clone()));
                }
            }
        }
        let n = 1 + fields.values().flatten().map(|x| x.ahead as usize).max().unwrap_or(0);
        let rows = rows[..rows.len().min(n)].to_vec();
        let c = changes(&fields, d, &rows);
        for (s, b, _) in &blocks {
            replace_blocks(std::slice::from_mut(&mut doc.sections[*s].blocks[*b]), &c);
        }
        let beside = Beside::of(&doc, &fields);
        beside.fill(&mut doc, &c);
        let gone = empty_ones(&doc, &[], &blocks, &c);
        gone.iter().rev().for_each(|(s, b)| drop(doc.sections[*s].blocks.remove(*b)));
        let (page_list, checkpoints) = layout::layout_editable(&doc, f);
        let (x, y) = (self.x, self.y);
        let originals = std::mem::take(&mut self.pages);
        let sel = self.sel.take();
        self.set_pages(page_list);
        (self.x, self.y) = (x, y);
        self.preview = Some(Box::new(Preview { originals, sel, look, doc, checkpoints, fields, blocks, beside, gone, rows, places: places(&c) }));
        Ok(())
    }
    /// Back to the document as is, with the cursor where it was.
    pub fn exit_preview(&mut self) {
        if let Some(p) = self.preview.take() {
            let (x, y) = (self.x, self.y);
            self.set_pages(p.originals);
            (self.x, self.y, self.sel) = (x, y, p.sel);
        }
    }
    pub(super) fn preview_look(&self) -> Option<Appearance> {
        self.preview.as_ref().map(|p| Appearance::clone(&p.look))
    }
    pub(in crate::word_view) fn preview_places(&self) -> Option<&Places> {
        self.preview.as_ref().map(|p| &p.places)
    }
    /// The merge fields are seen with a background, or not.
    pub fn shade_merge(&mut self) {
        self.merge_shades = if self.merge_shades.is_some() { None } else { Some(Default::default()) };
    }
    pub fn shades_merge(&self) -> bool {
        self.merge_shades.is_some()
    }
    /// Record shown, if previewing.
    pub fn preview_row(&self) -> Option<usize> {
        self.preview.as_ref()?.rows.first().copied()
    }
    pub fn merge_source(&mut self) -> Option<Origin> {
        self.editing.as_mut()?.ed.merge_source()
    }
    pub fn merge_target(&mut self) -> Option<(String, Option<String>)> {
        self.editing.as_mut()?.ed.merge_target()
    }
    pub fn set_merge_source(&mut self, o: Option<&Origin>) -> Result<(), String> {
        self.editing.as_mut().ok_or("sin editor")?.ed.set_merge_source(o)
    }
    pub fn merge_template(&mut self) -> Result<Template, String> {
        self.editing.as_mut().ok_or("sin editor")?.ed.merge_template()
    }
}
