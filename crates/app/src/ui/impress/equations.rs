//! The equations of the slides and the drawings: they are written in the same panel as those of a text.
use super::super::equation::Of;
use super::mouse::over;
use super::paint::rotate;
use super::*;
use document::equations::Row;

impl SlidesView {
    /// The equation under a point of the slide: its shape, its text and its place.
    fn equation_under(&self, p: (f32, f32)) -> Option<(u32, u32, BodyPos)> {
        let id = self.text.as_ref().map(|t| t.shape).filter(|id| self.shape(*id).is_some_and(|f| over(f, p.0, p.1, 2.))).or_else(|| self.shape_at(p.0, p.1))?;
        let f = self.shape(id)?;
        let t = self.cell_at(id, p.0, p.1).map(|c| &c.text).or(f.text.as_ref())?;
        let (x, y) = rotate(p, f, -f.text_rotation());
        let k = t.checkpoints.iter().find(|k| k.is_equation() && (k.x..=k.x + k.shape.width * k.size).contains(&x) && (k.y..=k.y + k.h).contains(&y))?;
        Some((id, t.body, BodyPos { p: k.para, i: k.begin }))
    }
    /// The one chosen: the only thing in the selection of the text, or that of a shape with nothing else.
    fn chosen_equation(&mut self) -> Option<(u32, u32, BodyPos)> {
        let (id, body, at) = match &self.text {
            Some(t) => {
                let (a, b) = t.range();
                (t.shape, t.body, (a.p == b.p && b.i == a.i + 1).then_some(a)?)
            }
            None => {
                let [id] = self.sel[..] else { return None };
                let t = self.shape(id)?.text.as_ref()?;
                let mut said = t.checkpoints.iter().filter(|k| k.end > k.begin);
                let k = said.next().filter(|k| k.is_equation())?;
                if said.next().is_some() {
                    return None;
                }
                (id, t.body, BodyPos { p: k.para, i: k.begin })
            }
        };
        let i = self.current;
        self.editor.as_mut()?.equation_at(i, body, at).map(|_| (id, body, at))
    }
}

impl App {
    /// The panel for the equation chosen on the slide, or for a new one.
    pub(in crate::ui) fn open_slide_equation(&mut self, existing_only: bool) -> bool {
        if let Err(e) = self.prepare_slides() {
            if !existing_only {
                self.notify(e);
            }
            return false;
        }
        self.slides_as_drawn();
        let chosen = self.slides().and_then(|v| v.chosen_equation());
        if let Some(x) = chosen {
            return self.open_equation_of(x);
        }
        if !existing_only {
            self.ask_equation(Of::New, None);
        }
        !existing_only
    }
    fn slides_as_drawn(&mut self) {
        let f = &mut self.fonts;
        if let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.ensure(f);
        }
    }
    fn open_equation_of(&mut self, (shape, body, at): (u32, u32, BodyPos)) -> bool {
        let Some((i, e)) = self.slides().and_then(|v| Some((v.current, v.editor.as_mut()?.equation_at(v.current, body, at)?))) else { return false };
        self.ask_equation(Of::Slide(i, shape, body, at), Some(&e));
        true
    }
    /// A double click: on an equation, it is chosen and its panel opens.
    pub(super) fn equation_click(&mut self, p: (f32, f32)) -> bool {
        let Some(v) = self.slides() else { return false };
        if v.tool().is_some() || v.extra.beside.is_some() {
            return false;
        }
        let Some((shape, body, at)) = v.equation_under(p) else { return false };
        if !self.can_edit() || self.prepare_slides().is_err() {
            return false;
        }
        let Some(v) = self.slides() else { return false };
        v.write_cell(shape, body, at);
        if let Some(t) = &mut v.text {
            t.cur.i += 1;
        }
        self.open_equation_of((shape, body, at))
    }
    /// What was written in the panel, where it was asked for. A new one with nothing being written goes in a
    /// box of its own.
    pub(in crate::ui) fn put_slide_equation(&mut self, of: Of, f: &Row) {
        match of {
            Of::Slide(i, shape, body, at) => {
                if self.slides().is_none_or(|v| v.current != i) {
                    return;
                }
                self.with_slides(|v, fonts| {
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let (body, end) = e.change_equation(i, shape, body, at, f)?;
                    if let Some(t) = v.text.as_mut().filter(|t| t.shape == shape) {
                        (t.body, t.cur, t.anchor, t.x) = (body, end, end, None);
                    }
                    v.relayout(shape, fonts);
                    v.refit(shape, fonts);
                    Ok(())
                });
            }
            _ if f.is_empty() => {}
            _ if self.slides().is_some_and(|v| v.text.is_some()) => self.in_text(|e, i, t| {
                let (a, b) = t.range();
                e.insert_equation(i, t.shape, t.body, a, b, f, &t.pending)
            }),
            _ => {
                self.with_slides(|v, fonts| {
                    v.leave_notes()?;
                    let i = v.current;
                    let (id, ..) = v.editor.as_mut().ok_or("no se puede editar")?.insert_equation_box(i, f, fonts)?;
                    v.sheet = None;
                    v.sel = vec![id];
                    Ok(())
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "equations_tests.rs"]
mod tests;
