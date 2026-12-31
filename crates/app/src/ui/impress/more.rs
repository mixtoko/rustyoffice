//! More of the slide editor: zoom, the animation, layout and view menus, groups, rotation,
//! table rows and columns, find and replace, and exporting a slide or page as PNG or SVG.
use super::object_pane::{object, ObjectCmd};
use super::*;
use presentation::animation::{Animation, EFFECTS};
use presentation::edit::{Match, Table};
use presentation::{CellView, TextView};

/// What the editing area shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum Mode {
    #[default]
    Normal,
    /// Every slide as a grid of thumbnails, to reorder them.
    Sorter,
    /// The masters and their layouts, edited like slides.
    Master,
    /// Titles and main text of every slide as editable lines.
    Outline,
    /// The slide and its notes on a page.
    NotesPage,
}

/// Slide, which of its texts and where in it.
type TextPlace = (usize, usize, BodyPos);

/// State of the features in this module, kept together so the view stays small.
#[derive(Default)]
pub(in crate::ui) struct Extra {
    /// The effect that the tab of the animations says things of.
    pub one_effect: super::at_hand::Effects,
    /// The transition of the slide in view, as last read.
    pub coming: Option<super::at_hand::Read>,
    /// The layouts, as the menu last opened shows them.
    pub(super) layouts: Vec<super::layout_menu::Sample>,
    /// Another view was painted last, without the panel of the normal one.
    pub panel_away: bool,
    /// Zoom over "fit to window"; `None` is fit.
    pub zoom: Option<f32>,
    /// Scroll of a zoomed slide, in screen points.
    pub scroll_off: (f32, f32),
    /// Scale that fits the slide in its area, from the last placing.
    pub fitting: f32,
    pub mode: Mode,
    pub tone: super::tone::Tone,
    pub matches: Vec<Match>,
    pub which: usize,
    /// While what to look for is typed: the place from where, and the one that shows what was found.
    pub sought: Option<(TextPlace, TextPlace)>,
    /// Cell a table menu acts on when not writing in one.
    pub menu_cell: Option<(usize, usize)>,
    /// Effects of the slide in view, by its version.
    pub effects: Option<(usize, u64, Vec<(u32, usize, bool)>)>,
    /// Its motion paths, the same way.
    pub motions: Option<(usize, u64, Vec<(u32, presentation::anim::path::Path)>)>,
    pub grid: super::sorter::Grid,
    /// Proportions of the cells of the thumbnails.
    pub ratio: super::page_sizes::Ratio,
    /// The slide to go back to when the master view closes.
    pub go_back: usize,
    /// Scroll of the master view's panel.
    pub master_scroll: f32,
    /// The next picture chosen is the background, not a new shape.
    pub background_image: bool,
    /// A sound was asked for by a dialog: the chooser still has to open (`true`) or already has.
    pub sound: Option<bool>,
    /// A dialog asked for a file to link to, and its chooser still has to open.
    pub link_file: bool,
    /// The gallery asks for a folder.
    pub art_folder: bool,
    /// The dialog of designs asked for a presentation: only for these slides, if it says them.
    pub design_file: Option<Option<Vec<usize>>>,
    pub design_only: Option<Vec<usize>>,
    /// The motion path being drawn is for this shape, and for this effect if it already has one.
    pub path: Option<(u32, Option<usize>)>,
    pub pens: super::pen_tool::Pens,
    /// Several shapes are aligned with the page, and not one with another.
    pub to_page: bool,
    pub outline: super::outline::OutlineView,
    pub media: super::media_view::MediaCache,
    /// Videos being read in another thread, to be inserted.
    pub bringing: usize,
    /// Where the headings of the sections go in the panel.
    pub heads: Vec<(usize, String)>,
    pub folds: super::sections::Folds,
    /// Slides picked with Ctrl or Shift in the sorter or the panel (with the current one).
    pub picked: Vec<usize>,
    /// Where a Shift click range starts.
    pub anchor: usize,
    /// A plain click on one of several picked slides: if it is not dragged, only it stays.
    pub pick_one: bool,
    /// The speaker notes in view, wrapped.
    pub notes_rows: super::rich::Cache,
    /// The shape the next drag draws (`place_shape`).
    pub place: Option<place_shape::Shape>,
    /// Format for the letters typed next in the notes, and where: slide, start and end so far.
    pub notes_pending: ((usize, usize, usize), Vec<TextFormat>),
    /// The picture being cropped with the mouse.
    pub crop: Option<u32>,
    /// The keys are for something else than the text that is open.
    pub elsewhere: bool,
    /// Shift, Alt and Ctrl during a drag.
    pub mods: Mods,
    /// A shape just added with Ctrl: if it is dragged, it is the one copied.
    pub added: Option<u32>,
    /// A shape clicked with Shift or Ctrl that was already chosen: if it is not dragged, it is left out.
    pub unpick: Option<u32>,
    /// A text box just drawn, its slide and the step it was: left empty, it goes away.
    pub fresh: Option<(usize, u32, Option<u64>)>,
    /// A picture to export, chosen in its dialog.
    pub export: Option<super::stroke::draw_image::Job>,
    /// The same, of the show.
    pub film: Option<super::film_dialog::Chosen>,
    /// Pages that go to files of their own.
    pub pages_out: Option<super::page_files::PagesOut>,
    /// Another presentation that is being compared with this one.
    pub comparing: Option<super::versus::Comparing>,
    /// Shapes the next picture chosen will fill.
    pub fill_picture: Vec<u32>,
    /// The dialog of the area wants that picture: still to be asked for, or waiting.
    pub fill_ask: Option<bool>,
    /// The shapes that go in front of, or behind, the next one clicked.
    pub beside: Option<(Vec<u32>, bool)>,
    pub objects: super::object_pane::Objects,
    /// The rulers of a presentation; a drawing has its own say.
    pub rulers: bool,
    pub last_copy: Option<super::arrange::LastCopy>,
    /// The notes as they were given to the editor the last time, and what the last change was.
    pub notes_sight: super::notes_text::NotesSight,
    pub notes_seen: (TextField, Option<crate::typed_past::Made>),
    /// Cells of a table chosen by dragging.
    pub cells: Option<super::cells::ChosenCells>,
    /// The curve being drawn, or whose points are shown.
    pub curves: super::curve_edit::Curves,
    /// The picture asked for takes the place of this one.
    pub change_picture: Option<u32>,
    pub snaps: super::stroke::draw_snap::Snaps,
    /// The slide as images while dragging.
    pub drag: Option<super::drag_cache::DragCache>,
    /// Without them, to compare.
    #[cfg(test)]
    pub no_images: bool,
}

