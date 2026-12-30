//! The margins of the cells, and the date of today in the form chosen.
use super::dialog::{length, Dialog, Listing, Target, Value};
use super::*;
use document::edit::MAX_CELL_MARGIN;
use document::fields::{date_pictures, now_as};

impl App {
    pub(super) fn cell_margins_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let now = self.vw_layout().and_then(|v| {
            let s = v.current_selection()?;
            Some((s, v.with_editor(|e| e.cell_text(s.1.p)).flatten()?))
        });
        let Some((s, now)) = now else { return self.notify(crate::lang::tr("Pon el cursor en una celda de una tabla")) };
        let [top, right, bottom, left] = now.margin;
        let fields = vec![
            ("Arriba (cm)", length(top)),
            ("Abajo (cm)", length(bottom)),
            ("Izquierda (cm)", length(left)),
            ("Derecha (cm)", length(right)),
            ("En toda la tabla", Value::Check(s.0 == s.1)),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Márgenes de las celdas", Target::CellMargins, fields, tab));
    }
    pub(super) fn accept_cell_margins(&mut self, d: &Dialog) -> Result<(), String> {
        // The cells chosen, or the others of the table, may have others: only what is typed goes to them.
        let spread = !d.is_same(4);
        let m = |i: usize| if d.is_same(i) && !spread { Ok(None) } else { d.length(i, 0. ..=MAX_CELL_MARGIN).map(Some) };
        let margin = [m(0)?, m(3)?, m(1)?, m(2)?];
        let whole = d.is_checked(4);
        self.edit_word(|e, s| e.change_cell_margins(s, margin, whole));
        Ok(())
    }

    pub(super) fn date_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(s) = self.vw_layout().and_then(|v| v.current_selection()) else { return self.notify("Pon el cursor en el texto del documento") };
        // In the language of the text, which may not be the one of the interface.
        let own = self.vw_layout().and_then(|v| v.with_editor(|e| e.language_at(s.1))).flatten();
        let lang = own.unwrap_or_else(|| ::spellcheck::hyphen::default_language().to_string());
        let pictures = date_pictures(&lang);
        let lines = pictures.iter().zip(0..).map(|(p, i)| (i, now_as(p, &lang))).collect();
        let fields = vec![("Buscar", Value::List(Listing::new(lines))), ("Que se actualice sola", Value::Check(false))];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Fecha", Target::Date(lang, pictures), fields, tab));
    }
    pub(super) fn accept_date(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::Date(lang, pictures) = &d.para else { return Ok(()) };
        let Some(p) = d.listed(0).and_then(|i| pictures.get(i as usize)) else { return Err(crate::lang::tr("Elige un elemento de la lista").into()) };
        let updated = d.is_checked(1);
        self.edit_word(|e, s| e.insert_date(s, p, lang, updated));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tools_tests::{accept, bench, set, texts, vw};
    use super::*;

    #[test]
    fn a_fixed_date_and_one_that_is_updated() {
        let mut b = bench("Madrid, ");
        b.app.writer_layout_cmd(Am::Date);
        b.paint();
        let (lang, long) = match &b.app.writer_layout.dialog.as_ref().unwrap().para {
            Target::Date(l, p) => (l.clone(), p[2].clone()),
            _ => panic!(),
        };
        for updated in [false, true] {
            if updated {
                b.app.writer_layout_cmd(Am::Date);
                b.app.writer_layout_cmd(Am::Change(1, 1));
            }
            b.app.writer_layout_cmd(Am::Row(0, 2));
            accept(&mut b);
        }
        let today = now_as(&long, &lang);
        let e = vw(&mut b).editor().unwrap();
        let p = e.paragraph(e.start().p).unwrap();
        let live = p.chunks.iter().filter(|c| matches!(c.content, document::RunContent::Field(_))).count();
        assert_eq!(live, 1, "{:?}", p.chunks);
        assert!(p.text().starts_with(&format!("Madrid, {today}")), "{}", p.text());
        b.app.make(Action::Undo);
        assert_eq!(texts(&mut b), [format!("Madrid, {today}")]);
        b.app.make(Action::Undo);
        assert_eq!(texts(&mut b), ["Madrid, "]);
    }

    #[test]
    fn margins_and_turned_text_from_the_menu() {
        let mut b = bench("");
        b.app.writer_layout_cmd(Am::CellMargins);
        assert!(b.app.writer_layout.dialog.is_none(), "outside a table");
        b.app.make(Action::Table(2, 2));
        b.app.writer_layout_cmd(Am::CellMargins);
        b.paint();
        set(&mut b, 0, "0,5");
        set(&mut b, 2, "x");
        b.app.writer_layout_cmd(Am::Accept);
        assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
        set(&mut b, 2, "1");
        accept(&mut b);
        b.app.writer_layout_cmd(Am::Cells(5, 0));
        let v = vw(&mut b);
        let at = v.current_selection().unwrap().1.p;
        let c = v.editor().unwrap().cell_text(at).unwrap();
        assert!((c.margin[0] - 0.5 * CM).abs() < 0.05 && (c.margin[3] - CM).abs() < 0.05 && c.margin[2] == 0., "{c:?}");
        assert_eq!(c.turn, -1);
        b.app.writer_layout_cmd(Am::CellsMenu);
        let marked = |b: &super::super::super::tests::Bench| match &b.app.menu.as_ref().unwrap().what {
            bar::List::Options(v) => v.iter().filter(|o| o.text.starts_with('✓')).map(|o| o.order.clone()).collect::<Vec<_>>(),
            _ => vec![],
        };
        assert_eq!(marked(&b), [Some(Action::WriterLayout(Am::Cells(5, 0)))]);
    }
}
