//! Everyday tools of RustyWriter: whole cells, several rows at once, paragraphs moved and sorted,
//! the language of a text, the order of the objects, pictures replaced and saved, word count.
use ooxml::light_sort::LightSort as _;
use super::dialog::{Dialog, Target, Value};
use super::*;
use crate::ui::dialog::{Content, Control, Dialog as Window};
use crate::word_view::more::{thousands, Statistics};
use document::edit::{CharFormat, Depth, ParaFormat, TablePart, Wrapper};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Tool {
    // Tables.
    SelectMenu,
    Select(TablePart),
    InsertMany,
    FitColumns,
    // Paragraphs.
    Move(bool),
    SortText,
    Spacing(bool),
    Line,
    // Text.
    LanguageMenu,
    Language(u8),
    GoToPage,
    WordCount,
    // Objects.
    OrderMenu,
    Order(Depth),
    /// Upside down with `true`.
    Flip(bool),
    ReplacePicture,
    SavePicture,
    // Styles.
    UpdateStyle,
    LoadStyles,
    // The whole document.
    Cover,
    RemoveCover,
    BlankPage,
    /// The colours and the letters of the theme.
    Colors,
    // Review.
    DeleteComments,
    HideComments,
    NextComment(bool),
    /// Accepts or rejects the change here and goes to the next one.
    DecideNext(bool),
}
const fn tool(t: Tool) -> Action {
    Action::WriterLayout(Am::Tool(t))
}
/// Offered even without their dictionary.
const LANGUAGES: [&str; 13] = ["es-ES", "en-US", "en-GB", "fr-FR", "de-DE", "it-IT", "pt-PT", "pt-BR", "ca-ES", "gl-ES", "eu-ES", "nl-NL", "pl-PL"];
/// Not in any language: it is not checked.
const NOT_CHECKED: &str = "zxx";
const NO_CURSOR: &str = "Pon el cursor en el texto del documento";

/// Languages for a text: that of who writes, those with a dictionary and the usual ones.
pub(in crate::ui) fn languages(installed: &[String]) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for l in std::iter::once(crate::word_view::spelling::default_lang().to_string()).chain(installed.iter().map(|c| c.replace('_', "-"))).chain(LANGUAGES.iter().map(|c| c.to_string())) {
        if !v.contains(&l) {
            v.push(l);
        }
    }
    v.truncate(200);
    v
}
/// The order for the language of the text, in the Tools menu.
pub(super) fn text_language(mark: &dyn Fn(bool, &str) -> String) -> bar::Choice {
    op(mark(false, "Idioma del texto elegido…"), "", tool(Tool::LanguageMenu))
}
/// Taken back, the dashes are there and writing goes on after them.
fn dashes_to_line(e: &mut document::edit::Editor, s: document::edit::Selection) -> Result<document::edit::Selection, String> {
    let mark = e.step_mark();
    let r = e.dashes_to_line(s)?;
    e.step_leaves_cursor(mark, (s.1, s.1), r);
    Ok(r)
}
/// The list that what is written at the start of a paragraph asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Marked {
    /// That of the button: with numbers or not.
    Usual(bool),
    /// One of the numbered ones to choose from, or that with this format and these signs.
    Library(usize),
    Signs(&'static str, &'static str),
}
fn list_mark(t: &str) -> Option<Marked> {
    Some(match t {
        "- " | "* " | "• " => Marked::Usual(false),
        "1. " => Marked::Usual(true),
        "1) " => Marked::Library(1),
        "(1) " => Marked::Library(2),
        "a) " => Marked::Library(5),
        // With a capital and a full stop it may be the initial of a name.
        "A) " => Marked::Signs("upperLetter", "%1)"),
        "a. " => Marked::Signs("lowerLetter", "%1."),
        "(a) " => Marked::Signs("lowerLetter", "(%1)"),
        "i. " => Marked::Signs("lowerRoman", "%1."),
        "i) " => Marked::Signs("lowerRoman", "%1)"),
        "(i) " => Marked::Signs("lowerRoman", "(%1)"),
        "I) " => Marked::Signs("upperRoman", "%1)"),
        _ => return None,
    })
}
impl Marked {
    fn start(self, e: &mut document::edit::Editor, s: document::edit::Selection) -> Result<document::edit::Selection, String> {
        let library = |i: usize| document::edit::number_library().swap_remove(i);
        let levels = match self {
            Marked::Usual(numbers) => return e.paragraphs_with(s, &ParaFormat::List(Some(numbers))),
            Marked::Library(i) => library(i),
            Marked::Signs(format, text) => {
                // The levels below, as those of the lists with that sign.
                let mut v = library(if text.starts_with('(') { 2 } else if text.ends_with(')') { 1 } else { 0 });
                (v[0].format, v[0].text) = (format.into(), text.into());
                v
            }
        };
        e.set_list(s, &levels)
    }
}

