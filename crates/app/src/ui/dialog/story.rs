//! Header or footer of a text document: three zones of several lines, with fields.
use super::*;
use document::edit::header_text::{HeaderText, Pages, DATE, FILE, PAGE, PAGES, TIME};
use std::cell::Cell;

/// Zones: left, centre and right.
const ZONES: std::ops::RangeInclusive<u8> = 1..=3;
const FIRST: u8 = 4;
const EVERYWHERE: u8 = 5;
const EVEN: u8 = 6;
const KINDS: u8 = 7;
/// Buttons that insert a field.
const INSERT: u8 = 10;
const FIELDS: [(char, &str); 5] = [(PAGE, "Página"), (PAGES, "Páginas"), (DATE, "Fecha"), (TIME, "Hora"), (FILE, "Archivo")];

fn shown(c: char) -> Option<String> {
    FIELDS.iter().find(|f| f.0 == c).map(|f| format!("&[{}]", crate::lang::tr(f.1)))
}
/// A zone as it is typed, with the fields by name.
fn to_text(s: &str) -> String {
    s.chars().map(|c| shown(c).unwrap_or_else(|| c.to_string())).collect()
}
fn from_text(s: &str) -> String {
    let names: Vec<(char, String)> = FIELDS.iter().filter_map(|f| Some((f.0, shown(f.0)?.to_lowercase()))).collect();
    let mut o = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        let field = if c == '&' { names.iter().find_map(|(f, n)| rest.char_indices().map(|x| x.0).chain([rest.len()]).take(40).find(|i| rest[..*i].to_lowercase() == *n).map(|i| (*f, i))) } else { None };
        let n = match field {
            Some((f, n)) => {
                o.push(f);
                n
            }
            None => {
                o.push(c);
                c.len_utf8()
            }
        };
        rest = &rest[n..];
    }
    o
}

