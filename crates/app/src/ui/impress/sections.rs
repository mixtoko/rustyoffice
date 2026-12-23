//! Sections of a presentation in the panel of slides: a heading over the first slide of each one.
use super::super::dialog::{Content, Control, Dialog};
use super::deck::{deck, DeckCmd};
use super::*;

/// What a heading adds to the panel.
const HEAD: f32 = 26.;
/// The same in the sorter.
pub(super) const GRID_HEAD: f32 = 40.;
/// Width of the triangle that folds a section.
const FOLD: f32 = 16.;
const NAME: u8 = 13;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum SectionCmd {
    /// One that begins at the slide in view.
    Add,
    Rename,
    /// Its slides stay.
    Remove,
    Delete,
    Move(bool),
    /// Its slides are hidden under the heading in the panel and the sorter, or shown again.
    Fold,
    FoldAll(bool),
}
/// Which sections are folded. No format has where to say it: it goes with the window.
#[derive(Default)]
pub(in crate::ui) struct Folds {
    /// By their identifiers; those of a file that is only read, `#` and which one they are.
    ids: std::collections::HashSet<String>,
    /// Their slides, in order.
    closed: Vec<std::ops::Range<usize>>,
    /// The rows of the sorter.
    pub bands: Vec<super::sorter::Band>,
}
pub(super) fn section(c: SectionCmd) -> Action {
    deck(DeckCmd::Section(c))
}