struct Counted(Statistics);
impl Content for Counted {
    fn title(&self) -> String {
        "Contar palabras".into()
    }
    fn width(&self) -> f32 {
        400.
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn rows(&self, _: &Window) -> Vec<Vec<Control>> {
        let line = |name: &str, all: String, chosen: String| {
            let cell = |w: f32, s: String| Control::Column(w, vec![vec![Control::Label(s)]]);
            vec![cell(180., crate::lang::tr(name).to_string()), cell(90., all), cell(90., chosen)]
        };
        let s = &self.0;
        let mut v = vec![line("", crate::lang::tr("Documento").to_string(), if s.chosen.is_some() { crate::lang::tr("Selección").to_string() } else { String::new() })];
        for (i, name) in ["Palabras", "Caracteres", "Caracteres sin espacios"].into_iter().enumerate() {
            v.push(line(name, thousands(s.all[i]), s.chosen.map_or(String::new(), |c| thousands(c[i]))));
        }
        v.push(line("Párrafos", thousands(s.paragraphs), String::new()));
        v.push(line("Páginas", thousands(s.pages), String::new()));
        v
    }
    fn accept(&mut self, _: &mut App, _: &mut Window) -> Result<(), String> {
        Ok(())
    }
}

impl App {
    pub(super) fn select_options() -> Vec<bar::Choice> {
        vec![
            op("Seleccionar ▸", "", tool(Tool::SelectMenu)),
            op("Insertar varias filas o columnas…", "", tool(Tool::InsertMany)),
            op("Ancho óptimo de las columnas", "", tool(Tool::FitColumns)),
            Self::fit_window_option(),
        ]
    }
    /// In the Tools menu.
    pub(super) fn text_tools(mark: &dyn Fn(bool, &str) -> String) -> Vec<bar::Choice> {
        vec![
            text_language(mark),
            op(mark(false, "Ordenar párrafos…"), "", tool(Tool::SortText)),
            op(mark(false, "Contar palabras…"), "", tool(Tool::WordCount)),
        ]
    }
    pub(in crate::ui) fn view_tools(&self) -> Vec<bar::Choice> {
        vec![op(format!("     {}", crate::lang::tr("Ir a la página…")), "Ctrl+G", tool(Tool::GoToPage))]
    }
    pub(in crate::ui) fn spacing_options(&self) -> Vec<bar::Choice> {
        if !self.is_word_layout() {
            return vec![];
        }
        vec![rule(), op("Más espacio entre párrafos", "", tool(Tool::Spacing(true))), op("Menos espacio entre párrafos", "", tool(Tool::Spacing(false)))]
    }
    pub(in crate::ui) fn line_option() -> bar::Choice {
        op("Línea horizontal", "", tool(Tool::Line))
    }
    pub(in crate::ui) fn next_change_options() -> [bar::Choice; 2] {
        [op("Aceptar y pasar al siguiente", "", tool(Tool::DecideNext(true))), op("Rechazar y pasar al siguiente", "", tool(Tool::DecideNext(false)))]
    }
    pub(in crate::ui) fn comment_options(&self) -> Vec<bar::Choice> {
        let Some(View::Word(v)) = self.view() else { return vec![] };
        if v.document().is_none_or(|d| d.comments.is_empty()) {
            return vec![];
        }
        let shown = format!("{}{}", if v.comments_hidden() { "     " } else { "✓ " }, crate::lang::tr("Ver los comentarios"));
        vec![op("Comentario siguiente", "", tool(Tool::NextComment(true))), op("Comentario anterior", "", tool(Tool::NextComment(false))), op(shown, "", tool(Tool::HideComments)), op("Eliminar todos los comentarios", "", tool(Tool::DeleteComments))]
    }
    /// In the menu of an object.
    pub(super) fn object_tools(image: bool, shape: bool, wrapper: Wrapper) -> Vec<bar::Choice> {
        let mut v = vec![];
        if wrapper != Wrapper::Inline {
            v.push(op("Orden ▸", "", tool(Tool::OrderMenu)));
        }
        if image || shape {
            v.extend([op("Voltear horizontalmente", "", tool(Tool::Flip(false))), op("Voltear verticalmente", "", tool(Tool::Flip(true)))]);
        }
        if image {
            v.push(op("Formato de imagen…", "", Action::Dialog(crate::ui::dialog::Act::Open(crate::ui::dialog::Open::Picture))));
            v.extend([App::cut_out_choice(), App::recolor_choice(), App::filter_choice(), App::image_map_choice()]);
            v.extend([op("Reemplazar imagen…", "", tool(Tool::ReplacePicture)), op("Guardar imagen…", "", tool(Tool::SavePicture))]);
        }
        v
    }

