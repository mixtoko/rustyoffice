//! Word document editing.
use super::*;
use document::edit::{Editor, CharFormat, ParaFormat, Clip, Selection};
use document::Align;

/// What was copied from a document, with its format.
pub(super) struct CopiedDoc {
    tab: u64,
    text: String,
    clip: Arc<Clip>,
    /// They are whole words: the spaces around are put where they go.
    words: bool,
}
pub(super) const LINE_SPACINGS: [f32; 5] = [1., 1.15, 1.5, 2., 3.];

pub(super) fn table_options() -> Vec<bar::Choice> {
    vec![
        rule(),
        op("Insertar fila debajo", "", Action::TableCells(false, false)),
        op("Insertar columna a la derecha", "", Action::TableCells(true, false)),
        op("Eliminar fila", "", Action::TableCells(false, true)),
        op("Eliminar columna", "", Action::TableCells(true, true)),
        op("Eliminar tabla", "", Action::RemoveTable),
    ]
    .into_iter()
    .chain(App::layout_table_options())
    .collect()
}

/// A format of the letters or of their paragraphs.
pub(super) enum Format {
    Letters(CharFormat),
    Paragraph(ParaFormat),
}
/// How long it is said that a field no longer takes its value from the data of the document.
const UNLINKED_SEEN: std::time::Duration = std::time::Duration::from_secs(8);

