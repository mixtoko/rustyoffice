//! Styles panel (F11): the document's paragraph and character styles, the ones in use first.
use ooxml::light_sort::LightSort as _;
use super::dialog::{chosen_color, pick_color, Dialog, Target, Value};
use super::*;
use document::edit::{display_name, StyleProps, ParaFormat, StyleInfo};
use document::{Align, LineRule};

pub(super) struct Panel {
    pub from: usize,
    list: Vec<StyleInfo>,
    /// The ones not in use are shown.
    other_ones: bool,
    tab: u64,
}
enum Row {
    Title(&'static str),
    Collapse(usize),
    Style(usize),
}
const ALIGNMENTS: [(&str, Align); 4] = [("Izquierda", Align::Left), ("Centrada", Align::Center), ("Derecha", Align::Right), ("Justificada", Align::Justified)];
const LINE_SPACINGS: [(&str, f32); 5] = [("Sencillo", 1.), ("1,15", 1.15), ("1,5 líneas", 1.5), ("Doble", 2.), ("Triple", 3.)];

impl App {
    pub(in crate::ui) fn toggle_styles(&mut self) {
        if self.writer_layout.styles.take().is_some() {
            return;
        }
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        self.writer_layout.close_right_panel();
        self.writer_layout.styles = Some(Panel { from: 0, list: vec![], other_ones: false, tab: 0 });
        self.refresh_styles_panel();
    }
    pub(super) fn refresh_styles_panel(&mut self) {
        let id = self.layout_tab();
        let mut l = self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.list_styles())).unwrap_or_default();
        // In use first; paragraphs before characters, and then by name.
        l.light_sort_by_key(|x| (x.uses == 0 && !x.default, x.character, x.data.name.to_lowercase()));
        if let Some(p) = &mut self.writer_layout.styles {
            (p.list, p.tab) = (l, id);
        }
    }
    fn style_rows(p: &Panel) -> Vec<Row> {
        let in_use = |x: &StyleInfo| x.uses > 0 || x.default;
        let mut v = vec![Row::Title("En uso")];
        v.extend(p.list.iter().enumerate().filter(|x| in_use(x.1)).map(|x| Row::Style(x.0)));
        let n = p.list.iter().filter(|x| !in_use(x)).count();
        if n > 0 {
            v.push(Row::Collapse(n));
            if p.other_ones {
                v.extend(p.list.iter().enumerate().filter(|x| !in_use(x.1)).map(|x| Row::Style(x.0)));
            }
        }
        v
    }
    pub(in crate::ui) fn paint_styles(&mut self, o: &mut Vec<Command>, c: Rect, t: &Theme) {
        if self.writer_layout.styles.as_ref().is_some_and(|p| p.tab != self.layout_tab()) {
            self.refresh_styles_panel();
        }
        self.panel_header(o, c, "Estilos", Am::Styles, t);
        let Some(p) = self.writer_layout.styles.take() else { return };
        let current = self.vw_layout().and_then(|v| {
            let s = v.cursor_pos()?;
            v.with_editor(|e| e.paragraph(s.p).map(|p| p.prop.style.to_string())).flatten()
        });
        if self.vw_layout().is_some_and(|v| v.in_background()) {
            self.label(o, "Actualizando…", c[0] + 80., c[1] + 16., 12., t.muted, false);
        }
        let mut y = c[1] + 32.;
        self.button(o, "Nuevo desde la selección…", c[0] + 6., y, 26., Action::WriterLayout(Am::NewStyle), t);
        y += 30.;
        self.button(o, "Actualizar desde la selección", c[0] + 6., y, 26., Action::WriterLayout(Am::Tool(super::tools::Tool::UpdateStyle)), t);
        y += 30.;
        self.button(o, "Cargar de un archivo…", c[0] + 6., y, 26., Action::WriterLayout(Am::Tool(super::tools::Tool::LoadStyles)), t);
        y += 32.;
        o.push(Command::Rect { x: c[0], y, w: c[2], h: 1. / self.e, color: t.line });
        let rows = Self::style_rows(&p);
        let fit = ((c[1] + c[3] - y) / ROW_H).floor().max(1.) as usize;
        let from = p.from.min(rows.len().saturating_sub(fit));
        for f in rows.iter().skip(from).take(fit) {
            let r = [c[0] + 2., y, c[2] - 4., ROW_H];
            let over = inside(r, self.mouse.0, self.mouse.1);
            match f {
                Row::Title(s) => {
                    self.label(o, s, c[0] + 12., y + ROW_H / 2., 12., t.muted, false);
                }
                Row::Collapse(n) => {
                    if over {
                        o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.over });
                    }
                    let s = trf!("{} Otros estilos ({})", if p.other_ones { "▾" } else { "▸" }, n);
                    self.label(o, &s, c[0] + 12., y + ROW_H / 2., 12., t.muted, false);
                    self.areas.push((r, Action::WriterLayout(Am::Others)));
                }
                Row::Style(i) => {
                    let e = &p.list[*i];
                    let es = current.as_deref().is_some_and(|a| a == e.id || a.is_empty() && e.default && !e.character);
                    if es {
                        o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.active_header });
                    } else if over {
                        o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.over });
                    }
                    self.label(o, if e.character { "a" } else { "¶" }, c[0] + 12., y + ROW_H / 2., 12., t.muted, false);
                    let buttons = if over { if e.own { 48. } else { 26. } } else { 0. };
                    let name = display_name(&e.data.name);
                    let count = if e.uses > 0 { format!("{}", e.uses) } else { String::new() };
                    let wc = if count.is_empty() { 0. } else { self.width(&count, 12., false) + 8. };
                    self.clipped(o, &name, c[0] + 28., y + ROW_H / 2., c[2] - 36. - buttons - wc, SIZE, t.text);
                    if !count.is_empty() {
                        self.label(o, &count, c[0] + c[2] - 8. - buttons - wc + 4., y + ROW_H / 2., 12., t.muted, false);
                    }
                    self.areas.push((r, Action::WriterLayout(Am::Apply(*i as u16))));
                    if over {
                        let mut bx = c[0] + c[2] - 6. - buttons;
                        for (s, a) in [("✎", Am::Modify(*i as u16)), ("×", Am::Backspace(*i as u16))].into_iter().take(if e.own { 2 } else { 1 }) {
                            let b = [bx, y + 1., 22., ROW_H - 2.];
                            if inside(b, self.mouse.0, self.mouse.1) {
                                o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.line });
                            }
                            self.label(o, s, b[0] + 11., b[1] + b[3] / 2., SIZE, t.text, true);
                            self.areas.push((b, Action::WriterLayout(a)));
                            bx += 24.;
                        }
                    }
                }
            }
            y += ROW_H;
        }
        self.writer_layout.styles = Some(Panel { from, ..p });
    }
    pub(in crate::ui) fn styles_cmd(&mut self, a: Am) {
        let Some(p) = &mut self.writer_layout.styles else { return };
        let selected = match a {
            Am::Apply(i) | Am::Backspace(i) | Am::Modify(i) => p.list.get(i as usize).cloned(),
            _ => None,
        };
        let info = |_: u16| selected.clone();
        match a {
            Am::Others => p.other_ones = !p.other_ones,
            Am::Apply(i) => {
                let Some(e) = info(i) else { return };
                if e.character {
                    self.edit_word(|ed, s| ed.char_style(s, Some(&e.id)));
                } else {
                    let f = ParaFormat::Style(e.id.clone());
                    self.edit_word(|ed, s| ed.paragraphs_with(s, &f));
                }
                if let Some(v) = self.vw_layout() {
                    v.refresh_styles();
                }
                self.refresh_styles_panel();
            }
            Am::Backspace(i) => {
                let Some(e) = info(i) else { return };
                if self.edit_in_background(|ed, s| ed.delete_style(s, &e.id)) {
                    self.refresh_styles_panel();
                }
            }
            Am::NewStyle => {
                let d = Dialog::new("Nuevo estilo desde la selección", Target::NewStyle, vec![("Nombre", Value::Text(TextField::new("Mi estilo"))), ("Tipo", Value::Choose(0, vec!["Párrafo".into(), "Carácter".into()]))], self.layout_tab());
                self.open_layout_dialog(d);
            }
            Am::Modify(i) => {
                let Some(e) = info(i) else { return };
                let d = self.style_dialog(&e);
                self.open_layout_dialog(d);
            }
            _ => {}
        }
    }
    /// The style of what has none, as the panel or the document say.
    pub(super) fn default_style(&mut self) -> Option<String> {
        self.vw_layout()?.with_editor_mut(|e| e.list_styles().into_iter().find(|s| s.default && !s.character).map(|s| s.id)).flatten()
    }
    fn style_dialog(&self, e: &StyleInfo) -> Dialog {
        let x = &e.data;
        // Bases and following styles: the others of the same kind.
        let other_ones: Vec<&StyleInfo> = self.writer_layout.styles.iter().flat_map(|p| &p.list).filter(|o| o.character == e.character && o.id != e.id && !o.id.starts_with('+')).collect();
        let mut bases = vec!["(ninguno)".to_string()];
        bases.extend(other_ones.iter().map(|o| display_name(&o.data.name)));
        let bi = other_ones.iter().position(|o| o.id == x.based).map_or(0, |i| i + 1);
        let mut v = vec![
            ("Nombre", Value::Text(TextField::new(&display_name(&x.name)))),
            ("Fuente", Value::Combo(TextField::new(&x.font), picker::Kind::Font)),
            ("Tamaño (pt)", Value::Combo(TextField::new(&format!("{}", x.size).replace('.', ",")), picker::Kind::Size)),
            ("Color", pick_color(x.color)),
            ("Negrita", Value::Check(x.bold)),
            ("Cursiva", Value::Check(x.italic)),
            ("Basado en", Value::Choose(bi, bases)),
        ];
        if !e.character {
            let ai = ALIGNMENTS.iter().position(|a| a.1 == x.align).unwrap_or(0);
            let mut lines: Vec<String> = LINE_SPACINGS.iter().map(|l| l.0.to_string()).collect();
            let li = match x.line_spacing {
                LineRule::Multiple(m) => LINE_SPACINGS.iter().position(|l| (l.1 - m).abs() < 0.01),
                _ => None,
            }
            .unwrap_or_else(|| {
                lines.push(match x.line_spacing {
                    LineRule::Multiple(m) => format!("{m:.2} veces").replace('.', ","),
                    LineRule::AtLeast(p) => format!("Mínimo {p} pt"),
                    LineRule::Exact(p) => format!("Exacto {p} pt"),
                });
                lines.len() - 1
            });
            let mut next = vec!["(el mismo)".to_string()];
            next.extend(other_ones.iter().map(|o| display_name(&o.data.name)));
            let on = other_ones.iter().position(|o| o.id == x.next).map_or(0, |i| i + 1);
            v.extend([
                ("Alineación", Value::Choose(ai, ALIGNMENTS.iter().map(|a| a.0.to_string()).collect())),
                ("Sangría izquierda (cm)", Value::Text(TextField::new(&cm(x.left)))),
                ("Sangría derecha (cm)", Value::Text(TextField::new(&cm(x.right)))),
                ("Primera línea (cm)", Value::Text(TextField::new(&cm(x.first_line)))),
                ("Espacio antes (pt)", Value::Text(TextField::new(&format!("{}", x.before).replace('.', ",")))),
                ("Espacio después (pt)", Value::Text(TextField::new(&format!("{}", x.after).replace('.', ",")))),
                ("Interlineado", Value::Choose(li, lines)),
                ("Estilo siguiente", Value::Choose(on, next)),
            ]);
        }
        Dialog::new(&trf!("Modificar el estilo «{}»", display_name(&x.name)), Target::ModifyStyle(e.id.clone(), e.character), v, self.layout_tab())
    }
    pub(super) fn accept_style(&mut self, d: &Dialog) -> Result<(), String> {
        match &d.para {
            Target::NewStyle => {
                let n = d.text(0).trim().to_string();
                if n.is_empty() {
                    return Err("Pon un nombre al estilo".into());
                }
                let character = d.selected(1) == 1;
                if self.writer_layout.styles.iter().flat_map(|p| &p.list).any(|x| display_name(&x.data.name).eq_ignore_ascii_case(&n)) {
                    return Err("Ya hay un estilo con ese nombre".into());
                }
                self.edit_word(|e, s| e.new_style(s, &n, character).map(|r| r.0));
            }
            Target::ModifyStyle(id, character) => {
                let Some(before) = self.writer_layout.styles.iter().flat_map(|p| &p.list).find(|x| &x.id == id).map(|x| x.data.clone()) else { return Ok(()) };
                let other_ones: Vec<String> = self.writer_layout.styles.iter().flat_map(|p| &p.list).filter(|o| o.character == *character && &o.id != id && !o.id.starts_with('+')).map(|o| o.id.clone()).collect();
                let num = |i: usize, what: &str| number(&d.text(i)).ok_or(trf!("{}: escribe un número", crate::lang::tr(what)));
                let name = d.text(0).trim().to_string();
                if name.is_empty() {
                    return Err("El estilo necesita un nombre".into());
                }
                let font = Some(d.text(1).trim().to_string()).filter(|f| !f.is_empty()).unwrap_or(before.font.clone());
                let size = num(2, "Tamaño")?;
                if !(1. ..=1638.).contains(&size) {
                    return Err("El tamaño va de 1 a 1638 puntos".into());
                }
                let mut n = StyleProps {
                    // The visible name stays as it was if it was only translated here.
                    name: if name == display_name(&before.name) { before.name.clone() } else { name },
                    font,
                    size,
                    color: chosen_color(&d.fields[3].1, before.color),
                    bold: d.is_checked(4),
                    italic: d.is_checked(5),
                    based: d.selected(6).checked_sub(1).and_then(|i| other_ones.get(i).cloned()).unwrap_or_default(),
                    ..before.clone()
                };
                if !character {
                    n.align = ALIGNMENTS.get(d.selected(7)).map_or(before.align, |a| a.1);
                    n.left = num(8, "Sangría izquierda")? * CM;
                    n.right = num(9, "Sangría derecha")? * CM;
                    n.first_line = num(10, "Primera línea")? * CM;
                    n.before = num(11, "Espacio antes")?.max(0.);
                    n.after = num(12, "Espacio después")?.max(0.);
                    n.line_spacing = LINE_SPACINGS.get(d.selected(13)).map_or(before.line_spacing, |l| LineRule::Multiple(l.1));
                    n.next = d.selected(14).checked_sub(1).and_then(|i| other_ones.get(i).cloned()).unwrap_or_default();
                }
                if n == before {
                    return Ok(());
                }
                let id = id.clone();
                // Used all over the document: the visible pages first, the rest in another thread.
                if !self.edit_in_background(|e, s| e.modify_style(s, &id, &n)) {
                    let e = self.tabs.get_mut(self.current).and_then(|p| p.note.take()).unwrap_or_default();
                    return Err(e);
                }
            }
            _ => {}
        }
        if let Some(v) = self.vw_layout() {
            v.refresh_styles();
        }
        self.refresh_styles_panel();
        Ok(())
    }
}

#[cfg(test)]
impl App {
    pub(super) fn style_names(&self) -> Vec<(String, usize)> {
        self.writer_layout.styles.iter().flat_map(|p| &p.list).map(|x| (display_name(&x.data.name), x.uses)).collect()
    }
}

