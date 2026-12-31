//! Keys of a sheet that Excel and LibreOffice share and that depend on what is chosen: Alt+Down
//! opens the list of the cell, Ctrl++ and Ctrl+- insert and delete whole rows and columns, and F5
//! goes to the Name Box.
use super::dialog::{names, Act};
use super::*;
use ::spreadsheet::autoinput::ColumnIndex;
use ::spreadsheet::{MAX_COLS, MAX_ROWS};
use ::spreadsheet::Range;

impl App {
    /// Returns whether the key was one of them.
    pub(super) fn cell_list_key(&mut self, k: Key, m: Mods) -> bool {
        if self.is_editing() || self.focus.is_some() || self.menu.is_some() {
            return false;
        }
        match k {
            Key::Down if m.alt && !m.ctrl && !m.shift => self.open_cell_list(),
            // With the file changed by another program it reads it again, as in the other views.
            Key::F5 if m == Mods::default() && !self.stale() => self.make_quietly(Action::Dialog(Act::Name(names::Cmd::Rect))),
            Key::Char('+' | '=' | '-') if m.ctrl && !m.alt && !m.shift => {
                // With anything else chosen they zoom.
                let v = self.ranges();
                let all = |f: &dyn Fn(&Range) -> bool| !v.is_empty() && v.iter().all(f);
                let (rows, columns) = (all(&|r| r.c0 == 0 && r.c1 == MAX_COLS - 1), all(&|r| r.f0 == 0 && r.f1 == MAX_ROWS - 1));
                if rows == columns {
                    return false;
                }
                let d = if k == Key::Char('-') { -1 } else { 1 };
                self.make_quietly(if rows { Action::Rows(d) } else { Action::Columns(d) });
            }
            _ => return false,
        }
        true
    }
    fn stale(&self) -> bool {
        self.tabs.get(self.current).is_some_and(|p| stamp(&p.path).is_some_and(|s| Some(s) != p.stamp))
    }
    fn make_quietly(&mut self, a: Action) {
        self.make(a);
    }
    /// The list of its validation, the filter of its title or, if there is none, what the
    /// column already has.
    pub(super) fn open_cell_list(&mut self) {
        let Some(v) = self.sheet_view() else { return };
        let (Some(h), Some((_, (f, c)))) = (v.sheet(), v.selection()) else { return };
        if h.validation(f, c).is_some_and(|x| x.class == ::spreadsheet::validation::Class::List && x.dropdown) {
            return self.drop_down_list();
        }
        if super::calc_tables::total_in(&h, f, c).is_some() && h.validation(f, c).is_none() {
            return self.open_total_list();
        }
        let b = v.seen(v.bbox(h.merged_at(f, c).unwrap_or(Range::single(f, c))));
        let inside = |q: &[f32; 4]| {
            let (x, y) = (q[0] + q[2] / 2., q[1] + q[3] / 2.);
            x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3]
        };
        if let Some(col) = v.buttons.iter().find(|x| inside(&x.0)).map(|x| x.1) {
            self.make(Action::FilterMenu(col));
            return;
        }
        let texts = ColumnIndex::choices(&v.workbook, v.idx, c, f);
        let o: Vec<bar::Choice> = texts.texts().take(500).enumerate().map(|(k, s)| op(s, "", Action::Dialog(Act::Value(k as u16)))).collect();
        if !o.is_empty() {
            self.open_menu(b[0], b[1] + b[3] + 1., o);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false };
    const ALT: Mods = Mods { ctrl: false, shift: false, alt: true };

    fn sheet(rows: &[&str]) -> Bench {
        let mut b = Bench::new();
        b.action(Action::New);
        let cells = rows.iter().enumerate().map(|(i, t)| (i as u32, 0, t.to_string())).collect();
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, cells));
        b.paint();
        b
    }
    fn seen(b: &mut Bench, f: u32) -> String {
        let v = b.app.sheet_view().unwrap();
        v.workbook.visible(&v.sheet().unwrap(), f, 0)
    }

    #[test]
    fn alt_down_offers_what_the_column_has() {
        let mut b = sheet(&["Madrid", "Ávila", "Madrid"]);
        b.app.sheet_view().unwrap().go_to_cell(3, 0);
        b.app.key(Key::Down, ALT, None);
        assert!(b.app.menu.is_some());
        b.action(Action::Dialog(Act::Value(0)));
        assert_eq!(seen(&mut b, 3), "Madrid");
        // Of a title with a filter, its panel.
        b.action(Action::Filter);
        b.paint();
        b.app.sheet_view().unwrap().go_to_cell(0, 0);
        b.app.key(Key::Down, ALT, None);
        assert!(b.app.filter.is_some());
    }
    /// Its title is not one more value, if it is seen that it is one.
    #[test]
    fn alt_down_does_not_offer_the_title() {
        let mut b = Bench::new();
        b.action(Action::New);
        let cells = [(0, 0, "City"), (0, 1, "Sales"), (1, 0, "Madrid"), (1, 1, "4"), (2, 0, "Avila"), (2, 1, "7")];
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, cells.iter().map(|x| (x.0, x.1, x.2.to_string())).collect()));
        b.paint();
        b.app.sheet_view().unwrap().go_to_cell(3, 0);
        b.app.key(Key::Down, ALT, None);
        assert!(matches!(&b.app.menu.as_ref().unwrap().what, bar::List::Options(v) if v.len() == 2));
        b.action(Action::Dialog(Act::Value(1)));
        assert_eq!(seen(&mut b, 3), "Madrid");
    }
    #[test]
    fn a_list_too_long_for_its_menu_says_it() {
        for (n, said) in [(500, false), (501, true)] {
            let names: Vec<String> = (0..n).map(|k| format!("v{k}")).collect();
            let mut b = sheet(&names.iter().map(String::as_str).collect::<Vec<_>>());
            let x = ::spreadsheet::validation::Validation { ranges: vec![Range::single(0, 2)], class: ::spreadsheet::validation::Class::List, f1: "$A$1:$A$900".into(), dropdown: true, ..Default::default() };
            b.app.edit(|e, v| e.validate(&mut v.workbook, 0, Range::single(0, 2), Some(x)));
            b.paint();
            b.app.sheet_view().unwrap().go_to_cell(0, 2);
            b.app.key(Key::Down, ALT, None);
            assert!(b.app.menu.is_some());
            assert_eq!(b.app.tabs[0].note.as_ref().is_some_and(|t| t.contains("501")), said);
        }
    }
    #[test]
    fn plus_and_minus_on_whole_rows() {
        let mut b = sheet(&["a", "b", "c"]);
        let zoom = b.app.sheet_view().unwrap().zoom();
        b.app.sheet_view().unwrap().choose(Range { f0: 0, f1: 1, c0: 0, c1: MAX_COLS - 1 });
        b.app.key(Key::Char('-'), CTRL, None);
        assert_eq!(seen(&mut b, 0), "c");
        b.app.key(Key::Char('+'), CTRL, None);
        assert_eq!((seen(&mut b, 0), b.app.sheet_view().unwrap().zoom()), (String::new(), zoom));
        // With some cells, as always.
        b.app.sheet_view().unwrap().choose(Range::single(0, 0));
        b.app.key(Key::Char('+'), CTRL, None);
        assert!(b.app.sheet_view().unwrap().zoom() > zoom);
    }
    #[test]
    fn f5_goes_to_the_name_box() {
        let mut b = sheet(&["a"]);
        b.app.key(Key::F5, Mods::default(), None);
        assert_eq!(b.app.focus, Some(FieldId::Rect));
    }
}
