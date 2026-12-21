//! What RustyWriter adds to text editing: track changes, comments in the margin,
//! notes, headers in place, table of contents, links, paragraph, special characters,
//! bookmarks, search options and word count.
use super::*;
use crate::word_view::more::{BalloonView, BALLOON_WIDTH};
use document::edit::{NewField, ParaProps, ParaFormat};
use document::Align;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Extra {
    Nothing,
    ReviewMenu,
    FieldsMenu,
    ColumnsMenu,
    Track,
    ShowChanges,
    /// The change at the cursor: accept or reject.
    Decide(bool),
    DecideAll(bool),
    /// With another version of the document.
    Compare(document::compare::Task),
    NextChange(i8),
    Comment,
    Reply(usize),
    EditComment(usize),
    Resolve(usize),
    DeleteComment(usize),
    /// A margin comment was clicked.
    Balloon(usize),
    /// At the foot of the page (`false`) or at the end.
    Note(bool),
    TextField(u8),
    DifferentFirst,
    Index,
    Link,
    RemoveLink,
    Paragraph,
    SpecialChars,
    ColumnBreak,
    SectionBreak,
    Columns(u8),
    Bookmarks,
    GoToBookmark(u16),
    /// Reference to a bookmark: its text or its page.
    Reference(u16, bool),
    Align(u8),
    Mark(u8),
    Accept,
    Close,
    ExitHeaderFooter,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Comment,
    Reply(usize),
    EditComment(usize),
    Link,
    Paragraph,
    Bookmarks,
}

