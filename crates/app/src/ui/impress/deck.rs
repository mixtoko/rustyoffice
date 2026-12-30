//! Slides from other presentations and between windows, masters that are added, renamed or
//! deleted, loose fields, another picture in the place of one, photo albums and summary slides.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::objects::{obj, OpO};
use super::previews::{Grid, Previews};
use super::*;
use std::rc::Rc;
use presentation::edit::{AlbumPicture, Holder, MasterKind, TextField as Field, MASTER};

/// Copied slides travel with the clipboard format of the shapes: this tells them apart.
pub(super) const MAGIC: &[u8] = b"RUSTYOFFICE-SLIDES\x01";
/// Most slides copied at once with their design.
const MAX_COPIED: usize = 500;
/// Limits of a photo album.
const MAX_PICTURES: usize = 500;
const MAX_ALBUM: u64 = 1 << 30;

const RANGE: u8 = 10;
const LIST: u8 = 11;
const DESIGN: u8 = 12;
const NAME: u8 = 13;
const PER_SLIDE: u8 = 14;
const NAMES: u8 = 15;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum DeckCmd {
    /// Asks for a presentation to take slides from.
    Import,
    /// Asks for a presentation to compare this one with.
    Versus,
    /// Asks for a drawing or PDF to take pages from.
    Pages,
    /// Asks for the pictures of an album.
    Album,
    Summary,
    /// A slide for each topic of the one in view.
    Expand,
    /// The look of the pages with notes.
    NotesMaster,
    HandoutMaster,
    /// The Field menu, and one from it.
    FieldMenu,
    Field(u8),
    ChangePicture,
    /// The shape library, by name.
    Shapes,
    /// Our drawings and the pictures of the user's folders.
    Gallery,
    NewMaster,
    /// Another like the master or layout in view.
    CopyMaster,
    RenameMaster,
    DeleteMaster,
    MasterMenu,
    /// A layout with a title and the footer only.
    NewLayout,
    /// What is copied, choosing as what; and as that.
    PasteSpecial,
    PasteAs(super::paste_special::Kind),
    /// The placeholders of the master or layout in view: those to put and those it has.
    HolderMenu,
    Holder(Holder),
    /// The placeholders of the picked slides as their layout says.
    Reset,
    /// Name, size and numbers of the slides.
    Properties,
    GoTo,
    /// Takes the picked slides to the start or the end.
    MoveTo(bool),
    /// The picked slides one place back (`true`) or on.
    MoveOne(bool),
    Section(super::sections::SectionCmd),
    /// The picked pages of a drawing a quarter to the right (`true`) or to the left.
    TurnPage(bool),
    /// Some pages in a file of their own, and all of them in several.
    Extract,
    Split,
    /// Pictures of other slides that lead to them, and those there are made again.
    Zoom,
    /// The same of the sections of the slides, and a summary of all, in a slide of its own.
    SectionZoom,
    SummaryZoom,
    RenewZooms,
}
pub(in crate::ui) fn deck(c: DeckCmd) -> Action {
    obj(OpO::Deck(c))
}
/// The end of the New Slide menu.
pub(super) fn slide_menu() -> [bar::Choice; 6] {
    [rule(), op("Duplicar diapositiva", "Ctrl+D", Action::Impress(Op::Duplicate)), op("Importar diapositivas…", "", deck(DeckCmd::Import)), op("Álbum de fotos…", "", deck(DeckCmd::Album)), op("Diapositiva resumen", "", deck(DeckCmd::Summary)), op("Expandir la diapositiva", "", deck(DeckCmd::Expand))]
}
fn holder_name(h: Holder) -> &'static str {
    match h {
        Holder::Content => "Contenido",
        Holder::Text | Holder::Body => "Texto",
        Holder::Picture => "Imagen",
        Holder::Chart => "Gráfico",
        Holder::Table => "Tabla",
        Holder::Media => "Audio o vídeo",
        Holder::Title => "Título",
        Holder::Date => "Fecha",
        Holder::Footer => "Pie de página",
        Holder::Number => "Número de diapositiva",
    }
}
/// What a file that was asked for is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FilesFor {
    /// The folder of the documents, for the preferences.
    Documents,
    Slides,
    /// Another version of the presentation.
    Versus,
    /// Pages of another drawing or of a PDF.
    Pages,
    /// The design of another presentation.
    Design,
    Album,
    /// A folder for the gallery of drawings.
    Gallery,
    /// Sheets of another workbook.
    Sheets,
    /// A page or an XML with tables for the sheet.
    Data,
    /// A file a link leads to.
    Link,
    /// A document to bring styles from.
    Styles,
    /// A document to put inside this one.
    Object,
    /// The folders for an agent.
    Agents,
    /// The folder for the PDF files a drawing is split into.
    Parts,
}

