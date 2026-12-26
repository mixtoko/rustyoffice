//! What RustyWriter adds to text editing: track changes, comments in the margin,
//! notes, headers in place, table of contents, links, paragraph, special characters,
//! bookmarks, search options and word count.
use super::dialog::Control;
use super::writer_layout::dialog::Frame;
use super::*;
use crate::word_view::more::{BalloonView, BALLOON_WIDTH};
use document::edit::NewField;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Extra {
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
    Link,
    RemoveLink,
    OpenLink,
    CopyLink,
    Paragraph,
    SpecialChars,
    ColumnBreak,
    SectionBreak,
    Columns(u8),
    Bookmarks,
    GoToBookmark(u16),
    /// Reference to a bookmark: its text or its page.
    Reference(u16, bool),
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
    Bookmarks,
}

pub(super) struct Dialog {
    tab: u64,
    what: What,
    fields: Vec<(&'static str, TextField)>,
    /// What the fields said at first.
    was: Vec<String>,
    focus: usize,
    bookmarks: Vec<String>,
    /// Among the bookmarks.
    selected: usize,
    /// How it was painted.
    shown: Option<Box<dialog::Dialog>>,
}
/// The list of bookmarks and its three buttons.
const MARKS: u8 = 100;
const GO: u8 = 101;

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

/// A comment's date, in short form.
pub(super) fn short_date(f: &str) -> String {
    let d = f.get(..10).unwrap_or("");
    let v: Vec<&str> = d.split('-').collect();
    match v[..] {
        [a, m, d] if a.len() == 4 => format!("{d}/{m}/{a}"),
        _ => String::new(),
    }
}

impl App {
    pub(super) fn text_view(&mut self) -> Option<&mut WordView> {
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
                        Extra::ReviewMenu | Extra::FieldsMenu | Extra::ColumnsMenu => self.writer_drop_down(m),
            Extra::Track => {
                self.in_word(|v, _| {
                    let e = v.editor_mut().ok_or("sin editor")?;
                    if e.tracking_is_fixed() {
                        return Err("El documento está protegido: todos los cambios quedan registrados".into());
                    }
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
            Extra::Decide(on) => {
                // Away from the changes it goes to the next one, so that it is seen before deciding on it.
                match self.in_word(|v, _| Ok(v.current_selection().zip(v.editor()).is_none_or(|(s, e)| e.in_change(s))))? {
                    true => self.edit_word(|e, s| e.decide(s, on)),
                    false => return self.make(Action::Writer(Extra::NextChange(1))),
                }
            }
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
                self.as_printed();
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
            Extra::Link => self.open_writer_dialog(What::Link),
            Extra::OpenLink => return self.link_at_cursor().and_then(|d| self.follow_link(d)),
            Extra::CopyLink => {
                let d = self.link_at_cursor()?;
                // A mail address is wanted as it is read.
                return Some(WindowCommand::Copy(d.strip_prefix("mailto:").map_or(d.clone(), String::from)));
            }
            Extra::RemoveLink => self.edit_word(|e, s| e.remove_link(s)),
            Extra::Paragraph => self.open_para_form(0),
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
                let labels = self.text_view().map(|v| v.page_labels()).unwrap_or_default();
                self.edit_word(|e, s| {
                    e.lend_page_labels(labels);
                    e.insert_reference(s, &n, page_idx)
                });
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
    fn link_at_cursor(&self) -> Option<String> {
        let Some(View::Word(v)) = self.view() else { return None };
        v.editor()?.link_at(v.current_selection()?.1)
    }
    /// Opens the target of a link: a place of this document, a web, a mail address or, after asking, a file.
    pub(super) fn follow_link(&mut self, d: String) -> Option<WindowCommand> {
        if let Some(m) = d.strip_prefix('#').filter(|_| matches!(self.view(), Some(View::Word(_)))) {
            self.go_to_bookmark(m);
            return None;
        }
        // Only web and mail: never files or programs.
        if ooxml::is_safe_link(&d) {
            return Some(WindowCommand::OpenExternal(d));
        }
        self.ask_file_link(&d);
        None
    }
    /// What a link to a place of this text goes to, in place of the name of its bookmark: those of
    /// an index are numbers.
    pub(super) fn place_name(&self, d: &str) -> Option<String> {
        let Some(View::Word(v)) = self.view() else { return None };
        let e = v.editor()?;
        let text = e.logical(e.go_to_bookmark(d.strip_prefix('#')?)?.p);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let short: String = text.chars().take(80).collect();
        (!text.is_empty()).then(|| trf!("Ir a «{}»", if short.len() < text.len() { short + "…" } else { short }))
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
                let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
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
                v.splice(9..9, [self.change_list_option()]);
                v.splice(5..5, Self::next_change_options());
                if let Some(i) = self.current_comment() {
                    v.extend([op("Responder al comentario…", "", f(Extra::Reply(i))), op("Editar el comentario…", "", f(Extra::EditComment(i))), op("Resolver o reabrir", "", f(Extra::Resolve(i))), op("Eliminar el comentario", "", f(Extra::DeleteComment(i)))]);
                }
                v.extend(self.comment_options());
                v.extend([rule(), self.check_option(), self.redact_option()]);
                v
            }
            Extra::FieldsMenu => {
                let first_line = matches!(self.view(), Some(View::Word(v)) if v.section().is_some_and(|s| s.title_page));
                let even_pages = matches!(self.view(), Some(View::Word(v)) if v.document().is_some_and(|d| d.even_and_odd_headers));
                let mut v = vec![
                    op("Número de página", "", f(Extra::TextField(0))),
                    op("Total de páginas", "", f(Extra::TextField(1))),
                    op("Fecha", "", f(Extra::TextField(2))),
                    op("Fecha fija o con otra forma…", "", Action::WriterLayout(super::writer_layout::Am::Date)),
                    op("Campos de usuario y propiedades…", "", Action::WriterLayout(super::writer_layout::Am::Named)),
                    op("Texto según una condición…", "", Action::WriterLayout(super::writer_layout::Am::Condition)),
                    op("Código del campo…", "Mayús+F9", Action::WriterLayout(super::writer_layout::Am::FieldCode)),
                    op(format!("{}{}", if matches!(self.view(), Some(View::Word(v)) if v.sees_codes()) { "✓ " } else { "     " }, crate::lang::tr("Códigos de los campos")), "Alt+F9", Action::WriterLayout(super::writer_layout::Am::AllCodes)),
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
            Extra::ColumnsMenu => (1..=3).map(|n| op(if n == 1 { "Una columna".to_string() } else { trf!("{} columnas", n) }, "", f(Extra::Columns(n)))).chain([op("Más columnas…", "", Action::WriterLayout(super::writer_layout::Am::ColumnsDialog))]).collect(),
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
            op("Secciones con nombre…", "", Action::WriterLayout(super::writer_layout::Am::NamedSections)),
            op("Documento…", "", Action::WriterLayout(super::writer_layout::Am::InsertDocument)),
            op("Fontwork…", "", Action::Shared(super::shared::Cmd::Fontwork)),
            op("Diagrama…", "", Action::Shared(super::shared::Cmd::Diagram)),
            rule(),
            op("Comentario…", "Ctrl+Alt+C", f(Extra::Comment)),
            op("Nota al pie", "Ctrl+Alt+F", f(Extra::Note(false))),
            op("Nota al final", "Ctrl+Alt+D", f(Extra::Note(true))),
            op("Hipervínculo…", "Ctrl+Alt+K", f(Extra::Link)),
            op("Marcador y referencia…", "", f(Extra::Bookmarks)),
            op("Índices, referencias y citas…", "", Action::WriterLayout(super::writer_layout::Am::ReferencesMenu)),
            op("Leyenda…", "", Action::WriterLayout(super::writer_layout::Am::Legend)),
            op("Texto automático…", "Ctrl+F3", Action::WriterLayout(super::writer_layout::Am::AutoText)),
            op("Caracteres especiales…", "", f(Extra::SpecialChars)),
            op("Campos y primera página…", "", f(Extra::FieldsMenu)),
            op("Campos de formulario…", "", Action::Shared(super::shared::Cmd::Form(super::shared::forms::Op::Menu))),
            rule(),
            op("Carácter…", "", Action::Letters(letters::Op::Dialog)),
            op("Párrafo…", "", f(Extra::Paragraph)),
            op("De izquierda a derecha", "Ctrl+Mayús+A", Action::WriterLayout(super::writer_layout::Am::Direction(false))),
            op("De derecha a izquierda", "Ctrl+Mayús+D", Action::WriterLayout(super::writer_layout::Am::Direction(true))),
            op("Numerar los títulos…", "", Action::Lists(lists::Op::Chapters)),
            op("Tabulaciones…", "", Action::WriterLayout(super::writer_layout::Am::TabStops)),
            op("Letra capital…", "", Action::WriterLayout(super::writer_layout::Am::DropCap)),
            op("Guía fonética…", "", Action::WriterLayout(super::writer_layout::Am::Ruby)),
        ]
    }
    /// What can be done with the link at the cursor, besides changing it.
    fn of_a_link() -> [bar::Choice; 3] {
        let f = |m: Extra| Action::Writer(m);
        [op("Abrir hipervínculo", "", f(Extra::OpenLink)), op("Copiar la dirección del enlace", "", f(Extra::CopyLink)), op("Quitar hipervínculo", "", f(Extra::RemoveLink))]
    }
    /// For the menu of a misspelled word that is also a link; otherwise, nothing.
    pub(super) fn misspelled_link(&self) -> Vec<bar::Choice> {
        if self.link_at_cursor().is_none() {
            return vec![];
        }
        [rule(), op("Editar hipervínculo…", "", Action::Writer(Extra::Link))].into_iter().chain(Self::of_a_link()).collect()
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
            o.extend(Self::of_a_link());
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
        let mut d = Dialog { tab: id, what, fields: vec![], was: vec![], focus: 0, bookmarks: vec![], selected: 0, shown: None };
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
            What::Bookmarks => {
                d.bookmarks = e.bookmarks().into_iter().map(|m| m.0).take(200).collect();
                d.fields.push(("Nombre", TextField::default()));
            }
        }
        if let Some(c) = d.fields.get_mut(d.focus) {
            c.1.set(c.1.text.len(), true);
        }
        d.was = d.fields.iter().map(|c| c.1.text.clone()).collect();
        let focus = d.focus as u8;
        self.writer.dialog = Some(d);
        self.menu = None;
        self.focus = Some(FieldId::Writer(focus));
    }
    pub(super) fn writer_field(&mut self, i: u8) -> Option<&mut TextField> {
        self.writer.dialog.as_mut()?.fields.get_mut(i as usize).map(|c| &mut c.1)
    }
    /// What is typed in this dialog, for the recovery copy of a tab.
    pub(super) fn writer_unaccepted<'a>(&'a self, tab: u64, v: &mut Vec<&'a str>) {
        let Some(d) = self.writer.dialog.as_ref().filter(|d| d.tab == tab) else { return };
        let lines = matches!(d.what, What::Comment | What::Reply(_) | What::EditComment(_));
        v.extend(d.fields.iter().zip(&d.was).filter(|(c, was)| c.1.text != **was && super::unaccepted::counts(&c.1.text, lines)).map(|(c, _)| c.1.text.as_str()));
    }
    pub(super) fn writer_focus(&mut self, i: u8) {
        if let Some(d) = &mut self.writer.dialog {
            d.focus = i as usize;
            self.focus = Some(FieldId::Writer(i));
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
        if let Some(a) = d.shown.as_ref().and_then(|s| s.button_key(d.focus, k)) {
            self.writer_act(a);
            return None;
        }
        match k {
            Key::Up | Key::Down if d.focus == MARKS as usize => {
                d.selected = if k == Key::Up { d.selected.saturating_sub(1) } else { (d.selected + 1).min(d.bookmarks.len().saturating_sub(1)) };
            }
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
                let next = d.shown.as_ref().and_then(|s| s.next_control(d.focus, m.shift, dialog::CANCEL));
                d.focus = next.map_or((d.focus + if m.shift { n - 1 } else { 1 }) % n, |i| i as usize);
                self.focus = (d.focus < n).then_some(FieldId::Writer(d.focus as u8));
            }
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            Key::Char('c' | 'x') if m.ctrl => {
                let c = d.fields.get_mut(d.focus)?;
                let s = c.1.selected().to_string();
                if k == Key::Char('x') {
                    c.1.put("");
                }
                return (!s.is_empty()).then_some(WindowCommand::Copy(s));
            }
            _ => {
                let i = d.focus;
                // In the rows that are seen.
                let shown = if multiline { d.shown.take() } else { None };
                if let (Some(s), Some(c)) = (shown, d.fields.get(i).map(|c| c.1.clone())) {
                    let (s, moved) = self.lines_key_in(s, i as u8, &c, k, m);
                    let d = self.writer.dialog.as_mut()?;
                    d.shown = s;
                    if let (Some(c), Some(f)) = (d.fields.get_mut(i), moved) {
                        c.1 = f;
                        return None;
                    }
                }
                if let Some(c) = self.writer.dialog.as_mut()?.fields.get_mut(i) {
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
        let Some(mut d) = self.writer.dialog.take() else { return };
        let (title, on) = match d.what {
            What::Comment => ("Nuevo comentario", "Aceptar"),
            What::Reply(_) => ("Responder al comentario", "Responder"),
            What::EditComment(_) => ("Editar el comentario", "Aceptar"),
            What::Link => ("Hipervínculo", "Aceptar"),
            What::Bookmarks => ("Marcadores y referencias", "Añadir marcador"),
        };
        let mut rows = vec![];
        for (i, (name, _)) in d.fields.iter().enumerate() {
            let id = i as u8;
            rows.push(if name.is_empty() {
                vec![Control::Lines { id, width: 408., rows: 6 }]
            } else {
                vec![Control::Column(90., vec![vec![Control::Label(name.to_string())]]), Control::TextField { id, width: 318. }]
            });
        }
        match d.what {
            What::Link => rows.push(vec![Control::Muted("Sin dirección se quita el enlace".into())]),
            What::Bookmarks if d.bookmarks.is_empty() => {}
            What::Bookmarks => {
                rows.push(vec![Control::Heading("Marcadores del documento")]);
                rows.push(vec![Control::List { id: MARKS, width: 408., rows: d.bookmarks.len().clamp(3, 7), options: d.bookmarks.clone(), selected: d.selected }]);
                rows.push([(GO, "Ir"), (GO + 1, "Su texto"), (GO + 2, "Su página")].map(|(id, s)| Control::Button { id, text: s.into() }).into());
            }
            _ => rows.push(vec![Control::Muted("Mayús+Intro: otra línea".into())]),
        }
        let mut shown = d.shown.take().unwrap_or_else(|| Box::new(dialog::Dialog::new(d.tab, Box::new(Frame(String::new(), 0., "")), vec![], 0)));
        shown.show(Box::new(Frame(title.into(), 440., on)), d.focus as u8, None);
        for (i, (_, c)) in d.fields.iter().enumerate() {
            shown.fields.insert(i as u8, c.clone());
        }
        self.dialog_box(o, &mut shown, rows, aw, ah, t);
        d.shown = Some(shown);
        self.writer.dialog = Some(d);
    }
    /// The dialog, as a screen reader is told about it.
    pub(super) fn shown_writer_dialog(&self) -> Option<&dialog::Dialog> {
        self.writer.dialog.as_ref()?.shown.as_deref()
    }
    /// What its controls do. Says whether there is one.
    pub(super) fn writer_act(&mut self, a: dialog::Act) -> bool {
        use dialog::Act;
        let Some(d) = &mut self.writer.dialog else { return false };
        let at = d.selected as u16;
        let order = match a {
            Act::Accept => Extra::Accept,
            Act::Cancel => Extra::Close,
            Act::Button(GO) => Extra::GoToBookmark(at),
            Act::Button(i) => Extra::Reference(at, i == GO + 2),
            Act::Choose(MARKS, k) => {
                d.selected = k as usize;
                return true;
            }
            _ => return true,
        };
        self.writer_op(order);
        true
    }
    pub(super) fn writer_wheel(&mut self, dy: f64) -> bool {
        let Some(s) = self.writer.dialog.as_mut().and_then(|d| d.shown.take()) else { return self.writer.dialog.is_some() };
        let other = self.dialog.replace(*s);
        self.dialog_wheel(dy);
        let s = std::mem::replace(&mut self.dialog, other);
        if let Some(d) = &mut self.writer.dialog {
            d.shown = s.map(Box::new);
        }
        true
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
            // The line from the text to the side of the page is painted with the page.
            let dash = render::Dash::Dashed;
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
        self.enter_edge(footer, true);
    }
    /// Ctrl+PgUp and Ctrl+PgDn: to the header or the footer of the page, and back to the text.
    pub(super) fn edit_page_edge(&mut self, footer: bool) {
        let here = match self.view() {
            Some(View::Word(v)) if v.slides.is_none() => v.editing_story(),
            _ => return,
        };
        if here {
            self.writer_op(Extra::ExitHeaderFooter);
        } else if !self.enter_edge(footer, false) {
            self.notify(if footer { "Esta página no tiene pie: con un doble clic en el margen de abajo se crea" } else { "Esta página no tiene encabezado: con un doble clic en el margen de arriba se crea" });
        }
    }
    /// Puts the cursor in the header or the footer, making it with `create`. Whether there is one.
    pub(super) fn enter_edge(&mut self, footer: bool, create: bool) -> bool {
        self.in_word(|v, f| {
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
            if area(e).is_none() && !create {
                return Ok(false);
            }
            // It has none without pages.
            if v.is_web() {
                v.set_web(false);
                v.as_on_screen(f, 0.);
            }
            let e = v.editor().ok_or("sin editor")?;
            if area(e).is_none() {
                v.edit(f, |e, s| e.set_header_text(s, footer, &Default::default()))?;
            }
            let id = v.editor().and_then(area).ok_or("no se ha podido crear")?;
            v.enter_story();
            let s = document::edit::TextPos { p: id, i: 0 };
            v.go_to_pos((s, s));
            Ok(true)
        })
        // What went wrong is already said.
        .unwrap_or(true)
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
            // Only while it is seen.
            if ly >= area[1] && ly + 22. <= area[1] + area[3] && x + 12. + lw + bw <= area[0] + area[2] {
                self.areas.push(([x + 12. + lw, ly, bw, 22.], Action::Writer(Extra::ExitHeaderFooter)));
            }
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
