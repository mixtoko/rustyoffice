//! The styles of a table in its tab, each drawn small, and which of its parts stand out: in a
//! text, in a sheet and in a slide.
use super::parts::Part;
use super::*;
use crate::ui::dialog::{self, CellLook};
use crate::ui::{calc_tables, writer_layout};
use ooxml::table_styles::{self, Family, ACCENTS};

/// The parts, in the order of `Shelf::parts`.
pub(in crate::ui) const PARTS: [&str; 6] = ["Fila de encabezado", "Fila de totales", "Primera columna", "Última columna", "Filas con bandas", "Columnas con bandas"];
/// The most that there are in view.
pub(super) const MOST: usize = 8;

/// What there is for the table of the cursor.
#[derive(Default)]
pub(super) struct Shelf {
    items: Vec<One>,
    now: Option<usize>,
    parts: [bool; 6],
    /// What the drawings were made for.
    of: Option<(u64, Kind, [bool; 6], u32)>,
    /// Where the cursor of a text was then, and in which version.
    at: Option<(u32, u32)>,
}
struct One {
    style: String,
    name: String,
    sample: Sample,
}
enum Sample {
    Cells(Vec<Vec<CellLook>>),
    Sheet,
}

/// Where each part of a presentation's style is, among ours.
const OF_SLIDES: [usize; 6] = [0, 1, 3, 4, 2, 5];

/// How a table of a slide would be with a style: enough to tell one from another.
fn drawn(family: Family, accent: u32, [header, totals, first, last, rows, cols]: [bool; 6]) -> Vec<Vec<CellLook>> {
    let mix = |c: u32, with: u32, part: u32| [16, 8, 0].iter().map(|s| ((((c >> s) & 255) * part + ((with >> s) & 255) * (100 - part)) / 100) << s).sum::<u32>();
    let (white, black) = (0xFFFFFF, 0);
    let one = |r: usize, c: usize| {
        let (top, bottom) = (header && r == 0, totals && r == 4);
        let side = !top && !bottom && (first && c == 0 || last && c == 4);
        let band = !top && !bottom && (rows && (r - header as usize) % 2 == 0 || cols && (c - (first as usize).min(c)) % 2 == 0);
        let strong = top || bottom || side;
        let line = |c: u32| Some((0.75, c));
        let (fill, color, borders) = match family {
            Family::Medium if strong => (Some(accent), white, [line(white); 4]),
            Family::Medium => (Some(mix(accent, white, if band { 40 } else { 20 })), black, [line(white); 4]),
            Family::Dark if top || bottom => (Some(mix(accent, black, 40)), white, [None; 4]),
            Family::Dark => (Some(mix(accent, black, if side { 60 } else if band { 80 } else { 100 })), white, [None; 4]),
            Family::Grid => (if top { Some(accent) } else { band.then(|| mix(accent, white, 20)) }, if top { white } else { black }, [line(accent); 4]),
            Family::Light => {
                let on = |yes: bool| if yes { line(accent) } else { None };
                (band.then(|| mix(accent, white, 20)), black, [on(r == 0 || bottom), None, on(r == 4 || top), None])
            }
            Family::Lines => (None, black, [line(black); 4]),
            Family::Plain => (None, black, [None; 4]),
        };
        CellLook { fill, borders, color: Some(color), bold: strong && !matches!(family, Family::Lines | Family::Plain) }
    };
    (0..5).map(|r| (0..5).map(|c| one(r, c)).collect()).collect()
}

