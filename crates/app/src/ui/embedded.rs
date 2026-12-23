//! Objects with a document inside, in texts, presentations and drawings: opening them in their
//! program and taking back what is saved there, inserting them, and saving a copy of what one
//! has. What is not a document of ours is never run or opened: it is said what it is.
use super::file::Prompt;
use super::*;
use crate::component::Component;
use crate::embedded;
use binary::ole::{inside as content, Inside};
use ooxml::embedded::{Format, Kind};
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Op {
    /// A new one, which is opened at once.
    New(Kind),
    File,
    Open,
    Copy,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Word(u32),
    /// Slide and shape.
    Slide(usize, u32),
}
/// An object that is open in its program.
pub struct Child {
    path: PathBuf,
    tab: u64,
    place: Place,
    /// What it has had inside: undoing brings any of them back, and it is found by them.
    known: Vec<u64>,
    /// How big the last one is drawn on its own, in points.
    size: (f32, f32),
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
                    Ok(()) => return self.open_object(),
                    Err(e) => self.notify(trf!("No se ha insertado: {}", e)),
                }
            }
            Op::File if self.can_edit() => return Some(WindowCommand::Files(self.tabs.get(self.current)?.id, FilesFor::Object)),
            Op::File => {}
            Op::Open => return self.open_object(),
            Op::Copy => return self.object_copy(),
        }
        None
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
            _ => false,
        };
        if done { Ok(()) } else { Err(self.tabs.get(self.current).and_then(|p| p.note.clone()).unwrap_or_default()) }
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
            _ => None,
        }
    }
    /// What the menu of the chosen object starts with, if it has something inside.
    pub(in crate::ui) fn object_choices(&mut self) -> Vec<bar::Choice> {
        if self.object_place().is_none() {
            return vec![];
        }
        let cmd = |o| Action::Shared(shared::Cmd::Object(o));
        vec![op("Abrir el objeto", "", cmd(Op::Open)), op("Guardar una copia del objeto…", "", cmd(Op::Copy)), rule()]
    }
    /// A double click on an object that is chosen already: `true` if it has been opened.
    pub(in crate::ui) fn double_click_object(&mut self, x: f32, y: f32) -> bool {
        if self.dialog.is_some() || !self.is_chosen_at(x, y) || self.object_place().is_none() {
            return false;
        }
        self.dnd = Drag::No;
        self.open_object();
        true
    }
    /// What the object of a tab says and has.
    fn object_at(&mut self, tab: usize, p: Place) -> Option<(ooxml::embedded::Said, Option<Vec<u8>>)> {
        match (&mut self.tabs.get_mut(tab)?.view, p) {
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
    fn open_object(&mut self) -> Option<WindowCommand> {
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
        // It is open already, with what the document has now.
        let open = self.program.objects.borrow().iter().find(|c| c.tab == id && c.place == place && c.known.last() == Some(&was) && embedded::holder(&c.path).is_some()).map(|c| c.path.clone());
        if let Some(p) = open {
            self.show_object(p);
            return None;
        }
        match content(data) {
            Inside::Document(b, f) => {
                let size = embedded::look(&b, &f, None, &mut self.fonts).map(|l| l.size).unwrap_or_default();
                match embedded::leave(&b, &f, &title, self.suite.component) {
                    Ok(path) => {
                        self.program.objects.borrow_mut().push(Child { path: path.clone(), tab: id, place, known: vec![was], size });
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
        let (_, data) = self.object_at(self.current, place)?;
        let Some(data) = data else {
            self.notify("El documento no trae lo que tiene dentro el objeto");
            return None;
        };
        let (name, bytes) = match content(data) {
            Inside::Document(b, f) => (format!("{}.{}", crate::lang::tr("Objeto"), f.ext), b),
            Inside::File { name, bytes } => (name, bytes),
        };
        self.ask_object_copy(id, name, bytes)
    }
    fn ask_object_copy(&mut self, id: u64, name: String, bytes: Vec<u8>) -> Option<WindowCommand> {
        let folder = self.tabs.iter().find(|p| p.id == id).and_then(|p| p.path.parent()).filter(|d| d.is_absolute()).map(Path::to_path_buf);
        self.shared.object = Some((name.clone(), bytes));
        Some(WindowCommand::SaveAs { id, name, folder, pdf: false, purpose: SavePurpose::Object })
    }
    pub(in crate::ui) fn save_object_copy(&mut self, id: u64, path: PathBuf) {
        let Some((name, b)) = self.shared.object.take() else { return };
        let mut path = path;
        if let (None, Some(e)) = (path.extension(), Path::new(&name).extension()) {
            path.set_extension(e);
            if path.exists() {
                return self.note_on(id, trf!("No se ha guardado: ya existe {}", path.file_name().unwrap_or_default().to_string_lossy()));
            }
        }
        let note = match ooxml::save_atomic(&path, &b) {
            Ok(()) => trf!("Copia guardada en {}", path.file_name().unwrap_or_default().to_string_lossy()),
            Err(e) => trf!("No se ha guardado: {}", e),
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
            if let Ok(b) = std::fs::read(&path) {
                self.shared.object = Some((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), b));
            }
            self.prompt = Some(Prompt {
                de: Some(tab),
                text: "No se ha podido poner en el documento lo que has guardado del objeto".into(),
                detail: crate::lang::message(&e).into_owned(),
                buttons: vec![("Guardar una copia…", Action::Shared(shared::Cmd::ObjectLost)), ("Cerrar", Action::Cancelled)],
            });
        }
    }
    /// What could not be put back, to a file.
    pub(in crate::ui) fn lost_object(&mut self) -> Option<WindowCommand> {
        let (name, b) = self.shared.object.take()?;
        let id = self.tabs.get(self.current)?.id;
        self.ask_object_copy(id, name, b)
    }
    fn take_object(&mut self, tab: usize, path: &Path) -> Result<(), String> {
        let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
        if len > ooxml::embedded::MAX_BYTES as u64 {
            return Err("el objeto es demasiado grande".into());
        }
        let b = std::fs::read(path).map_err(|e| e.to_string())?;
        let f = ooxml::embedded::format(&b).ok_or("no se puede poner un archivo con contraseña o de otro formato")?;
        let (at, known, size) = {
            let v = self.program.objects.borrow();
            let c = v.iter().find(|c| c.path == path).ok_or("el objeto ya no está en el documento")?;
            (c.place, c.known.clone(), c.size)
        };
        if known.last() == Some(&print(&b)) && self.find_object(tab, at, &known[known.len() - 1..]).is_some() {
            return Ok(());
        }
        let place = self.find_object(tab, at, &known).ok_or("el objeto ya no está en el documento")?;
        let old = self.object_at(tab, place).and_then(|o| o.1).and_then(|d| match content(d) {
            Inside::Document(b, _) => Some(b),
            _ => None,
        });
        let l = embedded::look(&b, &f, old.as_deref(), &mut self.fonts)?;
        let now = print(&b);
        let fit = |shown: (f32, f32), most: f32| new_size(shown, size, l.size, most);
        let png = l.png;
        let done = match place {
            Place::Word(id) => self.in_word(|v, fonts| {
                v.edit(fonts, |e, s| {
                    let to = e.object_info(id).and_then(|i| fit((i.width, i.height), 470.));
                    e.set_embedded(s, id, b, &f, png, to)
                })
            }).is_some(),
            Place::Slide(i, id) => self.with_slides(|v, fonts| {
                let e = v.editor.as_mut().ok_or("no se puede editar")?;
                let shown = e.draw(i, fonts)?.1.into_iter().find(|s| s.id == id).map(|s| (s.bbox[2], s.bbox[3]));
                let to = shown.and_then(|s| fit(s, 900.));
                e.set_embedded(i, id, b, &f, png, to)
            }).is_some(),
        };
        if !done {
            return Err(self.tabs.get(tab).and_then(|p| p.note.clone()).unwrap_or_default());
        }
        if let Some(c) = self.program.objects.borrow_mut().iter_mut().find(|c| c.path == path) {
            c.known.push(now);
            (c.place, c.size) = (place, l.size);
        }
        self.note_on(self.tabs[tab].id, crate::lang::tr("Objeto actualizado").into());
        Ok(())
    }
    /// Where the object is now: where it was if it has one of the contents it is known by, or
    /// anywhere else with one of them.
    fn find_object(&mut self, tab: usize, at: Place, known: &[u64]) -> Option<Place> {
        let own = |b: Option<Vec<u8>>| b.is_some_and(|b| known.contains(&print(&b)));
        match (&mut self.tabs.get_mut(tab)?.view, at) {
            (View::Word(v), Place::Word(id)) => {
                let e = v.editor_mut()?;
                let all = e.embedded_objects();
                all.iter().copied().filter(|x| *x == id).chain(all.iter().copied()).find(|x| own(e.embedded_data(*x))).map(Place::Word)
            }
            (View::Slides(v), Place::Slide(i, id)) => {
                let e = v.editor.as_mut()?;
                if i < e.num() && own(e.embedded_data(i, id)) {
                    return Some(at);
                }
                (0..e.num()).find_map(|i| e.embedded_objects(i).into_iter().find(|x| own(e.embedded_data(i, *x))).map(|id| Place::Slide(i, id)))
            }
            _ => None,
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
