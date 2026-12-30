//! Comments and hyperlinks of a cell: menu, dialogs and always-visible notes.
use super::*;
use super::super::shared::threads::Place;
use crate::file_link::seen;
use ::spreadsheet::{letters, Range};

/// Rows of the field for a comment.
const LINES: usize = 8;
const MAX_NOTES: usize = 40;

/// Standalone menu commands, with no dialog.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum Cmd {
    DeleteNote,
    ShowNote(bool),
    /// Resolves the comment of the cell, or opens it again.
    Resolve,
    RemoveLink,
}

struct Note {
    sheet: usize,
    cell: (u32, u32),
    before: String,
}
struct Hyperlink {
    sheet: usize,
    cell: (u32, u32),
    existing: bool,
    text: String,
    target: String,
    tip: String,
}

fn name(c: (u32, u32)) -> String {
    format!("{}{}", letters(c.1), c.0 + 1)
}

impl App {
    /// Entries of a cell's menu for its comment and its link.
    pub(in super::super) fn note_options(&mut self, v: &mut Vec<bar::Choice>) {
        let Some((_, _, p)) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let opener = |a: Open| Action::Dialog(Act::Open(a));
        let cmd = |a: Cmd| Action::Dialog(Act::Do(a));
        if h.comments.contains_key(&p) {
            let show = h.visible_notes.contains(&p);
            let of_thread = h.threads.get(&p).map(|t| t.done);
            if of_thread.is_some() {
                v.extend([op("Responder al comentario…", "", opener(Open::Reply)), op(if of_thread == Some(true) { "Reabrir" } else { "Resolver" }, "", cmd(Cmd::Resolve))]);
            }
            v.extend([op("Editar comentario…", "Ctrl+Alt+C", opener(if of_thread.is_some() { Open::Thread } else { Open::Note })), op(if show { "Ocultar comentario" } else { "Mostrar comentario" }, "", cmd(Cmd::ShowNote(!show))), op("Borrar comentario", "", cmd(Cmd::DeleteNote))]);
        } else {
            v.extend([op("Insertar comentario…", "Ctrl+Alt+C", opener(Open::Thread)), op("Insertar nota…", "Mayús+F2", opener(Open::Note))]);
        }
        if h.link(p.0, p.1).is_some() {
            v.extend([op("Editar hipervínculo…", "Ctrl+Alt+K", opener(Open::Link)), op("Copiar la dirección del enlace", "", Action::Herr(tools::Hr::CopyLink)), op("Quitar hipervínculo", "", cmd(Cmd::RemoveLink))]);
        } else {
            v.push(op("Insertar hipervínculo…", "Ctrl+Alt+K", opener(Open::Link)));
        }
    }
    /// Where the link of the active cell goes; a mail address, as it is read.
    pub(in super::super) fn cell_link_address(&mut self) -> Option<String> {
        let (_, _, p) = self.active()?;
        let h = self.sheet_view()?.sheet()?;
        h.link(p.0, p.1).map(|d| d.strip_prefix("mailto:").unwrap_or(d).to_string())
    }
    /// Sheet shortcuts that open dialogs.
    pub(in super::super) fn sheet_shortcut(&mut self, k: Key, m: Mods) -> bool {
        match k {
            Key::Char('1') if m.ctrl && !m.alt => self.open_format(0),
            // Ctrl+K is italic, as in Calc and Excel in Spanish.
            Key::Char('k') if m.ctrl && m.alt => self.open_link(),
            Key::Char('c') if m.ctrl && m.alt => self.open_thread(false),
            _ => return false,
        }
        true
    }
    pub(super) fn cell_op(&mut self, a: Cmd) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, _, p)) = self.active() else { return };
        match a {
            Cmd::DeleteNote => self.edit(|e, v| e.set_comment(&mut v.workbook, sheet, p, None)),
            Cmd::ShowNote(on) => self.edit(|e, v| e.show_comment(&mut v.workbook, sheet, p, on)),
            Cmd::Resolve => return self.resolve_talk(Place::Cell(sheet, p)),
            Cmd::RemoveLink => return self.quick(super::super::calc_quick::Quick::ClearLinks),
        };
    }
    /// The comment of the cell with its answers. A note is a note, and where there is nothing it is a new one.
    pub(super) fn open_thread(&mut self, reply: bool) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, _, p)) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        if h.forbids(::spreadsheet::protection::Permission::Objects) {
            return self.warn("La hoja está protegida");
        }
        if !h.threads.contains_key(&p) && h.comments.contains_key(&p) {
            return self.open_note();
        }
        match reply {
            true => self.open_reply(Place::Cell(sheet, p)),
            false => self.open_talk(Place::Cell(sheet, p)),
        }
    }
    pub(super) fn open_note(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, _, p)) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        if h.forbids(::spreadsheet::protection::Permission::Objects) {
            return self.warn("La hoja está protegida");
        }
        if h.threads.contains_key(&p) {
            return self.open_talk(Place::Cell(sheet, p));
        }
        let before = h.comments.get(&p).cloned().unwrap_or_default();
        // One that is seen is written there.
        if self.pinned.iter().any(|n| n.1 == p) && self.write_note(sheet, p, None) {
            return;
        }
        self.open_dialog(Box::new(Note { sheet, cell: p, before: before.clone() }), vec![], 1);
        // To go on writing: chosen, what there was would go with the first letter.
        if let Some(d) = &mut self.dialog {
            d.set(1, &before);
        }
    }
    pub(super) fn open_link(&mut self) {
        self.open_link_at(2);
    }
    /// With the cursor in the text (1) or in the address (2).
    pub(in super::super) fn open_link_at(&mut self, field: u8) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, _, p)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        if h.forbids(::spreadsheet::protection::Permission::InsertHyperlinks) {
            return self.warn("La hoja está protegida");
        }
        let (target, tip) = h.link_at(p.0, p.1).map_or((None, String::new()), |x| (Some(x.target.clone()), x.tip.clone()));
        let text = v.workbook.visible(&h, p.0, p.1);
        let d = Hyperlink { sheet, cell: p, existing: target.is_some(), text: text.clone(), target: target.clone().unwrap_or_default(), tip: tip.clone() };
        self.open_dialog(Box::new(d), vec![(1, text), (2, target.as_deref().map(seen).unwrap_or_default()), (3, tip)], field);
    }
    /// Notes that are always shown, next to their cell.
    pub(in super::super) fn paint_pinned_comments(&mut self, o: &mut Vec<Command>, t: &Theme) {
        self.pinned.clear();
        let written = self.note_in_place();
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet().filter(|h| !h.visible_notes.is_empty()) else { return };
        let body = v.cells_area();
        let mut notes = vec![];
        // Only those of the visible cells.
        for p in h.visible_notes.iter().take(10_000) {
            let b = v.bbox(h.merged_at(p.0, p.1).unwrap_or(Range::single(p.0, p.1)));
            if b[0] + b[2] < body[0] || b[1] + b[3] < body[1] || b[0] > body[0] + body[2] || b[1] > body[1] + body[3] {
                continue;
            }
            if let Some(s) = v.comment_of(&h, *p) {
                notes.push((v.note_corner(*p), *p, s));
            }
            if notes.len() >= MAX_NOTES {
                break;
            }
        }
        if notes.is_empty() {
            return;
        }
        o.push(Command::Clip { x: body[0], y: body[1], w: body[2], h: body[3] });
        for ((x, y, left), p, s) in notes {
            let v = self.lines(&s, 200., SIZE, 8);
            let w = v.iter().map(|l| self.raw_width(l, SIZE, false)).fold(0f32, f32::max).min(200.) + 16.;
            let hh = v.len() as f32 * 18. + 10.;
            let (cell, end) = if left { (x + 14., x) } else { (x - 14., x) };
            let x = if left { x - w } else { x };
            o.push(Command::Line { x0: cell, y0: y + 6., x1: end, y1: y + 8., thickness: 1., color: 0x404040, dash: render::Dash::Solid });
            self.pinned.push(([x, y, w, hh], p));
            if written == Some(p) {
                continue;
            }
            o.push(Command::Overlay { x: x + 2., y: y + 3., w, h: hh, color: 0, alpha: 0.15 });
            o.push(Command::Rect { x, y, w, h: hh, color: if self.dark { t.bar } else { 0xFFFFE1 } });
            o.extend(render::frame(x, y, w, hh, 1., if self.dark { t.line } else { 0x808080 }));
            for (i, l) in v.iter().enumerate() {
                self.raw_clipped(o, l, x + 8., y + 14. + i as f32 * 18., w - 12., SIZE, t.text);
            }
        }
        o.push(Command::EndClip);
    }
}

