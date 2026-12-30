//! Format of the chosen objects with numbers: place, size and turn; how the text sits in them;
//! what a picture hides; shadow, transparency and corners. Only what is changed is applied, so
//! several different objects can be set at once. One step to undo.
use super::super::dialog::docked::{named, pair as two};
use super::super::dialog::{number, whole, Act, Content, Control, Dialog};
use super::super::measures;
use super::super::writer_layout::restyle::Home;
use super::objects::{cm, trim, EFFECTS, FRAME, PICTURE, PLACE};
use super::*;
use ooxml::drawing_scale::Scale;
use presentation::edit::{FrameChange, Leg, Lock, MAX_SIDE};
use presentation::{Fit, Shadow, Shine, TextFrame, Way};

const TABS: u8 = 1;
const X: u8 = 10;
const WIDTH: u8 = 12;
const HEIGHT: u8 = 13;
const TURN: u8 = 14;
const KEEP: u8 = 15;
const HOLD: u8 = 16;
const HOLD_SIZE: u8 = 17;
const INSET: u8 = 20;
const FIT: u8 = 24;
const WRAP: u8 = 25;
const ANCHOR: u8 = 26;
const COLUMNS: u8 = 27;
const GAP: u8 = 28;
const CENTERED: u8 = 29;
const WAY: u8 = 19;
const CROP: u8 = 30;
const WHOLE: u8 = 34;
const WITH_SHADOW: u8 = 40;
const SHADE: u8 = 41;
const SEE: u8 = 42;
const BLUR: u8 = 43;
const DISTANCE: u8 = 44;
const ANGLE: u8 = 45;
const TRANSPARENCY: u8 = 46;
const CORNER: u8 = 47;
const GLOW: u8 = 48;
const GLOW_COLOR: u8 = 49;
const GLOW_SIZE: u8 = 50;
const GLOW_SEE: u8 = 51;
const SOFT: u8 = 52;
const SOFT_SIZE: u8 = 53;
const MIRROR: u8 = 54;
const BASE: u8 = 55;
const PIVOT: u8 = 56;
/// Of the whole picture, in % of what it measures by itself.
const PERCENT: u8 = 58;
const ORIGINAL: u8 = 60;
const LEG: u8 = 57;

/// The points of a box a place or a turn can be counted from, by rows.
const POINTS: [&str; 9] = ["Arriba a la izquierda", "Arriba en el centro", "Arriba a la derecha", "Centro a la izquierda", "En el centro", "Centro a la derecha", "Abajo a la izquierda", "Abajo en el centro", "Abajo a la derecha"];
const CENTER: u8 = 4;
/// Where a point is, as a part of the width and of the height.
fn part_of(point: u8) -> [f32; 2] {
    [(point % 3) as f32 / 2., (point / 3 % 3) as f32 / 2.]
}
/// The box, turned now by `was` degrees, with its place after turning it to `now` around a point
/// of it that does not move.
fn turned_around(b: [f32; 4], was: f32, now: f32, point: u8) -> [f32; 4] {
    let [px, py] = part_of(point);
    let (dx, dy) = ((px - 0.5) * b[2], (py - 0.5) * b[3]);
    let turn = |deg: f32| {
        let (s, c) = deg.to_radians().sin_cos();
        (dx * c - dy * s, dx * s + dy * c)
    };
    let (p, q) = (turn(was), turn(now));
    [b[0] + p.0 - q.0, b[1] + p.1 - q.1, b[2], b[3]]
}

struct ObjectFormat {
    /// Of those of a text there are only the effects.
    home: Home,
    page: u8,
    /// Pages that apply to what is chosen.
    pages: Vec<u8>,
    ids: Vec<u32>,
    /// Fields as they were, to know which ones changed.
    was: Vec<(u8, String)>,
    keep: bool,
    keep0: bool,
    /// Place and size protected.
    hold: Lock,
    hold0: Lock,
    frame: Option<TextFrame>,
    frame0: Option<TextFrame>,
    shadow: bool,
    shadow0: bool,
    /// None if those that have one do not agree.
    shade: Option<u32>,
    shade0: Option<u32>,
    /// With glow, its colour, with soft edges and with a reflection.
    shine: (bool, Option<u32>, bool, bool),
    shine0: (bool, Option<u32>, bool, bool),
    /// Of a drawing to scale: the place and the size are what they stand for.
    scale: Option<Scale>,
    /// The place is that of this point of the box, which stays put if the size changes.
    base: u8,
    /// The point the turn goes around.
    pivot: u8,
    boxes: Vec<[f32; 4]>,
    /// The leg across of the connector chosen.
    leg: Option<Leg>,
    /// What the picture chosen measures by itself.
    own: Option<(f32, f32)>,
    /// The width and the height as they were last seen, and the one that follows the other with
    /// what it says for it.
    seen: [String; 2],
    follows: Option<(u8, String)>,
}
/// What all of them have, if it is the same.
fn common(mut v: impl Iterator<Item = f32>) -> Option<f32> {
    let a = v.next()?;
    v.all(|x| (x - a).abs() < 0.02).then_some(a)
}

