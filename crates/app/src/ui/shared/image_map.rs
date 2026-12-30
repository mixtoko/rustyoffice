//! «Mapa de imagen…»: the areas of a picture that lead somewhere, drawn over it. The picture is the
//! one of the frame, before being turned or mirrored: that is where the areas are kept.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use ooxml::image_map::{Area, ImageMap, Zone, MAX_AREAS, MAX_POINTS};
use std::cell::RefCell;
use std::rc::Rc;

/// The picture in the dialog, the only thing there that is dragged.
pub(in crate::ui) const BOARD: u8 = 1;
const LIST: u8 = 2;
const RECT: u8 = 3;
const CIRCLE: u8 = 4;
const POLYGON: u8 = 5;
const REMOVE: u8 = 6;
const ADDRESS: u8 = 7;
const TITLE: u8 = 8;
const ON: u8 = 9;
/// Room for the picture, and how near something has to be to hold it.
const ROOM: (f32, f32) = (520., 230.);
const NEAR: f32 = 7.;
/// Places of one line of a brush.
const LONGEST: usize = 5_000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Tool {
    Choose,
    Rect,
    Circle,
    Polygon,
    /// A place of the picture, whose colour is wanted (`recolor`).
    Pick,
    /// Lines are drawn over it (`cut_out`), of that colour and thickness.
    Brush(u32, f32),
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Grip {
    /// The whole area, from where it was last.
    Move([f32; 2]),
    /// One of its corners.
    Corner(usize),
    /// A new one, from the corner where it started.
    New([f32; 2]),
}
/// What is drawn and dragged. Places go from 0 to 1 of the picture.
pub(in crate::ui) struct Board {
    pub data: Arc<Vec<u8>>,
    /// The last place pressed with `Tool::Pick`, of the picture without its crop.
    pub picked: Option<[f32; 2]>,
    clip: [f32; 4],
    /// Size it is seen in.
    pub size: (f32, f32),
    /// Where it was painted.
    pub place: Rect,
    map: ImageMap,
    chosen: Option<usize>,
    /// The one whose address and title are in the fields.
    shown: Option<usize>,
    tool: Tool,
    grip: Option<Grip>,
    /// Whether there was a list and something chosen when the mouse was pressed: the dialog does not
    /// change its size, which would move the picture, until it is let go.
    before: (bool, bool),
    /// Corners of the polygon that is being drawn, or places a brush goes through.
    draft: Vec<[f32; 2]>,
    /// There is one area, always: what is drawn takes its place.
    only: bool,
    /// The lines drawn with a brush, with its colour and thickness, until what they do is seen.
    pub lines: Vec<(Vec<[f32; 2]>, u32, f32)>,
    /// Nobody has asked for the last of them yet.
    drawn: bool,
    /// Rectangles that are there and are not changed, and which of them matters.
    pub marks: Vec<([f32; 4], bool)>,
}
impl Board {
    /// A page, no larger than `room`, and a rectangle in it to draw again or move.
    pub fn to_place(data: Vec<u8>, size: (f32, f32), room: (f32, f32), place: [f32; 4]) -> Board {
        let b = Board::to_see(data, size, room);
        Board { tool: Tool::Choose, map: ImageMap(vec![Area::new(Zone::Rect(place), "")]), chosen: Some(0), only: true, ..b }
    }
    /// That rectangle: left, top, width and height.
    pub fn placed(&self) -> Option<[f32; 4]> {
        match self.map.0.first()?.zone {
            Zone::Rect(c) => Some(c),
            _ => None,
        }
    }
    /// Something that is only seen, no larger than `room`.
    pub fn to_see(data: Vec<u8>, size: (f32, f32), room: (f32, f32)) -> Board {
        let k = (room.0 / size.0.max(1.)).min(room.1 / size.1.max(1.));
        Board { size: (size.0 * k, size.1 * k), ..Board::to_pick(data, [0.; 4], size) }
    }
    /// The last line drawn, the first time it is asked for.
    pub fn fresh(&mut self) -> Option<(Vec<[f32; 2]>, u32, f32)> {
        if std::mem::take(&mut self.drawn) { self.lines.last().cloned() } else { None }
    }
    pub fn set_brush(&mut self, color: u32, thickness: f32) {
        self.tool = Tool::Brush(color, thickness);
    }
    pub fn to_pick(data: Vec<u8>, clip: [f32; 4], size: (f32, f32)) -> Board {
        Board { tool: Tool::Pick, ..Board::new(data, clip, size, ImageMap::default()) }
    }
    fn new(data: Vec<u8>, clip: [f32; 4], size: (f32, f32), map: ImageMap) -> Board {
        let k = (ROOM.0 / size.0.max(1.)).min(ROOM.1 / size.1.max(1.));
        let size = ((size.0 * k).max(8.), (size.1 * k).max(8.));
        Board { data: Arc::new(data), picked: None, clip, size, place: [0.; 4], chosen: (!map.0.is_empty()).then_some(0), map, shown: None, tool: Tool::Choose, grip: None, before: (false, false), draft: vec![], only: false, lines: vec![], drawn: false, marks: vec![] }
    }
    fn at(&self, x: f32, y: f32) -> [f32; 2] {
        let c = self.place;
        [((x - c[0]) / c[2].max(1.)).clamp(0., 1.), ((y - c[1]) / c[3].max(1.)).clamp(0., 1.)]
    }
    fn close(&self, a: [f32; 2], b: [f32; 2]) -> bool {
        ((a[0] - b[0]) * self.size.0).hypot((a[1] - b[1]) * self.size.1) <= NEAR
    }
    /// Corners an area is changed by.
    fn corners(&self, z: &Zone) -> Vec<[f32; 2]> {
        match z {
            Zone::Rect([x, y, w, h]) => vec![[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]],
            Zone::Circle([x, y, r]) => vec![[x + r, *y]],
            Zone::Polygon(p) => p.clone(),
        }
    }
    /// Whether the list and the fields are there.
    fn parts(&self) -> (bool, bool) {
        if self.grip.is_some() { self.before } else { (!self.map.0.is_empty(), self.chosen.is_some()) }
    }
    fn hit(&self, p: [f32; 2]) -> Option<usize> {
        let inside = |a: &Area| {
            let v = a.outline(1., 1.);
            // A circle is round where it is seen, not from 0 to 1.
            if let Zone::Circle([x, y, r]) = a.zone {
                return ((p[0] - x) * self.size.0).hypot((p[1] - y) * self.size.1) <= r * self.size.0;
            }
            v.iter().zip(v.iter().cycle().skip(1)).filter(|(a, b)| (a[1] <= p[1]) != (b[1] <= p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])).count() % 2 == 1
        };
        self.map.0.iter().position(inside)
    }
    fn add(&mut self, z: Zone) {
        if self.only {
            self.map.0.clear();
        }
        // A new one goes over those there were.
        self.map.0.insert(0, Area::new(z, ""));
        self.shown = self.shown.map(|k| k + 1);
        (self.chosen, self.tool) = (Some(0), Tool::Choose);
    }
    /// A press of the mouse; whether what is chosen may have changed.
    pub fn press(&mut self, x: f32, y: f32, times: u32) {
        let p = self.at(x, y);
        self.grip = None;
        self.before = (!self.map.0.is_empty(), self.chosen.is_some());
        match self.tool {
            Tool::Brush(..) => self.draft = vec![p],
            Tool::Pick => {
                let c = self.clip;
                self.picked = Some([c[0] + p[0] * (1. - c[0] - c[2]), c[1] + p[1] * (1. - c[1] - c[3])]);
            }
            Tool::Polygon => {
                let closes = self.draft.len() > 2 && (times > 1 || self.close(self.draft[0], p) || self.draft.len() >= MAX_POINTS);
                if closes {
                    let z = std::mem::take(&mut self.draft);
                    self.add(Zone::Polygon(z));
                } else if self.draft.last().is_none_or(|q| !self.close(*q, p)) {
                    self.draft.push(p);
                }
            }
            Tool::Choose => {
                let held = self.chosen.and_then(|k| self.corners(&self.map.0.get(k)?.zone).iter().position(|c| self.close(*c, p)));
                if let Some(k) = held {
                    self.grip = Some(Grip::Corner(k));
                    return;
                }
                let hit = self.hit(p);
                if self.only && hit.is_none() {
                    (self.tool, self.grip) = (Tool::Rect, Some(Grip::New(p)));
                    return;
                }
                self.chosen = hit;
                self.grip = self.chosen.map(|_| Grip::Move(p));
            }
            _ => self.grip = Some(Grip::New(p)),
        }
    }
    pub fn drag(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        if let Tool::Brush(..) = self.tool {
            // A step of a pixel or two is enough.
            let far = self.draft.last().is_some_and(|q| ((q[0] - p[0]) * self.size.0).hypot((q[1] - p[1]) * self.size.1) >= 1.5);
            if far && self.draft.len() < LONGEST {
                self.draft.push(p);
            }
            return;
        }
        let ratio = self.size.1 / self.size.0;
        let radius = |c: [f32; 2]| (p[0] - c[0]).hypot((p[1] - c[1]) * ratio);
        let between = |a: [f32; 2]| Zone::Rect([a[0].min(p[0]), a[1].min(p[1]), (a[0] - p[0]).abs(), (a[1] - p[1]).abs()]);
        match self.grip {
            Some(Grip::New(a)) => {
                if self.tool != Tool::Choose {
                    if self.close(a, p) {
                        return;
                    }
                    let z = if self.tool == Tool::Circle { Zone::Circle([a[0], a[1], radius(a)]) } else { between(a) };
                    self.add(z);
                    return;
                }
                if let Some(z) = self.map.0.first_mut().map(|a| &mut a.zone) {
                    *z = if matches!(z, Zone::Circle(_)) { Zone::Circle([a[0], a[1], radius(a).max(0.005)]) } else { between(a) };
                }
            }
            Some(Grip::Corner(k)) => {
                let Some(z) = self.chosen.and_then(|i| self.map.0.get_mut(i)).map(|a| &mut a.zone) else { return };
                match z {
                    Zone::Rect([x, y, w, h]) => {
                        // The opposite one stays.
                        let a = [if k == 0 || k == 3 { *x + *w } else { *x }, if k < 2 { *y + *h } else { *y }];
                        *z = between(a);
                        // Past it, another corner is held.
                        self.grip = Some(Grip::Corner(match (p[0] > a[0], p[1] > a[1]) {
                            (false, false) => 0,
                            (true, false) => 1,
                            (true, true) => 2,
                            (false, true) => 3,
                        }));
                    }
                    Zone::Circle([x, y, r]) => *r = radius([*x, *y]).max(0.005),
                    Zone::Polygon(v) => {
                        if let Some(c) = v.get_mut(k) {
                            *c = p;
                        }
                    }
                }
            }
            Some(Grip::Move(a)) => {
                let Some(z) = self.chosen.and_then(|i| self.map.0.get_mut(i)).map(|a| &mut a.zone) else { return };
                let (dx, dy) = (p[0] - a[0], p[1] - a[1]);
                match z {
                    Zone::Rect([x, y, ..]) | Zone::Circle([x, y, _]) => (*x, *y) = (*x + dx, *y + dy),
                    Zone::Polygon(v) => v.iter_mut().for_each(|c| *c = [c[0] + dx, c[1] + dy]),
                }
                self.grip = Some(Grip::Move(p));
            }
            None => {}
        }
    }
    pub fn release(&mut self) {
        self.grip = None;
        if self.only {
            self.tool = Tool::Choose;
            if let Some(Zone::Rect([x, y, w, h])) = self.map.0.first_mut().map(|a| &mut a.zone) {
                (*w, *h) = (w.clamp(0.005, 1.), h.clamp(0.005, 1.));
                (*x, *y) = (x.clamp(0., 1. - *w), y.clamp(0., 1. - *h));
            }
        }
        if let Tool::Brush(color, thickness) = self.tool {
            let line = std::mem::take(&mut self.draft);
            if !line.is_empty() {
                self.lines.push((line, color, thickness));
                self.drawn = true;
            }
            return;
        }
        // One flattened to nothing could not be reached again.
        if let Some(Zone::Rect([_, _, w, h])) = self.chosen.and_then(|k| self.map.0.get_mut(k)).map(|a| &mut a.zone) {
            (*w, *h) = (w.max(0.005), h.max(0.005));
        }
    }
    fn paint(&mut self, o: &mut Vec<Command>, c: Rect, accent: u32) {
        self.place = c;
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
        o.push(Command::Image { x: c[0], y: c[1], w: c[2], h: c[3], data: self.data.clone(), clip: self.clip });
        o.push(Command::Clip { x: c[0], y: c[1], w: c[2], h: c[3] });
        let put = |p: &[f32; 2]| (c[0] + p[0] * c[2], c[1] + p[1] * c[3]);
        let line = |o: &mut Vec<Command>, v: &[(f32, f32)], closed: bool, color: u32| {
            let n = if closed { v.len() } else { v.len().saturating_sub(1) };
            for i in 0..n {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                // Light under dark: it is seen over any picture.
                for (thickness, color) in [(3., 0xFFFFFF), (1.2, color)] {
                    o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness, color, dash: render::Dash::Solid });
                }
            }
        };
        for ([x, y, w, h], this) in &self.marks {
            let v = [[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]].map(|p| put(&p));
            line(o, &v, true, if *this { accent } else { 0x808080 });
        }
        for (i, a) in self.map.0.iter().enumerate().rev() {
            let v: Vec<(f32, f32)> = a.outline(c[2], c[3]).iter().map(|p| (c[0] + p[0], c[1] + p[1])).collect();
            let now = self.chosen == Some(i);
            line(o, &v, true, if now { accent } else { 0x404040 });
            if now {
                for (x, y) in self.corners(&a.zone).iter().take(200).map(put) {
                    o.push(Command::Rect { x: x - 4., y: y - 4., w: 8., h: 8., color: accent });
                    o.push(Command::Rect { x: x - 3., y: y - 3., w: 6., h: 6., color: 0xFFFFFF });
                }
            }
        }
        if let Tool::Brush(color, thickness) = self.tool {
            let now = (!self.draft.is_empty()).then_some((&self.draft, color, thickness));
            for (line, color, thickness) in self.lines.iter().map(|l| (&l.0, l.1, l.2)).chain(now) {
                stroke(o, &line.iter().map(put).collect::<Vec<_>>(), color, thickness);
            }
            o.push(Command::EndClip);
            return;
        }
        let v: Vec<(f32, f32)> = self.draft.iter().map(put).collect();
        line(o, &v, false, accent);
        for (x, y) in &v {
            o.push(Command::Rect { x: x - 3., y: y - 3., w: 6., h: 6., color: accent });
        }
        o.push(Command::EndClip);
    }
}

