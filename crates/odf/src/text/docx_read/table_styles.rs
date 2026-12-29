//! Table styles: ODT and RTF have nothing like them, so what they give goes in each cell and in
//! its text.
use super::*;

/// What a style, or a part of it, says.
#[derive(Clone, Default)]
pub(super) struct Layer {
    pp: PropP,
    pc: PropC,
    pub borders: [Option<Option<Border>>; 6],
    /// `Some(None)` takes away the colour.
    background: Option<Option<String>>,
    valign: Option<CellVAlign>,
}
#[derive(Clone, Default)]
pub(super) struct TableStyle {
    parent: Option<String>,
    pub borders: [Option<Option<Border>>; 6],
    /// Top, bottom, left, right.
    pub margins: [Option<f32>; 4],
    bands: [Option<usize>; 2],
    pub indented: bool,
    whole: Layer,
    parts: Vec<(String, Layer)>,
}
/// Where a cell is, and what of the style is wanted.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub row: usize,
    pub rows: usize,
    pub cell: usize,
    pub cells: usize,
    pub column: usize,
}
/// `w:tblLook`: first and last row, first and last column, bands of rows and of columns.
#[derive(Clone, Copy)]
pub(super) struct Look([bool; 6]);
impl Look {
    pub fn read(l: Option<&E>) -> Look {
        let bits = l.and_then(|l| l.attr("w:val")).and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(0x04A0);
        let on = |k: &str, bit: u32| l.and_then(|l| l.attr(k)).map_or(bits & bit != 0, |v| matches!(v, "1" | "true" | "on"));
        Look([on("w:firstRow", 0x20), on("w:lastRow", 0x40), on("w:firstColumn", 0x80), on("w:lastColumn", 0x100), !on("w:noHBand", 0x200), !on("w:noVBand", 0x400)])
    }
}

/// Colour of a `w:shd`, if it says one: with a pattern, the one that is seen.
pub(super) fn shade(s: &E) -> Option<String> {
    let color = |k: &str| s.attr(k).filter(|f| f.len() == 6).and_then(|f| u32::from_str_radix(f, 16).ok());
    let fill = color("w:fill");
    let seen = match s.attr("w:val").and_then(ooxml::shade::ink) {
        Some(k) => Some(ooxml::shade::blend(k, color("w:color"), fill)),
        None => fill,
    };
    seen.map(|c| format!("{c:06X}"))
}
pub(super) fn vertical(v: &str) -> CellVAlign {
    match v {
        "center" => CellVAlign::Center,
        "bottom" => CellVAlign::Bottom,
        _ => CellVAlign::Top,
    }
}
/// Top, bottom, left and right margins of the cells.
pub(super) fn margins(m: &E) -> [Option<f32>; 4] {
    [("w:top", "w:top"), ("w:bottom", "w:bottom"), ("w:left", "w:start"), ("w:right", "w:end")].map(|(k, k2)| m.child(k).or(m.child(k2)).and_then(|x| x.attr("w:w")).and_then(tw))
}

impl L<'_, '_> {
    fn layer(&self, e: &E) -> Layer {
        let c = e.child("w:tcPr");
        Layer {
            pp: e.child("w:pPr").map(para_props_of).unwrap_or_default(),
            pc: e.child("w:rPr").map(|r| self.rp_of(r).1).unwrap_or_default(),
            borders: c.and_then(|c| c.child("w:tcBorders")).map(table_borders).unwrap_or_default(),
            background: c.and_then(|c| c.child("w:shd")).map(shade),
            valign: c.and_then(|c| val(c, "w:vAlign")).map(vertical),
        }
    }
    pub(super) fn table_style(&mut self, id: &str, e: &E) {
        let mut s = TableStyle { parent: val(e, "w:basedOn").map(String::from), whole: self.layer(e), ..Default::default() };
        if let Some(p) = e.child("w:tblPr") {
            s.borders = p.child("w:tblBorders").map(table_borders).unwrap_or_default();
            s.margins = p.child("w:tblCellMar").map(margins).unwrap_or_default();
            s.bands = ["w:tblStyleRowBandSize", "w:tblStyleColBandSize"].map(|k| val(p, k).and_then(|v| v.parse().ok()));
            s.indented = p.child("w:tblInd").is_some();
        }
        s.parts = e.children("w:tblStylePr").take(20).filter_map(|x| Some((x.attr("w:type")?.to_string(), self.layer(x)))).collect();
        if e.attr("w:default").is_some_and(|d| matches!(d, "1" | "true")) {
            self.default_table = Some(id.to_string());
        }
        self.table_styles.insert(id.to_string(), s);
    }
    /// The style of a table and those it is based on, from the first of them.
    pub(super) fn table_chain(&self, id: Option<&str>) -> Vec<TableStyle> {
        let mut v = vec![];
        let mut at = id.or(self.default_table.as_deref());
        while let Some(s) = at.and_then(|i| self.table_styles.get(i)).filter(|_| v.len() < 20) {
            v.push(s.clone());
            at = s.parent.as_deref();
        }
        v.reverse();
        v
    }

