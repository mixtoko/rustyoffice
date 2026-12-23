//! The form controls over the cells of a sheet: check boxes, option buttons, lists… They show
//! what their cell has and a click changes it. Buttons run nothing: macros are never run.
use crate::edit::{err, Content, Editor, R};
use crate::eval::{cell_value, Value};
use crate::objects::bbox;
use crate::{Anchor, Point, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::form_controls::well_formed;
use ooxml::tree::{Child, Tree};
use std::sync::Arc;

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
        match self.control_value(i, &c.link) {
            Some(Value::Num(n)) if (0. ..1e6).contains(&n) => n as u32,
            _ => c.chosen,
        }
    }
    /// What a list has, up to `max` from the one that comes after `skip`.
    pub fn control_items(&self, i: usize, c: &Control, skip: u32, max: u32) -> Vec<String> {
        let Some((h, r)) = self.control_range(i, &c.source) else { return vec![] };
        let from = r.f0.saturating_add(skip);
        let h = &self.sheets[h];
        (from..=r.f1).take(max as usize).map(|f| self.visible(h, f, r.c0)).collect()
    }
}

/// Whether a sheet has controls, or those of another one read or change its cells: its cells
/// cannot change places, because what the controls say does not follow them.
pub(crate) fn tied(l: &Workbook, i: usize) -> bool {
    let to = |k: usize, f: &str| f.contains('!') && l.control_range(k, f).is_some_and(|r| r.0 == i);
    l.sheets.iter().enumerate().any(|(k, h)| !h.controls.is_empty() && (k == i || h.controls.iter().any(|c| to(k, &c.link) || to(k, &c.source))))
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
        let (p, group) = (c.anchor, c.group);
        self.whole(l, (i, Range::single(p[2].min(MAX_ROWS - 1), p[0].min(MAX_COLS - 1))), |_, l| {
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

    /// Writes how the check boxes and the option buttons are now.
    pub(crate) fn sync_controls(&mut self, l: &Workbook) -> R<()> {
        for (i, h) in l.sheets.iter().enumerate() {
            let list: Vec<(&Control, State)> = h.controls.iter().enumerate().filter(|(_, c)| matches!(c.kind, Kind::Check | Kind::Radio)).map(|(k, c)| (c, l.control_state(i, k))).collect();
            if list.is_empty() {
                continue;
            }
            let Some(sheet) = self.parts.get(i).cloned() else { continue };
            let logos = &h.print.logos.part;
            let q = &mut self.package;
            let Some(part) = q.relationships(&sheet).values().find(|r| r.kind == "vmlDrawing" && !r.external && r.target != *logos).map(|r| r.target.clone()) else { continue };
            let Ok(mut a) = Tree::read(&well_formed(q.part(&part).map_err(err)?)) else { continue };
            let states: std::collections::HashMap<&str, State> = list.iter().map(|(c, s)| (c.id.as_str(), *s)).collect();
            let mut changed = false;
            let mut marks: Vec<_> = list.iter().map(|_| a.from_text("<x:Checked xmlns:x=\"urn:schemas-microsoft-com:office:excel\"></x:Checked>")).collect();
            for e in a.root.elems_mut().filter(|e| e.is("shape")) {
                let Some(s) = e.attr("id").and_then(|i| states.get(&*i).copied()) else { continue };
                let Some(d) = e.child_mut("ClientData") else { continue };
                let old = d.child("Checked").map(|x| x.text().trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| "0".into());
                if old == s.code() {
                    continue;
                }
                changed = true;
                d.remove("Checked");
                if let Some(mut mark) = marks.pop().filter(|_| s != State::Off) {
                    mark.set_text(s.code());
                    d.children.push(Child::E(mark));
                }
            }
            if changed {
                q.set(&part, a.write());
            }
            for (c, s) in &list {
                let Some(p) = c.part.as_ref().filter(|p| q.exists(p)) else { continue };
                let Ok(mut a) = Tree::read(&q.part(p).map_err(err)?) else { continue };
                if a.root.attr("checked").as_deref().unwrap_or(State::Off.word()) != s.word() {
                    if *s == State::Off { a.root.remove_attr("checked") } else { a.root.set_attr("checked", s.word()) }
                    q.set(p, a.write());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "controls_tests.rs"]
mod tests;
