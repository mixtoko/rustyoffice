//! Page layout options of RustyWriter: the page dialog, columns and their line, page borders,
//! page colour, watermark, and odd and even headers.
use super::dialog::{length, chosen_color, pick_color, Dialog, Line, Target, Value};
use super::super::dialog::mailings::Sketch;
use super::*;
use document::edit::{NewField, PageSetup, Watermark, NUMBER_FORMATS};
use document::{Side, BorderStyle, Vertical};

const COLUMNS: [&str; 3] = ["Una columna", "Dos columnas", "Tres columnas"];
/// Paper sizes offered in the page dialog; the last one is whatever was typed.
const CUSTOM: &str = "Personalizado";
const VERTICAL: [&str; 3] = ["Arriba", "Centro", "Abajo"];
const BORDER_STYLES: [(&str, BorderStyle); 4] = [("Continuo", BorderStyle::Simple), ("Doble", BorderStyle::Double), ("Puntos", BorderStyle::Points), ("Rayas", BorderStyle::Dashed)];
const WATERMARK_FONTS: [&str; 4] = ["Carlito", "Caladea", "Liberation Sans", "Liberation Serif"];

/// Where the format of the page goes.
const SCOPES: [&str; 3] = ["Esta sección", "Todo el documento", "Desde el cursor"];

const PAGE_LINES: [Line; 14] = [
    Line::Group("Papel"),
    Line::Of(&[0, 3]),
    Line::Of(&[1, 2]),
    Line::Group("Márgenes"),
    Line::Of(&[4, 5]),
    Line::Of(&[6, 7]),
    Line::Of(&[12, 15]),
    Line::Of(&[16]),
    Line::Group("Encabezado y pie"),
    Line::Of(&[8, 9]),
    Line::Of(&[10, 11]),
    Line::Group("Encuadernación"),
    Line::Of(&[13]),
    Line::Of(&[14]),
];

impl Dialog {
    /// The page as the form says, to scale: its margins, some text, and the header and the footer.
    pub(super) fn page_sketch(&self) -> Option<Sketch> {
        if !matches!(self.para, Target::Page(_)) {
            return None;
        }
        let mm = |i: usize| self.length(i, 0. ..=200. * CM).map_or(0., |v| v as f64 * 25.4 / 72.);
        let (w, h) = (mm(1).max(1.), mm(2).max(1.));
        let gutter = mm(13);
        let (top, bottom, left, right) = (mm(4), mm(5), mm(6) + gutter, mm(7));
        let (tw, th) = (w - left - right, h - top - bottom);
        let mut lines = vec![];
        if tw > 0. && th > 0. {
            let step = (h / 38.).max(1.);
            let n = ((th / step) as usize).min(60);
            // Not full, so that the vertical alignment is seen.
            let n = if self.selected(12) == 0 { n } else { n / 2 };
            let from = top + (th - n as f64 * step) * [0., 0.5, 1.][self.selected(12).min(2)];
            lines.extend((0..n).map(|i| [left, from + (i as f64 + 0.5) * step, if i % 6 == 5 { tw * 0.6 } else { tw }]));
            lines.push([left, mm(8), tw * 0.4]);
            lines.push([left, h - mm(9), tw * 0.4]);
        }
        Some(Sketch { width: 150., height: 190., paper: (w, h), boxes: vec![[left, top, tw.max(0.), th.max(0.)]], lines })
    }
}

fn text(s: String) -> Value {
    Value::Text(TextField::new(&s))
}
fn choose(i: usize, v: &[&str]) -> Value {
    Value::Choose(i, v.iter().map(|s| s.to_string()).collect())
}

/// The formats offered for page numbers and, if it is none of them, the one there is.
fn number_formats(now: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = NUMBER_FORMATS.iter().map(|f| (f.0.to_string(), f.1.to_string())).collect();
    if !now.is_empty() && v.iter().all(|f| f.1 != now) {
        v.push(([1, 2, 3].map(|n| document::number(n, now)).join(", "), now.to_string()));
    }
    v
}

