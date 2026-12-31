//! The band over a sheet that comes from a CSV: how it has been read and, if something in it says
//! that it should be otherwise, that. From it the file is read again in another way.
use super::data::DataAction;
use super::file::Prompt;
use super::*;
use ::spreadsheet::csv_reading::{Doubt, Reading};

pub(super) struct Band {
    pub reading: Reading,
    pub path: PathBuf,
    /// The name of the sheet it was read into.
    pub sheet: String,
    /// The tab whose place this one takes when it is read, and whether it had changes that were
    /// already given up.
    pub again: Option<(u64, bool)>,
}
const HEIGHT: f32 = 28.;
const CHANGE: Action = Action::Data(DataAction::CsvChange);
const SUGGESTED: Action = Action::Data(DataAction::CsvAsSuggested);
const SHEETS: Action = Action::Data(DataAction::CsvFit(true));
const KEEP: Action = Action::Data(DataAction::CsvFit(false));
const CLOSE: Action = Action::Data(DataAction::CsvBandClosed);

/// The order of the dates, as somebody would say it.
fn order_name(k: u8) -> &'static str {
    use crate::lang::tr;
    match k {
        0 => tr("día/mes/año"),
        1 => tr("mes/día/año"),
        _ => tr("año/mes/día"),
    }
}
/// What is between the columns, in the middle of a sentence.
fn between(sep: u8) -> String {
    use crate::lang::tr;
    let s = match sep {
        b';' => tr("punto y coma"),
        b',' => tr("coma"),
        b'\t' => tr("tabulador"),
        b' ' => tr("espacio"),
        _ => return format!("«{}»", sep as char),
    };
    s.into()
}
impl Band {
    /// What it says, and whether there is a doubt.
    fn text(&self) -> (String, bool) {
        let r = &self.reading;
        if let Some(d) = r.doubt {
            return (match d {
                Doubt::Dates(k) => trf!("Hay fechas escritas como {} que no se han reconocido", order_name(k)),
                Doubt::OneColumn => crate::lang::tr("Todo ha quedado en una sola columna").into(),
                Doubt::Letters => crate::lang::tr("Puede haber letras con acento mal leídas").into(),
            }, true);
        }
        let mut v = vec![match (&r.options.cuts, r.options.sep) {
            (Some(_), _) => crate::lang::tr("Columnas de ancho fijo").into(),
            (_, sep) => trf!("Columnas separadas por {}", between(sep)),
        }];
        v.extend(r.order.map(|k| trf!("Fechas leídas como {}", order_name(k))));
        (v.join(" · "), false)
    }
    /// What puts the doubt right with a click, if it is known.
    fn remedy(&self) -> Option<String> {
        let r = &self.reading;
        match r.doubt? {
            Doubt::Dates(_) => Some(crate::lang::tr("Reconocerlas").into()),
            Doubt::OneColumn if r.suggested.cuts.is_some() => Some(crate::lang::tr("Separar por los espacios").into()),
            Doubt::OneColumn => Some(trf!("Separar por {}", between(r.suggested.sep))),
            // Some would be put right and others wrong.
            Doubt::Letters => None,
        }
    }
}
/// A CSV has finished being read: the band is of the sheet it is in.
pub(super) fn name_sheet(t: &mut Tab) {
    if let (Some(b), View::Sheet(v)) = (&mut t.csv, &t.view) {
        b.sheet = v.workbook.sheets.first().map(|s| s.name.to_string()).unwrap_or_default();
    }
}
impl App {
    fn csv_band(&self) -> Option<&Band> {
        let t = self.tabs.get(self.current).filter(|t| matches!(t.view, View::Sheet(_)) && !t.is_loading)?;
        // Saved as something else, it no longer comes from there.
        let b = t.csv.as_deref().filter(|b| t.path.as_os_str().is_empty() || t.path == b.path)?;
        // The sheets added beside it do not come from the file.
        let View::Sheet(v) = &t.view else { return None };
        (v.workbook.sheets.len() < 2 || b.sheet.is_empty() || v.sheet()?.name == b.sheet).then_some(b)
    }
    pub(super) fn csv_band_height(&self) -> f32 {
        if self.csv_band().is_some() && !self.is_full() { HEIGHT } else { 0. }
    }
    pub(super) fn paint_csv_band(&mut self, o: &mut Vec<Command>, y: f32, aw: f32, t: &Theme) {
        if self.csv_band_height() == 0. {
            return;
        }
        let Some((mut text, mut doubt)) = self.csv_band().map(Band::text) else { return };
        // It does not fit in the sheet, and it may be for its rows.
        let cut = self.sheet_view().and_then(|v| v.workbook.sheets.first().map(|h| (h.truncated, h.used.0 >= ::spreadsheet::MAX_ROWS)));
        let tr = |s: &str| crate::lang::tr(s).to_string();
        // Who sees it well has nothing to press: the button says when it is for.
        let mut buttons = match self.csv_band().and_then(Band::remedy) {
            Some(s) => vec![(s, SUGGESTED), (tr("Otras opciones…"), CHANGE)],
            None => vec![(tr("¿No se ve bien? Cambiar…"), CHANGE)],
        };
        if let Some((true, rows)) = cut {
            (text, doubt) = (crate::lang::tr("El archivo no cabe entero en una hoja: aquí solo se ve una parte").into(), true);
            buttons = [("Seguir en otras hojas", SHEETS), ("Quedarse con lo que cabe", KEEP), ("Otras opciones…", CHANGE)].into_iter().filter(|x| rows || x.1 != SHEETS).map(|(s, a)| (tr(s), a)).collect();
        }
        o.push(Command::Rect { x: 0., y, w: aw, h: HEIGHT, color: if doubt { t.active_header } else { t.bar } });
        o.push(Command::Rect { x: 0., y: y + HEIGHT - 1., w: aw, h: 1., color: t.line });
        if doubt {
            o.push(Command::Rect { x: 0., y, w: 4., h: HEIGHT, color: t.accent });
        }
        let buttons: Vec<_> = buttons.into_iter().map(|(s, a)| (self.raw_width(&s, SIZE, false) + 20., s, a)).map(|(w, s, a)| (s, a, w)).collect();
        let w: f32 = buttons.iter().map(|b| b.2 + 6.).sum::<f32>() - 6.;
        let room = (aw - w - 60.).max(20.);
        let long = self.raw_width(&text, SIZE, false).min(room);
        self.raw_clipped(o, &text, 12., y + HEIGHT / 2., room, SIZE, if doubt { t.text } else { t.muted });
        let mut x = 12. + long + 8.;
        for (s, a, w) in buttons {
            let c = [x, y + 3., w, HEIGHT - 7.];
            if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            if doubt {
                o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.accent));
            }
            self.raw_label(o, &s, c[0] + 10., y + HEIGHT / 2., SIZE, t.accent, false);
            self.areas.push((c, a));
            x += w + 6.;
        }
        let q = [aw - 28., y + 4., 20., 20.];
        if inside(q, self.mouse.0, self.mouse.1) {
            o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.over });
        }
        Self::cross(o, q[0] + 10., q[1] + 10., 4., t.muted);
        access::named(q, "Cerrar");
        self.areas.push((q, CLOSE));
    }
    /// A CSV has been read, as it seemed to be.
    pub(super) fn csv_read(&mut self, id: u64, reading: Reading) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        // Read again because another program changed it: a closed band stays closed.
        if !t.reloading || t.csv.is_some() {
            t.csv = Some(Box::new(Band { reading, path: t.path.clone(), sheet: String::new(), again: None }));
        }
    }
    pub(super) fn close_csv_band(&mut self) {
        if let Some(t) = self.tabs.get_mut(self.current) {
            t.csv = None;
        }
    }
    pub(super) fn change_csv(&mut self) {
        let Some(t) = self.tabs.get(self.current).filter(|t| t.csv.is_some()) else { return };
        if t.is_modified() || t.is_open() {
            self.prompt = Some(Prompt {
                de: Some(t.id),
                text: trf!("¿Volver a leer «{}»?", t.title),
                detail: "Lo que has cambiado en la hoja se pierde.".into(),
                buttons: vec![("Volver a leer", Action::Data(DataAction::CsvReread)), ("Cancelar", Action::Cancelled)],
            });
            return;
        }
        self.reread_csv();
    }
    /// The file is read again as it seems that it is. What has been written meanwhile is not lost without asking.
    pub(super) fn csv_as_suggested(&mut self) {
        let Some((t, b)) = self.tabs.get(self.current).and_then(|t| Some((t, t.csv.as_ref()?))) else { return };
        if t.is_modified() || t.is_open() {
            return self.change_csv();
        }
        let (id, path, o) = (t.id, b.path.clone(), b.reading.suggested.clone());
        self.reread_csv_as(id, path, o);
    }
    /// The file could not be read again.
    pub(super) fn not_read_again(&mut self, new: u64, old: u64, e: String) {
        let place = |v: &[Tab], id| v.iter().position(|t| t.id == id);
        if let Some(i) = place(&self.tabs, new) {
            self.close(i);
        }
        if let Some(i) = place(&self.tabs, old) {
            self.choose(i);
        }
        self.notify(e);
    }
    /// The tab just read takes the place of the one that showed the file.
    pub(super) fn replace_tab(&mut self, new: u64, (old, given_up): (u64, bool)) {
        let place = |v: &[Tab], id| v.iter().position(|t| t.id == id);
        let Some(i) = place(&self.tabs, old) else { return };
        // Something was written there meanwhile: both stay.
        if self.tabs[i].is_modified() && !given_up {
            return;
        }
        let seen = self.current_tab();
        self.close(i);
        let Some(j) = place(&self.tabs, new) else { return };
        let t = self.tabs.remove(j);
        self.tabs.insert(i.min(self.tabs.len()), t);
        let seen = if seen == old { new } else { seen };
        self.choose(place(&self.tabs, seen).unwrap_or(0));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    /// Opens a file that stays: it is read more than once.
    fn open(b: &mut Bench, name: &str, data: &[u8]) -> PathBuf {
        let p = testdir::shared_file(name);
        std::fs::write(&p, data).unwrap();
        b.app.open(p.clone());
        b.wait();
        p
    }
    fn shown(b: &Bench, f: u32, c: u32) -> String {
        let Some(View::Sheet(v)) = b.app.view() else { panic!("no sheet") };
        v.workbook.visible(&v.workbook.sheets[0], f, c)
    }
    fn there(b: &Bench) -> bool {
        b.app.areas.iter().any(|a| a.1 == CHANGE)
    }

    #[test]
    fn it_says_how_it_was_read_and_reads_it_again() {
        let mut b = Bench::new();
        b.open("other.csv", b"1,2\n");
        let p = open(&mut b, "band-1.csv", b"n,day\n1,12/31/2026\n2,01/02/2026\n");
        // As soon as it is opened, only over its own sheet.
        b.action(Action::NewSheet);
        assert!(!there(&b));
        b.action(Action::Undo);
        assert!(there(&b) && !b.app.tabs[1].is_modified());
        b.open("last.csv", b"1,2\n");
        b.app.choose(1);
        b.paint();
        let (t, doubt) = b.app.csv_band().unwrap().text();
        assert_eq!((t.as_str(), doubt), ("Hay fechas escritas como mes/día/año que no se han reconocido", true));
        assert_eq!(b.app.csv_band().unwrap().remedy().as_deref(), Some("Reconocerlas"));
        b.action(CHANGE);
        assert!(b.app.prompt.is_none() && b.app.data.panel.is_some());
        b.key(Key::Enter, false);
        assert_eq!((b.app.tabs.len(), b.app.current), (3, 1));
        assert_eq!((shown(&b, 1, 1), shown(&b, 2, 1)), ("31/12/2026".into(), "02/01/2026".into()));
        // It is no longer the file: what was read otherwise is not written over it without asking.
        assert!(b.app.tabs[1].path.as_os_str().is_empty() && b.app.tabs[1].title.ends_with("band-1.csv"));
        assert!(!b.app.csv_band().unwrap().text().1);
        // Not in the sheets added beside it, but still in its own.
        b.action(Action::NewSheet);
        assert!(!there(&b));
        b.action(Action::Undo);
        assert!(there(&b));
        // And again, now with something written: it asks first.
        "mine".chars().for_each(|c| drop(b.key(Key::Char(c), false)));
        b.key(Key::Enter, false);
        b.action(CHANGE);
        assert!(b.app.data.panel.is_none());
        b.key(Key::Esc, false);
        assert_eq!(shown(&b, 0, 0), "mine");
        b.action(CHANGE);
        b.action(Action::Data(DataAction::CsvReread));
        b.action(Action::Data(DataAction::CsvSep(1)));
        b.key(Key::Enter, false);
        assert_eq!((b.app.tabs.len(), shown(&b, 1, 0)), (3, "1,12/31/2026".into()));
        // Without the file, what there is stays.
        std::fs::remove_file(p).unwrap();
        b.action(CHANGE);
        assert!(b.app.data.panel.is_none() && b.app.tabs[1].note.is_some());
        b.action(CLOSE);
        assert!(!there(&b));
    }
    /// What is said without a doubt, and what puts one right with a click.
    #[test]
    fn it_is_understood_and_put_right() {
        let mut b = Bench::new();
        for (data, says) in [("a;b\n1;01/12/2026\n", "Columnas separadas por punto y coma · Fechas leídas como día/mes/año"), ("a\tb\n1\t2\n", "Columnas separadas por tabulador"), ("a|b\n1|2\n", "Columnas separadas por «|»")] {
            b.open("says.csv", data.as_bytes());
            assert_eq!(b.app.csv_band().unwrap().text(), (says.into(), false));
            assert!(there(&b) && !b.app.areas.iter().any(|a| a.1 == SUGGESTED));
        }
        let p = open(&mut b, "band-4.csv", b"ana:1:x\nluis:2:y\neva:3:z\n");
        b.paint();
        assert_eq!(b.app.csv_band().unwrap().remedy().as_deref(), Some("Separar por «:»"));
        let n = b.app.tabs.len();
        b.action(SUGGESTED);
        b.wait();
        assert_eq!((b.app.tabs.len(), shown(&b, 1, 0), shown(&b, 1, 2)), (n, "luis".into(), "y".into()));
        assert!(!b.app.csv_band().unwrap().text().1 && b.app.tabs[n - 1].path.as_os_str().is_empty());
        std::fs::remove_file(p).unwrap();
        // With something written, it asks first.
        let p = open(&mut b, "band-5.csv", b"n,day\n1,12/31/2026\n");
        "mine".chars().for_each(|c| drop(b.key(Key::Char(c), false)));
        b.key(Key::Enter, false);
        b.action(SUGGESTED);
        assert!(b.app.prompt.is_some());
        b.key(Key::Esc, false);
        assert_eq!((shown(&b, 0, 0), shown(&b, 1, 1)), ("mine".into(), "12/31/2026".into()));
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn a_large_one_and_one_that_goes_wrong() {
        let mut b = Bench::new();
        let big = "a;b;c;d\n".repeat(200_000);
        let p = open(&mut b, "band-2.csv", big.as_bytes());
        b.action(CHANGE);
        b.key(Key::Enter, false);
        assert!(b.app.is_loading() && b.app.tabs.len() == 2);
        b.wait();
        assert_eq!((b.app.tabs.len(), shown(&b, 9, 3)), (1, "d".into()));
        // The file goes away between the dialog and its reading.
        b.action(CHANGE);
        std::fs::remove_file(p).unwrap();
        b.key(Key::Enter, false);
        b.wait();
        assert_eq!((b.app.tabs.len(), shown(&b, 9, 3)), (1, "d".into()));
        assert!(b.app.tabs[0].note.is_some());
    }
    /// More rows than a sheet has: all of them in two, or some, and the file is never lost.
    #[test]
    fn one_with_more_rows_than_a_sheet() {
        let mut b = Bench::new();
        let rows = ::spreadsheet::MAX_ROWS as usize;
        let all = "7\n".repeat(rows) + "8\n9\n";
        let p = open(&mut b, "band-3.csv", all.as_bytes());
        b.paint();
        assert!(b.app.areas.iter().any(|a| a.1 == SHEETS));
        assert!(!b.app.can_edit());
        for (action, sheets) in [(KEEP, 1), (SHEETS, 2)] {
            b.action(action);
            b.wait();
            let v = b.app.sheet_view().unwrap();
            assert_eq!((v.workbook.sheets.len(), v.workbook.sheets[0].used.0), (sheets, rows as u32));
            assert!(b.app.tabs.len() == 1 && b.app.can_edit() && b.app.tabs[0].path.as_os_str().is_empty());
            // Whatever is answered, it does not go over the whole one.
            b.app.write_to(p.clone());
            assert!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("más filas")), "{:?}", b.app.tabs[0].note);
            assert!(std::fs::read(&p).unwrap() == all.as_bytes());
            if sheets == 1 {
                b.app.close(0);
                b.app.open(p.clone());
                b.wait();
                b.paint();
            }
        }
        let v = b.app.sheet_view().unwrap();
        assert_eq!([0, 1].map(|f| v.workbook.visible(&v.workbook.sheets[1], f, 0)), ["8", "9"]);
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn other_files_do_not_have_it() {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.paint();
        assert!(!there(&b));
        b.open("plain.csv", b"1;2\n");
        assert!(there(&b));
    }
}