impl SlidesView {
    /// Reads the headings again.
    pub(super) fn place_heads(&mut self) {
        self.extra.heads.clear();
        if self.in_master() || self.is_drawing() {
            return;
        }
        match &self.editor {
            Some(e) => self.extra.heads.extend(e.sections().into_iter().map(|(i, n)| (i, n.to_string()))),
            None => self.extra.heads.extend(self.read_sections.iter().cloned()),
        }
        self.place_folds();
    }
    fn section_ids(&self) -> Vec<String> {
        match &self.editor {
            Some(e) => e.section_ids().into_iter().map(String::from).collect(),
            None => (0..self.read_sections.len()).map(|k| format!("#{k}")).collect(),
        }
    }
    fn place_folds(&mut self) {
        self.extra.folds.closed.clear();
        if self.extra.folds.ids.is_empty() {
            return;
        }
        let ids = self.section_ids();
        if self.editor.is_some() {
            // Folded before the first change: now they have their names.
            for (k, id) in ids.iter().enumerate() {
                if self.extra.folds.ids.remove(&format!("#{k}")) {
                    self.extra.folds.ids.insert(id.clone());
                }
            }
        }
        let n = self.num();
        for (k, id) in ids.iter().enumerate() {
            if let Some(h) = self.extra.heads.get(k).filter(|h| h.0 < n && self.extra.folds.ids.contains(id)) {
                let to = self.extra.heads.get(k + 1).map_or(n, |h| h.0.min(n));
                self.extra.folds.closed.push(h.0..to);
            }
        }
    }
    /// The slides of the folded section slide `i` is in, if it is in one.
    pub(super) fn closed(&self, i: usize) -> Option<std::ops::Range<usize>> {
        let v = &self.extra.folds.closed;
        v.get(v.partition_point(|r| r.end <= i)).filter(|r| r.contains(&i)).cloned()
    }
    /// Folds the section whose heading is at slide `i`, or shows it again.
    fn fold(&mut self, i: usize) {
        let ids = self.section_ids();
        let Some(id) = self.extra.heads.iter().rposition(|h| h.0 <= i).and_then(|k| ids.get(k)) else { return };
        if !self.extra.folds.ids.remove(id) {
            self.extra.folds.ids.insert(id.clone());
        }
        self.place_heads();
    }
    /// Where a section dragged there in the panel would go: the start of the nearest one, or the end.
    pub(super) fn section_gap(&self, y: f32) -> usize {
        let q = y - self.position.panel[1] + self.scroll_off;
        let far = |i: usize| (self.mini_top(i) - q).abs();
        let starts = self.extra.heads.iter().map(|h| h.0).filter(|i| *i < self.num());
        starts.chain([self.num()]).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(0)
    }
    fn has_head(&self, i: usize) -> bool {
        self.extra.heads.iter().any(|h| h.0 == i)
    }
    /// Top of a thumbnail in the panel, without its scroll; that of one more is the end.
    pub(super) fn mini_y(&self, i: usize) -> f32 {
        let under: usize = self.extra.folds.closed.iter().map(|r| i.min(r.end) - i.min(r.start)).sum();
        10. + (i - under) as f32 * self.position.step + HEAD * self.extra.heads.iter().filter(|h| h.0 <= i && h.0 < self.num()).count() as f32
    }
    /// The same with its heading.
    pub(super) fn mini_top(&self, i: usize) -> f32 {
        self.mini_y(i) - if self.has_head(i) && i < self.num() { HEAD } else { 0. }
    }
    /// How many slides hold the condition, which the first ones do.
    pub(super) fn minis(&self, f: impl Fn(usize) -> bool) -> usize {
        let (mut a, mut b) = (0, self.num());
        while a < b {
            let m = (a + b) / 2;
            if f(m) { a = m + 1 } else { b = m }
        }
        a
    }
    /// Where the line of a drag to gap `a` goes: before the heading if the slides come from above,
    /// as they stay in the section that ends there.
    pub(super) fn gap_y(&self, a: usize, from: usize) -> f32 {
        if from < a { self.mini_top(a) } else { self.mini_y(a) }
    }
    /// First slide of the section whose heading is there.
    pub(super) fn head_at(&self, x: f32, y: f32) -> Option<usize> {
        if self.extra.mode == Mode::Sorter {
            return self.grid_head_at(x, y);
        }
        let s = self.position;
        if !inside(s.panel, x, y) || s.step <= 0. {
            return None;
        }
        let q = y - s.panel[1] + self.scroll_off;
        self.extra.heads.iter().map(|h| h.0).find(|&i| i < self.num() && (self.mini_top(i) - 6.0..self.mini_y(i) - 4.).contains(&q))
    }
    pub(super) fn paint_heads(&self, o: &mut Vec<Command>, f: &mut Fonts, t: &Theme) {
        let [x, y, w, h] = self.position.panel;
        for i in self.extra.heads.iter().map(|h| h.0) {
            let ty = y + self.mini_top(i) - self.scroll_off;
            if ty + HEAD >= y && ty <= y + h && i < self.num() {
                self.paint_head(o, f, t, i, [x + 12., ty, w - 24.]);
            }
        }
    }
    /// The heading of the section that begins at slide `i`: where it begins, its top and its width.
    pub(super) fn paint_head(&self, o: &mut Vec<Command>, f: &mut Fonts, t: &Theme, i: usize, [x, y, w]: [f32; 3]) {
        let Some((_, name)) = self.extra.heads.iter().find(|h| h.0 == i) else { return };
        let face = f.find("Carlito", true, false);
        let name = if name.is_empty() { crate::lang::tr("Sección sin título") } else { name };
        let closed = self.closed(i);
        let count = closed.as_ref().map_or(String::new(), |r| format!(" ({})", r.len()));
        let mut shape = f.shape_text(&face, &format!("{name}{count}"));
        // One that does not fit is cut.
        if shape.width * 13. > w - FOLD {
            let n = name.chars().count() + count.len();
            let fits = ((w - FOLD) / (shape.width * 13.) * n as f32) as usize;
            shape = f.shape_text(&face, &(name.chars().take(fits.saturating_sub(2 + count.len())).collect::<String>() + "…" + &count));
        }
        // The slide in view is under a folded one.
        let color = if closed.as_ref().is_some_and(|r| r.contains(&self.current)) { t.accent } else { t.text };
        let points = if closed.is_some() { vec![(x + 2., y + 4.), (x + 7., y + 8.5), (x + 2., y + 13.)] } else { vec![(x, y + 6.), (x + 9., y + 6.), (x + 4.5, y + 11.)] };
        o.push(Command::Polygon { points, color });
        o.push(Command::Text { x: x + FOLD, y: y + 13., size: 13., color, shape, rotation: 0. });
        o.push(Command::Rect { x, y: y + 17., w, h: 1., color: t.line });
    }
    /// Picks the slides of the section of slide `i`.
    pub(super) fn pick_section(&mut self, i: usize) -> Result<(), String> {
        let v = match &self.editor {
            Some(e) => e.section_of(i),
            None => i..self.read_sections.iter().map(|h| h.0).find(|k| *k > i).unwrap_or(self.num()),
        };
        let at = v.start;
        self.go_to(at)?;
        self.extra.anchor = at;
        self.extra.picked = if v.len() > 1 { v.collect() } else { vec![] };
        Ok(())
    }
}

