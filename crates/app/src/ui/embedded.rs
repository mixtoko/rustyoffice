//! Objects with a document inside, in texts, presentations and drawings: opening them in their
//! program and taking back what is saved there, inserting them, and saving a copy of what one
//! has. What is not a document of ours is never run or opened: it is said what it is.
use super::file::Prompt;
use super::*;
use crate::component::Component;
use crate::embedded;
use binary::ole::{inside as content, Inside};
use ooxml::embedded::{Format, Kind};
use ::spreadsheet::objects_many::Item;
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Op {
    /// A new one, which is opened at once.
    New(Kind),
    File,
    Open,
    /// The cells of the clipboard, as a new one.
    Paste,
    /// What is copied goes as a picture.
    Picture,
    /// The same with one in an old format, once it was said what happens to it.
    OpenOld,
    Copy,
}
/// What an object has inside, with the name to save it as.
pub(in crate::ui) struct Copy {
    name: String,
    bytes: Vec<u8>,
    /// Its tab and why it could not be put back, if it is nowhere else: it waits again when it
    /// is not saved.
    lost: Option<(u64, String)>,
}
/// What was saved in an object and could not be put back: the tab, and why.
pub(in crate::ui) struct Lost {
    tab: u64,
    why: String,
    name: String,
    bytes: Vec<u8>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Word(u32),
    /// Slide and shape.
    Slide(usize, u32),
    /// Sheet, and place among its controls.
    Sheet(usize, usize),
}
/// An object that is open in its program.
pub struct Child {
    path: PathBuf,
    tab: u64,
    place: Place,
    /// What tells it apart in its document, if it has not been read again since.
    mark: Option<String>,
    /// Those of all the objects there were when it was opened.
    others: Vec<String>,
    /// What it has had inside: undoing brings any of them back, and it is found by them.
    known: Vec<u64>,
    /// How big the last one is drawn on its own, in points.
    size: (f32, f32),
    /// The step that put it in a slide, new and empty: what is first written in it is undone with it.
    made: Option<u64>,
}

/// What is known of an object to find it.
struct Sought {
    place: Place,
    mark: Option<String>,
    others: Vec<String>,
    known: Vec<u64>,
}

fn print(b: &[u8]) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}
/// The program that made an object, for people.
fn program_name(prog: &str) -> String {
    const NAMES: [(&str, &str); 14] = [
        ("excel", "Microsoft Excel"),
        ("word", "Microsoft Word"),
        ("powerpoint", "Microsoft PowerPoint"),
        ("visio", "Microsoft Visio"),
        ("msproject", "Microsoft Project"),
        ("equation", "Microsoft Equation"),
        ("mathtype", "MathType"),
        ("acroexch", "Adobe Acrobat"),
        ("foxit", "Foxit"),
        ("autocad", "AutoCAD"),
        ("coreldraw", "CorelDRAW"),
        ("chemdraw", "ChemDraw"),
        ("opendocument", "LibreOffice"),
        ("origin", "Origin"),
    ];
    let low = prog.to_lowercase();
    match NAMES.iter().find(|n| low.starts_with(n.0)) {
        Some(n) => n.1.into(),
        None => prog.chars().filter(|c| !c.is_control()).take(60).collect(),
    }
}