/// `1-3, 5` as positions from 0, in the order written. `None` if it is not understood.
pub(super) fn parse_range(s: &str, n: usize) -> Option<Vec<usize>> {
    let mut v = vec![];
    for p in s.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = p.split_once('-').map_or((p, p), |(a, b)| (a.trim(), b.trim()));
        let (a, b): (usize, usize) = (a.parse().ok()?, b.parse().ok()?);
        if a == 0 || b == 0 || a > n || b > n {
            return None;
        }
        let one = |k: usize, v: &mut Vec<usize>| {
            if !v.contains(&(k - 1)) {
                v.push(k - 1);
            }
        };
        if a <= b {
            (a..=b).for_each(|k| one(k, &mut v));
        } else {
            (b..=a).rev().for_each(|k| one(k, &mut v));
        }
    }
    Some(v)
}
/// The other way: positions as a range.
pub(super) fn write_range(v: &[usize]) -> String {
    let mut o: Vec<String> = vec![];
    let mut k = 0;
    while k < v.len() {
        let mut j = k;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        o.push(if j > k { format!("{}-{}", v[k] + 1, v[j] + 1) } else { (v[k] + 1).to_string() });
        k = j + 1;
    }
    o.join(", ")
}
pub(super) fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Choosing which slides of another presentation come.
struct Import {
    from: Rc<Previews>,
    name: String,
    titles: Vec<String>,
    at: usize,
    design: bool,
    /// The last one touched in the list.
    last: usize,
    /// They are pages of a drawing.
    pages: bool,
    /// What was lost reading the file.
    warnings: Vec<String>,
}
struct Album {
    pictures: Vec<PathBuf>,
    per_slide: usize,
    names: bool,
}
/// The name of the master or layout in view.
struct Rename {
    i: usize,
}

/// A file whose slides or pages are brought, with what was lost reading it.
pub(super) fn read_import(path: &Path) -> Result<(Editor, Vec<String>), String> {
    catch_unwind(AssertUnwindSafe(|| crate::formats::read(path).and_then(|x| Ok((Editor::new(x.0)?, x.1))))).unwrap_or_else(|_| Err("no se ha podido leer".into()))
}