/// The fields of the effects: what those that have each one say, or nothing if they do not agree;
/// and the colour of the shadow, if there is any.
#[allow(clippy::type_complexity)]
fn effects_of(shapes: &[ShapeView], field: &mut dyn FnMut(u8, Option<String>)) -> (Option<Option<u32>>, (bool, Option<u32>, bool, bool)) {
    fn or<T>(v: Vec<T>, start: T) -> Vec<T> {
        if v.is_empty() { vec![start] } else { v }
    }
    let same = |v: &[u32]| v.first().copied().filter(|c| v.iter().all(|x| x == c));
    let shadows: Vec<Shadow> = shapes.iter().filter_map(|f| f.look.shadow).collect();
    let with_shadow = !shadows.is_empty();
    let shadows = or(shadows, Shadow::default());
    let of = |f: fn(&Shadow) -> f32| common(shadows.iter().map(f)).map(trim);
    field(SEE, of(|s| (1. - s.opacity) * 100.));
    field(BLUR, of(|s| s.blur));
    field(DISTANCE, of(|s| s.distance));
    field(ANGLE, of(|s| s.angle));
    field(TRANSPARENCY, common(shapes.iter().filter_map(|f| f.look.transparency)).map(|t| trim(t * 100.)));
    field(CORNER, common(shapes.iter().filter_map(|f| f.look.corner)).map(cm));
    let glows: Vec<_> = shapes.iter().filter_map(|f| f.look.shine.glow).collect();
    let soft: Vec<f32> = shapes.iter().filter_map(|f| f.look.shine.soft).collect();
    let on = (!glows.is_empty(), !soft.is_empty());
    let (glows, soft) = (or(glows, (0xFFC000, 0.6, 8.)), or(soft, 5.));
    field(GLOW_SIZE, common(glows.iter().map(|g| g.2)).map(trim));
    field(GLOW_SEE, common(glows.iter().map(|g| (1. - g.1) * 100.)).map(trim));
    field(SOFT_SIZE, common(soft.iter().copied()).map(trim));
    let glow = same(&glows.iter().map(|g| g.0).collect::<Vec<_>>());
    let shade = same(&shadows.iter().map(|s| s.color).collect::<Vec<_>>());
    (with_shadow.then_some(shade), (on.0, glow, on.1, shapes.iter().any(|f| f.look.shine.mirror)))
}

/// Fails only if none of them could be done: tables and charts have no effects.
fn some_done(v: impl Iterator<Item = Result<(), String>>) -> Result<(), String> {
    let (mut done, mut failed) = (false, None);
    for r in v {
        match r {
            Ok(()) => done = true,
            Err(e) => failed = Some(e),
        }
    }
    failed.filter(|_| !done).map_or(Ok(()), Err)
}

impl App {
    /// The effects of the chosen shapes of a text. False if they are not of those that can have them.
    pub(in crate::ui) fn open_effects_of_text(&mut self) -> bool {
        let Some((shapes, _)) = self.text_shapes() else { return false };
        let mut was = vec![];
        let (shadow, shine) = effects_of(&shapes, &mut |id, x| was.push((id, x.unwrap_or_default())));
        let shade = shadow.unwrap_or(Some(Shadow::default().color));
        let what = ObjectFormat { home: Home::Text, page: EFFECTS, pages: vec![EFFECTS], ids: shapes.iter().map(|f| f.id).collect(), was: was.clone(), keep: false, keep0: false, hold: Lock::default(), hold0: Lock::default(), frame: None, frame0: None, shadow: shadow.is_some(), shadow0: shadow.is_some(), shade, shade0: shade, shine, shine0: shine, scale: None, base: 0, pivot: CENTER, boxes: vec![], leg: None, own: None, seen: Default::default(), follows: None };
        self.open_dialog(Box::new(what), was, WITH_SHADOW);
        true
    }
    pub(super) fn open_object_format(&mut self, page: u8) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let ids = self.affected();
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.ensure(fonts);
        v.extra.crop = None;
        let shapes: Vec<ShapeView> = ids.iter().filter_map(|id| v.shape(*id)).cloned().collect();
        if shapes.is_empty() {
            return self.notify("Elige antes un objeto");
        }
        let mut was = vec![];
        let mut field = |id: u8, x: Option<String>| was.push((id, x.unwrap_or_default()));
        let scale = v.editor.as_ref().map(|e| e.scale()).filter(|s| s.paper != s.real);
        for k in 0..4 {
            field(X + k as u8, common(shapes.iter().map(|f| f.bbox[k])).map(|p| scale.map_or_else(|| cm(p), |s| trim(s.value(p) as f32))));
        }
        field(TURN, common(shapes.iter().map(|f| f.rotation)).map(trim));
        let frame = shapes.iter().filter(|f| f.cells.is_empty() && !f.line).find_map(|f| f.text.as_ref()).map(|t| t.frame);
        if let Some(t) = frame {
            for k in 0..4 {
                field(INSET + k as u8, Some(cm(t.insets[k])));
            }
            field(COLUMNS, Some(t.columns.to_string()));
            field(GAP, Some(cm(t.gap)));
        }
        let picture = (shapes.len() == 1).then(|| shapes[0].look.crop.map(|c| (c, shapes[0].bbox))).flatten();
        let mut own = None;
        if let Some((c, b)) = picture {
            let full = crate::ui::crop::full_size(b, c);
            // As when it is put.
            let data = v.editor.as_mut().and_then(|e| e.image_data(v.current, shapes[0].id));
            own = data.and_then(|(b, _)| crate::clip::own_points(&b)).filter(|s| s.0 > 0. && s.1 > 0.);
            if let Some(s) = own {
                field(PERCENT, Some(trim(full.0 / s.0 * 100.)));
                field(PERCENT + 1, Some(trim(full.1 / s.1 * 100.)));
            }
            for k in 0..4 {
                field(CROP + k as u8, Some(cm(c[k] * if k % 2 == 0 { full.0 } else { full.1 })));
            }
        }
        let (shadow, shine) = effects_of(&shapes, &mut field);
        let shade = shadow.unwrap_or(Some(Shadow::default().color));
        let keep = shapes.iter().all(|f| f.look.keep_ratio);
        let hold = Lock { place: shapes.iter().all(|f| f.lock.place), size: shapes.iter().all(|f| f.lock.size) };
        let leg = v.editor.as_mut().filter(|_| shapes.len() == 1).and_then(|e| e.connector_leg(v.current, shapes[0].id));
        if let Some(Leg::Middle(x) | Leg::Around(x)) = leg {
            field(LEG, Some(cm(x)));
        }
        let mut pages = vec![PLACE];
        pages.extend(frame.map(|_| FRAME));
        pages.extend(picture.map(|_| PICTURE));
        pages.extend(shapes.iter().any(|f| f.cells.is_empty()).then_some(EFFECTS));
        let page = if pages.contains(&page) { page } else { PLACE };
        let what = ObjectFormat { home: Home::Slides, page, pages, ids: shapes.iter().map(|f| f.id).collect(), was: was.clone(), keep, keep0: keep, hold, hold0: hold, frame, frame0: frame, shadow: shadow.is_some(), shadow0: shadow.is_some(), shade, shade0: shade, shine, shine0: shine, scale, base: 0, pivot: CENTER, boxes: shapes.iter().map(|f| f.bbox).collect(), leg, own, seen: [WIDTH, HEIGHT].map(|id| was.iter().find(|w| w.0 == id).map_or(String::new(), |w| w.1.clone())), follows: None };
        let focus = [X, INSET, CROP, WITH_SHADOW][page as usize % 4];
        self.open_dialog(Box::new(what), was, focus);
    }
}

