//! Charts of a document that are linked to a workbook: the list of those workbooks, bringing what they say now, giving
//! them another one and leaving the data inside. A workbook is only read from here, by asking for it, once the whole path
//! of the file that is going to be read has been seen: never by opening the document, saving it or pasting.
use super::*;
use crate::file_link;
use crate::ui::dialog::books::load;
use crate::ui::dialog::brought::Read;
use crate::ui::dialog::{Act, ChartPlace, Content, Control, Dialog, CANCEL};
use ::spreadsheet::chart_link::Unlinked;
use ooxml::chart::parts::Data;
use ooxml::chart::{data, link, Chart};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum LinkOp {
    /// The workbooks that the charts of the document are linked to.
    List,
    /// The chosen chart takes its data inside.
    Break,
}

const LIST: u8 = 1;
const UPDATE: u8 = 2;
const ALL: u8 = 3;
const SOURCE: u8 = 4;
const BREAK: u8 = 5;
/// Bytes of all the workbooks that are read at once.
const MAX_BYTES: u64 = 800 << 20;
/// Lines of paths that are seen at once.
const MAX_LINES: usize = 14;

/// A workbook, as the document says it.
struct Book {
    target: String,
    /// The file that it is, or why it is not read.
    file: Result<PathBuf, &'static str>,
    charts: usize,
}
struct Job {
    target: String,
    /// The one that was seen.
    file: PathBuf,
    /// What the document says from now on, if it is another workbook.
    new: Option<String>,
    charts: Vec<(ChartPlace, Chart)>,
}
type Again = (ChartPlace, Chart, Result<Chart, String>);
struct Done {
    target: String,
    name: String,
    new: Option<String>,
    charts: Result<Vec<Again>, String>,
}
/// What came of reading them.
pub(crate) struct ChartsRead(Vec<Done>);

/// The path as a link writes it: what was seen is what is read, however it is called.
fn escaped(f: &Path) -> Option<String> {
    Some(f.to_str()?.replace('%', "%25").replace('#', "%23"))
}
fn name_of(f: &Path) -> String {
    super::file_link_brief(f).0
}
/// The lines of a path, whole.
fn whole(f: &Path) -> Vec<Vec<Control>> {
    let (name, folder) = super::file_link_lines(f).unwrap_or_default();
    name.into_iter().map(|l| vec![Control::Label(l)]).chain(folder.into_iter().map(|l| vec![Control::Muted(l)])).collect()
}

fn read(v: Vec<Job>, stop: &AtomicBool) -> ChartsRead {
    let tr = |s: &str| crate::lang::tr(s).to_string();
    let mut left = MAX_BYTES;
    let mut one = |j: &Job| -> Result<Vec<Again>, String> {
        if stop.load(Relaxed) {
            return Err(String::new());
        }
        let t = escaped(&j.file).ok_or_else(|| tr(file_link::Refusal::Name.message()))?;
        // It could have been changed for a link to another one since it was seen.
        if file_link::check(&t, None).map_err(|e| tr(e.message()))? != j.file {
            return Err(tr(file_link::Refusal::Name.message()));
        }
        left = left.checked_sub(std::fs::metadata(&j.file).map_or(0, |m| m.len())).ok_or_else(|| tr("El archivo es demasiado grande"))?;
        let l = load(&t, None)?;
        let name = j.new.as_deref().map(link::book_name);
        let again = |(at, was): &(ChartPlace, Chart)| {
            let new = l.linked_chart(was).map_err(|e| match e {
                Unlinked::Sheet(h) => trf!("«{}» ya no tiene la hoja «{}»", name_of(&j.file), h.chars().take(40).collect::<String>()),
                Unlinked::Nothing => tr("El gráfico no dice de qué celdas son sus datos"),
                Unlinked::TooMuch => tr("El gráfico pide demasiadas celdas"),
            });
            let new = new.map(|mut g| {
                if let Some(n) = &name {
                    link::name_book(&mut g, n, l.sheets.first().map_or("", |h| &h.name));
                }
                g
            });
            (*at, was.clone(), new)
        };
        Ok(j.charts.iter().map(again).collect())
    };
    let done = |j: Job| {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(&j))).unwrap_or_else(|_| Err(tr("no se ha podido leer")));
        Done { name: name_of(&j.file), target: j.target, new: j.new, charts: r }
    };
    ChartsRead(v.into_iter().map(done).collect())
}

