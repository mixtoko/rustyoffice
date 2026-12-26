//! The list of the objects of a slide, to choose, hide and order them, also those under others;
//! and what is done with them from it or from their menu: another shape, one text of several, a
//! picture of them, their animation in others, and a colour taken from the slide.
use super::super::writer_layout::PANEL_WIDTH;
use super::stroke::{draw_export, draw_image};
use super::*;
use presentation::edit::{AnimationCopy, Object, ObjectKind};
use std::rc::Rc;

const HEIGHT: f32 = 28.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum ObjectCmd {
    /// Over the panel, where there is nothing to press.
    Nothing,
    /// Shows it or puts it away.
    Pane,
    /// The same with the panel of properties (`side_panel`).
    Properties,
    Pick(u32),
    Eye(u32),
    /// All of them seen, or none.
    All(bool),
    /// Which style the chosen ones have.
    Style,
    /// A new one with their look.
    NewStyle,
    ChangeShape,
    JoinTexts,
    ToPicture,
    CopyAnimation,
    PasteAnimation,
    /// The next click takes the colour there: for the area, or for the letters.
    Dropper(bool),
}
pub(in crate::ui) fn object(c: ObjectCmd) -> Action {
    objects::obj(objects::OpO::Object(c))
}
/// What the list was made of: slide, its version and the group entered.
type Seen = (usize, u64, Vec<u32>);
#[derive(Default)]
pub(in crate::ui) struct Objects {
    from: usize,
    seen: Option<(Seen, Rc<Vec<Object>>)>,
    animation: Option<AnimationCopy>,
    pub dropper: Option<bool>,
}

