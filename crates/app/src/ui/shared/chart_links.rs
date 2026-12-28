//! Charts of a document that are linked to a workbook: the list of those workbooks, bringing what they say now, giving
//! them another one and leaving the data inside. A workbook is only read from here, by asking for it, once the whole path
//! of the file that is going to be read has been seen: never by opening the document, saving it or pasting.
use super::*;
use crate::file_link;
use crate::ui::dialog::books::load;
use crate::ui::dialog::brought::Read;
use crate::ui::dialog::{Act, ChartPlace, Content, Control, Dialog, CANCEL};
use ::spreadsheet::chart_link::{Unlinked, MOST_IN_ALL};
use ooxml::chart::parts::{Data, Linked, MOST_READ};
use ooxml::chart::{data, link, Chart};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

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
/// Workbooks in the list: where each one leads is looked at on the disk.
const MAX_BOOKS: usize = 200;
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
    charts: Vec<(ChartPlace, String, Chart)>,
}
/// The chart, its part when it was read, and what it shows now if it is another thing.
type Again = (ChartPlace, String, Result<Option<Chart>, String>);
struct Done {
    target: String,
    name: String,
    new: Option<String>,
    charts: Result<Vec<Again>, String>,
}
/// What came of reading them, and how many charts were not even looked at.
pub(crate) struct ChartsRead(Vec<Done>, usize);
/// What can be read at once, of all the workbooks.
#[derive(Clone, Copy)]
struct Limits {
    bytes: u64,
    /// As `linked_chart` counts them.
    cells: u64,
}
const LIMITS: Limits = Limits { bytes: MAX_BYTES, cells: MOST_IN_ALL };
/// Of those that stay as they were because of that.
const FULL: &str = "Son demasiados datos para actualizarlos de una vez";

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

fn read(v: Vec<Job>, lost: usize, mut left: Limits, stop: &dyn Fn() -> bool) -> ChartsRead {
    let tr = |s: &str| crate::lang::tr(s).to_string();
    let mut one = |j: &mut Job| -> Result<Vec<Again>, String> {
        if stop() {
            return Err(String::new());
        }
        let t = escaped(&j.file).ok_or_else(|| tr(file_link::Refusal::Name.message()))?;
        // It could have been changed for a link to another one since it was seen.
        if file_link::check(&t, None).map_err(|e| tr(e.message()))? != j.file {
            return Err(tr(file_link::Refusal::Name.message()));
        }
        left.bytes = left.bytes.checked_sub(std::fs::metadata(&j.file).map_or(0, |m| m.len())).ok_or_else(|| tr(FULL))?;
        let l = load(&t, None)?;
        let name = j.new.as_deref().map(link::book_name);
        let mut again = Vec::with_capacity(j.charts.len());
        for (at, part, was) in std::mem::take(&mut j.charts) {
            if stop() {
                return Err(String::new());
            }
            let new = l.linked_chart(&was, &mut left.cells).map_err(|e| match e {
                Unlinked::Sheet(h) => trf!("«{}» ya no tiene la hoja «{}»", name_of(&j.file), h.chars().take(40).collect::<String>()),
                Unlinked::Nothing => tr("El gráfico no dice de qué celdas son sus datos"),
                Unlinked::TooMuch => tr("El gráfico pide demasiadas celdas"),
                Unlinked::Full => tr(FULL),
            });
            let new = new.map(|mut g| {
                if let Some(n) = &name {
                    link::name_book(&mut g, n, l.sheets.first().map_or("", |h| &h.name));
                }
                // As it was, it does not have to be kept.
                (name.is_some() || g != was).then_some(g)
            });
            again.push((at, part, new));
        }
        Ok(again)
    };
    let done = |mut j: Job| {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(&mut j))).unwrap_or_else(|_| Err(tr("no se ha podido leer")));
        Done { name: name_of(&j.file), target: j.target, new: j.new, charts: r }
    };
    ChartsRead(v.into_iter().map(done).collect(), lost)
}

