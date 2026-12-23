//! The form controls over the cells of a sheet: check boxes, option buttons, lists… They show
//! what their cell has and a click changes it. Buttons run nothing: macros are never run.
use crate::edit::{err, Content, Editor, R};
use crate::eval::{cell_value, Value};
use crate::objects::bbox;
use crate::{Anchor, Point, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::form_controls::{picks, picks_text, well_formed};
use ooxml::tree::{Child, Elem, Tree};
use std::sync::Arc;

pub use crate::controls_edit::{corners, KINDS};
pub use ooxml::form_controls::{Control, Kind, State};

/// Where it is: its cells and the pixels in them.
pub fn anchor(c: &Control) -> Anchor {
    let p = |i: usize| Point { col: c.anchor[i].min(MAX_COLS - 1), dx: c.anchor[i + 1] as f64, row: c.anchor[i + 2].min(MAX_ROWS - 1), dy: c.anchor[i + 3] as f64 };
    Anchor::TwoCell(p(0), p(4))
}
/// Its box in pixels of the sheet.
pub fn place(h: &Sheet, c: &Control) -> [f64; 4] {
    bbox(h, &anchor(c))
}

impl Workbook {
    /// The cells a formula of a control names: `$B$2`, `'Other sheet'!B2:B5` or a name.
    fn control_range(&self, i: usize, f: &str) -> Option<(usize, Range)> {
        let read = |f: &str| {
            let (sheet, cells) = match f.trim().rsplit_once('!') {
                Some((h, c)) => {
                    let h = h.trim();
                    let h = h.strip_prefix('\'').and_then(|h| h.strip_suffix('\'')).map_or_else(|| h.to_string(), |h| h.replace("''", "'"));
                    (self.sheet_index(&h)?, c)
                }
                None => (i, f.trim()),
            };
            Some((sheet, Range::read(&cells.replace('$', ""))?))
        };
        if f.is_empty() || f.len() > 1000 {
            return None;
        }
        read(f).or_else(|| read(&self.names.iter().find(|n| n.name.eq_ignore_ascii_case(f.trim()))?.formula)).filter(|r| r.0 < self.sheets.len())
    }
    /// The cells a control says, as a user would write them.
    pub(crate) fn control_place(&self, i: usize, f: &str) -> Option<(usize, Range)> {
        self.control_range(i, f)
    }
    fn control_cell(&self, i: usize, link: &str) -> Option<(usize, u32, u32)> {
        self.control_range(i, link).map(|(h, r)| (h, r.f0, r.c0))
    }
    fn control_value(&self, i: usize, link: &str) -> Option<Value> {
        let (h, f, c) = self.control_cell(i, link)?;
        Some(cell_value(self, &self.sheets[h], f, c))
    }
    /// Whether a check box or an option button is marked: what its cell says, or if it has none,
    /// what the file does.
    pub fn control_state(&self, i: usize, k: usize) -> State {
        let Some(c) = self.sheets.get(i).and_then(|h| h.controls.get(k)) else { return State::Off };
        let on = |b: bool| if b { State::On } else { State::Off };
        match c.kind {
            Kind::Check => match self.control_value(i, &c.link) {
                Some(Value::Log(b)) => on(b),
                Some(Value::Num(n)) => on(n != 0.),
                Some(Value::Error(_)) => State::Mixed,
                _ => c.state,
            },
            Kind::Radio => match self.control_value(i, &c.link) {
                Some(Value::Num(n)) => on(n == c.order as f64),
                _ => c.state,
            },
            _ => State::Off,
        }
    }
    /// The number in the cell of a bar, if it has one.
    pub fn control_number(&self, i: usize, c: &Control) -> Option<f64> {
        match self.control_value(i, &c.link)? {
            Value::Num(n) => Some(n),
            _ => None,
        }
    }
    /// Which one of its list is chosen, from 1.
    pub fn control_choice(&self, i: usize, c: &Control) -> u32 {
        if c.multi {
            return c.picked.first().copied().unwrap_or(0);
        }
        match self.control_value(i, &c.link) {
            Some(Value::Num(n)) if (0. ..1e6).contains(&n) => n as u32,
            _ => c.chosen,
        }
    }
    /// Whether the one in place `n` of a list, from 1, is chosen.
    pub fn control_picked(&self, i: usize, c: &Control, n: u32) -> bool {
        if c.multi { c.picked.binary_search(&n).is_ok() } else { self.control_choice(i, c) == n }
    }
    /// How many a list has: the rows of its cells.
    pub fn control_count(&self, i: usize, c: &Control) -> u32 {
        self.control_range(i, &c.source).map_or(0, |(h, r)| {
            // Of a whole column, only the ones with something.
            if r.f1 == MAX_ROWS - 1 { self.sheets[h].used.0.saturating_sub(r.f0) } else { r.f1 - r.f0 + 1 }
        })
    }
    /// What a list has, up to `max` from the one that comes after `skip`.
    pub fn control_items(&self, i: usize, c: &Control, skip: u32, max: u32) -> Vec<String> {
        let Some((h, r)) = self.control_range(i, &c.source) else { return vec![] };
        let from = r.f0.saturating_add(skip);
        let h = &self.sheets[h];
        (from..=r.f1).take(max as usize).map(|f| self.visible(h, f, r.c0)).collect()
    }
}

impl Editor {
    /// A click on control `k` of a sheet: marks or clears a check box, or chooses an option
    /// button, and its cell changes. `false` if it is something else, which does nothing.
    pub fn press_control(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<bool> {
        let v = l.sheets.get(i).ok_or("No existe esa hoja")?.controls.clone();
        let Some(c) = v.get(k).filter(|c| matches!(c.kind, Kind::Check | Kind::Radio)) else { return Ok(false) };
        let now = l.control_state(i, k);
        let radio = c.kind == Kind::Radio;
        if let Some((h, f, x)) = l.control_cell(i, &c.link) {
            let value = if radio { Value::Num(c.order as f64) } else { Value::Log(now != State::On) };
            self.change(l, h, vec![(f, x, Some(Content::from_value(value)), None)], Range::single(f, x))?;
            return Ok(true);
        }
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        let group = c.group;
        self.whole(l, (i, spot(c)), |_, l| {
            let v = Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls);
            if radio {
                v.iter_mut().filter(|x| x.kind == Kind::Radio && x.group == group).for_each(|x| x.state = State::Off);
                v[k].state = State::On;
            } else {
                v[k].state = if now == State::On { State::Off } else { State::On };
            }
            Ok(())
        })?;
        Ok(true)
    }

    /// Chooses the one in place `n` of a list, from 1, or puts a bar in `n`, within its limits:
    /// its cell changes. `false` if nothing does. One step to undo.
    pub fn set_control(&mut self, l: &mut Workbook, i: usize, k: usize, n: i64) -> R<bool> {
        let v = l.sheets.get(i).ok_or("No existe esa hoja")?.controls.clone();
        let Some(c) = v.get(k) else { return Ok(false) };
        let (n, now) = match c.kind {
            Kind::List | Kind::Drop if !c.multi => (n.clamp(0, l.control_count(i, c).into()), l.control_choice(i, c) as f64),
            Kind::Spin | Kind::Scroll => {
                let [val, min, max] = c.value.map(i64::from);
                (n.clamp(min, max.max(min)), l.control_number(i, c).unwrap_or(val as f64))
            }
            _ => return Ok(false),
        };
        if n as f64 == now {
            return Ok(false);
        }
        if let Some((h, f, x)) = l.control_cell(i, &c.link) {
            self.change(l, h, vec![(f, x, Some(Content::from_value(Value::Num(n as f64))), None)], Range::single(f, x))?;
            return Ok(true);
        }
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        self.whole(l, (i, spot(c)), |_, l| {
            let c = &mut Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls)[k];
            if matches!(c.kind, Kind::List | Kind::Drop) { c.chosen = n as u32 } else { c.value[0] = n as i32 }
            Ok(())
        })?;
        Ok(true)
    }

    /// Chooses the one in place `n`, from 1, of a list where several can be, or no longer does.
    /// `false` if there is not such a one.
    pub fn pick_control(&mut self, l: &mut Workbook, i: usize, k: usize, n: u32) -> R<bool> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        let Some(c) = h.controls.get(k).filter(|c| c.multi && matches!(c.kind, Kind::List | Kind::Drop) && n > 0 && n <= l.control_count(i, c)) else { return Ok(false) };
        if h.protected {
            return Err("La hoja está protegida".into());
        }
        let mut picked = c.picked.clone();
        match picked.binary_search(&n) {
            Ok(at) => _ = picked.remove(at),
            Err(_) if picked.len() >= ooxml::form_controls::MAX_PICKED => return Ok(false),
            Err(at) => picked.insert(at, n),
        }
        self.whole(l, (i, spot(c)), |_, l| {
            Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls)[k].picked = picked;
            Ok(())
        })?;
        Ok(true)
    }

    /// Writes what the controls have now, in their drawing and in their parts.
    pub(crate) fn sync_controls(&mut self, l: &Workbook) -> R<()> {
        for (i, h) in l.sheets.iter().enumerate() {
            // The name in the drawing and in the part, what it is when nothing is said, and what
            // it is now in one and in the other.
            type Said = (&'static str, &'static str, [&'static str; 2], [String; 2]);
            let said = |(k, c): (usize, &Control)| -> Option<Said> {
                Some(match c.kind {
                    Kind::Check | Kind::Radio => {
                        let s = l.control_state(i, k);
                        ("Checked", "checked", [State::Off.code(), State::Off.word()], [s.code().into(), s.word().into()])
                    }
                    Kind::List | Kind::Drop if c.multi => {
                        let n = picks_text(&c.picked);
                        ("MultiSel", "multiSel", [""; 2], [n.clone(), n])
                    }
                    Kind::List | Kind::Drop => {
                        let n = l.control_choice(i, c).to_string();
                        ("Sel", "sel", ["0"; 2], [n.clone(), n])
                    }
                    Kind::Spin | Kind::Scroll => {
                        // What the cell has may not be a place of the bar.
                        let n = l.control_number(i, c).filter(|n| (c.value[1] as f64..=c.value[2] as f64).contains(n)).map_or(c.value[0], |n| n as i32).to_string();
                        ("Val", "val", ["0"; 2], [n.clone(), n])
                    }
                    _ => return None,
                })
            };
            let list: Vec<(&Control, Said)> = h.controls.iter().enumerate().filter_map(|x| Some((x.1, said(x)?))).collect();
            if list.is_empty() {
                continue;
            }
            let Some(part) = self.control_drawing(l, i) else { continue };
            let q = &mut self.package;
            let Ok(mut a) = Tree::read(&well_formed(q.part(&part).map_err(err)?)) else { continue };
            let all: std::collections::HashMap<&str, &Said> = list.iter().map(|(c, s)| (c.id.as_str(), s)).collect();
            // Several chosen are the same with other spaces between them.
            let same = |name: &str, a: &str, b: &str| a == b || name.eq_ignore_ascii_case("MultiSel") && picks(a) == picks(b);
            let mut changed = false;
            let mut marks: Vec<_> = list.iter().map(|_| a.new("x:_")).collect();
            for e in a.root.elems_mut().filter(|e| e.is("shape")) {
                let Some((name, _, [usual, _], [now, _])) = e.attr("id").and_then(|i| all.get(&*i).copied()) else { continue };
                let Some(d) = e.child_mut("ClientData") else { continue };
                let old = d.child(name).map(|x| x.text().trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| usual.to_string());
                if !same(name, &old, now) {
                    changed = true;
                    let mark = marks.pop();
                    put(d, name, if now == usual { "" } else { now }, mark);
                }
            }
            if changed {
                q.set(&part, a.write());
            }
            for (c, (_, name, [_, usual], [_, now])) in &list {
                let Some(p) = c.part.as_ref().filter(|p| q.exists(p)) else { continue };
                let Ok(mut a) = Tree::read(&q.part(p).map_err(err)?) else { continue };
                if !same(name, a.root.attr(name).as_deref().unwrap_or(usual), now) {
                    if now == usual { a.root.remove_attr(name) } else { a.root.set_attr(name, now) }
                    q.set(p, a.write());
                }
            }
        }
        Ok(())
    }
    /// The VML drawing of the notes and the controls of a sheet: the other one is that of the headers.
    pub(crate) fn control_drawing(&mut self, l: &Workbook, i: usize) -> Option<String> {
        let sheet = self.parts.get(i)?;
        let logos = &l.sheets[i].print.logos.part;
        self.package.relationships(sheet).into_values().find(|r| r.kind == "vmlDrawing" && !r.external && r.target != *logos).map(|r| r.target)
    }
}
/// The cell where a control begins.
pub(crate) fn spot(c: &Control) -> Range {
    Range::single(c.anchor[2].min(MAX_ROWS - 1), c.anchor[0].min(MAX_COLS - 1))
}
/// Writes in the drawing one of the things that a control says, in place of the one there was; an
/// empty one goes. `new` is any new element.
pub(crate) fn put(d: &mut Elem, name: &str, text: &str, new: Option<Elem>) {
    if let Some(x) = d.child_mut(name).filter(|_| !text.is_empty()) {
        return x.set_text(text);
    }
    d.remove(name);
    if let Some(x) = new.filter(|_| !text.is_empty()) {
        let prefix = d.prefix();
        let mut e = Elem::new(x.id, &if prefix.is_empty() { name.to_string() } else { format!("{prefix}:{name}") });
        e.set_text(text);
        d.children.push(Child::E(e));
    }
}

#[cfg(test)]
#[path = "controls_tests.rs"]
mod tests;