/// The smallest zoom and the largest one.
const ZOOM: [f32; 2] = [0.25, 4.];
/// Pixels of a point at its real size: 96 in an inch.
const REAL: f32 = 96. / 72.;
/// Width of an exported slide, in pixels.
pub(super) const PNG_WIDTH: usize = 1920;

impl SlidesView {
    /// 1 is its real size, as in PowerPoint and in the other programs of the suite.
    pub(in crate::ui) fn zoom(&self) -> f32 {
        self.extra.zoom.unwrap_or(if self.extra.fitting > 0. { self.extra.fitting / REAL } else { 1. })
    }
    /// Whether it is as large as the window lets.
    pub(in crate::ui) fn fits(&self) -> bool {
        self.extra.zoom.is_none()
    }
    pub(in crate::ui) fn fit_window(&mut self) {
        self.extra.zoom = None;
        self.extra.scroll_off = (0., 0.);
    }
    pub(in crate::ui) fn set_zoom(&mut self, z: f32) {
        let fit = self.extra.fitting / REAL;
        if (z - fit).abs() < 0.001 {
            return self.fit_window();
        }
        // One that fits outside of them can still be made larger and smaller.
        self.extra.zoom = Some(z.clamp(if fit > 0. { fit.min(ZOOM[0]) } else { ZOOM[0] }, fit.max(ZOOM[1])));
    }
    pub(in crate::ui) fn fit_width(&mut self) {
        let (sw, _) = self.sizes();
        if sw > 0. {
            self.set_zoom((self.position.canvas[2] - 40.) / sw / REAL);
        }
    }
    /// The zoom and the scroll that show that part of the page, whole and centred.
    pub(super) fn zoom_to(&mut self, [x0, y0, x1, y1]: [f32; 4]) {
        let (kfit, l) = (self.extra.fitting, self.position.canvas);
        if kfit <= 0. {
            return;
        }
        self.set_zoom(((l[2] - 60.) / (x1 - x0).max(1.)).min((l[3] - 60.) / (y1 - y0).max(1.)) / REAL);
        let k = REAL * self.zoom();
        self.extra.scroll_off = (20. + (x0 + x1) / 2. * k - l[2] / 2., 18. + (y0 + y1) / 2. * k - l[3] / 2.);
        self.place(kfit);
    }
    /// Zoom that keeps the point under the mouse (if it is over the slide) where it is.
    pub(in crate::ui) fn set_zoom_at(&mut self, z: f32, mouse: (f32, f32)) {
        let kfit = self.extra.fitting;
        if kfit <= 0. {
            return self.set_zoom(z);
        }
        // Several steps may come before the next paint: place the slide as it is now.
        self.place(kfit);
        let s = self.position;
        self.set_zoom(z);
        let l = s.canvas;
        if self.extra.zoom.is_some() && inside(l, mouse.0, mouse.1) {
            let p = ((mouse.0 - s.ox) / s.k.max(0.01), (mouse.1 - s.oy) / s.k.max(0.01));
            let k = REAL * self.zoom();
            // `place` puts the slide at margin minus scroll: the scroll that leaves `p` there.
            self.extra.scroll_off = (l[0] + 20. - (mouse.0 - p.0 * k), l[1] + 18. - (mouse.1 - p.1 * k));
        }
        self.place(kfit);
    }
    /// Scrolls a slide bigger than its area. Returns false if it fits.
    pub(in crate::ui) fn wheel_zoom(&mut self, dx: f32, dy: f32) -> bool {
        let (sw, sh) = self.sizes();
        let s = self.position;
        let (w, h) = (sw * s.k + 40., sh * s.k + 36.);
        if w <= s.canvas[2] + 0.5 && h <= s.canvas[3] + 0.5 {
            return false;
        }
        let d = &mut self.extra.scroll_off;
        d.0 = (d.0 + dx).clamp(0., (w - s.canvas[2]).max(0.));
        d.1 = (d.1 + dy).clamp(0., (h - s.canvas[3]).max(0.));
        true
    }
    /// Places the slide in its area, zoomed and scrolled. `k` is the fitting scale.
    pub(super) fn place(&mut self, k: f32) {
        let (sw, sh) = self.sizes();
        self.extra.fitting = k;
        let k = REAL * self.zoom();
        let s = &mut self.position;
        s.k = k.max(0.01);
        let l = s.canvas;
        let (w, h) = (sw * s.k, sh * s.k);
        let d = &mut self.extra.scroll_off;
        let axis = |x0: f32, width: f32, side: f32, margin: f32, d: &mut f32| {
            if side + margin <= width {
                *d = 0.;
                (x0 + (width - side) / 2.).round()
            } else {
                *d = d.clamp(0., side + margin - width);
                (x0 + margin / 2. - *d).round()
            }
        };
        s.ox = axis(l[0], l[2], w, 40., &mut d.0);
        s.oy = axis(l[1], l[3], h, 36., &mut d.1);
    }
    /// Text view of a body: the shape's own or one of its table cells.
    pub(in crate::ui) fn tv_of(&self, shape: u32, body: u32) -> Option<&TextView> {
        let f = self.shape(shape)?;
        match &f.text {
            Some(t) if t.body == body || f.cells.is_empty() => Some(t),
            _ => f.cells.iter().find(|c| c.text.body == body).map(|c| &c.text).or(f.text.as_ref()),
        }
    }
    /// Where the cursor is, as the results of a search are ordered.
    fn text_place(&mut self) -> TextPlace {
        let slide = self.current;
        if let Some(c) = &self.notes_field {
            let before = &c.text[..c.cur.min(c.anchor)];
            return (slide, usize::MAX, BodyPos { p: before.matches('\n').count(), i: before.len() - before.rfind('\n').map_or(0, |i| i + 1) });
        }
        let bodies = self.editor.as_mut().map(|e| e.bodies_in_order(slide)).unwrap_or_default();
        match (&self.text, self.sel.first()) {
            (Some(t), _) => (slide, bodies.iter().position(|b| b.1 == t.body).unwrap_or(0), t.range().0),
            (None, Some(id)) => (slide, bodies.iter().position(|b| b.0 == *id).unwrap_or(0), BodyPos::default()),
            _ => (slide, 0, BodyPos::default()),
        }
    }
    fn first_match_from(&mut self, from: TextPlace) -> usize {
        let bodies = self.editor.as_mut().map(|e| e.bodies_in_order(from.0)).unwrap_or_default();
        let after = |h: &Match| {
            let rank = match h.body {
                Match::NOTES => usize::MAX,
                // Those of the diagrams come after the others.
                _ if h.art => bodies.len(),
                b => bodies.iter().position(|x| x.1 == b).unwrap_or(0),
            };
            h.slide > from.0 || h.slide == from.0 && (rank, h.from) >= (from.1, from.2)
        };
        self.extra.matches.iter().position(after).unwrap_or(0)
    }
    /// The result in turn was already what is selected when it was looked for.
    pub(in crate::ui) fn was_on_match(&mut self) -> bool {
        let (Some((from, now)), Some(h)) = (self.extra.sought, self.extra.matches.get(self.extra.which)) else { return false };
        from == now && self.text.as_ref().is_some_and(|t| t.body == h.body && t.range() == (h.from, h.until))
    }
    /// Text view of what is being written in.
    pub(in crate::ui) fn current_text_view(&self) -> Option<&TextView> {
        let t = self.text.as_ref()?;
        self.tv_of(t.shape, t.body)
    }
    /// Table cell under a point of the slide.
    pub(in crate::ui) fn cell_at(&self, id: u32, sx: f32, sy: f32) -> Option<&CellView> {
        let f = self.shape(id)?;
        let (sx, sy) = paint::rotate((sx, sy), f, -f.rotation);
        let far = |c: &&CellView| {
            let [x, y, w, h] = c.bbox;
            (x - sx).max(sx - x - w).max(0.) + (y - sy).max(sy - y - h).max(0.)
        };
        f.cells.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
    }
    /// Cell being written in, as row and column.
    pub(in crate::ui) fn current_cell(&self) -> Option<(usize, usize)> {
        let t = self.text.as_ref()?;
        self.shape(t.shape)?.cells.iter().find(|c| c.text.body == t.body).map(|c| (c.row, c.col))
    }
    /// Starts writing in a table cell.
    pub(in crate::ui) fn write_cell(&mut self, id: u32, body: u32, pos: BodyPos) {
        self.sel = vec![id];
        self.text = Some(InText { shape: id, body, cur: pos, anchor: pos, pending: vec![], x: None });
    }
    /// Effects of each shape on the slide in view: id, click and whether it is an exit.
    pub(in crate::ui) fn visible_effects(&mut self) -> &[(u32, usize, bool)] {
        let (i, show) = (self.current, self.show(self.current));
        if self.extra.effects.as_ref().is_none_or(|x| x.0 != i || x.1 != show) {
            let v = match &mut self.editor {
                Some(e) => e.effects(i).into_iter().enumerate().flat_map(|(k, p)| p.into_iter().map(move |a: Animation| (a.id, k, a.output))).collect(),
                None => vec![],
            };
            self.extra.effects = Some((i, show, v));
        }
        self.extra.effects.as_ref().map_or(&[], |x| &x.2)
    }
}