impl App {
    /// Looks at the table of the cursor; its styles are drawn again only if they are others.
    pub(super) fn ask_tables(&mut self, l: &Laid) {
        if !l.buttons.iter().any(|b| matches!(b.look, Look::Table(_))) {
            return;
        }
        let was = std::mem::take(&mut self.ribbon.tables);
        let id = self.tabs.get(self.current).map_or(0, |p| p.id);
        self.ribbon.tables = match l.key.0 {
            Kind::Calc => self.sheet_looks(id, was),
            Kind::Writer => self.text_looks(id, was),
            // Nothing of a slide is asked for again until something is done.
            _ if !self.ribbon.ask && was.of.is_some_and(|o| (o.0, o.3) == (id, self.version_now())) => Some(was),
            _ => self.slide_looks(id),
        }
        .unwrap_or_default();
    }
    fn version_now(&self) -> u32 {
        self.ribbon.version.unwrap_or(0) as u32
    }
    fn sheet_looks(&mut self, id: u64, was: Shelf) -> Option<Shelf> {
        let (style, parts) = self.sheet_table_look()?;
        let of = Some((id, Kind::Calc, parts, crate::lang::lang() as u32));
        if was.of == of && was.now.and_then(|i| was.items.get(i)).is_some_and(|x| x.style.eq_ignore_ascii_case(&style)) {
            return Some(was);
        }
        let mut items: Vec<One> = ["Medium2", "Medium3", "Medium4", "Medium6", "Medium7", "Light1", "Light9", "Dark2"].map(|s| format!("TableStyle{s}")).into_iter().map(|s| One { name: calc_tables::shown_style(&s), style: s, sample: Sample::Sheet }).collect();
        let now = place_of(&mut items, &style, |s| Some(One { style: s.into(), name: calc_tables::shown_style(s), sample: Sample::Sheet }));
        Some(Shelf { items, now, parts, of, at: None })
    }
    fn text_looks(&mut self, id: u64, was: Shelf) -> Option<Shelf> {
        let Some(View::Word(v)) = self.view() else { return None };
        let at = v.current_selection()?.1.p;
        let here = Some((at, self.version_now()));
        // Nothing has been done since: neither has the table been changed.
        if !self.ribbon.ask && was.at == here && was.of.is_some_and(|o| (o.0, o.1, o.3) == (id, Kind::Writer, self.ribbon.tables_at)) {
            return Some(was);
        }
        let look = v.with_editor(|e| e.table_look(at)).flatten()?;
        let of = Some((id, Kind::Writer, look.parts, self.ribbon.tables_at));
        // The one it has is among them unless it came from somewhere else.
        if was.of == of {
            let now = was.items.iter().position(|x| x.style == look.style);
            if now.is_some() || look.style.is_empty() {
                return Some(Shelf { now, at: here, ..was });
            }
        }
        let v = self.vw_layout()?;
        let mut list = v.with_editor_mut(|e| e.table_looks(&look.style))?;
        use document::edit::LookKind as K;
        // Those of the document, then ours from the plainest.
        list.sort_by_key(|x| x.own.map(|(k, c)| ([K::Plain, K::Lines, K::Grid, K::LightGrid, K::Bands, K::Filled].iter().position(|y| *y == k), c)));
        let own = list.iter().filter(|x| x.own.is_none()).count();
        if own > MOST / 2 {
            list.drain(MOST / 2..own);
        }
        let name = |x: &document::edit::LookInfo| x.own.map_or_else(|| x.name.clone(), |(k, c)| writer_layout::kind_name(k, c));
        let mut make = |style: &str, name: String| {
            let t = v.with_editor_mut(|e| e.sample_table(&document::edit::TableLook { style: style.into(), parts: look.parts }, 5, 5)).flatten();
            One { style: style.into(), name, sample: Sample::Cells(t.map(|t| writer_layout::looks(&t)).unwrap_or_default()) }
        };
        let mut items: Vec<One> = list.iter().take(MOST).map(|x| make(&x.style, name(x))).collect();
        let now = place_of(&mut items, &look.style, |s| Some(make(s, s.to_string())));
        Some(Shelf { items, now, parts: look.parts, of, at: here })
    }
    fn slide_looks(&mut self, id: u64) -> Option<Shelf> {
        let (look, colors) = self.slide_table_look()?;
        let parts = OF_SLIDES.map(|k| look.flags[k]);
        let make = |s: &str| {
            let (f, a) = table_styles::of(s)?;
            let kind = crate::lang::tr(table_styles::FAMILIES.iter().find(|x| x.1 == f)?.0);
            let name = match f {
                Family::Lines | Family::Plain => kind.to_string(),
                _ if a + 1 == ACCENTS.len() => format!("{kind} · {}", crate::lang::tr("Texto")),
                _ => format!("{kind} · {}", trf!("Énfasis {}", a + 1)),
            };
            Some(One { style: s.into(), name, sample: Sample::Cells(drawn(f, colors[a], parts)) })
        };
        let first = [(Family::Medium, 0), (Family::Medium, 1), (Family::Medium, 2), (Family::Light, 0), (Family::Grid, 0), (Family::Dark, 0), (Family::Lines, 0), (Family::Plain, 0)];
        let mut items: Vec<One> = first.iter().filter_map(|(f, a)| make(&table_styles::id(*f, *a))).collect();
        let now = place_of(&mut items, &look.style, make);
        Some(Shelf { items, now, parts, of: Some((id, Kind::Impress, parts, self.version_now())), at: None })
    }
    /// One of the styles in view, or one of its parts turned on or off.
    pub(super) fn put_table_look(&mut self, p: Part) {
        let shelf = &self.ribbon.tables;
        let (style, mut parts) = (shelf.now.and_then(|i| shelf.items.get(i)).map(|x| x.style.clone()), shelf.parts);
        let chosen = match p {
            Part::TableStyle(i) => match shelf.items.get(i as usize) {
                Some(x) => Some(x.style.clone()),
                None => return,
            },
            Part::TablePart(k) if shelf.of.is_some() && (k as usize) < parts.len() => {
                parts[k as usize] ^= true;
                None
            }
            _ => return,
        };
        // The same one again changes nothing.
        if chosen.is_some() && chosen == style {
            return;
        }
        match self.menus_kind() {
            Kind::Calc => self.set_sheet_table_look(chosen, parts),
            Kind::Writer => {
                self.edit_word(|e, s| {
                    let before = e.table_look(s.1.p).unwrap_or_default();
                    let clean = chosen.is_some();
                    e.set_table_look(s, &document::edit::TableLook { style: chosen.unwrap_or(before.style), parts }, clean)
                });
                self.ribbon.tables_at = self.ribbon.tables_at.wrapping_add(1);
            }
            _ => self.set_slide_table_look(chosen, std::array::from_fn(|i| parts[OF_SLIDES.iter().position(|k| *k == i).unwrap_or(0)])),
        }
    }
    pub(super) fn table_part_on(&self, k: u8) -> bool {
        self.ribbon.tables.parts.get(k as usize) == Some(&true)
    }
    /// The name of one of the styles in view, for a screen reader.
    pub(in crate::ui) fn table_style_name(&self, i: u8) -> String {
        self.ribbon.tables.items.get(i as usize).map(|x| x.name.clone()).unwrap_or_default()
    }
    #[cfg(test)]
    pub(super) fn table_look_now(&self) -> Option<String> {
        let s = &self.ribbon.tables;
        Some(s.items.get(s.now?)?.name.clone())
    }
    /// Draws one, if there is one in that place: whether it is that of the table.
    pub(super) fn paint_table_look(&mut self, o: &mut Vec<Command>, i: usize, c: Rect, t: &Theme) -> Option<bool> {
        let shelf = std::mem::take(&mut self.ribbon.tables);
        let done = shelf.items.get(i).map(|x| {
            match &x.sample {
                Sample::Cells(v) => dialog::paint_looks(o, v, c, t),
                Sample::Sheet => self.paint_sheet_style(o, &x.style, shelf.parts, c, t),
            }
            shelf.now == Some(i)
        });
        self.ribbon.tables = shelf;
        done
    }
}
/// Where the style is; if it is not there, it takes the last place.
fn place_of(items: &mut Vec<One>, style: &str, make: impl FnOnce(&str) -> Option<One>) -> Option<usize> {
    if style.is_empty() {
        return None;
    }
    if let Some(i) = items.iter().position(|x| x.style.eq_ignore_ascii_case(style)) {
        return Some(i);
    }
    let one = make(style)?;
    // The first ones are always in view.
    items.insert(1.min(items.len()), one);
    items.truncate(MOST);
    Some(1.min(items.len() - 1))
}