impl App {
    pub(in crate::ui) fn embedded_op(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::New(k) => {
                let r = embedded::blank(k).and_then(|(b, f)| self.put_object(b, &f));
                match r {
                    Ok(()) => {
                        let made = self.last_slide_step();
                        let n = self.program.objects.borrow().len();
                        let o = self.open_object(false);
                        if let Some(c) = self.program.objects.borrow_mut().get_mut(n) {
                            c.made = made;
                        }
                        return o;
                    }
                    Err(e) => self.notify(trf!("No se ha insertado: {}", e)),
                }
            }
            Op::File if self.can_edit() => return Some(WindowCommand::Files(self.tabs.get(self.current)?.id, FilesFor::Object)),
            Op::File => {}
            Op::Paste => {
                self.shared.as_sheet = true;
                return Some(WindowCommand::Paste);
            }
            Op::Picture => return self.ask_picture(),
            Op::Open => return self.open_object(false),
            Op::OpenOld => return self.open_object(true),
            Op::Copy => return self.object_copy(),
        }
        None
    }
    fn last_slide_step(&mut self) -> Option<u64> {
        self.slides()?.editor.as_ref()?.last_step()
    }
    pub(in crate::ui) fn object_from_file(&mut self, p: &Path) {
        if let Err(e) = embedded::from_file(p).and_then(|(b, f)| self.put_object(b, &f)) {
            self.notify(trf!("No se ha insertado: {}", e));
        }
    }
    /// Puts a content as an object where the cursor is, or in the slide, and leaves it chosen.
    fn put_object(&mut self, b: Vec<u8>, f: &Format) -> Result<(), String> {
        if !self.can_edit() {
            return Err("no se puede editar".into());
        }
        let l = embedded::look(&b, f, None, &mut self.fonts)?;
        self.put_look(b, f, l)
    }
    /// The same when it is known how it is seen.
    pub(super) fn put_look(&mut self, b: Vec<u8>, f: &Format, l: embedded::Look) -> Result<(), String> {
        if !self.can_edit() {
            return Err("no se puede editar".into());
        }
        let done = match self.view() {
            Some(View::Word(_)) => {
                let before = self.word_objects();
                self.edit_word(|e, s| e.insert_embedded(s, b, f, l.png, l.size));
                let new = self.word_objects().into_iter().find(|id| !before.contains(id));
                new.is_some_and(|id| {
                    self.choose_object(id);
                    true
                })
            }
            Some(View::Slides(_)) => self.with_slides(|v, fonts| v.insert_object(fonts, impress::placing::Fit::Natural(l.size.0, l.size.1), |e, i, _| e.insert_embedded(i, b, f, l.png, l.size))).is_some(),
            Some(View::Sheet(_)) => {
                let Some((_, _, (r, c))) = self.active() else { return Err("no se puede editar".into()) };
                let (w, h) = (l.size.0 as f64 / 0.75, l.size.1 as f64 / 0.75);
                let k = self.edit(|e, v| {
                    let s = v.sheet().ok_or("no se puede editar")?;
                    let at = [s.width.pos(c), s.height.pos(r), w, h];
                    e.insert_embedded(&mut v.workbook, v.idx, at, b, f.prog, l.png)
                });
                k.is_some_and(|k| {
                    if let Some(v) = self.sheet_view() {
                        v.pick(vec![Item::Control(k)]);
                    }
                    true
                })
            }
            _ => false,
        };
        if done { Ok(()) } else { Err(self.tabs.get(self.current).and_then(|p| p.note.clone()).unwrap_or_default()) }
    }
    /// Pastes the cells of the clipboard as a sheet inside of the document.
    pub(in crate::ui) fn paste_as_sheet(&mut self, c: &mut dyn crate::clip::Source) {
        let made = (|| {
            let t = c.html().and_then(|h| crate::clip::guarded(|| ::spreadsheet::clip_table::read_html(&h))).ok_or("no hay celdas ni una tabla en el portapapeles")?;
            embedded::of_cells(&t)
        })();
        if let Err(e) = made.and_then(|(b, f)| self.put_object(b, &f)) {
            self.notify(trf!("No se ha insertado: {}", e));
        }
    }
    fn word_objects(&mut self) -> Vec<u32> {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) => v.with_editor(|e| e.embedded_objects()).unwrap_or_default(),
            _ => vec![],
        }
    }

    fn object_place(&mut self) -> Option<Place> {
        let chosen = self.selected_object_id();
        match self.tabs.get_mut(self.current).map(|p| &mut p.view)? {
            View::Word(v) => {
                let id = chosen?;
                v.with_editor(|e| e.is_embedded(id)).filter(|x| *x).map(|_| Place::Word(id))
            }
            View::Slides(v) => {
                let (i, &[id]) = (v.current, v.sel.as_slice()) else { return None };
                v.editor.as_mut()?.is_embedded(i, id).then_some(Place::Slide(i, id))
            }
            View::Sheet(v) => match v.picks()[..] {
                [Item::Control(k)] if v.is_object(k) => Some(Place::Sheet(v.idx, k)),
                _ => None,
            },
            _ => None,
        }
    }
    /// What the menu of the chosen object starts with, if it has something inside.
    pub(in crate::ui) fn object_choices(&mut self) -> Vec<bar::Choice> {
        if self.object_place().is_none() {
            return self.signature_choices();
        }
        let cmd = |o| Action::Shared(shared::Cmd::Object(o));
        vec![op("Abrir el objeto", "", cmd(Op::Open)), op("Guardar una copia del objeto…", "", cmd(Op::Copy)), rule()]
    }
    /// A double click on an object that is chosen already: `true` if it has been opened.
    pub(in crate::ui) fn double_click_object(&mut self, x: f32, y: f32) -> bool {
        // In a sheet it was just chosen.
        let on = matches!(self.view(), Some(View::Sheet(_))) || self.is_chosen_at(x, y);
        if self.dialog.is_some() || !on {
            return false;
        }
        if self.object_place().is_none() {
            let any = self.can_edit() && self.double_click_signature();
            if any {
                self.dnd = Drag::No;
            }
            return any;
        }
        self.dnd = Drag::No;
        self.open_object(false);
        true
    }
    /// What the object of a tab says and has.
    fn object_at(&mut self, tab: usize, p: Place) -> Option<(ooxml::embedded::Said, Option<Vec<u8>>)> {
        let t = self.tabs.get_mut(tab)?;
        match (&mut t.view, p) {
            (View::Sheet(v), Place::Sheet(i, k)) => {
                let c = v.workbook.sheets.get(i)?.controls.get(k)?;
                let said = ooxml::embedded::Said { prog: c.text.clone(), part: c.part.clone(), link: Some(c.link.clone()).filter(|l| !l.is_empty()) };
                Some((said, t.editor.as_mut()?.embedded_data(&v.workbook, i, k)))
            }
            (View::Word(v), Place::Word(id)) => {
                let e = v.editor_mut()?;
                Some((e.embedded(id)?, e.embedded_data(id)))
            }
            (View::Slides(v), Place::Slide(i, id)) => {
                let e = v.editor.as_mut()?;
                Some((e.embedded(i, id)?, e.embedded_data(i, id)))
            }
            _ => None,
        }
    }
    fn open_object(&mut self, told: bool) -> Option<WindowCommand> {
        if !self.can_edit() {
            return None;
        }
        let Some(place) = self.object_place() else {
            self.notify("Elige antes un objeto pulsando en él");
            return None;
        };
        let (said, data) = self.object_at(self.current, place)?;
        let tab = self.tabs.get(self.current)?;
        let (id, title) = (tab.id, trf!("Objeto de {}", tab.title.rsplit_once('.').map_or(tab.title.as_str(), |t| t.0)));
        if let Some(l) = said.link {
            self.tell_object(id, trf!("Este objeto es un enlace a otro archivo: {}", l.chars().filter(|c| !c.is_control()).take(300).collect::<String>()), "Se ve la última imagen que se guardó de él. RustyOffice no lo sigue.", false);
            return None;
        }
        let Some(data) = data else {
            self.notify("El documento no trae lo que tiene dentro el objeto");
            return None;
        };
        let was = print(&data);
        let marks = self.object_places(self.current);
        let mark = marks.iter().find(|m| m.0 == place).map(|m| m.1.clone());
        // It is open already, with what the document has now.
        let open = self.program.objects.borrow().iter().find(|c| c.tab == id && (c.place == place || c.mark.is_some()) && (c.mark == mark || c.mark.is_none()) && c.known.last() == Some(&was) && embedded::holder(&c.path).is_some()).map(|c| c.path.clone());
        if let Some(p) = open {
            self.show_object(p);
            return None;
        }
        match content(data) {
            Inside::Old { ext, format, warnings, .. } if !told => {
                let mut detail = trf!("Si lo cambias y lo guardas, el documento se quedará con un {}.", format.ext.to_uppercase());
                for w in warnings.iter().take(6) {
                    detail.push('\n');
                    detail.push_str(&crate::lang::message(w));
                }
                let copy = ("Guardar una copia…", Action::Shared(shared::Cmd::Object(Op::Copy)));
                let buttons = vec![("Abrir", Action::Shared(shared::Cmd::Object(Op::OpenOld))), copy, ("Cancelar", Action::Cancelled)];
                self.prompt = Some(Prompt { de: Some(id), text: trf!("Este objeto está en un formato antiguo: {}", ext.to_uppercase()), detail, buttons });
            }
            Inside::Document(b, f) | Inside::Old { document: b, format: f, .. } => {
                let size = embedded::look(&b, &f, None, &mut self.fonts).map(|l| l.size).unwrap_or_default();
                match embedded::leave(&b, &f, &title, self.suite.component) {
                    Ok(path) => {
                        self.program.objects.borrow_mut().push(Child { path: path.clone(), tab: id, place, mark, others: marks.into_iter().map(|m| m.1).collect(), known: vec![was], size, made: None });
                        self.show_object(path);
                    }
                    Err(e) => self.notify(trf!("No se puede abrir: {}", e)),
                }
            }
            Inside::File { name, .. } => {
                let of = program_name(&said.prog);
                let text = if of.is_empty() { trf!("Este objeto lleva dentro un archivo: {}", name) } else { trf!("Este objeto es de otro programa: {}", of) };
                self.tell_object(id, text, "RustyOffice no abre ni ejecuta lo que lleva dentro. Puedes guardar una copia y abrirla con su programa, si te fías de quien te mandó el documento.", true);
            }
        }
        None
    }
    fn tell_object(&mut self, id: u64, text: String, detail: &str, copy: bool) {
        let mut buttons = vec![("Cerrar", Action::Cancelled)];
        if copy {
            buttons.insert(0, ("Guardar una copia…", Action::Shared(shared::Cmd::Object(Op::Copy))));
        }
        self.prompt = Some(Prompt { de: Some(id), text, detail: detail.into(), buttons });
    }
    /// Opens the file of an object in the program it belongs to.
    fn show_object(&mut self, path: PathBuf) {
        let own = self.suite.component;
        let c = Component::from_path(&path).unwrap_or(own);
        if own == Component::Office || c == own {
            return self.open(path);
        }
        std::thread::spawn(move || {
            if let Err(e) = crate::dispatch::forward(c, vec![path]) {
                eprintln!("{}: {e}", own.id());
            }
        });
    }
    /// Asks where to save what the chosen object has inside, or what could not be put back.
    fn object_copy(&mut self) -> Option<WindowCommand> {
        let id = self.tabs.get(self.current)?.id;
        let place = self.object_place().or_else(|| {
            self.notify("Elige antes un objeto pulsando en él");
            None
        })?;
        self.load_editing();
        let (_, data) = self.object_at(self.current, place)?;
        let Some(data) = data else {
            self.notify("El documento no trae lo que tiene dentro el objeto");
            return None;
        };
        let (name, bytes) = match content(data) {
            Inside::Document(b, f) => (format!("{}.{}", crate::lang::tr("Objeto"), f.ext), b),
            Inside::Old { ext, bytes, .. } => (format!("{}.{ext}", crate::lang::tr("Objeto")), bytes),
            Inside::File { name, bytes } => (name, bytes),
        };
        self.ask_object_copy(id, Copy { name, bytes, lost: None })
    }
    fn ask_object_copy(&mut self, id: u64, c: Copy) -> Option<WindowCommand> {
        let folder = self.tabs.iter().find(|p| p.id == id).and_then(|p| p.path.parent()).filter(|d| d.is_absolute()).map(Path::to_path_buf);
        self.let_object_go();
        let name = c.name.clone();
        self.shared.object = Some(c);
        Some(WindowCommand::SaveAs { id, name, folder, pdf: false, purpose: SavePurpose::Object })
    }
    /// The copy is not going to be saved.
    pub(in crate::ui) fn let_object_go(&mut self) {
        if let Some(Copy { name, bytes, lost: Some((tab, why)) }) = self.shared.object.take() {
            self.shared.lost.push_front(Lost { tab, why, name, bytes });
        }
    }
    pub(in crate::ui) fn save_object_copy(&mut self, id: u64, path: PathBuf) {
        let Some(c) = &self.shared.object else { return };
        let mut path = path;
        if let (None, Some(e)) = (path.extension(), Path::new(&c.name).extension()) {
            path.set_extension(e);
            if path.exists() {
                self.let_object_go();
                return self.note_on(id, trf!("No se ha guardado: ya existe {}", path.file_name().unwrap_or_default().to_string_lossy()));
            }
        }
        let (b, lost) = super::tools::properties::outgoing(c.bytes.clone());
        let note = match ooxml::save_atomic(&path, &b) {
            Ok(()) => {
                self.shared.object = None;
                let said = trf!("Copia guardada en {}", path.file_name().unwrap_or_default().to_string_lossy());
                if lost.is_empty() { said } else { format!("{said}. {}", trf!("Puede faltar algo: {}", crate::formats::joined(&lost))) }
            }
            Err(e) => {
                self.let_object_go();
                trf!("No se ha guardado: {}", e)
            }
        };
        self.note_on(id, note);
    }
    fn note_on(&mut self, tab: u64, note: String) {
        if let Some(p) = self.tabs.iter_mut().find(|p| p.id == tab) {
            p.note = Some(note);
        }
    }

    // ---------- Where the object is open ----------

    /// Before saving the file of an object: `true` if the document that had it is still there.
    pub(in crate::ui) fn object_has_home(&self, p: &Path) -> bool {
        embedded::holder(p).is_some_and(|c| c == self.suite.component || crate::dispatch::is_open(c))
    }
    /// The file of an object was written: its document gets what it has now.
    pub(in crate::ui) fn object_saved(&mut self, p: &Path) -> Result<(), String> {
        let c = embedded::holder(p).ok_or("el documento que lo contiene ya no está abierto")?;
        let m = embedded::message(p);
        if c == self.suite.component {
            self.open(m);
            return Ok(());
        }
        crate::dispatch::hand(c, m)
    }

    // ---------- Back in the document ----------

    /// What a tab has open stops having where to go back to.
    pub(in crate::ui) fn objects_closed(&mut self, tab: &Tab) {
        self.program.objects.borrow_mut().retain(|c| {
            if c.tab == tab.id {
                embedded::release(&c.path);
            }
            c.tab != tab.id
        });
        embedded::remove(&tab.path);
    }
    /// One was saved in its program.
    pub(in crate::ui) fn object_returned(&mut self, path: PathBuf) {
        let Some(tab) = self.program.objects.borrow().iter().find(|c| c.path == path).map(|c| c.tab) else { return };
        let Some(i) = self.tabs.iter().position(|p| p.id == tab) else {
            if let Some(w) = self.program.home(tab) {
                self.program.ask(windows::Ask::Tell(w, Event::Open(vec![embedded::message(&path)])));
            }
            return;
        };
        // It may not be the tab in view, and that one stays.
        let current = std::mem::replace(&mut self.current, i);
        let r = self.take_object(i, &path);
        self.current = current;
        if let Err(e) = r {
            if let Ok(bytes) = std::fs::read(&path) {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.shared.lost.push_back(Lost { tab, why: e, name, bytes });
                self.tell_lost();
            }
        }
    }
    /// Tells of the first one that could not be put back, when nothing else is being asked.
    pub(in crate::ui) fn tell_lost(&mut self) {
        if self.prompt.is_some() || self.shared.object.is_some() {
            return;
        }
        let Some(l) = self.shared.lost.front() else { return };
        self.prompt = Some(Prompt {
            de: Some(l.tab).filter(|t| self.tabs.iter().any(|p| p.id == *t)),
            text: "No se ha podido poner en el documento lo que has guardado del objeto".into(),
            detail: crate::lang::sentence(&l.why),
            buttons: vec![("Guardar una copia…", Action::Shared(shared::Cmd::ObjectLost)), ("Cerrar", Action::Cancelled)],
        });
    }
    /// A question was closed: if it was that one, the user does not want it.
    pub(in crate::ui) fn lost_dismissed(&mut self, p: &Prompt) {
        if p.buttons.iter().any(|b| b.1 == Action::Shared(shared::Cmd::ObjectLost)) {
            self.shared.lost.pop_front();
        }
    }
    /// What could not be put back, to a file.
    pub(in crate::ui) fn lost_object(&mut self) -> Option<WindowCommand> {
        let l = self.shared.lost.pop_front()?;
        let id = self.tabs.get(self.current).map_or(l.tab, |p| p.id);
        self.ask_object_copy(id, Copy { name: l.name, bytes: l.bytes, lost: Some((l.tab, l.why)) })
    }
    fn take_object(&mut self, tab: usize, path: &Path) -> Result<(), String> {
        let len = std::fs::metadata(path).map_err(ooxml::why_not_read)?.len();
        if len > ooxml::embedded::MAX_BYTES as u64 {
            return Err("el objeto es demasiado grande".into());
        }
        let b = std::fs::read(path).map_err(ooxml::why_not_read)?;
        let f = ooxml::embedded::format(&b).ok_or("no se puede poner un archivo con contraseña o de otro formato")?;
        let (at, size) = {
            let v = self.program.objects.borrow();
            let c = v.iter().find(|c| c.path == path).ok_or("el objeto ya no está en el documento")?;
            (Sought { place: c.place, mark: c.mark.clone(), others: c.others.clone(), known: c.known.clone() }, c.size)
        };
        if at.known.last() == Some(&print(&b)) && self.find_object(tab, &at, 1).is_some() {
            return Ok(());
        }
        if !self.can_edit() {
            return Err(self.tabs.get(tab).and_then(|p| p.note.clone()).unwrap_or_default());
        }
        let place = self.find_object(tab, &at, usize::MAX).ok_or("el objeto ya no está en el documento")?;
        let old = self.object_at(tab, place).and_then(|o| o.1).and_then(|d| match content(d) {
            Inside::Document(b, _) | Inside::Old { document: b, .. } => Some(b),
            Inside::File { .. } => None,
        });
        let l = embedded::look(&b, &f, old.as_deref(), &mut self.fonts)?;
        let now = print(&b);
        let (shown, most) = match place {
            Place::Word(id) => (self.in_word(|v, _| v.editor_mut().and_then(|e| e.object_info(id)).map(|i| (i.width, i.height)).ok_or_else(String::new)), 470.),
            Place::Slide(i, id) => (self.with_slides(|v, fonts| {
                let e = v.editor.as_mut().ok_or("no se puede editar")?;
                e.draw(i, fonts)?.1.into_iter().find(|s| s.id == id).map(|s| (s.bbox[2], s.bbox[3])).ok_or_else(|| "el objeto ya no está en el documento".into())
            }), 900.),
            Place::Sheet(i, k) => (self.sheet_view().and_then(|v| {
                let s = v.workbook.sheets.get(i)?;
                let [_, _, w, h] = ::spreadsheet::controls::place(s, s.controls.get(k)?);
                Some(((w * 0.75) as f32, (h * 0.75) as f32))
            }), 900.),
        };
        // The frames of LibreOffice show more than what is written: there it goes on as it was seen,
        // not stretched.
        let frame = shown.filter(|s| f.is_odf() && !(0.97..1.03).contains(&(s.0 * size.1 / (s.1 * size.0))));
        let png = match frame {
            Some(s) => embedded::fitted(&b, &f, s, &mut self.fonts)?,
            None => l.png,
        };
        let to = shown.filter(|_| frame.is_none()).and_then(|s| new_size(s, size, l.size, most));
        // With something else done in between, it is a step of its own.
        let made = self.program.objects.borrow_mut().iter_mut().find(|c| c.path == path).and_then(|c| c.made.take());
        let made = made.filter(|k| matches!(place, Place::Slide(..)) && self.last_slide_step() == Some(*k));
        let done = match place {
            Place::Word(id) => self.in_word(|v, fonts| v.edit(fonts, |e, s| e.set_embedded(s, id, b, &f, png, to))).is_some(),
            Place::Slide(i, id) => self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_embedded(i, id, b, &f, png, to)).is_some(),
            Place::Sheet(i, k) => self.edit(|e, v| {
                let s = v.workbook.sheets.get(i).ok_or("el objeto ya no está en el documento")?;
                let to = to.zip(s.controls.get(k)).map(|((w, h), c)| {
                    let [x, y, ..] = ::spreadsheet::controls::place(s, c);
                    [x, y, w as f64 / 0.75, h as f64 / 0.75]
                });
                e.set_embedded(&mut v.workbook, i, k, b, f.prog, png, to)
            }).is_some(),
        };
        if !done {
            return Err(self.tabs.get(tab).and_then(|p| p.note.clone()).unwrap_or_default());
        }
        if let (Some(k), Some(e)) = (made, self.slides().and_then(|v| v.editor.as_mut())) {
            e.join_to(k);
        }
        let marks = self.object_places(tab);
        let mark = marks.iter().find(|m| m.0 == place).map(|m| m.1.clone());
        if let Some(c) = self.program.objects.borrow_mut().iter_mut().find(|c| c.path == path) {
            c.known.push(now);
            (c.place, c.size) = (place, l.size);
            // After reading the document again, it is known once more.
            if c.mark.is_none() {
                (c.mark, c.others) = (mark, marks.into_iter().map(|m| m.1).collect());
            }
        }
        self.note_on(self.tabs[tab].id, crate::lang::tr("Objeto actualizado").into());
        Ok(())
    }
    /// Where the objects of a tab are, and what tells each one apart.
    fn object_places(&mut self, tab: usize) -> Vec<(Place, String)> {
        let Some(t) = self.tabs.get_mut(tab) else { return vec![] };
        match &mut t.view {
            View::Sheet(v) => {
                let Some(e) = &t.editor else { return vec![] };
                let all = v.workbook.sheets.iter().enumerate().flat_map(|(i, s)| (0..s.controls.len()).map(move |k| (i, k)));
                all.filter_map(|(i, k)| Some((Place::Sheet(i, k), e.embedded_mark(&v.workbook, i, k)?))).collect()
            }
            View::Word(v) => v.editor_mut().map(|e| e.embedded_objects().into_iter().map(|id| (Place::Word(id), id.to_string())).collect()).unwrap_or_default(),
            View::Slides(v) => {
                let Some(e) = v.editor.as_mut() else { return vec![] };
                (0..e.num()).flat_map(|i| e.embedded_objects(i).into_iter().filter_map(|id| Some((Place::Slide(i, id), e.embedded_mark(i, id)?))).collect::<Vec<_>>()).collect()
            }
            _ => vec![],
        }
    }
    /// Where the object is now: the one that is told apart as it was, if it has one of the `last`
    /// contents it is known by. Without it, one that was not there before and is the only one that
    /// has them, as when it was cut and pasted: never one that was already a copy of it.
    fn find_object(&mut self, tab: usize, o: &Sought, last: usize) -> Option<Place> {
        let known = &o.known[o.known.len().saturating_sub(last)..];
        let all = self.object_places(tab);
        let mut own = |p: Place| self.object_at(tab, p).and_then(|x| x.1).is_some_and(|b| known.contains(&print(&b)));
        if let Some(m) = &o.mark {
            if let Some(x) = all.iter().find(|x| x.1 == *m) {
                return Some(x.0).filter(|p| own(*p));
            }
        } else if own(o.place) {
            return Some(o.place);
        }
        let mut new = all.into_iter().filter(|x| !o.others.contains(&x.1) && own(x.0));
        new.next().filter(|_| new.next().is_none()).map(|x| x.0)
    }
    /// A document is read again, and its tab has another number: what is told apart in it changes.
    pub(in crate::ui) fn objects_renumbered(&mut self, old: u64, new: u64) {
        for c in self.program.objects.borrow_mut().iter_mut().filter(|c| c.tab == old) {
            (c.tab, c.mark, c.others) = (new, None, vec![]);
        }
    }
}

/// The size of an object once it has something else: at the scale it was seen before, and no
/// wider than `most` unless it already was. `None` if it stays.
fn new_size(shown: (f32, f32), before: (f32, f32), now: (f32, f32), most: f32) -> Option<(f32, f32)> {
    let close = |a: f32, b: f32| (a - b).abs() < 0.5;
    if close(before.0, now.0) && close(before.1, now.1) || now.0 <= 0. || now.1 <= 0. {
        return None;
    }
    let (kw, kh) = (shown.0 / before.0, shown.1 / before.1);
    // Its picture was not one of ours: it may have shown another part of it.
    let alike = kw.is_finite() && kh.is_finite() && kw > 0. && kh > 0. && (0.8..1.25).contains(&(kw / kh));
    let (kw, kh) = if alike { (kw, kh) } else { (1., 1.) };
    let (w, h) = (now.0 * kw, now.1 * kh);
    let k = (most.max(shown.0) / w).min(700f32.max(shown.1) / h).min(1.);
    Some((w * k, h * k))
}

#[cfg(test)]
#[path = "embedded_tests.rs"]
mod tests;
