//! Master documents: a text cut into chapters, each in its file, and the chapters of a master that
//! is open: their order, new ones and those to take out.
use super::*;
use crate::ui::dialog::form::{Form, Item, Values};
use crate::ui::dialog::{Act, Content, Control, Dialog};
use odf::text::{Piece, Put};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Op {
    /// Asks where to cut the text, and then for the file.
    Create,
    /// Already asked.
    Save,
    /// The chapters of the one that is open.
    Chapters,
    /// The chapter chosen there, and the master again after changing it.
    Open,
    Reread,
}
pub type Made = Result<(PathBuf, usize, Vec<String>), String>;

const LEVEL: u8 = 1;
const LIST: u8 = 1;
const UP: u8 = 2;
const DOWN: u8 = 3;
const ADD: u8 = 4;
const REMOVE: u8 = 5;
const OPEN: u8 = 6;

impl App {
    fn on_master(&self) -> bool {
        self.tabs.get(self.current).is_some_and(|p| matches!(&p.view, View::Word(v) if v.slides.is_none()) && !p.path.as_os_str().is_empty() && crate::master::is_master(&p.path))
    }
    /// The entry of the File menu.
    pub(in crate::ui) fn master_choice(&self) -> bar::Choice {
        let own = |o| Action::Shared(Cmd::Master(o));
        if self.on_master() { op("Capítulos del documento maestro…", "", own(Op::Chapters)) } else { op("Crear un documento maestro…", "", own(Op::Create)) }
    }
    pub(super) fn master_document(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::Create => self.ask_master(),
            Op::Chapters => self.open_chapters(),
            Op::Open => {
                if let Some(f) = self.shared.chapter.take() {
                    self.open(f);
                }
            }
            Op::Reread => self.reload(),
            Op::Save => {
                let p = self.tabs.get(self.current)?;
                let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0);
                let folder = p.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
                return Some(WindowCommand::SaveAs { id: p.id, name: format!("{base}.odm"), folder, pdf: false, purpose: SavePurpose::Master });
            }
        }
        None
    }
    fn ask_master(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let levels = ["Título 1", "Título 1 y Título 2", "Título 1, Título 2 y Título 3"].map(|s| crate::lang::tr(s).to_string()).to_vec();
        let items = vec![
            Item::Note("Cada capítulo se guarda en su propio archivo, junto al documento maestro."),
            Item::Note("Este documento se queda como está."),
            Item::Choice(LEVEL, "Un capítulo por cada", levels, 0),
        ];
        let apply = |app: &mut App, v: &Values| {
            app.shared.master_levels = v.choice(LEVEL) as u8 + 1;
            app.shared.chosen = Some(Action::Shared(Cmd::Master(Op::Save)));
            Ok(())
        };
        self.open_form(Form::new("Crear un documento maestro", items, Box::new(apply)), vec![]);
    }
    /// The file for the new master: it and its chapters are written in another thread.
    pub(in crate::ui) fn make_master(&mut self, id: u64, path: PathBuf) {
        let levels = self.shared.master_levels.clamp(1, 9);
        let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) else { return };
        let View::Word(v) = &mut p.view else { return };
        let text = match v.with_editor_mut(|e| e.bytes()) {
            Some(Ok(b)) => b,
            Some(Err(e)) => {
                p.note = Some(e);
                return;
            }
            None => return,
        };
        p.note = Some("Creando el documento maestro…".into());
        let send = self.sender.clone();
        std::thread::spawn(move || {
            let r = catch_unwind(AssertUnwindSafe(|| crate::master::make_from(&path, text, levels))).unwrap_or_else(|_| Err("no se ha podido crear el documento maestro".into()));
            send(Event::Shared(Message::Master(id, r.map(|(n, lost)| (path, n, lost)))));
        });
    }
    pub(super) fn master_done(&mut self, id: u64, r: Made) {
        let note = match r {
            Ok((path, n, lost)) => {
                self.open(path);
                let said = match n {
                    0 => "Documento maestro creado sin capítulos: no hay títulos por los que cortar".to_string(),
                    1 => "Documento maestro creado, con 1 capítulo".into(),
                    n => trf!("Documento maestro creado, con {} capítulos", n),
                };
                if lost.is_empty() { said } else { format!("{}. {}", crate::lang::message(&said), trf!("Puede faltar algo: {}", crate::formats::joined(&lost))) }
            }
            Err(e) => trf!("No se ha creado el documento maestro: {}", crate::lang::message(&e)),
        };
        if let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) {
            p.note = Some(note);
        }
    }
    fn open_chapters(&mut self) {
        if !self.on_master() {
            return;
        }
        let Some(p) = self.tabs.get(self.current) else { return };
        if p.is_modified() {
            return self.notify("Guarda antes tus cambios en otro documento: el maestro se lee de nuevo al cambiar sus capítulos");
        }
        let path = p.path.clone();
        let read = std::fs::read(&path).map_err(ooxml::why_not_read).and_then(|b| Ok((odf::text::pieces(&b)?, b)));
        match read {
            Ok((v, bytes)) => {
                let list = v.into_iter().enumerate().map(|(i, p)| (Put::Old(i), p)).collect();
                self.open_dialog(Box::new(Chapters { path, bytes, list, selected: 0, changed: false, warned: false }), vec![], LIST);
            }
            Err(e) => self.notify(trf!("No se puede leer el documento maestro: {}", crate::lang::message(&e))),
        }
    }
}