impl App {
    fn has_object_pane(&self) -> bool {
        self.object_pane && !self.writer_layout.checks() && matches!(self.view(), Some(View::Slides(v)) if matches!(v.extra.mode, Mode::Normal | Mode::Master))
    }
    pub(super) fn object_pane_cmd(&mut self, c: ObjectCmd) {
        match c {
            ObjectCmd::Nothing => {}
            ObjectCmd::Pane => {
                let on = !self.has_object_pane();
                self.object_pane = on;
                if on {
                    // There is room for one.
                    self.writer_layout.leave_check();
                    if let Err(e) = self.load_slides() {
                        self.notify(e);
                    }
                }
            }
            ObjectCmd::Properties => self.toggle_side_panel(),
            ObjectCmd::Pick(id) => {
                let several = self.mods.ctrl || self.mods.shift;
                let Some(v) = self.slides() else { return };
                v.leave_text();
                if !several {
                    v.sel = vec![id];
                } else if let Some(k) = v.sel.iter().position(|x| *x == id) {
                    v.sel.remove(k);
                } else {
                    v.sel.push(id);
                }
            }
            ObjectCmd::Eye(id) => {
                let Some(on) = self.listed().iter().find(|x| x.id == id).map(|x| !x.hidden) else { return };
                self.hide_objects(vec![id], on);
            }
            ObjectCmd::All(seen) => {
                let ids: Vec<u32> = self.listed().iter().filter(|x| x.hidden == seen).map(|x| x.id).collect();
                if !ids.is_empty() {
                    self.hide_objects(ids, !seen);
                }
            }
            ObjectCmd::Style => self.open_object_styles(false),
            ObjectCmd::NewStyle => self.open_object_styles(true),
            ObjectCmd::ChangeShape => self.change_shape(),
            ObjectCmd::JoinTexts => self.join_texts(),
            ObjectCmd::ToPicture => self.to_picture(),
            ObjectCmd::CopyAnimation => {
                let id = self.affected().first().copied();
                let Some(id) = id.filter(|_| self.load_slides().is_ok()) else { return self.notify("Elige antes un objeto") };
                let copy = self.slides().and_then(|v| v.editor.as_mut()?.copy_animation(v.current, id));
                let some = copy.is_some();
                if let Some(v) = self.slides().filter(|_| some) {
                    v.extra.objects.animation = copy;
                }
                self.notify(if some { "Animación copiada: elige otros objetos y pégala en ellos" } else { "Ese objeto no tiene animación" });
            }
            ObjectCmd::PasteAnimation => {
                let ids = self.affected();
                self.with_slides(|v, _| {
                    let a = v.extra.objects.animation.clone().ok_or("Copia antes la animación de otro objeto")?;
                    v.editor.as_mut().ok_or("no se puede editar")?.paste_animation(v.current, &ids, &a)
                });
            }
            ObjectCmd::Dropper(fill) => {
                if self.load_slides().is_err() || self.affected().is_empty() {
                    return self.notify("Elige antes un objeto");
                }
                self.picker.open = None;
                if let Some(v) = self.slides() {
                    v.extra.objects.dropper = Some(fill);
                }
                self.notify("Pulsa en la diapositiva el color que quieres; Esc para dejarlo");
            }
        }
        self.mark();
    }
    fn hide_objects(&mut self, ids: Vec<u32>, on: bool) {
        self.with_slides(|v, _| {
            v.leave_text();
            v.editor.as_mut().ok_or("no se puede editar")?.set_hidden(v.current, &ids, on)?;
            if on {
                v.sel.retain(|id| !ids.contains(id));
            }
            Ok(())
        });
    }
    /// The objects of the slide in view, the one in front first.
    fn listed(&mut self) -> Rc<Vec<Object>> {
        let Some(v) = self.slides() else { return Default::default() };
        let i = v.current;
        let Some(e) = v.editor.as_mut() else { return Default::default() };
        let key: Seen = (i, e.version(i), e.inside_of().map(|x| x.1.to_vec()).unwrap_or_default());
        match &v.extra.objects.seen {
            Some((k, list)) if *k == key => list.clone(),
            _ => {
                let list = Rc::new(e.objects(i));
                v.extra.objects.seen = Some((key, list.clone()));
                list
            }
        }
    }
    /// All the text boxes chosen in one, in the order they are read.
    fn join_texts(&mut self) {
        let ids = self.affected();
        self.with_slides(|v, f| {
            v.leave_text();
            let boxes: Vec<(u32, [f32; 4])> = v.shapes().iter().filter(|f| ids.contains(&f.id)).map(|f| (f.id, f.bbox)).collect();
            let id = v.editor.as_mut().ok_or("no se puede editar")?.join_texts(v.current, &boxes, f)?;
            v.sel = vec![id];
            Ok(())
        });
    }
    /// A picture of the chosen objects, as they are seen, in their place.
    fn to_picture(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let ids = self.affected();
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.leave_text();
        let i = v.current;
        let Some((p, shapes)) = v.editor.as_mut().and_then(|e| e.draw(i, &mut self.fonts).ok()) else { return };
        let corner = shapes.iter().filter(|f| ids.contains(&f.id)).map(draw_export::extent).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
        let (Some(b), Some(p)) = (corner, draw_export::crop(&p, &shapes, &ids)) else { return self.notify("Elige antes un objeto") };
        let (w, h) = draw_image::pixels((p.width, p.height), draw_image::Measure::Resolution(300.));
        let png = render::image_write::png(&draw_image::clear_pixels(&p, (w, h), &mut self.painter), w as u32, h as u32, image::ExtendedColorType::Rgba8);
        let Some(png) = png else { return self.notify("no se ha podido hacer") };
        // The room left around for wide lines is the same on every side.
        let (mx, my) = ((p.width - (b[2] - b[0])) / 2., (p.height - (b[3] - b[1])) / 2.);
        let place = [b[0] - mx, b[1] - my, p.width, p.height];
        let top = shapes.iter().rev().find(|f| ids.contains(&f.id)).map(|f| f.id);
        self.with_slides(|v, _| {
            let id = v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                // It says what they said, to who does not see it.
                let words = e.words_of(i, &ids);
                let id = e.insert_image(i, png, "png", w as u32, h as u32)?;
                if let Some([name, title, _]) = e.labels(i, id).filter(|_| !words.is_empty()) {
                    e.set_labels(i, id, &[name, title, words])?;
                }
                e.set_boxes(i, &[(id, place)])?;
                if let Some(top) = top {
                    e.z_beside(i, &[id], top, true)?;
                }
                e.delete_shapes(i, &ids)?;
                Ok(id)
            })?;
            v.sel = vec![id];
            Ok(())
        });
    }
    /// The click of the dropper, in points of the slide.
    pub(super) fn drop_color(&mut self, (x, y): (f32, f32)) {
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        let Some(fill) = v.extra.objects.dropper.take() else { return };
        let (i, (sw, sh)) = (v.current, v.sizes());
        if !(0. ..sw).contains(&x) || !(0. ..sh).contains(&y) {
            return;
        }
        let Some((p, _)) = v.editor.as_mut().and_then(|e| e.draw(i, &mut self.fonts).ok()) else { return };
        let (w, h) = ((sw.ceil() as usize).max(1), (sh.ceil() as usize).max(1));
        let m = Map::from_page(&p, w, h, 0xFFFFFF, &mut self.painter);
        let at = (y * h as f32 / sh) as usize * w + (x * w as f32 / sw) as usize;
        if let Some(c) = m.px.get(at) {
            self.make(Action::Color(fill, Some(c & 0xFFFFFF)));
        }
    }

    /// Before laying out the window: the list takes its room from the slide.
    pub(in crate::ui) fn reserve_objects(&mut self) {
        if self.has_object_pane() && self.content[2] > PANEL_WIDTH + 200. {
            self.content[2] -= PANEL_WIDTH;
        }
        self.reserve_side();
    }
    pub(in crate::ui) fn objects_wheel(&mut self, dy: f64) -> bool {
        let c = self.content;
        let r = [c[0] + c[2] + SCROLLBAR_WIDTH, c[1], PANEL_WIDTH, c[3] + 200.];
        if !self.has_object_pane() || !inside(r, self.mouse.0, self.mouse.1) {
            return self.side_wheel(dy);
        }
        let n = self.wheel.rows(("objects", 0), dy, 3);
        if let Some(v) = self.slides() {
            let from = &mut v.extra.objects.from;
            *from = (*from as i64 + n).max(0) as usize;
        }
        true
    }
    pub(in crate::ui) fn paint_objects(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let c = self.content;
        if !self.has_object_pane() || c[0] + c[2] + SCROLLBAR_WIDTH >= aw - 1. {
            return self.paint_side(o, aw, ah, t);
        }
        let c = [c[0] + c[2] + SCROLLBAR_WIDTH, c[1], PANEL_WIDTH, (ah - FOOTER_HEIGHT - c[1]).max(1.)];
        self.side_header(o, c, "Objetos", object(ObjectCmd::Nothing), object(ObjectCmd::Pane), t);
        let _ = self.load_slides();
        let x = c[0] + 6.;
        let mut y = c[1] + 34.;
        let half = (c[2] - 18.) / 2.;
        let buttons = |s: &mut App, o: &mut Vec<Command>, v: [(&str, Action); 2], y: f32| {
            for (k, (label, a)) in v.into_iter().enumerate() {
                s.button(o, label, x + k as f32 * (half + 6.), y, 26., a, t);
            }
        };
        buttons(self, o, [(super::super::menus::named("panel::Adelante"), objects::obj(objects::OpO::Step(true))), (super::super::menus::named("panel::Atrás"), objects::obj(objects::OpO::Step(false)))], y);
        y += 30.;
        buttons(self, o, [("Mostrar todo", object(ObjectCmd::All(true))), ("Ocultar todo", object(ObjectCmd::All(false)))], y);
        y += 34.;
        let list = self.listed();
        if list.is_empty() {
            self.raw_clipped(o, crate::lang::tr("Aquí no hay objetos"), x + 6., y + 12., c[2] - 24., 12., t.muted);
            return;
        }
        let chosen = self.affected();
        let fit = ((c[1] + c[3] - y) / HEIGHT).floor().max(1.) as usize;
        let Some(v) = self.slides() else { return };
        let from = v.extra.objects.from.min(list.len().saturating_sub(fit));
        v.extra.objects.from = from;
        for x in list.iter().skip(from).take(fit) {
            let r = [c[0] + 2., y, c[2] - 4., HEIGHT];
            let on = chosen.contains(&x.id);
            if on || inside(r, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: if on { t.active_header } else { t.over } });
            }
            self.areas.push((r, object(ObjectCmd::Pick(x.id))));
            let color = if x.hidden { t.muted } else { t.text };
            let said = if x.name.is_empty() { crate::lang::tr(kind_name(x.kind)) } else { &x.name };
            let room = c[2] - 50.;
            let wide = if x.text.is_empty() { room } else { room * 0.5 - 6. };
            self.raw_clipped(o, said, r[0] + 10., y + HEIGHT / 2., wide, 13., color);
            if !x.text.is_empty() {
                self.raw_clipped(o, &x.text, r[0] + 10. + room * 0.5, y + HEIGHT / 2., room * 0.5, 12., t.muted);
            }
            let q = [c[0] + c[2] - 30., y + 3., 24., 22.];
            if inside(q, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.line });
            }
            eye(o, q[0] + 12., q[1] + 11., !x.hidden, color);
            self.areas.push((q, object(ObjectCmd::Eye(x.id))));
            y += HEIGHT;
        }
    }
}
/// What an object without a name is called in the list.
fn kind_name(k: ObjectKind) -> &'static str {
    match k {
        ObjectKind::Text => "Cuadro de texto",
        ObjectKind::Shape => "Forma",
        ObjectKind::Line => "Línea",
        ObjectKind::Picture => "Imagen",
        ObjectKind::Table => "Tabla",
        ObjectKind::Chart => "Gráfico",
        ObjectKind::Group => "Grupo",
        ObjectKind::Other => "Objeto",
    }
}
/// An eye, crossed out when what it stands for is hidden.
fn eye(o: &mut Vec<Command>, x: f32, y: f32, open: bool, color: u32) {
    let mut line = |x0: f32, y0: f32, x1: f32, y1: f32| o.push(Command::Line { x0: x + x0, y0: y + y0, x1: x + x1, y1: y + y1, thickness: 1.2, color, dash: render::Dash::Solid });
    let lid: Vec<(f32, f32)> = (0..=8).map(|k| (k as f32 - 4.) * 1.8).map(|a| (a, 4.5 * (1. - (a / 7.2) * (a / 7.2)))).collect();
    for p in lid.windows(2) {
        line(p[0].0, p[0].1, p[1].0, p[1].1);
        line(p[0].0, -p[0].1, p[1].0, -p[1].1);
    }
    if !open {
        line(-6., 6., 6., -6.);
        return;
    }
    let ring: Vec<(f32, f32)> = (0..=8).map(|k| (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos()).map(|(s, c)| (1.8 * c, 1.8 * s)).collect();
    ring.windows(2).for_each(|p| line(p[0].0, p[0].1, p[1].0, p[1].1));
}

#[cfg(test)]
#[path = "object_pane_tests.rs"]
mod tests;
