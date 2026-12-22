//! Data form: a list seen and typed one record at a time.
use super::*;
use ::spreadsheet::{Range, Sheet, Workbook};

/// Fields seen at once; with more columns, there are pages.
const PAGE: usize = 12;
const NEW: u8 = 40;
const DELETE: u8 = 41;
const RESTORE: u8 = 42;
const BACK: u8 = 43;
const NEXT: u8 = 44;
const FEWER: u8 = 45;
const MORE: u8 = 46;

pub(super) struct DataForm {
    sheet: usize,
    list: Range,
    titles: Vec<String>,
    /// The one seen; `None`, one that is being typed.
    row: Option<u32>,
    /// What its cells hold, and whether that is a formula, which is not typed here.
    held: Vec<(String, bool)>,
    typed: Vec<String>,
    page: usize,
}

impl DataForm {
    /// With the titles in the first row of `list`, on the record of `row`.
    pub fn new(l: &Workbook, h: &Sheet, sheet: usize, list: Range, row: u32) -> DataForm {
        let titles = (list.c0..=list.c1).map(|c| {
            let t = l.visible(h, list.f0, c);
            if t.trim().is_empty() { trf!("Columna {}", ::spreadsheet::letters(c)) } else { t }
        });
        let mut d = DataForm { sheet, list, titles: titles.collect(), row: None, held: vec![], typed: vec![], page: 0 };
        d.look(l, (list.f1 > list.f0).then(|| row.clamp(list.f0 + 1, list.f1)));
        d
    }
    /// Texts of the fields of the page.
    pub fn fields(&self) -> Vec<(u8, String)> {
        self.typed.iter().skip(self.page * PAGE).take(PAGE).enumerate().map(|(i, t)| (i as u8 + 1, t.clone())).collect()
    }
    /// The first field that can be typed in.
    pub fn first(&self) -> u8 {
        self.held.iter().skip(self.page * PAGE).take(PAGE).position(|x| !x.1).map_or(NEXT, |i| i as u8 + 1)
    }
    fn look(&mut self, l: &Workbook, row: Option<u32>) {
        self.row = row;
        let Some(h) = l.sheets.get(self.sheet) else { return };
        // A new one gets its formulas from the last.
        let from = row.or((self.list.f1 > self.list.f0).then_some(self.list.f1));
        self.held = (self.list.c0..=self.list.c1)
            .map(|c| {
                let formula = from.and_then(|f| h.cell(f, c)).is_some_and(|x| x.formula);
                let t = match row {
                    Some(f) if formula => l.visible(h, f, c),
                    Some(f) => l.edit_text(h, f, c),
                    None => String::new(),
                };
                (t, formula)
            })
            .collect();
        self.typed = self.held.iter().map(|x| x.0.clone()).collect();
    }
    fn take(&mut self, d: &Dialog) {
        for (i, t) in self.typed.iter_mut().skip(self.page * PAGE).take(PAGE).enumerate() {
            *t = d.text(i as u8 + 1).to_string();
        }
    }
    fn put(&self, d: &mut Dialog) {
        for i in 1..=PAGE as u8 {
            d.fields.remove(&i);
        }
        for (i, t) in self.fields() {
            d.set(i, &t);
        }
        d.focus = self.first();
        if let Some(c) = d.fields.get_mut(&d.focus) {
            c.all();
        }
    }
    fn changed(&self) -> bool {
        self.typed.iter().zip(&self.held).any(|(t, h)| !h.1 && *t != h.0)
    }
    /// Writes what was typed. Returns whether it was a new record.
    fn write(&mut self, app: &mut App) -> Result<bool, String> {
        if !self.changed() {
            return Ok(false);
        }
        let (sheet, list) = (self.sheet, self.list);
        match self.row {
            Some(f) => {
                let v: Vec<_> = self.typed.iter().zip(&self.held).zip(list.c0..).filter(|((t, h), _)| !h.1 && **t != h.0).map(|((t, _), c)| (f, c, t.clone())).collect();
                app.edit(|e, w| e.write(&mut w.workbook, sheet, v)).ok_or_else(|| conditional::note(app))?;
                Ok(false)
            }
            None => {
                let v: Vec<Option<String>> = self.typed.iter().zip(&self.held).map(|(t, h)| (!h.1).then(|| t.clone())).collect();
                self.list = app.edit(|e, w| e.add_record(&mut w.workbook, sheet, list, &v)).ok_or_else(|| conditional::note(app))?;
                Ok(true)
            }
        }
    }
    fn go(&mut self, app: &mut App, d: &mut Dialog, row: Option<u32>) {
        if let Some(v) = app.sheet_view() {
            self.look(&v.workbook, row);
            v.go_to_cell(row.unwrap_or(self.list.f1), self.list.c0);
        }
        self.put(d);
    }
    /// The one after the one seen; after the last, a new one.
    fn next(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.take(d);
        self.write(app)?;
        let row = self.row.map(|f| f + 1).filter(|f| *f <= self.list.f1);
        self.go(app, d, row);
        Ok(())
    }
    fn act(&mut self, app: &mut App, d: &mut Dialog, id: u8) -> Result<(), String> {
        self.take(d);
        match id {
            NEW => {
                self.write(app)?;
                self.go(app, d, None);
            }
            DELETE => {
                let Some(f) = self.row else { return Ok(()) };
                let (sheet, list) = (self.sheet, self.list);
                self.list = app.edit(|e, w| e.remove_record(&mut w.workbook, sheet, list, f)).ok_or_else(|| conditional::note(app))?;
                let row = (self.list.f1 > self.list.f0).then(|| f.min(self.list.f1));
                self.go(app, d, row);
            }
            RESTORE => {
                self.typed = self.held.iter().map(|x| x.0.clone()).collect();
                self.put(d);
            }
            BACK => {
                let new = self.write(app)?;
                let last = (self.list.f1 > self.list.f0).then_some(self.list.f1);
                let row = match self.row {
                    Some(f) => Some((f - 1).max(self.list.f0 + 1)),
                    // The one just added is the last.
                    None if new => last.map(|f| (f - 1).max(self.list.f0 + 1)),
                    None => last,
                };
                self.go(app, d, row);
            }
            NEXT => self.next(app, d)?,
            FEWER | MORE => {
                let last = self.titles.len().saturating_sub(1) / PAGE;
                self.page = if id == MORE { (self.page + 1).min(last) } else { self.page.saturating_sub(1) };
                self.put(d);
            }
            _ => {}
        }
        Ok(())
    }
}