    pub(super) fn tool_cmd(&mut self, t: Tool) -> Option<WindowCommand> {
        match t {
            Tool::SelectMenu => {
                let v = [("Celda", TablePart::Cell), ("Fila", TablePart::Row), ("Columna", TablePart::Column), ("Tabla", TablePart::Table)].map(|(s, p)| op(s, "", tool(Tool::Select(p))));
                self.open_menu(self.mouse.0, self.mouse.1, v.into());
            }
            Tool::Select(part) => {
                self.in_word(|v, _| {
                    let s = v.current_selection().ok_or(NO_CURSOR)?;
                    let n = v.editor().ok_or(NO_CURSOR)?.select_cells(s.1.p, part)?;
                    v.go_to_pos(n);
                    Ok(())
                });
            }
            Tool::InsertMany => {
                let fields = vec![
                    ("Insertar", Value::Choose(0, vec!["Filas".into(), crate::lang::trc("menú", "Columnas").into()])),
                    ("Cantidad", Value::Text(TextField::new("2"))),
                    ("Dónde", Value::Choose(1, vec!["Antes".into(), "Después".into()])),
                ];
                let d = Dialog::new("Insertar filas o columnas", Target::InsertMany, fields, self.layout_tab());
                self.open_layout_dialog(d);
            }
            Tool::FitColumns => self.fit_columns(),
            Tool::Move(up) => self.edit_word(|e, s| e.move_paragraphs(s, up)),
            Tool::SortText => self.open_sort_text(false),
            Tool::Spacing(more) => self.edit_word(|e, s| e.more_spacing(s, more)),
            Tool::Line => self.edit_word(|e, s| e.insert_line(s)),
            Tool::LanguageMenu => self.language_menu(),
            Tool::Language(i) => {
                let l = match i {
                    0 => String::new(),
                    1 => NOT_CHECKED.into(),
                    i => languages(&::spellcheck::available()).get(i as usize - 2)?.clone(),
                };
                if matches!(self.view(), Some(View::Slides(_))) {
                    self.set_slide_language(l);
                    return None;
                }
                self.edit_word(|e, s| {
                    // Nothing chosen: the paragraph.
                    let all = if s.0 == s.1 { (document::edit::TextPos { i: 0, ..s.1 }, document::edit::TextPos { i: e.len(s.1.p), ..s.1 }) } else { s };
                    e.format_value(all, &[CharFormat::Language(l)])?;
                    Ok(s)
                });
            }
            Tool::GoToPage => {
                self.as_printed();
                let (n, all) = self.vw_layout().map(|v| (v.page_here() + 1, v.pages.len()))?;
                let d = Dialog::new(&trf!("Ir a la página (de 1 a {})", all), Target::GoToPage, vec![("Página", Value::Text(TextField::new(&n.to_string())))], self.layout_tab());
                self.open_layout_dialog(d);
            }
            Tool::WordCount => {
                if let Err(e) = self.prepare_word() {
                    self.notify(e);
                    return None;
                }
                let s = self.vw_layout().and_then(|v| v.statistics())?;
                self.open_dialog(Box::new(Counted(s)), vec![], 1);
            }
            Tool::OrderMenu => {
                let v = [("Traer al frente", Depth::Front), ("Adelante un puesto", Depth::Forward), ("Atrás un puesto", Depth::Backward), ("Enviar al fondo", Depth::Back)].map(|(s, d)| op(s, "", tool(Tool::Order(d))));
                self.open_menu(self.mouse.0, self.mouse.1, v.into());
            }
            Tool::Order(to) => {
                let id = self.refreshed_selection()?.id;
                self.edit_word(|e, s| e.object_depth(s, id, to));
            }
            Tool::Flip(upside_down) => self.flip(upside_down),
            Tool::ReplacePicture => {
                let tab = self.layout_tab();
                self.writer_layout.replacing = Some((tab, self.refreshed_selection()?.id));
                return Some(WindowCommand::Image(tab));
            }
            Tool::Cover => self.open_cover(),
            Tool::RemoveCover => self.edit_word(|e, s| e.remove_cover(s)),
            Tool::BlankPage => self.edit_word(|e, s| e.blank_page(s)),
            Tool::Colors => self.open_word_colors(),
            Tool::SavePicture => return self.ask_picture_name(),
            Tool::LoadStyles => return self.ask_styles(),
            Tool::UpdateStyle => {
                let id = self.vw_layout().and_then(|v| {
                    let s = v.cursor_pos()?;
                    v.with_editor(|e| e.paragraph(s.p).map(|p| p.prop.style.to_string())).flatten()
                });
                let Some(id) = id else {
                    self.notify(crate::lang::tr(NO_CURSOR));
                    return None;
                };
                // Without one, it is the default style of the document.
                let id = if id.is_empty() { self.default_style()? } else { id };
                if self.edit_in_background(|e, s| e.update_style(s, &id)) {
                    self.refresh_styles_panel();
                }
            }
            Tool::DeleteComments => self.edit_word(|e, s| e.delete_all_comments(s)),
            Tool::NextComment(forward) => {
                let _ = self.prepare_word();
                if let Some(v) = self.vw_layout() {
                    let now = v.current_selection().map(|s| s.1);
                    let next = v.editor().and_then(|e| {
                        // In the order of the text; after the last one, the first.
                        let at = |p: document::edit::TextPos| (e.order_of(p.p), p.i);
                        let mut all: Vec<_> = e.outline().into_iter().filter(|x| matches!(x.kind, document::edit::EntryKind::Comment)).map(|x| x.position).collect();
                        all.light_sort_by_key(|p| at(*p));
                        let now = now.map(at);
                        let beyond = |p: &&document::edit::TextPos| now.is_none_or(|n| if forward { at(**p) > n } else { at(**p) < n });
                        if forward { all.iter().find(beyond).or(all.first()) } else { all.iter().rev().find(beyond).or(all.last()) }.copied()
                    });
                    if let Some(p) = next {
                        v.go_to_pos((p, p));
                    }
                }
            }
            Tool::HideComments => {
                if let Some(v) = self.vw_layout() {
                    v.hide_comments(!v.comments_hidden());
                }
            }
            Tool::DecideNext(accept) => {
                let done = self.in_word(|v, f| match v.current_selection().zip(v.editor()).is_none_or(|(s, e)| e.in_change(s)) {
                    true => v.edit(f, |e, s| e.decide(s, accept)).map(|_| ()),
                    false => Ok(()),
                });
                if done.is_some() {
                    return self.make(Action::Writer(crate::ui::writer::Extra::NextChange(1)));
                }
            }
        }
        None
    }
    pub(super) fn accept_tool(&mut self, d: &Dialog) -> Result<(), String> {
        let count = |i: usize, max: usize| d.text(i).trim().parse::<usize>().ok().filter(|n| (1..=max).contains(n)).ok_or_else(|| trf!("Escribe un número de 1 a {}", max));
        match d.para {
            Target::SplitCell => {
                let (columns, down) = (count(0, 63)?, count(1, 100)?);
                self.edit_word(|e, s| e.split_cell_into(s.1, columns, down));
            }
            Target::InsertMany => {
                let n = count(1, 500)?;
                let (column, after) = (d.selected(0) == 1, d.selected(2) == 1);
                self.edit_word(|e, s| e.insert_many(s.1, column, after, n));
            }
            _ => {
                self.as_printed();
                let all = self.vw_layout().map_or(1, |v| v.pages.len());
                let n = count(0, all)?;
                // The cursor goes there too, if there is where to put it.
                let _ = self.prepare_word();
                if let Some(v) = self.vw_layout() {
                    if !v.cursor_to_page(n - 1) {
                        v.go_to_page(n - 1);
                    }
                }
            }
        }
        Ok(())
    }

