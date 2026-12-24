//! Master view: the masters and their layouts in the side panel, edited on the canvas like
//! slides (the editor treats them as pseudo-slides from `MASTER` on). Also the slide background
//! and the built-in designs (theme colours and fonts).
use super::more::Mode;
use super::*;
use presentation::animation::{Start, EMPHASIS};
use presentation::edit::{MasterKind, Background, MASTER};

/// Orders of the master view, the background and the designs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum OpP {
    BackgroundMenu,
    /// Any colour, a gradient or a pattern.
    BackgroundDialog,
    /// Own background colour; `None` takes the layout's or master's.
    Background(Option<u32>),
    BackgroundImage,
    /// The background of the slide in view, for every slide (through the master).
    BackgroundAll,
    /// Colours and letters of the theme.
    Colors,
    /// The gallery of designs.
    Designs,
    Theme(u8),
    /// Header and footer dialog.
    Footer,
    /// The slide goes on by itself after so many seconds (0: only on click).
    Progress(u8),
    /// The timing of the slide in view, for all.
    AdvanceAll,
    /// Every slide as a PNG file: asks for the first name.
    PngAll,
    /// Emphasis or motion path from `EMPHASIS`.
    Emphasis(u8),
    /// When the chosen shape's last effect starts: on click, with or after the previous one.
    Start(u8),
}
/// The menus at the end of the toolbar, in order, which go into "»" when the window is narrow.
pub(super) const TAIL_MENUS: [(&str, Op); 6] = [("Organizar", Op::ArrangeMenu), ("Diseño", Op::LayoutMenu), ("Animación", Op::AnimationMenu), ("Transición", Op::TransitionMenu), ("Presentación", Op::Extra(super::OpX::MenuShow)), ("Ver", Op::ViewMenu)];
pub(super) fn help(o: OpP) -> &'static str {
    match o {
        OpP::BackgroundMenu => "Fondo de la diapositiva",
        OpP::Colors => "Colores y fuentes de toda la presentación",
        OpP::Designs => "Diseño de toda la presentación, con sus colores, fuentes y patrón",
        _ => "",
    }
}
/// Emphasis, motion paths and, if the shape is animated, when its last effect starts.
pub(super) fn emphasis_options(without_effects: bool) -> Vec<bar::Choice> {
    let name = |n: &str, e: &presentation::animation::Effect| match e {
        presentation::animation::Effect::MotionPath(..) => crate::lang::tr(n).to_string(),
        _ => format!("{}: {}", crate::lang::tr("Énfasis"), crate::lang::tr(n)),
    };
    let mut v: Vec<bar::Choice> = EMPHASIS.iter().enumerate().map(|(k, (n, e))| op(name(n, e), "", Action::Impress(Op::Master(OpP::Emphasis(k as u8))))).collect();
    v.push(rule());
    if !without_effects {
        v.extend([("Empezar al hacer clic", 0), ("Empezar con la anterior", 1), ("Empezar después de la anterior", 2)].map(|(s, k)| op(s, "", Action::Impress(Op::Master(OpP::Start(k))))));
        v.push(rule());
    }
    v
}
/// Seconds offered for slides that go on by themselves.
const ADVANCES: [u8; 6] = [2, 5, 10, 15, 30, 60];
/// Background colours offered.
const BACKGROUNDS: [(&str, u32); 10] = [
    ("Blanco", 0xFFFFFF),
    ("Gris claro", 0xF2F2F2),
    ("Crema", 0xFBF6E9),
    ("Azul claro", 0xDDEBF7),
    ("Verde claro", 0xE2F0D9),
    ("Gris oscuro", 0x404040),
    ("Azul oscuro", 0x1F3864),
    ("Verde oscuro", 0x1E4D2B),
    ("Granate", 0x5C1A1A),
    ("Negro", 0x000000),
];
/// Height of the master view bar, where the notes go in the normal view.
pub(super) const MASTER_BAR_HEIGHT: f32 = 40.;

/// A row of the master panel: pseudo-slide and the box of its thumbnail.
struct Row {
    i: usize,
    bbox: [f32; 4],
    layout: bool,
}