struct Chapters {
    path: PathBuf,
    /// The master as it was read: if it is another one on accepting, nothing is written.
    bytes: Vec<u8>,
    list: Vec<(Put, Piece)>,
    selected: usize,
    changed: bool,
    /// It was said that its signatures go.
    warned: bool,
}
impl Chapters {
    fn chapter(&self) -> Option<&str> {
        self.list.get(self.selected).and_then(|x| if let Piece::Chapter(c) = &x.1 { Some(c.href.as_str()) } else { None })
    }
}
impl Content for Chapters {
    fn title(&self) -> String {
        "Capítulos del documento maestro".into()
    }
    fn button(&self) -> Option<&'static str> {
        Some(if self.warned { "Guardar sin las firmas" } else { "Aceptar" })
    }
    fn width(&self) -> f32 {
        560.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let line = |p: &Piece| match p {
            Piece::Chapter(c) => crate::master::shown(&c.href),
            Piece::Text(t) if t.is_empty() => crate::lang::tr("Texto del documento maestro").to_string(),
            Piece::Text(t) => trf!("Texto: {}", t),
        };
        let button = |id, s: &str| Control::Button { id, text: s.into() };
        let mut buttons = vec![button(UP, "Subir"), button(DOWN, "Bajar"), button(ADD, "Añadir…")];
        if self.chapter().is_some() {
            buttons.extend([button(REMOVE, "Quitar"), button(OPEN, "Abrir")]);
        }
        vec![
            vec![Control::List { id: LIST, width: 528., rows: 10, options: self.list.iter().map(|x| line(&x.1)).collect(), selected: self.selected }],
            buttons,
            vec![Control::Muted("Los capítulos están en la carpeta del documento maestro, o en las que tiene dentro.".into())],
            vec![Control::Muted("Al quitar uno, su archivo se queda donde está.".into())],
        ]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        d.note = None;
        let last = self.list.len().saturating_sub(1);
        match a {
            Act::Choose(LIST, i) => self.selected = (i as usize).min(last),
            Act::Button(UP) if self.selected > 0 => {
                self.list.swap(self.selected, self.selected - 1);
                (self.selected, self.changed) = (self.selected - 1, true);
            }
            Act::Button(DOWN) if self.selected < last => {
                self.list.swap(self.selected, self.selected + 1);
                (self.selected, self.changed) = (self.selected + 1, true);
            }
            Act::Button(ADD) => app.ask_dialog_file(),
            Act::Button(REMOVE) if self.chapter().is_some() => {
                self.list.remove(self.selected);
                (self.selected, self.changed) = (self.selected.min(self.list.len().saturating_sub(1)), true);
            }
            Act::Button(OPEN) => match self.chapter().map(|h| crate::master::file_of(&self.path, h)) {
                Some(Some(_)) if self.changed => d.note = Some("Acepta antes los cambios".into()),
                Some(Some(f)) => {
                    app.shared.chapter = Some(f);
                    app.shared.chosen = Some(Action::Shared(Cmd::Master(Op::Open)));
                    d.close = true;
                }
                Some(None) => d.note = Some("El capítulo no está en la carpeta del documento maestro".into()),
                None => {}
            },
            _ => {}
        }
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let Ok(f) = x.downcast::<PathBuf>() else { return };
        match crate::master::href_of(&self.path, &f) {
            Ok(href) => {
                let name = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let at = if self.list.is_empty() { 0 } else { self.selected + 1 };
                self.list.insert(at, (Put::New { href: href.clone(), name }, Piece::Chapter(odf::text::Chapter { href, part: false })));
                (self.selected, self.changed) = (at, true);
            }
            Err(e) => d.note = Some(e),
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        if !self.changed {
            return Ok(());
        }
        if let Some(who) = crate::file_lock::holder(&self.path) {
            return Err(who.message());
        }
        if std::fs::read(&self.path).map_err(|e| ooxml::why_not_written(&e))? != self.bytes {
            return Err("El archivo ha cambiado: cierra este cuadro y ábrelo otra vez".into());
        }
        if !self.warned && ::signatures::is_signed(&self.bytes) {
            self.warned = true;
            return Err("Al guardarlo se quitan las firmas digitales".into());
        }
        let new: Vec<Put> = self.list.iter().map(|x| x.0.clone()).collect();
        let (b, lost) = crate::ui::outgoing_or_none(odf::text::arranged(&self.bytes, &new)?)?;
        ooxml::save_atomic(&self.path, &b).map_err(|e| e.to_string())?;
        app.shared.chosen = Some(Action::Shared(Cmd::Master(Op::Reread)));
        if !lost.is_empty() {
            app.notify(trf!("Puede faltar algo: {}", crate::formats::joined(&lost)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn made_and_its_chapters_changed() {
        let d = testdir::TempDir::new("master-ui");
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        let heading = |e: &mut document::edit::Editor, mut s: document::edit::Selection| {
            for (i, l) in ["One", "Two", "Three"].into_iter().enumerate() {
                if i > 0 {
                    s = e.split(s)?;
                }
                s = e.write(s, l, &[])?;
                s = e.paragraph_format(s, &document::edit::ParaChange { outline: Some(Some(0)), ..Default::default() }, None)?;
            }
            Ok(s)
        };
        b.app.edit_word(heading);
        assert_eq!(b.app.master_choice().order, Some(Action::Shared(Cmd::Master(Op::Create))));
        b.app.make(Action::Shared(Cmd::Master(Op::Create)));
        b.paint();
        let Some(WindowCommand::SaveAs { id, name, purpose, .. }) = b.key(Key::Enter, false) else { panic!("asks for a file") };
        assert!(name.ends_with(".odm"));
        let p = d.join("book.odm");
        b.app.handle_event(purpose.answer(id, Some(p.clone())));
        b.wait_for(|e| matches!(e, Event::Shared(Message::Master(..))));
        b.wait();
        b.paint();
        assert!(b.app.tabs.len() == 2 && b.app.on_master(), "{:?}", b.app.tabs[0].note);
        let names = |p: &Path| odf::text::chapters(&std::fs::read(p).unwrap()).unwrap().into_iter().map(|c| crate::master::shown(&c.href)).collect::<Vec<_>>();
        assert_eq!(names(&p), ["book 01 One.odt", "book 02 Two.odt", "book 03 Three.odt"]);
        // The second goes first, the third away, and a new one comes.
        std::fs::copy(d.join("book 01 One.odt"), d.join("new.odt")).unwrap();
        b.app.make(Action::Shared(Cmd::Master(Op::Chapters)));
        b.paint();
        for a in [Act::Choose(LIST, 1), Act::Button(UP), Act::Choose(LIST, 2), Act::Button(REMOVE)] {
            b.app.make(Action::Dialog(a));
        }
        let Some(WindowCommand::Files(id, what)) = b.app.make(Action::Dialog(Act::Button(ADD))) else { panic!("asks for a file") };
        b.app.handle_event(Event::Files(id, what, vec![d.join("new.odt")]));
        // One from elsewhere is not taken.
        b.app.make(Action::Dialog(Act::Button(ADD)));
        b.app.handle_event(Event::Files(id, what, vec![std::env::current_exe().unwrap()]));
        assert!(b.app.dialog.as_ref().unwrap().note.is_some());
        b.app.make(Action::Dialog(Act::Accept));
        assert!(b.app.dialog.is_none());
        b.wait();
        assert_eq!(names(&p), ["book 02 Two.odt", "book 01 One.odt", "new.odt"]);
        assert!(d.join("book 03 Three.odt").exists());
        // And one is opened.
        b.app.make(Action::Shared(Cmd::Master(Op::Chapters)));
        b.app.make(Action::Dialog(Act::Button(OPEN)));
        b.wait();
        assert!(b.app.tabs[b.app.current].path.ends_with("book 02 Two.odt"));
        // One that is signed says so before it is changed, and is as it was until it is said again.
        let mut q = ooxml::Package::from_bytes(std::fs::read(&p).unwrap()).unwrap();
        q.set("META-INF/documentsignatures.xml", b"<document-signatures/>".to_vec());
        let signed = q.write().unwrap();
        assert!(::signatures::is_signed(&signed));
        std::fs::write(&p, &signed).unwrap();
        b.app.open(p.clone());
        b.wait();
        b.app.make(Action::Shared(Cmd::Master(Op::Chapters)));
        b.app.make(Action::Dialog(Act::Button(DOWN)));
        b.app.make(Action::Dialog(Act::Accept));
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
        assert_eq!(std::fs::read(&p).unwrap(), signed);
        b.app.make(Action::Dialog(Act::Accept));
        assert!(b.app.dialog.is_none());
        assert_eq!(names(&p), ["book 01 One.odt", "book 02 Two.odt", "new.odt"]);
        assert!(!::signatures::is_signed(&std::fs::read(&p).unwrap()));
    }
}
