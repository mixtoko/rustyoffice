//! Tables: each row says its cells before what they hold; those inside a cell, after it.
use super::*;

impl RtfWriter<'_> {
    pub(super) fn table(&mut self, t: &Table) {
        if self.depth >= 15 {
            // Deeper ones go as their text.
            return t.rows.iter().flat_map(|r| &r.cells).for_each(|c| self.blocks(&c.blocks, End::Par));
        }
        self.depth += 1;
        // The cell that starts each vertical merge says how the rest are.
        let mut top: HashMap<usize, &Cell> = HashMap::new();
        for r in &t.rows {
            let mut col = 0;
            let mut cells: Vec<(&Cell, &Cell, usize)> = vec![];
            for c in &r.cells {
                let span = c.span.max(1) as usize;
                let like = match c.vmerge {
                    VMerge::Continue => top.get(&col).copied().unwrap_or(c),
                    VMerge::Start => {
                        top.insert(col, c);
                        c
                    }
                    VMerge::No => c,
                };
                cells.push((c, like, span));
                col += span;
            }
            let def = self.row(t, r, &cells);
            if self.depth == 1 {
                self.o.push_str(&def);
                self.o.push('\n');
            }
            for (c, ..) in &cells {
                if c.vmerge == VMerge::Continue {
                    self.paragraph(&Paragraph::default(), End::Cell, false);
                } else {
                    self.blocks(&c.blocks, End::Cell);
                }
            }
            if cells.is_empty() {
                self.paragraph(&Paragraph::default(), End::Cell, false);
            }
            let mark = r.mark.as_deref().map(|m| self.told(m));
            if self.depth == 1 {
                match mark {
                    Some(m) => {
                        let _ = writeln!(self.o, "{{{m}\\row}}");
                    }
                    None => self.o.push_str("\\row\n"),
                }
            } else {
                let mark = mark.unwrap_or_default();
                let _ = write!(self.o, "\\pard\\plain\\intbl\\itap{}{{\\*\\nesttableprops{def}{mark}\\nestrow}}{{\\nonesttables\\par}}\n", self.depth);
            }
        }
        self.depth -= 1;
        if self.depth == 0 {
            self.o.push_str("\\pard\\plain\n");
        }
    }

    fn row(&mut self, t: &Table, r: &Row, cells: &[(&Cell, &Cell, usize)]) -> String {
        let mut o = String::from("\\trowd");
        let fill = cells.iter().find_map(|c| c.1.fill).unwrap_or([0., 0., 5.4, 5.4]);
        if let Some(f) = &t.float {
            // The same in all the rows, or each one would be another table.
            let margin = t.rows.iter().flat_map(|r| &r.cells).find_map(|c| c.fill).map_or(5.4, |m| m[2]);
            o += &f.rtf(margin.max(0.));
        }
        let left = tw(t.indent.unwrap_or(0.));
        if t.rtl {
            o.push_str("\\rtlrow");
        }
        o.push_str(match t.align {
            Some(Align::Center) => "\\trqc",
            Some(Align::Right) => "\\trqr",
            _ => "\\trql",
        });
        let _ = write!(o, "\\trgaph{}\\trleft{left}\\trautofit0", tw(fill[2]).max(0));
        // Said without need, LibreOffice takes the left one from the indent of the table.
        if (fill[2] - fill[3]).abs() > 0.03 {
            let _ = write!(o, "\\trpaddl{}\\trpaddr{}\\trpaddfl3\\trpaddfr3", tw(fill[2]).max(0), tw(fill[3]).max(0));
        }
        if r.header {
            o.push_str("\\trhdr");
        }
        if r.cant_split {
            o.push_str("\\trkeep");
        }
        if let Some((h, exact)) = r.height {
            let _ = write!(o, "\\trrh{}{}", if exact { "-" } else { "" }, tw(h));
        }
        let mut col = 0;
        // Added up before rounding, so that the edges of all the rows are the same ones.
        let mut x = 0f32;
        let mut before = left;
        for (c, like, span) in cells {
            let w: f32 = t.columns.iter().skip(col).take(*span).sum();
            col += span;
            x += if w > 0. { w } else { 36. * *span as f32 };
            match c.vmerge {
                VMerge::Start => o.push_str("\\clvmgf"),
                VMerge::Continue => o.push_str("\\clvmrg"),
                VMerge::No => {}
            }
            match like.valign {
                Some(CellVAlign::Center) => o.push_str("\\clvertalc"),
                Some(CellVAlign::Bottom) => o.push_str("\\clvertalb"),
                _ => o.push_str("\\clvertalt"),
            }
            match like.turn {
                1.. => o.push_str("\\cltxtbrl"),
                0 => {}
                _ => o.push_str("\\cltxbtlr"),
            }
            for (k, b) in like.borders.iter().enumerate() {
                if let Some(b) = b {
                    o.push_str(["\\clbrdrt", "\\clbrdrb", "\\clbrdrl", "\\clbrdrr"][k]);
                    match b {
                        Some(b) => self.border(&mut o, b),
                        None => o.push_str("\\brdrnone"),
                    }
                }
            }
            if let Some(b) = like.background.as_deref().or(t.background.as_deref()) {
                let k = self.color(b);
                if k > 0 {
                    let _ = write!(o, "\\clcbpat{k}");
                }
            }
            let own = like.fill.unwrap_or(fill);
            // Word has the left one and the top one the other way round, and everybody does the same.
            for (k, v, usual) in [("l", own[0], 0.), ("t", own[2], fill[2]), ("b", own[1], 0.), ("r", own[3], fill[3])] {
                if (v - usual).abs() > 0.02 {
                    let _ = write!(o, "\\clpad{k}{}\\clpadf{k}3", tw(v).max(0));
                }
            }
            let right = (left + tw(x)).max(before + 1);
            let _ = write!(o, "\\clftsWidth3\\clwWidth{}\\cellx{right}", right - before);
            before = right;
        }
        if cells.is_empty() {
            let _ = write!(o, "\\cellx{}", left + 1440);
        }
        o
    }
}