/// A thick line with round ends and corners.
fn stroke(o: &mut Vec<Command>, v: &[(f32, f32)], color: u32, thickness: f32) {
    for (i, (x, y)) in v.iter().enumerate() {
        let points = (0..10).map(|k| (k as f32 * std::f32::consts::TAU / 10.).sin_cos()).map(|(s, c)| (x + c * thickness / 2., y + s * thickness / 2.)).collect();
        o.push(Command::Polygon { points, color });
        if let Some((x1, y1)) = v.get(i + 1) {
            o.push(Command::Line { x0: *x, y0: *y, x1: *x1, y1: *y1, thickness, color, dash: render::Dash::Solid });
        }
    }
}

/// The picture whose map is changed: that of a document or that of a slide.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Word(u32),
    Slide(usize, u32),
}

/// What a picture of a text or a slide has: its bytes, its crop, the size of its box and its map.
type Seen = (Place, Vec<u8>, [f32; 4], (f32, f32), ImageMap);

impl App {
    fn mapped_picture(&mut self) -> Option<Seen> {
        let id = self.selected_object_id();
        match self.tabs.get_mut(self.current).map(|p| &mut p.view)? {
            View::Word(v) if v.slides.is_none() => {
                let id = id?;
                let (i, map) = v.with_editor(|e| Some((e.object_info(id)?, e.image_map(id)?)))??;
                let (data, _) = v.with_editor_mut(|e| e.image_data(id))??;
                Some((Place::Word(id), data, i.clip, (i.width, i.height), map))
            }
            View::Slides(v) => {
                let ([id], i) = (&v.sel[..], v.current) else { return None };
                let id = *id;
                let f = v.shape(id)?;
                let (size, clip) = ((f.bbox[2], f.bbox[3]), f.look.crop?);
                let e = v.editor.as_mut()?;
                let map = e.image_map(i, id)?;
                Some((Place::Slide(i, id), e.image_data(i, id)?.0, clip, size, map))
            }
            _ => None,
        }
    }
    pub(in crate::ui) fn image_map_choice() -> bar::Choice {
        op("Mapa de imagen…", "", Action::Shared(Cmd::ImageMap))
    }
    pub(super) fn open_image_map(&mut self) {
        if matches!(self.view(), Some(View::Slides(_))) {
            if let Err(e) = self.prepare_slides() {
                return self.notify(e);
            }
        }
        let Some((place, data, clip, size, map)) = self.mapped_picture() else { return self.notify("Elige antes una imagen") };
        let was = map.clone();
        let slides = matches!(place, Place::Slide(..));
        let board = Rc::new(RefCell::new(Board::new(data, clip, size, map)));
        let z = Zones { place, slides, was, board: board.clone() };
        self.shared.board = Some(board);
        let fields = z.fields();
        let focus = if z.board.borrow().shown.is_some() { ADDRESS } else { RECT };
        self.open_dialog(Box::new(z), fields, focus);
    }
    /// The picture of a dialog, where it goes.
    pub(in crate::ui) fn paint_board(&mut self, o: &mut Vec<Command>, b: &RefCell<Board>, (x, y): (f32, f32), t: &Theme) {
        let mut b = b.borrow_mut();
        let c = [x, y, b.size.0, b.size.1];
        b.paint(o, c, t.accent);
        o.extend(render::frame(x, y, c[2], c[3], 1., t.line));
        self.areas.push((c, Action::Dialog(Act::Board)));
    }
    /// A press over it. The dialog hears of it when it is over.
    pub(in crate::ui) fn board_press(&mut self, a: Option<Action>, x: f32, y: f32, times: u32) -> bool {
        if a != Some(Action::Dialog(Act::Board)) || self.menu.is_some() {
            return false;
        }
        let Some(b) = self.shared.board.clone() else { return false };
        b.borrow_mut().press(x, y, times);
        self.dialog_action(Act::Button(BOARD));
        true
    }
    pub(in crate::ui) fn board_drag(&mut self, x: f32, y: f32) {
        if let Some(b) = &self.shared.board {
            b.borrow_mut().drag(x, y);
        }
    }
    pub(in crate::ui) fn board_release(&mut self) {
        if let Some(b) = &self.shared.board {
            b.borrow_mut().release();
        }
        self.dialog_action(Act::Button(BOARD));
    }
}

