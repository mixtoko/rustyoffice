//! Tracked changes of a sheet: recording them, seeing them, and a list on the right with who, when
//! and what, to go to each one and accept or reject one, those marked or all those shown.
use super::calc_tools::CalcAct;
use super::dialog::{Act, Content, Control, Dialog};
use super::writer::short_date;
use super::writer_layout::PANEL_WIDTH;
use super::*;
use ::spreadsheet::changes::{day, ends, Axis, Change, Decided, Span, State, Track, What};
use ::spreadsheet::{letters, Range, Workbook};
use ooxml::light_sort::LightSort as _;
use std::collections::{HashMap, HashSet};

/// Height of a change: who and when, and what below.
const HEIGHT: f32 = 44.;
const KINDS: [&str; 4] = ["Contenido", "Insertado", "Eliminado", "Movido"];
/// How many days back, and its name.
const DATES: [(i64, &str); 4] = [(-1, "Todas las fechas"), (0, "Hoy"), (6, "Los últimos 7 días"), (29, "Los últimos 30 días")];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum Op {
    /// The menu with all of these.
    Menu,
    Record,
    Show,
    List,
    /// The ones of the selected cells.
    Here(bool),
    Next(i8),
    /// What is said of the first of those of the selected cells.
    Note,
    All(bool),
    // Of the list: those that have a number, by the one of the change.
    Nothing,
    GoTo(u32),
    Mark(u32),
    One(u32, bool),
    /// Accepts or rejects those marked or, without any, all that are shown.
    Decide(bool),
    MarkAll,
    AuthorMenu,
    /// 0 is everybody.
    Author(u16),
    KindMenu,
    Kind(u8),
    DateMenu,
    Date(u8),
}
pub(super) const fn order(o: Op) -> Action {
    Action::Dialog(Act::Calc(CalcAct::Changes(o)))
}

#[derive(Default)]
pub(super) struct Panel {
    from: usize,
    tab: u64,
    /// Which changes the list was made from: another number says that it has to be made again, and
    /// a longer one, that there are more at the end.
    seen: (u64, usize),
    pending: usize,
    /// Which ones pass the filters, by their number.
    shown: Vec<u32>,
    marked: HashSet<u32>,
    author: Option<String>,
    kind: Option<u8>,
    date: usize,
    /// The one gone to last.
    here: Option<u32>,
    texts: HashMap<u32, String>,
}