impl ObjectFormat {
    /// The place shown is that of another point now. What was typed stays.
    fn measure_from(&mut self, d: &mut Dialog, point: u8) {
        self.base = point % 9;
        let part = part_of(self.base);
        for (k, part) in part.into_iter().enumerate() {
            let at = common(self.boxes.iter().map(|b| b[k] + b[k + 2] * part));
            let s = at.map(|p| self.scale.map_or_else(|| cm(p), |s| trim(s.value(p) as f32))).unwrap_or_default();
            let id = X + k as u8;
            if let Some(w) = self.was.iter_mut().find(|w| w.0 == id) {
                if d.text(id).trim() == w.1 {
                    d.set(id, &s);
                }
                w.1 = s;
            }
        }
    }
    /// With the proportion kept, the other side says what it will measure.
    fn follow(&mut self, d: &mut Dialog, k: usize) {
        let ([b], true) = (&self.boxes[..], self.keep) else { return };
        let (id, own, other) = (WIDTH + k as u8, b[2 + k], b[3 - k]);
        // Not while what is written is not a size.
        let Ok(p) = self.changed_place(d, id, 0.0..=MAX_SIDE as f32) else { return };
        if own <= 0. || d.text(id).trim().is_empty() {
            return;
        }
        let to = other * p.unwrap_or(own) / own;
        let s = self.scale.map_or_else(|| cm(to), |c| trim(c.value(to) as f32));
        d.set(HEIGHT - k as u8, &s);
        self.follows = Some((HEIGHT - k as u8, s));
    }
    /// A side that was typed; not one that only follows the other.
    fn typed_side(&self, d: &Dialog, id: u8) -> Result<Option<f32>, String> {
        if self.keep && self.follows.as_ref().is_some_and(|f| f.0 == id && f.1 == d.text(id).trim()) {
            return Ok(None);
        }
        self.changed_place(d, id, 0.0..=MAX_SIDE as f32)
    }
    /// The number written in a field, if it was changed.
    fn changed(&self, d: &Dialog, id: u8, range: std::ops::RangeInclusive<f64>) -> Result<Option<f64>, String> {
        let s = d.text(id).trim();
        if s.is_empty() || self.was.iter().any(|w| w.0 == id && w.1 == s) {
            return Ok(None);
        }
        number(s).filter(|v| range.contains(v)).map(Some).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", s, trim(*range.start() as f32), trim(*range.end() as f32)))
    }
    /// The same with a length, in points.
    fn changed_length(&self, d: &Dialog, id: u8, range: std::ops::RangeInclusive<f32>) -> Result<Option<f32>, String> {
        let s = d.text(id).trim();
        if s.is_empty() || self.was.iter().any(|w| w.0 == id && w.1 == s) {
            return Ok(None);
        }
        measures::between(s, range).map(Some)
    }
    /// The same with a place or a size, which in a drawing to scale is that of what is drawn.
    fn changed_place(&self, d: &Dialog, id: u8, range: std::ops::RangeInclusive<f32>) -> Result<Option<f32>, String> {
        let s = d.text(id).trim();
        let (Some(scale), Some(v)) = (self.scale, number(s)) else {
            // With its own unit, or to be told what is wrong with it.
            let k = self.scale.map_or(1., |s| s.real as f32 / s.paper as f32);
            return Ok(self.changed_length(d, id, range.start() * k..=range.end() * k)?.map(|p| p / k));
        };
        if self.was.iter().any(|w| w.0 == id && w.1 == s) {
            return Ok(None);
        }
        let (a, b) = (scale.value(*range.start()) as f32, scale.value(*range.end()) as f32);
        let p = scale.on_paper(v);
        range.contains(&p).then_some(Some(p)).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", s, trim(a), trim(b)))
    }
}
fn tag(s: &str) -> Control {
    Control::Column(150., vec![vec![Control::Label(units::label(s))]])
}
fn field(id: u8) -> Control {
    Control::TextField { id, width: 70. }
}

