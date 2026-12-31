//! Links to other workbooks: the list, and bringing their values. Another file is only read when
//! the user asks for it, here or by typing a formula that names it: never by opening a document.
use super::*;
use crate::file_link;
use ::spreadsheet::Workbook;
use std::path::{Path, PathBuf};

const LIST: u8 = 1;
const UPDATE: u8 = 2;
const ALL: u8 = 3;
const SOURCE: u8 = 4;
const BREAK: u8 = 5;
/// Bytes of a workbook that a link leads to.
const MAX_FILE: u64 = 200 << 20;
/// Workbooks that are read in one go.
const MAX_AT_ONCE: usize = 200;

/// What is said of the books when all have been read, and if all went well.
struct Finished(String, bool);
/// One of the workbooks asked for: its number, where it was looked for when it is a new source,
/// what the link says, and what came out.
pub struct Read {
    k: usize,
    source: Option<String>,
    target: String,
    book: Result<Workbook, String>,
}
/// The values that one of them gives: its number, what the link said, its new source, its name
/// and the cells.
struct Got {
    k: usize,
    target: String,
    source: Option<String>,
    name: String,
    taken: ::spreadsheet::books::Taken,
}
/// Of a job, one by one; without anything, it has finished.
pub type Message = (u64, u64, Option<Box<Read>>);

#[derive(Default)]
pub(in super::super) struct Books {
    /// The number of the last job, and the tab it is for while it works.
    num: u64,
    pub(in super::super) busy: Option<u64>,
    /// The file dialog was asked for, for that link.
    ask: Option<usize>,
    asking: bool,
    /// What has been read, until all of it has: it is one step to undo.
    taken: Vec<Got>,
    failed: Vec<String>,
}

/// The workbook a link leads to, with the values it was saved with.
pub(in super::super) fn load(target: &str, base: Option<&Path>) -> Result<Workbook, String> {
    let tr = |s: &str| crate::lang::tr(s).to_string();
    let f = file_link::check(target, base).map_err(|e| tr(e.message()))?;
    let kind = crate::ui::class(&f);
    if !file_link::own(&f) || !matches!(kind, crate::ui::Class::Sheet | crate::ui::Class::Csv) {
        return Err(tr("No es una hoja de cálculo"));
    }
    if std::fs::metadata(&f).map_err(ooxml::why_not_read)?.len() > MAX_FILE {
        return Err(tr("El archivo es demasiado grande"));
    }
    let text = |e: ooxml::Error| e.to_string();
    if kind == crate::ui::Class::Csv {
        return ::spreadsheet::csv::open(&f).map_err(text);
    }
    let b = crate::formats::read(&f).map_err(|e| match crate::encrypted::prompt(&e) {
        Some(_) => tr("Tiene contraseña: ábrelo antes en otra pestaña"),
        None => e.strip_prefix(crate::formats::FOREIGN).unwrap_or(&e).to_string(),
    })?;
    Workbook::from_package(&mut ooxml::Package::from_bytes(b.0).map_err(text)?, &mut |_| {}).map_err(text)
}