struct Links {
    tab: u64,
    base: Option<PathBuf>,
    list: Vec<Book>,
    selected: usize,
    /// Those of «Update all»: the ones that are seen now, those of the next questions and the ones already accepted.
    asked: Vec<usize>,
    more: Vec<usize>,
    accepted: Vec<usize>,
    working: bool,
}
impl Links {
    fn reread(&mut self, v: Vec<(ChartPlace, String)>) {
        let mut list: Vec<Book> = vec![];
        for (_, target) in v {
            match list.iter_mut().find(|b| b.target == target) {
                Some(b) => b.charts += 1,
                None => {
                    let file = super::file_to_ask(&target, self.base.as_deref()).map_err(|e| e.message());
                    list.push(Book { target, file, charts: 1 });
                }
            }
        }
        self.list = list;
        self.selected = self.selected.min(self.list.len().saturating_sub(1));
    }
    /// Takes as many as can be seen whole at once.
    fn next(&mut self) {
        let mut left = MAX_LINES;
        let lines = |k: &usize| self.list.get(*k).and_then(|b| b.file.as_ref().ok()).map_or(0, |f| whole(f).len());
        let n = self.more.iter().take_while(|k| left.checked_sub(lines(k)).inspect(|l| left = *l).is_some()).count();
        self.asked = self.more.drain(..n.max(1).min(self.more.len())).collect();
    }
    fn start(&mut self, app: &mut App, v: Vec<(usize, Option<PathBuf>)>) -> Result<(), String> {
        let books = v.into_iter().filter_map(|(k, new)| Some((self.list.get(k)?, new)));
        let mut jobs = vec![];
        for (b, new) in books {
            let (file, new) = match new {
                Some(f) => {
                    let t = ::spreadsheet::books::target_of(&f).filter(|t| link::is_target(t)).ok_or("No se puede vincular a ese archivo: tiene que estar en este equipo")?;
                    (super::file_to_ask(&t, None).map_err(|e| e.message().to_string())?, Some(t))
                }
                None => match &b.file {
                    Ok(f) => (f.clone(), None),
                    Err(_) => continue,
                },
            };
            jobs.push(Job { target: b.target.clone(), file, new, charts: vec![] });
        }
        if jobs.is_empty() {
            return Err("Ninguno de esos libros se puede leer: se queda lo que hay".into());
        }
        app.read_chart_books(self.tab, jobs)?;
        self.working = true;
        Ok(())
    }
}
impl Content for Links {
    fn title(&self) -> String {
        "Gráficos vinculados a otros libros".into()
    }
    fn width(&self) -> f32 {
        660.
    }
    fn button(&self) -> Option<&'static str> {
        (!self.asked.is_empty() && !self.working).then_some("Actualizar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        const WARNING: &str = "Los otros libros solo se leen al actualizar. Hazlo si te fías de este documento.";
        let mut v = vec![];
        if self.working {
            v.push(vec![Control::Muted("Leyendo los otros libros…".into())]);
            return v;
        }
        if !self.asked.is_empty() {
            v.push(vec![Control::Muted("Se van a leer estos archivos de tu equipo:".into())]);
            v.extend(self.asked.iter().filter_map(|k| self.list.get(*k)?.file.as_ref().ok()).flat_map(|f| whole(f)));
            if !self.more.is_empty() {
                v.push(vec![Control::Muted(trf!("Después se preguntará por {} más.", self.more.len()))]);
            }
            v.push(vec![Control::Muted(WARNING.into())]);
            return v;
        }
        let Some(b) = self.list.get(self.selected) else {
            return vec![vec![Control::Muted("Este documento no tiene gráficos vinculados.".into())]];
        };
        let options = self.list.iter().map(|b| {
            let name = match &b.file {
                Ok(f) => name_of(f),
                Err(_) => name_of(Path::new(&link::book_name(&b.target.replace('\\', "/")))),
            };
            format!("{name}   ·   {}", if b.charts == 1 { crate::lang::tr("1 gráfico").to_string() } else { trf!("{} gráficos", b.charts) })
        });
        v.push(vec![Control::List { id: LIST, width: 620., rows: 5, options: options.collect(), selected: self.selected }]);
        match &b.file {
            Ok(f) => v.extend(whole(f)),
            Err(e) => {
                let clean = |c: char| if file_link::is_hidden_mark(c) { '?' } else { c };
                v.push(vec![Control::Muted(b.target.chars().take(80).map(clean).collect())]);
                v.push(vec![Control::Muted((*e).into())]);
                v.push(vec![Control::Muted("Se queda lo que hay.".into())]);
            }
        }
        v.push(vec![Control::Muted(WARNING.into())]);
        let button = |id, s: &str| Control::Button { id, text: s.into() };
        let mut row = vec![];
        if b.file.is_ok() {
            row.push(button(UPDATE, "Actualizar"));
        }
        if self.list.iter().filter(|b| b.file.is_ok()).count() > 1 {
            row.push(button(ALL, "Actualizar todos"));
        }
        row.extend([button(SOURCE, "Cambiar el origen…"), button(BREAK, "Romper el vínculo")]);
        v.push(row);
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        d.note = None;
        let k = self.selected;
        match a {
            Act::Choose(LIST, i) => self.selected = (i as usize).min(self.list.len().saturating_sub(1)),
            Act::Button(UPDATE | ALL | SOURCE | BREAK) if self.working || k >= self.list.len() => {}
            Act::Button(UPDATE) => d.note = self.start(app, vec![(k, None)]).err(),
            Act::Button(ALL) => {
                self.more = (0..self.list.len()).filter(|k| self.list[*k].file.is_ok()).collect();
                self.accepted = vec![];
                self.next();
            }
            Act::Button(SOURCE) => app.ask_dialog_file(),
            Act::Button(BREAK) => {
                let all = app.linked_charts().unwrap_or_default();
                let of: Vec<_> = all.into_iter().filter(|c| c.1 == self.list[k].target).map(|c| c.0).collect();
                d.note = Some(match app.break_charts(&of) {
                    Ok(1) => crate::lang::tr("1 gráfico con sus datos dentro").to_string(),
                    Ok(n) => trf!("{} gráficos con sus datos dentro", n),
                    Err(e) => e,
                });
                self.reread(app.linked_charts().unwrap_or_default());
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        if self.button().is_none() {
            return Ok(());
        }
        self.accepted.append(&mut self.asked);
        if !self.more.is_empty() {
            self.next();
            return Err(String::new());
        }
        let v = std::mem::take(&mut self.accepted).into_iter().map(|k| (k, None)).collect();
        self.start(app, v)?;
        Err(String::new())
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        if self.working {
            app.stop_reading();
        }
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let x = match x.downcast::<PathBuf>() {
            Ok(p) => {
                if !self.working && self.selected < self.list.len() {
                    d.note = self.start(app, vec![(self.selected, Some(*p))]).err();
                }
                return;
            }
            Err(x) => x,
        };
        let Ok(r) = x.downcast::<ChartsRead>() else { return };
        self.working = false;
        d.note = Some(app.put_chart_books(r.0));
        self.reread(app.linked_charts().unwrap_or_default());
    }
}

impl App {
    pub(super) fn chart_links(&mut self, o: LinkOp) {
        let Some(all) = self.linked_charts() else { return };
        let here = self.chart_place();
        match o {
            LinkOp::List => {
                let Some(t) = self.tabs.get(self.current) else { return };
                let mut l = Links { tab: t.id, base: super::file_links::folder(&t.path), list: vec![], selected: 0, asked: vec![], more: vec![], accepted: vec![], working: false };
                let own = all.iter().find(|c| Some(c.0) == here).map(|c| c.1.clone());
                l.reread(all);
                l.selected = l.list.iter().position(|b| Some(&b.target) == own.as_ref()).unwrap_or(0);
                self.open_dialog(Box::new(l), vec![], if own.is_some() { LIST } else { CANCEL });
            }
            LinkOp::Break => match here.filter(|h| all.iter().any(|c| c.0 == *h)) {
                Some(h) => {
                    let said = self.break_charts(&[h]);
                    self.notify(said.map_or_else(|e| e, |_| crate::lang::tr("El gráfico tiene ahora sus datos dentro").into()));
                }
                None => self.notify("Elige antes un gráfico vinculado a otro libro"),
            },
        }
    }
    /// The charts of the document at hand that are linked, and what it says of their workbooks. Nothing is read of them.
    fn linked_charts(&mut self) -> Option<Vec<(ChartPlace, String)>> {
        let ready = match self.view()? {
            View::Word(_) => self.load_word(),
            View::Slides(_) => self.load_slides(),
            _ => return None,
        };
        if let Err(e) = ready {
            self.notify(e);
            return None;
        }
        Some(match &mut self.tabs.get_mut(self.current)?.view {
            View::Word(v) => v.with_editor_mut(|e| e.linked_charts())?.into_iter().map(|(id, t)| (ChartPlace::Word(Some(id)), t)).collect(),
            View::Slides(v) => v.editor.as_mut()?.linked_charts().into_iter().map(|(i, id, t)| (ChartPlace::Slide(i, Some(id)), t)).collect(),
            _ => return None,
        })
    }
    /// What the chosen chart is linked to.
    pub(in crate::ui) fn chart_link(&mut self, place: ChartPlace) -> Option<String> {
        match (place, &mut self.tabs.get_mut(self.current)?.view) {
            (ChartPlace::Word(Some(id)), View::Word(v)) => v.with_editor_mut(|e| e.chart_link(id))?,
            (ChartPlace::Slide(i, Some(id)), View::Slides(v)) => v.editor.as_mut()?.chart_link(i, id),
            _ => None,
        }
    }
    /// What the menu of a chosen chart says if it is linked.
    pub(in crate::ui) fn chart_link_choices(&mut self) -> Vec<bar::Choice> {
        let linked = self.chart_place().is_some_and(|p| self.chart_link(p).is_some());
        if !linked {
            return vec![];
        }
        vec![op("Actualizar el vínculo…", "", Action::Shared(Cmd::ChartLinks(LinkOp::List))), op("Romper el vínculo", "", Action::Shared(Cmd::ChartLinks(LinkOp::Break)))]
    }
    fn read_chart_books(&mut self, tab: u64, mut jobs: Vec<Job>) -> Result<(), String> {
        match self.view() {
            Some(View::Word(_)) => self.prepare_word()?,
            _ => self.prepare_slides()?,
        }
        for (at, t) in self.linked_charts().unwrap_or_default() {
            if let (Some(j), Some(g)) = (jobs.iter_mut().find(|j| j.target == t), self.chart_of(at)) {
                j.charts.push((at, g));
            }
        }
        self.read_apart(tab, move |stop| Read::Charts(read(jobs, stop)))
    }
    /// Puts what has been read, as one step, and says how it went. What could not be stays as it was.
    fn put_chart_books(&mut self, v: Vec<Done>) -> String {
        let (mut good, mut failed, mut new) = (0, vec![], vec![]);
        for d in v {
            let fail = |e: &str| trf!("No se ha podido leer «{}»: {}", d.name, crate::lang::tr(e));
            let charts = match d.charts {
                Ok(c) => c,
                Err(e) => {
                    failed.push(fail(&e));
                    continue;
                }
            };
            for (at, was, r) in charts {
                match r {
                    // Undone or changed meanwhile.
                    Ok(_) if self.chart_link(at).as_ref() != Some(&d.target) || self.chart_of(at).as_ref() != Some(&was) => failed.push(crate::lang::tr("El vínculo ha cambiado mientras se leía").into()),
                    Ok(g) => {
                        good += 1;
                        if g != was || d.new.is_some() {
                            new.push((at, g, d.new.clone().map_or(Data::Same, Data::Link)));
                        }
                    }
                    Err(e) => failed.push(e),
                }
            }
        }
        if !new.is_empty() && !self.set_charts(new) {
            return self.tabs.get(self.current).and_then(|t| t.note.clone()).unwrap_or_else(|| crate::lang::tr("No se ha podido hacer").into());
        }
        let said = match (good, failed.first()) {
            (_, Some(e)) if failed.len() == 1 => e.clone(),
            (_, Some(e)) => format!("{} ({})", e, trf!("y {} más", failed.len() - 1)),
            (1, None) => crate::lang::tr("1 gráfico actualizado").to_string(),
            (n, None) => trf!("{} gráficos actualizados", n),
        };
        if failed.is_empty() { said } else { format!("{said}. {}", crate::lang::tr("Se queda lo que hay.")) }
    }
    /// Leaves inside the document the data that those charts show.
    fn break_charts(&mut self, v: &[ChartPlace]) -> Result<usize, String> {
        let mut new = vec![];
        for at in v {
            let mut g = self.chart_of(*at).ok_or("no se encuentra el gráfico")?;
            let t = data::table(&g);
            let b = data::book(&t.rows).map_err(|e| e.to_string())?;
            data::apply(&mut g, &t, data::SHEET);
            // It stays as it reads.
            g.title_ref = None;
            new.push((*at, g, Data::Book(b)));
        }
        let n = new.len();
        if self.set_charts(new) { Ok(n) } else { Err(self.tabs.get(self.current).and_then(|t| t.note.clone()).unwrap_or_default()) }
    }
    fn set_charts(&mut self, v: Vec<(ChartPlace, Chart, Data)>) -> bool {
        if matches!(self.view(), Some(View::Word(_))) {
            let v = v.into_iter().filter_map(|(at, g, d)| if let ChartPlace::Word(Some(id)) = at { Some((id, g, d)) } else { None }).collect();
            return self.in_word(|w, f| w.edit(f, |e, s| e.set_charts(s, v))).is_some();
        }
        let v = v.into_iter().filter_map(|(at, g, d)| if let ChartPlace::Slide(i, Some(id)) = at { Some((i, id, g, d)) } else { None }).collect();
        self.with_slides(|w, f| w.editor.as_mut().ok_or("sin editor")?.set_charts(v, f)).is_some()
    }
}

#[cfg(test)]
#[path = "chart_links_tests.rs"]
mod tests;