impl Content for Note {
    fn title(&self) -> String {
        trf!("Comentario de {}", name(self.cell))
    }
    fn width(&self) -> f32 {
        440.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Lines { id: 1, width: 400., rows: LINES }], vec![Control::Muted("Intro empieza otra línea y Ctrl+Intro acepta. Sin texto, se borra.".into())]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let s = d.text(1).trim_end().to_string();
        if s == self.before.trim_end() {
            return Ok(());
        }
        let (sheet, p) = (self.sheet, self.cell);
        let t = (!s.trim().is_empty()).then_some(s);
        app.edit(|e, w| e.set_comment(&mut w.workbook, sheet, p, t)).ok_or_else(|| conditional::note(app))
    }
}

impl App {
    /// What is stored for a link that has been typed. One to a file that would never be opened is not taken.
    pub(in super::super) fn link_target(&self, typed: &str) -> Result<String, String> {
        use crate::file_link::{check, Refusal};
        // A sheet of the workbook or a cell of one, also without the «#», as Excel asks for them.
        let inside = self.tabs.get(self.current).and_then(|t| if let View::Sheet(v) = &t.view { v.workbook.place_named(typed) } else { None });
        let t = match inside {
            Some(x) => x,
            None => ::spreadsheet::links::is_valid_target(typed)?,
        };
        if ::spreadsheet::links::is_file(&t) {
            match check(&t, self.folder().as_deref()) {
                // It can be there another day.
                Ok(_) | Err(Refusal::Missing | Refusal::NoFolder) => {}
                Err(e) => return Err(e.message().into()),
            }
            return Ok(crate::file_link::written(&t, ""));
        }
        Ok(t)
    }
}