impl Content for DataForm {
    fn title(&self) -> String {
        "Formulario de datos".into()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Siguiente")
    }
    fn cancel_button(&self) -> &'static str {
        "Cerrar"
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let from = self.page * PAGE;
        let mut left: Vec<Vec<Control>> = self
            .titles
            .iter()
            .zip(&self.held)
            .skip(from)
            .take(PAGE)
            .enumerate()
            .map(|(i, (t, h))| {
                let short: String = if t.chars().count() > 20 { t.chars().take(19).chain(['…']).collect() } else { t.clone() };
                let label = Control::Column(150., vec![vec![Control::Label(short)]]);
                vec![label, if h.1 { Control::Label(h.0.chars().take(30).collect()) } else { Control::TextField { id: i as u8 + 1, width: 210. } }]
            })
            .collect();
        if self.titles.len() > PAGE {
            let last = (from + PAGE).min(self.titles.len());
            left.push(vec![Control::Button { id: FEWER, text: "‹".into() }, Control::Button { id: MORE, text: "›".into() }, Control::Label(trf!("Campos {} a {} de {}", from + 1, last, self.titles.len()))]);
        }
        let total = self.list.f1 - self.list.f0;
        let where_ = match self.row {
            Some(f) => trf!("Registro {} de {}", f - self.list.f0, total),
            None => "Registro nuevo".into(),
        };
        let button = |id: u8, s: &str| vec![Control::Button { id, text: s.into() }];
        let right = vec![vec![Control::Label(where_)], button(NEW, "Nuevo"), button(DELETE, "Eliminar"), button(RESTORE, "Restaurar"), button(BACK, "Anterior")];
        vec![vec![Control::Column(380., left), Control::Column(150., right)]]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        if let Act::Button(id) = a {
            d.note = self.act(app, d, id).err();
        }
    }
    /// Enter: what was typed is kept, and on to the next one.
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.next(app, d)?;
        let l = Box::new(DataForm { sheet: self.sheet, list: self.list, titles: self.titles.clone(), row: self.row, held: self.held.clone(), typed: self.typed.clone(), page: self.page });
        let (fields, first) = (l.fields(), l.first());
        d.over(l, fields, first);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn a_list_record_by_record() {
        let mut b = Bench::new();
        b.action(Action::New);
        let t = |s: &str| s.to_string();
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, t("Nombre")), (0, 1, t("Edad")), (0, 2, t("Doble")), (1, 0, t("Ana")), (1, 1, t("30")), (1, 2, t("=B2*2")), (2, 0, t("Luis")), (2, 1, t("40")), (2, 2, t("=B3*2"))]));
        b.app.sheet_view().unwrap().go_to_cell(1, 0);
        b.app.dialog_action(Act::Open(Open::DataForm));
        b.paint();
        let field = |b: &Bench, i: u8| b.app.dialog.as_ref().unwrap().text(i).to_string();
        let shown = |b: &mut Bench, f: u32, c: u32| b.app.sheet_view().map(|v| v.workbook.visible(&v.workbook.sheets[0], f, c)).unwrap();
        assert_eq!((field(&b, 1), field(&b, 2)), (t("Ana"), t("30")));
        // Typed and Enter: written, and the next one.
        for c in "Eva".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.key(Key::Enter, false);
        assert_eq!((shown(&mut b, 1, 0), field(&b, 1)), (t("Eva"), t("Luis")));
        b.app.dialog.as_mut().unwrap().set(2, "41");
        b.app.dialog_action(Act::Button(RESTORE));
        assert_eq!(field(&b, 2), "40");
        // After the last, a new one, with the formula of the others.
        b.key(Key::Enter, false);
        assert_eq!(field(&b, 1), "");
        let d = b.app.dialog.as_mut().unwrap();
        d.set(1, "Pau");
        d.set(2, "7");
        b.app.dialog_action(Act::Button(NEW));
        assert_eq!((shown(&mut b, 3, 0), shown(&mut b, 3, 2)), (t("Pau"), t("14")));
        b.app.dialog_action(Act::Button(BACK));
        assert_eq!(field(&b, 1), "Pau");
        b.app.dialog_action(Act::Button(BACK));
        assert_eq!(field(&b, 1), "Luis");
        b.app.dialog_action(Act::Button(DELETE));
        assert_eq!((field(&b, 1), shown(&mut b, 2, 0), shown(&mut b, 3, 0)), (t("Pau"), t("Pau"), t("")));
        b.key(Key::Esc, false);
        assert!(b.app.dialog.is_none());
    }
}