struct Links {
    tab: u64,
    base: Option<PathBuf>,
    list: Vec<Book>,
    /// Workbooks that are not in it.
    rest: usize,
    selected: usize,
    /// Those of «Update all»: the ones that are seen now, those of the next questions and the ones already accepted.
    asked: Vec<usize>,
    more: Vec<usize>,
    accepted: Vec<usize>,
    working: bool,
}
impl Links {
    /// `own` goes in the list whatever others there are.
    fn reread(&mut self, v: Vec<(ChartPlace, Linked)>, own: Option<String>) {
        let mut list: Vec<Book> = vec![];
        let mut at: HashMap<String, Option<usize>> = HashMap::new();
        let mut room = MAX_BOOKS;
        if let Some(own) = &own {
            room -= 1;
            at.insert(own.clone(), None);
        }
        for (_, l) in v {
            let its = own.as_ref() == Some(&l.target);
            match at.get(&l.target) {
                Some(Some(k)) => list[*k].charts += 1,
                None if room == 0 => {
                    at.insert(l.target, None);
                }
                // One that did not fit.
                Some(None) if !its => {}
                _ => {
                    room -= !its as usize;
                    at.insert(l.target.clone(), Some(list.len()));
                    let file = super::file_to_ask(&l.target, self.base.as_deref()).map_err(|e| e.message());
                    list.push(Book { target: l.target, file, charts: 1 });
                }
            }
        }
        self.rest = at.len() - list.len();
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
        if self.rest > 0 {
            v.push(vec![Control::Muted(trf!("Libros que no caben en la lista: {}. Para verlos, elige antes uno de sus gráficos.", self.rest))]);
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
                let of: Vec<_> = all.into_iter().filter(|c| c.1.target == self.list[k].target).map(|c| c.0).collect();
                match app.break_charts(&of) {
                    Ok((n, left)) => {
                        let done = if n == 1 { crate::lang::tr("1 gráfico con sus datos dentro").to_string() } else { trf!("{} gráficos con sus datos dentro", n) };
                        d.tell(if left == 0 { done } else { format!("{done}. {}", trf!("Siguen vinculados: {}. Sus datos no caben de una vez", left)) }, left == 0);
                    }
                    Err(e) => d.note = Some(e),
                }
                self.reread(app.linked_charts().unwrap_or_default(), None);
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
        let (said, good) = app.put_chart_books(*r);
        d.tell(said, good);
        self.reread(app.linked_charts().unwrap_or_default(), None);
    }
}

impl App {
    pub(super) fn chart_links(&mut self, o: LinkOp) {
        let Some(all) = self.linked_charts() else { return };
        let here = self.chart_place();
        match o {
            LinkOp::List => {
                let Some(t) = self.tabs.get(self.current) else { return };
                let mut l = Links { tab: t.id, base: super::file_links::folder(&t.path), list: vec![], rest: 0, selected: 0, asked: vec![], more: vec![], accepted: vec![], working: false };
                let own = all.iter().find(|c| Some(c.0) == here).map(|c| c.1.target.clone());
                l.reread(all, own.clone());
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
    fn linked_charts(&mut self) -> Option<Vec<(ChartPlace, Linked)>> {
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
        let by: HashMap<String, usize> = jobs.iter().enumerate().map(|(k, j)| (j.target.clone(), k)).collect();
        let mut all = self.linked_charts().unwrap_or_default();
        all.retain(|c| by.contains_key(&c.1.target));
        let mut lost = 0;
        let charts = self.charts_of(&all, &mut MOST_READ.clone());
        for ((at, l), g) in all.into_iter().zip(charts) {
            match g {
                Some(g) => jobs[by[&l.target]].charts.push((at, l.part, g)),
                None => lost += 1,
            }
        }
        self.read_apart(tab, move |stop| Read::Charts(read(jobs, lost, LIMITS, &|| stop.load(Relaxed))))
    }
    /// What they show; nothing for those that do not fit in what is `left`, in bytes.
    fn charts_of(&mut self, v: &[(ChartPlace, Linked)], left: &mut usize) -> Vec<Option<Chart>> {
        let f = &mut self.fonts;
        let charts = match self.tabs.get_mut(self.current).map(|t| &mut t.view) {
            Some(View::Word(w)) => {
                let v: Vec<_> = v.iter().filter_map(|(at, l)| if let ChartPlace::Word(Some(id)) = at { Some((*id, l.clone())) } else { None }).collect();
                w.with_editor_mut(|e| e.charts_of(&v, left))
            }
            Some(View::Slides(w)) => {
                let v: Vec<_> = v.iter().filter_map(|(at, l)| if let ChartPlace::Slide(i, Some(id)) = at { Some((*i, *id, l.clone())) } else { None }).collect();
                w.editor.as_mut().map(|e| e.charts_of(&v, left, f))
            }
            _ => None,
        };
        charts.unwrap_or_default()
    }
    /// Puts what has been read, as one step, and says how it went. What could not be stays as it was.
    fn put_chart_books(&mut self, ChartsRead(v, lost): ChartsRead) -> (String, bool) {
        let (mut good, mut failed, mut new) = (0, vec![], vec![]);
        failed.resize_with(lost, || crate::lang::tr(FULL).to_string());
        let now: HashMap<ChartPlace, Linked> = self.linked_charts().unwrap_or_default().into_iter().collect();
        for d in v {
            let fail = |e: &str| trf!("No se ha podido leer «{}»: {}", d.name, crate::lang::tr(e));
            let charts = match d.charts {
                Ok(c) => c,
                Err(e) => {
                    failed.push(fail(&e));
                    continue;
                }
            };
            for (at, part, r) in charts {
                match r {
                    // Undone or changed meanwhile: it is in another part.
                    Ok(_) if now.get(&at).is_none_or(|l| l.part != part || l.target != d.target) => failed.push(crate::lang::tr("El vínculo ha cambiado mientras se leía").into()),
                    Ok(g) => {
                        good += 1;
                        new.extend(g.map(|g| (at, g, d.new.clone().map_or(Data::Same, Data::Link))));
                    }
                    Err(e) => failed.push(e),
                }
            }
        }
        if !new.is_empty() && !self.set_charts(new) {
            return (self.tabs.get(self.current).and_then(|t| t.note.clone()).unwrap_or_else(|| crate::lang::tr("No se ha podido hacer").into()), false);
        }
        let done = match good {
            1 => crate::lang::tr("1 gráfico actualizado").to_string(),
            n => trf!("{} gráficos actualizados", n),
        };
        let Some(e) = failed.first() else { return (done, true) };
        let e = if failed.len() == 1 { e.clone() } else { format!("{e} ({})", trf!("y {} más", failed.len() - 1)) };
        let e = format!("{e}. {}", crate::lang::tr("Se queda lo que hay."));
        (if good == 0 { e } else { format!("{done}. {e}") }, false)
    }
    /// Leaves inside the document the data that those charts show. How many, and how many are left for another time.
    fn break_charts(&mut self, v: &[ChartPlace]) -> Result<(usize, usize), String> {
        self.break_some(v, MOST_IN_ALL)
    }
    fn break_some(&mut self, v: &[ChartPlace], mut room: u64) -> Result<(usize, usize), String> {
        let wanted: std::collections::HashSet<_> = v.iter().collect();
        let mut all = self.linked_charts().unwrap_or_default();
        all.retain(|c| wanted.contains(&c.0));
        let (mut new, mut left) = (vec![], 0);
        let charts = self.charts_of(&all, &mut MOST_READ.clone());
        for ((at, _), g) in all.into_iter().zip(charts) {
            // The table has as many rows for each series as the longest one: it is known before making it.
            let Some((mut g, rest)) = g.and_then(|g| room.checked_sub(data::size(&g)).map(|r| (g, r))) else {
                left += 1;
                continue;
            };
            room = rest;
            let t = data::table(&g);
            let b = data::book(&t.rows).map_err(|e| e.to_string())?;
            data::apply(&mut g, &t, data::SHEET);
            // It stays as it reads.
            g.title_ref = None;
            new.push((at, g, Data::Book(b)));
        }
        let n = new.len();
        match (n, left) {
            (0, 0) => Err(crate::lang::tr("no se encuentra el gráfico").into()),
            (0, _) => Err(crate::lang::tr("El gráfico pide demasiadas celdas").into()),
            _ if self.set_charts(new) => Ok((n, left)),
            _ => Err(self.tabs.get(self.current).and_then(|t| t.note.clone()).unwrap_or_default()),
        }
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
