//! Formula tracer: arrows to the cells a formula reads and to those that read a cell, one level
//! more each time.
use super::*;
use crate::sheet_view::overlay::Arrow;
use ::spreadsheet::Range;
use std::collections::HashSet;

type Cell = (usize, u32, u32);
/// Cells of a range whose own precedents are followed, and arrows drawn at most.
const FOLLOWED: usize = 500;
const ARROWS: usize = 2000;

/// The arrows that reach a cell, and the cells they come from that have a formula.
fn before(l: &::spreadsheet::Workbook, (i, f, c): Cell) -> (Vec<(usize, Arrow)>, Vec<Cell>) {
    let (mut arrows, mut next) = (vec![], vec![]);
    for (j, r) in l.precedents(i, f, c) {
        let h = &l.sheets[j];
        let error = h.in_range(r).take(10_000).any(|(_, x)| x.kind == ::spreadsheet::Kind::Error);
        arrows.push((i, Arrow { from: r, to: (f, c), outside: j != i, error }));
        next.extend(h.in_range(r).filter(|(_, x)| x.formula).take(FOLLOWED).map(|(g, x)| (j, g, x.col as u32)));
    }
    (arrows, next)
}

fn trace_level(v: &mut SheetView, e: &mut ::spreadsheet::edit::Editor, cell: Cell, back: bool) -> Result<Option<String>, &'static str> {
    let mut seen: HashSet<Cell> = HashSet::from([cell]);
    let mut front = vec![cell];
    let mut any = false;
    let mut outside = None;
    for _ in 0..200 {
        let (mut arrows, mut next) = (vec![], vec![]);
        for p in &front {
            let (a, n) = if back {
                before(&v.workbook, *p)
            } else {
                let list = e.dependents(&v.workbook, p.0, p.1, p.2);
                let a = list.iter().take(ARROWS).map(|q| (q.0, Arrow { from: Range::single(p.1, p.2), to: (q.1, q.2), outside: q.0 != p.0, error: v.workbook.fault(p.0, p.1, p.2).is_some() })).collect::<Vec<_>>();
                if let Some(q) = list.iter().find(|q| q.0 != cell.0) {
                    outside.get_or_insert_with(|| v.workbook.sheets[q.0].name.clone());
                }
                (a, list)
            };
            arrows.extend(a);
            next.extend(n);
        }
        any |= !arrows.is_empty();
        arrows.retain(|a| !v.overlay.arrows.contains(a));
        if !arrows.is_empty() {
            let room = ARROWS.saturating_sub(v.overlay.arrows.len());
            arrows.truncate(room);
            v.overlay.arrows.extend(arrows);
            return Ok(outside);
        }
        next.retain(|p| seen.insert(*p));
        next.truncate(ARROWS);
        if next.is_empty() {
            break;
        }
        front = next;
    }
    Err(match (any, back) {
        (true, _) => "No hay más niveles que rastrear",
        (false, true) => "La celda no tiene una fórmula que lea otras",
        (false, false) => "Ninguna fórmula lee esta celda",
    })
}

impl App {
    pub(super) fn trace(&mut self, back: bool) {
        let Some((i, _, (f, c))) = self.active() else { return };
        if !self.can_edit() {
            return;
        }
        let r = match self.tabs.get_mut(self.current).map(|p| (&mut p.view, &mut p.editor)) {
            Some((View::Sheet(v), Some(e))) => trace_level(v, e, (i, f, c), back),
            _ => return,
        };
        match r {
            Ok(outside) => {
                if let Some(s) = outside {
                    self.notify(trf!("También se usa en la hoja «{}»", s));
                }
            }
            Err(e) => self.notify(e.to_string()),
        }
    }
    /// Follows an error to the cell where it starts, with red arrows.
    pub(super) fn trace_error(&mut self) {
        let Some((i, _, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        if v.workbook.fault(i, f, c).is_none() {
            return self.notify("La celda no tiene ningún error");
        }
        let mut p = (i, f, c);
        let mut seen = HashSet::new();
        while seen.insert(p) && seen.len() < ARROWS {
            let Some(q) = v.workbook.faulty_precedent(p.0, p.1, p.2) else { break };
            let a = (p.0, Arrow { from: Range::single(q.1, q.2), to: (p.1, p.2), outside: q.0 != p.0, error: true });
            if !v.overlay.arrows.contains(&a) {
                v.overlay.arrows.push(a);
            }
            p = q;
        }
        let name = format!("{}{}", ::spreadsheet::letters(p.2), p.1 + 1);
        let sheet = v.workbook.sheets[p.0].name.clone();
        self.notify(if p == (i, f, c) {
            "El error está en la fórmula de esta celda".to_string()
        } else if p.0 == i {
            trf!("El error empieza en {}", name)
        } else {
            trf!("El error empieza en {} de la hoja «{}»", name, sheet)
        });
    }
    pub(super) fn clear_traces(&mut self) {
        if let Some(v) = self.sheet_view() {
            v.overlay.arrows.clear();
        }
    }
}