pub(super) struct Dialog {
    tab: u64,
    what: What,
    fields: Vec<(&'static str, TextField)>,
    marks: Vec<(&'static str, bool)>,
    align: u8,
    focus: usize,
    /// What is not shown but has to be kept.
    background: Option<u32>,
    bookmarks: Vec<String>,
}

#[derive(Default)]
pub(super) struct Writer {
    pub dialog: Option<Dialog>,
    /// Clipboard HTML for the paste that is coming.
    pub html: Option<String>,
    /// Ctrl was held down when clicking.
    pub ctrl: bool,
}

/// Common special characters with their names, to search for them.
pub(super) const SPECIAL_CHARS: &[(char, &str)] = &[
    ('á', "a aguda"), ('é', "e aguda"), ('í', "i aguda"), ('ó', "o aguda"), ('ú', "u aguda"), ('ü', "u diéresis"), ('ñ', "eñe"),
    ('Á', "A aguda mayúscula"), ('É', "E aguda mayúscula"), ('Í', "I aguda mayúscula"), ('Ó', "O aguda mayúscula"), ('Ú', "U aguda mayúscula"), ('Ü', "U diéresis mayúscula"), ('Ñ', "Eñe mayúscula"),
    ('à', "a grave"), ('è', "e grave"), ('ò', "o grave"), ('ç', "ce cedilla"), ('Ç', "Ce cedilla mayúscula"), ('ï', "i diéresis"), ('l', "ele"),
    ('·', "punto volado ele geminada"), ('¿', "abrir interrogación"), ('¡', "abrir exclamación"), ('«', "comillas angulares abrir"), ('»', "comillas angulares cerrar"), ('“', "comillas inglesas abrir"), ('”', "comillas inglesas cerrar"),
    ('‘', "comilla simple abrir"), ('’', "comilla simple cerrar apóstrofo"), ('—', "raya guion largo"), ('–', "semirraya guion medio"), ('…', "puntos suspensivos"), ('•', "viñeta punto"), ('§', "párrafo sección"),
    ('¶', "calderón marca de párrafo"), ('†', "cruz obelisco"), ('‡', "doble cruz"), ('ª', "ordinal femenino"), ('º', "ordinal masculino"), ('°', "grado"), ('′', "prima minuto"),
    ('″', "doble prima segundo"), ('€', "euro"), ('$', "dólar"), ('£', "libra"), ('¥', "yen"), ('¢', "centavo"), ('©', "copyright derechos de autor"),
    ('®', "marca registrada"), ('™', "marca comercial"), ('%', "por ciento"), ('‰', "por mil"), ('±', "más menos"), ('×', "por multiplicación"), ('÷', "dividido división"),
    ('≈', "aproximadamente igual"), ('≠', "distinto no igual"), ('≤', "menor o igual"), ('≥', "mayor o igual"), ('∞', "infinito"), ('√', "raíz cuadrada"), ('∑', "sumatorio"),
    ('∫', "integral"), ('∂', "derivada parcial"), ('∆', "incremento delta"), ('π', "pi"), ('µ', "micro"), ('Ω', "omega ohmio"), ('α', "alfa"),
    ('β', "beta"), ('γ', "gamma"), ('δ', "delta"), ('λ', "lambda"), ('σ', "sigma"), ('θ', "theta"), ('φ', "fi"),
    ('½', "un medio"), ('¼', "un cuarto"), ('¾', "tres cuartos"), ('¹', "superíndice uno"), ('²', "superíndice dos al cuadrado"), ('³', "superíndice tres al cubo"), ('ⁿ', "superíndice ene"),
    ('←', "flecha izquierda"), ('→', "flecha derecha"), ('↑', "flecha arriba"), ('↓', "flecha abajo"), ('↔', "flecha doble"), ('⇒', "implica flecha doble derecha"), ('⇔', "equivale si y solo si"),
    ('✓', "marca de verificación visto"), ('✗', "aspa cruz"), ('★', "estrella"), ('☆', "estrella vacía"), ('♥', "corazón"), ('☐', "casilla vacía"), ('☑', "casilla marcada"),
    ('■', "cuadrado negro"), ('□', "cuadrado blanco"), ('●', "círculo negro"), ('○', "círculo blanco"), ('◆', "rombo"), ('▶', "triángulo derecha"), ('♪', "nota musical"),
    ('\u{a0}', "espacio de no separación duro"), ('\u{2011}', "guion de no separación"), ('\u{ad}', "guion opcional"), ('\u{2009}', "espacio fino"), ('\u{200b}', "espacio de ancho cero"), ('@', "arroba"), ('#', "almohadilla"),
];

fn cm(pt: f32) -> String {
    let v = (pt / 28.3465 * 100.).round() / 100.;
    format!("{v}").replace('.', ",")
}
fn number(s: &str) -> Option<f32> {
    s.trim().trim_end_matches(|c: char| c.is_alphabetic() || c == ' ').replace(',', ".").parse::<f32>().ok().filter(|x| x.is_finite())
}
/// A comment's date, in short form.
fn short_date(f: &str) -> String {
    let d = f.get(..10).unwrap_or("");
    let v: Vec<&str> = d.split('-').collect();
    match v[..] {
        [a, m, d] if a.len() == 4 => format!("{d}/{m}/{a}"),
        _ => String::new(),
    }
}

impl App {
    fn text_view(&mut self) -> Option<&mut WordView> {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) if v.slides.is_none() => Some(v),
            _ => None,
        }
    }
    fn is_writer(&self) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.slides.is_none())
    }
    /// Comment at the cursor.
    fn current_comment(&self) -> Option<usize> {
        let Some(View::Word(v)) = self.view() else { return None };
        let s = v.current_selection()?;
        v.editor()?.comment_at(s.1)
    }

    pub(super) fn writer_op(&mut self, m: Extra) -> Option<WindowCommand> {
        if !self.is_writer() {
            return None;
        }
        match m {
            Extra::Nothing => {}
            Extra::ReviewMenu | Extra::FieldsMenu | Extra::ColumnsMenu => self.writer_drop_down(m),
            Extra::Track => {
                self.in_word(|v, _| {
                    let e = v.editor_mut().ok_or("sin editor")?;
                    e.doc.track_changes = !e.doc.track_changes;
                    Ok(())
                });
                let on = matches!(self.view(), Some(View::Word(v)) if v.editor().is_some_and(|e| e.doc.track_changes));
                self.notify(if on { "Se registran los cambios" } else { "Ya no se registran los cambios" });
            }
            Extra::ShowChanges => {
                self.in_word(|v, f| {
                    let e = v.editor_mut().ok_or("sin editor")?;
                    e.doc.show_changes = !e.doc.show_changes;
                    v.relayout(f);
                    Ok(())
                });
            }
            Extra::Decide(on) => self.edit_word(|e, s| e.decide(s, on)),
            Extra::DecideAll(on) => self.edit_word(|e, s| e.resolve_all_changes(s, on)),
            Extra::Compare(t) => return self.ask_compare(t),
            Extra::NextChange(d) => {
                let any = self.in_word(|v, _| {
                    let s = v.current_selection().ok_or("Pon el cursor en el texto del documento")?;
                    let n = v.editor().and_then(|e| e.next_change(s.1, d as i32));
                    if let Some(n) = n {
                        v.go_to_pos(n);
                    }
                    Ok(n.is_some())
                });
                if any == Some(false) {
                    self.notify("No hay cambios registrados");
                }
            }
            Extra::Comment => self.open_writer_dialog(What::Comment),
            Extra::Reply(i) => self.open_writer_dialog(What::Reply(i)),
            Extra::EditComment(i) => self.open_writer_dialog(What::EditComment(i)),
            Extra::Resolve(i) => {
                let done = matches!(self.view(), Some(View::Word(v)) if v.editor().and_then(|e| e.doc.comments.get(i)).is_some_and(|c| c.resolved));
                self.edit_word(|e, s| e.resolve_comment(s, i, !done));
            }
            Extra::DeleteComment(i) => self.edit_word(|e, s| e.delete_comment(s, i)),
            Extra::Balloon(i) => {
                if let Err(e) = self.prepare_word() {
                    self.notify(e);
                    return None;
                }
                let resolved = matches!(self.view(), Some(View::Word(v)) if v.editor().and_then(|e| e.doc.comments.get(i)).is_some_and(|c| c.resolved));
                let (x, y) = self.mouse;
                self.open_menu(
                    x,
                    y,
                    vec![op("Responder…", "", Action::Writer(Extra::Reply(i))), op("Editar…", "", Action::Writer(Extra::EditComment(i))), op(if resolved { "Reabrir" } else { "Resolver" }, "", Action::Writer(Extra::Resolve(i))), rule(), op("Eliminar", "", Action::Writer(Extra::DeleteComment(i)))],
                );
            }
            Extra::Note(end) => self.edit_word(|e, s| e.insert_note(s, end)),
            Extra::TextField(c) => {
                let (page_idx, total) = match self.view() {
                    Some(View::Word(v)) => (v.cursor_page(), v.pages.len()),
                    _ => (1, 1),
                };
                if let Some(k) = super::writer_layout::MORE_FIELDS.get((c as usize).wrapping_sub(3)) {
                    self.insert_more_field(k.1);
                    return None;
                }
                let c = [NewField::Page, NewField::Pages, NewField::Date][c as usize % 3];
                self.edit_word(|e, s| e.insert_field(s, c, page_idx, total));
            }
            Extra::DifferentFirst => {
                let on = matches!(self.view(), Some(View::Word(v)) if v.section().is_some_and(|s| s.title_page));
                self.edit_word(|e, s| e.title_page(s, !on));
            }
            Extra::Index => self.index(),
            Extra::Link => self.open_writer_dialog(What::Link),
            Extra::RemoveLink => self.edit_word(|e, s| e.remove_link(s)),
            Extra::Paragraph => self.open_writer_dialog(What::Paragraph),
            // The same panel in every app.
            Extra::SpecialChars => self.open_special_chars(),
            Extra::ColumnBreak => self.edit_word(|e, s| e.column_break(s)),
            Extra::SectionBreak => self.edit_word(|e, s| e.section_break(s)),
            Extra::Columns(n) => self.edit_word(|e, s| e.columns(s, n)),
            Extra::Bookmarks => self.open_writer_dialog(What::Bookmarks),
            Extra::GoToBookmark(i) => {
                let Some(n) = self.writer.dialog.as_ref().and_then(|d| d.bookmarks.get(i as usize).cloned()) else { return None };
                self.writer.dialog = None;
                self.go_to_bookmark(&n);
            }
            Extra::Reference(i, page) => {
                let Some(n) = self.writer.dialog.as_ref().and_then(|d| d.bookmarks.get(i as usize).cloned()) else { return None };
                self.writer.dialog = None;
                let page_idx = if page {
                    let Some(View::Word(v)) = self.view() else { return None };
                    let p = v.editor().and_then(|e| e.go_to_bookmark(&n)).map(|s| s.p);
                    Some(p.and_then(|p| v.paragraph_pages().get(&p).copied()).unwrap_or(1))
                } else {
                    None
                };
                self.edit_word(|e, s| e.insert_reference(s, &n, page_idx));
            }
            Extra::Align(i) => {
                if let Some(d) = &mut self.writer.dialog {
                    d.align = i;
                }
            }
            Extra::Mark(i) => {
                if let Some(m) = self.writer.dialog.as_mut().and_then(|d| d.marks.get_mut(i as usize)) {
                    m.1 = !m.1;
                }
            }
            Extra::Accept => self.accept_writer_dialog(),
            Extra::Close => {
                self.writer.dialog = None;
                self.focus = None;
            }
            Extra::ExitHeaderFooter => {
                if let Some(v) = self.text_view() {
                    v.leave_story();
                }
            }
        }
        None
    }
    pub(super) fn go_to_bookmark(&mut self, name: &str) {
        let r = self.in_word(|v, _| {
            let s = v.editor().and_then(|e| e.go_to_bookmark(name)).ok_or("Ese marcador no está en el documento")?;
            v.go_to_pos((s, s));
            Ok(())
        });
        let _ = r;
    }

    // ---------- Menus ----------

    pub(super) fn writer_drop_down(&mut self, m: Extra) {
        let a = Action::Writer(m);
        let continues = m != Extra::ReviewMenu;
        let Some(c) = self.areas.iter().find(|z| z.1 == a).map(|z| z.0).or(continues.then_some([0.; 4])) else { return };
        let (x, y) = if continues { self.menu_pos } else { (c[0], c[1] + c[3] + 1.) };
        self.menu_pos = (x, y);
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let f = |m: Extra| Action::Writer(m);
        let v = match m {
            Extra::ReviewMenu => {
                let Some(View::Word(w)) = self.view() else { return };
                let (tracks, show) = w.editor().map_or((false, true), |e| (e.doc.track_changes, e.doc.show_changes));
                let mark = |on: bool, s: &str| format!("{}{s}", if on { "✓ " } else { "     " });
                let mut v = vec![
                    op(mark(tracks, "Registrar cambios"), "Ctrl+Mayús+C", f(Extra::Track)),
                    op(mark(show, "Ver los cambios"), "", f(Extra::ShowChanges)),
                    rule(),
                    op("Aceptar este cambio", "", f(Extra::Decide(true))),
                    op("Rechazar este cambio", "", f(Extra::Decide(false))),
                    op("Siguiente cambio", "", f(Extra::NextChange(1))),
                    op("Cambio anterior", "", f(Extra::NextChange(-1))),
                    op("Aceptar todos", "", f(Extra::DecideAll(true))),
                    op("Rechazar todos", "", f(Extra::DecideAll(false))),
                    rule(),
                    op("Comparar documento…", "", f(Extra::Compare(document::compare::Task::Compare))),
                    op("Combinar documento…", "", f(Extra::Compare(document::compare::Task::Combine))),
                    rule(),
                    op("Nuevo comentario…", "Ctrl+Alt+C", f(Extra::Comment)),
                ];
                if let Some(i) = self.current_comment() {
                    v.extend([op("Responder al comentario…", "", f(Extra::Reply(i))), op("Editar el comentario…", "", f(Extra::EditComment(i))), op("Resolver o reabrir", "", f(Extra::Resolve(i))), op("Eliminar el comentario", "", f(Extra::DeleteComment(i)))]);
                }
                v
            }
            Extra::FieldsMenu => {
                let first_line = matches!(self.view(), Some(View::Word(v)) if v.section().is_some_and(|s| s.title_page));
                let even_pages = matches!(self.view(), Some(View::Word(v)) if v.document().is_some_and(|d| d.even_and_odd_headers));
                let mut v = vec![
                    op("Número de página", "", f(Extra::TextField(0))),
                    op("Total de páginas", "", f(Extra::TextField(1))),
                    op("Fecha", "", f(Extra::TextField(2))),
                ];
                v.extend(super::writer_layout::MORE_FIELDS.iter().enumerate().map(|(i, k)| op(k.0, "", f(Extra::TextField(i as u8 + 3)))));
                v.extend([
                    op("Página X de Y", "", Action::WriterLayout(super::writer_layout::Am::PageXOfY)),
                    rule(),
                    op(format!("{}{}", if first_line { "✓ " } else { "     " }, crate::lang::tr("Primera página distinta")), "", f(Extra::DifferentFirst)),
                    op(format!("{}{}", if even_pages { "✓ " } else { "     " }, crate::lang::tr("Pares e impares distintos")), "", Action::WriterLayout(super::writer_layout::Am::EvenOdd)),
                ]);
                v
            }
            Extra::ColumnsMenu => (1..=3).map(|n| op(if n == 1 { "Una columna".to_string() } else { trf!("{} columnas", n) }, "", f(Extra::Columns(n)))).collect(),
            _ => return,
        };
        self.open_menu(x, y, v);
    }
    /// What RustyWriter adds to the Insert menu.
    pub(super) fn writer_insert_menu(&self) -> Vec<bar::Choice> {
        if !self.is_writer() {
            return vec![];
        }
        let f = |m: Extra| Action::Writer(m);
        vec![
            op("Salto de columna", "Ctrl+Mayús+Intro", f(Extra::ColumnBreak)),
            op("Salto de sección", "", f(Extra::SectionBreak)),
            op("Columnas…", "", f(Extra::ColumnsMenu)),
            rule(),
            op("Comentario…", "Ctrl+Alt+C", f(Extra::Comment)),
            op("Nota al pie", "Ctrl+Alt+F", f(Extra::Note(false))),
            op("Nota al final", "Ctrl+Alt+D", f(Extra::Note(true))),
            op("Hipervínculo…", "Ctrl+Alt+K", f(Extra::Link)),
            op("Marcador y referencia…", "", f(Extra::Bookmarks)),
            op("Índice", "", f(Extra::Index)),
            op("Leyenda…", "", Action::WriterLayout(super::writer_layout::Am::Legend)),
            op("Índice de ilustraciones…", "", Action::WriterLayout(super::writer_layout::Am::FiguresIndex)),
            op("Entrada de índice…", "", Action::WriterLayout(super::writer_layout::Am::IndexEntry)),
            op("Índice alfabético…", "", Action::WriterLayout(super::writer_layout::Am::AlphabeticalIndex)),
            op("Caracteres especiales…", "", f(Extra::SpecialChars)),
            op("Campos y primera página…", "", f(Extra::FieldsMenu)),
            op("Campos de formulario…", "", Action::Shared(super::shared::Cmd::Form(super::shared::forms::Op::Menu))),
            rule(),
            op("Carácter…", "", Action::Letters(letters::Op::Dialog)),
            op("Párrafo…", "", f(Extra::Paragraph)),
            op("Numerar los títulos…", "", Action::Lists(lists::Op::Chapters)),
            op("Tabulaciones…", "", Action::WriterLayout(super::writer_layout::Am::TabStops)),
            op("Letra capital…", "", Action::WriterLayout(super::writer_layout::Am::DropCap)),
        ]
    }
    /// What RustyWriter adds to the right-click menu.
    pub(super) fn writer_context(&self) -> Vec<bar::Choice> {
        let Some(View::Word(v)) = self.view() else { return vec![] };
        let Some(s) = v.current_selection() else { return vec![] };
        let Some(e) = v.editor() else { return vec![] };
        let f = |m: Extra| Action::Writer(m);
        let mut o = vec![rule()];
        let link = e.link_at(s.1).is_some();
        o.push(op(if link { "Editar hipervínculo…" } else { "Hipervínculo…" }, "", f(Extra::Link)));
        if link {
            o.push(op("Quitar hipervínculo", "", f(Extra::RemoveLink)));
        }
        match e.comment_at(s.1) {
            Some(i) => o.extend([op("Responder al comentario…", "", f(Extra::Reply(i))), op("Eliminar el comentario", "", f(Extra::DeleteComment(i)))]),
            None => o.push(op("Comentario…", "Ctrl+Alt+C", f(Extra::Comment))),
        }
        if e.change_at(s.1) {
            o.extend([op("Aceptar el cambio", "", f(Extra::Decide(true))), op("Rechazar el cambio", "", f(Extra::Decide(false)))]);
        }
        o.push(op("Copiar formato", "", Action::Letters(letters::Op::Brush)));
        o.push(op("Carácter…", "", Action::Letters(letters::Op::Dialog)));
        o.push(op("Párrafo…", "", f(Extra::Paragraph)));
        o.push(op("Tabulaciones…", "", Action::WriterLayout(super::writer_layout::Am::TabStops)));
        o.extend(super::writer_layout::paragraph_extra::list_options(e, s));
        o.extend(self.form_options());
        o
    }
    /// Own shortcuts. Returns whether the key was one of them.
    pub(super) fn writer_key(&mut self, k: Key, m: Mods) -> Option<Extra> {
        if !m.ctrl || !self.is_writer() {
            return None;
        }
        Some(match k {
            Key::Char('c') if m.shift && !m.alt => Extra::Track,
            Key::Char('c') if m.alt => Extra::Comment,
            Key::Char('f') if m.alt => Extra::Note(false),
            Key::Char('d') if m.alt => Extra::Note(true),
            Key::Enter if m.shift => Extra::ColumnBreak,
            _ => return None,
        })
    }

    // ---------- Table of contents ----------

    fn index(&mut self) {
        self.in_word(|v, f| {
            let mapping = v.paragraph_pages();
            v.edit(f, |e, s| e.insert_toc(s, &|p| mapping.get(&p).copied()))?;
            // With the table of contents in place the pages move: it is updated with the current ones.
            let mapping = v.paragraph_pages();
            let before = v.editor().map(|e| e.undo_step_count());
            v.edit(f, |e, s| e.insert_toc(s, &|p| mapping.get(&p).copied()))?;
            if let Some(e) = v.editor_mut().filter(|e| Some(e.undo_step_count()) != before) {
                e.merge_undo_steps();
            }
            Ok(())
        });
    }

    // ---------- Dialogs ----------

    fn open_writer_dialog(&mut self, what: What) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(id) = self.tabs.get(self.current).map(|p| p.id) else { return };
        let Some(View::Word(v)) = self.view() else { return };
        let Some(e) = v.editor() else { return };
        let s = v.current_selection();
        if s.is_none() && !matches!(what, What::Bookmarks) {
            return self.notify("Pon el cursor en el texto del documento");
        }
        let mut d = Dialog { tab: id, what, fields: vec![], marks: vec![], align: 0, focus: 0, background: None, bookmarks: vec![] };
        match what {
            What::Comment | What::Reply(_) => d.fields.push(("", TextField::default())),
            What::EditComment(i) => {
                let t = e.doc.comments.get(i).map_or(String::new(), |c| c.text.clone());
                let mut c = TextField::new(&t);
                c.all();
                d.fields.push(("", c));
            }
            What::Link => {
                let target = s.and_then(|s| e.link_at(s.1)).unwrap_or_default();
                let text: String = v.copy().chars().filter(|c| !c.is_control()).take(1000).collect();
                let mut c = TextField::new(&target);
                c.all();
                d.fields = vec![("Texto", TextField::new(&text)), ("Dirección", c)];
                d.focus = 1;
            }
            What::Paragraph => {
                let Some(p) = s.and_then(|s| e.paragraph(s.1.p)) else { return };
                let x = ParaProps::from_props(&p.prop);
                let c = |t: String| TextField::new(&t);
                d.fields = vec![
                    ("Sangría izquierda (cm)", c(cm(x.left))),
                    ("Sangría derecha (cm)", c(cm(x.right))),
                    ("Primera línea (cm)", c(cm(x.first_line))),
                    ("Espacio antes (pt)", c(format!("{}", x.before.round()))),
                    ("Espacio después (pt)", c(format!("{}", x.after.round()))),
                    ("Interlineado (veces, pt o mín pt)", c(super::writer_layout::paragraph_extra::line_spacing_text(x.line_spacing))),
                ];
                d.align = match x.align {
                    Align::Center => 1,
                    Align::Right => 2,
                    Align::Justified => 3,
                    _ => 0,
                };
                d.marks = vec![
                    ("Mantener con el siguiente", x.keep_next),
                    ("Control de viudas y huérfanas", x.widow_control),
                    ("Borde alrededor", x.border),
                    ("Sombreado", x.background.is_some()),
                    ("No dividir el párrafo", x.keep_lines),
                    ("Salto de página antes", x.page_break_before),
                ];
                d.background = x.background;
            }
            What::Bookmarks => {
                d.bookmarks = e.bookmarks().into_iter().map(|m| m.0).take(200).collect();
                d.fields.push(("Nombre", TextField::default()));
            }
        }
        if let Some(c) = d.fields.get_mut(d.focus) {
            c.1.set(c.1.text.len(), true);
        }
        let focus = d.focus as u8;
        self.writer.dialog = Some(d);
        self.menu = None;
        self.focus = Some(FieldId::Writer(focus));
    }
    pub(super) fn writer_field(&mut self, i: u8) -> Option<&mut TextField> {
        self.writer.dialog.as_mut()?.fields.get_mut(i as usize).map(|c| &mut c.1)
    }
    pub(super) fn writer_focus(&mut self, c: FieldId) {
        if let (FieldId::Writer(i), Some(d)) = (c, &mut self.writer.dialog) {
            d.focus = i as usize;
            self.focus = Some(c);
        }
    }
    fn accept_writer_dialog(&mut self) {
        let Some(d) = self.writer.dialog.take() else { return };
        self.focus = None;
        if self.tabs.get(self.current).is_none_or(|p| p.id != d.tab) {
            return;
        }
        let text = |i: usize| d.fields.get(i).map_or(String::new(), |c| c.1.text.clone());
        match d.what {
            What::Comment => {
                let t = text(0);
                if !t.trim().is_empty() {
                    self.edit_word(|e, s| e.set_comment(s, t.trim()));
                }
            }
            What::Reply(i) => {
                let t = text(0);
                if !t.trim().is_empty() {
                    self.edit_word(|e, s| e.reply(s, i, t.trim()));
                }
            }
            What::EditComment(i) => {
                let t = text(0);
                self.edit_word(|e, s| e.edit_comment(s, i, t.trim()));
            }
            What::Link => {
                let (t, a) = (text(0), text(1));
                if a.trim().is_empty() {
                    self.edit_word(|e, s| e.remove_link(s));
                } else {
                    self.edit_word(|e, s| e.set_link(s, a.trim(), &t));
                }
            }
            What::Paragraph => {
                let n = |i: usize| number(&text(i));
                let k = 28.3465;
                let (Some(left), Some(right), Some(first), Some(before), Some(scroll_off), Some(int)) = (n(0), n(1), n(2), n(3), n(4), super::writer_layout::paragraph_extra::read_line_spacing(&text(5))) else {
                    self.writer.dialog = Some(d);
                    self.focus = Some(FieldId::Writer(0));
                    return self.notify("Revisa los números del párrafo");
                };
                let m = |i: usize| d.marks.get(i).is_some_and(|m| m.1);
                let x = ParaProps {
                    left: (left * k).clamp(-500., 1500.),
                    right: (right * k).clamp(-500., 1500.),
                    first_line: (first * k).clamp(-1000., 1000.),
                    before: before.clamp(0., 1500.),
                    after: scroll_off.clamp(0., 1500.),
                    line_spacing: int,
                    align: [Align::Left, Align::Center, Align::Right, Align::Justified][d.align as usize % 4],
                    keep_next: m(0),
                    widow_control: m(1),
                    border: m(2),
                    background: m(3).then(|| d.background.unwrap_or(0xE7E6E6)),
                    keep_lines: m(4),
                    page_break_before: m(5),
                };
                self.edit_word(|e, s| e.paragraphs_with(s, &ParaFormat::Data(x)));
            }
            What::Bookmarks => {
                let n = text(0);
                if !n.trim().is_empty() {
                    self.edit_word(|e, s| e.set_bookmark(s, n.trim()));
                }
            }
        }
    }
    pub(super) fn writer_dialog_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        let Some(d) = &mut self.writer.dialog else { return None };
        let multiline = matches!(d.what, What::Comment | What::Reply(_) | What::EditComment(_));
        match k {
            Key::Esc => {
                self.writer.dialog = None;
                self.focus = None;
            }
            Key::Enter if multiline && m.shift => {
                if let Some(c) = d.fields.get_mut(d.focus) {
                    c.1.insert("\n");
                }
            }
            Key::Enter => self.accept_writer_dialog(),
            Key::Tab if !d.fields.is_empty() => {
                let n = d.fields.len();
                d.focus = (d.focus + if m.shift { n - 1 } else { 1 }) % n;
                self.focus = Some(FieldId::Writer(d.focus as u8));
            }
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            Key::Char('c' | 'x') if m.ctrl => {
                let c = d.fields.get_mut(d.focus)?;
                let s = c.1.selected().to_string();
                if k == Key::Char('x') {
                    c.1.insert("");
                }
                return (!s.is_empty()).then_some(WindowCommand::Copy(s));
            }
            _ => {
                if let Some(c) = d.fields.get_mut(d.focus) {
                    c.1.key(k, m, text);
                }
            }
        }
        None
    }
    /// Pastes into the open dialog. Returns whether there was one.
    pub(super) fn paste_writer_dialog(&mut self, s: &str) -> bool {
        let Some(d) = &mut self.writer.dialog else { return false };
        let multiline = matches!(d.what, What::Comment | What::Reply(_) | What::EditComment(_));
        let t: String = if multiline { s.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n').take(20_000).collect() } else { s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(2000).collect() };
        if let Some(c) = d.fields.get_mut(d.focus) {
            c.1.insert(&t);
        }
        true
    }
    pub(super) fn paint_writer_dialog(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(d) = &self.writer.dialog else { return };
        let (what, fields, marks, align, focus) = (d.what, d.fields.clone(), d.marks.clone(), d.align, d.focus);
        let bookmarks = d.bookmarks.clone();
        let multiline = matches!(what, What::Comment | What::Reply(_) | What::EditComment(_));
        let width = match what {
            What::Paragraph => 520f32,
            _ => 440.,
        }
        .min(aw - 8.);
        let title = match what {
            What::Comment => "Nuevo comentario",
            What::Reply(_) => "Responder al comentario",
            What::EditComment(_) => "Editar el comentario",
            What::Link => "Hipervínculo",
            What::Paragraph => "Párrafo",
            What::Bookmarks => "Marcadores y referencias",
        };
        let height = 44.
            + fields.len() as f32 * if multiline { 110. } else { 34. }
            + if what == What::Paragraph { 34. } else { 0. }
            + marks.len() as f32 * 24.
            + if what == What::Bookmarks { bookmarks.len().min(8) as f32 * 28. + if bookmarks.is_empty() { 0. } else { 24. } } else { 0. }
            + 44.;
        let (x, y) = (((aw - width) / 2.).max(2.), ((ah - height) / 3.).max(2.));
        self.areas.push(([0., 0., aw, ah], Action::Writer(Extra::Nothing)));
        o.push(Command::Overlay { x: x + 2., y: y + 3., w: width, h: height, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w: width, h: height, color: t.bar });
        o.extend(render::frame(x, y, width, height, 1., t.line));
        self.areas.push(([x, y, width, height], Action::Writer(Extra::Nothing)));
        self.label(o, title, x + 12., y + 20., SIZE + 1., t.text, false);
        let mut yy = y + 40.;
        let face = self.fonts.find("Carlito", false, false);
        let tag = if fields.iter().any(|c| !c.0.is_empty()) { if what == What::Paragraph { 170. } else { 80. } } else { 0. };
        for (i, (name, c)) in fields.iter().enumerate() {
            let h = if multiline { 100. } else { 28. };
            if !name.is_empty() {
                self.label(o, name, x + 12., yy + 14., SIZE, t.text, false);
            }
            let bbox = [x + 12. + tag, yy, width - 24. - tag, h];
            let which = FieldId::Writer(i as u8);
            o.push(Command::Rect { x: bbox[0], y: bbox[1], w: bbox[2], h: bbox[3], color: t.field });
            o.extend(render::frame(bbox[0], bbox[1], bbox[2], bbox[3], 1., if i == focus { t.accent } else { t.line }));
            let mut v = vec![];
            let e = self.paint_field(&mut v, c, [bbox[0] + 6., bbox[1] + 3., bbox[2] - 12., bbox[3] - 6.], &face, SIZE, t.text, t);
            if i != focus {
                v.remove(v.len() - 2);
            }
            o.extend(v);
            self.drawn_fields.push((which, e));
            self.areas.push((bbox, Action::TextField(which)));
            yy += h + 6.;
        }
        if what == What::Paragraph {
            self.label(o, "Alineación", x + 12., yy + 14., SIZE, t.text, false);
            let mut bx = x + 12. + tag;
            for (i, s) in ["Izquierda", "Centrada", "Derecha", "Justificada"].iter().enumerate() {
                if align as usize == i {
                    let w = self.width(s, SIZE, false) + 20.;
                    o.push(Command::Rect { x: bx, y: yy, w, h: 28., color: t.over });
                    o.extend(render::frame(bx, yy, w, 28., 1., t.accent));
                }
                bx += self.button(o, s, bx, yy, 28., Action::Writer(Extra::Align(i as u8)), t) + 2.;
            }
            yy += 34.;
        }
        for (i, (s, on)) in marks.iter().enumerate() {
            self.paint_check(o, [x + 14., yy + 4., 14., 14.], *on, t);
            self.label(o, s, x + 36., yy + 11., SIZE, t.text, false);
            self.areas.push(([x + 8., yy, 300., 22.], Action::Writer(Extra::Mark(i as u8))));
            yy += 24.;
        }
        if what == What::Bookmarks && !bookmarks.is_empty() {
            self.label(o, "Marcadores del documento", x + 12., yy + 10., 13., t.muted, false);
            yy += 24.;
            for (i, n) in bookmarks.iter().take(8).enumerate() {
                self.raw_clipped(o, n, x + 12., yy + 13., width - 290., SIZE, t.text);
                let mut bx = x + width - 272.;
                bx += self.button(o, "Ir", bx, yy, 26., Action::Writer(Extra::GoToBookmark(i as u16)), t) + 2.;
                bx += self.button(o, "Su texto", bx, yy, 26., Action::Writer(Extra::Reference(i as u16, false)), t) + 2.;
                self.button(o, "Su página", bx, yy, 26., Action::Writer(Extra::Reference(i as u16, true)), t);
                yy += 28.;
            }
        }
        let yb = y + height - 38.;
        let on = match what {
            What::Bookmarks => "Añadir marcador",
            What::Link => "Aceptar",
            What::Reply(_) => "Responder",
            _ => "Aceptar",
        };
        let w = self.button(o, on, x + 8., yb, 30., Action::Writer(Extra::Accept), t);
        let w2 = self.button(o, "Cancelar", x + 14. + w, yb, 30., Action::Writer(Extra::Close), t);
        if multiline {
            self.label(o, "Mayús+Intro: otra línea", x + 24. + w + w2, yb + 15., 12., t.muted, false);
        }
        if what == What::Link {
            self.label(o, "Sin dirección se quita el enlace", x + 24. + w + w2, yb + 15., 12., t.muted, false);
        }
    }

    // ---------- Comments in the margin ----------

    pub(super) fn paint_balloons(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some(View::Word(v)) = self.view() else { return };
        if v.slides.is_some() {
            return;
        }
        let balloons = v.balloons();
        if balloons.is_empty() {
            return;
        }
        let k = v.zoom_real();
        let area = self.content;
        let width = (BALLOON_WIDTH - 12.) * k;
        if width < 50. {
            return;
        }
        // Each comment once, with its replies below it.
        let mut seen = std::collections::HashSet::new();
        let main: Vec<&BalloonView> = balloons.iter().filter(|g| seen.insert(g.comment) && g.data.parent.is_none_or(|p| !balloons.iter().any(|x| x.comment == p))).collect();
        let size = (11. * k.sqrt()).clamp(10., 14.);
        let step = size * 1.35;
        let mut bottom = f32::MIN;
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        for g in main {
            let replies: Vec<&BalloonView> = {
                let mut already = std::collections::HashSet::new();
                balloons.iter().filter(|x| x.data.parent == Some(g.comment) && already.insert(x.comment)).collect()
            };
            let w = width;
            let mut lines: Vec<(String, u32, bool)> = vec![];
            let mut set = |s: &mut Self, c: &document::Comment, indent: bool| {
                let color = layout::author_color(&c.author);
                let header = format!("{}{}  {}", if indent { "↳ " } else { "" }, c.author, short_date(&c.date));
                lines.push((header, color, true));
                for l in s.lines(&c.text, w - 16., size, 6) {
                    lines.push((l, t.text, false));
                }
            };
            set(self, &g.data, false);
            for r in &replies {
                set(self, &r.data, true);
            }
            let h = lines.len() as f32 * step + 10.;
            let y = (g.y - 4.).max(bottom + 6.);
            bottom = y + h;
            let bx = g.right_side + 8. * k;
            if y > area[1] + area[3] || y + h < area[1] {
                continue;
            }
            let resolved = g.data.resolved;
            let color = layout::author_color(&g.data.author);
            // Line from the text to the comment.
            let dash = render::Dash::Dashed;
            o.push(Command::Line { x0: g.x, y0: g.y + g.height, x1: g.right_side, y1: g.y + g.height, thickness: 1., color, dash });
            o.push(Command::Line { x0: g.right_side, y0: g.y + g.height, x1: bx, y1: y + 10., thickness: 1., color, dash });
            let background = if self.dark { t.bar } else if resolved { 0xF2F2F2 } else { 0xFFFBE6 };
            o.push(Command::Overlay { x: bx + 1.5, y: y + 2., w, h, color: 0, alpha: 0.12 });
            o.push(Command::Rect { x: bx, y, w, h, color: background });
            o.push(Command::Rect { x: bx, y, w: 3., h, color });
            o.extend(render::frame(bx, y, w, h, 1., t.line));
            for (i, (l, c, header)) in lines.iter().enumerate() {
                let c = if resolved { t.muted } else { *c };
                let face = self.fonts.find("Carlito", *header, false);
                let shape = self.fonts.shape_text(&face, l);
                let ly = y + 6. + i as f32 * step + size;
                let _ = face;
                o.push(Command::Clip { x: bx + 8., y: y + 2., w: w - 12., h: h - 4. });
                o.push(Command::Text { x: bx + 9., y: ly, size, color: c, shape, rotation: 0. });
                o.push(Command::EndClip);
            }
            if resolved {
                self.label(o, "Resuelto", bx + w - 54., y + 6. + step / 2., 11., t.muted, false);
            }
            self.areas.push(([bx, y, w, h], Action::Writer(Extra::Balloon(g.comment))));
        }
        o.push(Command::EndClip);
    }

    // ---------- Headers and footers in place ----------

    /// Double click in the top or bottom margin: edits the header or the footer, creating it if there is none.
    pub(super) fn writer_double_click(&mut self, x: f32, y: f32) {
        let Some(View::Word(v)) = self.view() else { return };
        if v.editing_story() || v.slides.is_some() {
            return;
        }
        let Some(footer) = v.story_gap(x, y) else { return };
        let r = self.in_word(|v, f| {
            let s = v.current_selection().ok_or("Pon el cursor en el texto del documento")?;
            let e = v.editor().ok_or("sin editor")?;
            let sec = e.section_of(s.1.p);
            let area = |e: &document::edit::Editor| {
                let z = e.doc.sections.get(sec)?;
                let v = if footer { &z.footers } else { &z.headers };
                let b = v[0].as_ref().or(v[1].as_ref())?;
                let mut id = None;
                document::paragraphs(b, &mut |p| {
                    if id.is_none() && p.id != 0 {
                        id = Some(p.id);
                    }
                });
                id
            };
            if area(e).is_none() {
                v.edit(f, |e, s| e.set_header_footer(s, footer, "", false))?;
            }
            let id = v.editor().and_then(area).ok_or("no se ha podido crear")?;
            v.enter_story();
            let s = document::edit::TextPos { p: id, i: 0 };
            v.go_to_pos((s, s));
            Ok(())
        });
        let _ = r;
    }
    pub(super) fn paint_writer_header_footer(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some(View::Word(v)) = self.view() else { return };
        let bboxes = v.story_boxes();
        if bboxes.is_empty() {
            return;
        }
        let area = self.content;
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        for (c, footer) in bboxes {
            let [x, y, w, h] = c;
            for (a, b) in [((x, y), (x + w, y)), ((x, y + h), (x + w, y + h))] {
                o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1., color: t.accent, dash: render::Dash::Dashed });
            }
            let s = if footer { "Pie de página" } else { "Encabezado" };
            let ly = if footer { y - 22. } else { y + h };
            let lw = self.width(s, 12., false) + 16.;
            o.push(Command::Rect { x: x + 8., y: ly, w: lw, h: 22., color: t.accent });
            self.label(o, s, x + 16., ly + 11., 12., 0xFFFFFF, false);
            let bw = self.width("Cerrar", 12., false) + 16.;
            o.push(Command::Rect { x: x + 12. + lw, y: ly, w: bw, h: 22., color: t.bar });
            o.extend(render::frame(x + 12. + lw, ly, bw, 22., 1., t.accent));
            self.label(o, "Cerrar", x + 20. + lw, ly + 11., 12., t.text, false);
            self.areas.push(([x + 12. + lw, ly, bw, 22.], Action::Writer(Extra::ExitHeaderFooter)));
        }
        o.push(Command::EndClip);
    }

    // ---------- Search and bottom bar ----------

    /// About to paste into a formatted document: reading the clipboard HTML is worth it.
    pub fn wants_html(&self) -> bool {
        self.is_writer() && !self.values_only && self.writer.dialog.is_none() && self.query.is_none() && self.menu.is_none()
    }
    /// Pastes with the clipboard HTML, if there is any.
    pub fn paste_with(&mut self, s: &str, html: Option<String>) {
        self.writer.html = html;
        self.paste(s);
        self.writer.html = None;
    }
    /// The selection, to give it as HTML when another program asks.
    pub(super) fn copy_html(&mut self) {
        if let Some(x) = self.text_view().and_then(|v| v.selection_excerpt()) {
            self.offer(super::clip_io::Prose(x));
        }
    }
    /// Words and characters, for the bottom bar.
    pub(super) fn writer_count(&mut self) -> Option<String> {
        self.text_view()?.word_count()
    }
}
