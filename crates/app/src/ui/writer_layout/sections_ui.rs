//! Pages turned in the middle of a document, columns of any width, note numbering, whole
//! documents inserted, and every shape there is.
use super::dialog::{length, Dialog, Listing, Target, Value};
use super::*;
use super::section_file;
use crate::ui::impress::SHAPE_LIBRARY as LIBRARY;
use document::compare::Task;
use document::{NamedSection, NoteLine, NotePlace, NoteRestart};
use document::edit::{ColumnLayout, NoteNumbering, ShapeKind, MAX_SECTION_COLUMNS, NUMBER_FORMATS};

const RESTARTS: [(&str, NoteRestart); 3] = [("Seguida en todo el documento", NoteRestart::Never), ("Empieza en cada sección", NoteRestart::Section), ("Empieza en cada página", NoteRestart::Page)];
const PLACES: [(&str, NotePlace); 3] = [("Al pie de la página", NotePlace::Foot), ("Debajo del texto", NotePlace::Beneath), ("Al final del documento", NotePlace::End)];

/// The one Word draws: five centimetres long.
const USUAL_LINE: NoteLine = NoteLine { width: 0.32, thickness: 0.5, color: 0, side: -1 };
const SIDES: [&str; 3] = ["Izquierda", "Centro", "Derecha"];
fn shown(v: f32) -> String {
    crate::regional::decimal(format!("{}", (v * 100.).round() / 100.))
}

fn shapes() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    LIBRARY.iter().flat_map(|g| g.1)
}