/// The number of the first page of a section, from its field: none goes on from the one before.
fn first_number(d: &Dialog, i: usize, before: &PageSetup) -> Result<Option<i64>, String> {
    Ok(match d.text(i).trim() {
        "" => None,
        _ if d.is_same(i) => before.page_num_start,
        t => Some(t.parse::<i64>().ok().filter(|n| (0..=99_999).contains(n)).ok_or("El número de la primera página va de 0 a 99999")?),
    })
}
impl App {
    /// Options added to the page menu of a document.
    pub(in crate::ui) fn layout_page_options(&self) -> Vec<bar::Choice> {
        let Some(View::Word(v)) = self.view() else { return vec![] };
        let n = v.section().map_or(1, |s| s.columns);
        let line = v.section().is_some_and(|s| s.column_line);
        let mut o = vec![rule(), op("     Formato de página…", "", Action::WriterLayout(Am::PageFormat)), op("     Girar la página de la selección", "", Action::WriterLayout(Am::TurnPage))];
        o.push(rule());
        o.extend(COLUMNS.iter().enumerate().map(|(i, t)| op(format!("{}{}", if n == i + 1 { "✓ " } else { "     " }, crate::lang::tr(t)), "", Action::WriterLayout(Am::Columns(i as u8 + 1)))));
        o.push(op(format!("{}{}", if n > COLUMNS.len() { "✓ " } else { "     " }, crate::lang::tr("Más columnas…")), "", Action::WriterLayout(Am::ColumnsDialog)));
        if n > 1 {
            o.push(op(format!("{}{}", if line { "✓ " } else { "     " }, crate::lang::tr("Línea entre columnas")), "", Action::WriterLayout(Am::ColumnLine)));
        }
        o.extend([
            rule(),
            op("     Bordes de página…", "", Action::WriterLayout(Am::PageBorders)),
            op("     Línea de las notas al pie…", "", Action::WriterLayout(Am::NoteLineDialog)),
            op("     Color de página…", "", Action::WriterLayout(Am::PageColorMenu)),
            op("     Marca de agua…", "", Action::WriterLayout(Am::Watermark)),
            op("     Marca de agua con imagen…", "", Action::WriterLayout(Am::PictureWatermark)),
        ]);
        o
    }
    pub(super) fn layout_page_cmd(&mut self, a: Am) {
        match a {
            Am::Columns(n) => self.edit_word(|e, s| e.section_columns(s, n)),
            Am::PageColorMenu => {
                let current = match self.view() {
                    Some(View::Word(v)) => v.with_editor(|e| e.doc.background).flatten(),
                    _ => None,
                };
                let at = [self.mouse.0, self.mouse.1, 0., 0.];
                self.open_picker(picker::Kind::Color(true), picker::Target::Page, at, &current.map(picker::color_text).unwrap_or_default());
            }
            Am::PageColor(c) => self.edit_word(|e, s| e.page_color(s, c)),
            Am::ColumnLine => {
                let on = matches!(self.view(), Some(View::Word(v)) if v.section().is_some_and(|s| s.column_line));
                self.edit_word(|e, s| e.column_line(s, !on));
            }
            Am::EvenOdd => {
                let on = matches!(self.view(), Some(View::Word(v)) if v.document().is_some_and(|d| d.even_and_odd_headers));
                self.edit_in_background(|e, s| e.even_and_odd_headers(s, !on));
            }
            Am::PageXOfY => self.page_x_of_y(),
            Am::PageNumbers => self.numbers_dialog(),
            Am::PageFormat => self.page_dialog(),
            Am::PageBorders => self.page_borders_dialog(),
            Am::Watermark => self.watermark_dialog(),
            _ => {}
        }
    }

    /// «Página 3 de 7» at the cursor, with live fields.
    fn page_x_of_y(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        self.as_printed();
        let (page, total) = match self.view() {
            Some(View::Word(v)) => (v.current_page() + 1, v.pages.len()),
            _ => return,
        };
        let (a, b) = (crate::lang::tr("Página "), crate::lang::tr(" de "));
        self.edit_word(|e, s| {
            e.paste_in_gap(s, |e| {
                e.as_one(|e| {
                    // Not as what is typed where a word was: all of it goes there.
                    e.cursor_left();
                    let s = e.write(s, a, &[])?;
                    let s = e.insert_field(s, NewField::Page, page, total)?;
                    let s = e.write(s, b, &[])?;
                    e.insert_field(s, NewField::Pages, page, total)
                })
            })
        });
    }

    pub(super) fn current_section(&mut self) -> Option<document::Section> {
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        match self.view() {
            Some(View::Word(v)) => v.section().cloned().map(|mut s| {
                s.blocks.clear();
                s
            }),
            _ => None,
        }
    }

