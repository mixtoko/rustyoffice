//! Pages turned in the middle of a document, columns of any width, note numbering, whole
//! documents inserted, and every shape there is.
use super::dialog::{Dialog, Listing, Target, Value};
use super::*;
use crate::ui::impress::SHAPE_LIBRARY as LIBRARY;
use document::compare::Task;
use document::edit::{ColumnLayout, NoteNumbering, ShapeKind, MAX_SECTION_COLUMNS, NUMBER_FORMATS};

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
                let [f, g] = [false, true].map(|end| self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.note_numbering(end))).unwrap_or(NoteNumbering { format: "decimal".into(), start: 1 }));
                let kinds = |n: &NoteNumbering| Value::Choose(NUMBER_FORMATS.iter().position(|x| x.1 == n.format).unwrap_or(0), NUMBER_FORMATS.iter().map(|x| x.0.to_string()).collect());
                let fields = vec![("Notas al pie", kinds(&f)), ("Empezar en", text(f.start.to_string())), ("Notas al final", kinds(&g)), ("Empezar en", text(g.start.to_string()))];
                Dialog::new("Numeración de las notas", Target::Notes(Box::new([f, g])), fields, tab)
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
                    let i = d.selected(k * 2);
                    if i != 0 || NUMBER_FORMATS.iter().any(|x| x.1 == n.format) {
                        n.format = NUMBER_FORMATS[i.min(NUMBER_FORMATS.len() - 1)].1.into();
                    }
                    n.start = whole(k * 2 + 1, 9999).ok_or_else(|| crate::lang::tr("Las notas empiezan en un número de 1 a 9999").to_string())?;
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
            _ => {
                let i = d.listed(0).ok_or_else(|| crate::lang::tr("Elige una forma").to_string())?;
                let geometry = shapes().nth(i as usize).map_or("rect", |x| x.1);
                return self.accept_shape(d, ShapeKind::Preset(geometry), 1);
            }
        }
        Ok(())
    }
}