    /// In how many cells the one of the cursor is split; at first, those that were merged in it.
    pub(super) fn split_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let shape = self.vw_layout().and_then(|v| v.with_editor(|e| v.cursor_pos().and_then(|s| e.merged_shape(s.p))).flatten());
        let Some(shape) = shape else { return self.notify(crate::lang::tr("Pon el cursor en una celda de una tabla")) };
        let (columns, down) = if shape == (1, 1) { (2, 1) } else { shape };
        let field = |n: usize| Value::Text(TextField::new(&n.to_string()));
        let d = Dialog::new("Dividir celda", Target::SplitCell, vec![("Número de columnas", field(columns)), ("Número de filas", field(down))], self.layout_tab());
        self.open_layout_dialog(d);
    }

    fn fit_columns(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let m = self.vw_layout().and_then(|v| {
            let s = v.current_selection()?;
            Some((v.table_measures(s.1.p)?.0, v.needed_widths(s.1.p)?))
        });
        match m {
            Some((widths, needed)) => self.edit_word(|e, s| e.fit_columns(s, &widths, &needed)),
            None => self.notify(crate::lang::tr("Pon el cursor en una celda de una tabla")),
        }
    }
    fn language_menu(&mut self) {
        let slides = matches!(self.view(), Some(View::Slides(_)));
        if slides {
            if self.slide_language().is_none() {
                return self.notify("Elige antes un texto o una forma con texto");
            }
        } else if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let now = if slides { self.slide_language() } else { self.language_of_text() };
        let mark = |on: bool, s: String| format!("{}{s}", if on { "✓ " } else { "     " });
        let name = now.and_then(document::lang::name);
        let off = now == Some(document::lang::NO_PROOFING);
        let mut v = vec![op(mark(false, crate::lang::tr("El del documento").to_string()), "", tool(Tool::Language(0))), op(mark(off, crate::lang::tr("Ninguno (no revisar)").to_string()), "", tool(Tool::Language(1))), rule()];
        for (i, l) in languages(&::spellcheck::available()).iter().enumerate() {
            let on = !off && name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(l));
            v.push(op(mark(on, crate::ui::spelling::lang_name(l)), "", tool(Tool::Language(i as u8 + 2))));
        }
        // From the button of the status bar, over it, also without the mouse.
        let own = self.areas.iter().find(|z| z.1 == tool(Tool::LanguageMenu)).map(|z| z.0);
        let (x, y) = own.filter(|c| c[1] > self.content[1]).map_or(self.menu_pos, |c| (c[0], c[1]));
        self.open_menu(x, y, v);
    }
    fn language_of_text(&mut self) -> Option<u16> {
        self.vw_layout().and_then(|v| {
            let p = v.cursor_pos()?;
            v.with_editor(|e| {
                let mut q = 0;
                let x = e.paragraph(p.p)?;
                let here = x.chunks.iter().find(|c| {
                    q += c.content.len() as u32;
                    q >= p.i
                });
                Some(here.map_or(x.end.lang, |c| c.prop.lang))
            })?
        })
    }
    fn flip(&mut self, upside_down: bool) {
        let Some(id) = self.refreshed_selection().map(|o| o.id) else { return };
        let image = self.vw_layout().and_then(|v| v.with_editor(|e| e.object_info(id))).flatten().is_some_and(|i| i.image);
        if !image {
            return self.edit_word(|e, s| e.flip_object(s, id, upside_down));
        }
        let data = self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.image_data(id))).flatten();
        match data.and_then(|(b, _)| render::canvas::flip_image(&b, upside_down)) {
            Some((b, ext)) => self.edit_word(|e, s| super::outline_wrap::repainted(e, s, id, |e, s| e.change_image(s, id, b, ext, false))),
            None => self.notify(crate::lang::tr("Esta imagen no se puede voltear")),
        }
    }

    // ---------- Pictures ----------

    /// The picture that a file chosen for a tab is going to replace. Only once.
    pub(in crate::ui) fn picture_to_replace(&mut self, tab: u64) -> Option<u32> {
        self.writer_layout.replacing.take().filter(|r| r.0 == tab).map(|r| r.1)
    }
    pub(in crate::ui) fn forget_replacing(&mut self) {
        self.writer_layout.replacing = None;
    }
    pub(in crate::ui) fn replace_picture(&mut self, id: u32, p: crate::ui::pictures::Picture) {
        self.edit_word(|e, s| super::outline_wrap::repainted(e, s, id, |e, s| e.replace_picture(s, id, p.bytes, p.ext, p.size)));
    }
    fn ask_picture_name(&mut self) -> Option<WindowCommand> {
        let id = self.refreshed_selection()?.id;
        let Some((_, ext)) = self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.image_data(id))).flatten() else {
            self.notify(crate::lang::tr("Esta imagen no se puede guardar"));
            return None;
        };
        let p = self.tabs.get(self.current)?;
        let ext = if ext == "jpeg" { "jpg".to_string() } else { ext };
        self.writer_layout.saving = Some((p.id, id));
        // A chart that was going to be saved before, and was not.
        self.shared.files.object = None;
        let folder = p.path.parent().filter(|d| d.is_dir()).map(Path::to_path_buf);
        Some(WindowCommand::SaveAs { id: p.id, name: format!("{}.{ext}", crate::lang::tr("imagen")), folder, pdf: false, purpose: SavePurpose::Picture })
    }
    pub(in crate::ui) fn save_picture(&mut self, tab: u64, path: &Path) {
        let Some((_, id)) = self.writer_layout.saving.take().filter(|s| s.0 == tab) else { return };
        let data = match self.tabs.iter_mut().find(|p| p.id == tab).map(|p| &mut p.view) {
            Some(View::Word(v)) => v.with_editor_mut(|e| e.image_data(id)).flatten(),
            _ => None,
        };
        let Some((b, _)) = data else { return self.notify(crate::lang::tr("Esta imagen no se puede guardar")) };
        match ooxml::save_atomic(path, &b) {
            Ok(()) => self.notify(trf!("Guardado en {}", path.display())),
            Err(e) => self.notify(trf!("No se ha guardado: {}", e)),
        }
    }

    // ---------- While typing ----------

    /// «- », «1. », «a) » or «i. » at the start of a paragraph starts a list with that sign, and the
    /// number that follows the last one of a list above goes on with it. A step of
    /// its own to undo.
    pub(in crate::ui) fn auto_list(&mut self, written: &str) -> bool {
        if written != " " || !self.auto_lists() {
            return false;
        }
        let Some(View::Word(v)) = self.view() else { return false };
        let Some(typed) = v.before_cursor().filter(|a| a.start).map(|a| a.text) else { return false };
        let marked = list_mark(&typed);
        if v.in_list() || (marked.is_none() && !typed.trim_end().ends_with(['.', ')'])) {
            return false;
        }
        // Without a sign that starts one, it may be the next number of a list above: «4) » after a picture.
        let goes_on = match marked {
            Some(_) => None,
            None => {
                let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
                let Some(p) = v.current_selection().map(|s| s.1.p) else { return false };
                match v.editor_mut().and_then(|e| e.list_that_goes_on(p, typed.trim_end())) {
                    Some(l) => Some(l),
                    None => return false,
                }
            }
        };
        self.in_word(|v, f| {
            v.edit(f, |e, was| {
                e.close_group();
                let mark = e.step_mark();
                let r = e.as_one(|e| {
                    let s = e.delete((document::edit::TextPos { i: 0, ..was.1 }, was.1))?;
                    match (marked, goes_on) {
                        (Some(m), _) => m.start(e, s),
                        (_, Some(l)) => e.go_on_with_list(s, l),
                        _ => Ok(s),
                    }
                })?;
                e.close_group();
                e.step_leaves_cursor(mark, (was.1, was.1), r);
                Ok(r)
            })
        })
        .is_some()
    }
    /// «---» and Enter: a line across the page.
    pub(in crate::ui) fn auto_line(&mut self) -> bool {
        if !self.auto_lists() {
            return false;
        }
        let Some(View::Word(v)) = self.view() else { return false };
        let Some(s) = v.current_selection().filter(|s| s.0 == s.1) else { return false };
        let dashes = v.editor().and_then(|e| e.paragraph(s.1.p)).is_some_and(|p| p.logical() == "---" && s.1.i == 3 && p.prop.num.is_none());
        dashes && self.in_word(|v, f| v.edit(f, dashes_to_line)).is_some()
    }
    fn auto_lists(&self) -> bool {
        self.auto_rules(true).is_some_and(|r| r.lists)
    }
}