impl Content for ObjectFormat {
    fn limits(&self, id: u8) -> Option<(f64, f64)> {
        Some(match id {
            X..WIDTH | LEG | CROP..WHOLE => (f64::MIN, f64::MAX),
            COLUMNS => (1., 16.),
            SEE | BLUR | TRANSPARENCY => (0., 100.),
            GLOW_SEE => (0., 99.),
            PERCENT..ORIGINAL => (1., 10_000.),
            _ => return None,
        })
    }
    fn length(&self, id: u8) -> bool {
        (X..TURN).contains(&id) && self.scale.is_none()
    }
    fn brief_unit(&self) -> Option<String> {
        (self.page == PLACE).then(|| self.scale.map_or_else(|| measures::unit().symbol().to_string(), |s| s.unit.name().to_string()))
    }
    fn brief(&self, _: &Dialog) -> Vec<Vec<Control>> {
        if self.page == PLACE {
            return vec![
                two("X", X, "Y", X + 1),
                two("Ancho", WIDTH, "Alto", HEIGHT),
                vec![Control::Checkbox { id: KEEP, text: "Mantener la proporción".into(), on: self.keep }],
                named("Giro (°)", field(TURN)),
            ];
        }
        let color = |id, c| named("Color", Control::Color { id, color: c });
        let mut v = vec![vec![Control::Checkbox { id: WITH_SHADOW, text: "Sombra".into(), on: self.shadow }]];
        if self.shadow {
            v.extend([color(SHADE, self.shade), named("Transparencia (%)", field(SEE)), named("Distancia (pt)", field(DISTANCE)), named("Desenfoque (pt)", field(BLUR)), named("Ángulo (°)", field(ANGLE))]);
        }
        let (glow, shine, soft, mirror) = self.shine;
        v.push(vec![Control::Checkbox { id: GLOW, text: "Resplandor".into(), on: glow }]);
        if glow {
            v.extend([color(GLOW_COLOR, shine), named("Transparencia (%)", field(GLOW_SEE)), named("Tamaño (pt)", field(GLOW_SIZE))]);
        }
        v.push(vec![Control::Checkbox { id: SOFT, text: "Bordes suaves".into(), on: soft }]);
        if soft {
            v.push(named("Anchura (pt)", field(SOFT_SIZE)));
        }
        v.push(vec![Control::Checkbox { id: MIRROR, text: "Reflejo".into(), on: mirror }]);
        v.extend([named("Transparencia (%)", field(TRANSPARENCY)), named("Radio de esquinas (cm)", field(CORNER))]);
        v
    }
    fn title(&self) -> String {
        if self.home == Home::Text { "Efectos" } else { "Formato de objeto" }.into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn before(&mut self, d: &mut Dialog) {
        let now = [WIDTH, HEIGHT].map(|id| d.text(id).to_string());
        for k in 0..2 {
            if d.focus == WIDTH + k as u8 && now[k] != self.seen[k] {
                self.follow(d, k);
            }
        }
        self.seen = [WIDTH, HEIGHT].map(|id| d.text(id).to_string());
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let names = ["Posición y tamaño", "Cuadro de texto", "Recorte", "Efectos"];
        let mut v = vec![];
        if self.pages.len() > 1 {
            v.push(vec![Control::Tabs { id: TABS, options: self.pages.iter().map(|p| names[*p as usize]).collect(), selected: self.pages.iter().position(|p| *p == self.page).unwrap_or(0) }]);
        }
        let pair = |a: &str, x: u8, b: &str, y: u8| vec![tag(a), field(x), tag(b), field(y)];
        // In the unit of the scale, if there is one.
        let to_scale = |s: &str| match self.scale {
            Some(c) => Control::Column(150., vec![vec![Control::Label(crate::lang::tr(s).replace("(cm)", &format!("({})", c.unit.name())))]]),
            None => tag(s),
        };
        let list = |s: &[&str]| s.iter().map(|s| crate::lang::tr(s).to_string()).collect::<Vec<_>>();
        match self.page {
            FRAME => {
                let t = self.frame.unwrap_or_default();
                v.push(pair("Margen izquierdo (cm)", INSET, "Margen derecho (cm)", INSET + 2));
                v.push(pair("Margen superior (cm)", INSET + 1, "Margen inferior (cm)", INSET + 3));
                v.push(vec![tag("Texto en vertical"), Control::Dropdown { id: ANCHOR, width: 160., options: list(&["Arriba", "En el centro", "Abajo"]), selected: t.anchor as usize }, Control::Checkbox { id: CENTERED, text: "Centrado a lo ancho".into(), on: t.centered }]);
                v.push(vec![tag("Dirección del texto"), Control::Dropdown { id: WAY, width: 220., options: list(&["Horizontal", "Girado a la derecha", "Girado a la izquierda", "Letras apiladas"]), selected: t.way as usize }]);
                v.push(vec![tag("Ajuste automático"), Control::Dropdown { id: FIT, width: 310., options: list(&["No ajustar", "Reducir el texto si no cabe", "Ajustar la forma al texto"]), selected: t.fit as usize }]);
                v.push(vec![Control::Checkbox { id: WRAP, text: "Ajustar las líneas al ancho de la forma".into(), on: t.wrap }]);
                v.push(pair(crate::lang::trc("menú", "Columnas"), COLUMNS, "Separación (cm)", GAP));
            }
            PICTURE => {
                v.push(pair("Izquierda (cm)", CROP, "Derecha (cm)", CROP + 2));
                v.push(pair("Arriba (cm)", CROP + 1, "Abajo (cm)", CROP + 3));
                v.push(vec![Control::Muted("Lo que se oculta de la imagen por cada lado".into())]);
                let mut buttons = vec![Control::Button { id: WHOLE, text: "Ver la imagen entera".into() }];
                if self.own.is_some() {
                    v.push(pair("Escala a lo ancho (%)", PERCENT, "Escala a lo alto (%)", PERCENT + 1));
                    buttons.push(Control::Button { id: ORIGINAL, text: "Tamaño original".into() });
                }
                v.push(buttons);
            }
            EFFECTS => {
                v.push(vec![Control::Checkbox { id: WITH_SHADOW, text: "Sombra".into(), on: self.shadow }]);
                if self.shadow {
                    v.push(vec![tag("Color"), Control::Color { id: SHADE, color: self.shade }, tag("Transparencia (%)"), field(SEE)]);
                    v.push(pair("Distancia (pt)", DISTANCE, "Desenfoque (pt)", BLUR));
                    v.push(vec![tag("Ángulo (°)"), field(ANGLE)]);
                }
                let (glow, color, soft, mirror) = self.shine;
                v.push(vec![Control::Checkbox { id: GLOW, text: "Resplandor".into(), on: glow }]);
                if glow {
                    v.push(vec![tag("Color"), Control::Color { id: GLOW_COLOR, color }, tag("Transparencia (%)"), field(GLOW_SEE)]);
                    v.push(vec![tag("Tamaño (pt)"), field(GLOW_SIZE)]);
                }
                v.push(vec![Control::Checkbox { id: SOFT, text: "Bordes suaves".into(), on: soft }]);
                if soft {
                    v.push(vec![tag("Anchura (pt)"), field(SOFT_SIZE)]);
                }
                v.push(vec![Control::Checkbox { id: MIRROR, text: "Reflejo".into(), on: mirror }]);
                v.push(vec![Control::Muted("Relleno o imagen".into())]);
                v.push(pair("Transparencia (%)", TRANSPARENCY, "Radio de esquinas (cm)", CORNER));
            }
            _ => {
                v.push(vec![to_scale("Horizontal (cm)"), field(X), to_scale("Vertical (cm)"), field(X + 1)]);
                v.push(vec![to_scale("Ancho (cm)"), field(WIDTH), to_scale("Alto (cm)"), field(HEIGHT)]);
                v.push(vec![tag("Punto de base"), Control::Dropdown { id: BASE, width: 220., options: list(&POINTS), selected: self.base as usize }]);
                v.push(vec![Control::Checkbox { id: KEEP, text: "Mantener la proporción".into(), on: self.keep }]);
                v.push(vec![tag("Giro (°)"), field(TURN), tag("Alrededor de"), Control::Dropdown { id: PIVOT, width: 180., options: list(&POINTS), selected: self.pivot as usize }]);
                if let Some(leg) = self.leg {
                    v.push(vec![Control::Column(330., vec![vec![Control::Label(units::label(match leg {
                        Leg::Middle(_) => "Desvío del tramo central del conector (cm)",
                        Leg::Around(_) => "Separación entre el conector y las formas (cm)",
                    }))]]), field(LEG)]);
                }
                v.push(vec![Control::Checkbox { id: HOLD, text: "Proteger la posición".into(), on: self.hold.place }]);
                v.push(vec![Control::Checkbox { id: HOLD_SIZE, text: "Proteger el tamaño".into(), on: self.hold.size }]);
            }
        }
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(TABS, k) => self.page = self.pages.get(k as usize).copied().unwrap_or(PLACE),
            Act::Choose(BASE, k) => self.measure_from(d, k as u8),
            Act::Choose(PIVOT, k) => self.pivot = k as u8 % 9,
            Act::Toggle(KEEP) => {
                self.keep = !self.keep;
                if let (Ok(w), Ok(h)) = (self.typed_side(d, WIDTH), self.typed_side(d, HEIGHT)) {
                    if w.is_some() != h.is_some() {
                        self.follow(d, w.is_none() as usize);
                    }
                }
            }
            // What stays in its place keeps its size too, unless it is asked for.
            Act::Toggle(HOLD) => self.hold = Lock { place: !self.hold.place, size: !self.hold.place || self.hold.size },
            Act::Toggle(HOLD_SIZE) => self.hold.size = !self.hold.size,
            Act::Toggle(WITH_SHADOW) => self.shadow = !self.shadow,
            Act::Color(SHADE, c) => self.shade = c.or(Some(0)),
            Act::Toggle(GLOW) => self.shine.0 = !self.shine.0,
            Act::Color(GLOW_COLOR, c) => self.shine.1 = c.or(self.shine.1),
            Act::Toggle(SOFT) => self.shine.2 = !self.shine.2,
            Act::Toggle(MIRROR) => self.shine.3 = !self.shine.3,
            Act::Button(WHOLE) => (0..4).for_each(|k| d.set(CROP + k, "0")),
            Act::Button(ORIGINAL) => (0..2).for_each(|k| d.set(PERCENT + k, "100")),
            a => {
                let Some(t) = &mut self.frame else { return };
                match a {
                    Act::Choose(ANCHOR, k) => t.anchor = k as u8 % 3,
                    Act::Choose(FIT, k) => t.fit = [Fit::None, Fit::Shrink, Fit::Grow][k as usize % 3],
                    Act::Toggle(WRAP) => t.wrap = !t.wrap,
                    Act::Toggle(CENTERED) => t.centered = !t.centered,
                    Act::Choose(WAY, k) => t.way = [Way::Level, Way::Down, Way::Up, Way::Stacked][k as usize % 4],
                    _ => {}
                }
            }
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let far = MAX_SIDE as f32;
        let place = [self.changed_place(d, X, -far..=far)?, self.changed_place(d, X + 1, -far..=far)?, self.typed_side(d, WIDTH)?, self.typed_side(d, HEIGHT)?];
        let leg = match self.leg {
            Some(Leg::Middle(_)) => self.changed_length(d, LEG, -far..=far)?,
            Some(Leg::Around(_)) => self.changed_length(d, LEG, 2.0..=1999.)?,
            None => None,
        };
        let turn = self.changed(d, TURN, -3600.0..=3600.)?.map(|v| v as f32);
        let frame = match (self.frame0, self.frame) {
            (Some(a), Some(mut b)) => {
                for k in 0..4 {
                    if let Some(x) = self.changed_length(d, INSET + k as u8, 0.0..=far)? {
                        b.insets[k] = x;
                    }
                }
                if let Some(x) = self.changed(d, COLUMNS, 1.0..=16.)? {
                    b.columns = whole(x)? as u8;
                }
                if let Some(x) = self.changed_length(d, GAP, 0.0..=far)? {
                    b.gap = x;
                }
                FrameChange::between(&a, &b)
            }
            _ => FrameChange::default(),
        };
        let mut crop = [None; 4];
        if self.pages.contains(&PICTURE) {
            for (k, c) in crop.iter_mut().enumerate() {
                *c = self.changed_length(d, CROP + k as u8, -far..=far)?;
            }
        }
        let percent = match self.own {
            Some(_) => [self.changed(d, PERCENT, 1.0..=10_000.)?, self.changed(d, PERCENT + 1, 1.0..=10_000.)?],
            None => [None; 2],
        };
        let own = self.own.unwrap_or_default();
        let s = [self.changed(d, SEE, 0.0..=100.)?, self.changed(d, BLUR, 0.0..=100.)?, self.changed(d, DISTANCE, 0.0..=1000.)?, self.changed(d, ANGLE, -360.0..=360.)?];
        let shadow_changed = self.shadow != self.shadow0 || self.shadow && (self.shade != self.shade0 || s.iter().any(|x| x.is_some()));
        // In those that have one, only what was touched; when it is put, all of them get the same.
        let of = |id: u8| number(d.text(id)).unwrap_or(0.) as f32;
        let whole = Shadow { color: self.shade.unwrap_or(0), opacity: 1. - of(SEE) / 100., blur: of(BLUR), distance: of(DISTANCE), angle: of(ANGLE) };
        let (with_shadow, put_shadow) = (self.shadow, self.shadow && !self.shadow0);
        let shade = self.shade.filter(|_| self.shade != self.shade0);
        let shadow_of = |f: &ShapeView| match f.look.shadow {
            _ if !with_shadow => None,
            _ if put_shadow => Some(whole),
            None => None,
            Some(was) => Some(Shadow { color: shade.unwrap_or(was.color), opacity: s[0].map_or(was.opacity, |v| 1. - v as f32 / 100.), blur: s[1].map_or(was.blur, |v| v as f32), distance: s[2].map_or(was.distance, |v| v as f32), angle: s[3].map_or(was.angle, |v| v as f32) }),
        };
        let g = [self.changed(d, GLOW_SIZE, 0.5..=500.)?, self.changed(d, GLOW_SEE, 0.0..=99.)?];
        let soft = self.changed(d, SOFT_SIZE, 0.5..=500.)?;
        let (now, was) = (self.shine, self.shine0);
        let shine_changed = [now.0 != was.0 || now.0 && (now.1 != was.1 || g.iter().any(|x| x.is_some())), now.2 != was.2 || now.2 && soft.is_some(), now.3 != was.3];
        let glow = now.1.filter(|_| now.1 != was.1);
        let whole_glow = (now.1.unwrap_or(0xFFC000), 1. - of(GLOW_SEE) / 100., of(GLOW_SIZE));
        let whole_soft = of(SOFT_SIZE);
        let shine_of = |f: &ShapeView| {
            let had = f.look.shine;
            let part = |had: (u32, f32, f32)| (glow.unwrap_or(had.0), g[1].map_or(had.1, |v| 1. - v as f32 / 100.), g[0].map_or(had.2, |v| v as f32));
            Shine {
                glow: if !now.0 { None } else if !was.0 { Some(whole_glow) } else { had.glow.map(part) },
                soft: if !now.2 { None } else if !was.2 { Some(whole_soft) } else { had.soft.map(|w| soft.map_or(w, |v| v as f32)) },
                mirror: now.3,
            }
        };
        let transparency = self.changed(d, TRANSPARENCY, 0.0..=100.)?.map(super::super::dialog::whole).transpose()?.map(|v| v as u8);
        let corner = self.changed_length(d, CORNER, 0.0..=far)?;
        let effects = |e: &mut Editor, i: usize, shapes: &[ShapeView]| {
            let ids: Vec<u32> = shapes.iter().map(|f| f.id).collect();
            if shadow_changed {
                // Those that end up with the same one, together.
                let mut same: Vec<(Option<Shadow>, Vec<u32>)> = vec![];
                for f in shapes {
                    let new = shadow_of(f);
                    match same.iter_mut().find(|x| x.0 == new) {
                        Some(x) => x.1.push(f.id),
                        None => same.push((new, vec![f.id])),
                    }
                }
                // One that had none and is not given any stays as it was.
                some_done(same.iter().filter(|x| x.0.is_some() || !with_shadow).map(|(new, ids)| e.set_shadow(i, ids, *new)))?;
            }
            if shine_changed != [false; 3] {
                let mut same: Vec<(Shine, Vec<(u32, Option<Shadow>)>)> = vec![];
                for f in shapes {
                    let (new, shown) = (shine_of(f), (f.id, if shadow_changed { None } else { f.look.shadow }));
                    match same.iter_mut().find(|x| x.0 == new) {
                        Some(x) => x.1.push(shown),
                        None => same.push((new, vec![shown])),
                    }
                }
                some_done(same.iter().map(|(new, shown)| e.set_shine(i, shown, *new, shine_changed)))?;
            }
            if let Some(t) = transparency {
                e.set_transparency(i, &ids, t)?;
            }
            if let Some(r) = corner {
                e.set_corner(i, &shapes.iter().map(|f| (f.id, f.bbox)).collect::<Vec<_>>(), r)?;
            }
            Ok(())
        };
        if self.home == Home::Text {
            return app.restyle(self.home, &self.ids, &effects);
        }
        let (base, pivot) = (part_of(self.base), self.pivot);
        let (ids, keep, keep_changed) = (self.ids.clone(), self.keep, self.keep != self.keep0);
        let changed = |a: bool, b: bool| (a != b).then_some(b);
        let hold = [changed(self.hold0.place, self.hold.place), changed(self.hold0.size, self.hold.size)];
        app.with_slides(|v, f| {
            let i = v.current;
            let mut shapes: Vec<ShapeView> = ids.iter().filter_map(|id| v.shape(*id)).cloned().collect();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let mut fit_text = vec![];
            e.all_or_nothing(|e| {
                // Let go before the rest, and held after it.
                let let_go = hold.map(|h| h.filter(|on| !on));
                if let_go != [None; 2] {
                    e.set_lock(i, &ids, let_go[0], let_go[1])?;
                }
                if place.iter().any(|p| p.is_some()) {
                    for f in &mut shapes {
                        let (w, h) = (f.bbox[2], f.bbox[3]);
                        let at: [f32; 2] = std::array::from_fn(|k| place[k].unwrap_or(f.bbox[k] + base[k] * f.bbox[k + 2]));
                        for k in 2..4 {
                            f.bbox[k] = place[k].unwrap_or(f.bbox[k]);
                        }
                        match (keep, place[2], place[3]) {
                            (true, Some(n), None) if w > 0. => f.bbox[3] = h * n / w,
                            (true, None, Some(n)) if h > 0. => f.bbox[2] = w * n / h,
                            _ => {}
                        }
                        for k in 0..2 {
                            f.bbox[k] = at[k] - base[k] * f.bbox[k + 2];
                        }
                    }
                    e.set_boxes(i, &shapes.iter().map(|f| (f.id, f.bbox)).collect::<Vec<_>>())?;
                }
                if let Some(g) = turn {
                    if pivot != CENTER {
                        let turning = |f: &&mut ShapeView| f.cells.is_empty();
                        shapes.iter_mut().filter(turning).for_each(|f| f.bbox = turned_around(f.bbox, f.rotation, g, pivot));
                        let moved: Vec<_> = shapes.iter().filter(|f| f.cells.is_empty()).map(|f| (f.id, f.bbox)).collect();
                        e.set_boxes(i, &moved)?;
                    }
                    let v: Vec<_> = shapes.iter().filter(|f| f.cells.is_empty()).map(|f| (f.id, f.bbox, g)).collect();
                    if v.is_empty() {
                        return Err("las tablas no se pueden girar".into());
                    }
                    e.rotate_shapes(i, &v)?;
                    shapes.iter_mut().for_each(|f| f.rotation = g);
                }
                if let Some(x) = leg {
                    e.set_connector_leg(i, ids[0], x)?;
                }
                if keep_changed {
                    e.set_keep_ratio(i, &ids, keep)?;
                }
                if frame != FrameChange::default() {
                    e.set_text_frame(i, &ids, frame)?;
                    fit_text.extend(&ids);
                }
                if let (Some(f), true) = (shapes.first(), crop.iter().any(|c| c.is_some())) {
                    let old = f.look.crop.unwrap_or_default();
                    let full = crate::ui::crop::full_size(f.bbox, old);
                    let c = std::array::from_fn(|k| crop[k].map_or(old[k], |v| v / if k % 2 == 0 { full.0 } else { full.1 }.max(0.01)));
                    let c = presentation::edit::fit_crop(c);
                    let b = super::crop::cropped_box(f, c);
                    e.set_crop(i, f.id, c, b)?;
                    (shapes[0].bbox, shapes[0].look.crop) = (b, Some(c));
                }
                if let (Some(f), true) = (shapes.first_mut(), percent != [None; 2]) {
                    let c = f.look.crop.unwrap_or_default();
                    for (k, whole) in [own.0, own.1].into_iter().enumerate() {
                        if let Some(p) = percent[k] {
                            f.bbox[k + 2] = whole * p as f32 / 100. * (1. - c[k] - c[k + 2]);
                        }
                    }
                    e.set_boxes(i, &[(f.id, f.bbox)])?;
                }
                effects(e, i, &shapes)?;
                let held = hold.map(|h| h.filter(|on| *on));
                if held != [None; 2] {
                    e.set_lock(i, &ids, held[0], held[1])?;
                }
                Ok(())
            })?;
            for id in fit_text {
                e.refit(i, id, f)?;
            }
            Ok(())
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::super::objects::{obj, OpO};
    use super::*;
    use crate::ui::tests::Bench;

    fn bench() -> (Bench, u32) {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let id = v.editor.as_mut().unwrap().insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        v.sel = vec![id];
        b.paint();
        (b, id)
    }
    fn shape(b: &mut Bench, id: u32) -> ShapeView {
        b.paint();
        b.app.slides().unwrap().shape(id).unwrap().clone()
    }
    fn set(b: &mut Bench, id: u8, s: &str) {
        b.app.dialog.as_mut().unwrap().set(id, s);
    }

    #[test]
    fn place_and_size() {
        let (mut b, id) = bench();
        b.app.key(Key::F4, Mods::default(), None);
        b.paint();
        assert_eq!(b.app.dialog.as_ref().unwrap().text(WIDTH), "7,06");
        set(&mut b, X, "2,54");
        set(&mut b, WIDTH, "ancho");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.as_ref().unwrap().note.is_some());
        set(&mut b, WIDTH, "5,08");
        b.app.dialog_action(Act::Toggle(KEEP));
        set(&mut b, TURN, "30");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let f = shape(&mut b, id);
        assert!((f.bbox[0] - 72.).abs() < 0.05 && (f.bbox[2] - 144.).abs() < 0.05 && (f.bbox[3] - 72.).abs() < 0.05 && (f.rotation - 30.).abs() < 0.01 && f.look.keep_ratio, "{f:?}");
        b.app.make(Action::Undo);
        let f = shape(&mut b, id);
        assert!((f.bbox[2] - 200.).abs() < 0.05 && f.rotation == 0. && !f.look.keep_ratio);
    }
    #[test]
    fn the_other_side_follows_with_the_proportion_kept() {
        let (mut b, id) = bench();
        b.app.key(Key::F4, Mods::default(), None);
        b.paint();
        b.app.dialog_action(Act::Toggle(KEEP));
        let text = |b: &Bench, id: u8| b.app.dialog.as_ref().unwrap().text(id).to_string();
        let write = |b: &mut Bench, id: u8, s: &str| {
            b.app.dialog.as_mut().unwrap().focus = id;
            set(b, id, s);
            b.paint();
        };
        write(&mut b, WIDTH, "5,08");
        assert_eq!(text(&b, HEIGHT), "2,54");
        write(&mut b, HEIGHT, "5,08");
        assert_eq!(text(&b, WIDTH), "10,16");
        // Without the proportion, what is seen is what it gets.
        b.app.dialog_action(Act::Toggle(KEEP));
        write(&mut b, HEIGHT, "2,54");
        assert_eq!(text(&b, WIDTH), "10,16");
        b.app.dialog_action(Act::Accept);
        let f = shape(&mut b, id).bbox;
        assert!((f[2] - 288.).abs() < 0.05 && (f[3] - 72.).abs() < 0.05, "{f:?}");
    }
    #[test]
    fn a_drawing_to_scale_is_measured_as_what_it_stands_for() {
        let (mut b, id) = bench();
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        e.set_scale(Scale::new(1, 50, ooxml::drawing_scale::Unit::M).unwrap()).unwrap();
        b.app.key(Key::F4, Mods::default(), None);
        b.paint();
        // 200 points are 7.06 cm of paper.
        assert_eq!(b.app.dialog.as_ref().unwrap().text(WIDTH), "3,53");
        set(&mut b, WIDTH, "4");
        set(&mut b, HEIGHT, "250 cm");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
        let f = shape(&mut b, id).bbox;
        let cm = 72. / 2.54;
        assert!((f[0] - 100.).abs() < 0.05 && (f[2] - 8. * cm).abs() < 0.05 && (f[3] - 5. * cm).abs() < 0.05, "{f:?}");
    }
    #[test]
    fn placed_from_another_point_and_turned_around_it() {
        let (mut b, id) = bench();
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.05);
        b.app.key(Key::F4, Mods::default(), None);
        b.paint();
        // What was typed stays when the point changes, and the rest shows where that point is.
        set(&mut b, X, "2,54");
        b.app.dialog_action(Act::Choose(BASE, 8));
        b.paint();
        assert_eq!([X, X + 1].map(|k| b.app.dialog.as_ref().unwrap().text(k).to_string()), ["2,54", "7,06"]);
        set(&mut b, X, "10,58");
        set(&mut b, WIDTH, "5,08");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
        // The corner at the bottom right goes to 300 points.
        let f = shape(&mut b, id).bbox;
        assert!(near(f, [156., 100., 144., 100.]), "{f:?}");
        b.app.make(Action::Undo);
        b.paint();
        // A quarter turn around the corner at the top left: the box ends up to its left.
        b.app.key(Key::F4, Mods::default(), None);
        b.app.dialog_action(Act::Choose(PIVOT, 0));
        set(&mut b, TURN, "90");
        b.app.dialog_action(Act::Accept);
        let f = shape(&mut b, id);
        assert!(f.rotation == 90. && near(f.bbox, [-50., 150., 200., 100.]), "{f:?}");
        // And back, around the same corner, which is still at the same point.
        b.app.key(Key::F4, Mods::default(), None);
        b.app.dialog_action(Act::Choose(PIVOT, 0));
        set(&mut b, TURN, "0");
        b.app.dialog_action(Act::Accept);
        let f = shape(&mut b, id);
        assert!(f.rotation == 0. && near(f.bbox, [100., 100., 200., 100.]), "{f:?}");
    }
    #[test]
    fn the_leg_of_a_connector() {
        use presentation::edit::{ConnectorKind, Union};
        let (mut b, id) = bench();
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        let other = e.insert_shape(0, 0, [500., 300., 100., 50.]).unwrap();
        let glue = [Some(Union { shape: id, position: 3 }), Some(Union { shape: other, position: 1 })];
        let c = e.insertar_conector(0, (0., 0.), (1., 1.), ["none"; 2], glue, ConnectorKind::Standard).unwrap();
        v.sel = vec![c];
        b.paint();
        b.app.make(obj(OpO::Format(PLACE)));
        b.paint();
        assert_eq!(b.app.dialog.as_ref().unwrap().text(LEG), "0");
        set(&mut b, LEG, "-2,54");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        assert!(matches!(e.connector_leg(0, c), Some(Leg::Middle(x)) if (x + 72.).abs() < 0.05));
        // The one of a shape does not have it.
        b.app.slides().unwrap().sel = vec![id];
        b.app.make(obj(OpO::Format(PLACE)));
        assert!(b.app.dialog.as_ref().unwrap().text(LEG).is_empty());
    }
    #[test]
    fn frame_and_effects() {
        let (mut b, id) = bench();
        b.app.make(obj(OpO::Format(FRAME)));
        b.paint();
        set(&mut b, INSET, "1");
        set(&mut b, COLUMNS, "2");
        b.app.dialog_action(Act::Choose(ANCHOR, 2));
        b.app.dialog_action(Act::Choose(FIT, 1));
        b.app.dialog_action(Act::Choose(TABS, 2));
        b.app.dialog_action(Act::Toggle(WITH_SHADOW));
        b.paint();
        set(&mut b, DISTANCE, "6");
        set(&mut b, TRANSPARENCY, "40");
        set(&mut b, CORNER, "0,5");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
        let f = shape(&mut b, id);
        let t = f.text.unwrap().frame;
        assert_eq!((t.columns, t.anchor, t.fit), (2, 2, Fit::Shrink));
        assert!((t.insets[0] - 28.35).abs() < 0.05);
        assert!((f.look.shadow.unwrap().distance - 6.).abs() < 0.05 && (f.look.transparency.unwrap() - 0.4).abs() < 0.01 && (f.look.corner.unwrap() - 14.17).abs() < 0.1);
        b.app.make(Action::Undo);
        let f = shape(&mut b, id);
        assert!(f.look.shadow.is_none() && f.text.unwrap().frame.columns == 1);
    }
    #[test]
    fn glow_soft_edges_reflection_and_which_way_the_text_runs() {
        let (mut b, id) = bench();
        b.app.make(obj(OpO::Format(FRAME)));
        b.app.dialog_action(Act::Toggle(CENTERED));
        b.app.dialog_action(Act::Choose(WAY, 2));
        b.paint();
        b.app.dialog_action(Act::Choose(TABS, 2));
        for k in [GLOW, SOFT, MIRROR] {
            b.app.dialog_action(Act::Toggle(k));
        }
        b.paint();
        set(&mut b, GLOW_SIZE, "12");
        set(&mut b, GLOW_SEE, "25");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
        let f = shape(&mut b, id);
        assert_eq!(f.look.shine, Shine { glow: Some((0xFFC000, 0.75, 12.)), soft: Some(5.), mirror: true });
        let t = f.text.unwrap().frame;
        assert!(t.centered && t.way == Way::Up);
        b.app.make(Action::Undo);
        let f = shape(&mut b, id);
        assert!(f.look.shine == Shine::default() && !f.text.unwrap().frame.centered);
    }
    #[test]
    fn several_at_once_only_change_what_is_written() {
        let (mut b, id) = bench();
        let v = b.app.slides().unwrap();
        let other = v.editor.as_mut().unwrap().insert_shape(0, 2, [400., 200., 50., 60.]).unwrap();
        v.sel = vec![id, other];
        b.paint();
        b.app.make(obj(OpO::Format(PLACE)));
        assert_eq!(b.app.dialog.as_ref().unwrap().text(X), "");
        set(&mut b, HEIGHT, "2,54");
        b.app.dialog_action(Act::Accept);
        let (f, g) = (shape(&mut b, id), shape(&mut b, other));
        assert!((f.bbox[3] - 72.).abs() < 0.05 && (g.bbox[3] - 72.).abs() < 0.05 && (g.bbox[0] - 400.).abs() < 0.05 && (g.bbox[2] - 50.).abs() < 0.05);
    }
}