struct Links {
    /// Number, path, and formulas that use it.
    list: Vec<(usize, String, usize)>,
    selected: usize,
    waiting: Vec<usize>,
    working: bool,
}
impl Links {
    fn reread(&mut self, l: &Workbook) {
        let uses = l.far_uses();
        self.list = l.books.list.iter().enumerate().filter(|(k, b)| b.is_file && uses[*k] > 0).map(|(k, _)| (k, l.books.path_text(k), uses[k])).collect();
        self.waiting = l.far_waiting();
        self.selected = self.selected.min(self.list.len().saturating_sub(1));
    }
}
impl Content for Links {
    fn title(&self) -> String {
        "Vínculos con otros libros".into()
    }
    fn width(&self) -> f32 {
        620.
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        if self.list.is_empty() {
            return vec![vec![Control::Muted("Ninguna fórmula lee otro libro.".into())]];
        }
        let state = |k: usize| crate::lang::tr(if self.waiting.contains(&k) { "sin leer" } else { "valores guardados" });
        // Where it leads is said whole: the name alone could be of any file.
        let options = self.list.iter().map(|(k, p, n)| {
            let (name, _) = crate::ui::shared::file_link_brief(Path::new(p));
            format!("{name}   ·   {}   ·   {}", if *n == 1 { crate::lang::tr("1 fórmula").to_string() } else { trf!("{} fórmulas", n) }, state(*k))
        });
        let mut v = vec![vec![Control::List { id: LIST, width: 580., rows: 6, options: options.collect(), selected: self.selected }]];
        if let Some((_, p, _)) = self.list.get(self.selected) {
            v.push(vec![Control::Muted(match ::spreadsheet::books::is_network(p) {
                true => crate::lang::tr("Está en otro equipo de la red: no se lee. Se conservan sus valores.").to_string(),
                false => {
                    let (name, folder) = crate::ui::shared::file_link_brief(Path::new(p));
                    format!("{folder}{}{name}", if folder.is_empty() { "" } else { "/" })
                }
            })]);
        }
        v.push(vec![Control::Muted(if self.working { "Leyendo los otros libros…" } else { "Los otros libros solo se leen al actualizar. Hazlo si te fías de este documento." }.into())]);
        if !self.working {
            v.push(vec![
                Control::Button { id: UPDATE, text: "Actualizar".into() },
                Control::Button { id: ALL, text: "Actualizar todos".into() },
                Control::Button { id: SOURCE, text: "Cambiar el origen…".into() },
                Control::Button { id: BREAK, text: "Romper el vínculo".into() },
            ]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        d.note = None;
        let chosen = self.list.get(self.selected).map(|x| x.0);
        match (a, chosen) {
            (Act::Choose(LIST, i), _) => self.selected = (i as usize).min(self.list.len().saturating_sub(1)),
            (Act::Button(UPDATE), Some(k)) => self.start(app, d, vec![(k, None)]),
            (Act::Button(ALL), _) => self.start(app, d, self.list.iter().map(|x| (x.0, None)).collect()),
            (Act::Button(SOURCE), Some(k)) if app.can_edit() => (app.books.ask, app.books.asking) = (Some(k), true),
            (Act::Button(BREAK), Some(k)) => match app.dialog_edit(|e, v| e.break_book(&mut v.workbook, k)) {
                Ok(n) => {
                    d.say(if n == 1 { crate::lang::tr("1 fórmula convertida en valor").to_string() } else { trf!("{} fórmulas convertidas en valores", n) });
                    if let Some(v) = app.sheet_view() {
                        self.reread(&v.workbook);
                    }
                }
                Err(e) => d.note = Some(e),
            },
            _ => {}
        }
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let x = match x.downcast::<PathBuf>() {
            Ok(p) => {
                if let Some(k) = app.books.ask.take() {
                    self.start(app, d, vec![(k, Some(*p))]);
                }
                return;
            }
            Err(x) => x,
        };
        // The job has finished, with what went wrong.
        if let Ok(r) = x.downcast::<Finished>() {
            self.working = false;
            d.tell(r.0, r.1);
            if let Some(v) = app.sheet_view() {
                self.reread(&v.workbook);
            }
        }
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}
impl Links {
    fn start(&mut self, app: &mut App, d: &mut Dialog, v: Vec<(usize, Option<PathBuf>)>) {
        match app.read_books(v) {
            Ok(()) => self.working = true,
            Err(e) => d.note = Some(e),
        }
    }
}

impl App {
    pub(in super::super) fn open_books(&mut self) {
        if !self.confirm_cell(0, 0) {
            return;
        }
        let working = self.books.busy.is_some();
        let Some(v) = self.sheet_view() else { return };
        let mut g = Links { list: vec![], selected: 0, waiting: vec![], working };
        g.reread(&v.workbook);
        self.open_dialog(Box::new(g), vec![], LIST);
    }
    /// The labels dialog asks for the file with the data: it comes back to it.
    pub(super) fn ask_labels_data(&mut self) {
        self.ask_dialog_file();
    }
    /// A dialog asks for a file, that it receives as a path.
    pub(in super::super) fn ask_dialog_file(&mut self) {
        self.books.asking = true;
    }
    /// The file dialog that the list, or the headers, have asked for.
    pub(in super::super) fn books_file(&mut self) -> Option<WindowCommand> {
        if std::mem::take(&mut self.dialog_picture) {
            return Some(WindowCommand::Image(self.tabs.get(self.current)?.id));
        }
        if let Some(o) = self.bars_file() {
            return Some(o);
        }
        std::mem::take(&mut self.books.asking).then_some(())?;
        Some(WindowCommand::Files(self.tabs.get(self.current)?.id, FilesFor::Link))
    }
    /// A formula typed by hand names another workbook: that is asking for it.
    pub(in super::super) fn read_typed_books(&mut self, typed: &str) {
        if !typed.starts_with(['=', '{']) || !(typed.contains('[') || typed.contains("'#")) || self.books.busy.is_some() {
            return;
        }
        let Some(v) = self.sheet_view() else { return };
        let v = v.workbook.books_typed(typed);
        if !v.is_empty() {
            let _ = self.read_books(v.into_iter().map(|k| (k, None)).collect());
        }
    }
    /// Reads those links in another thread, some of them from a new place.
    fn read_books(&mut self, mut v: Vec<(usize, Option<PathBuf>)>) -> Result<(), String> {
        if !self.can_edit() {
            return Err(conditional::note(self));
        }
        if self.books.busy.is_some() {
            return Err("Ya se están leyendo otros libros".into());
        }
        v.truncate(MAX_AT_ONCE);
        let p = self.tabs.get(self.current).ok_or("No hay ninguna hoja")?;
        let View::Sheet(w) = &p.view else { return Err("No hay ninguna hoja".into()) };
        let base = w.workbook.books.folder.clone().or_else(|| std::path::absolute(&p.path).ok().filter(|_| !p.path.as_os_str().is_empty())?.parent().map(Path::to_path_buf));
        let jobs: Vec<(usize, Option<String>, String, String)> = v.into_iter().filter_map(|(k, new)| {
            let b = w.workbook.books.list.get(k).filter(|b| b.is_file)?;
            Some((k, new.map(|p| p.to_string_lossy().into_owned()), b.target.clone(), w.workbook.books.path_text(k)))
        }).collect();
        let (tab, em) = (p.id, self.sender.clone());
        self.books.num += 1;
        let num = self.books.num;
        self.books.busy = Some(tab);
        (self.books.taken, self.books.failed) = (vec![], vec![]);
        let thread = move || {
            for (k, source, target, shown) in jobs {
                // A path as it is, and not as a link writes it, where `%` means something: what the
                // user has seen is what is read, however the link says it.
                let t = source.as_ref().unwrap_or(&shown).replace('%', "%25").replace('#', "%23");
                let book = std::panic::catch_unwind(|| load(&t, base.as_deref())).unwrap_or_else(|_| Err(crate::lang::tr("no se ha podido leer").into()));
                em(Event::Books((tab, num, Some(Box::new(Read { k, source, target, book })))));
            }
            em(Event::Books((tab, num, None)));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().name("libros".into()).stack_size(16 << 20).spawn(thread).is_err() {
            self.books.busy = None;
            return Err("no se ha podido empezar".into());
        }
        Ok(())
    }
    pub(in super::super) fn books_event(&mut self, (tab, num, r): Message) {
        if num != self.books.num {
            return;
        }
        let at = self.tabs.iter().position(|p| p.id == tab);
        let Some(r) = r else {
            self.books.busy = None;
            let taken = std::mem::take(&mut self.books.taken);
            let mut read = 0;
            if let Some(i) = at {
                let here = std::mem::replace(&mut self.current, i);
                read = self.put_books(taken);
                self.current = here;
            }
            let failed = std::mem::take(&mut self.books.failed);
            let t = match (read, failed.first()) {
                (_, Some(e)) if failed.len() == 1 => e.clone(),
                (_, Some(e)) => format!("{} ({})", e, trf!("y {} más", failed.len() - 1)),
                (1, None) => crate::lang::tr("1 libro actualizado").to_string(),
                (n, None) => trf!("{} libros actualizados", n),
            };
            if let Some(i) = at {
                self.tabs[i].note = Some(t.clone());
                self.give_dialog(tab, Box::new(Finished(t, failed.is_empty())));
            }
            return;
        };
        let Some(i) = at else { return };
        let here = std::mem::replace(&mut self.current, i);
        let done = self.take_book(*r);
        self.current = here;
        match done {
            Ok(x) => self.books.taken.push(x),
            Err(e) => self.books.failed.push(e),
        }
    }
    /// Puts in the workbook everything that has been read. Returns how many are whole.
    fn put_books(&mut self, v: Vec<Got>) -> usize {
        let (mut names, mut all) = (vec![], vec![]);
        for g in v {
            // Undone or changed meanwhile.
            if self.sheet_view().is_none_or(|v| v.workbook.books.list.get(g.k).is_none_or(|b| b.target != g.target)) {
                self.books.failed.push(crate::lang::tr("El vínculo ha cambiado mientras se leía").into());
                continue;
            }
            names.push((g.name, g.taken.lost.first().cloned()));
            all.push((g.k, g.source, g.taken));
        }
        if all.is_empty() {
            return 0;
        }
        if let Err(e) = self.dialog_edit(|e, v| e.update_books(&mut v.workbook, all)) {
            self.books.failed.push(trf!("No se ha podido leer «{}»: {}", names[0].0, crate::lang::tr(&e)));
            return 0;
        }
        let n = names.len();
        let lost: Vec<String> = names.into_iter().filter_map(|(name, h)| Some(trf!("«{}» ya no tiene la hoja «{}»", name, h?))).collect();
        let read = n - lost.len();
        self.books.failed.extend(lost);
        read
    }
    /// Takes what the formulas ask for from a workbook that has just been read.
    fn take_book(&mut self, r: Read) -> Result<Got, String> {
        let Some(v) = self.sheet_view() else { return Err(String::new()) };
        let l = &v.workbook;
        // Undone or changed meanwhile.
        if l.books.list.get(r.k).is_none_or(|b| b.target != r.target) {
            return Err("El vínculo ha cambiado mientras se leía".into());
        }
        let path = r.source.clone().unwrap_or_else(|| l.books.path_text(r.k));
        let name = crate::ui::shared::file_link_brief(Path::new(&path)).0;
        let fail = |e: &str| trf!("No se ha podido leer «{}»: {}", name, crate::lang::tr(e));
        let taken = r.book.and_then(|b| l.asked_of(r.k).take(&b)).map_err(|e| fail(&e))?;
        Ok(Got { k: r.k, target: r.target, source: r.source, name, taken })
    }
}