impl App {
    pub fn new_document(&mut self) {
        let n = (1..).find(|n| !self.tabs.iter().any(|p| p.title == trf!("Documento {}", n))).unwrap_or(1);
        self.begin(crate::templates::Kind::Writer, trf!("Documento {}", n), App::blank_document);
    }
    /// Tells a document its name and its properties, for the fields that show them. One never saved
    /// goes by the name of its tab, and by who uses the program.
    pub(super) fn tell_word(p: &mut super::Tab, f: &mut Fonts) {
        let View::Word(v) = &mut p.view else { return };
        let Some(e) = v.editor_mut() else { return };
        let mut now = e.doc.field_data.clone();
        let path = crate::mcp::shown(&p.path).to_string_lossy();
        now.path = Some(if path.is_empty() { p.title.as_str().into() } else { (&*path).into() });
        match &p.props {
            Some(x) => (now.title, now.subject, now.author) = (x.0.title.clone(), x.0.subject.clone(), x.0.author.clone()),
            None if path.is_empty() && now.author.is_empty() => now.author = crate::settings::user_name(),
            None => {}
        }
        if now == e.doc.field_data {
            return;
        }
        e.doc.field_data = now;
        let mut shown = false;
        document::all_paragraphs(&e.doc, &mut |p| shown |= p.chunks.iter().any(|t| matches!(t.content, document::RunContent::Field(_))));
        if shown {
            v.relayout(f);
        }
    }
    fn blank_document(&mut self, title: String) {
        let mut v = WordView::fresh(vec![]);
        let e = Editor::from_package(crate::templates::blank_document(&crate::settings::current())).unwrap_or_else(|_| Editor::blank());
        v.set_editor(e, &mut self.fonts);
        v.to_start();
        self.add_tab(title, View::Word(Box::new(v)));
    }
    /// Prepares editing when the cursor is placed. If it cannot, the reason is recorded.
    pub(super) fn prepare_word(&mut self) -> Result<(), String> {
        self.check_lock()?;
        self.load_word()
    }
    /// The same for what only reads: also in a document opened read-only.
    pub(super) fn load_word(&mut self) -> Result<(), String> {
        self.load_word_for(false)
    }
    /// To put the cursor where the text was clicked: that needs only the pages that can be seen.
    pub(super) fn click_word(&mut self) -> Result<(), String> {
        self.check_lock()?;
        self.load_word_for(true)
    }
    fn load_word_for(&mut self, click: bool) -> Result<(), String> {
        let p = self.tabs.get_mut(self.current).ok_or("no hay nada abierto")?;
        let View::Word(v) = &mut p.view else { return Err("no es un documento".into()) };
        // Edits apply to the real document, not to the mail merge preview.
        if self.ribbon.looking && v.preview_row().is_some() {
            return Ok(());
        }
        v.exit_preview();
        if p.is_loading {
            return Err("Espera a que termine de leerse para editar".into());
        }
        if v.is_editing() {
            return Ok(());
        }
        if let Some(e) = &v.read_only {
            return Err(e.clone());
        }
        if p.warnings.iter().any(|a| a == odf::text::UNREAD || a == odf::CUT) {
            return Err("El archivo no se ha podido leer entero: no se edita para no estropearlo".into());
        }
        let Some(b) = crate::formats::read_unchanged(&p.path, p.stamp) else {
            self.reload();
            return Err("El archivo ha cambiado: se vuelve a leer".into());
        };
        // An odd document must not bring the application down.
        let fonts = &mut self.fonts;
        let (em, id) = (self.sender.clone(), p.id);
        let path: std::sync::Arc<str> = crate::mcp::shown(&p.path).to_string_lossy().into();
        let r = b.map_err(|e| e.to_string()).and_then(|b| {
            catch_unwind(AssertUnwindSafe(|| Editor::new(b).map(|mut e| {
                e.doc.field_data.path = Some(path);
                if click {
                    v.set_editor_here(e, fonts, move || em(Event::WriterLayout(id)))
                } else {
                    v.set_editor(e, fonts)
                }
            }))).unwrap_or_else(|_| Err("tiene algo que RustyOffice no sabe cambiar".into()))
        });
        if let (Ok(()), View::Word(v)) = (&r, &mut p.view) {
            use ooxml::protection::Allows;
            let zones = v.editor_mut().is_some_and(|e| e.has_open_zones());
            let said = v.editor().and_then(|e| e.protection()).map(|p| match p.allows {
                Allows::Nothing | Allows::Comments if zones => "Documento protegido: solo se puede cambiar lo que está marcado",
                Allows::Forms => "Formulario protegido: pulsa en un campo, o Tabulador para ir al siguiente",
                Allows::Nothing => "Documento protegido, solo de lectura. Se quita en Herramientas > Proteger el documento",
                Allows::Comments => "Documento protegido: solo se pueden poner comentarios. Se quita en Herramientas > Proteger el documento",
                Allows::Tracked => "Documento protegido: todos los cambios quedan registrados. Se quita en Herramientas > Proteger el documento",
            });
            if let Some(s) = said {
                p.note = Some(s.into());
            }
        }
        let View::Word(v) = &mut p.view else { return r };
        // One that is gone may come back.
        if let Some(e) = r.as_ref().err().filter(|_| p.path.exists()) {
            v.read_only = Some(trf!("No se puede editar: {}", e));
        }
        r.map_err(|e| trf!("No se puede editar: {}", e))
    }
    /// Changes the current document and shows the failure, if any.
    pub(super) fn in_word<T>(&mut self, f: impl FnOnce(&mut WordView, &mut Fonts) -> Result<T, String>) -> Option<T> {
        let r = self.prepare_word();
        let p = self.tabs.get_mut(self.current)?;
        let View::Word(v) = &mut p.view else { return None };
        let r = r.and_then(|_| f(v, &mut self.fonts));
        match r {
            Ok(x) => {
                let unlinked = v.editor_mut().is_some_and(|e| std::mem::take(&mut e.unlinked));
                if unlinked {
                    self.unlinked = Some((p.id, std::time::Instant::now()));
                }
                // It stays while the rest of the word is typed.
                let unlinked = self.unlinked.is_some_and(|(t, at)| t == p.id && at.elapsed() < UNLINKED_SEEN);
                let unlinked = unlinked.then(|| crate::lang::tr("Este campo tomaba su valor de los datos del documento: ahora se queda con lo que escribas, y esos datos no cambian").to_string());
                p.note = v.writes_out_of_box().then(|| crate::lang::tr("El texto no cabe en el cuadro: hazlo más alto o marca «Ajustar el alto al texto» en su tamaño").to_string()).or(unlinked);
                self.find_again_here();
                Some(x)
            }
            Err(e) => {
                p.note = Some(e);
                None
            }
        }
    }
    pub(super) fn edit_word(&mut self, op: impl FnOnce(&mut Editor, Selection) -> Result<Selection, String>) {
        self.edit_word_boxed(Box::new(op));
    }
    fn edit_word_boxed(&mut self, op: crate::word_view::Operation) {
        let mut unrecorded = false;
        self.in_word(|v, f| {
            let r = v.edit_boxed(f, op);
            unrecorded = v.editor_mut().is_some_and(|e| std::mem::take(&mut e.unrecorded)) && r.is_ok();
            r
        });
        if unrecorded && !std::mem::replace(&mut self.told_unrecorded, true) {
            self.notify("Este cambio no queda registrado: no se podrá rechazar");
        }
    }
    /// The same with a break: if the text goes on in another page, that page is seen.
    pub(super) fn break_page(&mut self, op: impl FnOnce(&mut Editor, Selection) -> Result<Selection, String>) {
        let page = |a: &Self| if let Some(View::Word(v)) = a.view() { v.cursor_page() } else { 0 };
        let was = page(self);
        self.edit_word(op);
        if page(self) != was {
            if let Some(v) = self.text_view() {
                v.reveal_page();
            }
        }
    }
    /// What an order asks of the text, seen how the selected one is.
    pub(super) fn format_of(&mut self, a: Action) -> Option<Format> {
        let Some(View::Word(v)) = self.view() else { return None };
        let x = v.appearance();
        let character = match a {
            Action::Bold => Some(CharFormat::Bold(!x.bold)),
            Action::Italic => Some(CharFormat::Italic(!x.italic)),
            Action::Underline => Some(CharFormat::Underline(!x.underline)),
            Action::Strike => Some(CharFormat::Strike(!x.strike)),
            Action::Size(d) => Some(CharFormat::Grow(d)),
            Action::SetSize(i) => Some(CharFormat::Size(i as f32 / 10.)),
            Action::Font(f) => Some(CharFormat::Font(f.into())),
            Action::Color(false, c) => Some(CharFormat::Color(c)),
            Action::Color(true, c) => Some(CharFormat::Background(c)),
            Action::ClearFormat => Some(CharFormat::Clear),
            _ => None,
        };
        if let Some(c) = character {
            return Some(Format::Letters(c));
        }
        let paragraph = match a {
            // Left and right as they are seen: in a right-to-left paragraph they are the end and the start.
            Action::HAlign(i) => Some(ParaFormat::Align([Align::Left, Align::Center, Align::Right, Align::Justified][if x.rtl == Some(true) && i % 2 == 0 { 2 - i } else { i } as usize % 4])),
            Action::Style(i) => v.style(i as usize).map(ParaFormat::Style),
            Action::ListText(n) => Some(ParaFormat::List((x.list != 1 + n as u8).then_some(n))),
            Action::Indent(d) => Some(ParaFormat::Level(d as i32)),
            Action::LineRule(i) => Some(ParaFormat::LineSpacing(LINE_SPACINGS[i as usize % LINE_SPACINGS.len()])),
            _ => None,
        };
        paragraph.map(Format::Paragraph)
    }
    pub(super) fn word_cmd(&mut self, a: Action) -> Option<WindowCommand> {
        if matches!(a, Action::Copy | Action::Cut) {
            if let Some(r) = self.copy_writer_object(a == Action::Cut) {
                return r;
            }
            // Just opened, only its pages are known: not its tables nor its format.
            let _ = self.load_word();
            let (id, apart) = (self.tabs.get(self.current)?.id, self.word_spaces());
            let Some(View::Word(v)) = self.view() else { return None };
            let mut s = v.copy();
            let several = v.has_ranges();
            // Whole words go without the space after them: where they are pasted they get those they need.
            let words = v.current_selection().filter(|_| apart && !several).zip(v.editor()).and_then(|(s, e)| e.words_of(s));
            let r = match words {
                Some(w) => v.editor().and_then(|e| if a == Action::Cut { e.copy_to_cut(w) } else { e.copy(w) }),
                None => v.crop(a == Action::Cut),
            };
            // An equation is not among the letters of the page: alone, it is what it says.
            if s.trim().is_empty() {
                s = v.selection_excerpt(false).and_then(|x| x.only_equations()).unwrap_or(s);
            }
            if s.is_empty() {
                // Nor is a picture: alone, it goes as when it is chosen.
                if let Some(id) = v.lone_object() {
                    self.choose_objects(&[id]);
                    return self.copy_writer_object(a == Action::Cut).flatten();
                }
                if !r.as_ref().is_some_and(document::edit::Editor::only_whole) {
                    return None;
                }
            }
            let pictures = r.as_ref().filter(|_| s.is_empty()).map(document::edit::Editor::only_drawings).unwrap_or_default();
            self.copy_html(a == Action::Cut);
            self.offer_pictures(&pictures);
            let r = r.map(Arc::new);
            // Not cut if it could not be pasted.
            let words = words.is_some();
            let whole = r.as_ref().is_none_or(|r| self.copy_whole_text(r, words));
            if let Some(r) = &r {
                self.writer_editor(|e| e.keep_for(r));
            }
            self.copy = r.map(|r| CopiedDoc { tab: id, text: s.clone(), clip: r, words });
            if a == Action::Cut && whole {
                self.edit_word(|e, s| if words { e.cut_words(s) } else { e.cut(s) });
            }
            return Some(WindowCommand::Copy(s));
        }
        if a == Action::Image {
            self.prepare_word().map_err(|e| self.notify(e)).ok()?;
            self.forget_replacing();
            return Some(WindowCommand::Image(self.tabs[self.current].id));
        }
        // Needed to know the state of the selection.
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        match self.format_of(a) {
            Some(_) if self.format_chosen(a).is_some() => return None,
            Some(Format::Letters(c)) => {
                self.in_word(|v, f| v.format_value(f, c));
                return None;
            }
            Some(Format::Paragraph(p)) => {
                let style = matches!(p, ParaFormat::Style(_));
                self.in_word(|v, f| {
                    v.edit(f, |e, s| e.paragraphs_with(s, &p))?;
                    if style {
                        v.refresh_styles();
                    }
                    Ok(())
                });
                return None;
            }
            None => {}
        }
        match a {
            Action::Undo | Action::Redo => {
                self.unlinked = None;
                self.in_word(|v, f| {
                    v.undo(f, a == Action::Redo);
                    Ok(())
                });
                self.refresh_styles_panel();
            }
            Action::Backspace => self.erase(1, false),
            Action::Page(q) => self.edit_word(|e, s| e.page(s, q)),
            Action::PageBreak => self.break_page(|e, s| e.page_break(s)),
            Action::Table(f, c) => self.edit_word(|e, s| e.insert_table(s, f as usize, c as usize)),
            // All the chosen ones go, and not only the one of the cursor.
            Action::TableCells(column, true) => self.edit_word(|e, s| if column { e.remove_columns(s) } else { e.remove_rows(s) }),
            Action::TableCells(column, removes) => self.edit_word(|e, s| e.table(s.1, column, removes)),
            Action::RemoveTable => self.edit_word(|e, s| e.remove_table(s.1)),
            _ => {}
        }
        None
    }
    /// What was just put in the text stays chosen, to give it its size or its caption; typing
    /// goes on after it.
    pub(super) fn choose_written(&mut self) {
        let new = self.vw_layout().and_then(|v| {
            let mut at = v.current_selection()?.1;
            at.i = at.i.checked_sub(1)?;
            v.with_editor(|e| e.object_at(at)).flatten()
        });
        if let Some(id) = new {
            self.choose_object(id);
        }
    }
    pub(super) fn set_image(&mut self, id: u64, path: PathBuf) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
        if self.area_picture_for(id) {
            return self.give_area_picture(&path);
        }
        let replaces = self.picture_to_replace(id);
        match super::pictures::from_file(&path, &mut self.fonts) {
            Ok(p) => {
                if let Some(old) = replaces {
                    return self.replace_picture(old, p);
                }
                self.edit_word(|e, s| e.paste_in_gap(s, |e| e.insert_picture(s, p.bytes, p.svg, p.ext, p.size.0, p.size.1)));
                self.choose_written();
                if let Some(n) = p.note {
                    self.notify(n);
                }
            }
            Err(e) => self.notify(trf!("No se ha insertado: {}", e)),
        }
    }
    /// Whether the document in view can be edited, for its cursor.
    pub(super) fn tell_locked(&mut self) {
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        if let View::Word(v) = &mut p.view {
            v.locked = p.modify.locked || p.is_loading;
        }
    }
    pub(super) fn word_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> bool {
        if self.form_key(k, m) {
            return true;
        }
        self.tell_locked();
        let Some(View::Word(v)) = self.view() else { return false };
        if v.slides.is_some() {
            return false;
        }
        // Without a cursor, keys move the page; what is typed needs one, and so do the ends of the text.
        // The one of a document just opened is at its start, and the editor is made now.
        let (waited, unread) = (v.waits() || v.found_unread(), !v.is_editing());
        let mut show = false;
        if waited && !m.alt {
            let moves = matches!(k, Key::Left | Key::Right | Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End);
            let edits = matches!(k, Key::Delete | Key::Backspace | Key::Tab | Key::Enter | Key::Char(' ')) && (!m.ctrl || k == Key::Enter);
            if moves || edits {
                // The end of the text is not among the pages that can be seen.
                let far = m.ctrl && k == Key::End;
                if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    if moves {
                        v.read_from_here();
                    }
                }
                if let Err(e) = if far { self.prepare_word() } else { self.click_word() } {
                    if let Some(p) = self.tabs.get_mut(self.current) {
                        p.note = Some(e);
                    }
                    return false;
                }
                show = edits;
            }
        }
        let Some(View::Word(v)) = self.view() else { return false };
        if !v.with_cursor() {
            let types = matches!(k, Key::Char(c) if c != ' ') && !m.ctrl && !m.alt && text.is_some_and(|t| t.chars().any(|c| !c.is_control()));
            if !(types || k == Key::Enter && !m.ctrl || m.ctrl && matches!(k, Key::Home | Key::End)) {
                return false;
            }
            if let Err(e) = self.prepare_word() {
                if let Some(p) = self.tabs.get_mut(self.current) {
                    p.note = Some(e);
                }
                return false;
            }
            show = waited;
        }
        let moves = matches!(k, Key::Left | Key::Right | Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End);
        if unread && !moves && !m.ctrl && !m.alt && self.begin_form(k, m) {
            return true;
        }
        if show {
            // Where the cursor was shown, and there goes the view: nothing changes out of sight.
            if let Some((v, s)) = self.text_view().and_then(|v| v.current_selection().map(|s| (v, s))) {
                v.go_to_pos(s);
            }
        }
        let Some(View::Word(v)) = self.view() else { return false };
        if !v.with_cursor() {
            return false;
        }
        if moves {
            if self.prepare_word().is_err() {
                return false;
            }
            let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
            if m.ctrl && matches!(k, Key::Home | Key::End) {
                v.prepare_edge(&mut self.fonts, k == Key::Home, m.shift);
            }
            return v.move_cursor(k, m.shift, m.ctrl);
        }
        let (in_table, in_list, at_line_start) = (v.in_table(), v.in_list(), v.at_line_start());
        match k {
            Key::Esc if v.editing_story() => {
                self.writer_op(super::writer::Extra::ExitHeaderFooter);
            }
            Key::Esc => {
                // From a note, back to its mark in the text.
                let Some(s) = v.current_selection().and_then(|s| v.editor()?.note_reference(s.1.p)) else { return false };
                if let Some(v) = self.text_view() {
                    v.go_to_pos((s, s));
                }
                return true;
            }
            Key::Backspace | Key::Delete => {
                if self.text_view().is_some_and(|v| v.choose_code(k == Key::Backspace)) {
                    return true;
                }
                let d = if k == Key::Backspace { -1 } else { 1 };
                self.note_erasing(d, m.ctrl);
                self.erase(d, m.ctrl);
                self.note_erased();
            }
            Key::Enter if m.ctrl => self.break_page(|e, s| e.page_break(s)),
            Key::Enter if m.shift => self.edit_word(|e, s| e.write(s, "\n", &[])),
            Key::Enter => {
                let look = v.next_letters();
                if !self.accept_completion() && !self.auto_line() {
                    self.autocorrect_word("", true);
                    self.edit_word(|e, s| {
                        if let Some(r) = e.split_over_table(s) {
                            return r;
                        }
                        if look.is_empty() {
                            return e.split(s);
                        }
                        e.as_one(|e| {
                            let (r, style) = (e.split(s)?, |e: &Editor, p| e.paragraph(p).map(|p| p.prop.style.clone()));
                            // Bold put on or off at the end of a line is for the next one, but that after a title.
                            if e.len(r.1.p) > 0 || style(e, r.1.p) != style(e, s.0.p) {
                                return Ok(r);
                            }
                            e.format_value(r, &look)
                        })
                    });
                }
            }
            Key::Tab if in_table => {
                self.autocorrect_cell_left();
                self.edit_word(|e, s| e.adjacent_cell(s.1, if m.shift { -1 } else { 1 }))
            }
            Key::Tab if in_list && at_line_start || m.shift => self.edit_word(|e, s| e.paragraphs_with(s, &ParaFormat::Level(if m.shift { -1 } else { 1 }))),
            // Over several items it changes their level.
            Key::Tab if v.over_items() => self.edit_word(|e, s| e.paragraphs_with(s, &ParaFormat::Level(1))),
            Key::Tab => {
                self.in_word(|v, f| v.write(f, "\t"));
            }
            Key::Char(_) if !m.ctrl => {
                let s: String = text.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if s.is_empty() {
                    return false;
                }
                self.note_typing(&s);
                self.direction_of_typed(&s);
                let (over, apart) = (self.habits.overtype, self.word_spaces());
                self.in_word(|v, f| match v.current_selection().is_some_and(|s| s.0 == s.1) {
                    true if over => v.write_over(f, &s),
                    false if apart => v.write_on_words(f, &s),
                    _ => v.write(f, &s),
                });
                if !self.auto_list(&s) {
                    self.autocorrect(&s);
                }
                self.note_typed();
            }
            _ => return false,
        }
        true
    }
    pub(super) fn paste_word(&mut self, s: &str, values: bool) {
        let id = self.tabs.get(self.current).map(|p| p.id);
        // What is copied right here keeps its format.
        let same = self.copy.as_ref().filter(|c| c.text.trim_end() == s.replace("\r\n", "\n").trim_end());
        let words = same.is_some_and(|c| c.words) && self.word_spaces();
        let custom = same.filter(|c| !values && Some(c.tab) == id).map(|c| c.clip.clone());
        if custom.is_some() {
            self.pasting.took = Some(super::paste_look::Took::Own);
        }
        let html = self.writer.html.take().filter(|_| !values && custom.is_none());
        let (keep, apart) = (self.keeps_look(), self.word_spaces() && !words);
        self.edit_word(|e, sel| {
            let sel = if apart { e.words_under(sel, s) } else { sel };
            let paste = |e: &mut Editor| match (custom, html) {
                (Some(r), _) => e.paste(sel, &r),
                // With format if possible; otherwise, as text.
                (None, Some(h)) => e.paste_html_as(sel, &h, keep).or_else(|_| e.paste_text(sel, s)),
                (None, None) => e.paste_text(sel, if words { s.trim_end_matches(' ') } else { s }),
            };
            if words { e.put_words(sel, paste) } else { e.paste_in_gap(sel, paste) }
        });
    }
    /// Whether the spaces around whole words are put right when they are cut, deleted, moved or pasted.
    pub(super) fn word_spaces(&self) -> bool {
        self.auto_rules(true).is_some_and(|r| r.word_spaces)
    }
    /// What is chosen, or what is beside the cursor, with Delete or Backspace.
    pub(super) fn erase(&mut self, d: i32, word: bool) {
        let words = self.word_spaces();
        self.edit_word(|e, s| {
            if s.0 == s.1 {
                e.delete_forward(s.1, d, word)
            } else if let Some(r) = if d < 0 { e.delete_whole_cells(s) } else { None } {
                r
            } else if words && e.words_of(s).is_some() {
                e.delete_words(s, d < 0)
            } else if d < 0 {
                e.delete(s)
            } else {
                e.delete_onwards(s)
            }
        });
    }
    pub(super) fn word_replace(&mut self, a: &str, all: bool) {
        let Some(de) = self.query.as_ref().map(|b| b.text.clone()) else { return };
        let look = self.shared.new_format.clone();
        if de.is_empty() && (self.shared.format.empty() || a.is_empty() && look.empty()) {
            return;
        }
        let before = match self.view() {
            Some(View::Word(v)) if !all && v.match_in_art().is_some() => Some(v.matches.len()),
            _ => None,
        };
        let Some(n) = self.in_word(|v, f| v.replace(f, &de, a, &look, all)) else { return };
        if all {
            self.notify(if n == 1 { "1 cambio".into() } else { trf!("{} cambios", n) });
        } else if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            match before {
                // The next one took its place, unless it is still a result.
                Some(n) => v.next((v.matches.len() >= n) as i32),
                None => v.next_after_cursor(),
            }
        }
    }
}