impl SlidesView {
    pub(in crate::ui) fn in_master(&self) -> bool {
        self.extra.mode == Mode::Master
    }
    /// Keeps the current slide within the presentation; a master or layout stays as it is.
    pub(in crate::ui) fn clamp_scroll(&mut self) {
        if self.current < MASTER {
            self.current = self.current.min(self.num().saturating_sub(1));
        } else if self.editor.as_ref().is_some_and(|e| e.masters().get(self.current - MASTER).is_none_or(|m| m.class == MasterKind::Theme)) {
            // The one in view was undone.
            self.current = MASTER;
        }
    }
    /// Shows the master of the slide in view (its layout), to edit it.
    pub(super) fn enter_master(&mut self) -> Result<(), String> {
        if self.in_master() {
            return Ok(());
        }
        self.leave_notes()?;
        self.leave_text();
        let i = self.current.min(self.num().saturating_sub(1));
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        let k = e.master_of(i).ok_or("la presentación no tiene patrón")?;
        (self.extra.go_back, self.current, self.extra.mode) = (i, k, Mode::Master);
        self.sel.clear();
        self.gesture = Gesture::Nothing;
        Ok(())
    }
    /// Back to the slides, on the one that was in view.
    pub(in crate::ui) fn exit_master(&mut self) {
        if !self.in_master() {
            return;
        }
        self.leave_text();
        self.sel.clear();
        self.gesture = Gesture::Nothing;
        self.extra.mode = Mode::Normal;
        self.current = self.extra.go_back.min(self.num().saturating_sub(1));
    }
    /// Status bar text in the master view.
    pub(in crate::ui) fn master_status(&self) -> Option<String> {
        let k = self.current.checked_sub(MASTER)?;
        let x = self.editor.as_ref()?.masters().get(k)?;
        Some(match x.class {
            MasterKind::Master => trf!("Patrón: {}", x.name),
            _ => trf!("Diseño: {}", super::layout_name(&x.name)),
        })
    }
    /// Masters and layouts in the panel, with where each thumbnail goes.
    fn master_rows(&self) -> Vec<Row> {
        let Some(e) = &self.editor else { return vec![] };
        let s = self.position;
        let [x, y, w, _] = s.panel;
        let (mw, mh) = s.mini;
        let mut v = vec![];
        let mut ty = y + 10. - self.extra.master_scroll;
        for (k, p) in e.masters().iter().enumerate() {
            let layout = match p.class {
                MasterKind::Master => false,
                MasterKind::Layout => true,
                MasterKind::Theme => continue,
            };
            // Layouts hang from their master, smaller.
            let (tx, tw) = if layout { (x + 34., (mw - 16.).min(w - 44.)) } else { (x + 18., mw + 10.) };
            let th = tw * mh / mw.max(1.);
            v.push(Row { i: MASTER + k, bbox: [tx, ty, tw, th], layout });
            ty += th + 30.;
        }
        v
    }
    /// The panel of the master view: each master and its layouts with their names.
    pub(super) fn paint_master_panel(&mut self, l: &mut Canvas, painter: &mut Painter, f: &mut Fonts, e: f32, t: &Theme) {
        let s = self.position;
        let [x, y, w, h] = s.panel;
        l.rect(x * e, y * e, w * e, h * e, t.bar);
        l.rect((x + w) * e - 1., y * e, 1., h * e, t.line);
        let rows = self.master_rows();
        // Scrolled no further than the last row.
        let background = rows.last().map_or(0., |r| r.bbox[1] + r.bbox[3] + 30. + self.extra.master_scroll - y);
        self.extra.master_scroll = self.extra.master_scroll.min((background - h).max(0.)).max(0.);
        l.push_clip(x * e, y * e, w * e, h * e);
        let face = f.find("Carlito", false, false);
        let mut o = vec![];
        let names: Vec<String> = self.editor.as_ref().map(|ed| ed.masters().iter().map(|p| p.name.clone()).collect()).unwrap_or_default();
        for r in self.master_rows() {
            let [tx, ty, tw, th] = r.bbox;
            if ty > y + h || ty + th + 24. < y {
                continue;
            }
            let show = self.show(r.i);
            let (wp, hp) = ((tw * e).round() as usize, (th * e).round() as usize);
            let key = show ^ ((wp as u64) << 56);
            if !self.thumbnails.contains_key(&key) {
                if let Some(p) = self.master_page(r.i, f) {
                    self.keep_thumbnail(key, &p, (wp, hp), painter);
                }
            }
            let selected = r.i == self.current;
            if selected {
                l.rect((tx - 3.) * e, (ty - 3.) * e, (tw + 6.) * e, (th + 6.) * e, t.accent);
            } else {
                l.rect((tx - 1.) * e, (ty - 1.) * e, (tw + 2.) * e, (th + 2.) * e, t.line);
            }
            if let Some(m) = self.thumbnails.get(&key) {
                l.dump((tx * e).round() as i32, (ty * e).round() as i32, m.w, m.h, &m.px);
            }
            if r.layout {
                o.push(Command::Line { x0: x + 24., y0: ty - 22., x1: x + 24., y1: ty + th / 2., thickness: 1., color: t.line, dash: render::Dash::Solid });
                o.push(Command::Line { x0: x + 24., y0: ty + th / 2., x1: tx - 4., y1: ty + th / 2., thickness: 1., color: t.line, dash: render::Dash::Solid });
            }
            let n = names.get(r.i - MASTER).cloned().unwrap_or_default();
            // A name longer than the panel ends in dots.
            let room = x + w - tx - 6.;
            let mut shape = f.shape_text(&face, &n);
            let mut kept = n.chars().count().min(60);
            while shape.width * 12. > room && kept > 1 {
                kept -= 1;
                let s: String = n.chars().take(kept).collect();
                shape = f.shape_text(&face, &format!("{}…", s.trim_end()));
            }
            o.push(Command::Clip { x: tx, y: ty + th, w: room, h: 24. });
            o.push(Command::Text { x: tx, y: ty + th + 17., size: 12., color: if selected { t.accent } else { t.text }, shape, rotation: 0. });
            o.push(Command::EndClip);
        }
        painter.paint(l, &o, e, 0., 0.);
        l.pop_clip();
    }
    /// A master or layout drawn, for its thumbnail, with the prompts of its placeholders: without
    /// them those of a plain design are all blank.
    fn master_page(&mut self, i: usize, f: &mut Fonts) -> Option<Page> {
        let e = self.editor.as_mut()?;
        let (mut p, shapes) = catch_unwind(AssertUnwindSafe(|| e.draw(i, f))).ok()?.ok()?;
        p.commands.extend(shapes.into_iter().flat_map(|s| s.track));
        Some(p)
    }
    /// The master or layout under a point of the panel.
    fn master_at(&self, x: f32, y: f32) -> Option<usize> {
        if !inside(self.position.panel, x, y) {
            return None;
        }
        self.master_rows().into_iter().find(|r| y >= r.bbox[1] - 4. && y <= r.bbox[1] + r.bbox[3] + 26.).map(|r| r.i)
    }
    pub(super) fn go_to_master(&mut self, i: usize) {
        if i != self.current {
            self.leave_text();
            self.sel.clear();
            self.current = i;
        }
        // Its thumbnail in view.
        if let Some(r) = self.master_rows().into_iter().find(|r| r.i == i) {
            let p = self.position.panel;
            if r.bbox[1] < p[1] {
                self.extra.master_scroll -= p[1] - r.bbox[1] + 8.;
            } else if r.bbox[1] + r.bbox[3] + 26. > p[1] + p[3] {
                self.extra.master_scroll += r.bbox[1] + r.bbox[3] + 26. - p[1] - p[3];
            }
        }
    }
    /// The master or layout before or after the one in view.
    fn other_master(&mut self, d: i32) {
        let v: Vec<usize> = self.master_rows().iter().map(|r| r.i).collect();
        let k = v.iter().position(|i| *i == self.current).unwrap_or(0) as i64 + d as i64;
        if let Some(i) = v.get(k.clamp(0, v.len() as i64 - 1) as usize).copied() {
            self.go_to_master(i);
        }
    }
}

