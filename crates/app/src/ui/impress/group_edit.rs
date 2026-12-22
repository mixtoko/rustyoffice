//! Groups edited from inside: entering one, going out of it, and what is around it shown dimmed.
use super::*;

/// How much of what is out of the group is covered.
const VEIL: f32 = 0.6;

impl SlidesView {
    /// Whether a group is being edited from inside.
    pub(super) fn in_group(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.inside_of().is_some())
    }
    /// The only thing chosen, if it is a group.
    pub(super) fn chosen_group(&self) -> Option<u32> {
        let [id] = self.sel[..] else { return None };
        self.shape(id).filter(|f| f.group).map(|f| f.id)
    }
    pub(super) fn enter_group(&mut self, id: u32) -> Result<(), String> {
        self.leave_text();
        let i = self.current;
        self.editor.as_mut().ok_or("no se puede editar")?.enter_group(i, id)?;
        self.sel.clear();
        Ok(())
    }
    /// Out of the group, which is left chosen.
    pub(super) fn leave_group(&mut self, f: &mut Fonts) {
        self.leave_text();
        if let Some(id) = self.editor.as_mut().and_then(|e| e.leave_group()) {
            self.ensure(f);
            self.sel = self.shape(id).map(|f| f.id).into_iter().collect();
        }
    }
    /// Another slide in view: the group of the one before is left.
    pub(super) fn check_group(&mut self) {
        let i = self.current;
        if let Some(e) = self.editor.as_mut().filter(|e| e.inside_of().is_some_and(|d| d.0 != i)) {
            e.leave_groups();
        }
    }
    /// The orders of the page that draw the group being edited.
    pub(super) fn group_range(&self) -> Option<(usize, usize)> {
        if !self.in_group() {
            return None;
        }
        let from = self.shapes().iter().map(|f| f.commands.0).min()?;
        Some((from, self.shapes().iter().map(|f| f.commands.1).max()?))
    }
}

/// Paints what is around the group being edited, dimmed: then the group goes over it.
pub(super) fn surroundings(l: &mut Canvas, painter: &mut Painter, cmds: &[Command], group: (usize, usize), (w, h): (f32, f32), (ke, x0, y0): (f32, f32, f32)) {
    painter.paint(l, &cmds[..group.0], ke, x0, y0);
    painter.paint(l, &cmds[group.1..], ke, x0, y0);
    l.overlay(x0, y0, w * ke, h * ke, 0xFFFFFF, VEIL);
}

pub(super) fn menu(v: &SlidesView) -> Vec<bar::Choice> {
    let mut o = vec![];
    if v.chosen_group().is_some() {
        o.push(op("Entrar en el grupo", "F3", obj(OpO::EnterGroup)));
    }
    if v.in_group() {
        o.push(op("Salir del grupo", "Ctrl+F3", obj(OpO::LeaveGroup)));
    }
    o
}

impl App {
    pub(super) fn group_order(&mut self, enter: bool) {
        let Some((v, f)) = self.slides_view() else { return };
        if !enter {
            v.leave_group(f);
            return;
        }
        let r = match v.chosen_group() {
            Some(id) => v.enter_group(id),
            None => Err("elige un grupo".to_string()),
        };
        if let Err(e) = r {
            self.notify(e);
        }
    }
    /// A double click: on a group, into it, with what is under the pointer chosen; out of the one
    /// being edited, out of it. Whether it was for this.
    pub(super) fn group_click(&mut self, p: (f32, f32), times: u32) -> bool {
        let Some((v, f)) = self.slides_view().filter(|_| times == 2) else { return false };
        match v.shape_at(p.0, p.1) {
            Some(id) if v.shape(id).is_some_and(|f| f.group) => {
                if let Err(e) = v.enter_group(id) {
                    self.notify(e);
                    return true;
                }
                v.ensure(f);
                v.sel = v.shape_at(p.0, p.1).into_iter().collect();
                true
            }
            None if v.in_group() => {
                v.leave_group(f);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "group_edit_tests.rs"]
mod tests;