impl App {
    pub(super) fn deck_cmd(&mut self, c: DeckCmd) -> Option<WindowCommand> {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return None;
        }
        let id = self.tabs.get(self.current)?.id;
        match c {
            DeckCmd::Import => return Some(WindowCommand::Files(id, FilesFor::Slides)),
            DeckCmd::Versus => return Some(WindowCommand::Files(id, FilesFor::Versus)),
            DeckCmd::Pages => return Some(WindowCommand::Files(id, FilesFor::Pages)),
            DeckCmd::Album => return Some(WindowCommand::Files(id, FilesFor::Album)),
            DeckCmd::Summary => {
                let title = crate::lang::tr("Resumen").to_string();
                self.with_slides(|v, _| {
                    v.leave_text();
                    let p = v.picked();
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    // The ones picked, or all.
                    let p = if p.len() > 1 { p } else { (0..e.num()).collect() };
                    let i = e.summary(&p, &title)?;
                    v.extra.picked.clear();
                    v.sel.clear();
                    v.current = i;
                    Ok(())
                });
            }
            DeckCmd::Expand => {
                self.with_slides(|v, f| {
                    v.leave_text();
                    let i = v.current;
                    v.editor.as_mut().ok_or("no se puede editar")?.expand_slide(i, f)?;
                    v.extra.picked.clear();
                    v.sel.clear();
                    v.current = i + 1;
                    Ok(())
                });
            }
            DeckCmd::PasteSpecial => return self.ask_special(),
            DeckCmd::PasteAs(k) => {
                self.shared.special = Some(super::paste_special::Special::As(k));
                return Some(WindowCommand::Paste);
            }
            DeckCmd::NotesMaster => self.open_notes_master(),
            DeckCmd::HandoutMaster => self.open_handout_master(),
            DeckCmd::FieldMenu => {
                let v = Field::ALL.iter().enumerate().map(|(k, f)| op(f.0, "", deck(DeckCmd::Field(k as u8)))).collect();
                self.menu_op(Op::Extra(OpX::Obj(OpO::Deck(c))), v);
            }
            DeckCmd::Field(k) => self.insert_field(Field::ALL[k as usize % Field::ALL.len()].1),
            DeckCmd::ChangePicture => {
                let v = self.slides()?;
                let shape = v.sel.first().copied().filter(|s| v.sel.len() == 1 && v.shape(*s).is_some_and(|f| f.look.crop.is_some()));
                if shape.is_none() {
                    self.notify("Elige antes una imagen");
                    return None;
                }
                v.extra.change_picture = shape;
                return Some(WindowCommand::Image(id));
            }
            DeckCmd::Shapes => self.open_shape_search(),
            DeckCmd::Gallery => self.open_art_gallery(),
            DeckCmd::Properties => self.open_slide_properties(),
            DeckCmd::Reset => {
                self.with_slides(|v, f| {
                    if v.in_master() {
                        return Err("Esto se hace en las diapositivas: cierra antes la vista de patrón".into());
                    }
                    v.leave_text();
                    v.sel.clear();
                    let slides = v.picked();
                    v.editor.as_mut().ok_or("no se puede editar")?.reset_slides(&slides, f)
                });
            }
            DeckCmd::GoTo => self.open_go_to_slide(),
            DeckCmd::Section(c) => self.section_cmd(c),
            DeckCmd::Zoom => self.open_zoom_dialog(super::zoom_dialog::What::Slides),
            DeckCmd::SectionZoom => self.open_zoom_dialog(super::zoom_dialog::What::Sections),
            DeckCmd::SummaryZoom => self.open_zoom_dialog(super::zoom_dialog::What::Summary),
            DeckCmd::RenewZooms => self.renew_zooms(),
            DeckCmd::TurnPage(right) => self.turn_pages(right),
            DeckCmd::Extract | DeckCmd::Split => self.open_page_files(c == DeckCmd::Split),
            DeckCmd::MoveTo(back) | DeckCmd::MoveOne(back) => {
                self.with_slides(|v, _| {
                    v.leave_notes()?;
                    let p = v.picked();
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let gap = match (c, back) {
                        (DeckCmd::MoveOne(_), true) => p[0].saturating_sub(1),
                        (DeckCmd::MoveOne(_), false) => p[p.len() - 1] + 2,
                        (_, true) => 0,
                        (_, false) => e.num(),
                    };
                    let at = e.move_slides(&p, gap)?;
                    v.extra.picked = if p.len() > 1 { (at..at + p.len()).collect() } else { vec![] };
                    v.go_to(at)
                });
            }
            DeckCmd::MasterMenu => {
                let v = self.master_choices();
                self.menu_op(Op::Extra(OpX::Obj(OpO::Deck(c))), v);
            }
            DeckCmd::HolderMenu => {
                if !self.slides().is_some_and(|v| v.in_master()) {
                    self.impress_op(Op::Mode(2));
                }
                let v = self.holder_choices();
                self.menu_op(Op::Extra(OpX::Obj(OpO::Deck(c))), v);
            }
            DeckCmd::Holder(h) => self.put_holder(h),
            DeckCmd::NewMaster | DeckCmd::NewLayout | DeckCmd::CopyMaster | DeckCmd::DeleteMaster | DeckCmd::RenameMaster => self.master_cmd(c),
        }
        None
    }
    /// What the menu of the masters has for the one in view.
    pub(super) fn master_choices(&mut self) -> Vec<bar::Choice> {
        let class = self.slides().and_then(|v| Some(v.editor.as_ref()?.masters().get(v.current.checked_sub(MASTER)?)?.class));
        let is_master = class == Some(MasterKind::Master);
        let mut v = vec![op("Patrón nuevo", "", deck(DeckCmd::NewMaster))];
        if !self.is_current_drawing() {
            v.extend([op("Diseño nuevo", "", deck(DeckCmd::NewLayout)), op("Marcadores…", "", deck(DeckCmd::HolderMenu))]);
        }
        v.extend([
            op(if is_master { "Duplicar este patrón" } else { "Duplicar este diseño" }, "", deck(DeckCmd::CopyMaster)),
            op("Cambiar el nombre…", "", deck(DeckCmd::RenameMaster)),
            op(if is_master { "Eliminar este patrón" } else { "Eliminar este diseño" }, "", deck(DeckCmd::DeleteMaster)),
        ]);
        v
    }
    /// The placeholders that a layout can be given, and those that it or a master has or lacks.
    fn holder_choices(&mut self) -> Vec<bar::Choice> {
        let Some(v) = self.slides() else { return vec![] };
        let i = v.current;
        let Some(e) = v.editor.as_mut() else { return vec![] };
        let layout = i.checked_sub(MASTER).and_then(|k| e.masters().get(k)).is_some_and(|m| m.class == MasterKind::Layout);
        let mut o = vec![];
        if layout {
            o.extend(Holder::FREE.map(|h| op(trf!("Insertar: {}", crate::lang::tr(holder_name(h))), "", deck(DeckCmd::Holder(h)))));
            o.push(rule());
        }
        for h in if layout { &Holder::OF_LAYOUT[..] } else { &Holder::OF_MASTER[..] } {
            o.push(op(format!("{}{}", if e.has_holder(i, *h) { "✓ " } else { "     " }, crate::lang::tr(holder_name(*h))), "", deck(DeckCmd::Holder(*h))));
        }
        o
    }
    /// Puts a placeholder; one that there can only be one of, and is there, goes away.
    fn put_holder(&mut self, h: Holder) {
        if !self.slides().is_some_and(|v| v.in_master()) {
            self.impress_op(Op::Mode(2));
        }
        self.with_slides(|v, _| {
            v.leave_text();
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            if !Holder::FREE.contains(&h) && e.has_holder(i, h) {
                e.remove_holder(i, h)?;
                v.sel.clear();
            } else {
                v.sel = vec![e.insert_holder(i, h)?];
            }
            Ok(())
        });
    }
    fn master_cmd(&mut self, c: DeckCmd) {
        if !self.slides().is_some_and(|v| v.in_master()) {
            self.impress_op(Op::Mode(2));
        }
        if c == DeckCmd::RenameMaster {
            let Some(v) = self.slides() else { return };
            let i = v.current;
            let Some(name) = v.editor.as_ref().and_then(|e| e.masters().get(i.checked_sub(MASTER)?)).map(|m| m.name.clone()) else { return };
            return self.open_dialog(Box::new(Rename { i }), vec![(NAME, name)], NAME);
        }
        self.with_slides(|v, _| {
            v.leave_text();
            let (i, drawing) = (v.current, v.is_drawing());
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let next = match c {
                DeckCmd::NewMaster => e.new_master(drawing)?,
                DeckCmd::NewLayout => e.new_layout(i)?,
                DeckCmd::CopyMaster => e.copy_master(i)?,
                _ => {
                    e.delete_master(i)?;
                    // The one before it, or the first.
                    let k = (0..(i - MASTER).min(e.masters().len())).rev().find(|k| e.masters()[*k].class != MasterKind::Theme);
                    MASTER + k.unwrap_or(0)
                }
            };
            v.sel.clear();
            v.go_to_master(next);
            Ok(())
        });
    }
    fn insert_field(&mut self, field: Field) {
        if let Some(p) = self.tabs.get_mut(self.current) {
            names::tell(p);
        }
        let writing = self.slides().is_some_and(|v| v.text.is_some());
        if writing {
            return self.in_text(|e, i, t| {
                let (a, b) = t.range();
                e.insert_field(i, t.shape, t.body, a, b, field, &t.pending)
            });
        }
        // Nowhere to put it: a box of its own.
        self.with_slides(|v, _| {
            let i = v.current;
            let (w, h) = v.sizes();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let id = e.group(|e| {
                let id = e.insert_text_box(i, [w * 0.4, h * 0.42, w * 0.2, h * 0.08])?;
                e.insert_field(i, id, 0, BodyPos::default(), BodyPos::default(), field, &[])?;
                Ok(id)
            })?;
            v.sel = vec![id];
            Ok(())
        });
    }
    /// The picture asked for takes the place of another. True if it was for that.
    pub(super) fn change_picture_from(&mut self, path: &Path) -> bool {
        let Some(id) = self.slides().and_then(|v| v.extra.change_picture.take()) else { return false };
        match read_picture(path, &mut self.fonts) {
            Ok(p) => {
                self.with_slides(|v, _| {
                    let i = v.current;
                    v.editor.as_mut().ok_or("no se puede editar")?.change_image(i, id, p.bytes, &p.ext, p.size)?;
                    v.sel = vec![id];
                    Ok(())
                });
            }
            Err(e) => self.notify(trf!("No se ha cambiado la imagen: {}", e)),
        }
        true
    }
    /// Files that were asked for with `WindowCommand::Files`.
    pub(in crate::ui) fn slides_files(&mut self, id: u64, what: FilesFor, files: Vec<PathBuf>) {
        if what == FilesFor::Documents {
            return files.first().map_or((), |f| self.documents_chosen(f));
        }
        // Its dialog may have no document behind.
        if what == FilesFor::Agents {
            return self.give_dialog(id, Box::new(files));
        }
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
        if what == FilesFor::Styles {
            return files.into_iter().next().map_or((), |f| self.read_styles(id, f));
        }
        if what == FilesFor::Sheets {
            return files.first().map_or((), |f| self.open_sheets_of(f));
        }
        if what == FilesFor::Data {
            return files.into_iter().next().map_or((), |f| self.read_data(id, f));
        }
        if what == FilesFor::Link && self.slides().is_none() {
            return files.into_iter().next().map_or((), |f| self.give_dialog(id, Box::new(f)));
        }
        if what == FilesFor::Object {
            return files.first().map_or((), |f| self.object_from_file(f));
        }
        if self.slides().is_none() || files.is_empty() {
            return;
        }
        match what {
            FilesFor::Sheets | FilesFor::Data | FilesFor::Documents | FilesFor::Agents => {}
            FilesFor::Link | FilesFor::Gallery => self.give_dialog(id, Box::new(files[0].clone())),
            FilesFor::Styles | FilesFor::Object => {}
            FilesFor::Parts => self.write_parts(id, files.into_iter().next().unwrap_or_default()),
            FilesFor::Slides => self.open_import(&files[0]),
            FilesFor::Versus => self.start_versus(id, files.into_iter().next().unwrap_or_default()),
            FilesFor::Pages => self.read_pages(id, files.into_iter().next().unwrap_or_default()),
            FilesFor::Design => self.design_from(&files[0]),
            FilesFor::Album => {
                let mut pictures = files;
                pictures.sort_by_cached_key(|p| in_order(&p.to_string_lossy()));
                pictures.truncate(MAX_PICTURES);
                self.open_dialog(Box::new(Album { pictures, per_slide: 1, names: false }), vec![], PER_SLIDE);
            }
        }
    }
    pub(super) fn open_import(&mut self, path: &Path) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let outline = catch_unwind(AssertUnwindSafe(|| super::outline::parts::read_outline(path))).unwrap_or_else(|_| Some(Err("no se ha podido leer".into())));
        if let Some(r) = outline {
            return self.import_outline(file_name(path), r);
        }
        let read = read_import(path);
        self.choose_import(file_name(path), read, false);
    }
    /// The outline of a text file or a document, as slides after the one in view.
    fn import_outline(&mut self, name: String, read: Result<Vec<super::outline::parts::Lines>, String>) {
        let slides = match read {
            Ok(v) if v.is_empty() => return self.notify("Ese archivo no tiene un esquema: cada Título 1 es una diapositiva, o en un archivo de texto, cada línea sin sangría"),
            Ok(v) => v,
            Err(e) => {
                let e = e.strip_prefix(crate::formats::FOREIGN).unwrap_or(&e).to_string();
                return self.notify(trf!("No se puede importar: {}", e));
            }
        };
        let done = self.with_slides(|v, f| {
            v.leave_text();
            let at = if v.in_master() { v.num().saturating_sub(1) } else { v.current };
            let first = super::outline::parts::insert_outline(v.editor.as_mut().ok_or("no se puede editar")?, f, at, &slides)?;
            v.extra.picked.clear();
            v.sel.clear();
            v.current = first;
            Ok(())
        });
        if done.is_some() {
            self.notify(trf!("Diapositivas traídas de {}: {}", name, slides.len()));
        }
    }
    /// Asks which slides or pages of a file just read come.
    fn choose_import(&mut self, name: String, read: Result<(Editor, Vec<String>), String>, pages: bool) {
        match read {
            Ok((mut from, warnings)) if from.num() > 0 => {
                let titles = (0..from.num()).map(|i| from.title(i)).collect();
                let at = self.slides().map_or(0, |v| v.after_picked());
                let all = write_range(&(0..from.num()).collect::<Vec<_>>());
                let from = Rc::new(Previews::new(from, self.sender.clone()));
                self.open_dialog(Box::new(Import { from, name, titles, at, design: true, last: 0, pages, warnings }), vec![(RANGE, all)], RANGE);
            }
            Ok(_) => self.notify(if pages { "Ese archivo no tiene páginas" } else { "Esa presentación no tiene diapositivas" }),
            Err(e) => {
                let e = e.strip_prefix(crate::formats::FOREIGN).unwrap_or(&e).to_string();
                self.notify(trf!("No se puede importar: {}", e));
            }
        }
    }
    /// Reads a drawing or PDF to take pages from; a long one takes its time.
    fn read_pages(&mut self, id: u64, path: PathBuf) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        self.notify("Leyendo el archivo…");
        let em = self.sender.clone();
        std::thread::spawn(move || {
            let read = read_import(&path);
            em(Event::Pages(id, file_name(&path), Box::new(read)));
        });
    }
    /// The file `read_pages` was reading.
    pub(in crate::ui) fn pages_read(&mut self, id: u64, name: String, read: Result<(Editor, Vec<String>), String>) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.tabs[i].note = None;
        // Something else was started meanwhile: a dialog does not come up over it.
        if i != self.current || self.dialog.is_some() {
            self.tabs[i].note = Some("El archivo ya está leído, pero hay otra cosa abierta: vuelve a pedir sus páginas".into());
            return;
        }
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        self.choose_import(name, read, true);
    }
    /// The slides picked, to paste them in another window.
    pub(super) fn slides_out(&mut self) -> Option<Vec<u8>> {
        self.load_slides().ok()?;
        let v = self.slides()?;
        if v.in_master() {
            return None;
        }
        let p = v.picked();
        let e = v.editor.as_mut()?;
        if p.len() > MAX_COPIED {
            return None;
        }
        let b = catch_unwind(AssertUnwindSafe(|| e.copy_slides(&p))).ok()?.ok()?;
        (b.len() + MAGIC.len() <= crate::clip::MAX_READ).then(|| [MAGIC, &b].concat())
    }
    /// Slides copied here or in another window, after the one in view. `None` if it is not that.
    pub(super) fn paste_slides_from(&mut self, b: &[u8]) -> Option<bool> {
        let b = b.strip_prefix(MAGIC)?;
        // "Without format": with the design of this presentation.
        let design = !std::mem::take(&mut self.values_only) && !self.takes_look_here();
        self.pasting.took = Some(crate::ui::paste_look::Took::Slides);
        let r = self.with_slides(|v, _| {
            let at = v.after_picked();
            let e = v.editor_for_import().ok_or("no se puede editar")?;
            let made = catch_unwind(AssertUnwindSafe(|| e.paste_slides(b, at, design))).unwrap_or_else(|_| Err("no se ha podido hacer".into()))?;
            v.show_new(made);
            Ok(())
        });
        self.say_what_was_left();
        Some(r.is_some())
    }
    /// What did not come with the slides or the shapes just brought, or went with the design there was.
    pub(super) fn what_was_left(&mut self) -> Vec<&'static str> {
        let Some(e) = self.slides().and_then(|v| v.editor.as_mut()) else { return vec![] };
        let all = [(e.take_shapes_left(), SHAPES_LEFT), (e.take_drawings_left(), DRAWINGS_LEFT), (e.take_links_left(), LINKS_LEFT), (e.take_fonts_left(), FONTS_LEFT)];
        all.into_iter().filter(|x| x.0).map(|x| crate::lang::tr(x.1)).collect()
    }
    pub(super) fn say_what_was_left(&mut self) {
        let v = self.what_was_left();
        if !v.is_empty() {
            self.notify(v.join(". "));
        }
    }
}
/// What is said of the shapes that name something that does not travel with them.
const SHAPES_LEFT: &str = "Alguna de las formas copiadas usa algo que no se puede pegar aquí, como un diagrama SmartArt: no se ha pegado";
/// Of the logos and drawings of a master that another one took the place of.
const DRAWINGS_LEFT: &str = "El patrón que había tenía imágenes, textos o dibujos que el diseño nuevo no tiene: ya no se ven en las diapositivas";
/// Of the links to slides of the other presentation.
const LINKS_LEFT: &str = "Algún enlace llevaba a una diapositiva o a una presentación personalizada que no se ha traído: se ha quitado";
/// What is said of the fonts that may not go from one presentation to another.
const FONTS_LEFT: &str = "Alguna fuente de esas diapositivas no permite ir incrustada en otro documento: no se ha traído";
impl SlidesView {
    /// Where what comes from elsewhere goes: after the last of those picked.
    fn after_picked(&self) -> usize {
        if self.in_master() { self.num() } else { self.picked().last().map_or(0, |i| i + 1) }
    }
    /// Goes to slides just made, and picks them.
    pub(super) fn show_new(&mut self, made: Vec<usize>) {
        self.exit_master();
        self.sel.clear();
        self.current = made.first().copied().unwrap_or(0);
        self.extra.anchor = self.current;
        self.extra.picked = if made.len() > 1 { made } else { vec![] };
    }
}
/// To put names in the order a person would: "photo 2" goes before "photo 10".
fn in_order(name: &str) -> Vec<(String, usize, String)> {
    let mut v = vec![];
    let mut rest = name;
    while !rest.is_empty() {
        let (text, more) = rest.split_at(rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len()));
        let (number, more) = more.split_at(more.find(|c: char| !c.is_ascii_digit()).unwrap_or(more.len()));
        let digits = number.trim_start_matches('0');
        v.push((text.to_lowercase(), digits.len(), digits.to_string()));
        rest = more;
    }
    v
}
fn read_picture(path: &Path, f: &mut Fonts) -> Result<AlbumPicture, String> {
    let p = crate::ui::pictures::from_file(path, f)?;
    let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(AlbumPicture { bytes: p.bytes, ext: p.ext.to_string(), size: p.size, name })
}

