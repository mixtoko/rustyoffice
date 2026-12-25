//! Filling by example, choosing the cells of a kind, a formula step by step and the list of
//! watched cells: what a sheet offers over `spreadsheet::{flash_fill, special, formula_steps, watch}`.
use super::calc_more::{order, More};
use super::dialog::form::{Form, Item, Values};
use super::writer_layout::PANEL_WIDTH;
use super::*;
use ::spreadsheet::flash_fill::Flash;
use ::spreadsheet::special::Special;
use ::spreadsheet::watch::Watch;
use ::spreadsheet::Range;

/// Ranges selected at once, and cells watched.
const MAX_RANGES: usize = 2000;
const MAX_WATCHED: usize = 200;
/// Height of a watched cell: where and what it has, and its formula.
const HEIGHT: f32 = 44.;

const KINDS: [(&str, Special); 12] = [
    ("Vacías", Special::Blanks),
    ("Con datos escritos", Special::Constants),
    ("Con texto", Special::Texts),
    ("Con números", Special::Numbers),
    ("Con fórmulas", Special::Formulas),
    ("Con errores", Special::Errors),
    ("Visibles, sin las ocultas", Special::Visible),
    ("Sin proteger", Special::Unlocked),
    ("Con comentario", Special::Notes),
    ("Con validación de datos", Special::Validated),
    ("Con formato condicional", Special::Conditional),
    ("La última con datos", Special::Last),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum Look {
    Panel,
    Add,
    GoTo(u16),
    Remove(u16),
    Nothing,
}
#[derive(Default)]
pub(super) struct Watching {
    pub open: bool,
    /// One for each workbook, by its tab.
    lists: Vec<(u64, Watch)>,
    from: usize,
}

impl App {
    pub(super) fn flash_fill(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, _, at)) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let (block, header) = dialog::block_of(&h, Range::single(at.0, at.1), at);
        let block = Range { c0: block.c0.min(at.1), c1: block.c1.max(at.1), ..block };
        let done = self.edit(|e, v| {
            if h.protected && (block.f0 + header as u32..=block.f1).any(|f| !v.workbook.is_open(&h, f, at.1)) {
                return Err("La hoja está protegida: estas celdas no se pueden cambiar".into());
            }
            e.flash_fill(&mut v.workbook, i, at, block, header)
        });
        match done {
            None => {}
            Some(Flash::Done(1, 0)) => self.notify("1 celda rellena. Con Ctrl+Z se quita"),
            Some(Flash::Done(n, 0)) => self.notify(trf!("{} celdas rellenas. Con Ctrl+Z se quitan", n)),
            Some(Flash::Done(n, m)) => self.notify(trf!("{} celdas rellenas; {} se quedan vacías porque les falta lo que piden los ejemplos", n, m)),
            Some(Flash::Doubt(f, c)) => {
                if let Some(v) = self.sheet_view() {
                    v.go_to_cell(f, c);
                }
                self.notify(trf!("Los ejemplos se pueden entender de más de una forma. Escribe también {} y vuelve a probar", Range::single(f, c).a1()));
            }
            Some(Flash::Empty) => self.notify("Escribe primero uno o dos ejemplos en la columna, junto a los datos"),
            Some(Flash::NoRule) => self.notify("Los ejemplos no siguen una regla que se pueda aplicar a las demás filas"),
            Some(Flash::Full) => self.notify("No queda nada que rellenar en esta columna"),
        }
        self.mark();
    }

    pub(super) fn open_special(&mut self) {
        if self.sheet_view().is_none() {
            return;
        }
        let kinds = KINDS.iter().map(|k| crate::lang::tr(k.0).to_string()).collect();
        let items = vec![Item::Choice(1, "Celdas", kinds, 0), Item::Note("Con una sola celda elegida se busca en toda la hoja; con más, solo entre ellas.")];
        let apply = |app: &mut App, v: &Values| -> Result<(), String> {
            let within = app.ranges();
            let Some(w) = app.sheet_view() else { return Ok(()) };
            let what = KINDS[v.choice(1).min(KINDS.len() - 1)].1;
            let mut found = w.workbook.special(w.idx, &within, what);
            if found.is_empty() {
                return Err("No hay ninguna celda así".into());
            }
            let all = found.len();
            found.truncate(MAX_RANGES);
            w.choose_all(found);
            if all > MAX_RANGES {
                app.notify(trf!("Hay demasiadas: solo están seleccionadas las primeras, {} grupos de celdas", MAX_RANGES));
            }
            Ok(())
        };
        let mut f = Form::new("Ir a celdas especiales", items, Box::new(apply));
        f.width = 420.;
        self.open_form(f, vec![]);
    }

    pub(super) fn open_steps(&mut self) {
        let Some((i, _, at)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.workbook.sheets.get(i) else { return };
        if h.formula(at.0, at.1).is_none() {
            return self.notify("Elige una celda con una fórmula");
        }
        let Some((first, steps)) = v.workbook.formula_steps(i, at) else { return self.notify("Esta fórmula no se puede calcular paso a paso") };
        let said = |k: usize| match k.checked_sub(1).and_then(|k| steps.get(k)) {
            Some(s) => format!("{} → {}", s.piece, s.gives),
            None => trf!("Fórmula de {}", Range::single(at.0, at.1).a1()),
        };
        let rows: Vec<String> = std::iter::once(format!("={first}")).chain(steps.iter().map(|s| s.formula.clone())).collect();
        let notes: Vec<String> = (0..rows.len()).map(said).collect();
        let lines = rows.len().clamp(4, 12);
        let items = vec![Item::List(1, lines, rows, 0), Item::Said(notes[0].clone()), Item::Note("Cada línea es la fórmula con una parte más ya calculada. Elige una para ver cuál.")];
        let mut f = Form::new("Evaluar la fórmula", items, Box::new(|_, _| Ok(())));
        f.button = None;
        f.width = 620.;
        f.press = Box::new(move |_, _, items, _| {
            let k = items.iter().find_map(|x| if let Item::List(1, _, _, k) = x { Some(*k) } else { None }).unwrap_or(0);
            items[1] = Item::Said(notes[k.min(notes.len() - 1)].clone());
            Ok(())
        });
        self.open_form(f, vec![]);
    }

    fn has_watch_panel(&self) -> bool {
        self.calc.watching.open && self.calc.changes.is_none() && !self.writer_layout.checks() && matches!(self.view(), Some(View::Sheet(_)))
    }
    pub(super) fn watch_op(&mut self, o: Look) {
        let Some(id) = self.tabs.get(self.current).map(|p| p.id) else { return };
        match o {
            Look::Nothing => {}
            Look::Panel => {
                let on = !self.has_watch_panel();
                self.calc.watching.open = on;
                if on {
                    // There is room for one.
                    self.calc.changes = None;
                    self.writer_layout.leave_check();
                }
            }
            Look::Add => {
                let ranges = self.ranges();
                let open: Vec<u64> = self.tabs.iter().map(|p| p.id).collect();
                let lists = &mut self.calc.watching.lists;
                lists.retain(|x| open.contains(&x.0));
                let k = lists.iter().position(|x| x.0 == id).unwrap_or_else(|| {
                    lists.push((id, Watch::default()));
                    lists.len() - 1
                });
                let Some(p) = self.tabs.get_mut(self.current) else { return };
                let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { return };
                let Some(h) = v.sheet() else { return };
                let w = &mut lists[k].1;
                let room = MAX_WATCHED.saturating_sub(w.list.len());
                let mut cells = ranges.iter().map(|r| if r.is_single() { *r } else { h.in_use(*r) }).flat_map(|r| (r.f0..=r.f1).flat_map(move |f| (r.c0..=r.c1).map(move |c| (f, c)))).take(room + 1).collect::<Vec<_>>();
                let many = cells.len() > room;
                cells.truncate(room);
                w.add(e, v.idx, cells.into_iter());
                if many {
                    self.notify(trf!("Se pueden vigilar hasta {} celdas", MAX_WATCHED));
                }
            }
            Look::Remove(k) => {
                if let Some(x) = self.calc.watching.lists.iter_mut().find(|x| x.0 == id) {
                    x.1.remove(k as usize);
                }
            }
            Look::GoTo(k) => {
                if !self.confirm_cell(0, 0) {
                    return;
                }
                let Some((i, f, c)) = self.watched(k as usize).map(|x| x.0) else { return };
                if let Some(v) = self.sheet_view() {
                    if v.idx != i {
                        v.go_to_sheet(i);
                    }
                    v.go_to_cell(f, c);
                }
            }
        }
        self.mark();
    }
    /// Where a watched cell is, what is seen in it and its formula.
    fn watched(&self, k: usize) -> Option<((usize, u32, u32), String, String)> {
        let p = self.tabs.get(self.current)?;
        let (View::Sheet(v), Some(e)) = (&p.view, &p.editor) else { return None };
        let (i, f, c) = self.calc.watching.lists.iter().find(|x| x.0 == p.id)?.1.find(&v.workbook, e, k)?;
        let h = &v.workbook.sheets[i];
        let formula = h.formula(f, c).map(|t| format!("={}", v.workbook.books.local(&t))).unwrap_or_default();
        Some(((i, f, c), v.workbook.visible(h, f, c), formula))
    }
    pub(super) fn reserve_watch(&mut self) {
        if self.has_watch_panel() && self.content[2] > PANEL_WIDTH + 200. {
            self.content[2] -= PANEL_WIDTH;
        }
    }
    pub(super) fn watch_wheel(&mut self, dy: f64) -> bool {
        let c = self.content;
        let r = [c[0] + c[2] + SCROLLBAR_WIDTH, c[1], PANEL_WIDTH, c[3] + 200.];
        if !self.has_watch_panel() || !inside(r, self.mouse.0, self.mouse.1) {
            return false;
        }
        let n = (dy.signum() * (dy.abs() / 20.).ceil().max(1.)) as i64;
        let from = &mut self.calc.watching.from;
        *from = (*from as i64 + n).max(0) as usize;
        true
    }
    pub(super) fn paint_watch(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let c = self.content;
        if !self.has_watch_panel() || c[0] + c[2] + SCROLLBAR_WIDTH >= aw - 1. {
            return;
        }
        let c = [c[0] + c[2] + SCROLLBAR_WIDTH, c[1], PANEL_WIDTH, (ah - FOOTER_HEIGHT - c[1]).max(1.)];
        let look = |l: Look| order(More::Watch(l));
        self.side_header(o, c, "Celdas vigiladas", look(Look::Nothing), look(Look::Panel), t);
        let x = c[0] + 6.;
        let mut y = c[1] + 34.;
        self.button(o, "Vigilar las celdas elegidas", x, y, 26., look(Look::Add), t);
        y += 32.;
        let mut n = 0;
        if let Some(p) = self.tabs.get_mut(self.current) {
            if let (Some(w), Some(e)) = (self.calc.watching.lists.iter_mut().find(|w| w.0 == p.id), &mut p.editor) {
                w.1.update(e);
                n = w.1.list.len();
            }
        }
        if n == 0 {
            self.raw_clipped(o, crate::lang::tr("Aquí se ve su valor desde cualquier hoja"), x + 6., y + 12., c[2] - 24., 12., t.muted);
            return;
        }
        let fit = ((c[1] + c[3] - y) / HEIGHT).floor().max(1.) as usize;
        self.calc.watching.from = self.calc.watching.from.min(n.saturating_sub(fit));
        let several = matches!(self.view(), Some(View::Sheet(v)) if v.workbook.sheets.len() > 1);
        for k in (self.calc.watching.from..n).take(fit) {
            let r = [c[0] + 2., y, c[2] - 4., HEIGHT];
            let over = inside(r, self.mouse.0, self.mouse.1);
            if over {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.over });
            }
            let (place, value, formula) = match self.watched(k) {
                Some(((i, f, col), value, formula)) => {
                    let a = Range::single(f, col).a1();
                    let name = match self.view() {
                        Some(View::Sheet(v)) if several => v.workbook.sheets.get(i).map(|h| format!("{} · {a}", h.name)),
                        _ => None,
                    };
                    self.areas.push((r, look(Look::GoTo(k as u16))));
                    (name.unwrap_or(a), value, formula)
                }
                None => (crate::lang::tr("Ya no está").to_string(), String::new(), String::new()),
            };
            let one = |s: String| s.replace(['\n', '\r', '\t'], " ");
            let half = (c[2] - 24.) / 2.;
            self.raw_clipped(o, &place, x + 6., y + 13., half - 8., 12., t.muted);
            self.raw_clipped(o, &one(value), x + 6. + half, y + 13., half - if over { 26. } else { 0. }, SIZE, t.text);
            self.raw_clipped(o, &one(formula), x + 6., y + 31., c[2] - 24., 12., t.muted);
            if over {
                let b = [c[0] + c[2] - 30., y + 3., 22., 20.];
                if inside(b, self.mouse.0, self.mouse.1) {
                    o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.line });
                }
                Self::cross(o, b[0] + 11., b[1] + 10., 4., t.muted);
                self.areas.push((b, look(Look::Remove(k as u16))));
            }
            y += HEIGHT;
        }
    }
}

#[cfg(test)]
#[path = "calc_audit_tests.rs"]
mod tests;
