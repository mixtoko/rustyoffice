//! Tools > Goal seek, and descriptive statistics.
use super::data::{DataAction, Panel};
use super::*;
use ::spreadsheet::goal::{Found, CellPos};

pub(super) struct GoalSeekPanel {
    pub tab: u64,
    pub focus: u8,
    /// Formula cell, target value and variable cell.
    pub fields: Vec<TextField>,
    found: Option<(Found, CellPos)>,
}
impl GoalSeekPanel {
    /// Whether the field with the keyboard is for a cell.
    pub fn points(&self) -> bool {
        self.found.is_none() && self.focus != 1
    }
    #[cfg(test)]
    pub fn shows_one(&self) -> bool {
        self.found.is_some()
    }
}
const WIDTH: f32 = 408.;
const LABELS: [&str; 3] = ["Celda con la fórmula", "Valor buscado", "Celda variable"];

impl App {
    pub(super) fn open_goal_seek(&mut self) {
        let Some((sheet, _, (f, c))) = self.sheet_and_selection() else { return };
        let Some(v) = self.sheet_view() else { return };
        // The cursor on a formula is the usual start; the variable is left to the user.
        let formula = v.workbook.sheets[sheet].cell(f, c).is_some_and(|x| x.formula);
        let a1 = format!("{}{}", ::spreadsheet::letters(c), f + 1);
        let fields = vec![TextField::new(if formula { &a1 } else { "" }), TextField::new(""), TextField::new(if formula { "" } else { &a1 })];
        let focus = if formula { 1 } else { 0 };
        self.data.panel = Some(Panel::GoalSeek(GoalSeekPanel { tab: self.current_tab(), focus, fields, found: None }));
        if let Some(Panel::GoalSeek(p)) = &mut self.data.panel {
            p.fields[focus as usize].all();
        }
    }
    /// A cell typed as `B2` or `Sheet!B2`.
    fn position(&mut self, t: &str) -> Option<CellPos> {
        let v = self.sheet_view()?;
        let t = t.trim().trim_start_matches('=');
        let (h, r) = match t.rsplit_once('!') {
            Some((n, r)) => (v.workbook.sheet_index(n.trim_matches('\''))?, r),
            None => (v.idx, t),
        };
        let (f, c) = ::spreadsheet::cell_ref(&r.replace('$', ""))?;
        Some((h, f, c))
    }
    pub(super) fn accept_goal_seek(&mut self) {
        self.stop_pointing();
        let Some(Panel::GoalSeek(p)) = &self.data.panel else { return };
        if let Some((h, (vh, vf, vc))) = p.found {
            // Apply: the value goes into the variable cell, as one undo step.
            let t = crate::regional::decimal(h.x.to_string());
            if self.edit(|e, v| e.write(&mut v.workbook, vh, vec![(vf, vc, t)])).is_some() {
                self.data.panel = None;
            }
            return;
        }
        let texts: Vec<String> = p.fields.iter().map(|c| c.text.clone()).collect();
        let Some(formula) = self.position(&texts[0]) else { return self.notify("Escribe la celda de la fórmula, como B5") };
        let Some(variable) = self.position(&texts[2]) else { return self.notify("Escribe la celda variable, como B2") };
        let Some(goal) = ::spreadsheet::input::number(&texts[1], 0., false).map(|x| x.0) else { return self.notify("Escribe el valor buscado, un número") };
        // Each try computes what depends on the cell, which may be the whole workbook.
        let cells = self.cells_of_book();
        self.edit_apart(cells, move |e, l| e.goal_seek(l, formula, goal, variable), move |app, h| {
            let tab = app.current_tab();
            if let Some(Panel::GoalSeek(p)) = app.data.panel.as_mut().filter(|p| matches!(p, Panel::GoalSeek(p) if p.tab == tab)) {
                p.found = Some((h, variable));
            }
        });
    }
    pub(super) fn goal_seek_key(&mut self, k: Key, m: Mods, text: Option<&str>) {
        let Some(Panel::GoalSeek(p)) = &mut self.data.panel else { return };
        match k {
            Key::Esc => self.close_data(),
            Key::Enter => self.accept_goal_seek(),
            Key::Tab | Key::Down | Key::Up if p.found.is_none() => {
                let back = m.shift || k == Key::Up;
                p.focus = if back { (p.focus + 2) % 3 } else { (p.focus + 1) % 3 };
                let i = p.focus as usize;
                p.fields[i].all();
            }
            _ if p.found.is_none() => {
                let i = (p.focus as usize).min(2);
                p.fields[i].key(k, m, text);
            }
            _ => {}
        }
    }
    pub(super) fn paint_goal_seek(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(Panel::GoalSeek(p)) = &self.data.panel else { return };
        let (fields, focus, found) = (p.fields.clone(), p.focus, p.found);
        let height = 50. + 3. * 32. + if found.is_some() { 48. } else { 0. } + 50.;
        let (x, y) = self.panel_frame(o, aw, ah, WIDTH, height, "Buscar objetivo", t);
        let mut yy = y + 44.;
        for (i, c) in fields.iter().enumerate() {
            self.label(o, LABELS[i], x + 12., yy + 12., SIZE, t.text, false);
            let bbox = [x + 170., yy, WIDTH - 182., 24.];
            if found.is_some() {
                self.clipped(o, &c.text, bbox[0] + 5., bbox[1] + 12., bbox[2] - 10., SIZE, t.text);
            } else {
                self.panel_field(o, c, bbox, i as u8, focus == i as u8, t);
            }
            yy += 32.;
        }
        let (on, no) = match found {
            Some((h, _)) => {
                let x_txt = short(h.x);
                let r_txt = short(h.result);
                self.label(o, &format!("Hallado: {} = {x_txt}", fields[2].text.trim().to_uppercase()), x + 12., yy + 10., SIZE, t.text, false);
                self.label(o, &trf!("La fórmula da {}. ¿Poner ese valor en la celda?", r_txt), x + 12., yy + 30., SIZE, t.muted, false);
                ("Aplicar", "Descartar")
            }
            None => ("Buscar", "Cancelar"),
        };
        self.foot_buttons(o, x + WIDTH - 12., y + height - 42., &[(on, Action::Data(DataAction::Accept)), (no, Action::Data(DataAction::Cancel))], t);
    }
    pub(super) fn statistics(&mut self) {
        let Some((sheet, r, (f, c))) = self.sheet_and_selection() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let r = if (r.f0, r.c0) == (r.f1, r.c1) { super::sheet::whole_block(&h, f, c) } else { r };
        // Titles if the first row has text over numbers.
        let text = |f: u32, c: u32| h.cell(f, c).is_some_and(|x| x.kind != ::spreadsheet::Kind::Num && x.kind != ::spreadsheet::Kind::Blank);
        let titles = r.f1 > r.f0 && (r.c0..=r.c1).any(|c| text(r.f0, c)) && (r.c0..=r.c1).any(|c| !text(r.f0 + 1, c));
        let cells = self.cells_of_book();
        self.edit_apart(cells, move |e, l| e.statistics(l, sheet, r, titles), |app, i| app.go_to_new_sheet(i));
    }
}

/// A number with at most ten decimals and the locale's decimal separator.
fn short(x: f64) -> String {
    let s = format!("{x:.10}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { crate::regional::decimal(s.to_string()) }
}
