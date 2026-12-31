//! Changes of a workbook that take their time, such as sorting a million rows: another thread makes them,
//! while a small dialog says so and lets them be cancelled. What takes little is made here and now, as
//! any other, and what turns out to take little there never opens the dialog.
//!
//! The tab keeps meanwhile a workbook that can be seen, but neither changed nor saved; what had begun to be
//! saved before goes on, and is told when the other one is back. If the thread breaks, that workbook stays.
use super::dialog::{Content, Control, Dialog, CANCEL};
use super::*;
use ::spreadsheet::edit::Editor;
use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

/// Fewer cells than these are nothing to wait for.
const MANY: u64 = if cfg!(test) { 2_000 } else { 100_000 };
/// The window waits this long before it says anything.
const SOON: Duration = Duration::from_millis(150);
/// What is cancelled usually stops within this time.
const STOPS: Duration = Duration::from_millis(100);

type Made = Box<dyn Any + Send>;
/// The editor and the workbook come back whatever happens. Without a result, it was stopped.
type Back = (Editor, ::spreadsheet::Workbook, Option<Result<Made, String>>);
struct Job {
    num: u64,
    tab: u64,
    stop: Arc<AtomicBool>,
    back: Receiver<Back>,
    then: Box<dyn FnOnce(&mut App, Made)>,
    before: Before,
    /// Only what some cells say changes, and that number of `moves` before.
    texts: Option<u64>,
}
#[derive(Default)]
pub(super) struct Apart {
    num: u64,
    job: Option<Job>,
}
/// How the sheet was before a change.
pub(super) struct Before {
    names: Vec<String>,
    pub version: u64,
    place: Option<crate::sheet_view::places::Place>,
}
impl Before {
    pub fn of(e: &Editor, v: &mut SheetView) -> Before {
        // Some changes write first those that there were.
        v.tell_place();
        Before { names: v.names(), version: e.version(), place: v.place_now() }
    }
    /// The sheet shows what there is now.
    pub fn shown(self, e: &Editor, v: &mut SheetView, good: bool) {
        if e.version() != self.version {
            v.keep_place(self.version, self.place);
        }
        if e.version() != self.version || good {
            v.after_edit(&self.names);
        }
    }
}
/// What came of asking for a change.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Went {
    Done,
    /// The note of the tab says why.
    Failed,
    /// It will be told when it ends.
    Apart,
}

pub(super) fn size(r: &::spreadsheet::Range) -> u64 {
    (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64
}

struct Working;
impl Content for Working {
    fn title(&self) -> String {
        "Un momento…".into()
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn close_button(&self) -> &'static str {
        "Cancelar"
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Muted("Son muchas celdas y todavía se están cambiando. Si cancelas, la hoja se queda como está.".into())]]
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        app.cancel_apart();
        Ok(())
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        app.cancel_apart();
    }
    fn working(&self) -> bool {
        true
    }
}