impl App {
    pub(super) fn sections_cmd(&mut self, a: Am) -> Option<WindowCommand> {
        if a == Am::InsertDocument {
            return self.ask_compare(Task::Insert);
        }
        if a == Am::Dissolve {
            // The cursor may be nowhere: there may be no other text.
            if self.prepare_word().is_ok() {
                self.in_word(|v, _| {
                    if v.current_selection().is_none() {
                        v.to_start();
                    }
                    Ok(())
                });
            }
            self.edit_word(|e, s| e.dissolve_chunks(s).map(|x| x.0));
            return None;
        }
        if a == Am::TurnPage {
            self.edit_word(|e, s| e.turned_page(s));
            return None;
        }
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        let tab = self.layout_tab();
        let Some(s) = self.vw_layout().and_then(|v| v.current_selection()) else {
            self.notify(crate::lang::tr("Pon el cursor en el texto del documento"));
            return None;
        };
        let text = |s: String| Value::Text(TextField::new(&s));
        let d = match a {
            Am::ColumnsDialog => {
                let c = self.vw_layout().and_then(|v| v.editor()).map(|e| e.column_layout(s.1.p))?;
                let widths = c.widths.iter().map(|w| cm(*w)).collect::<Vec<_>>().join("; ");
                Dialog::new(
                    crate::lang::trc("menú", "Columnas"),
                    Target::Columns(c.widths, widths.clone()),
                    vec![(crate::lang::trc("menú", "Columnas"), text(c.count.to_string())), ("Separación (cm)", length(c.gap)), ("Anchos (cm), separados por ; (vacío: iguales)", text(widths)), ("Línea entre columnas", Value::Check(c.line))],
                    tab,
                )
            }
            Am::NotesDialog => {
                let [f, g] = [false, true].map(|end| self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.note_numbering(end))).unwrap_or_default());
                let kinds = |n: &NoteNumbering| Value::Choose(NUMBER_FORMATS.iter().position(|x| x.1 == n.format).unwrap_or(0), NUMBER_FORMATS.iter().map(|x| x.0.to_string()).collect());
                let restart = |n: &NoteNumbering, k: usize| Value::Choose(RESTARTS[..k].iter().position(|x| x.1 == n.restart).unwrap_or(0), RESTARTS[..k].iter().map(|x| x.0.to_string()).collect());
                let place = Value::Choose(PLACES.iter().position(|x| x.1 == f.place).unwrap_or(0), PLACES.iter().map(|x| x.0.to_string()).collect());
                let [a, b] = [false, true].map(|end| self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.note_signs(end))).flatten());
                let sign = |s: &Option<[String; 2]>, i: usize| text(s.as_ref().map_or(String::new(), |s| s[i].clone()));
                let fields = vec![
                    ("Notas al pie", kinds(&f)),
                    ("Empezar en", text(f.start.to_string())),
                    ("Numeración", restart(&f, 3)),
                    ("Dónde van", place),
                    ("Signo delante del número", sign(&a, 0)),
                    ("Signo detrás del número", sign(&a, 1)),
                    ("Notas al final", kinds(&g)),
                    ("Empezar en", text(g.start.to_string())),
                    ("Numeración", restart(&g, 2)),
                    ("Signo delante del número", sign(&b, 0)),
                    ("Signo detrás del número", sign(&b, 1)),
                ];
                Dialog::new("Numeración de las notas", Target::Notes(Box::new([f, g]), Box::new([a, b])), fields, tab)
            }
            Am::NoteLineDialog => {
                let now = self.vw_layout().and_then(|v| v.with_editor(|e| e.doc.note_line));
                let l = now.flatten().unwrap_or(USUAL_LINE);
                let fields = vec![
                    ("Con línea", Value::Check(l.thickness > 0.)),
                    ("Largo (% del texto)", text(shown((l.width * 100.).round()))),
                    ("Grosor (pt)", text(shown(if l.thickness > 0. { l.thickness } else { USUAL_LINE.thickness }))),
                    ("Color", Value::Color(Some(l.color))),
                    ("Posición", Value::Choose((l.side.signum() + 1) as usize, SIDES.iter().map(|x| x.to_string()).collect())),
                ];
                Dialog::new("Línea de las notas al pie", Target::NoteLine(now.flatten()), fields, tab)
            }
            Am::NamedSections => {
                let (v, at) = self.vw_layout().and_then(|v| v.with_editor(|e| (e.named_sections(), e.named_section_at(s.1.p))))?;
                if v.is_empty() {
                    self.section_form(None);
                    return None;
                }
                let line = |s: &NamedSection| {
                    let state: Vec<&str> = [(s.hidden, "oculta"), (s.protected, "protegida"), (s.condition.is_some(), "con condición"), (s.link.is_some(), "vinculada")].into_iter().filter(|x| x.0).map(|x| crate::lang::tr(x.1)).collect();
                    if state.is_empty() { s.name.clone() } else { format!("{} ({})", s.name, state.join(", ")) }
                };
                let items = std::iter::once((0, crate::lang::tr("Sección nueva…").to_string())).chain(v.iter().enumerate().map(|(i, s)| (i as u32 + 1, line(s)))).collect();
                let mut l = Listing::new(items);
                l.sel = at.and_then(|a| v.iter().position(|s| s.name == a.name)).map_or(0, |i| i + 1);
                Dialog::new("Secciones con nombre", Target::NamedSections, vec![("Buscar", Value::List(l))], tab)
            }
            _ => {
                let items = shapes().enumerate().map(|(i, x)| (i as u32, crate::lang::tr(x.0).to_string())).collect();
                Dialog::new("Insertar una forma", Target::AnyShape, vec![("Forma", Value::List(Listing::new(items)))], tab)
            }
        };
        self.open_layout_dialog(d);
        None
    }
    /// To put the selection in a section, or to change one.
    pub(super) fn section_form(&mut self, before: Option<NamedSection>) {
        let s = before.clone().unwrap_or_else(|| NamedSection {
            name: self.vw_layout().and_then(|v| v.with_editor(|e| e.free_section_name(crate::lang::tr("Sección")))).unwrap_or_default(),
            ..Default::default()
        });
        let mut fields = vec![("Nombre", Value::Text(TextField::new(&s.name))), ("Protegida", Value::Check(s.protected)), ("Oculta", Value::Check(s.hidden)), ("Con contraseña", Value::Check(s.key.is_some()))];
        fields.push(("Ocultarla si se cumple", Value::Text(TextField::new(section_file::shown_condition(&s)))));
        fields.push(("Archivo vinculado", Value::Text(TextField::new(&section_file::shown(&s)))));
        fields.push(("Traer ahora lo que tiene el archivo", Value::Check(false)));
        if before.is_some() {
            fields.push(("Quitar la sección", Value::Check(false)));
        }
        let title = if before.is_some() { "Sección con nombre" } else { "Poner los párrafos elegidos en una sección" };
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new(title, Target::NamedSection(before), fields, tab));
    }
    pub(super) fn accept_sections(&mut self, d: &Dialog) -> Result<(), String> {
        let whole = |i: usize, max: u32| d.text(i).trim().parse::<u32>().ok().filter(|n| (1..=max).contains(n));
        match &d.para {
            Target::Columns(old, shown) => {
                let count = whole(0, MAX_SECTION_COLUMNS as u32).ok_or_else(|| trf!("Las columnas van de 1 a {}", MAX_SECTION_COLUMNS))? as usize;
                let gap = d.length(1, 0. ..=50. * CM)?;
                let widths = if d.text(2) == *shown && old.len() == count {
                    old.clone()
                } else {
                    let t = d.text(2);
                    let v: Option<Vec<f32>> = t.split(';').filter(|x| !x.trim().is_empty()).map(|x| measures::read(x).filter(|w| (0. ..=100. * CM).contains(w))).collect();
                    let v = v.ok_or_else(|| crate::lang::tr("Escribe los anchos así: 5; 8,5").to_string())?;
                    // The last one takes what is left, so it may be missing.
                    if !v.is_empty() && v.len() + 1 < count {
                        return Err(crate::lang::tr("Falta el ancho de alguna columna").into());
                    }
                    v
                };
                let c = ColumnLayout { count, gap, line: d.is_checked(3), widths };
                self.edit_word(|e, s| e.set_column_layout(s, &c));
            }
            Target::NoteLine(old) => {
                let number = |i: usize, max: f32, wrong: &str| {
                    let v = d.text(i).trim().trim_end_matches('%').trim().replace(',', ".").parse::<f32>().ok();
                    v.filter(|v| *v > 0. && *v <= max || d.is_same(i)).ok_or_else(|| crate::lang::tr(wrong).to_string())
                };
                let was = old.unwrap_or(USUAL_LINE);
                let line = if d.is_checked(0) {
                    let width = number(1, 100., "El largo de la línea va del 1 al 100 %")? / 100.;
                    let thickness = number(2, NoteLine::THICKEST, "El grosor de la línea va de 0,25 a 12 pt")?.max(0.25);
                    let color = super::dialog::chosen_color(&d.fields[3].1, Some(was.color)).unwrap_or(0);
                    NoteLine { width, thickness, color, side: d.selected(4).min(2) as i8 - 1 }
                } else {
                    NoteLine::NONE
                };
                let same = if line.thickness > 0. { shown(line.width) == shown(was.width) && shown(line.thickness) == shown(was.thickness) && (line.color, line.side) == (was.color, was.side) } else { was.thickness <= 0. };
                if !same {
                    let line = (line != USUAL_LINE).then_some(line);
                    self.edit_word(|e, s| e.set_note_line(s, line));
                }
            }
            Target::Notes(old, signs) => {
                let new_signs = [4, 9].map(|i| [d.text(i), d.text(i + 1)]);
                let changed = |k: usize| new_signs[k] != signs[k].clone().unwrap_or_default();
                if (0..2).any(|k| changed(k) && signs[k].is_none()) {
                    return Err(crate::lang::tr("Los signos se escriben en cada nota: pon antes una").into());
                }
                let mut new = (**old).clone();
                for (k, n) in new.iter_mut().enumerate() {
                    // A format that is not offered stays unless another one is chosen.
                    let first = k * 6;
                    let i = d.selected(first);
                    if i != 0 || NUMBER_FORMATS.iter().any(|x| x.1 == n.format) {
                        n.format = NUMBER_FORMATS[i.min(NUMBER_FORMATS.len() - 1)].1.into();
                    }
                    if !d.is_same(first + 1) {
                        n.start = whole(first + 1, 9999).ok_or_else(|| crate::lang::tr("Las notas empiezan en un número de 1 a 9999").to_string())?;
                    }
                    n.restart = RESTARTS[d.selected(first + 2).min(2)].1;
                    if k == 0 {
                        n.place = PLACES[d.selected(3).min(2)].1;
                    }
                }
                self.edit_word(|e, s| {
                    e.as_one(|e| {
                        for k in 0..2 {
                            if new[k] != old[k] {
                                e.set_note_numbering(s, k == 1, &new[k])?;
                            }
                            if changed(k) {
                                e.set_note_signs(s, k == 1, &new_signs[k])?;
                            }
                        }
                        Ok(s)
                    })
                });
            }
            Target::NamedSections => {
                let i = d.listed(0).ok_or_else(|| crate::lang::tr("Elige un elemento de la lista").to_string())? as usize;
                let v = self.vw_layout().and_then(|v| v.with_editor(|e| e.named_sections())).unwrap_or_default();
                match i.checked_sub(1).and_then(|i| v.get(i).cloned()) {
                    Some(s) if s.key.is_some() => self.ask_section_key(s),
                    s => self.section_form(s),
                }
            }
            Target::NamedSection(before) => {
                let with_key = d.is_checked(3);
                // The password is of the protection: a new one protects, and without protection there is none.
                let old = before.as_ref().and_then(|b| b.key.clone()).filter(|_| with_key);
                let protected = d.is_checked(1) || with_key && old.is_none();
                let key = old.filter(|_| protected);
                let was = before.clone().unwrap_or_default();
                let (condition, link) = section_file::typed(&d.text(4), &d.text(5), &was)?;
                // Hidden or shown by hand, it no longer depends on the condition it had.
                let condition = condition.filter(|c| d.is_checked(2) == was.hidden || was.condition.as_ref() != Some(c));
                self.comparing.bring = link.is_some() && (d.is_checked(6) || link != was.link);
                let s = NamedSection { name: d.text(0).trim().to_string(), protected, hidden: d.is_checked(2), key, look: was.look, condition, link };
                if s.name.trim().is_empty() {
                    return Err(crate::lang::tr("Escribe un nombre").into());
                }
                let taken = self.vw_layout().and_then(|v| v.with_editor(|e| e.named_sections())).unwrap_or_default();
                let same = |n: &str| before.as_ref().is_some_and(|b| b.name == n);
                if taken.iter().any(|t| t.name == s.name.trim() && !same(&t.name)) {
                    return Err(crate::lang::tr("Ya hay una sección con ese nombre").into());
                }
                let before = before.as_ref().map(|b| b.name.clone());
                match before {
                    Some(n) if d.is_checked(7) => self.edit_word(|e, sel| e.remove_named_section(sel, &n)),
                    before if with_key && s.protected && s.key.is_none() => self.ask_new_section_key(before, s),
                    before => self.put_section(before, &s),
                }
            }
            _ => {
                let i = d.listed(0).ok_or_else(|| crate::lang::tr("Elige una forma").to_string())?;
                let geometry = shapes().nth(i as usize).map_or("rect", |x| x.1);
                self.take_pen(ShapeKind::Preset(geometry));
            }
        }
        Ok(())
    }
}
