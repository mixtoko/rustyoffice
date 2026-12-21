//! Pages turned in the middle of a document, columns of any width, note numbering, whole
//! documents inserted, and every shape there is.
use super::dialog::{Dialog, Listing, Target, Value};
use super::*;
use crate::ui::impress::SHAPE_LIBRARY as LIBRARY;
use document::compare::Task;
use document::{NamedSection, NotePlace, NoteRestart};
use document::edit::{ColumnLayout, NoteNumbering, ShapeKind, MAX_SECTION_COLUMNS, NUMBER_FORMATS};

const RESTARTS: [(&str, NoteRestart); 3] = [("Seguida en todo el documento", NoteRestart::Never), ("Empieza en cada sección", NoteRestart::Section), ("Empieza en cada página", NoteRestart::Page)];
const PLACES: [(&str, NotePlace); 3] = [("Al pie de la página", NotePlace::Foot), ("Debajo del texto", NotePlace::Beneath), ("Al final del documento", NotePlace::End)];

fn shapes() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    LIBRARY.iter().flat_map(|g| g.1)
}

impl App {
    pub(super) fn sections_cmd(&mut self, a: Am) -> Option<WindowCommand> {
        if a == Am::InsertDocument {
            return self.ask_compare(Task::Insert);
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
                    "Columnas",
                    Target::Columns(c.widths, widths.clone()),
                    vec![("Columnas", text(c.count.to_string())), ("Separación (cm)", text(cm(c.gap))), ("Anchos (cm), separados por ; (vacío: iguales)", text(widths)), ("Línea entre columnas", Value::Check(c.line))],
                    tab,
                )
            }
            Am::NotesDialog => {
                let [f, g] = [false, true].map(|end| self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.note_numbering(end))).unwrap_or_default());
                let kinds = |n: &NoteNumbering| Value::Choose(NUMBER_FORMATS.iter().position(|x| x.1 == n.format).unwrap_or(0), NUMBER_FORMATS.iter().map(|x| x.0.to_string()).collect());
                let restart = |n: &NoteNumbering, k: usize| Value::Choose(RESTARTS[..k].iter().position(|x| x.1 == n.restart).unwrap_or(0), RESTARTS[..k].iter().map(|x| x.0.to_string()).collect());
                let place = Value::Choose(PLACES.iter().position(|x| x.1 == f.place).unwrap_or(0), PLACES.iter().map(|x| x.0.to_string()).collect());
                let fields = vec![
                    ("Notas al pie", kinds(&f)),
                    ("Empezar en", text(f.start.to_string())),
                    ("Se cuentan", restart(&f, 3)),
                    ("Dónde van", place),
                    ("Notas al final", kinds(&g)),
                    ("Empezar en", text(g.start.to_string())),
                    ("Se cuentan", restart(&g, 2)),
                ];
                Dialog::new("Numeración de las notas", Target::Notes(Box::new([f, g])), fields, tab)
            }
            Am::NamedSections => {
                let (v, at) = self.vw_layout().and_then(|v| v.with_editor(|e| (e.named_sections(), e.named_section_at(s.1.p))))?;
                if v.is_empty() {
                    self.section_form(None);
                    return None;
                }
                let line = |s: &NamedSection| {
                    let state: Vec<&str> = [(s.hidden, "oculta"), (s.protected, "protegida")].into_iter().filter(|x| x.0).map(|x| crate::lang::tr(x.1)).collect();
                    if state.is_empty() { s.name.clone() } else { format!("{} ({})", s.name, state.join(", ")) }
                };
                let items = std::iter::once((0, crate::lang::tr("Sección nueva…").to_string())).chain(v.iter().enumerate().map(|(i, s)| (i as u32 + 1, line(s)))).collect();
                let mut l = Listing::new(items);
                l.sel = at.and_then(|a| v.iter().position(|s| s.name == a.name)).map_or(0, |i| i + 1);
                Dialog::new("Secciones con nombre", Target::NamedSections, vec![("Buscar", Value::List(l))], tab)
            }
            _ => {
                let items = shapes().enumerate().map(|(i, x)| (i as u32, crate::lang::tr(x.0).to_string())).collect();
                let mut fields = vec![("Forma", Value::List(Listing::new(items)))];
                fields.extend(Self::shape_fields(false, false));
                Dialog::new("Insertar una forma", Target::AnyShape, fields, tab)
            }
        };
        self.open_layout_dialog(d);
        None
    }
    /// To put the selection in a section, or to change one.
    fn section_form(&mut self, before: Option<NamedSection>) {
        let s = before.clone().unwrap_or_else(|| NamedSection {
            name: self.vw_layout().and_then(|v| v.with_editor(|e| e.free_section_name(crate::lang::tr("Sección")))).unwrap_or_default(),
            ..Default::default()
        });
        let mut fields = vec![("Nombre", Value::Text(TextField::new(&s.name))), ("Protegida: su texto no se puede cambiar", Value::Check(s.protected)), ("Oculta", Value::Check(s.hidden))];
        if before.is_some() {
            fields.push(("Quitar la sección y dejar su texto", Value::Check(false)));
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
                let gap = number(&d.text(1)).filter(|g| (0. ..=50.).contains(g)).ok_or_else(|| crate::lang::tr("La separación va de 0 a 50 cm").to_string())? * CM;
                let widths = if d.text(2) == *shown && old.len() == count {
                    old.clone()
                } else {
                    let t = d.text(2);
                    let v: Option<Vec<f32>> = t.split(';').filter(|x| !x.trim().is_empty()).map(|x| number(x).map(|w| w * CM)).collect();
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
            Target::Notes(old) => {
                let mut new = (**old).clone();
                for (k, n) in new.iter_mut().enumerate() {
                    // A format that is not offered stays unless another one is chosen.
                    let first = k * 4;
                    let i = d.selected(first);
                    if i != 0 || NUMBER_FORMATS.iter().any(|x| x.1 == n.format) {
                        n.format = NUMBER_FORMATS[i.min(NUMBER_FORMATS.len() - 1)].1.into();
                    }
                    n.start = whole(first + 1, 9999).ok_or_else(|| crate::lang::tr("Las notas empiezan en un número de 1 a 9999").to_string())?;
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
                        }
                        Ok(s)
                    })
                });
            }
            Target::NamedSections => {
                let i = d.listed(0).ok_or_else(|| crate::lang::tr("Elige un elemento de la lista").to_string())? as usize;
                let v = self.vw_layout().and_then(|v| v.with_editor(|e| e.named_sections())).unwrap_or_default();
                self.section_form(i.checked_sub(1).and_then(|i| v.get(i).cloned()));
            }
            Target::NamedSection(before) => {
                let s = NamedSection { name: d.text(0), protected: d.is_checked(1), hidden: d.is_checked(2) };
                if s.name.trim().is_empty() {
                    return Err(crate::lang::tr("Escribe un nombre").into());
                }
                let taken = self.vw_layout().and_then(|v| v.with_editor(|e| e.named_sections())).unwrap_or_default();
                let same = |n: &str| before.as_ref().is_some_and(|b| b.name == n);
                if taken.iter().any(|t| t.name == s.name.trim() && !same(&t.name)) {
                    return Err(crate::lang::tr("Ya hay una sección con ese nombre").into());
                }
                match before.as_ref().map(|b| b.name.clone()) {
                    Some(n) if d.is_checked(3) => self.edit_word(|e, sel| e.remove_named_section(sel, &n)),
                    Some(n) => self.edit_word(|e, sel| e.change_named_section(sel, &n, &s)),
                    None => self.edit_word(|e, sel| e.insert_named_section(sel, &s)),
                };
            }
            _ => {
                let i = d.listed(0).ok_or_else(|| crate::lang::tr("Elige una forma").to_string())?;
                let geometry = shapes().nth(i as usize).map_or("rect", |x| x.1);
                return self.accept_shape(d, ShapeKind::Preset(geometry), 1);
            }
        }
        Ok(())
    }
}