impl App {
    /// Whether that tab has a change being made.
    pub(super) fn is_apart(&self, tab: u64) -> bool {
        self.apart.job.as_ref().is_some_and(|j| j.tab == tab)
    }
    /// Changes the workbook in view, in another thread if it is about many `cells`; `then` gets what comes
    /// of it, when it does.
    pub(super) fn edit_apart<T: Send + 'static>(&mut self, cells: u64, what: impl FnOnce(&mut Editor, &mut ::spreadsheet::Workbook) -> Result<T, String> + Send + 'static, then: impl FnOnce(&mut App, T) + 'static) -> Went {
        self.edit_apart_with(false, cells, what, then)
    }
    /// The same of a change of only what some cells say: what was chosen to search in it still is.
    pub(super) fn edit_texts_apart<T: Send + 'static>(&mut self, cells: u64, what: impl FnOnce(&mut Editor, &mut ::spreadsheet::Workbook) -> Result<T, String> + Send + 'static, then: impl FnOnce(&mut App, T) + 'static) -> Went {
        self.edit_apart_with(true, cells, what, then)
    }
    fn edit_apart_with<T: Send + 'static>(&mut self, texts: bool, cells: u64, what: impl FnOnce(&mut Editor, &mut ::spreadsheet::Workbook) -> Result<T, String> + Send + 'static, then: impl FnOnce(&mut App, T) + 'static) -> Went {
        if cells < MANY || self.apart.job.is_some() {
            return match self.edit(|e, v| {
                let moves = e.moves();
                let r = what(e, &mut v.workbook);
                if texts {
                    v.same_places(moves, e.moves());
                }
                r
            }) {
                Some(x) => {
                    then(self, x);
                    Went::Done
                }
                None => Went::Failed,
            };
        }
        let what = Box::new(move |e: &mut Editor, l: &mut ::spreadsheet::Workbook| what(e, l).map(|x| Box::new(x) as Made));
        let then = Box::new(move |app: &mut App, x: Made| {
            if let Ok(x) = x.downcast::<T>() {
                then(app, *x);
            }
        });
        let went = self.start_apart(texts, what, then);
        if went == Went::Apart && self.dialog.is_none() {
            self.open_dialog(Box::new(Working), vec![], CANCEL);
        }
        went
    }
    /// The same for the dialog that is being accepted or touched, which waits below the other: it comes back
    /// with the reason if it fails. `true` if it is already done.
    pub(super) fn dialog_apart<T: Send + 'static>(&mut self, cells: u64, what: impl FnOnce(&mut Editor, &mut ::spreadsheet::Workbook) -> Result<T, String> + Send + 'static, then: impl FnOnce(&mut App, T) + 'static) -> Result<bool, String> {
        match self.edit_apart(cells, what, then) {
            Went::Failed => Err(dialog::note(self)),
            went => Ok(went == Went::Done),
        }
    }
    /// The same on each of the chosen sheets, as one step.
    pub(super) fn edit_group_apart<T: Send + 'static>(&mut self, cells: u64, what: impl Fn(&mut Editor, &mut ::spreadsheet::Workbook, usize) -> Result<T, String> + Send + 'static, then: impl FnOnce(&mut App, T) + 'static) -> Went {
        let sheets = self.sheet_view().map(|v| v.chosen_sheets()).unwrap_or_default();
        self.edit_apart(cells.saturating_mul(sheets.len() as u64), move |e, l| e.on_sheets(l, &sheets, &what), then)
    }
    /// How many cells there are in the whole workbook: a new sheet may have to write them all.
    pub(super) fn cells_of_book(&mut self) -> u64 {
        self.sheet_view().map_or(0, |v| v.workbook.sheets.iter().map(|h| h.num_cells() as u64).sum())
    }
    /// How many cells there may be in those ranges of the sheet in view.
    pub(super) fn cells_in(&mut self, v: &[::spreadsheet::Range]) -> u64 {
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return 0 };
        v.iter().map(|r| size(&h.in_use(*r))).sum()
    }
    #[allow(clippy::type_complexity)]
    fn start_apart(&mut self, texts: bool, what: Box<dyn FnOnce(&mut Editor, &mut ::spreadsheet::Workbook) -> Result<Made, String> + Send>, then: Box<dyn FnOnce(&mut App, Made)>) -> Went {
        if !self.can_edit() || !self.leave_shape_text() {
            return Went::Failed;
        }
        let em = self.sender.clone();
        let Some(p) = self.tabs.get_mut(self.current) else { return Went::Failed };
        let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { return Went::Failed };
        Self::sign_changes(e, v);
        let (before, texts) = (Before::of(e, v), texts.then(|| e.moves()));
        // The one that stays has the same to save, and knows whether it is.
        let Some(stays) = e.fork() else {
            return match self.edit(|e, v| what(e, &mut v.workbook)) {
                Some(x) => {
                    then(self, x);
                    Went::Done
                }
                None => Went::Failed,
            };
        };
        let (mut e, mut l) = (std::mem::replace(e, stays), v.workbook.clone());
        self.apart.num += 1;
        let (num, stop) = (self.apart.num, Arc::new(AtomicBool::new(false)));
        let (tx, back) = channel();
        // The thread waits for them: if it cannot begin, they are still here.
        let (give, take) = channel::<(Editor, ::spreadsheet::Workbook)>();
        let halt = stop.clone();
        let thread = move || {
            let Ok((mut e, mut l)) = take.recv() else { return };
            // If it breaks, what is half done is lost, and the one that stayed is good.
            let r = catch_unwind(AssertUnwindSafe(move || {
                let r = e.unless_stopped(&mut l, &halt, |e, l| what(e, l));
                (e, l, r)
            }));
            if let Ok(r) = r {
                let _ = tx.send(r);
            }
            drop(tx);
            em(Event::Apart(num));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().name("cambio".into()).stack_size(64 << 20).spawn(thread).is_err() {
            p.editor = Some(e);
            p.note = Some("no se ha podido empezar".into());
            return Went::Failed;
        }
        if let Err(back) = give.send((e, l)) {
            (e, l) = back.0;
            (p.editor, v.workbook) = (Some(e), l);
            p.note = Some("no se ha podido empezar".into());
            return Went::Failed;
        }
        p.is_loading = true;
        p.note = None;
        let job = Job { num, tab: p.id, stop, back, then, before, texts };
        // In the tests it is never there so soon, however fast the thread is: it is told when they wait for it.
        let soon = if cfg!(test) { Err(std::sync::mpsc::RecvTimeoutError::Timeout) } else { job.back.recv_timeout(SOON) };
        match soon {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                self.apart.job = Some(job);
                Went::Apart
            }
            r => {
                self.apart.job = Some(job);
                self.come_back(r.ok())
            }
        }
    }
    pub(super) fn apart_event(&mut self, num: u64) {
        if let Some(j) = self.apart.job.as_ref().filter(|j| j.num == num) {
            let r = j.back.try_recv().ok();
            self.come_back(r);
        }
    }
    /// The sheet stays as it was. If what is being done takes long to stop, the sheet waits for it.
    fn cancel_apart(&mut self) {
        let Some(j) = &self.apart.job else { return };
        j.stop.store(true, Relaxed);
        let (tab, r) = (j.tab, j.back.recv_timeout(STOPS));
        match r {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if let Some(p) = self.tabs.iter_mut().find(|p| p.id == tab) {
                    p.note = Some("Cancelando…".into());
                }
            }
            r => _ = self.come_back(r.ok()),
        }
    }
    /// Before closing: what is being done is of no use, and the workbook has to be the whole one.
    pub(super) fn leave_apart(&mut self) {
        if let Some(j) = &self.apart.job {
            j.stop.store(true, Relaxed);
            let r = j.back.recv().ok();
            self.come_back(r);
        }
    }
    /// The same when the program ends without asking: it does not wait for ever.
    pub(super) fn leave_apart_soon(&mut self, max: Duration) {
        let Some(j) = &self.apart.job else { return };
        j.stop.store(true, Relaxed);
        if let Ok(r) = j.back.recv_timeout(max) {
            self.come_back(Some(r));
        }
    }
    fn come_back(&mut self, r: Option<Back>) -> Went {
        let Some(job) = self.apart.job.take() else { return Went::Failed };
        // Its dialog gives way to the one it was asked from.
        let mut asked = None;
        if self.dialog.as_ref().is_some_and(|d| d.is_working()) {
            asked = self.dialog.take().and_then(|d| d.under_it());
        }
        let Some(i) = self.tabs.iter().position(|p| p.id == job.tab) else { return Went::Failed };
        let here = std::mem::replace(&mut self.current, i);
        let p = &mut self.tabs[i];
        p.is_loading = false;
        let cancelled = job.stop.load(Relaxed);
        let version = job.before.version;
        let r = match (r, &mut p.view) {
            (Some((mut e, mut l, r)), View::Sheet(v)) => {
                // It ended just when it was cancelled.
                if r.is_some() && cancelled {
                    while e.version() != job.before.version && e.revert(&mut l).is_some() {}
                }
                v.workbook = l;
                if let Some(moves) = job.texts {
                    v.same_places(moves, e.moves());
                }
                let r = r.filter(|_| !cancelled);
                job.before.shown(&e, v, matches!(r, Some(Ok(_))));
                p.editor = Some(e);
                match r {
                    Some(r) => r,
                    None => Err("Cancelado: la hoja se queda como estaba".into()),
                }
            }
            // The one that stayed is good, but it did not have the steps.
            _ => Err("No se ha podido hacer: la hoja sigue como estaba, pero lo anterior ya no se puede deshacer".into()),
        };
        let r = self.changed(r);
        if r.is_some() {
            self.grow_written(version);
        }
        // What was being saved is known by the one that is back.
        self.receive_saved();
        let went = match r {
            Some(x) => {
                (job.then)(self, x);
                Went::Done
            }
            None => {
                if let Some(mut d) = asked {
                    d.note = self.tabs[i].note.take().filter(|_| !cancelled);
                    self.dialog = Some(*d);
                }
                Went::Failed
            }
        };
        self.current = here;
        went
    }
}

#[cfg(test)]
#[path = "apart_tests.rs"]
mod tests;
