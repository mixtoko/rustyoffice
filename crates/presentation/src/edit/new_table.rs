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
    /// The rows and the columns that it takes, if they are several. Those that it covers say nothing.
    pub span: (usize, usize),
}
/// The size of the letters of a new table, and what a cell leaves at both sides of them, in points.
const LETTERS: f32 = 18.;
const MARGINS: f32 = 14.4;

/// What the longest piece of a text that is to be in one line takes, more or less: a word or, if `whole`, all of a
/// number, with its currency, or of a date.
fn unbroken(s: &str, bold: bool, whole: bool) -> f32 {
    let long = |s: &str| s.chars().take(100).map(ooxml::widths::exact).sum::<f32>();
    let one = |l: &str| {
        let number = l.len() <= 20 && l.trim_start_matches(|c: char| c.is_whitespace() || "-+($€£".contains(c)).starts_with(|c: char| c.is_ascii_digit());
        if whole && number { long(l.trim()) } else { l.split_whitespace().map(long).fold(0., f32::max) }
    };
    s.split('\n').map(one).fold(0., f32::max) * LETTERS * if bold { 1.08 } else { 1. }
}
/// How wide the columns are: as their longest texts ask, but with no word in two lines if there is room for that.
/// If there is not, they take up to `most` of room, and it is the longest ones that are broken, as few as can be.
fn widths(cells: &[Vec<NewCell>], cols: usize, room: f32, most: f32) -> Vec<f32> {
    // In how many lines the longest text of all is.
    let lines = |w: &[f32]| cells.iter().flat_map(|r| r.iter().zip(w)).filter(|c| c.0.span.1 <= 1).flat_map(|(c, w)| c.text.split('\n').map(move |l| line(l) / (w - MARGINS).max(1.))).fold(0., f32::max);
    let whole = shared(cells, cols, room, most, true);
    let tall = lines(&whole);
    if tall <= 3. {
        return whole;
    }
    // Rather than that, the figures and the dates with several words may be in two.
    let broken = shared(cells, cols, room, most, false);
    if lines(&broken) <= tall - 1. { broken } else { whole }
}
/// What a text takes in one line.
fn line(s: &str) -> f32 {
    s.chars().take(1000).map(ooxml::widths::exact).sum::<f32>() * LETTERS
}
fn shared(cells: &[Vec<NewCell>], cols: usize, mut room: f32, most: f32, whole: bool) -> Vec<f32> {
    // Those over several columns ask for nothing.
    let of = |k: usize| cells.iter().enumerate().filter_map(move |(n, r)| Some((n, r.get(k)?))).filter(|c| c.1.span.1 <= 1);
    let long: Vec<f32> = (0..cols).map(|k| of(k).flat_map(|c| c.1.text.split('\n')).map(|l| l.chars().count()).max().unwrap_or(0).clamp(5, 40) as f32 + 2.).collect();
    let all: f32 = long.iter().sum();
    let mut v: Vec<f32> = long.iter().map(|l| room * l / all).collect();
    // The first row is bold in the style of the table.
    let least = |whole: bool| -> Vec<f32> { (0..cols).map(|k| of(k).map(|(n, c)| unbroken(&c.text, c.bold || n == 0, whole)).fold(0., f32::max) + MARGINS).collect() };
    let mut need = least(whole);
    if need.iter().sum::<f32>() > room {
        need = least(false);
        let more = need.iter().sum::<f32>().clamp(room, most.max(room));
        if need.iter().sum::<f32>() <= more {
            // What some lack is taken from the room there is beside the table, before than from the others.
            let lack: f32 = v.iter().zip(&need).map(|(w, n)| (n - w).max(0.)).sum();
            let extra = (most - room).clamp(0., lack);
            if lack > 0. {
                v.iter_mut().zip(&need).for_each(|(w, n)| *w += (n - *w).max(0.) * extra / lack);
            }
            room += extra;
        } else {
            v.iter_mut().for_each(|w| *w *= more / room);
            room = more;
        }
    }
    if need.iter().sum::<f32>() > room {
        // The longest ones, in no more than three lines, if the others are whole with that. Those that ask for
        // nearly the same are broken together or not at all: twelve months are twelve equal columns.
        let mut by_length: Vec<usize> = (0..cols).collect();
        by_length.sort_by(|a, b| need[*b].total_cmp(&need[*a]));
        for broken in 1..cols {
            let (long, others) = by_length.split_at(broken);
            let letters = |k: usize| need[k] - MARGINS;
            if letters(long[broken - 1]) < letters(others[0]) * 1.5 {
                continue;
            }
            let left = room - others.iter().map(|k| need[*k]).sum::<f32>() - MARGINS * broken as f32;
            let part = left / long.iter().map(|k| need[*k] - MARGINS).sum::<f32>();
            if part >= 0.36 {
                long.iter().for_each(|k| need[*k] = (need[*k] - MARGINS) * part + MARGINS);
                return need;
            }
        }
        // The same for those that do not fit in it, and what they need for the others.
        let mut order = need.clone();
        order.sort_by(f32::total_cmp);
        let (mut left, mut most) = (room, 0.);
        for (k, w) in order.iter().enumerate() {
            most = left / (cols - k) as f32;
            if *w > most {
                break;
            }
            left -= w;
        }
        return need.iter().map(|w| w.min(most)).collect();
    }
    // What some lack is given by those with more than they need.
    let lack: f32 = v.iter().zip(&need).map(|(w, n)| (n - w).max(0.)).sum();
    let spare: f32 = v.iter().zip(&need).map(|(w, n)| (w - n).max(0.)).sum();
    if lack > 0. && spare > 0. {
        let part = (lack / spare).min(1.);
        v.iter_mut().zip(&need).for_each(|(w, n)| *w = if *w < *n { *n } else { *w - (*w - n) * part });
    }
    v
}
/// What the merged cells say of each place, by rows. They do not go out of the table nor over each other.
fn merged(cells: &[Vec<NewCell>], cols: usize) -> Vec<Vec<String>> {
    let rows = cells.len();
    let mut o = vec![vec![String::new(); cols]; rows];
    let mut taken = vec![vec![false; cols]; rows];
    for (r, row) in cells.iter().enumerate() {
        for (c, x) in row.iter().enumerate().filter(|(_, x)| x.span.0 > 1 || x.span.1 > 1) {
            let wide = (c..cols).take(x.span.1.max(1)).take_while(|k| !taken[r][*k]).count();
            let high = (r..rows).take(x.span.0.max(1)).take_while(|k| !taken[*k][c..c + wide].contains(&true)).count();
            if wide * high <= 1 {
                continue;
            }
            for (i, j) in (0..high).flat_map(|i| (0..wide).map(move |j| (i, j))) {
                taken[r + i][c + j] = true;
                let say = |on: bool, s: String| if on { s } else { String::new() };
                o[r + i][c + j] = say(i == 0 && high > 1, format!(" rowSpan=\"{high}\"")) + &say(j == 0 && wide > 1, format!(" gridSpan=\"{wide}\"")) + &say(j > 0, " hMerge=\"1\"".into()) + &say(i > 0, " vMerge=\"1\"".into());
            }
        }
    }
    o
}

