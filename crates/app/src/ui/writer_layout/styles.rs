//! Styles panel (F11): the document's paragraph and character styles, the ones in use first.
use ooxml::light_sort::LightSort as _;
use super::dialog::{Dialog, Target, Value};
use super::*;
use document::edit::{CharFormat, ParaChange, ParaFormat, StyleInfo};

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

/// Its name in the language of the interface.
pub(in crate::ui) fn shown(e: &StyleInfo) -> String {
    crate::lang::style_name(&e.data.name, e.own)
}

impl Panel {
    pub(super) fn style(&self, i: u16) -> Option<&StyleInfo> {
        self.list.get(i as usize)
    }
}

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
    /// The panel, if it is open.
    pub(in crate::ui) fn refresh_styles_panel(&mut self) {
        if self.writer_layout.styles.is_none() {
            return;
        }
        let id = self.layout_tab();
        let mut l = self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.list_styles())).unwrap_or_default();
        // In use first; paragraphs before characters, and then by name.
        l.light_sort_by_key(|x| (x.uses == 0 && !x.default, x.character, shown(x).to_lowercase()));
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
                    let name = shown(e);
                    let count = if e.uses > 0 { format!("{}", e.uses) } else { String::new() };
                    let wc = if count.is_empty() { 0. } else { self.width(&count, 12., false) + 8. };
                    self.raw_clipped(o, &name, c[0] + 28., y + ROW_H / 2., c[2] - 36. - buttons - wc, SIZE, t.text);
                    if !count.is_empty() {
                        self.label(o, &count, c[0] + c[2] - 8. - buttons - wc + 4., y + ROW_H / 2., 12., t.muted, false);
                    }
                    access::named(r, &name);
                    access::row(r, es);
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
                self.style_dialog(&e);
            }
            _ => {}
        }
    }
    /// The style of what has none, as the panel or the document say.
    pub(super) fn default_style(&mut self) -> Option<String> {
        self.vw_layout()?.with_editor_mut(|e| e.list_styles().into_iter().find(|s| s.default && !s.character).map(|s| s.id)).flatten()
    }
    /// What the right button offers on a style of the ribbon.
    pub(in crate::ui) fn shown_style_options(i: u16) -> [bar::Choice; 3] {
        [
            op("Modificar el estilo…", "", Action::WriterLayout(Am::ShownStyle(i, false))),
            op("Actualizar el estilo con la selección", "", Action::WriterLayout(Am::ShownStyle(i, true))),
            op("Todos los estilos", "", Action::WriterLayout(Am::Styles)),
        ]
    }
    pub(super) fn shown_style(&mut self, i: usize, update: bool) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some((id, list)) = self.vw_layout().and_then(|v| Some((v.style(i)?, v.with_editor_mut(|e| e.list_styles())?))) else { return };
        if update {
            if self.edit_in_background(|e, s| e.update_style(s, &id)) {
                if let Some(v) = self.vw_layout() {
                    v.refresh_styles();
                }
                self.refresh_styles_panel();
            }
            return;
        }
        let Some(e) = list.iter().find(|x| x.id == id) else { return };
        let others = list.iter().filter(|o| !o.character && o.id != e.id && !o.id.starts_with('+')).map(|o| (o.id.clone(), shown(o))).collect();
        self.open_style_form(e, others);
    }
    /// Its base and its next style are chosen among the others of the same kind.
    fn style_dialog(&mut self, e: &StyleInfo) {
        let others = self.writer_layout.styles.iter().flat_map(|p| &p.list).filter(|o| o.character == e.character && o.id != e.id && !o.id.starts_with('+')).map(|o| (o.id.clone(), shown(o))).collect();
        self.open_style_form(e, others);
    }
    /// What the dialog of a style says, all over the document.
    pub(in crate::ui) fn change_style(&mut self, id: &str, names: [&str; 3], p: &ParaChange, c: &[CharFormat]) -> Result<(), String> {
        // The visible pages first, the rest in another thread.
        if !self.edit_in_background(|e, s| e.change_style(s, id, names, p, c)) {
            return Err(self.tabs.get_mut(self.current).and_then(|p| p.note.take()).unwrap_or_default());
        }
        if let Some(v) = self.vw_layout() {
            v.refresh_styles();
        }
        self.refresh_styles_panel();
        Ok(())
    }
    pub(super) fn accept_style(&mut self, d: &Dialog) -> Result<(), String> {
        match &d.para {
            Target::NewStyle => {
                let n = d.text(0).trim().to_string();
                if n.is_empty() {
                    return Err("Pon un nombre al estilo".into());
                }
                let character = d.selected(1) == 1;
                if self.writer_layout.styles.iter().flat_map(|p| &p.list).any(|x| shown(x).eq_ignore_ascii_case(&n)) {
                    return Err("Ya hay un estilo con ese nombre".into());
                }
                self.edit_word(|e, s| e.new_style(s, &n, character).map(|r| r.0));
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
        self.writer_layout.styles.iter().flat_map(|p| &p.list).map(|x| (shown(x), x.uses)).collect()
    }
}

