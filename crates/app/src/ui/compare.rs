//! Compare or combine the open document with another version of it. The other file is read and
//! compared on another thread; what comes back is one step with tracked changes.
use super::*;
use document::compare::{self, Patch, Report, Task};

pub enum Message {
    /// File chosen for a tab.
    Chosen(u64, Task, PathBuf),
    Done { tab: u64, num: u64, name: String, task: Task, r: Result<Patch, String> },
}
/// Comparison in progress: its number, to ignore the ones that are no longer wanted.
#[derive(Default)]
pub(super) struct Comparing {
    num: u64,
    running: bool,
}
const MAX_FILE: u64 = 500 << 20;

fn name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn read_and_compare(path: &Path, s: compare::Snapshot, task: Task) -> Result<Patch, String> {
    let m = std::fs::metadata(path).map_err(|_| trf!("No se encuentra {}", name(path)))?;
    if !m.is_file() || m.len() > MAX_FILE {
        return Err(trf!("No se puede leer {}", name(path)));
    }
    if class(path) != Class::Word {
        return Err(trf!("{} no es un documento de texto", name(path)));
    }
    let q = crate::formats::package(path).map_err(|e| match crate::encrypted::prompt(&e) {
        Some(_) => crate::lang::tr("Ese archivo tiene contraseña: ábrelo antes y repítelo").to_string(),
        None => trf!("No se puede leer {}: {}", name(path), crate::lang::tr(e.trim_start_matches(crate::formats::FOREIGN))),
    })?;
    compare::run(s, q.0, task)
}

/// What to say about the result.
fn summary(r: &Report, task: Task, nothing: bool) -> String {
    let mut s = match (task, nothing) {
        (Task::Compare, true) => crate::lang::tr("Los dos documentos dicen lo mismo").to_string(),
        (Task::Combine, true) => crate::lang::tr("Ese documento no tiene cambios registrados que añadir").to_string(),
        (Task::Compare, false) => trf!("Inserciones: {}. Eliminaciones: {}. Al rechazar todo queda el otro documento", r.insertions, r.deletions),
        (Task::Combine, false) => trf!("Se han añadido los cambios de la copia. Inserciones: {}. Eliminaciones: {}", r.insertions, r.deletions),
    };
    let mut add = |x: String| {
        s.push_str(". ");
        s.push_str(&x);
    };
    if r.format_only > 0 {
        add(trf!("Párrafos que solo cambian de formato, sin marcar: {}", r.format_only));
    }
    if r.accepted {
        add(crate::lang::tr("Los cambios que ya había se han dado por aceptados").into());
    }
    if r.stories {
        add(crate::lang::tr("Hay encabezados o pies distintos que no se han comparado").into());
    }
    if r.lost > 0 {
        add(trf!("Objetos que no se han podido traer: {}", r.lost));
    }
    if r.missed > 0 {
        add(trf!("Cambios sin sitio en este documento: {}", r.missed));
    }
    s
}

impl App {
    pub(super) fn comparing(&self) -> bool {
        self.comparing.running
    }
    /// Asks for the other file.
    pub(super) fn ask_compare(&mut self, task: Task) -> Option<WindowCommand> {
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        let p = self.tabs.get(self.current)?;
        Some(WindowCommand::Compare { id: p.id, task, folder: p.path.parent().filter(|d| d.is_dir()).map(Path::to_path_buf) })
    }
    pub(super) fn compare_event(&mut self, m: Message) {
        match m {
            Message::Chosen(id, task, path) => self.start_compare(id, task, path),
            Message::Done { tab, num, name, task, r } => {
                if num != self.comparing.num {
                    return;
                }
                self.comparing.running = false;
                let current = self.tabs.get(self.current).is_some_and(|p| p.id == tab);
                let fonts = &mut self.fonts;
                let Some(p) = self.tabs.iter_mut().find(|p| p.id == tab) else { return };
                let View::Word(v) = &mut p.view else { return };
                let done = r.and_then(|x| {
                    let s = summary(&x.report, task, x.is_empty());
                    if x.is_empty() {
                        return Ok(s);
                    }
                    if v.current_selection().is_none() {
                        v.to_start();
                    }
                    v.edit(fonts, |e, sel| {
                        // They are of no use hidden.
                        let before = std::mem::replace(&mut e.doc.show_changes, true);
                        let r = e.apply_patch(sel, x);
                        if r.is_err() {
                            e.doc.show_changes = before;
                        }
                        r
                    })?;
                    Ok(s)
                });
                p.note = Some(match done {
                    Ok(s) => s,
                    Err(e) => trf!("No se ha podido comparar con {}: {}", name, crate::lang::tr(&e)),
                });
                if current {
                    self.find_again_here();
                }
            }
        }
    }
    fn start_compare(&mut self, id: u64, task: Task, path: PathBuf) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.tabs.get_mut(i).map(|p| &mut p.view) else { return };
        let Some(e) = v.editor_mut() else { return };
        e.close_group();
        let s = e.snapshot();
        self.comparing.num += 1;
        self.comparing.running = true;
        let (num, em, other) = (self.comparing.num, self.sender.clone(), name(&path));
        self.notify(trf!("Comparando con {}…", other));
        let thread = move || {
            let r = catch_unwind(AssertUnwindSafe(|| read_and_compare(&path, s, task))).unwrap_or_else(|_| Err("hay algo en ese archivo que no se puede comparar".into()));
            em(Event::Compare(Message::Done { tab: id, num, name: other, task, r }));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_err() {
            self.comparing.running = false;
            self.notify("no se ha podido empezar");
        }
    }
}

/// The dialog to choose the other version, on its own thread.
pub(crate) fn dialog(id: u64, task: Task, folder: Option<PathBuf>, em: EventSender) {
    std::thread::spawn(move || {
        let t = crate::component::Component::Writer.token();
        let mut d = rfd::FileDialog::new()
            .set_title(crate::lang::tr(if task == Task::Compare { "Comparar con otra versión" } else { "Combinar con una copia revisada" }))
            .add_filter(crate::lang::tr(t.kinds), t.extensions)
            .add_filter(crate::lang::tr("Todos los archivos"), &["*"]);
        if let Some(c) = folder {
            d = d.set_directory(c);
        }
        if let Some(r) = d.pick_file() {
            em(Event::Compare(Message::Chosen(id, task, r)));
        }
    });
}
