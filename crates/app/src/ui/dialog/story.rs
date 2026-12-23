//! Header or footer of a text document: three zones of several lines, with fields.
use super::*;
use document::edit::header_text::{HeaderText, DATE, FILE, PAGE, PAGES, TIME};
use std::cell::Cell;

/// Zones: left, centre and right.
const ZONES: std::ops::RangeInclusive<u8> = 1..=3;
const FIRST: u8 = 4;
const EVERYWHERE: u8 = 5;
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

struct Story {
    footer: bool,
    before: HeaderText,
    /// The first page of the section has its own.
    first: bool,
    first_before: bool,
    /// For all the sections, if there are several, or only for this one.
    everywhere: Option<bool>,
    same: bool,
    /// The zone typed in last: a click on a button takes the focus away from it.
    zone: Cell<u8>,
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
            vec![Control::Checkbox { id: FIRST, text: name("Primera página diferente"), on: self.first }],
        ];
        if let Some(on) = self.everywhere {
            v.push(vec![Control::Checkbox { id: EVERYWHERE, text: name("En todas las secciones del documento"), on }]);
        }
        if self.before.more {
            v.push(vec![Control::Muted(name("Sustituye al actual, que lleva más cosas."))]);
        }
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(EVERYWHERE) => self.everywhere = self.everywhere.map(|e| !e),
            Act::Toggle(FIRST) => self.first = !self.first,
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
        let now = HeaderText { zones: std::array::from_fn(|i| from_text(d.text(i as u8 + 1)).trim_end().to_string()), more: self.before.more };
        let (footer, first) = (self.footer, (self.first != self.first_before).then_some(self.first));
        // Accepting what there was leaves it alone, with all it has.
        let everywhere = self.everywhere == Some(true);
        let text = (now != self.before || everywhere && !self.same).then_some(now);
        if text.is_none() && first.is_none() {
            return Ok(());
        }
        app.edit_word(|e, s| {
            e.as_one(|e| {
                let mut s = s;
                if let Some(h) = &text {
                    s = if everywhere { e.set_header_everywhere(s, footer, h)? } else { e.set_header_text(s, footer, h)? };
                }
                if let Some(on) = first {
                    s = e.title_page(s, on)?;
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
        let before = e.header_text(s.1.p, footer);
        let everywhere = e.same_header_everywhere(footer);
        let first = v.section().is_some_and(|s| s.title_page);
        let mut zones = before.zones.each_ref().map(|z| to_text(z));
        let empty = before.is_empty() && !before.more;
        // A footer with nothing yet is mostly wanted for the number.
        if footer && empty {
            zones[1] = to_text(&PAGE.to_string());
        }
        let focus = (0..3).find(|i| !zones[*i].is_empty()).map_or(if footer { 2 } else { 1 }, |i| i as u8 + 1);
        let fields = ZONES.zip(zones).collect();
        self.open_dialog(Box::new(Story { footer, before, first, first_before: first, everywhere, same: everywhere == Some(true), zone: Cell::new(focus) }), fields, focus);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_by_name() {
        let s = format!("Página {PAGE} de {PAGES}, R&D &[otra]\n{FILE}");
        assert_eq!(from_text(&to_text(&s)), s);
        assert_eq!(from_text(&to_text(&PAGE.to_string()).to_uppercase()), PAGE.to_string());
    }
}