impl Content for Hyperlink {
    fn title(&self) -> String {
        trf!("Hipervínculo de {}", name(self.cell))
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let rot = |s: &str| Control::Label(s.into());
        let mut f = vec![
            vec![rot("Texto"), Control::TextField { id: 1, width: 360. }],
            vec![rot("Dirección"), Control::TextField { id: 2, width: 270. }, Control::Button { id: 21, text: "Archivo…".into() }],
            vec![rot("Ayuda al pasar el ratón"), Control::TextField { id: 3, width: 360. }],
            vec![Control::Muted("Una web (https://…), un correo (ana@…), un archivo o un sitio del libro (#Hoja2!A1).".into())],
            vec![Control::Muted("En la hoja se abre con Ctrl+clic.".into())],
        ];
        if self.existing {
            f.push(vec![Control::Button { id: 20, text: "Quitar el hipervínculo".into() }]);
        }
        f
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        if a == Act::Button(21) {
            app.ask_dialog_file();
        }
        if a == Act::Button(20) {
            let (sheet, p) = (self.sheet, self.cell);
            if app.edit(|e, w| e.clear_links(&mut w.workbook, sheet, &[Range::single(p.0, p.1)])).is_some() {
                d.close = true;
            } else {
                d.note = Some(conditional::note(app));
            }
        }
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        if let Ok(p) = x.downcast::<std::path::PathBuf>() {
            d.set(2, &seen(&crate::ui::impress::action::file_address(&p, app.folder().as_deref())));
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let tip: String = d.text(3).trim().chars().take(255).collect();
        let same = self.existing && d.text(2) == seen(&self.target);
        if same && d.text(1) == self.text && tip == self.tip.trim() {
            return Ok(());
        }
        // Only what is written now: one that came with the document stays, whatever it is.
        let target = if same { self.target.clone() } else { app.link_target(d.text(2))? };
        let t = d.text(1).trim().to_string();
        // With no text, the cell shows the address.
        let text = match (t.is_empty(), self.text.is_empty()) {
            (true, true) => Some(target.trim_start_matches("mailto:").replace("%20", " ")),
            (false, _) if t != self.text => Some(t),
            _ => None,
        };
        let (sheet, p) = (self.sheet, self.cell);
        app.edit(|e, w| e.link_with_tip(&mut w.workbook, sheet, p, Some(target), text, tip)).ok_or_else(|| conditional::note(app))
    }
}
