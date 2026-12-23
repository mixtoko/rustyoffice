//! How far a sheet is painted: the empty cells with borders or a background are printed too, as an
//! empty form has them.
use super::*;

/// From here on, equal rows or columns past the last value are the background of the sheet, which has
/// no end: they are not printed, nor what comes after. LibreOffice stops at the same ones.
const ROWS_OF_BACKGROUND: u32 = 84;
const COLUMNS_OF_BACKGROUND: u32 = 30;

/// Fill and borders of a cell, if something is seen.
type Look = Option<(Option<Color>, u32)>;

#[derive(Clone, Default)]
struct Column {
    /// The run of equal cells that is being gone through: its look, first and last row.
    run: (Look, u32, u32),
    /// The last row painted before it.
    end: Option<u32>,
    /// The row after the last one with a cell.
    next: u32,
    finished: bool,
    /// Of all that is painted in it, to compare columns.
    print: u64,
    painted: bool,
}
impl Column {
    /// The run of cells is over.
    fn close(&mut self) {
        let (look, first, last) = self.run;
        if look.is_none() || self.finished {
            return;
        }
        if last - first + 1 >= ROWS_OF_BACKGROUND {
            self.finished = true;
        } else {
            self.end = Some(last);
        }
    }
    fn cell(&mut self, row: u32, look: Look, blank: bool) {
        if self.run.0.is_some() && look == self.run.0 && row == self.run.2 + 1 && blank {
            (self.run.2, self.next) = (row, row + 1);
            return;
        }
        if blank {
            self.close();
            // Many empty rows without anything are the end as well.
            self.finished |= row - self.next >= ROWS_OF_BACKGROUND;
            self.next = row + 1;
            self.run = (look, row, row);
        } else {
            // What counts starts after the last value.
            (self.end, self.finished, self.run, self.next) = (None, false, (None, row, row), row + 1);
        }
    }
}

impl Sheet {
    /// The last row and column with an empty cell that is painted; `last` is the last column with a value.
    /// With `borders`, only those cells that have some.
    pub fn painted_end(&self, styles: &Styles, last: Option<u32>, borders: bool) -> Option<(u32, u32)> {
        let mut columns: Vec<Column> = vec![];
        let mut known: Vec<Option<Look>> = vec![];
        let all = Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 };
        for (row, c) in self.in_range(all) {
            let k = c.style as usize;
            if known.len() <= k {
                known.resize(k + 1, None);
            }
            let look = *known[k].get_or_insert_with(|| {
                let e = styles.style(c.style);
                let b = styles.border(e);
                let lines = [&b.left, &b.right, &b.up, &b.bottom].iter().any(|s| s.is_some());
                (lines || !borders && e.fill.is_some()).then_some((e.fill, if lines { e.border } else { u32::MAX }))
            });
            let i = c.col as usize;
            if columns.len() <= i {
                columns.resize(i + 1, Column::default());
            }
            let x = &mut columns[i];
            x.cell(row, look, c.kind == Kind::Blank);
            if let Some((fill, border)) = look {
                x.painted = true;
                for v in [row as u64, fill.map_or(u64::MAX, |f| f as u64), border as u64] {
                    x.print = (x.print ^ v).wrapping_mul(0x100_0000_01b3).rotate_left(17);
                }
            }
        }
        columns.iter_mut().for_each(Column::close);
        let rows = columns.iter().filter_map(|c| c.end).max()?;
        let mut right = columns.iter().rposition(|c| c.end.is_some())? as u32;
        // Equal columns after the last value.
        let mut from = last.map_or(0, |c| c + 1);
        while from < right {
            let own = &columns[from as usize];
            let end = (from..=right).take_while(|k| columns[*k as usize].print == own.print && columns[*k as usize].painted == own.painted).last().unwrap_or(from);
            if end + 1 - from >= COLUMNS_OF_BACKGROUND {
                right = from.checked_sub(1)?;
                break;
            }
            from = end + 1;
        }
        Some((rows, right))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(rows: &str) -> (Workbook, Option<(u32, u32)>) {
        let mut q = crate::blank::template("A");
        let s = String::from_utf8(q.part("xl/styles.xml").unwrap().to_vec()).unwrap();
        let s = s.replace("<fills count=\"2\">", "<fills count=\"3\">").replace("</fills>", "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF204060\"/></patternFill></fill></fills>");
        let s = s.replace("<borders count=\"1\">", "<borders count=\"2\">").replace("</borders>", "<border><left style=\"thin\"/><right/><top/><bottom/><diagonal/></border></borders>");
        let s = s.replace("<cellXfs count=\"1\">", "<cellXfs count=\"3\">").replace("</cellXfs>", "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"0\" fillId=\"2\" borderId=\"0\" xfId=\"0\"/></cellXfs>");
        q.set("xl/styles.xml", s.into_bytes());
        q.set("xl/worksheets/sheet1.xml", crate::blank::blank_sheet().replace("<sheetData/>", &format!("<sheetData>{rows}</sheetData>")).into_bytes());
        let l = Workbook::from_package(&mut q, &mut |_| ()).unwrap();
        let end = l.sheets[0].painted_end(&l.styles, Some(0), false);
        (l, end)
    }
    fn rows(from: u32, to: u32, cells: &str) -> String {
        (from..=to).map(|r| format!("<row r=\"{r}\">{}</row>", cells.replace('#', &r.to_string()))).collect()
    }

    #[test]
    fn an_empty_form_is_painted_to_its_end() {
        let head = "<row r=\"1\"><c r=\"A1\"><v>1</v></c></row>";
        // Twenty empty rows with a grid.
        assert_eq!(sheet(&format!("{head}{}", rows(2, 21, "<c r=\"A#\" s=\"1\"/><c r=\"C#\" s=\"1\"/>"))).1, Some((20, 2)));
        // Without anything painted.
        assert_eq!(sheet(head).1, None);
        // A background without an end, and the frame inside it.
        let far = rows(2, 400, "<c r=\"A#\" s=\"2\"/><c r=\"B#\" s=\"2\"/>");
        assert_eq!(sheet(&format!("{head}{far}")).1, None);
        assert_eq!(sheet(&format!("{head}{}", rows(2, 9, "<c r=\"B#\" s=\"2\"/>"))).0.sheets[0].painted_end(&sheet(head).0.styles, Some(0), true), None);
        let framed = format!("{head}{}{}", rows(2, 9, "<c r=\"A#\" s=\"2\"/><c r=\"B#\" s=\"1\"/>"), rows(10, 400, "<c r=\"A#\" s=\"2\"/><c r=\"B#\" s=\"2\"/>"));
        assert_eq!(sheet(&framed).1, Some((8, 1)));
        // Forty equal columns are the background as well; four are not.
        let wide = |n: u8| (1..=n).map(|c| format!("<c r=\"{}#\" s=\"2\"/>", crate::letters(c as u32))).collect::<String>();
        assert_eq!(sheet(&format!("{head}{}", rows(2, 5, &wide(4)))).1, Some((4, 4)));
        assert_eq!(sheet(&format!("{head}{}", rows(2, 5, &wide(40)))).1.map(|e| e.1), Some(0));
    }
}