fn kind_of(c: &Change) -> u8 {
    match c.what {
        What::Cell { .. } | What::Rejection => 0,
        What::Insert { .. } => 1,
        What::Delete(_) => 2,
        What::Move(_) => 3,
    }
}
fn author_name(a: &str) -> String {
    if a.is_empty() { crate::lang::tr("Sin autor").to_string() } else { a.to_string() }
}
/// Who and when.
fn signed(t: &Track, c: &Change) -> String {
    let (who, date) = (author_name(t.author(c)), short_date(&c.date));
    match (date.is_empty(), c.date.get(11..16)) {
        (true, _) => who,
        (_, Some(h)) => format!("{who} · {date} {h}"),
        _ => format!("{who} · {date}"),
    }
}
/// Rows or columns as the headers say them.
fn lines(axis: Axis, v: &[Span]) -> Option<String> {
    let (a, b) = ends(v)?;
    let name = |n: u32| if axis == Axis::Rows { format!("{}", n as u64 + 1) } else { letters(n) };
    let s = if a == b { name(a) } else { format!("{}-{}", name(a), name(b)) };
    Some(match (axis == Axis::Rows, a == b) {
        (true, true) => trf!("fila {}", s),
        (true, false) => trf!("filas {}", s),
        (false, true) => trf!("columna {}", s),
        (false, false) => trf!("columnas {}", s),
    })
}
fn on_sheet(l: &Workbook, i: usize, s: &str) -> String {
    if l.sheets.len() < 2 { s.to_string() } else { l.sheets.get(i).map_or(s.to_string(), |h| format!("{}!{s}", h.name)) }
}
fn in_sheet(l: &Workbook, i: usize, s: String) -> String {
    l.sheets.get(i).filter(|_| l.sheets.len() > 1).map_or_else(|| s.clone(), |h| format!("{}: {s}", h.name))
}
fn line(s: String) -> String {
    let s = if s.contains(['\n', '\r', '\t']) { s.replace(['\n', '\r', '\t'], " ") } else { s };
    if s.is_empty() { crate::lang::tr("(vacía)").to_string() } else { s }
}
/// What a change did, in a line.
fn what_said(l: &Workbook, t: &Track, k: usize) -> String {
    let Some(c) = t.list().get(k) else { return String::new() };
    let lost = || crate::lang::tr("en algo que ya no está").to_string();
    match &c.what {
        What::Cell { at, was, .. } => {
            let place = at.now().map_or_else(lost, |(i, f, c)| on_sheet(l, i, &Range::single(f, c).a1()));
            let now = t.left(l, k).map(|w| w.said(l)).unwrap_or_default();
            format!("{place}: {} → {}", line(was.said(l)), line(now))
        }
        What::Insert { axis: Axis::Sheets, spans, .. } => ends(spans).and_then(|(a, _)| l.sheets.get(a as usize)).map_or_else(lost, |h| trf!("hoja {}", h.name)),
        What::Insert { axis, sheet, spans } => lines(*axis, spans).filter(|_| sheet.gone == 0).map_or_else(lost, |s| in_sheet(l, sheet.n as usize, s)),
        What::Delete(d) if d.axis == Axis::Sheets => trf!("hoja {}", d.name.as_deref().unwrap_or("?")),
        What::Delete(d) => {
            let rows = d.axis == Axis::Rows;
            let n = match (rows, d.n) {
                (true, 1) => crate::lang::tr("1 fila").to_string(),
                (true, n) => trf!("{} filas", n),
                (false, 1) => crate::lang::tr("1 columna").to_string(),
                (false, n) => trf!("{} columnas", n),
            };
            match c.what.shown() {
                Some((i, r)) if rows => in_sheet(l, i, trf!("{} antes de {}", n, r.f0 as u64 + 1)),
                Some((i, r)) => in_sheet(l, i, trf!("{} antes de {}", n, letters(r.c0))),
                None => format!("{n}, {}", lost()),
            }
        }
        What::Move(m) => {
            // The sheet, once if it is the same.
            let same = m.from.now().zip(m.to.now()).filter(|(a, b)| a.0 == b.0).map(|x| x.0.0);
            let at = |r: Option<(usize, Range)>| r.map_or_else(lost, |(i, r)| if same.is_some() { r.a1() } else { on_sheet(l, i, &r.a1()) });
            let whole = |s: String| same.map_or_else(|| s.clone(), |i| in_sheet(l, i, s.clone()));
            match (c.what.shown(), m.to.now()) {
                (Some(_), _) => whole(format!("{} → {}", at(m.from.now()), at(m.to.now()))),
                (None, Some(_)) => trf!("{} (ya no se puede rechazar)", whole(format!("{} → {}", at(m.from.now()), at(m.to.now())))),
                (None, None) => lost(),
            }
        }
        What::Rejection => String::new(),
    }
}
/// A change as it is said next to its cell: who, when and what there was.
pub(crate) fn change_said(l: &Workbook, t: &Track, k: usize) -> Option<String> {
    let c = t.list().get(k)?;
    let what = match &c.what {
        What::Cell { was, .. } => trf!("Antes: {}", line(was.said(l))),
        _ => format!("{}: {}", crate::lang::tr(KINDS[kind_of(c) as usize]), what_said(l, t, k)),
    };
    let note = c.note.as_ref().map_or(String::new(), |n| format!("\n«{n}»"));
    Some(format!("{}\n{what}{note}", signed(t, c)))
}