/// A colour, and not a grey, that is seen over the light rows of the style of the table.
fn stands_out(c: u32) -> bool {
    let p = [16, 8, 0].map(|k| c >> k & 255);
    let (a, z) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
    a - z >= 80 && p[0] * 3 + p[1] * 6 + p[2] < 1900
}
/// `first`: of the first row, that has a dark background in the style. `merged`: how it is with others.
fn cell_xml(c: &NewCell, first: bool, merged: &str, a: &str) -> String {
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
    format!("<{a}:tc{merged}><{a}:txBody><{a}:bodyPr/><{a}:lstStyle/>{p}</{a}:txBody><{a}:tcPr>{fill}</{a}:tcPr></{a}:tc>")
}

impl Editor {
    /// Inserts a table in the middle of the slide.
    pub fn insert_table(&mut self, i: usize, rows: usize, cols: usize) -> R<u32> {
        self.insert_cells(i, &vec![vec![NewCell::default(); cols.clamp(1, MAX_TABLE.1)]; rows.clamp(1, MAX_TABLE.0)])
    }
    /// The same, with what goes in each cell. The columns are as wide as their longest text asks.
    pub fn insert_cells(&mut self, i: usize, cells: &[Vec<NewCell>]) -> R<u32> {
        self.insert_cells_in(i, cells, None)
    }
    /// The same, that wide in points.
    pub fn insert_cells_in(&mut self, i: usize, cells: &[Vec<NewCell>], width: Option<f32>) -> R<u32> {
        let cols = cells.iter().map(Vec::len).max().unwrap_or(0);
        if cols == 0 || cells.len() > MAX_TABLE.0 || cols > MAX_TABLE.1 {
            return Err("la tabla no cabe en una diapositiva".into());
        }
        let (sw, sh) = self.size_of(i);
        let w = width.filter(|w| *w > 10.).unwrap_or(sw * 0.8);
        let h = ROW_HEIGHT * cells.len() as f32;
        // One that is not told how wide it is may leave less at its sides, if it has much to say.
        let (widths, merged) = (widths(cells, cols, w, if width.is_some() { w } else { sw * 0.92 }), merged(cells, cols));
        let w = widths.iter().sum::<f32>();
        let c = [(sw - w) / 2., (sh - h).max(0.) / 2., w, h];
        let empty = NewCell::default();
        self.put(i, |p, a, _, n| {
            let grid: String = widths.iter().map(|w| format!("<{a}:gridCol w=\"{}\"/>", emu(*w))).collect();
            let rows: String = cells
                .iter()
                .enumerate()
                .map(|(n, r)| {
                    let v: String = (0..cols).map(|k| cell_xml(r.get(k).unwrap_or(&empty), n == 0, &merged[n][k], a)).collect();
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
        let ink = |color: u32, first: bool| cell_xml(&NewCell { color: Some(color), ..c("x") }, first, "", "a");
        assert!(ink(0xFF0000, false).contains("FF0000") && !ink(0xFF0000, false).contains("FFFFFF"));
        assert!(ink(0xFF0000, true).contains("FF0000") && ink(0xFF0000, true).contains("FFFFFF"), "over the dark first row");
        assert!([0, 0x222222, 0xFFFFFF, 0xFFFF00].iter().all(|k| !ink(*k, false).contains("solidFill")));
        assert!(e.insert_cells(0, &[]).is_err());
        assert!(e.insert_cells(0, &vec![vec![c("x")]; 101]).is_err());
    }
    fn row(v: &[&str]) -> Vec<NewCell> {
        v.iter().map(|s| NewCell { text: s.to_string(), ..Default::default() }).collect()
    }
    #[test]
    fn words_are_not_broken_if_there_is_room() {
        let v = vec![row(&["Code", "Amount", "A long description of what it is about", "Phone", "Quantity"]), row(&["X1", "1.250,50 €", "something else that is long too", "612345678", "5"])];
        let need = |v: &[Vec<NewCell>], k: usize, whole: bool| v.iter().enumerate().map(|(n, r)| unbroken(&r[k].text, n == 0, whole)).fold(0., f32::max) + MARGINS;
        let w = widths(&v, 5, 700., 700.);
        assert!((w.iter().sum::<f32>() - 700.).abs() < 0.1, "{w:?}");
        assert!((0..5).all(|k| w[k] > need(&v, k, true) - 0.1), "{w:?}");
        // As before if nothing is broken.
        let few = vec![row(&["ab", "abcdefghij"])];
        let w = widths(&few, 2, 700., 900.);
        assert!((w[0] / w[1] - 7. / 12.).abs() < 0.001, "{w:?}");
        // With no room for all, only the longest words are broken, and all of it is in its place.
        let mut long = v.clone();
        long[1][2].text = "ES9121000418450200051332".into();
        let w = widths(&long, 5, 470., 470.);
        assert!((w.iter().sum::<f32>() - 470.).abs() < 0.1 && [0, 1, 3, 4].iter().all(|k| w[*k] > need(&long, *k, false) - 0.1), "{w:?}");
        let none = widths(&long, 5, 10., 10.);
        assert!(none.iter().all(|w| *w >= 0.) && (none.iter().sum::<f32>() - 10.).abs() < 0.1, "{none:?}");
        // Many columns in an upright page: the account number and the longest figure give the room, and the others
        // are whole.
        let many = vec![
            row(&["Ene", "Feb", "Mar", "Total", "Code", "Date", "IBAN", "Phone"]),
            row(&["1.250,50 €", "980.123,25 €", "1.234.567", "1234567890123456789", "00123", "05/01/2026", "ES9121000418450200051332", "612345678"]),
        ];
        let w = widths(&many, 8, 673., 774.);
        assert!((w.iter().sum::<f32>() - 774.).abs() < 0.1, "{w:?}");
        assert!([0, 1, 2, 4, 5, 7].iter().all(|k| w[*k] > need(&many, *k, false) - 0.1), "{w:?}");
        assert!([3, 6].iter().all(|k| (need(&many, *k, false) - MARGINS) / (w[*k] - MARGINS) < 2.8), "{w:?}");
        // A date is not broken to give more to those that are broken anyway.
        let few = vec![row(&["Date", "IBAN", "Number"]), row(&["05/01/2026", "ES9121000418450200051332", "12345678901234567890"])];
        let date = need(&few, 0, false);
        let w = widths(&few, 3, date * 2.9, date * 2.9);
        assert!(w[0] > date - 0.1 && w[1] > w[2] && (w.iter().sum::<f32>() - date * 2.9).abs() < 0.1, "{w:?} {date}");
        // Columns that are alike are not told apart.
        let months = vec![(0..13).map(|k| if k == 0 { "Concept" } else { "February" }).collect::<Vec<_>>(), (0..13).map(|k| ["Rent", "1.120,35 €", "980,00 €", "12.045,10 €"][if k == 0 { 0 } else { k % 3 + 1 }]).collect()];
        let months: Vec<_> = months.iter().map(|r| row(r)).collect();
        let w = widths(&months, 13, 768., 883.);
        assert!((w.iter().sum::<f32>() - 883.).abs() < 0.1 && w[1..].iter().all(|x| (x - w[1]).abs() < 12.), "{w:?}");
        // An account beside many that are nearly as long as each other is in two lines, and not in six.
        let eight = vec![row(&["Código", "Cliente", "IBAN", "Fecha", "Vence", "Importe", "IVA", "Total"]), row(&["F-2026-001", "Talleres Martínez e Hijos", "ES91 2100 0418 4502 0005 1332", "05/01/2026", "12 de marzo de 2026", "1.234,50 €", "259,25 €", "1.493,75 €"])];
        let w = widths(&eight, 8, 768., 883.);
        assert!(w[2] - MARGINS > unbroken("ES9121000418450", false, false) && (w.iter().sum::<f32>() - 883.).abs() < 0.1, "{w:?}");
        // Nor in a place that is given, though the dates and the figures would be whole there.
        let w = widths(&eight, 8, 828., 828.);
        assert!(line(&eight[1][2].text) / (w[2] - MARGINS) < 2.9 && (w.iter().sum::<f32>() - 828.).abs() < 0.1, "{w:?}");
        // In no more room than it needs, nor out of a place that is given.
        let w = widths(&many, 8, 673., 5000.);
        assert!((0..8).all(|k| (w[k] - need(&many, k, false)).abs() < 0.1), "{w:?}");
        let mut e = Editor::blank();
        for (given, wide) in [(Some(600.), 600.), (None, 960. * 0.92)] {
            let id = e.insert_cells_in(0, &many, given).unwrap();
            let c = e.draw(0, &mut render::Fonts::default()).unwrap().1.iter().find(|f| f.id == id).unwrap().bbox;
            assert!((c[2] - wide).abs() < 1. && (c[0] + c[2] / 2. - 480.).abs() < 1., "{c:?}");
        }
        // As it is drawn.
        let mut e = Editor::blank();
        let id = e.insert_cells(0, &v).unwrap();
        let (_, shapes) = e.draw(0, &mut render::Fonts::default()).unwrap();
        let t = shapes.iter().find(|f| f.id == id).unwrap();
        assert!([0, 1, 3, 4, 5, 6, 8, 9].iter().all(|k| t.cells[*k].text.checkpoints.iter().map(|h| h.line).max() == Some(0)));
    }
    #[test]
    fn merged_cells_stay_merged() {
        let of = |v: &[(usize, usize, (usize, usize))], n: (usize, usize)| {
            let mut c = vec![row(&vec!["x"; n.1]); n.0];
            v.iter().for_each(|(r, k, s)| c[*r][*k].span = *s);
            c
        };
        let mut e = Editor::blank();
        let id = e.insert_cells(0, &of(&[(0, 0, (1, 3)), (0, 3, (2, 1)), (1, 0, (2, 2))], (3, 4))).unwrap();
        let (_, shapes) = e.draw(0, &mut render::Fonts::default()).unwrap();
        let t = shapes.iter().find(|f| f.id == id).unwrap();
        let seen: Vec<_> = t.cells.iter().map(|c| (c.row, c.col, (c.rows, c.cols))).collect();
        assert_eq!(seen, [(0, 0, (1, 3)), (0, 3, (2, 1)), (1, 0, (2, 2)), (1, 2, (1, 1)), (2, 2, (1, 1)), (2, 3, (1, 1))]);
        testdir::package::check("merged cells", &e.bytes().unwrap());
        // Those that go out of the table or over others are made to fit.
        let huge = usize::MAX;
        for v in [vec![(0, 0, (huge, huge)), (1, 1, (huge, huge))], vec![(0, 1, (3, 1)), (1, 0, (huge, huge))], vec![(2, 3, (huge, huge))]] {
            let mut e = Editor::blank();
            let id = e.insert_cells(0, &of(&v, (3, 4))).unwrap();
            let (_, shapes) = e.draw(0, &mut render::Fonts::default()).unwrap();
            let area: usize = shapes.iter().find(|f| f.id == id).unwrap().cells.iter().map(|c| c.rows * c.cols).sum();
            assert_eq!(area, 12, "{v:?}");
            testdir::package::check("merged cells", &e.bytes().unwrap());
        }
    }
}