    fn has_mirrored_margins(&mut self) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.document().is_some_and(|d| d.mirrored))
    }

    /// How the pages are numbered from this section on: what the page dialog has too, at hand.
    fn numbers_dialog(&mut self) {
        let Some(s) = self.current_section() else { return };
        let d = PageSetup::from_section(&s);
        let fmts = number_formats(&d.page_num_format);
        let fmt = fmts.iter().position(|f| f.1 == d.page_num_format).unwrap_or(0);
        let fields = vec![
            ("Números de página", Value::Choose(fmt, fmts.into_iter().map(|f| f.0).collect())),
            ("Empezar en (vacío: seguir)", text(d.page_num_start.map(|n| n.to_string()).unwrap_or_default())),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Formato de los números de página", Target::PageNumbers(Box::new(d)), fields, tab));
    }
    fn page_dialog(&mut self) {
        use ooxml::paper::{paper, PAPERS};
        let Some(s) = self.current_section() else { return };
        let d = PageSetup::from_section(&s);
        let mirrored = self.has_mirrored_margins();
        let sides = if mirrored { ["Margen interior (cm)", "Margen exterior (cm)"] } else { ["Margen izquierdo (cm)", "Margen derecho (cm)"] };
        let mut papers: Vec<&str> = PAPERS.iter().map(|p| p.0).collect();
        papers.push(CUSTOM);
        let p = paper(d.width, d.height).map_or(papers.len() - 1, |i| i as usize);
        let fmts = number_formats(&d.page_num_format);
        let fmt = fmts.iter().position(|f| f.1 == d.page_num_format).unwrap_or(0);
        let vertical = match d.vertical {
            Vertical::Top => 0,
            Vertical::Center => 1,
            Vertical::Bottom => 2,
        };
        let fields = vec![
            ("Papel", choose(p, &papers)),
            ("Ancho (cm)", length(d.width)),
            ("Alto (cm)", length(d.height)),
            ("Orientación", Value::Choose((d.width > d.height) as usize, vec![crate::lang::trc("papel", "Vertical").to_string(), crate::lang::trc("papel", "Horizontal").to_string()])),
            ("Margen superior (cm)", length(d.margin[0])),
            ("Margen inferior (cm)", length(d.margin[2])),
            (sides[0], length(d.margin[3])),
            (sides[1], length(d.margin[1])),
            ("Encabezado desde el borde (cm)", length(d.header_dist)),
            ("Pie desde el borde (cm)", length(d.footer_dist)),
            ("Números de página", Value::Choose(fmt, fmts.into_iter().map(|f| f.0).collect())),
            ("Empezar en (vacío: seguir)", text(d.page_num_start.map(|n| n.to_string()).unwrap_or_default())),
            ("Alineación vertical", choose(vertical, &VERTICAL)),
            ("Margen de encuadernación (cm)", length(d.gutter)),
            ("Márgenes simétricos, para imprimir a dos caras", Value::Check(mirrored)),
            ("Aplicar a", choose(0, &SCOPES)),
            ("Cuadrícula de líneas cada (pt; vacío: sin ella)", text(if d.grid > 0. { crate::regional::decimal(format!("{}", d.grid)) } else { String::new() })),
        ];
        let tab = self.layout_tab();
        let mut d = Dialog::new("Formato de página", Target::Page(Box::new(d)), fields, tab);
        d.lines = PAGE_LINES.to_vec();
        d.sketch = true;
        d.chosen = (d.selected(0), d.selected(3));
        self.open_layout_dialog(d);
    }
    /// Choosing a paper or its orientation changes its sides, and typing them, the paper.
    pub(super) fn refresh_page_dialog(&mut self) {
        use ooxml::paper::{paper, PAPERS};
        let Some(d) = self.writer_layout.dialog.as_mut().filter(|d| matches!(d.para, Target::Page(_))) else { return };
        let any = -200. * CM..=200. * CM;
        let (Ok(w), Ok(h)) = (d.length(1, any.clone()), d.length(2, any)) else { return };
        let now = (d.selected(0), d.selected(3));
        let was = std::mem::replace(&mut d.chosen, now);
        let of = |w: f32, h: f32| paper(w, h).map_or(PAPERS.len(), |i| i as usize);
        let (mut to, landscape) = ((w, h), now.1 == 1);
        if now.0 != was.0 {
            if let Some(p) = PAPERS.get(now.0) {
                to = (p.1 as f32 / 20., p.2 as f32 / 20.);
            }
        }
        if now != was {
            if (to.0 > to.1) != landscape {
                to = (to.1, to.0);
            }
            if to != (w, h) {
                (d.fields[1].1, d.fields[2].1) = (length(to.0), length(to.1));
            }
            return;
        }
        let now = (of(w, h), if w == h { now.1 } else { (w > h) as usize });
        for (i, n) in [(0, now.0), (3, now.1)] {
            if let Value::Choose(k, _) = &mut d.fields[i].1 {
                *k = n;
            }
        }
        d.chosen = now;
    }

    fn page_borders_dialog(&mut self) {
        let Some(s) = self.current_section() else { return };
        let l = s.borders.iter().flatten().next().copied();
        let styles: Vec<&str> = BORDER_STYLES.iter().map(|e| e.0).collect();
        let style = l.and_then(|l| BORDER_STYLES.iter().position(|e| e.1 == l.style)).unwrap_or(0);
        let on = |i: usize| Value::Check(l.is_none() || s.borders[i].is_some());
        let fields = vec![
            ("Con borde", Value::Check(true)),
            ("Estilo", choose(style, &styles)),
            ("Color", pick_color(Some(l.map_or(0, |l| l.color)))),
            ("Grosor (pt)", text(crate::regional::decimal(format!("{}", l.map_or(0.75, |l| l.thickness))))),
            ("Distancia (pt)", text(format!("{}", l.map_or(12., |l| l.space).round()))),
            ("Medida desde", choose(usize::from(l.is_some() && !s.text_borders), &["El texto", "El borde de la hoja"])),
            ("Arriba", on(0)),
            ("Derecha", on(1)),
            ("Abajo", on(2)),
            ("Izquierda", on(3)),
        ];
        let tab = self.layout_tab();
        let mut d = Dialog::new("Bordes de página", Target::PageBorders(Box::new(s.borders)), fields, tab);
        d.lines = vec![Line::Of(&[0]), Line::Of(&[6, 8, 9, 7]), Line::Of(&[1]), Line::Of(&[2]), Line::Of(&[3]), Line::Of(&[4]), Line::Of(&[5])];
        d.new = l.is_none();
        self.open_layout_dialog(d);
    }

    fn watermark_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let m = match self.view() {
            Some(View::Word(v)) => v.editor().and_then(|e| e.current_watermark()),
            _ => return,
        };
        let font = m.as_ref().and_then(|m| WATERMARK_FONTS.iter().position(|f| *f == m.font)).unwrap_or(0);
        let fields = vec![
            ("Texto (vacío: sin marca)", text(m.as_ref().map_or_else(|| crate::lang::tr("BORRADOR").to_string(), |m| m.text.clone()))),
            ("Fuente", choose(font, &WATERMARK_FONTS)),
            ("Color", pick_color(Some(m.as_ref().map_or(0xC0C0C0, |m| m.color)))),
            ("Transparencia (%)", text(format!("{}", ((1. - m.as_ref().map_or(0.5, |m| m.opacity)) * 100.).round()))),
            ("Diagonal", Value::Check(m.as_ref().is_none_or(|m| m.diagonal))),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Marca de agua", Target::Watermark, fields, tab));
    }

    /// Accepts the page, borders or watermark dialog.
    pub(super) fn accept_page(&mut self, d: &Dialog) -> Result<(), String> {
        let num = |i: usize, what: &str| number(&d.text(i)).ok_or(trf!("{}: escribe un número", crate::lang::tr(what)));
        match &d.para {
            Target::Page(before) => {
                use ooxml::paper::{paper, PAPERS};
                let mut p = (**before).clone();
                // Any size here: what cannot be is said by the editor.
                let size = |i: usize| d.length(i, -200. * CM..=200. * CM);
                let (w, h) = (size(1)?, size(2)?);
                // A paper from the list wins unless the sizes were typed.
                let typed = (w - before.width).abs() > 0.5 || (h - before.height).abs() > 0.5;
                (p.width, p.height) = match PAPERS.get(d.selected(0)) {
                    Some(x) if !typed && paper(before.width, before.height) != Some(d.selected(0) as u8) => (x.1 as f32 / 20., x.2 as f32 / 20.),
                    _ => (w, h),
                };
                let landscape = d.selected(3) == 1;
                if (p.width > p.height) != landscape {
                    (p.width, p.height) = (p.height, p.width);
                }
                for (k, i) in [4, 7, 5, 6].into_iter().enumerate() {
                    p.margin[k] = size(i)?;
                }
                p.header_dist = size(8)?;
                p.footer_dist = size(9)?;
                if let Some(f) = number_formats(&before.page_num_format).into_iter().nth(d.selected(10)) {
                    p.page_num_format = f.1;
                }
                p.page_num_start = first_number(d, 11, before)?;
                p.vertical = [Vertical::Top, Vertical::Center, Vertical::Bottom][d.selected(12).min(2)];
                p.gutter = size(13)?;
                p.grid = match d.text(16).trim() {
                    "" => 0.,
                    _ if d.is_same(16) => before.grid,
                    t => number(t).filter(|v| (1. ..=1584.).contains(v)).ok_or("La altura de la cuadrícula va de 1 a 1584 puntos")?,
                };
                let mirrored = d.is_checked(14);
                let turned = mirrored != self.has_mirrored_margins();
                let same = p == **before;
                let scope = d.selected(15);
                if same && !turned && scope == 0 {
                    return Ok(());
                }
                let change = |e: &mut document::edit::Editor, s| {
                    let s = match scope {
                        1 => e.page_format_everywhere(s, &p, before)?,
                        2 => e.page_format_from(s, &p)?,
                        _ if same => s,
                        _ => e.page_format(s, &p)?,
                    };
                    if !turned {
                        return Ok(s);
                    }
                    let s = e.mirror_margins(s, mirrored)?;
                    if !same || scope > 0 {
                        e.merge_undo_steps();
                    }
                    Ok(s)
                };
                if self.edit_in_background(change) {
                    Ok(())
                } else {
                    Err(self.current_note().unwrap_or_else(|| "No se pudo cambiar la página".into()))
                }
            }
            Target::PageNumbers(before) => {
                let mut p = (**before).clone();
                if let Some(f) = number_formats(&before.page_num_format).into_iter().nth(d.selected(0)) {
                    p.page_num_format = f.1;
                }
                p.page_num_start = first_number(d, 1, before)?;
                if p == **before || self.edit_in_background(|e, s| e.page_format(s, &p)) {
                    Ok(())
                } else {
                    Err(self.current_note().unwrap_or_else(|| "No se pudo cambiar la página".into()))
                }
            }
            Target::PageBorders(was) => {
                let g = num(3, "Grosor")?;
                // What was there does, also out of what can be typed.
                if !d.is_same(3) && !(0.25..=12.).contains(&g) {
                    return Err("El grosor va de 0,25 a 12 puntos".into());
                }
                let e = num(4, "Distancia")?;
                if !d.is_same(4) && !(0. ..=31.).contains(&e) {
                    return Err("La distancia va de 0 a 31 puntos".into());
                }
                let style = BORDER_STYLES[d.selected(1).min(BORDER_STYLES.len() - 1)].1;
                let l = Side { thickness: g, color: chosen_color(&d.fields[2].1, Some(0)).unwrap_or(0), style, space: e };
                // A side that goes on keeps what was not changed of it: they may not be all the same.
                let sides: [Option<Side>; 4] = std::array::from_fn(|i| {
                    let now = was[i].unwrap_or(l);
                    let side = Side {
                        thickness: if d.is_same(3) { now.thickness } else { l.thickness },
                        color: if d.is_same(2) { now.color } else { l.color },
                        style: if d.is_same(1) { now.style } else { l.style },
                        space: if d.is_same(4) { now.space } else { l.space },
                    };
                    (d.is_checked(0) && d.is_checked(6 + i)).then_some(side)
                });
                let from_text = d.selected(5) == 0;
                self.edit_in_background(|e, s| e.page_borders_of(s, &sides, from_text));
                Ok(())
            }
            Target::Watermark => {
                let t = d.text(0).trim().to_string();
                let m = if t.is_empty() {
                    None
                } else {
                    let tr = num(3, "Transparencia")?;
                    if !(0. ..=100.).contains(&tr) {
                        return Err("La transparencia va de 0 a 100".into());
                    }
                    Some(Watermark { text: t, font: WATERMARK_FONTS[d.selected(1).min(WATERMARK_FONTS.len() - 1)].into(), color: chosen_color(&d.fields[2].1, Some(0xC0C0C0)).unwrap_or(0xC0C0C0), opacity: 1. - tr / 100., diagonal: d.is_checked(4) })
                };
                self.edit_in_background(|e, s| e.watermark(s, m.as_ref()));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn current_note(&self) -> Option<String> {
        self.tabs.get(self.current).and_then(|p| p.note.clone())
    }
}
