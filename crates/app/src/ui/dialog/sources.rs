//! Data > Origins of the data: where what was brought came from, to read some of it again, to say another
//! place or to leave it as it is. Nothing is read here: that goes the same way as Refresh All, and asks as it does.
use super::*;
use ::spreadsheet::books::target_of;
use ::spreadsheet::brought_edit::Link;

const LIST: u8 = 1;
const ADDRESS: u8 = 2;
const UPDATE: u8 = 3;
const FILE: u8 = 4;
const WEB: u8 = 5;
const FORGET: u8 = 6;
const ALL: u8 = 7;

struct Sources {
    list: Vec<Link>,
    /// Each one in the list: its cells and the end of its path.
    lines: Vec<String>,
    others: usize,
    selected: usize,
}
impl Sources {
    fn read(app: &mut App, selected: usize) -> Sources {
        let (list, others) = app.brought_links();
        let names: Vec<String> = app.sheet_view().map(|v| v.workbook.sheets.iter().map(|h| h.name.to_string()).collect()).unwrap_or_default();
        let lines = list.iter().map(|k| format!("{}!{}   ·   {}", names.get(k.sheet).map_or("", String::as_str), ::spreadsheet::r1c1::cells(k.range), brought::end_of(&k.target))).collect();
        Sources { selected: selected.min(list.len().saturating_sub(1)), list, lines, others }
    }
    /// The field has the address of the one that is chosen, if it has one.
    fn show(&self, d: &mut Dialog) {
        let t = self.list.get(self.selected).map(|k| k.target.as_str()).filter(|t| brought::is_web(t)).unwrap_or("https://");
        d.set(ADDRESS, t);
    }
    fn change(&mut self, app: &mut App, d: &mut Dialog, target: &str) -> bool {
        let Some(k) = self.list.get(self.selected).cloned() else { return false };
        if let Err(e) = app.dialog_edit(|e, v| e.change_brought(&mut v.workbook, &k, target)) {
            d.note = Some(e);
            return false;
        }
        *self = Sources::read(app, self.selected);
        self.show(d);
        d.note = Some("Origen cambiado. Los datos siguen como estaban hasta que actualices".into());
        true
    }
    fn forget(&mut self, app: &mut App, d: &mut Dialog, v: &[Link]) {
        match app.dialog_edit(|e, w| e.forget_brought(&mut w.workbook, v)) {
            Ok(()) => {
                *self = Sources::read(app, self.selected);
                self.show(d);
                d.note = Some("Los datos se quedan en la hoja y ya no se actualizan".into());
            }
            Err(e) => d.note = Some(e),
        }
    }
}
impl Content for Sources {
    fn title(&self) -> String {
        "Orígenes de los datos".into()
    }
    fn width(&self) -> f32 {
        660.
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![];
        if let Some(k) = self.list.get(self.selected) {
            v.push(vec![Control::List { id: LIST, width: 620., rows: 6, options: self.lines.clone(), selected: self.selected }]);
            // Where it leads is said whole, or why it is not read.
            v.push(vec![brought::seen(&k.target).map_or_else(Control::Muted, Control::Text)]);
            v.push(vec![
                Control::Button { id: UPDATE, text: "Actualizar".into() },
                Control::Button { id: FILE, text: "Elegir otro archivo…".into() },
                Control::Button { id: FORGET, text: "Dejar de actualizar".into() },
                Control::Button { id: ALL, text: "Dejar de actualizar todos".into() },
            ]);
            v.push(vec![Control::Label("Dirección:".into()), Control::TextField { id: ADDRESS, width: 360. }, Control::Button { id: WEB, text: "Usar esta dirección".into() }]);
            v.push(vec![Control::Muted("Al dejar de actualizar, los datos se quedan y el libro ya no guarda de dónde vienen.".into())]);
        } else {
            v.push(vec![Control::Muted("No hay datos traídos de un archivo HTML o XML".into())]);
        }
        if self.others > 0 {
            v.push(vec![Control::Muted(trf!("Hay además {} de un tipo que RustyCalc no sabe actualizar: se conservan como están.", self.others))]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        d.note = None;
        // What was read may take other cells now.
        *self = Sources::read(app, self.selected);
        let chosen = self.list.get(self.selected).cloned();
        match (a, chosen) {
            (Act::Choose(LIST, i), _) => {
                self.selected = (i as usize).min(self.list.len().saturating_sub(1));
                self.show(d);
            }
            (Act::Button(UPDATE), Some(k)) => match app.refresh_some(vec![k]) {
                // It is asked over this one, which is there again after it.
                Ok(next @ Some(_)) => d.next = next.map(Box::new),
                Ok(None) => d.note = Some("Leyendo…".into()),
                Err(e) => d.note = Some(e),
            },
            (Act::Button(FILE), Some(_)) if app.can_edit() => app.ask_dialog_file(),
            (Act::Button(WEB), Some(_)) => match brought::address(d.text(ADDRESS)) {
                Ok(u) => drop(self.change(app, d, &u)),
                Err(e) => d.note = Some(e),
            },
            (Act::Button(FORGET), Some(k)) => self.forget(app, d, &[k]),
            (Act::Button(ALL), Some(_)) => {
                let v = self.list.clone();
                self.forget(app, d, &v);
            }
            _ => {}
        }
    }
    /// Enter in the address uses it.
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if d.focus == ADDRESS && !self.list.is_empty() {
            self.touch(app, d, Act::Button(WEB));
            return Err(d.note.take().unwrap_or_default());
        }
        Ok(())
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        *self = Sources::read(app, self.selected);
        let p = match x.downcast::<PathBuf>() {
            Ok(p) => p,
            Err(x) => {
                if let Ok(r) = x.downcast::<brought::Refreshed>() {
                    d.note = Some(r.0);
                }
                return;
            }
        };
        let Some(t) = target_of(&p) else {
            d.note = Some("Está en otro equipo de la red: no se puede leer desde el libro".into());
            return;
        };
        match brought::seen(&t) {
            Ok(_) => {
                if self.change(app, d, &t) {
                    app.brought_accepted(d.tab, t, *p);
                }
            }
            Err(e) => d.note = Some(e),
        }
    }
}
impl App {
    pub(super) fn open_sources(&mut self) {
        // Who knows them is the one that edits; if it cannot be, the bar says why.
        if !self.confirm_cell(0, 0) || self.sheet_view().is_none() || !self.load_editing() {
            return;
        }
        let s = Sources::read(self, 0);
        let web = s.list.first().map(|k| k.target.clone()).filter(|t| brought::is_web(t)).unwrap_or_else(|| "https://".into());
        self.open_dialog(Box::new(s), vec![(ADDRESS, web)], LIST);
    }
}