impl App {
    /// Orders of this module; true if it was one of them.
    pub(super) fn extra_op(&mut self, o: Op) -> bool {
        match o {
            Op::AnimationMenu => self.animation_menu(),
            Op::Effect(k, output) => {
                let ids = self.affected();
                if ids.is_empty() {
                    self.notify("Elige una forma para animarla");
                    return true;
                }
                let e = (k != REMOVE).then(|| (EFFECTS[k as usize % EFFECTS.len()].1, output));
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.animate(v.current, &ids, e));
            }
            Op::Group => {
                self.with_slides(|v, _| {
                    v.leave_text();
                    let bboxes: Vec<(u32, [f32; 4])> = v.sel.iter().filter_map(|id| v.shape(*id).map(|f| (*id, f.bbox))).collect();
                    let g = v.editor.as_mut().ok_or("no se puede editar")?.group_shapes(v.current, &bboxes)?;
                    v.sel = vec![g];
                    Ok(())
                });
            }
            Op::Ungroup => {
                self.with_slides(|v, _| {
                    v.leave_text();
                    if v.sel.is_empty() {
                        return Err("elige un grupo".into());
                    }
                    let (i, groups) = (v.current, v.sel.clone());
                    let mut loose = vec![];
                    // Every selected group, as one step to undo.
                    v.editor.as_mut().ok_or("no se puede editar")?.at_once(|e| {
                        for id in &groups {
                            // What is not a group stays as it is, beside those that are.
                            if groups.len() > 1 && !e.is_group(i, *id) {
                                loose.push(*id);
                                continue;
                            }
                            loose.extend(e.ungroup(i, *id)?);
                        }
                        if groups.len() > 1 && loose == groups { Err("no es un grupo".into()) } else { Ok(()) }
                    })?;
                    v.sel = loose;
                    Ok(())
                });
            }
            Op::Rotate(d) => {
                if self.turn_together(d as f32) {
                    return true;
                }
                let ids = self.affected();
                self.with_slides(|v, _| {
                    let g: Vec<(u32, [f32; 4], f32)> = ids.iter().filter_map(|id| v.shape(*id)).map(|f| (f.id, f.bbox, f.rotation + d as f32)).collect();
                    v.editor.as_mut().ok_or("no se puede editar")?.rotate_shapes(v.current, &g)
                });
            }
            Op::LayoutMenu => {
                if let Err(e) = self.prepare_slides() {
                    self.notify(e);
                    return true;
                }
                self.draw_layouts();
                let Some(v) = self.slides() else { return true };
                let i = v.current;
                let Some(e) = v.editor.as_mut() else { return true };
                let current = e.layout_of(i);
                let mut o2: Vec<bar::Choice> = e.layouts().into_iter().take(40).enumerate().map(|(k, n)| op(format!("{}{}", if current == Some(k) { "✓ " } else { "     " }, super::layout_name(&n)), "", Action::Impress(Op::Layout(k as u8)))).collect();
                o2.extend([
                    rule(),
                    op("Diseños de diapositiva…", "", Action::Impress(Op::Master(super::OpP::Designs))),
                    op("Fondo…", "", Action::Impress(Op::Master(super::OpP::BackgroundMenu))),
                    op("Colores y fuentes…", "", Action::Impress(Op::Master(super::OpP::Colors))),
                    op("Propiedades de la diapositiva…", "", super::deck::deck(super::deck::DeckCmd::Properties)),
                    op("Editar el patrón", "", Action::Impress(Op::Mode(2))),
                ]);
                self.menu_op(o, o2);
            }
            Op::Layout(k) => {
                self.with_slides(|v, f| {
                    v.leave_text();
                    v.sel.clear();
                    let slides = v.picked();
                    v.editor.as_mut().ok_or("no se puede editar")?.change_layouts(&slides, k as usize, f)
                });
            }
            Op::ViewMenu => {
                let mode = self.slides().map(|v| v.extra.mode).unwrap_or_default();
                let mark = |m: Mode, s: &str| format!("{}{}", if m == mode { "✓ " } else { "     " }, crate::lang::tr(s));
                let mut v = vec![
                    op(mark(Mode::Normal, "Normal"), "", Action::Impress(Op::Mode(0))),
                    op(mark(Mode::Sorter, "Clasificador de diapositivas"), "", Action::Impress(Op::Mode(1))),
                    op(mark(Mode::Master, "Patrón de diapositivas"), "", Action::Impress(Op::Mode(2))),
                    op(mark(Mode::Outline, "Esquema"), "", Action::Impress(Op::Mode(3))),
                    op(mark(Mode::NotesPage, "Página de notas"), "", Action::Impress(Op::Mode(4))),
                    op("Patrón de notas…", "", super::deck::deck(super::deck::DeckCmd::NotesMaster)),
                    op("Patrón de documentos…", "", super::deck::deck(super::deck::DeckCmd::HandoutMaster)),
                    rule(),
                    op("Rejilla y guías…", "", super::objects::obj(super::objects::OpO::Snap(super::stroke::draw_snap::SnapCmd::Menu))),
                    op("Acercar", "Ctrl++", Action::Zoom(1)),
                    op("Alejar", "Ctrl+−", Action::Zoom(-1)),
                    op("Ajustar a la ventana", "Ctrl+0", Action::Zoom(0)),
                    op("Ver de cerca lo elegido", "", Action::Impress(Op::Drawing(super::OpD::Tool(super::stroke::draw_cmds::DrawCmd::ZoomSelection)))),
                ];
                if mode == Mode::Normal || mode == Mode::Master {
                    let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
                    let (rulers, pane) = (self.slides().is_some_and(|v| v.shows_rulers()), self.object_pane);
                    let side = self.has_side_panel();
                    v.splice(7..7, [op(mark(rulers, "Reglas"), "Ctrl+Mayús+R", Action::Impress(Op::Drawing(super::OpD::Tool(super::stroke::draw_cmds::DrawCmd::Rulers)))), op(mark(side, "Panel de propiedades"), "Ctrl+F5", object(ObjectCmd::Properties)), op(mark(pane, "Panel de objetos"), "Alt+F10", object(ObjectCmd::Pane))]);
                }
                v.extend(self.view_options());
                self.menu_op(o, v);
            }
            Op::Tone(t) => self.see_in(t),
            Op::Mode(m) => {
                let mode = [Mode::Normal, Mode::Sorter, Mode::Master, Mode::Outline, Mode::NotesPage][m as usize % 5];
                if matches!(mode, Mode::Master | Mode::Outline) {
                    if let Err(e) = self.prepare_slides() {
                        self.notify(e);
                        return true;
                    }
                }
                let Some(v) = self.slides() else { return true };
                if let Err(e) = v.leave_notes() {
                    self.notify(e);
                    return true;
                }
                let Some(v) = self.slides() else { return true };
                v.exit_master();
                v.leave_text();
                v.sel.clear();
                v.gesture = Gesture::Nothing;
                if mode == Mode::Master {
                    if let Err(e) = v.enter_master() {
                        self.notify(e);
                    }
                } else {
                    v.extra.mode = mode;
                }
            }
            Op::Table(k) => self.slides_table(k),
            _ => return false,
        }
        true
    }
    fn animation_menu(&mut self) {
        let ids = self.affected();
        let current: Vec<(u32, usize, bool)> = self.slides().map(|v| v.visible_effects().to_vec()).unwrap_or_default();
        let has = |s: bool| ids.first().and_then(|id| current.iter().find(|a| a.0 == *id && a.2 == s)).is_some();
        let panel = op("Panel de animación…", "", Action::Impress(Op::Extra(super::OpX::AnimationPane)));
        let see = op("Ver los efectos aquí", "", Action::Impress(Op::Extra(super::OpX::SeeEffects)));
        let more = op("Más efectos…", "", Action::Impress(Op::Extra(super::OpX::AddEffect)));
        let path = op("Dibujar trayectoria", "", Action::Impress(Op::Extra(super::OpX::DrawPath)));
        if ids.is_empty() {
            // Without a shape chosen there is only the list of the slide's effects.
            self.menu_op(Op::AnimationMenu, vec![see, panel]);
            return;
        }
        let mut v: Vec<bar::Choice> = vec![];
        for output in [false, true] {
            let pre = if output { "Salida" } else { "Entrada" };
            v.extend(EFFECTS.iter().enumerate().map(|(k, (n, _))| op(format!("{}: {}", crate::lang::tr(pre), crate::lang::tr(n)), "", Action::Impress(Op::Effect(k as u8, output)))));
            v.push(rule());
        }
        v.extend(super::master::emphasis_options(!current.iter().any(|a| ids.contains(&a.0))));
        let at = v.iter().position(|x| x.order == Some(Action::Impress(Op::Master(super::OpP::Start(0))))).unwrap_or(v.len()) - 1;
        v.splice(at..at, [path, more]);
        let built = self.slides().and_then(|v| v.editor.as_mut()?.by_paragraphs(v.current, *ids.first()?));
        if let Some(on) = built {
            v.splice(0..0, [op(if on { "Hacer aparecer el texto de una vez" } else { "Hacer aparecer el texto párrafo a párrafo" }, "", Action::Impress(Op::Extra(super::OpX::ByParagraphs(!on)))), rule()]);
        }
        if has(false) || has(true) || current.iter().any(|a| ids.contains(&a.0)) {
            v.push(op("Quitar animación", "", Action::Impress(Op::Effect(REMOVE, false))));
        } else {
            v.pop();
        }
        v.extend([rule(), op("Copiar la animación", "", object(ObjectCmd::CopyAnimation)), op("Pegar la animación", "", object(ObjectCmd::PasteAnimation)), see, panel]);
        // The one it has is marked, here and in the gallery.
        let now = self.effect_at_hand().and_then(|(_, e, _)| Some((e.effect?, e.output)));
        for c in &mut v {
            let of = match c.order {
                Some(Action::Impress(Op::Effect(k, output))) if k != REMOVE => EFFECTS.get(k as usize).map(|e| (e.1, output)),
                Some(Action::Impress(Op::Master(super::OpP::Emphasis(k)))) => presentation::animation::EMPHASIS.get(k as usize).map(|e| (e.1, false)),
                _ => continue,
            };
            let on = now.zip(of).is_some_and(|(a, b)| a.1 == b.1 && super::animation_pane::same(a.0, b.0));
            c.text = format!("{}{}", if on { "✓ " } else { bar::NO_MARK }, c.text);
        }
        self.menu_op(Op::AnimationMenu, v);
    }
    /// Adds or removes a row or column of the table being edited.
    fn slides_table(&mut self, k: u8) {
        let Some(v) = self.slides() else { return };
        let cell = v.current_cell().or(v.extra.menu_cell);
        let id = v.text.as_ref().map(|t| t.shape).or(v.sel.first().copied());
        let (Some((f, c)), Some(id)) = (cell, id) else {
            self.notify("Pulsa antes en una celda de la tabla");
            return;
        };
        // Several cells chosen, or a merged one: as many rows or columns as they take.
        let (f, c) = match v.table_target() {
            Some((_, g)) => ((g.row, g.last_row), (g.col, g.last_col)),
            None => ((f, f), (c, c)),
        };
        let (rows, n, action) = match k {
            0 => (true, f, Table::Before),
            1 => (true, f, Table::Behind),
            2 => (true, f, Table::Remove),
            3 => (false, c, Table::Before),
            4 => (false, c, Table::Behind),
            _ => (false, c, Table::Remove),
        };
        self.with_slides(|v, f| {
            let writing = v.text.clone().zip(cell);
            v.leave_text();
            v.sel = vec![id];
            v.editor.as_mut().ok_or("no se puede editar")?.table_lines(v.current, id, rows, n, action)?;
            // It goes on in the same cell, or what is typed next would go to the first one.
            v.ensure(f);
            if let Some((t, (row, col))) = writing {
                let cells = v.shape(id).map_or(&[][..], |s| &s.cells);
                let same = cells.iter().find(|c| c.text.body == t.body).map(|c| (c.text.body, t.cur));
                // Its row or column went away: in the one that took its place.
                let near = || cells.iter().min_by_key(|c| c.row.abs_diff(row) + c.col.abs_diff(col)).map(|c| (c.text.body, BodyPos::default()));
                if let Some((body, at)) = same.or_else(near) {
                    v.write_cell(id, body, at);
                }
            }
            Ok(())
        });
    }
    /// Options for a table, in its right-click menu.
    pub(super) fn table_options(&self) -> Vec<bar::Choice> {
        let t = |k: u8| Action::Impress(Op::Table(k));
        vec![op("Insertar fila encima", "", t(0)), op("Insertar fila debajo", "", t(1)), op("Insertar columna a la izquierda", "", t(3)), op("Insertar columna a la derecha", "", t(4)), op("Eliminar fila", "", t(2)), op("Eliminar columna", "", t(5))]
    }
    /// Tab in a table cell: the next one, or a new row after the last.
    pub(super) fn tab_in_table(&mut self, back: bool) -> bool {
        let Some(v) = self.slides() else { return false };
        let Some(t) = v.text.clone() else { return false };
        let Some(f) = v.shape(t.shape) else { return false };
        if f.cells.is_empty() {
            return false;
        }
        let k = f.cells.iter().position(|c| c.text.body == t.body).unwrap_or(0);
        let n = f.cells.len();
        if !back && k + 1 == n {
            let row = f.cells[k].row;
            self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.table(v.current, t.shape, true, row, Table::Behind));
            let fonts = &mut self.fonts;
            let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return true };
            v.ensure(fonts);
            if let Some(c) = v.shape(t.shape).and_then(|f| f.cells.get(k + 1)).map(|c| c.text.body) {
                v.write_cell(t.shape, c, BodyPos::default());
            }
            return true;
        }
        let j = if back { (k + n - 1) % n } else { k + 1 };
        let c = f.cells[j].text.body;
        let end = v.editor.as_mut().map(|e| e.text_end(v.current, c)).unwrap_or_default();
        v.write_cell(t.shape, c, end);
        if let Some(x) = &mut v.text {
            x.anchor = BodyPos::default();
        }
        true
    }

    // ---------- Find and replace ----------

    pub(in crate::ui) fn find_slides(&mut self, s: &str) {
        let Some(v) = self.slides() else { return };
        v.extra.matches.clear();
        v.extra.which = 0;
        if s.is_empty() && self.shared.format.empty() {
            return;
        }
        if self.prepare_slides().is_err() {
            return;
        }
        let master = self.master_of(s);
        let found = self.match_slides(master);
        let Some(v) = self.slides() else { return };
        v.extra.matches = found;
        // The first one from the cursor on: a longer text, from where the first letter was.
        let now = v.text_place();
        let from = v.extra.sought.filter(|s| s.1 == now).map_or(now, |s| s.0);
        v.extra.which = v.first_match_from(from);
        self.show_match();
        if let Some(v) = self.slides() {
            v.extra.sought = Some((from, v.text_place()));
        }
    }
    fn match_slides(&mut self, master: Option<search::Pattern>) -> Vec<Match> {
        let Some(p) = master else { return vec![] };
        let Some(v) = self.slides() else { return vec![] };
        v.sync_notes();
        let drawing = v.is_drawing();
        let Some(mut found) = v.editor.as_mut().map(|e| e.find_pattern(&p)) else { return vec![] };
        // The pages of a drawing have none to see.
        found.retain(|m| m.body != Match::NOTES || !drawing);
        self.slides_with_format(found, &p)
    }
    /// After a change: the results again, without moving.
    pub(in crate::ui) fn find_again_slides(&mut self, s: &str) {
        let master = self.master_of(s);
        let found = self.match_slides(master);
        let Some(v) = self.slides() else { return };
        v.extra.matches = found;
        v.extra.which = v.extra.which.min(v.extra.matches.len().saturating_sub(1));
    }
    pub(in crate::ui) fn next_slides_match(&mut self, d: i32) {
        // The text may have changed since the search.
        let s = self.query.as_ref().map(|b| b.text.clone()).unwrap_or_default();
        self.find_again_slides(&s);
        let Some(v) = self.slides() else { return };
        v.extra.sought = None;
        let n = v.extra.matches.len();
        if n == 0 {
            return;
        }
        v.extra.which = (v.extra.which as i64 + d as i64).rem_euclid(n as i64) as usize;
        self.show_match();
    }
    /// Goes to the slide of the current result and selects it.
    fn show_match(&mut self) {
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        let Some(h) = v.extra.matches.get(v.extra.which).cloned() else { return };
        if v.extra.mode != Mode::Normal {
            v.extra.mode = Mode::Normal;
        }
        v.extra.picked.clear();
        let notes = h.body == Match::NOTES;
        let ready = v.leave_notes().and_then(|_| v.go_to(h.slide)).and_then(|_| match &mut v.editor {
            Some(e) if notes => {
                e.leave_groups();
                Ok(())
            }
            Some(e) => e.reach(h.slide, h.shape),
            None => Ok(()),
        });
        if let Err(e) = ready {
            self.notify(e);
            return;
        }
        if notes {
            v.leave_text();
            v.sel.clear();
            v.without_notes = false;
            let mut c = TextField::new(&v.notes_of(h.slide));
            let line: usize = c.text.split('\n').take(h.from.p).map(|l| l.len() + 1).sum();
            c.set(line + h.from.i, false);
            c.set(line + h.until.i, true);
            v.extra.notes_seen = (c.clone(), None);
            v.notes_field = Some(c);
            return;
        }
        v.ensure(fonts);
        if h.fixed || h.art {
            v.leave_text();
            v.sel = vec![h.shape];
            return;
        }
        v.write_cell(h.shape, h.body, h.until);
        if let Some(t) = &mut v.text {
            t.anchor = h.from;
        }
    }
    pub(in crate::ui) fn slides_replace(&mut self, by: &str, look: &search::Format, all: bool) {
        let s = self.query.as_ref().map(|b| b.text.clone()).unwrap_or_default();
        self.find_again_slides(&s);
        let Some(v) = self.slides() else { return };
        let h: Vec<Match> = if all { v.extra.matches.clone() } else { v.extra.matches.get(v.extra.which).cloned().into_iter().collect() };
        if h.is_empty() {
            return;
        }
        // What an equation says is not changed: on to the next one.
        if !all && h[0].kept() {
            self.next_slides_match(1);
            return self.notify("no se puede editar");
        }
        let Some(master) = self.master_of(&s) else { return };
        let Some(n) = self.with_slides(|v, _| {
            v.leave_text();
            v.leave_notes()?;
            v.editor.as_mut().ok_or("no se puede editar")?.replace_look(&h, &master, by, look)
        }) else {
            return;
        };
        let s = self.query.as_ref().map(|b| b.text.clone()).unwrap_or_default();
        self.find_again_slides(&s);
        if all {
            self.notify(if n == 1 { "1 cambio".into() } else { trf!("{} cambios", n) });
        } else {
            // One that only took a look is still a result: on to the next.
            if let Some(x) = self.slides().map(|v| &mut v.extra).filter(|x| x.matches.get(x.which) == h.first()) {
                x.which = (x.which + 1) % x.matches.len();
            }
            self.show_match();
        }
    }

    // ---------- PNG and SVG ----------

    /// The save dialog for the slide or page in view as an image.
    pub(super) fn request_image(&mut self, svg: bool) -> Option<WindowCommand> {
        let p = self.tabs.get(self.current)?;
        let View::Slides(v) = &p.view else { return None };
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0);
        let folder = p.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        Some(WindowCommand::SaveAs { id: p.id, name: format!("{base}-{}.{}", v.current + 1, if svg { "svg" } else { "png" }), folder, pdf: false, purpose: SavePurpose::Export(if svg { "svg" } else { "png" }) })
    }
    /// Draws the slide or page in view and writes it as PNG, or as SVG if the name says so.
    /// A copy: the document stays as it was.
    pub(in crate::ui) fn export_image(&mut self, path: PathBuf) -> Option<WindowCommand> {
        if self.export_job(&path) || self.export_selection(&path) {
            return None;
        }
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
        let (i, drawing) = (v.current, v.is_drawing());
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (sw, sh) = v.sizes();
        let Some(p) = v.page(i, fonts) else { return None };
        let h = ((PNG_WIDTH as f32 * sh / sw.max(1.)).round() as usize).clamp(1, 8000);
        let r = save_page(&p, (PNG_WIDTH, h), &path, &mut self.painter);
        match r {
            Ok(()) => self.notify(if drawing { trf!("Exportada la página {} a {}", i + 1, name) } else { trf!("Exportada la diapositiva {} a {}", i + 1, name) }),
            Err(e) => self.notify(trf!("No se ha exportado: {}", e)),
        }
        None
    }
}

/// Effect index that removes the animation.
pub(super) const REMOVE: u8 = 255;
/// The effects a shape may come in with, by their number and name.
pub(in crate::ui) fn entrance_names() -> impl Iterator<Item = (u8, String)> {
    EFFECTS.iter().enumerate().map(|(k, (n, _))| (k as u8, format!("{}: {}", crate::lang::tr("Entrada"), crate::lang::tr(n))))
}

/// The page as a picture, of the kind that the name says: a vector one, or one of that many pixels.
pub(in crate::ui) fn save_page(p: &Page, (w, h): (usize, usize), path: &Path, painter: &mut Painter) -> Result<(), String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return ooxml::save_atomic(path, super::svg::from_page(p).as_bytes()).map_err(|e| e.to_string());
    }
    save_png(&Map::from_page(p, w, h, 0xFFFFFF, painter), path)
}
pub(super) fn save_png(m: &Map, path: &Path) -> Result<(), String> {
    super::stroke::draw_image::save(m, path, 90)
}
