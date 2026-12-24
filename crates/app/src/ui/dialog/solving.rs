//! The solver at work: it runs in its own thread on a copy of the workbook, while a small
//! dialog says how it goes and lets it be cancelled.
use super::*;
use ::spreadsheet::solver::{self, Model, Solution};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum Message {
    /// Seconds, and the best result so far.
    Progress(u64, Option<f64>),
    Done(Result<Solution, String>),
}
struct Job {
    num: u64,
    tab: u64,
    /// Of the editor, and the names, that are others if the file is read again.
    version: u64,
    names: Arc<::spreadsheet::names::Names>,
    stop: Arc<AtomicBool>,
}
#[derive(Default)]
pub(in super::super) struct Solving {
    num: u64,
    job: Option<Job>,
    /// The dialog that is about to go on top of the one with the model.
    opening: Option<Box<Dialog>>,
}
impl Solving {
    pub fn running(&self) -> bool {
        self.job.as_ref().is_some_and(|j| !j.stop.load(Relaxed))
    }
    pub(super) fn opening(&mut self) -> Option<Box<Dialog>> {
        self.opening.take()
    }
}

struct Progress {
    text: String,
    stop: Arc<AtomicBool>,
}
impl Content for Progress {
    fn title(&self) -> String {
        "Solver".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Muted(self.text.clone())]]
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn close_button(&self) -> &'static str {
        "Cancelar"
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
    fn receive(&mut self, _: &mut App, _: &mut Dialog, x: Box<dyn std::any::Any>) {
        if let Ok(t) = x.downcast::<String>() {
            self.text = *t;
        }
    }
}
/// However the dialog goes away, the search is of no use any more.
impl Drop for Progress {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

fn shown(x: f64) -> String {
    crate::regional::decimal(((x * 1e6).round() / 1e6).to_string())
}

impl App {
    pub(in super::super) fn solving(&self) -> bool {
        self.solving.running()
    }
    pub(super) fn start_solver(&mut self, m: Model) -> Result<(), String> {
        if !self.can_edit() {
            return Err(conditional::note(self));
        }
        let p = self.tabs.get(self.current).ok_or("No hay ninguna hoja")?;
        let (View::Sheet(v), Some(e)) = (&p.view, &p.editor) else { return Err("No hay ninguna hoja".into()) };
        let (book, tab, version) = (v.workbook.clone(), p.id, e.version());
        self.solving.num += 1;
        let (num, em, stop) = (self.solving.num, self.sender.clone(), Arc::new(AtomicBool::new(false)));
        self.solving.job = Some(Job { num, tab, version, names: book.names.clone(), stop: stop.clone() });
        let content = Progress { text: crate::lang::tr("Buscando la solución…").into(), stop: stop.clone() };
        let thread = move || {
            let start = Instant::now();
            let told = std::cell::Cell::new(start);
            let ask = |best: Option<f64>| {
                if told.get().elapsed() >= Duration::from_millis(500) {
                    told.set(Instant::now());
                    em(Event::Solver(num, Message::Progress(start.elapsed().as_secs(), best)));
                }
                stop.load(Relaxed)
            };
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| solver::solve(&book, &m, &ask))).unwrap_or_else(|_| Err("no se ha podido calcular".into()));
            drop(book);
            em(Event::Solver(num, Message::Done(r)));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().name("solver".into()).stack_size(64 << 20).spawn(thread).is_err() {
            self.solving.job = None;
            return Err("no se ha podido empezar".into());
        }
        self.solving.opening = Some(Box::new(Dialog::new(tab, Box::new(content), vec![], 0)));
        Ok(())
    }
    pub(in super::super) fn solver_event(&mut self, num: u64, m: Message) {
        // Cancelled, or an older one.
        if !self.solving.running() || self.solving.job.as_ref().is_none_or(|j| j.num != num) {
            return;
        }
        let r = match m {
            Message::Progress(secs, best) => {
                let t = match best {
                    Some(x) => trf!("Buscando la solución… {} s. La mejor hasta ahora: {}", secs, shown(x)),
                    None => trf!("Buscando la solución… {} s", secs),
                };
                let Some(tab) = self.solving.job.as_ref().map(|j| j.tab) else { return };
                return self.give_dialog(tab, Box::new(t));
            }
            Message::Done(r) => r,
        };
        let Some(job) = self.solving.job.take() else { return };
        // Not stopped: its dialog is the one on top, over the one with the model.
        let model = self.dialog.take().and_then(|mut d| d.previous.take());
        let Some(i) = self.tabs.iter().position(|p| p.id == job.tab) else { return };
        let r = r.and_then(|s| {
            let p = &self.tabs[i];
            let same = p.editor.as_ref().is_some_and(|e| e.version() == job.version) && matches!(&p.view, View::Sheet(v) if Arc::ptr_eq(&v.workbook.names, &job.names));
            if !same {
                return Err("La hoja ha cambiado mientras se buscaba la solución: no se ha aplicado".to_string());
            }
            let here = std::mem::replace(&mut self.current, i);
            let done = self.dialog_edit(|e, v| e.apply_solution(&mut v.workbook, &s));
            if done.is_ok() {
                self.notify(if s.linear { trf!("Solución encontrada: {}. Deshacer devuelve los valores de antes", shown(s.result)) } else { trf!("Mejor solución encontrada: {}. Puede haber otra lejos de los valores de partida", shown(s.result)) });
            }
            self.current = here;
            done
        });
        if let (Err(e), Some(mut d)) = (r, model) {
            d.note = Some(e);
            self.dialog = Some(*d);
        }
    }
}
