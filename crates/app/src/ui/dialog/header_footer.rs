//! Headers and footers of a printed sheet: three zones each, with fields, and different ones for
//! the first page and for even pages.
use super::*;
use ::spreadsheet::header_footer::{from_text, join, to_text, zones, FIELDS};
use std::cell::Cell;

/// Zones: 1 to 3 are the header's, 4 to 6 the footer's.
const ZONES: std::ops::RangeInclusive<u8> = 1..=6;
const FIRST: u8 = 7;
const EVEN: u8 = 8;
const PAGES: u8 = 9;
/// Buttons that insert a field.
const INSERT: u8 = 10;

fn name(s: &str) -> String {
    crate::lang::tr(s).to_string()
}

struct HeaderFooter {
    sheet: usize,
    /// Texts with Excel's codes as they were: usual, even and first pages, zone by zone.
    before: [[String; 6]; 3],
    /// The same as edited.
    texts: [[String; 6]; 3],
    even: bool,
    first: bool,
    /// Which ones are shown.
    kind: usize,
    /// The zone typed in last: a click on a button takes the focus away from it.
    zone: Cell<u8>,
}
impl HeaderFooter {
    /// Kinds of page with their own texts, in the order of the tabs.
    fn kinds(&self) -> Vec<(usize, &'static str)> {
        let mut v = vec![(0, if self.even { "Páginas impares" } else { "Todas las páginas" })];
        if self.even {
            v.push((1, "Páginas pares"));
        }
        if self.first {
            v.push((2, "Primera página"));
        }
        v
    }
    fn keep(&mut self, d: &Dialog) {
        for id in ZONES {
            self.texts[self.kind][id as usize - 1] = d.text(id).to_string();
        }
    }
    fn show(&mut self, d: &mut Dialog, kind: usize) {
        self.kind = kind;
        for id in ZONES {
            d.set(id, &self.texts[kind][id as usize - 1]);
        }
        d.focus = self.zone.get();
    }
    /// Header and footer of a kind of page, as Excel writes them.
    fn pair(&self, kind: usize) -> (String, String) {
        let z = |k: usize| {
            // Format codes of a new text come from the usual pages.
            let b = &self.before[kind][k];
            from_text(self.texts[kind][k].trim_end(), if b.is_empty() { &self.before[0][k] } else { b }, &name)
        };
        (join(&[z(0), z(1), z(2)]), join(&[z(3), z(4), z(5)]))
    }
}
impl Content for HeaderFooter {
    fn title(&self) -> String {
        name("Encabezado y pie de página")
    }
    fn width(&self) -> f32 {
        620.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        if ZONES.contains(&d.focus) {
            self.zone.set(d.focus);
        }
        let kinds = self.kinds();
        let mut v = vec![vec![Control::Checkbox { id: FIRST, text: name("Primera página diferente"), on: self.first }, Control::Checkbox { id: EVEN, text: name("Páginas pares e impares diferentes"), on: self.even }]];
        if kinds.len() > 1 {
            v.push(vec![Control::Tabs { id: PAGES, options: kinds.iter().map(|k| k.1).collect(), selected: kinds.iter().position(|k| k.0 == self.kind).unwrap_or(0) }]);
        }
        for (what, id) in [("Encabezado", 1), ("Pie de página", 4)] {
            v.push(vec![Control::Label(name(what))]);
            v.push((0..3).map(|k| Control::Column(196., vec![vec![Control::Muted(name(["Izquierda", "Centro", "Derecha"][k as usize]))], vec![Control::Lines { id: id + k, width: 186., rows: 2 }]])).collect());
        }
        v.push(vec![Control::Label(name("Insertar"))]);
        v.push(FIELDS.iter().enumerate().map(|(i, f)| Control::Button { id: INSERT + i as u8, text: name(f.1) }).collect());
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        self.keep(d);
        match a {
            Act::Toggle(FIRST) => {
                self.first = !self.first;
                self.show(d, if self.first { 2 } else { 0 });
            }
            Act::Toggle(EVEN) => {
                self.even = !self.even;
                self.show(d, if self.even { 1 } else { 0 });
            }
            Act::Choose(PAGES, i) => {
                let k = self.kinds().get(i as usize).map_or(0, |k| k.0);
                self.show(d, k);
            }
            Act::Button(b) if b >= INSERT => {
                let Some(f) = FIELDS.get((b - INSERT) as usize) else { return };
                let z = self.zone.get();
                d.fields.entry(z).or_default().insert(&format!("&[{}]", name(f.1)));
                d.focus = z;
                self.keep(d);
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.keep(d);
        let (odd, even, first) = (self.pair(0), self.even.then(|| self.pair(1)), self.first.then(|| self.pair(2)));
        let i = self.sheet;
        app.edit(|e, v| e.headers_and_footers(&mut v.workbook, i, odd, even, first)).ok_or_else(|| conditional::note(app))
    }
}

impl App {
    /// The dialog, with the cursor in the header or in the footer.
    pub(in super::super) fn open_sheet_header(&mut self, footer: bool) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some(v) = self.sheet_view() else { return };
        let (i, Some(h)) = (v.idx, v.sheet()) else { return };
        let p = &h.print;
        let usual = (p.header.clone(), p.footer.clone());
        let six = |p: &(String, String)| {
            let ([a, b, c], [d, e, f]) = (zones(&p.0), zones(&p.1));
            [a, b, c, d, e, f]
        };
        let before = [six(&usual), six(p.even.as_ref().unwrap_or(&usual)), p.first.as_ref().map(six).unwrap_or_default()];
        let texts = before.each_ref().map(|k| k.each_ref().map(|z| to_text(z, &name)));
        let focus = if footer { 5 } else { 2 };
        let fields = ZONES.map(|id| (id, texts[0][id as usize - 1].clone())).collect();
        let d = HeaderFooter { sheet: i, before, texts, even: p.even.is_some(), first: p.first.is_some(), kind: 0, zone: Cell::new(focus) };
        self.open_dialog(Box::new(d), fields, focus);
    }
}
