//! New tables: empty ones and those that come with their cells, as from a spreadsheet.
use super::*;

/// Row of a new table: what a line of 18 pt takes with the margins of the cell, so that the frame
/// is as tall as what is drawn.
pub const ROW_HEIGHT: f32 = 29.2;
/// More than this does not fit on a slide in any way.
pub const MAX_TABLE: (usize, usize) = (100, 40);

/// Cell of a table that comes from elsewhere. The colours of the text are those of the table's
/// style unless the cell brings its own background, or they stand out by themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewCell {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub color: Option<u32>,
    pub fill: Option<u32>,
    /// `l`, `ctr` or `r`.
    pub align: &'static str,
}

/// A colour, and not a grey, that is seen over the light rows of the style of the table.
fn stands_out(c: u32) -> bool {
    let p = [16, 8, 0].map(|k| c >> k & 255);
    let (a, z) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
    a - z >= 80 && p[0] * 3 + p[1] * 6 + p[2] < 1900
}
/// `first`: of the first row, that has a dark background in the style.
fn cell_xml(c: &NewCell, first: bool, a: &str) -> String {
    let lang = crate::text_language();
    let ppr = if matches!(c.align, "" | "l") { String::new() } else { format!("<{a}:pPr algn=\"{}\"/>", c.align) };
    let solid = |c: u32| format!("<{a}:solidFill>{}</{a}:solidFill>", ooxml::theme::picked::dml(&format!("{a}:"), c, ""));
    let on = |b: bool, n: &str| if b { format!(" {n}=\"1\"") } else { String::new() };
    let look = format!("{}{}", on(c.bold, "b"), on(c.italic, "i"));
    let own = c.color.filter(|k| stands_out(*k));
    // The letters somebody coloured were on the white of the sheet.
    let fill = c.fill.or(own.filter(|_| first).map(|_| 0xFF_FFFF));
    let color = fill.map(|_| c.color.unwrap_or(0)).or(own).map_or(String::new(), solid);
    let p: String = c
        .text
        .split('\n')
        .map(|l| {
            let l: String = l.chars().filter(|c| *c == '\t' || !c.is_control()).collect();
            if l.is_empty() {
                format!("<{a}:p>{ppr}<{a}:endParaRPr lang=\"{lang}\" dirty=\"0\"/></{a}:p>")
            } else {
                format!("<{a}:p>{ppr}<{a}:r><{a}:rPr lang=\"{lang}\"{look} dirty=\"0\">{color}</{a}:rPr><{a}:t>{}</{a}:t></{a}:r></{a}:p>", ooxml::tree::escape(&l))
            }
        })
        .collect();
    let fill = fill.map_or(String::new(), solid);
    format!("<{a}:tc><{a}:txBody><{a}:bodyPr/><{a}:lstStyle/>{p}</{a}:txBody><{a}:tcPr>{fill}</{a}:tcPr></{a}:tc>")
}

impl Editor {
    /// Inserts a table in the middle of the slide.
    pub fn insert_table(&mut self, i: usize, rows: usize, cols: usize) -> R<u32> {
        self.insert_cells(i, &vec![vec![NewCell::default(); cols.clamp(1, MAX_TABLE.1)]; rows.clamp(1, MAX_TABLE.0)])
    }
    /// The same, with what goes in each cell. The columns are as wide as their longest text asks.
    pub fn insert_cells(&mut self, i: usize, cells: &[Vec<NewCell>]) -> R<u32> {
        let cols = cells.iter().map(Vec::len).max().unwrap_or(0);
        if cols == 0 || cells.len() > MAX_TABLE.0 || cols > MAX_TABLE.1 {
            return Err("la tabla no cabe en una diapositiva".into());
        }
        let (sw, sh) = self.size_of(i);
        let w = sw * 0.8;
        let h = ROW_HEIGHT * cells.len() as f32;
        let c = [(sw - w) / 2., (sh - h).max(0.) / 2., w, h];
        let long: Vec<f32> = (0..cols).map(|k| cells.iter().filter_map(|r| r.get(k)).flat_map(|c| c.text.split('\n')).map(|l| l.chars().count()).max().unwrap_or(0).clamp(5, 40) as f32 + 2.).collect();
        let all: f32 = long.iter().sum();
        let empty = NewCell::default();
        self.put(i, |p, a, _, n| {
            let grid: String = long.iter().map(|l| format!("<{a}:gridCol w=\"{}\"/>", emu(w * l / all))).collect();
            let rows: String = cells
                .iter()
                .enumerate()
                .map(|(n, r)| {
                    let v: String = (0..cols).map(|k| cell_xml(r.get(k).unwrap_or(&empty), n == 0, a)).collect();
                    format!("<{a}:tr h=\"{}\">{v}</{a}:tr>", emu(ROW_HEIGHT))
                })
                .collect();
            let called = ooxml::word("Tabla");
            format!(
                "<{p}:graphicFrame><{p}:nvGraphicFramePr><{p}:cNvPr id=\"{n}\" name=\"{called} {n}\"/><{p}:cNvGraphicFramePr><{a}:graphicFrameLocks noGrp=\"1\"/></{p}:cNvGraphicFramePr><{p}:nvPr/></{p}:nvGraphicFramePr><{p}:xfrm><{a}:off x=\"{}\" y=\"{}\"/><{a}:ext cx=\"{}\" cy=\"{}\"/></{p}:xfrm><{a}:graphic><{a}:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><{a}:tbl><{a}:tblPr firstRow=\"1\" bandRow=\"1\"><{a}:tableStyleId>{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}</{a}:tableStyleId></{a}:tblPr><{a}:tblGrid>{grid}</{a}:tblGrid>{rows}</{a}:tbl></{a}:graphicData></{a}:graphic></{p}:graphicFrame>",
                emu(c[0]),
                emu(c[1]),
                emu(c[2]),
                emu(c[3]),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_with_its_cells() {
        let mut e = Editor::blank();
        let c = |s: &str| NewCell { text: s.into(), ..Default::default() };
        let v = vec![vec![c("Zona"), c("Ventas & más")], vec![c("Norte\nSur"), NewCell { align: "r", fill: Some(0xFFFF00), bold: true, ..c("1.200,50") }], vec![c("Oeste")]];
        let id = e.insert_cells(0, &v).unwrap();
        let (_, shapes) = e.draw(0, &mut render::Fonts::default()).unwrap();
        let t = shapes.iter().find(|f| f.id == id).unwrap();
        let text = |k: usize| t.cells[k].text.checkpoints.iter().map(|h| h.log.as_str()).collect::<Vec<_>>().join("|");
        assert_eq!(t.cells.len(), 6);
        assert_eq!((text(1).as_str(), text(2).as_str(), text(3).as_str()), ("Ventas & más", "Norte|Sur", "1.200,50"));
        // The red of a sheet is still red, and black is that of the style.
        let ink = |color: u32, first: bool| cell_xml(&NewCell { color: Some(color), ..c("x") }, first, "a");
        assert!(ink(0xFF0000, false).contains("FF0000") && !ink(0xFF0000, false).contains("FFFFFF"));
        assert!(ink(0xFF0000, true).contains("FF0000") && ink(0xFF0000, true).contains("FFFFFF"), "over the dark first row");
        assert!([0, 0x222222, 0xFFFFFF, 0xFFFF00].iter().all(|k| !ink(*k, false).contains("solidFill")));
        assert!(e.insert_cells(0, &[]).is_err());
        assert!(e.insert_cells(0, &vec![vec![c("x")]; 101]).is_err());
    }
}