impl Panel {
    fn passes(&self, t: &Track, c: &Change, since: Option<&str>) -> bool {
        c.state == State::Pending && !matches!(c.what, What::Rejection) && self.author.as_ref().is_none_or(|a| a == t.author(c)) && self.kind.is_none_or(|k| k == kind_of(c)) && since.is_none_or(|d| c.date.get(..10).is_some_and(|x| x >= d))
    }
    fn filter(&mut self, t: Option<&Track>, from: usize) {
        if from == 0 {
            self.shown.clear();
        }
        let Some(t) = t else { return };
        let since = Some(DATES[self.date].0).filter(|d| *d >= 0).map(day);
        let new = t.list()[from.min(t.list().len())..].iter().filter(|c| self.passes(t, c, since.as_deref())).map(|c| c.id);
        let new: Vec<u32> = new.collect();
        self.shown.extend(new);
    }
    fn refresh(&mut self, t: Option<&Track>) {
        let now = t.map_or((0, 0), |t| (t.generation(), t.list().len()));
        if now == self.seen {
            return;
        }
        let from = if now.0 == self.seen.0 && now.1 >= self.seen.1 { self.seen.1 } else { 0 };
        self.texts.clear();
        self.seen = now;
        let list = t.map_or(&[][..], |t| &t.list()[from..]);
        let more = list.iter().filter(|c| c.state == State::Pending && !matches!(c.what, What::Rejection)).count();
        self.pending = if from == 0 { more } else { self.pending + more };
        if from == 0 {
            self.marked.retain(|id| t.is_some_and(|t| t.get(*id).is_some()));
            // Nobody would know why the list is empty.
            if self.author.as_ref().is_some_and(|a| !t.is_some_and(|t| t.list().iter().any(|c| t.author(c) == a))) {
                self.author = None;
            }
        }
        self.filter(t, from);
    }
    fn authors(t: &Track) -> Vec<String> {
        let mut v: Vec<String> = t.list().iter().map(|c| t.author(c)).collect::<HashSet<_>>().into_iter().map(String::from).collect();
        v.light_sort();
        v
    }
    /// Marked and seen: what a filter hides is never decided on.
    fn chosen(&self) -> Vec<u32> {
        let v: Vec<u32> = self.shown.iter().copied().filter(|id| self.marked.contains(id)).collect();
        if v.is_empty() { self.shown.clone() } else { v }
    }
}