    /// What the style gives a cell, all together.
    pub(super) fn cell_layer(&self, chain: &[TableStyle], look: Look, at: Place) -> Layer {
        let [first_row, last_row, first_col, last_col, rows, cols] = look.0;
        let size = |k: usize| chain.iter().rev().find_map(|s| s.bands[k]).unwrap_or(1).max(1);
        let mut names: Vec<&str> = vec![];
        if cols {
            names.push(if (at.column.saturating_sub(first_col as usize) / size(1)) % 2 == 0 { "band1Vert" } else { "band2Vert" });
        }
        if rows {
            names.push(if (at.row.saturating_sub(first_row as usize) / size(0)) % 2 == 0 { "band1Horz" } else { "band2Horz" });
        }
        if first_col && at.cell == 0 {
            names.push("firstCol");
        }
        if last_col && at.cell + 1 == at.cells {
            names.push("lastCol");
        }
        if first_row && at.row == 0 {
            names = vec!["firstRow"];
        }
        if last_row && at.row + 1 == at.rows {
            names.push("lastRow");
        }
        let mut o = Layer::default();
        let mut add = |l: &Layer| {
            o.pp.over(&l.pp);
            o.pc.over(&l.pc);
            for (a, b) in o.borders.iter_mut().zip(&l.borders) {
                if b.is_some() {
                    *a = b.clone();
                }
            }
            if l.background.is_some() {
                o.background = l.background.clone();
            }
            o.valign = l.valign.or(o.valign);
        };
        chain.iter().for_each(|s| add(&s.whole));
        for n in ["wholeTable"].into_iter().chain(names) {
            chain.iter().flat_map(|s| &s.parts).filter(|p| p.0 == n).for_each(|p| add(&p.1));
        }
        o
    }

    /// The layer on a cell that has read what is its own.
    pub(super) fn dress(&mut self, l: Layer, cell: &mut Cell, own_background: bool) {
        if !own_background {
            cell.background = l.background.flatten();
        }
        cell.valign = cell.valign.or(l.valign);
        if l.pp != PropP::default() || l.pc != PropC::default() {
            self.dress_text(&l.pp, &l.pc, &mut cell.blocks);
        }
    }
    /// The text takes only what neither its style nor itself says.
    pub(super) fn dress_text(&mut self, pp: &PropP, pc: &PropC, blocks: &mut [Block]) {
        for b in blocks {
            let Block::P(p) = b else { continue };
            let style = p.style.clone().or_else(|| self.default_style.clone()).unwrap_or_default();
            let of = self.said_by(&style);
            p.pp.under(pp, &[&of.0]);
            p.pc.under(pc, &[&of.1]);
            for i in &mut p.ins {
                match i {
                    Ins::Text { style, pc: c, .. } => {
                        let own = style.as_deref().map(|s| self.said_by(s));
                        let none = PropC::default();
                        c.under(pc, &[&of.1, own.as_ref().map_or(&none, |o| &o.1)]);
                    }
                    Ins::Tab { pc: c } | Ins::Field { pc: c, .. } | Ins::Note { pc: c, .. } => c.under(pc, &[&of.1]),
                    _ => {}
                }
            }
        }
    }
    /// What a style and those it is based on say, without the defaults of the document.
    fn said_by(&mut self, id: &str) -> std::rc::Rc<(PropP, PropC)> {
        if let Some(x) = self.said.get(id) {
            return x.clone();
        }
        let mut chain = vec![];
        let mut at = Some(id);
        while let Some(s) = at.and_then(|i| self.doc.style(i)).filter(|_| chain.len() < 40) {
            chain.push(s);
            at = s.parent.as_deref();
        }
        let mut x = (PropP::default(), PropC::default());
        for s in chain.iter().rev() {
            x.0.over(&s.pp);
            x.1.over(&s.pc);
        }
        let x = std::rc::Rc::new(x);
        self.said.insert(id.to_string(), x.clone());
        x
    }
}