/// The first page of a section: whether it has its own header or footer, and which.
struct FirstPage {
    on: bool,
    before: HeaderText,
}
struct Story {
    footer: bool,
    /// Those there were: the usual one, and that of the even pages if they have it.
    before: HeaderText,
    even_before: Option<HeaderText>,
    /// The first page of this section, and that of the document: with the same for all the sections,
    /// it is the one meant.
    firsts: [FirstPage; 2],
    /// What is typed for each kind of page.
    texts: [[String; 3]; 3],
    /// The one that is shown.
    kind: Pages,
    first: bool,
    even: bool,
    even_on: bool,
    /// For all the sections, if there are several, or only for this one.
    everywhere: Option<bool>,
    same: bool,
    /// The zone typed in last: a click on a button takes the focus away from it.
    zone: Cell<u8>,
}
fn typed(h: &HeaderText) -> [String; 3] {
    h.zones.each_ref().map(|z| to_text(z))
}
impl Story {
    /// Kinds of page with their own text, in the order of the tabs.
    fn kinds(&self) -> Vec<(Pages, &'static str)> {
        let mut v = vec![(Pages::Usual, if self.even { "Páginas impares" } else { "Todas las páginas" })];
        if self.even {
            v.push((Pages::Even, "Páginas pares"));
        }
        if self.first {
            v.push((Pages::First, "Primera página"));
        }
        v
    }
    fn keep(&mut self, d: &Dialog) {
        self.texts[self.kind as usize] = std::array::from_fn(|i| d.text(i as u8 + 1).to_string());
    }
    fn show(&mut self, d: &mut Dialog, kind: Pages) {
        self.kind = kind;
        for (id, t) in ZONES.zip(&self.texts[kind as usize]) {
            d.set(id, t);
        }
        d.focus = self.zone.get();
    }
    fn first_page(&self) -> &FirstPage {
        &self.firsts[usize::from(self.everywhere == Some(true))]
    }
    fn now(&self, kind: Pages) -> [String; 3] {
        self.texts[kind as usize].each_ref().map(|t| from_text(t).trim_end().to_string())
    }
}
impl Content for Story {
    fn title(&self) -> String {
        crate::lang::tr(if self.footer { "Pie de página" } else { "Encabezado" }).to_string()
    }
    fn width(&self) -> f32 {
        620.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        if ZONES.contains(&d.focus) {
            self.zone.set(d.focus);
        }
        let name = |s: &str| crate::lang::tr(s).to_string();
        let mut v = vec![
            ZONES.zip(["Izquierda", "Centro", "Derecha"]).map(|(id, s)| Control::Column(196., vec![vec![Control::Muted(name(s))], vec![Control::Lines { id, width: 186., rows: 4 }]])).collect(),
            vec![Control::Label(name("Insertar"))],
            FIELDS.iter().enumerate().map(|(i, f)| Control::Button { id: INSERT + i as u8, text: name(f.1) }).collect(),
            vec![Control::Checkbox { id: FIRST, text: name("Primera página diferente"), on: self.first }, Control::Checkbox { id: EVEN, text: name("Páginas pares e impares diferentes"), on: self.even }],
        ];
        let kinds = self.kinds();
        if kinds.len() > 1 {
            v.insert(0, vec![Control::Tabs { id: KINDS, options: kinds.iter().map(|k| k.1).collect(), selected: kinds.iter().position(|k| k.0 == self.kind).unwrap_or(0) }]);
        }
        if let Some(on) = self.everywhere {
            v.push(vec![Control::Checkbox { id: EVERYWHERE, text: name("En todas las secciones del documento"), on }]);
        }
        let before = match self.kind {
            Pages::Usual => Some(&self.before),
            Pages::First => Some(&self.first_page().before),
            Pages::Even => self.even_before.as_ref(),
        };
        if before.is_some_and(|b| b.more) {
            v.push(vec![Control::Muted(name("Sustituye al actual, que lleva más cosas."))]);
        }
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        self.keep(d);
        match a {
            Act::Toggle(EVERYWHERE) => {
                let old = self.first_page();
                let untouched = self.first == old.on && self.now(Pages::First) == old.before.zones;
                self.everywhere = self.everywhere.map(|e| !e);
                // The first page meant is another one.
                if untouched {
                    let new = self.first_page();
                    (self.first, self.texts[Pages::First as usize]) = (new.on, typed(&new.before));
                    let kind = if self.kind == Pages::First && !self.first { Pages::Usual } else { self.kind };
                    self.show(d, kind);
                }
            }
            // It is usually left empty: a cover without a number.
            Act::Toggle(FIRST) => {
                self.first = !self.first;
                if self.kind == Pages::First {
                    self.show(d, Pages::Usual);
                }
            }
            Act::Toggle(EVEN) => {
                self.even = !self.even;
                if self.even && self.even_before.is_none() {
                    self.texts[Pages::Even as usize] = self.texts[Pages::Usual as usize].clone();
                }
                self.show(d, if self.even { Pages::Even } else { Pages::Usual });
            }
            Act::Choose(KINDS, i) => {
                let k = self.kinds().get(i as usize).map_or(Pages::Usual, |k| k.0);
                self.show(d, k);
            }
            Act::Button(b) if b >= INSERT => {
                let Some(s) = FIELDS.get((b - INSERT) as usize).and_then(|f| shown(f.0)) else { return };
                let z = self.zone.get();
                d.fields.entry(z).or_default().insert(&s);
                d.focus = z;
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.keep(d);
        let [usual, first, even] = [Pages::Usual, Pages::First, Pages::Even].map(|k| self.now(k));
        let (footer, everywhere) = (self.footer, self.everywhere == Some(true));
        // Accepting what there was leaves it alone, with all it has.
        let spread = everywhere && !self.same;
        let page = self.first_page();
        let turned = (self.even != self.even_on, self.first != page.on);
        let first = self.first.then_some(first).filter(|f| turned.1 || *f != page.before.zones);
        let even = self.even.then_some(even).filter(|t| turned.0 || spread || self.even_before.as_ref().is_none_or(|b| b.zones != *t));
        let usual = Some(usual).filter(|t| spread || *t != self.before.zones);
        if usual.is_none() && first.is_none() && even.is_none() && turned == (false, false) {
            return Ok(());
        }
        let (even_on, first_on) = (self.even, self.first);
        app.edit_word(|e, s| {
            e.as_one(|e| {
                if turned.0 {
                    e.even_and_odd_headers(s, even_on)?;
                }
                for (pages, zones) in [(Pages::Usual, usual), (Pages::Even, even)] {
                    let Some(zones) = zones else { continue };
                    // The even pages have just been given what the others had.
                    if pages == Pages::Even && !spread && e.header_text_of(s.1.p, footer, pages).zones == zones {
                        continue;
                    }
                    let h = HeaderText { zones, more: false };
                    if everywhere {
                        e.set_header_everywhere_of(s, footer, pages, &h)?;
                    } else {
                        e.set_header_text_of(s, footer, pages, &h)?;
                    }
                }
                let at = if everywhere { (e.start(), e.start()) } else { s };
                if turned.1 {
                    e.title_page(at, first_on)?;
                }
                if let Some(zones) = first.filter(|z| *z != e.header_text_of(at.1.p, footer, Pages::First).zones) {
                    e.set_header_text_of(at, footer, Pages::First, &HeaderText { zones, more: false })?;
                }
                Ok(s)
            })
        });
        Ok(())
    }
}

impl App {
    /// The dialog for the header or the footer of the section at the cursor.
    pub(in super::super) fn open_header_footer(&mut self, footer: bool) {
        if matches!(self.view(), Some(View::Sheet(_))) {
            return self.open_sheet_header(footer);
        }
        if !matches!(self.view(), Some(View::Word(v)) if v.slides.is_none()) {
            return;
        }
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.view() else { return };
        let (Some(e), Some(s)) = (v.editor(), v.current_selection().or_else(|| v.editor().map(|e| (e.start(), e.start())))) else { return };
        let of = |p: u32, pages: Pages| e.header_text_of(p, footer, pages);
        let before = of(s.1.p, Pages::Usual);
        let even = e.doc.even_and_odd_headers;
        // Those of the even pages may be there without being shown.
        let has_even = e.doc.sections.iter().any(|s| (if footer { &s.footers } else { &s.headers })[Pages::Even as usize].is_some());
        let even_before = has_even.then(|| of(s.1.p, Pages::Even));
        let everywhere = e.same_header_everywhere(footer, Pages::Usual).map(|same| same && (!even || e.same_header_everywhere(footer, Pages::Even) == Some(true)));
        let on = |s: Option<&document::Section>| s.is_some_and(|s| s.title_page);
        let firsts = [FirstPage { on: on(v.section()), before: of(s.1.p, Pages::First) }, FirstPage { on: on(e.doc.sections.first()), before: of(e.start().p, Pages::First) }];
        let mut zones = typed(&before);
        let empty = before.is_empty() && !before.more;
        // A footer with nothing yet is mostly wanted for the number.
        if footer && empty {
            zones[1] = to_text(&PAGE.to_string());
        }
        let focus = (0..3).find(|i| !zones[*i].is_empty()).map_or(if footer { 2 } else { 1 }, |i| i as u8 + 1);
        let fields = ZONES.zip(zones.clone()).collect();
        let mut story = Story {
            footer,
            before,
            texts: [zones, Default::default(), even_before.as_ref().map(typed).unwrap_or_default()],
            even_before,
            firsts,
            kind: Pages::Usual,
            first: false,
            even,
            even_on: even,
            everywhere,
            same: everywhere == Some(true),
            zone: Cell::new(focus),
        };
        let page = story.first_page();
        (story.first, story.texts[Pages::First as usize]) = (page.on, typed(&page.before));
        self.open_dialog(Box::new(story), fields, focus);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn dialog(b: &mut Bench, a: Act) {
        b.app.dialog_action(a);
        b.paint();
    }
    /// The texts of each page at the bottom.
    fn feet(b: &mut Bench) -> Vec<String> {
        b.paint();
        let Some(View::Word(v)) = b.app.view() else { panic!("not a document") };
        let of = |g: &layout::Page| g.texts.iter().filter(|t| t.y > 700.).map(|t| t.shape.text.to_string()).collect::<String>();
        v.pages.iter().map(of).collect()
    }
    /// A cover without a number, and even pages with the title, all from the dialog.
    #[test]
    fn a_text_for_each_kind_of_page() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        for _ in 0..3 {
            b.key(Key::Enter, true);
        }
        b.app.open_header_footer(true);
        b.paint();
        dialog(&mut b, Act::Toggle(FIRST));
        dialog(&mut b, Act::Toggle(EVEN));
        b.app.dialog.as_mut().unwrap().set(2, "Memoria");
        // From one kind to another what was typed stays.
        dialog(&mut b, Act::Choose(KINDS, 0));
        assert_eq!(b.app.dialog.as_ref().unwrap().text(2), to_text(&PAGE.to_string()));
        dialog(&mut b, Act::Accept);
        assert_eq!(feet(&mut b), ["", "Memoria", "3", "Memoria"]);
        // Accepting without a change does nothing.
        let version = |b: &mut Bench| match b.app.view() {
            Some(View::Word(v)) => v.version(),
            _ => None,
        };
        let before = version(&mut b);
        b.app.open_header_footer(true);
        b.paint();
        dialog(&mut b, Act::Choose(KINDS, 2));
        dialog(&mut b, Act::Accept);
        assert_eq!(version(&mut b), before);
        b.app.make(Action::Undo);
        assert_eq!(feet(&mut b), ["", "", "", ""]);
    }
    /// With the same in all the sections, the first page is that of the document.
    #[test]
    fn the_first_page_of_all_the_sections() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.edit_word(|e, s| e.section_break(s));
        b.app.edit_word(|e, s| e.section_break(s));
        b.app.open_header_footer(true);
        b.paint();
        dialog(&mut b, Act::Toggle(FIRST));
        dialog(&mut b, Act::Accept);
        assert_eq!(feet(&mut b), ["", "2", "3"]);
        b.app.open_header_footer(true);
        b.paint();
        // Only for this one: now it is its own first page.
        dialog(&mut b, Act::Toggle(EVERYWHERE));
        dialog(&mut b, Act::Toggle(FIRST));
        dialog(&mut b, Act::Accept);
        assert_eq!(feet(&mut b), ["", "2", ""]);
    }

    #[test]
    fn fields_by_name() {
        let s = format!("Página {PAGE} de {PAGES}, R&D &[otra]\n{FILE}");
        assert_eq!(from_text(&to_text(&s)), s);
        assert_eq!(from_text(&to_text(&PAGE.to_string()).to_uppercase()), PAGE.to_string());
    }
}