struct Zones {
    place: Place,
    slides: bool,
    was: ImageMap,
    board: Rc<RefCell<Board>>,
}
impl Zones {
    fn fields(&self) -> Vec<(u8, String)> {
        let mut b = self.board.borrow_mut();
        b.shown = b.chosen;
        let a = b.chosen.and_then(|k| b.map.0.get(k));
        vec![(ADDRESS, a.map_or(String::new(), |a| a.href.clone())), (TITLE, a.map_or(String::new(), |a| a.title.clone()))]
    }
    /// What is written goes to its area.
    fn keep(&self, d: &Dialog) {
        let mut b = self.board.borrow_mut();
        let shown = b.shown;
        if let Some(a) = shown.and_then(|k| b.map.0.get_mut(k)) {
            (a.href, a.title) = (d.text(ADDRESS).trim().to_string(), d.text(TITLE).trim().to_string());
        }
    }
    fn show(&self, d: &mut Dialog) {
        for (id, s) in self.fields() {
            d.set(id, &s);
        }
    }
}
impl Content for Zones {
    fn title(&self) -> String {
        "Mapa de imagen".into()
    }
    fn width(&self) -> f32 {
        552.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let b = self.board.borrow();
        let mark = |t: Tool, s: &str| if b.tool == t { format!("✓ {}", crate::lang::tr(s)) } else { s.to_string() };
        let button = |id, text: String| Control::Button { id, text };
        let name = |(i, a): (usize, &Area)| {
            let href = if b.shown == Some(i) { d.text(ADDRESS) } else { &a.href };
            let kind = crate::lang::tr(match a.zone {
                Zone::Rect(_) => "Rectángulo",
                Zone::Circle(_) => "Círculo",
                Zone::Polygon(_) => "Polígono",
            });
            if href.is_empty() { kind.to_string() } else { format!("{kind}: {href}") }
        };
        let mut buttons = vec![button(RECT, mark(Tool::Rect, "Rectángulo")), button(CIRCLE, mark(Tool::Circle, "Círculo")), button(POLYGON, mark(Tool::Polygon, "Polígono"))];
        let (list, fields) = b.parts();
        if fields {
            buttons.push(button(REMOVE, "Quitar".into()));
        }
        let help = match b.tool {
            Tool::Choose => "Elige una forma para dibujar una zona, o arrastra las que hay.",
            Tool::Rect => "Arrastra sobre la imagen de una esquina a la otra.",
            Tool::Circle => "Arrastra sobre la imagen desde el centro.",
            Tool::Pick | Tool::Brush(..) => "",
            Tool::Polygon => "Pulsa en cada esquina; para cerrarlo, pulsa otra vez en la primera o haz doble clic.",
        };
        let mut v = vec![vec![Control::Board(self.board.clone())], buttons, vec![Control::Muted(help.into())]];
        if list {
            v.push(vec![Control::List { id: LIST, width: 520., rows: 3, options: b.map.0.iter().enumerate().map(name).collect(), selected: b.chosen.unwrap_or(usize::MAX) }]);
        }
        if fields {
            let on = b.chosen.and_then(|k| b.map.0.get(k)).is_none_or(|a| !a.off);
            v.push(vec![Control::Label("Dirección".into()), Control::TextField { id: ADDRESS, width: 380. }]);
            v.push(vec![Control::Label("Título".into()), Control::TextField { id: TITLE, width: 380. }]);
            v.push(vec![Control::Checkbox { id: ON, text: "El enlace funciona".into(), on }]);
        }
        v.push(vec![Control::Muted(if self.slides { "Una web, un correo o # y el nombre de una diapositiva." } else { "Una web, un correo o # y el nombre de un marcador." }.into())]);
        v.push(vec![Control::Muted("En los formatos de Office, las zonas solo las ve esta suite.".into())]);
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        self.keep(d);
        {
            let mut b = self.board.borrow_mut();
            let mut tool = |t: Tool| {
                b.draft.clear();
                b.tool = if b.tool == t { Tool::Choose } else { t };
            };
            match a {
                Act::Button(RECT) => tool(Tool::Rect),
                Act::Button(CIRCLE) => tool(Tool::Circle),
                Act::Button(POLYGON) => tool(Tool::Polygon),
                Act::Button(REMOVE) => {
                    if let Some(k) = b.chosen.filter(|k| *k < b.map.0.len()) {
                        b.map.0.remove(k);
                        b.chosen = (!b.map.0.is_empty()).then(|| k.min(b.map.0.len() - 1));
                    }
                }
                Act::Choose(LIST, i) => b.chosen = Some(i as usize).filter(|i| *i < b.map.0.len()),
                Act::Toggle(ON) => {
                    let k = b.chosen;
                    if let Some(a) = k.and_then(|k| b.map.0.get_mut(k)) {
                        a.off = !a.off;
                    }
                }
                // What comes after drawing one is where it leads.
                Act::Button(BOARD) if b.chosen.is_some() && b.tool == Tool::Choose => d.focus = ADDRESS,
                _ => {}
            }
        }
        self.show(d);
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        app.shared.board = None;
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.keep(d);
        {
            // A polygon that nobody closed is one all the same, and it is asked where it leads.
            let mut b = self.board.borrow_mut();
            let z = std::mem::take(&mut b.draft);
            if z.len() > 2 {
                b.add(Zone::Polygon(z));
            }
        }
        let mut map = self.board.borrow().map.clone();
        if map.0.len() > MAX_AREAS {
            return Err(trf!("Como mucho {} zonas", MAX_AREAS));
        }
        for (k, a) in map.0.iter_mut().enumerate() {
            // What the file had stays, whatever it is.
            if self.was.0.iter().any(|w| w.href == a.href) {
                continue;
            }
            match document::edit::is_valid_target(&a.href) {
                Some(h) => a.href = h,
                None => {
                    self.board.borrow_mut().chosen = Some(k);
                    self.show(d);
                    return Err("Cada zona necesita una dirección: una web (https://…), un correo o # y un nombre".into());
                }
            }
        }
        let map = ImageMap::tidy(map.0).0;
        if map != self.was {
            match self.place {
                Place::Word(id) => app.edit_word(|e, s| e.set_image_map(s, id, &map)),
                Place::Slide(i, id) => {
                    app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_image_map(i, id, &map));
                }
            }
        }
        app.shared.board = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn png() -> Vec<u8> {
        let mut b = std::io::Cursor::new(vec![]);
        ::image::RgbImage::from_pixel(200, 100, ::image::Rgb([9, 90, 200])).write_to(&mut b, ::image::ImageFormat::Png).unwrap();
        b.into_inner()
    }
    fn over(b: &Bench, x: f32, y: f32) -> (f32, f32) {
        let c = b.app.shared.board.as_ref().unwrap().borrow().place;
        (c[0] + x * c[2], c[1] + y * c[3])
    }
    fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32)) {
        let ((x, y), (z, w)) = (over(b, from.0, from.1), over(b, to.0, to.1));
        b.app.press(x, y, Mods::default(), 1);
        b.app.move_to((x + z) / 2., (y + w) / 2.);
        b.app.move_to(z, w);
        b.app.release(z, w);
        b.paint();
    }
    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
    }
    fn draw(b: &mut Bench) {
        b.app.make(Action::Shared(Cmd::ImageMap));
        b.paint();
        b.app.dialog_action(Act::Button(RECT));
        drag(b, (0.1, 0.2), (0.5, 0.6));
        // The cursor waits in the address.
        write(b, "ejemplo.es");
        b.app.dialog_action(Act::Button(CIRCLE));
        drag(b, (0.75, 0.5), (0.85, 0.5));
        b.key(Key::Enter, false);
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()), "one without an address is not accepted");
        write(b, "#fin");
        b.app.dialog_action(Act::Button(POLYGON));
        for (x, y) in [(0.6, 0.8), (0.9, 0.8), (0.75, 0.98), (0.6, 0.8)] {
            let (x, y) = over(b, x, y);
            b.app.press(x, y, Mods::default(), 1);
            b.app.release(x, y);
            b.paint();
        }
        write(b, "https://tri.es");
        // The first one is moved by its middle, and then a corner.
        drag(b, (0.3, 0.4), (0.35, 0.4));
        drag(b, (0.55, 0.6), (0.65, 0.7));
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none() && b.app.shared.board.is_none(), "{:?}", b.app.dialog.as_ref().map(|d| d.note.clone()));
        b.paint();
    }
    fn check(m: &ImageMap) {
        assert_eq!(m.0.iter().map(|a| &*a.href).collect::<Vec<_>>(), ["https://tri.es", "#fin", "https://ejemplo.es"]);
        let near = |a: &[f32], b: &[f32]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02);
        assert!(matches!(&m.0[2].zone, Zone::Rect(r) if near(r, &[0.15, 0.2, 0.5, 0.5])), "{:?}", m.0[2]);
        assert!(matches!(&m.0[1].zone, Zone::Circle(c) if near(c, &[0.75, 0.5, 0.1])), "{:?}", m.0[1]);
        assert!(matches!(&m.0[0].zone, Zone::Polygon(p) if near(&p.concat(), &[0.6, 0.8, 0.9, 0.8, 0.75, 0.98])), "{:?}", m.0[0]);
    }
    #[test]
    fn drawn_over_a_picture_of_a_text() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        b.app.paste_image(png());
        b.paint();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let c = v.to_screen(0, v.pages[0].objects[0].bbox);
        assert!(b.app.press_layout(c[0] + c[2] / 2., c[1] + c[3] / 2., 1, Mods::default()));
        b.app.release(c[0] + c[2] / 2., c[1] + c[3] / 2.);
        b.paint();
        draw(&mut b);
        check(&b.app.mapped_picture().unwrap().4);
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let c = v.to_screen(0, v.pages[0].objects[0].bbox);
        let link = |x: f32, y: f32| v.link_at(c[0] + c[2] * x, c[1] + c[3] * y);
        assert_eq!((link(0.3, 0.4).as_deref(), link(0.75, 0.45).as_deref(), link(0.05, 0.05)), (Some("https://ejemplo.es"), Some("#fin"), None));
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(b.app.mapped_picture().map(|s| s.4.0.len()), Some(0));
    }
    #[test]
    fn drawn_over_a_picture_of_a_slide() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b.app.paste_image(png());
        b.paint();
        draw(&mut b);
        check(&b.app.mapped_picture().unwrap().4);
        // A polygon that is not closed is not lost: it is asked where it leads.
        b.app.make(Action::Shared(Cmd::ImageMap));
        b.paint();
        b.app.dialog_action(Act::Button(POLYGON));
        for (x, y) in [(0.05, 0.05), (0.09, 0.05), (0.05, 0.15)] {
            let (x, y) = over(&b, x, y);
            b.app.press(x, y, Mods::default(), 1);
            b.app.release(x, y);
            b.paint();
        }
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
        b.app.dialog.as_mut().unwrap().set(ADDRESS, "#otro");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let m = b.app.mapped_picture().unwrap().4;
        assert!(m.0.len() == 4 && m.0[0].href == "#otro" && matches!(&m.0[0].zone, Zone::Polygon(p) if p.len() == 3), "{m:?}");
        b.app.make(Action::Undo);
        // Moved and cancelled, or opened and accepted, it is as it was.
        for end in [Act::Cancel, Act::Accept] {
            b.app.make(Action::Shared(Cmd::ImageMap));
            b.paint();
            if end == Act::Cancel {
                drag(&mut b, (0.3, 0.4), (0.4, 0.4));
            }
            b.app.dialog_action(end);
            check(&b.app.mapped_picture().unwrap().4);
        }
        // Without changes nothing is written, and one that is taken out goes.
        b.app.make(Action::Shared(Cmd::ImageMap));
        b.paint();
        b.app.dialog_action(Act::Button(REMOVE));
        b.app.dialog_action(Act::Accept);
        assert_eq!(b.app.mapped_picture().unwrap().4.0.len(), 2);
    }
}