impl App {
    /// Writes every slide as `name-1.png`, `name-2.png`… next to the name chosen. True if it
    /// was asked for (instead of only the slide in view).
    pub(super) fn export_all(&mut self, path: &Path) -> bool {
        let Some(v) = self.slides() else { return false };
        if !std::mem::take(&mut v.extra.png_all) {
            return false;
        }
        let base = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        // The name proposed ends in the slide number: that goes.
        let base = base.rsplit_once('-').filter(|x| x.1.parse::<usize>().is_ok()).map_or(base.clone(), |x| x.0.to_string());
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return true };
        let n = v.num();
        let mut finished = 0;
        let mut failure = None;
        for i in 0..n {
            let Some(p) = v.page(i, fonts) else { continue };
            let h = ((super::more::PNG_WIDTH as f32 * p.height / p.width.max(1.)).round() as usize).clamp(1, 8000);
            let target = dir.join(format!("{base}-{}.png", i + 1));
            match super::more::save_png(&Map::from_page(&p, super::more::PNG_WIDTH, h, 0xFFFFFF, &mut self.painter), &target) {
                Ok(()) => finished += 1,
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
        }
        match failure {
            Some(e) => self.notify(trf!("No se ha exportado: {}", e)),
            None => self.notify(trf!("Exportadas {} diapositivas como {}-N.png", finished, base)),
        }
        true
    }
    /// The Transition menu's timings: on click, or by itself after some seconds.
    pub(super) fn advance_options(&mut self) -> Vec<bar::Choice> {
        let (current, click) = self.slides().and_then(|v| {
            let (i, e) = (v.current, v.editor.as_mut()?);
            Some((e.advance(i), e.by_click(i)))
        }).unwrap_or((None, true));
        let mark = |on: bool| if on { "✓ " } else { "     " };
        let mut v = vec![rule(), op(format!("{}{}", mark(current.is_none() && click), crate::lang::tr("Pasar al hacer clic")), "", Action::Impress(Op::Master(OpP::Progress(0))))];
        for s in ADVANCES {
            v.push(op(format!("{}{}", mark(current == Some(s as u32 * 1000)), trf!("Pasar sola a los {} s", s)), "", Action::Impress(Op::Master(OpP::Progress(s)))));
        }
        v.push(op("Este tiempo en todas", "", Action::Impress(Op::Master(OpP::AdvanceAll))));
        v
    }
    /// Named orders of RustyImpress for `--script` (`o:master`, `o:background:1F3864`, `o:theme:2`…).
    /// `None` if the name is not one of them.
    pub fn impress_cmd(&mut self, s: &str) -> Option<Option<WindowCommand>> {
        let (k, arg) = s.trim().split_once(':').unwrap_or((s.trim(), ""));
        let n = arg.parse::<u8>().unwrap_or(0);
        let o = match k {
            "normal" => Op::Mode(0),
            "clasificador" => Op::Mode(1),
            "patron" => Op::Mode(2),
            "fondo" => Op::Master(OpP::Background(u32::from_str_radix(arg, 16).ok())),
            "fondo-todas" => Op::Master(OpP::BackgroundAll),
            "tema" => Op::Master(OpP::Theme(n)),
            "menu-fondo" => Op::Master(OpP::BackgroundMenu),
            "menu-tema" => Op::Master(OpP::Colors),
            "disenos" => Op::Master(OpP::Designs),
            "menu-diseno" => Op::LayoutMenu,
            "pie" => Op::Master(OpP::Footer),
            "png-todas" => Op::Master(OpP::PngAll),
            _ => return self.views_cmd(k, arg),
        };
        self.slides()?;
        Some(self.impress_op(o))
    }
    fn views_cmd(&mut self, k: &str, a: &str) -> Option<Option<WindowCommand>> {
        self.orden_extra(k, a)
    }
    /// Orders of the master view, background and designs.
    pub(super) fn master_op(&mut self, o: OpP) -> Option<WindowCommand> {
        match o {
            OpP::BackgroundMenu => {
                if let Err(e) = self.prepare_slides() {
                    self.notify(e);
                    return None;
                }
                let current = self.slides().and_then(|v| {
                    let i = v.current;
                    v.editor.as_mut()?.background_color(i)
                });
                let mut v: Vec<bar::Choice> = BACKGROUNDS.iter().map(|(n, c)| op(format!("{}{}", if current == Some(*c) { "✓ " } else { "     " }, crate::lang::tr(n)), "", Action::Impress(Op::Master(OpP::Background(Some(*c)))))).collect();
                v.extend([rule(), op("Más colores y degradados…", "", Action::Impress(Op::Master(OpP::BackgroundDialog))), op("Imagen…", "", Action::Impress(Op::Master(OpP::BackgroundImage))), op("Sin fondo propio", "", Action::Impress(Op::Master(OpP::Background(None))))]);
                if !self.slides().is_some_and(|v| v.in_master()) {
                    v.extend([rule(), op(if self.is_current_drawing() { "Este fondo en todas las páginas" } else { "Este fondo en todas las diapositivas" }, "", Action::Impress(Op::Master(OpP::BackgroundAll)))]);
                }
                self.menu_op(Op::Master(OpP::BackgroundMenu), v);
            }
            OpP::Background(c) => {
                self.with_slides(|v, _| {
                    let i = v.current;
                    let f = c.map_or(Background::Inherited, Background::Color);
                    v.editor.as_mut().ok_or("no se puede editar")?.set_background(i, f)
                });
            }
            OpP::BackgroundDialog => self.open_background_dialog(),
            OpP::BackgroundImage => {
                if let Err(e) = self.prepare_slides() {
                    self.notify(e);
                    return None;
                }
                let v = self.slides()?;
                v.extra.background_image = true;
                return Some(WindowCommand::Image(self.tabs[self.current].id));
            }
            OpP::BackgroundAll => {
                self.with_slides(|v, _| {
                    let i = v.current;
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let f = match e.background_look(i) {
                        presentation::FillLook::Nothing | presentation::FillLook::Other => return Err("esta diapositiva no tiene un color de fondo propio".into()),
                        f => f,
                    };
                    background_on_all(e, i, Background::Fill(f))
                });
            }
            OpP::Colors => {
                self.open_colors();
            }
            OpP::Designs => self.open_designs(),
            OpP::Footer => self.open_footer(),
            OpP::Progress(s) => {
                let ms = (s > 0).then_some(s as u32 * 1000);
                self.with_slides(|v, _| {
                    let i = v.current;
                    v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                        e.set_advance(&[i], ms)?;
                        // «Al hacer clic» is what it says.
                        if ms.is_none() { e.set_by_click(&[i], true) } else { Ok(()) }
                    })
                });
            }
            OpP::AdvanceAll => {
                self.with_slides(|v, _| {
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let ms = e.advance(v.current);
                    let n = e.num();
                    e.set_advance(&(0..n).collect::<Vec<_>>(), ms)
                });
            }
            OpP::PngAll => {
                let o = self.request_image(false);
                if let Some(v) = self.slides() {
                    v.extra.png_all = o.is_some();
                }
                return o;
            }
            OpP::Emphasis(k) => {
                let ids = self.affected();
                let e = EMPHASIS[k as usize % EMPHASIS.len()].1;
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_effect(v.current, &ids, Some((e, false))));
            }
            OpP::Start(k) => {
                let Some(id) = self.affected().first().copied() else { return None };
                let start = [Start::Click, Start::WithPrevious, Start::AfterPrevious][k as usize % 3];
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_start(v.current, id, start));
            }
            OpP::Theme(k) => {
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_theme(k as usize));
            }
        }
        None
    }
    /// A picture chosen for the background (instead of inserting it). True if it was that.
    pub(super) fn background_image_from(&mut self, path: &Path) -> bool {
        let Some(v) = self.slides() else { return false };
        if !std::mem::take(&mut v.extra.background_image) {
            return false;
        }
        match crate::ui::pictures::from_file(path, &mut self.fonts).map(|p| (p.bytes, p.ext)) {
            Ok((b, ext)) => {
                self.with_slides(|v, _| {
                    let i = v.current;
                    v.editor.as_mut().ok_or("no se puede editar")?.set_background(i, Background::Image(b, ext.into()))
                });
            }
            Err(e) => self.notify(trf!("No se ha puesto el fondo: {}", e)),
        }
        true
    }
    /// Normal-view orders that make no sense on a master: what to say instead, if it is one.
    pub(super) fn outside_master(&mut self, o: Op) -> bool {
        if !self.slides().is_some_and(|v| v.in_master()) {
            return false;
        }
        let slide_level = matches!(o, Op::Master(OpP::Footer) | Op::NewSlideMenu | Op::New(_) | Op::Duplicate | Op::DeleteSlide | Op::Hide | Op::TransitionMenu | Op::Transition(_) | Op::TransitionAll | Op::Notes | Op::LayoutMenu | Op::Layout(_) | Op::AnimationMenu | Op::Effect(..));
        if slide_level {
            self.notify("Esto se hace en las diapositivas: cierra antes la vista de patrón");
        }
        slide_level
    }
    /// Mouse down in the master panel. None if the canvas should answer.
    pub(super) fn press_master(&mut self, x: f32, y: f32) -> Option<()> {
        let v = self.slides()?;
        if !inside(v.position.panel, x, y) {
            return None;
        }
        if let Some(i) = v.master_at(x, y) {
            v.go_to_master(i);
        }
        Some(())
    }
    pub(super) fn master_wheel(&mut self, dx: f64, dy: f64) {
        let (x, y) = self.mouse;
        let Some(v) = self.slides() else { return };
        if inside(v.position.panel, x, y) {
            v.extra.master_scroll = (v.extra.master_scroll + dy as f32).max(0.);
        } else if inside(v.position.canvas, x, y) {
            v.wheel_zoom(dx as f32, dy as f32);
        }
    }
    /// Keys of the master view when nothing is chosen. None if the normal view should answer.
    pub(super) fn master_key(&mut self, k: Key) -> Option<bool> {
        let v = self.slides()?;
        if v.text.is_some() || !v.sel.is_empty() {
            return None;
        }
        match k {
            Key::PageUp | Key::Up | Key::Left => v.other_master(-1),
            Key::PageDown | Key::Down | Key::Right => v.other_master(1),
            // One too many does not leave: what came next would go on a slide. Its button closes it.
            Key::Esc => {}
            _ => return None,
        }
        Some(true)
    }
    /// The bar under the canvas in the master view, where the notes go in the normal view.
    pub(super) fn master_bar(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some(v) = self.slides() else { return };
        let mut n = v.position.notes;
        let text = v.master_status().unwrap_or_default();
        let items = [("Fondo…", Action::Impress(Op::Master(OpP::BackgroundMenu))), ("Colores y fuentes…", Action::Impress(Op::Master(OpP::Colors))), ("Patrones…", super::deck::deck(super::deck::DeckCmd::MasterMenu))];
        let w = self.width("Cerrar vista de patrón", SIZE, false) + 28.;
        let all: f32 = items.iter().map(|b| self.width(b.0, SIZE, false) + 36.).sum::<f32>() + w + 20.;
        // In two rows when they do not fit in one, over some of the canvas if the bar is low.
        let two = all > n[2];
        if two && n[3] < 68. {
            n = [n[0], n[1] + n[3] - 68., n[2], 68.];
            self.areas.push((n, Action::Dialog(super::super::dialog::Act::Nothing)));
        }
        o.push(Command::Rect { x: n[0], y: n[1], w: n[2], h: n[3], color: t.bar });
        o.push(Command::Rect { x: n[0], y: n[1], w: n[2], h: 1., color: t.line });
        let mut my = n[1] + (n[3] - if two { 64. } else { 30. }) / 2.;
        let yc = if two { my + 34. } else { my };
        let (mut x, xc) = (n[0] + 10., n[0] + n[2] - w - 10.);
        for (s, a) in items {
            if two && my < yc && x + self.width(s, SIZE, false) + 28. > n[0] + n[2] {
                (x, my) = (n[0] + 10., yc);
            }
            x += self.dialog_button(o, s, x, my, false, a, t) + 8.;
        }
        self.dialog_button(o, "Cerrar vista de patrón", xc, yc, true, Action::Impress(Op::Mode(0)), t);
        if my < yc {
            x = n[0] + 2.;
        }
        self.raw_clipped(o, &text, x + 8., yc + 15., (xc - x - 16.).max(0.), SIZE, t.muted);
    }
}

/// Puts a background on the master of slide `i` and takes away every slide's own, as one step.
fn background_on_all(e: &mut Editor, i: usize, f: Background) -> Result<(), String> {
    let k = e.master_of(i).ok_or("la presentación no tiene patrón")?;
    let master = e.masters().get(k - MASTER).map(|p| MASTER + p.master).ok_or("la presentación no tiene patrón")?;
    e.group(|e| {
        e.set_background(master, f.clone())?;
        // The layouts and slides with a background of their own would hide it.
        let layouts: Vec<usize> = (0..e.masters().len()).filter(|j| e.masters()[*j].class == MasterKind::Layout && MASTER + e.masters()[*j].master == master).map(|j| MASTER + j).collect();
        for d in layouts {
            if e.has_background(d) {
                e.set_background(d, Background::Inherited)?;
            }
        }
        for j in 0..e.num() {
            if e.has_background(j) {
                e.set_background(j, Background::Inherited)?;
            }
        }
        Ok(())
    })
}