impl App {
    /// A click on a heading. True if it was on one.
    pub(super) fn section_click(&mut self, x: f32, y: f32, m: Mods, times: u32) -> bool {
        let Some(v) = self.slides() else { return false };
        let Some(i) = v.head_at(x, y) else { return false };
        let left = if v.extra.mode == Mode::Sorter { v.extra.grid.x0 + 6. } else { v.position.panel[0] + 12. };
        if x < left + FOLD {
            v.fold(i);
            return true;
        }
        if let Err(e) = v.pick_section(i) {
            self.notify(e);
        } else if times >= 2 {
            self.section_cmd(SectionCmd::Rename);
        } else if !m.shift && !m.ctrl {
            v.gesture = Gesture::Section { i, a: i, moved: false };
            self.dnd = Drag::Impress;
        }
        true
    }
    /// Entries of the right-click menu of a heading, or of a slide.
    pub(super) fn section_options(v: &mut SlidesView, x: f32, y: f32) -> Option<Vec<bar::Choice>> {
        let i = v.head_at(x, y)?;
        let _ = v.pick_section(i);
        v.panel_focus = true;
        let closed = v.closed(i).is_some();
        Some(vec![
            op(if closed { "Desplegar la sección" } else { "Plegar la sección" }, "", section(SectionCmd::Fold)),
            op("Plegar todas las secciones", "", section(SectionCmd::FoldAll(true))),
            op("Desplegar todas las secciones", "", section(SectionCmd::FoldAll(false))),
            rule(),
            op("Cambiar el nombre…", "", section(SectionCmd::Rename)),
            op("Subir la sección", "", section(SectionCmd::Move(true))),
            op("Bajar la sección", "", section(SectionCmd::Move(false))),
            rule(),
            op("Quitar la sección sin sus diapositivas", "", section(SectionCmd::Remove)),
            op("Eliminar la sección y sus diapositivas", "", section(SectionCmd::Delete)),
        ])
    }
    pub(super) fn section_cmd(&mut self, c: SectionCmd) {
        match c {
            SectionCmd::Add | SectionCmd::Rename => {
                let new = c == SectionCmd::Add;
                let Some((i, name)) = self.with_slides(|v, _| {
                    v.leave_text();
                    v.leave_notes()?;
                    let i = if new { v.picked().first().copied().unwrap_or(0) } else { v.current };
                    let e = v.editor.as_ref().ok_or("no se puede editar")?;
                    if new && e.section_of(i).start == i && e.section_name(i).is_some() {
                        return Err("ahí ya empieza una sección".into());
                    }
                    if new {
                        return Ok((i, crate::lang::tr("Sección sin título").to_string()));
                    }
                    Ok((i, e.section_name(i).ok_or("esta diapositiva no está en ninguna sección")?.to_string()))
                }) else {
                    return;
                };
                self.open_dialog(Box::new(Name { i, new }), vec![(NAME, name)], NAME);
            }
            SectionCmd::Fold | SectionCmd::FoldAll(_) => {
                let Some(v) = self.slides() else { return };
                v.place_heads();
                if !v.extra.heads.iter().any(|h| c != SectionCmd::Fold || h.0 <= v.current) {
                    self.notify("aquí no hay ninguna sección");
                    return;
                }
                match c {
                    SectionCmd::FoldAll(true) => v.extra.folds.ids = v.section_ids().into_iter().collect(),
                    SectionCmd::FoldAll(false) => v.extra.folds.ids.clear(),
                    _ => v.fold(v.current),
                }
                v.show_thumbnail();
            }
            SectionCmd::Remove => {
                self.with_slides(|v, _| {
                    let i = v.current;
                    v.editor.as_mut().ok_or("no se puede editar")?.remove_section(i)
                });
            }
            SectionCmd::Move(up) => {
                self.with_slides(|v, _| {
                    v.leave_text();
                    v.leave_notes()?;
                    let i = v.current;
                    let at = v.editor.as_mut().ok_or("no se puede editar")?.move_section(i, up)?;
                    v.pick_section(at)
                });
            }
            SectionCmd::Delete => {
                let all = self.with_slides(|v, _| {
                    let i = v.current;
                    v.editor.as_ref().ok_or("no se puede editar")?.section_name(i).ok_or("esta diapositiva no está en ninguna sección")?;
                    v.pick_section(i)
                });
                if all.is_some() {
                    self.impress_op(Op::DeleteSlide);
                }
            }
        }
    }
}

struct Name {
    i: usize,
    new: bool,
}
impl Content for Name {
    fn title(&self) -> String {
        if self.new { "Sección nueva" } else { "Cambiar el nombre" }.into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label("Nombre".into()), Control::TextField { id: NAME, width: 300. }]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let name = d.text(NAME).trim().to_string();
        if name.is_empty() {
            return Err("falta el nombre".into());
        }
        let (i, new) = (self.i, self.new);
        app.with_slides(|v, _| {
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            if new { e.add_section(i, &name, crate::lang::tr("Sección predeterminada")) } else { e.rename_section(i, &name) }
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
#[path = "sections_tests.rs"]
mod tests;
