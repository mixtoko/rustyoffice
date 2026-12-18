//! Mail merge in the view: preview with a record's data, and access to the editor.
use super::*;
use document::merge::{replace_blocks, FieldView, Data, Origin, Template};
use document::{paragraphs, Block, Document};
use std::collections::HashMap;

/// Pages showing a record's data. The document's own pages wait aside, untouched.
pub(crate) struct Preview {
    originals: Vec<Page>,
    sel: Option<(Pos, Pos)>,
    doc: Document,
    checkpoints: layout::Checkpoints,
    fields: HashMap<u32, Vec<FieldView>>,
    /// Body blocks that hold fields, as they are: section, index and content.
    blocks: Vec<(usize, usize, Block)>,
    row: usize,
}

/// Replacements for one record, by paragraph.
fn changes(c: &HashMap<u32, Vec<FieldView>>, d: &Data, row: usize) -> HashMap<u32, Vec<(u32, u32, String)>> {
    c.iter().map(|(p, v)| (*p, v.iter().map(|x| (x.a, x.b, x.field.value_in(d, row))).collect())).collect()
}

impl WordView {
    /// Shows the document with a record's data without changing it. Only blocks holding fields
    /// are laid out again, starting where they begin.
    pub fn set_preview(&mut self, f: &mut Fonts, d: &Data, row: usize) -> Result<(), String> {
        if let Some(p) = &mut self.preview {
            if p.row == row {
                return Ok(());
            }
            p.row = row;
            let c = changes(&p.fields, d, row);
            let mut page_list = std::mem::take(&mut self.pages);
            let mut all = false;
            for (s, b, x) in &p.blocks {
                let mut x = x.clone();
                replace_blocks(std::slice::from_mut(&mut x), &c);
                p.doc.sections[*s].blocks[*b] = x;
                // If a partial relayout fails, lay out everything at the end.
                all = all || !layout::relayout(&p.doc, f, *s, *b, &mut page_list, &mut p.checkpoints);
            }
            if all {
                (page_list, p.checkpoints) = layout::layout_editable(&p.doc, f);
            }
            let (x, y) = (self.x, self.y);
            self.set_pages(page_list);
            (self.x, self.y) = (x, y);
            return Ok(());
        }
        let e = self.editing.as_ref().ok_or("Pon el cursor en el documento para poder combinarlo")?;
        let mut fields: HashMap<u32, Vec<FieldView>> = HashMap::new();
        for c in e.ed.merge_fields() {
            fields.entry(c.p).or_default().push(c);
        }
        if fields.is_empty() {
            return Err("El documento no tiene campos de combinación: ponlos con los botones del panel".into());
        }
        let mut doc = e.ed.doc.clone();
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
        let c = changes(&fields, d, row);
        for (s, b, _) in &blocks {
            replace_blocks(std::slice::from_mut(&mut doc.sections[*s].blocks[*b]), &c);
        }
        let (page_list, checkpoints) = layout::layout_editable(&doc, f);
        let (x, y) = (self.x, self.y);
        let originals = std::mem::take(&mut self.pages);
        let sel = self.sel.take();
        self.set_pages(page_list);
        (self.x, self.y) = (x, y);
        self.preview = Some(Box::new(Preview { originals, sel, doc, checkpoints, fields, blocks, row }));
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
    /// Record shown, if previewing.
    pub fn preview_row(&self) -> Option<usize> {
        self.preview.as_ref().map(|p| p.row)
    }
    pub fn merge_source(&mut self) -> Option<Origin> {
        self.editing.as_mut()?.ed.merge_source()
    }
    pub fn set_merge_source(&mut self, o: Option<&Origin>) -> Result<(), String> {
        self.editing.as_mut().ok_or("sin editor")?.ed.set_merge_source(o)
    }
    pub fn merge_template(&mut self) -> Result<Template, String> {
        self.editing.as_mut().ok_or("sin editor")?.ed.merge_template()
    }
}