/// What is said of a change.
struct Note {
    id: u32,
    signed: String,
}
impl Content for Note {
    fn title(&self) -> String {
        crate::lang::tr("Comentario del cambio").into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Muted(self.signed.clone())], vec![Control::Lines { id: 1, width: 400., rows: 5 }], vec![Control::Muted("Intro empieza otra línea y Ctrl+Intro acepta. Sin texto, se borra.".into())]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (id, s) = (self.id, d.text(1).to_string());
        app.edit(|e, v| e.note_change(&mut v.workbook, id, &s)).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

impl App {
    fn track(&self) -> Option<Arc<Track>> {
        match self.view() {
            Some(View::Sheet(v)) => v.workbook.changes.clone(),
            _ => None,
        }
    }
    fn has_changes_panel(&self) -> bool {
        self.calc.changes.is_some() && !self.writer_layout.checks() && matches!(self.view(), Some(View::Sheet(_)))
    }
    /// Before laying out the window: the list takes its room from the sheet.
    pub(super) fn reserve_changes(&mut self) {
        if self.has_changes_panel() && self.content[2] > PANEL_WIDTH + 200. {
            self.content[2] -= PANEL_WIDTH;
        }
    }
    fn changes_menu(&mut self) -> Vec<bar::Choice> {
        let t = self.track();
        let (on, any) = (t.as_ref().is_some_and(|t| t.recording()), t.as_ref().is_some_and(|t| !t.list().is_empty()));
        let list = self.has_changes_panel();
        let Some(v) = self.sheet_view() else { return vec![] };
        let here = any && !Self::chosen_changes(v).is_empty();
        let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
        vec![
            op(mark(on, "Registrar cambios"), "Ctrl+Mayús+C", order(Op::Record)),
            op(mark(!v.changes.hidden, "Ver los cambios"), "", order(Op::Show)),
            op(mark(list, "Lista de cambios"), "", order(Op::List)),
            rule(),
            op("Aceptar este cambio", "", order(Op::Here(true))).only_if(here),
            op("Rechazar este cambio", "", order(Op::Here(false))).only_if(here),
            op("Comentario del cambio…", "", order(Op::Note)).only_if(here),
            op("Siguiente cambio", "", order(Op::Next(1))).only_if(any),
            op("Cambio anterior", "", order(Op::Next(-1))).only_if(any),
            rule(),
            op("Aceptar todos", "", order(Op::All(true))).only_if(any),
            op("Rechazar todos", "", order(Op::All(false))).only_if(any),
        ]
    }
    /// The changes of the selected cells, by their number.
    fn chosen_changes(v: &mut SheetView) -> Vec<u32> {
        let (Some((r, (f, c))), Some(t)) = (v.selection(), v.workbook.changes.clone()) else { return vec![] };
        let i = v.idx as u32;
        let Some(m) = v.change_marks() else { return vec![] };
        let lines = |s: Range| r.f0 >= s.f0 && r.f1 <= s.f1 && r.c0 >= s.c0 && r.c1 <= s.c1;
        let mut v: Vec<u32> = m.others.iter().filter(|m| m.0 == i && lines(m.1)).map(|m| m.2).collect();
        if r.is_single() {
            v.extend(m.cells.get(&(i, f, c)));
        } else {
            v.extend(m.cells.iter().filter(|(p, _)| p.0 == i && r.contains(p.1, p.2)).map(|x| x.1));
        }
        v.into_iter().filter_map(|k| t.list().get(k as usize)).map(|c| c.id).collect()
    }
    fn decide(&mut self, ids: &[u32], accept: bool) {
        if ids.is_empty() || !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let back = !accept && self.track().is_some_and(|t| ids.iter().any(|id| t.get(*id).is_some_and(|c| matches!(c.what, What::Delete(_)))));
        let Some(Decided { left, why, .. }) = self.edit(|e, v| e.decide(&mut v.workbook, ids, accept)) else { return };
        if left > 0 {
            self.notify(trf!("{} cambios siguen sin rechazar: {}", left, crate::lang::message(&why.unwrap_or_default())));
        } else if back {
            self.notify("Vuelven las celdas eliminadas, con sus formatos y fórmulas; los objetos, comentarios, validaciones y formatos condicionales que tuvieran no están en el registro");
        }
    }
    fn open_change_note(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        // The one gone to in the list, if it is one of those there.
        let ids = self.sheet_view().map(Self::chosen_changes).unwrap_or_default();
        let here = self.calc.change_here.filter(|id| ids.contains(id)).or(ids.first().copied());
        let Some((id, t)) = here.zip(self.track()) else { return self.notify("Aquí no hay ningún cambio registrado") };
        let Some(c) = t.get(id) else { return };
        let before = c.note.as_deref().unwrap_or_default().to_string();
        self.open_dialog(Box::new(Note { id, signed: signed(&t, c) }), vec![], 1);
        if let Some(d) = &mut self.dialog {
            d.set(1, &before);
        }
    }
    fn go_to_change(&mut self, id: u32) {
        if !self.confirm_cell(0, 0) {
            return;
        }
        let at = self.track().and_then(|t| t.get(id).cloned()).and_then(|c| match &c.what {
            What::Move(m) => m.to.now(),
            w => w.shown(),
        });
        let Some((i, r)) = at else { return self.notify("Ese cambio está en algo que ya no está") };
        if let Some(v) = self.sheet_view() {
            if v.idx != i {
                v.go_to_sheet(i);
            }
            v.go_to_cell(r.f0, r.c0);
            v.choose(r);
        }
        self.mark();
    }
    /// The change after the active cell, or before it, in the order they were made.
    fn next_change(&mut self, d: i8) {
        let Some(t) = self.track() else { return self.notify("No hay cambios registrados") };
        let here = self.sheet_view().map(Self::chosen_changes).unwrap_or_default();
        let last = self.calc.change_here.filter(|id| here.contains(id)).or(here.into_iter().max());
        let list = t.list();
        let seen = |c: &&Arc<Change>| c.state == State::Pending && c.what.shown().is_some();
        let k = last.map(|id| list.partition_point(|c| c.id < id));
        let found = match (d > 0, k) {
            (true, Some(k)) => list[(k + 1).min(list.len())..].iter().find(seen).or(list.iter().find(seen)),
            (true, None) => list.iter().find(seen),
            (false, k) => list[..k.unwrap_or(list.len())].iter().rfind(seen).or(list.iter().rfind(seen)),
        };
        let Some(id) = found.map(|c| c.id) else { return self.notify("No hay cambios registrados") };
        self.calc.change_here = Some(id);
        self.go_to_change(id);
    }
    fn toggle_recording(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let on = !self.track().is_some_and(|t| t.recording());
        let ods = self.tabs.get(self.current).is_some_and(|p| crate::formats::odf(&p.path).is_some());
        if self.edit(|e, v| e.record_changes(&mut v.workbook, on)).is_none() {
            return;
        }
        let left = self.track().is_some_and(|t| t.pending() > 0);
        if on {
            self.notify(if ods { "Se registran los cambios" } else { "Se registran los cambios. En un XLSX solo los verá RustyCalc; en un ODS, también LibreOffice" });
        } else if left {
            // They would be in the file with nothing saying so.
            self.notify("Ya no se registran los cambios. Los registrados siguen en el libro hasta que los aceptes o los rechaces");
            self.writer_layout.leave_check();
            self.calc.changes.get_or_insert_default();
        } else {
            self.notify("Ya no se registran los cambios");
        }
    }
    pub(super) fn changes_op(&mut self, o: Op) {
        if !matches!(self.view(), Some(View::Sheet(_))) {
            return;
        }
        let track = self.track();
        let id = self.tabs.get(self.current).map_or(0, |p| p.id);
        let menu = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, s);
        match o {
            Op::Nothing => {}
            Op::Menu => {
                let (x, y) = self.menu_pos;
                let v = self.changes_menu();
                self.open_menu(x, y, v);
            }
            Op::Record => self.toggle_recording(),
            Op::Show => {
                if let Some(v) = self.sheet_view() {
                    v.changes.hidden = !v.changes.hidden;
                }
            }
            Op::List => {
                // There is room for one: it takes the place of the one that checks.
                self.calc.changes = if self.has_changes_panel() { None } else { Some(Panel::default()) };
                self.writer_layout.leave_check();
            }
            Op::Here(accept) => {
                let ids = self.sheet_view().map(Self::chosen_changes).unwrap_or_default();
                if ids.is_empty() {
                    return self.notify("Aquí no hay ningún cambio registrado");
                }
                self.decide(&ids, accept);
            }
            Op::Next(d) => self.next_change(d),
            Op::Note => self.open_change_note(),
            Op::All(accept) => {
                let ids: Vec<u32> = track.iter().flat_map(|t| t.list()).filter(|c| c.state == State::Pending).map(|c| c.id).collect();
                if ids.is_empty() {
                    return self.notify("No hay cambios registrados");
                }
                self.decide(&ids, accept);
            }
            _ => {
                let Some(p) = self.calc.changes.as_mut().filter(|p| p.tab == id) else { return };
                match o {
                    Op::GoTo(id) => {
                        p.here = Some(id);
                        self.calc.change_here = Some(id);
                        self.go_to_change(id);
                    }
                    Op::Mark(id) => {
                        if !p.marked.remove(&id) {
                            p.marked.insert(id);
                        }
                    }
                    Op::MarkAll => {
                        if p.shown.iter().all(|id| p.marked.contains(id)) {
                            p.marked.clear();
                        } else {
                            p.marked = p.shown.iter().copied().collect();
                        }
                    }
                    Op::One(id, accept) => self.decide(&[id], accept),
                    Op::Decide(accept) => {
                        let v = p.chosen();
                        self.decide(&v, accept);
                    }
                    Op::AuthorMenu => {
                        let mut v = vec![op(menu(p.author.is_none(), crate::lang::tr("Todos los autores")), "", order(Op::Author(0)))];
                        let all = track.map(|t| Panel::authors(&t)).unwrap_or_default();
                        v.extend(all.iter().enumerate().map(|(i, a)| op(menu(p.author.as_ref() == Some(a), &author_name(a)), "", order(Op::Author(i as u16 + 1)))));
                        self.open_menu(self.mouse.0, self.mouse.1, v);
                    }
                    Op::KindMenu => {
                        let mut v = vec![op(menu(p.kind.is_none(), crate::lang::tr("Todos los tipos")), "", order(Op::Kind(0)))];
                        v.extend(KINDS.iter().enumerate().map(|(i, k)| op(menu(p.kind == Some(i as u8), crate::lang::tr(k)), "", order(Op::Kind(i as u8 + 1)))));
                        self.open_menu(self.mouse.0, self.mouse.1, v);
                    }
                    Op::DateMenu => {
                        let v = DATES.iter().enumerate().map(|(i, d)| op(menu(p.date == i, crate::lang::tr(d.1)), "", order(Op::Date(i as u8)))).collect();
                        self.open_menu(self.mouse.0, self.mouse.1, v);
                    }
                    Op::Author(_) | Op::Kind(_) | Op::Date(_) => {
                        match o {
                            Op::Author(i) => p.author = (i as usize).checked_sub(1).and_then(|i| Panel::authors(track.as_ref()?).get(i).cloned()),
                            Op::Kind(i) => p.kind = i.checked_sub(1).filter(|i| (*i as usize) < KINDS.len()),
                            Op::Date(i) => p.date = (i as usize).min(DATES.len() - 1),
                            _ => {}
                        }
                        p.from = 0;
                        p.filter(track.as_deref(), 0);
                    }
                    _ => {}
                }
            }
        }
    }
    pub(super) fn changes_key(&mut self, k: Key, m: Mods) -> bool {
        let ours = k == Key::Char('c') && m.ctrl && m.shift && !m.alt && matches!(self.view(), Some(View::Sheet(_)));
        if ours {
            self.changes_op(Op::Record);
        }
        ours
    }
    fn changes_box(&self, height: f32) -> Rect {
        let c = self.content;
        [c[0] + c[2] + SCROLLBAR_WIDTH, c[1], PANEL_WIDTH, (height - FOOTER_HEIGHT - c[1]).max(1.)]
    }
    /// The wheel over the list.
    pub(super) fn changes_wheel(&mut self, dy: f64) -> bool {
        let height = self.content[1] + self.content[3] + 200.;
        if !self.has_changes_panel() || !inside(self.changes_box(height), self.mouse.0, self.mouse.1) {
            return false;
        }
        let n = (dy.signum() * (dy.abs() / 20.).ceil().max(1.)) as i64;
        if let Some(p) = &mut self.calc.changes {
            p.from = (p.from as i64 + n).max(0) as usize;
        }
        true
    }
    pub(super) fn paint_changes_panel(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        if !self.has_changes_panel() || self.content[0] + self.content[2] + SCROLLBAR_WIDTH >= aw - 1. {
            return;
        }
        let c = self.changes_box(ah);
        let id = self.tabs.get(self.current).map_or(0, |p| p.id);
        let track = self.track();
        let Some(mut p) = self.calc.changes.take() else { return };
        if p.tab != id {
            p = Panel { tab: id, ..Default::default() };
        }
        p.refresh(track.as_deref());
        self.side_header(o, c, "Cambios registrados", order(Op::Nothing), order(Op::List), t);
        let x = c[0] + 6.;
        let mut y = c[1] + 32.;
        // What is recorded stays in the file, also when no more is.
        let on = track.as_ref().is_some_and(|t| t.recording());
        self.label(o, "Registrar cambios", x + 26., y + 11., SIZE, t.text, false);
        self.areas.push(([x, y, c[2] - 12., 22.], order(Op::Record)));
        self.change_box(o, [x, y, 24., 22.], on, order(Op::Record), t);
        y += 25.;
        let author = match &p.author {
            Some(a) => trf!("Autor: {} ▾", author_name(a)),
            None => crate::lang::tr("Autor: todos ▾").to_string(),
        };
        let kind = match p.kind {
            Some(k) => trf!("Tipo: {} ▾", crate::lang::tr(KINDS[k as usize])),
            None => crate::lang::tr("Tipo: todos ▾").to_string(),
        };
        let date = format!("{} ▾", crate::lang::tr(DATES[p.date].1));
        for (s, a) in [(author, Op::AuthorMenu), (kind, Op::KindMenu), (date, Op::DateMenu)] {
            let r = [x, y, c[2] - 12., 24.];
            if inside(r, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.over });
            }
            self.raw_clipped(o, &s, x + 10., y + 12., r[2] - 20., SIZE, t.text);
            self.areas.push((r, order(a)));
            y += 25.;
        }
        let marked = if p.marked.is_empty() { 0 } else { p.shown.iter().filter(|id| p.marked.contains(id)).count() };
        if !p.shown.is_empty() {
            let (yes, no) = if marked > 0 { (trf!("Aceptar {}", marked), trf!("Rechazar {}", marked)) } else { (crate::lang::tr("Aceptar todos").to_string(), crate::lang::tr("Rechazar todos").to_string()) };
            let w = self.button(o, &yes, x, y, 26., order(Op::Decide(true)), t);
            self.button(o, &no, x + w + 4., y, 26., order(Op::Decide(false)), t);
            y += 28.;
            self.change_box(o, [x, y, 24., 20.], marked == p.shown.len(), order(Op::MarkAll), t);
            let s = if p.shown.len() == p.pending { trf!("{} cambios", p.pending) } else { trf!("{} de {} cambios", p.shown.len(), p.pending) };
            self.raw_label(o, &s, x + 26., y + 10., 12., t.muted, false);
            y += 24.;
        } else {
            self.label(o, if p.pending == 0 { "No hay cambios registrados" } else { "Ningún cambio es de esos" }, x + 10., y + 14., 12., t.muted, false);
            y += 28.;
        }
        o.push(Command::Rect { x: c[0], y, w: c[2], h: 1. / self.e, color: t.line });
        y += 1.;
        let fit = ((c[1] + c[3] - y) / HEIGHT).floor().max(1.) as usize;
        p.from = p.from.min(p.shown.len().saturating_sub(fit));
        let workbook = match (&track, self.view()) {
            (Some(_), Some(View::Sheet(v))) => Some(v.workbook.clone()),
            _ => None,
        };
        for i in p.shown.iter().skip(p.from).take(fit).copied() {
            let (Some(track), Some(l)) = (&track, &workbook) else { break };
            let list = track.list();
            let k = list.partition_point(|c| c.id < i);
            let Some(ch) = list.get(k).filter(|c| c.id == i) else { continue };
            let r = [c[0] + 2., y, c[2] - 4., HEIGHT];
            let over = inside(r, self.mouse.0, self.mouse.1);
            if p.here == Some(i) || over {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: if p.here == Some(i) { t.active_header } else { t.over } });
            }
            o.push(Command::Rect { x: r[0], y: r[1] + 4., w: 3., h: r[3] - 8., color: layout::author_color(track.author(ch)) });
            self.areas.push((r, order(Op::GoTo(i))));
            self.change_box(o, [x, y + 2., 24., 20.], p.marked.contains(&i), order(Op::Mark(i)), t);
            let buttons = if over { 50. } else { 0. };
            self.raw_clipped(o, &signed(track, ch), x + 26., y + 12., c[2] - 42. - buttons, 12., t.muted);
            let text = p.texts.entry(i).or_insert_with(|| if matches!(ch.what, What::Cell { .. }) { what_said(l, track, k) } else { format!("{}: {}", crate::lang::tr(KINDS[kind_of(ch) as usize]), what_said(l, track, k)) });
            // With what somebody said of it.
            let text = match &ch.note {
                Some(n) => &format!("{text}  «{}»", n.lines().next().unwrap_or_default()),
                None => &*text,
            };
            self.raw_clipped(o, text, x + 26., y + 30., c[2] - 42., 13., t.text);
            if over {
                let mut bx = c[0] + c[2] - 54.;
                for (s, yes) in [("✓", true), ("×", false)] {
                    let b = [bx, y + 2., 22., 20.];
                    if inside(b, self.mouse.0, self.mouse.1) {
                        o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.line });
                    }
                    self.raw_label(o, s, b[0] + 11., b[1] + 10., SIZE, t.text, true);
                    self.areas.push((b, order(Op::One(i, yes))));
                    bx += 24.;
                }
            }
            y += HEIGHT;
        }
        self.calc.changes = Some(p);
    }
}

#[cfg(test)]
#[path = "calc_changes_tests.rs"]
mod tests;