impl Content for Import {
    fn title(&self) -> String {
        if self.pages { "Insertar páginas" } else { "Importar diapositivas" }.into()
    }
    fn width(&self) -> f32 {
        652.
    }
    fn button(&self) -> Option<&'static str> {
        Some(if self.pages { "Insertar" } else { "Importar" })
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let picked = parse_range(d.text(RANGE), self.titles.len()).unwrap_or_default();
        let names = self.titles.iter().enumerate().map(|(k, t)| if self.pages && t.is_empty() { (k + 1).to_string() } else { format!("{}. {}", k + 1, if t.is_empty() { crate::lang::tr("Sin título") } else { t }) }).collect();
        let marked = (0..self.titles.len()).map(|k| picked.contains(&k)).collect();
        vec![
            vec![Control::Muted(self.name.clone())],
            vec![Control::Slides(Grid { id: LIST, size: (620., 340.), names, selected: self.last, marked, previews: self.from.clone() })],
            vec![Control::Label(if self.pages { "Páginas" } else { "Diapositivas" }.into()), Control::TextField { id: RANGE, width: 220. }, Control::Muted(trf!("{} de {}", picked.len(), self.titles.len()))],
            if self.pages { vec![] } else { vec![Control::Checkbox { id: DESIGN, text: "Conservar su diseño".into(), on: self.design }] },
        ]
    }
    fn mark(&self, id: u8) -> Option<Act> {
        (id == LIST).then_some(Act::Choose(LIST, self.last as u16))
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            // The arrows only go along them: the space key marks.
            Act::Choose(LIST, k) if d.by_key => self.last = k as usize,
            Act::Choose(LIST, k) => {
                let mut v = parse_range(d.text(RANGE), self.titles.len()).unwrap_or_default();
                let k = k as usize;
                self.last = k;
                if v.contains(&k) {
                    v.retain(|x| *x != k);
                } else {
                    // In its place, unless another order was written.
                    let at = if v.is_sorted() { v.partition_point(|x| *x < k) } else { v.len() };
                    v.insert(at, k);
                }
                d.set(RANGE, &write_range(&v));
            }
            Act::Toggle(DESIGN) => self.design = !self.design,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let p = parse_range(d.text(RANGE), self.titles.len()).ok_or_else(|| trf!("Escribe números del 1 al {}, como «1-3, 5»", self.titles.len()))?;
        if p.is_empty() {
            return Err(if self.pages { "Elige alguna página" } else { "Elige alguna diapositiva" }.into());
        }
        let (at, design) = (self.at, self.design);
        let from = &self.from;
        app.with_slides(|v, _| {
            let e = v.editor_for_import().ok_or("no se puede editar")?;
            let made = catch_unwind(AssertUnwindSafe(|| from.with(|q| e.import_slides(q, &p, at, design)))).unwrap_or_else(|_| Err("no se ha podido hacer".into()))?;
            v.show_new(made);
            Ok(())
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())?;
        self.warnings.extend(app.what_was_left().into_iter().map(String::from));
        if let Some(p) = app.tabs.get_mut(app.current) {
            for w in std::mem::take(&mut self.warnings) {
                if !p.warnings.contains(&w) {
                    p.warnings.push(w);
                }
            }
        }
        Ok(())
    }
}
impl Content for Album {
    fn title(&self) -> String {
        "Álbum de fotos".into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Crear")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Muted(if self.pictures.len() == 1 { "1 imagen".into() } else { trf!("{} imágenes", self.pictures.len()) })],
            vec![Control::Label("Imágenes en cada diapositiva".into()), Control::Dropdown { id: PER_SLIDE, width: 80., options: ["1", "2", "4"].map(String::from).to_vec(), selected: [1, 2, 4].iter().position(|n| *n == self.per_slide).unwrap_or(0) }],
            vec![Control::Checkbox { id: NAMES, text: "Poner el nombre debajo".into(), on: self.names }],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(PER_SLIDE, k) => self.per_slide = [1, 2, 4][k as usize % 3],
            Act::Toggle(NAMES) => self.names = !self.names,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let mut pictures = vec![];
        let mut total = 0;
        let mut bad = 0;
        for p in &self.pictures {
            match read_picture(p, &mut app.fonts) {
                Ok(x) => {
                    total += x.bytes.len() as u64;
                    if total > MAX_ALBUM {
                        return Err("son demasiadas imágenes para un álbum".into());
                    }
                    pictures.push(x);
                }
                Err(_) => bad += 1,
            }
        }
        if pictures.is_empty() {
            return Err("ninguno de esos archivos es una imagen que se pueda usar".into());
        }
        let n = pictures.len();
        let (per, names) = (self.per_slide, self.names);
        app.with_slides(|v, _| {
            v.leave_text();
            let at = if v.in_master() { v.num() - 1 } else { v.current };
            let first = v.editor.as_mut().ok_or("no se puede editar")?.photo_album(at, pictures, per, names)?;
            v.show_new((first..first + n.div_ceil(per)).collect());
            Ok(())
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())?;
        if bad > 0 {
            app.notify(if bad == 1 { "1 archivo no se ha podido leer".into() } else { trf!("{} archivos no se han podido leer", bad) });
        }
        Ok(())
    }
}
impl Content for Rename {
    fn title(&self) -> String {
        "Cambiar el nombre".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label("Nombre".into()), Control::TextField { id: NAME, width: 300. }]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let name = d.text(NAME).to_string();
        let i = self.i;
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.rename_master(i, &name)).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
#[path = "deck_tests.rs"]
mod tests;
