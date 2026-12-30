//! The area dialog: what fills the chosen shapes. A colour, a gradient of up to ten, lines, points
//! or a picture.
use super::super::dialog::docked::{named, narrow_rows};
use super::super::dialog::{whole, Act, Content, Control, Dialog};
use super::super::measures;
use super::super::writer_layout::restyle::Home;
use super::draw_style::{changed, tag};
use super::objects::{cm, trim};
use super::*;
use presentation::edit::{PicturePlace, CORNERS};
use presentation::{FillLook, Gradient, Spread, Stops, MAX_STOPS};
use render::pattern::PATTERNS;

const COLOR: u8 = 11;
const TRANSPARENCY: u8 = 13;
const KIND: u8 = 20;
const SECOND: u8 = 21;
const SPREAD: u8 = 22;
const ANGLE: u8 = 23;
const LINES: u8 = 24;
const DISTANCE: u8 = 25;
const BACK: u8 = 26;
/// The centre of a gradient: across and down.
const CENTER: u8 = 27;
const ADD: u8 = 29;
const PRESET: u8 = 30;
const PLACE: u8 = 31;
const SIZE: u8 = 32;
/// Its height, and how far it is moved to each side.
const TILE: [u8; 3] = [90, 91, 92];
const CORNER: u8 = 33;
const PICTURE: u8 = 34;
/// Ten of each: the colours of a gradient, where they are, how much is seen through and the
/// button that takes them away.
const STOP: u8 = 40;
const AT: u8 = 50;
const SEE: u8 = 60;
const DROP: u8 = 70;

/// Kinds of area, in the order of the list.
const KINDS: [&str; 6] = ["Sin relleno", "Color liso", "Degradado", "Trama", "Patrón", "Imagen"];
const GRADIENT: usize = 2;
const HATCH: usize = 3;
const PATTERN: usize = 4;
const IMAGE: usize = 5;
/// Something that is not made here: only offered to leave it as it is.
const AS_IS: usize = KINDS.len();
/// Several shapes with different kinds.
const BLANK: usize = usize::MAX;
const SPREADS: [Spread; 4] = [Spread::Linear, Spread::Mirrored, Spread::Radial, Spread::Rectangular];
/// The sample.
const SAMPLE: (f32, f32) = (190., 56.);
/// Letters of the name of a file that fit.
const LONG: usize = 24;

/// A picture chosen for the dialog.
pub(super) struct Chosen {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub name: String,
}
struct AreaDialog {
    home: Home,
    /// The shapes.
    shapes: Vec<u32>,
    kind: usize,
    color: u32,
    gradient: Gradient,
    /// Lines or points, and what is behind.
    front: u32,
    back: Option<u32>,
    crossed: bool,
    preset: usize,
    distance: f32,
    angle: f32,
    transparency: f32,
    /// How a picture goes, as in the list; and the one just chosen.
    place: usize,
    corner: u8,
    picture: Option<Chosen>,
    first: FillLook,
    first_place: PicturePlace,
    /// The shapes are not filled alike and none has been chosen for all; and nor are they seen
    /// through alike.
    vague: bool,
    several: bool,
    /// The background of the page instead of shapes, and whether it is that of a drawing.
    page: Option<bool>,
}
/// What a page can have here; its pictures have an order of their own.
const OF_PAGE: [usize; 4] = [0, 1, GRADIENT, PATTERN];
/// What a shape of a text can: its files have no hatches.
const OF_TEXT: [usize; 5] = [0, 1, GRADIENT, PATTERN, IMAGE];

impl App {
    pub(in crate::ui::impress) fn open_area_dialog(&mut self) {
        let Some(s) = self.shapes_to_style() else { return };
        let Some(id) = s.iter().find(|f| !f.line).map(|f| f.id) else { return self.notify("Elige antes una forma con relleno") };
        let Some(v) = self.slides() else { return };
        (v.extra.fill_ask, v.extra.fill_picture) = (None, vec![]);
        let i = v.current;
        let first_place = v.editor.as_mut().and_then(|e| e.picture_place(i, id)).unwrap_or_default();
        let shapes: Vec<u32> = s.iter().filter(|f| !f.line).map(|f| f.id).collect();
        self.open_area_of(Home::Slides, shapes, &fills(&s), first_place, None);
    }
    /// The same for the shapes of a text. False if they are not of those that can be changed so.
    pub(in crate::ui) fn open_area_of_text(&mut self) -> bool {
        let Some((s, mut a)) = self.text_shapes() else { return false };
        // A line has nothing to fill.
        if s.iter().all(|f| f.line) {
            return false;
        }
        let place = if s[0].line { None } else { a.editor.picture_place(0, a.id) };
        let shapes = s.iter().filter(|f| !f.line).map(|f| f.id).collect();
        self.open_area_of(Home::Text, shapes, &fills(&s), place.unwrap_or_default(), None);
        true
    }
    /// The same for the background of the page in view.
    pub(in crate::ui) fn open_background_dialog(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let (i, drawing) = (v.current, v.is_drawing());
        let Some(look) = v.editor.as_mut().map(|e| e.background_look(i)) else { return };
        self.open_area_of(Home::Slides, vec![], &[(look, 0.)], PicturePlace::default(), Some(drawing));
    }
    fn open_area_of(&mut self, home: Home, shapes: Vec<u32>, looks: &[(FillLook, f32)], first_place: PicturePlace, page: Option<bool>) {
        let Some(&(first, transparency)) = looks.first() else { return };
        let (vague, several) = (looks.iter().any(|l| l.0 != first), looks.iter().any(|l| l.1 != transparency));
        let color = 0x4472C4;
        let mut d = AreaDialog { home, shapes, kind: 1, color, gradient: Gradient { angle: 90., ..Gradient::two(color, 0xFFFFFF) }, front: color, back: None, crossed: false, preset: 0, distance: 8.5, angle: 45., transparency, place: 0, corner: 0, picture: None, first, first_place, vague, several, page };
        let (mut size, mut moved) = ([100.; 2], [0.; 2]);
        match first_place {
            PicturePlace::Stretched => {}
            PicturePlace::Covering => d.place = 1,
            PicturePlace::Tiled { size: s, corner, moved: m } => (d.place, d.corner, size, moved) = (2, corner, s, m),
            PicturePlace::Once => d.place = 3,
        }
        match first {
            FillLook::Nothing => d.kind = 0,
            FillLook::Solid(c) => (d.color, d.front, d.gradient.stops) = (c, c, Stops::two(c, 0xFFFFFF)),
            FillLook::Gradient(g) => (d.kind, d.gradient) = (GRADIENT, g),
            FillLook::Hatch { color, back, angle, distance, lines } => (d.kind, d.front, d.back, d.crossed, d.angle, d.distance) = (HATCH, color, back, lines > 1, angle, distance),
            FillLook::Pattern { prst, front, back } => (d.kind, d.front, d.back, d.preset) = (PATTERN, front, Some(back), PATTERNS.iter().position(|p| *p == prst).unwrap_or(0)),
            FillLook::Picture => d.kind = IMAGE,
            FillLook::Other => d.kind = AS_IS,
        }
        if vague && !looks.iter().all(|l| matches!(l.0, FillLook::Solid(_))) {
            d.kind = BLANK;
        }
        let mut was = vec![(TRANSPARENCY, if several { String::new() } else { trim(d.transparency * 100.) }), (DISTANCE, cm(d.distance)), (SIZE, trim(size[0])), (TILE[0], trim(size[1])), (TILE[1], cm(moved[0])), (TILE[2], cm(moved[1]))];
        was.extend(d.stop_fields());
        was.push((ANGLE, trim(if d.kind == HATCH { d.angle } else { d.gradient.angle })));
        self.open_dialog(Box::new(d), was, KIND);
    }
}

/// How each one is filled, but for the lines.
fn fills(s: &[ShapeView]) -> Vec<(FillLook, f32)> {
    s.iter().filter(|f| !f.line).map(|f| (f.look.fill, f.look.transparency.unwrap_or(0.))).collect()
}
/// The number of a field; the one it had, exactly, if the field says the same.
fn value(d: &Dialog, id: u8, now: f32, lo: f64, hi: f64) -> Result<f32, String> {
    if d.text(id).trim() == trim(now) {
        return Ok(now);
    }
    Ok(changed(d, &[], id, lo, hi)?.unwrap_or(0.))
}

impl AreaDialog {
    /// The kinds it offers, if not all.
    fn offered(&self) -> Option<&'static [usize]> {
        match (self.page, self.home) {
            (Some(_), _) => Some(&OF_PAGE),
            // A hatch of a text is one that came from an ODT.
            (_, Home::Text) if !matches!(self.first, FillLook::Hatch { .. }) => Some(&OF_TEXT),
            _ => None,
        }
    }
    fn center(&self) -> [f32; 2] {
        let f = self.gradient.focus;
        [(f[0] + f[2]) * 50., (f[1] + f[3]) * 50.]
    }
    fn stop_fields(&self) -> Vec<(u8, String)> {
        let mut v: Vec<(u8, String)> = self.gradient.stops.iter().enumerate().flat_map(|(k, s)| [(AT + k as u8, trim(s.0 * 100.)), (SEE + k as u8, trim((1. - s.2) * 100.))]).collect();
        v.extend(self.center().iter().zip(CENTER..).map(|(c, id)| (id, trim(*c))));
        v
    }
    /// Whether the places of the colours are worth showing.
    fn placed(&self) -> bool {
        let s = &self.gradient.stops;
        s.len() != 2 || (s[0].0, s[1].0) != (0., 1.)
    }
    /// The gradient with what the fields say.
    fn gradient(&self, d: &Dialog) -> Result<Gradient, String> {
        let mut g = self.gradient;
        let mut v = g.stops.to_vec();
        for (k, s) in v.iter_mut().enumerate() {
            let k = k as u8;
            if self.placed() {
                s.0 = value(d, AT + k, s.0 * 100., 0., 100.)? / 100.;
            }
            s.2 = 1. - value(d, SEE + k, (1. - s.2) * 100., 0., 100.)? / 100.;
        }
        g.stops = Stops::new(&v).ok_or("un degradado necesita colores")?;
        match g.spread {
            Spread::Linear | Spread::Mirrored => (g.angle, g.focus) = (value(d, ANGLE, g.angle, -360., 360.)?.rem_euclid(360.), [0.5; 4]),
            _ => {
                let was = self.center();
                let c = [value(d, CENTER, was[0], 0., 100.)?, value(d, CENTER + 1, was[1], 0., 100.)?];
                g.angle = 0.;
                if c != was || g.spread == Spread::Radial {
                    g.focus = [c[0] / 100., c[1] / 100., c[0] / 100., c[1] / 100.];
                }
            }
        }
        Ok(g)
    }
    /// What the dialog says, and its transparency; `None` for what has no colours.
    fn look(&self, d: &Dialog) -> Result<Option<(FillLook, f32)>, String> {
        Ok(Some(match self.kind {
            0 => (FillLook::Nothing, 0.),
            1 => (FillLook::Solid(self.color), value(d, TRANSPARENCY, self.transparency * 100., 0., 100.)? / 100.),
            GRADIENT => (FillLook::Gradient(self.gradient(d)?), 0.),
            HATCH => {
                let distance = if d.text(DISTANCE).trim() == cm(self.distance) { self.distance } else { measures::between(d.text(DISTANCE), 0.02 * measures::CM..=10. * measures::CM)? };
                (FillLook::Hatch { color: self.front, back: self.back, angle: value(d, ANGLE, self.angle, -360., 360.)?, distance, lines: 1 + self.crossed as u8 }, 0.)
            }
            PATTERN => (FillLook::Pattern { prst: PATTERNS[self.preset], front: self.front, back: self.back.unwrap_or(0xFFFFFF) }, 0.),
            _ => return Ok(None),
        }))
    }
    fn set_stops(&mut self, d: &mut Dialog, v: &[(f32, u32, f32)]) {
        if let Some(s) = Stops::new(v) {
            self.gradient.stops = s;
            self.stop_fields().iter().for_each(|(id, s)| d.set(*id, s));
        }
    }
    fn gradient_rows(&self, v: &mut Vec<Vec<Control>>) {
        let g = &self.gradient;
        let selected = SPREADS.iter().position(|s| *s == g.spread).unwrap_or(0);
        v.push(vec![tag("Tipo"), Control::Dropdown { id: SPREAD, width: 190., options: vec![crate::lang::tr("Lineal").into(), crate::lang::tr("Reflejado").into(), crate::lang::trc("degradado", "Radial").into(), crate::lang::tr("Rectangular").into()], selected }]);
        let col = |w: f32, c: Control| Control::Column(w, vec![vec![c]]);
        let label = |w: f32, s: &str| col(w, Control::Label(crate::lang::tr(s).into()));
        let placed = self.placed();
        let mut head = vec![label(80., "Color"), label(140., "Transparencia (%)")];
        if placed {
            head.push(label(110., "Posición (%)"));
        }
        v.push(head);
        for (k, s) in g.stops.iter().enumerate() {
            let k = k as u8;
            let mut row = vec![col(80., Control::Color { id: STOP + k, color: Some(s.1) }), col(140., Control::TextField { id: SEE + k, width: 70. })];
            if placed {
                row.push(col(110., Control::TextField { id: AT + k, width: 70. }));
            }
            if g.stops.len() > 2 {
                row.push(Control::Button { id: DROP + k, text: "Quitar".into() });
            }
            v.push(row);
        }
        if g.stops.len() < MAX_STOPS {
            v.push(vec![Control::Button { id: ADD, text: "Añadir un color".into() }]);
        }
        let field = |id: u8| Control::TextField { id, width: 70. };
        v.push(match g.spread {
            Spread::Linear | Spread::Mirrored => vec![tag("Ángulo (°)"), field(ANGLE)],
            _ => vec![tag("Centro (%)"), field(CENTER), field(CENTER + 1)],
        });
    }
}

/// The name of a pattern.
fn pattern_name(prst: &str) -> String {
    if let Some(n) = prst.strip_prefix("pct") {
        return trf!("Puntos al {} %", n);
    }
    crate::lang::tr(match prst {
        "smCheck" => "Cuadros pequeños",
        "lgCheck" => "Cuadros grandes",
        "dotGrid" => "Rejilla de puntos",
        "dotDmnd" => "Rombos de puntos",
        "openDmnd" => "Rombos",
        "solidDmnd" => "Rombos rellenos",
        "smConfetti" => "Confeti pequeño",
        "lgConfetti" => "Confeti grande",
        "horzBrick" => "Ladrillos",
        "diagBrick" => "Ladrillos en diagonal",
        "plaid" => "Tela escocesa",
        "sphere" => "Esferas",
        "weave" => "Tejido",
        "divot" => "Hierba",
        "shingle" => "Tejas",
        "wave" => "Ondas",
        "trellis" => "Celosía",
        _ => "Zigzag",
    })
    .into()
}

impl Content for AreaDialog {
    fn limits(&self, id: u8) -> Option<(f64, f64)> {
        Some(match id {
            TRANSPARENCY | CENTER | 28 | AT..DROP => (0., 100.),
            SIZE | 90 => (1., 1000.),
            91 | 92 => (f64::MIN, f64::MAX),
            _ => return None,
        })
    }
    fn title(&self) -> String {
        match self.page {
            Some(true) => "Fondo de la página",
            Some(false) => "Fondo de la diapositiva",
            None => "Área",
        }
        .into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn brief(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let mut v = narrow_rows(self.rows(d).into_iter().take(if self.kind == GRADIENT { 2 } else { usize::MAX }).collect());
        if self.kind == GRADIENT {
            let colors: Vec<Control> = self.gradient.stops.iter().enumerate().map(|(k, s)| Control::Color { id: STOP + k as u8, color: Some(s.1) }).collect();
            let mut colors = colors.into_iter().peekable();
            while colors.peek().is_some() {
                v.push(colors.by_ref().take(3).collect());
            }
            if matches!(self.gradient.spread, Spread::Linear | Spread::Mirrored) {
                v.push(named("Ángulo (°)", Control::TextField { id: ANGLE, width: 70. }));
            }
        }
        v
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let list = |s: &[&str]| s.iter().map(|s| crate::lang::tr(s).to_string()).collect::<Vec<_>>();
        let color = |s: &str, id: u8, c: Option<u32>| vec![tag(s), Control::Color { id, color: c }];
        let field = |s: &str, id: u8| vec![tag(s), Control::TextField { id, width: 80. }];
        let mut kinds = list(&KINDS);
        // Not that of the slides.
        kinds[4] = crate::lang::trc("relleno", "Patrón").into();
        if self.first == FillLook::Other {
            kinds.extend(list(&["Otro"]));
        }
        let mut selected = self.kind;
        if self.page.is_some() {
            kinds[0] = crate::lang::tr("Sin fondo propio").into();
        }
        if let Some(of) = self.offered() {
            selected = if self.kind == BLANK { BLANK } else { of.iter().position(|k| *k == self.kind).unwrap_or(of.len()) };
            kinds = of.iter().copied().chain(AS_IS..kinds.len()).map(|k| std::mem::take(&mut kinds[k])).collect();
        }
        let mut v = vec![vec![tag("Relleno"), Control::Dropdown { id: KIND, width: 190., options: kinds, selected }]];
        match self.kind {
            0 if self.page.is_some() => v.push(vec![Control::Text(crate::lang::tr("Se ve el fondo del patrón, si lo tiene. Elige un relleno en la lista para poner uno propio.").into())]),
            1 => {
                v.push(color("Color", COLOR, Some(self.color).filter(|_| !self.vague)));
                if self.page.is_none() {
                    v.push(field("Transparencia (%)", TRANSPARENCY));
                }
            }
            GRADIENT => self.gradient_rows(&mut v),
            HATCH => {
                v.push(vec![tag("Tipo"), Control::Dropdown { id: LINES, width: 190., options: vec![crate::lang::trc("menú", "Líneas").into(), crate::lang::tr("Líneas cruzadas").into()], selected: self.crossed as usize }]);
                v.push(color("Color de las líneas", SECOND, Some(self.front)));
                v.push(color("Color de fondo", BACK, self.back));
                v.push(field("Ángulo (°)", ANGLE));
                v.push(field("Separación (cm)", DISTANCE));
            }
            PATTERN => {
                v.push(vec![tag("Tipo"), Control::Dropdown { id: PRESET, width: 190., options: PATTERNS.iter().map(|p| pattern_name(p)).collect(), selected: self.preset }]);
                v.push(color("Color", SECOND, Some(self.front)));
                v.push(color("Color de fondo", BACK, Some(self.back.unwrap_or(0xFFFFFF))));
            }
            IMAGE => {
                let mut row = vec![tag("Imagen"), Control::Button { id: PICTURE, text: "Elegir…".into() }];
                if let Some(p) = &self.picture {
                    row.push(Control::Label(if p.name.chars().count() > LONG { p.name.chars().take(LONG).chain(['…']).collect() } else { p.name.clone() }));
                }
                v.push(row);
                v.push(vec![tag("Colocación"), Control::Dropdown { id: PLACE, width: 190., options: list(&["Estirada", "Llenar sin deformar", "En mosaico", "Una vez, a su tamaño"]), selected: self.place }]);
                if self.place == 2 {
                    let two = |s: &str, id: u8, t: &str, id2: u8| {
                        let mut r = field(s, id);
                        r.extend([Control::Label(t.into()), Control::TextField { id: id2, width: 80. }]);
                        r
                    };
                    v.push(two("Ancho (%)", SIZE, "Alto (%)", TILE[0]));
                    let corners = ["Arriba a la izquierda", "Arriba", "Arriba a la derecha", "Izquierda", "En el centro", "Derecha", "Abajo a la izquierda", "Abajo", "Abajo a la derecha"];
                    v.push(vec![tag("Empieza"), Control::Dropdown { id: CORNER, width: 190., options: list(&corners), selected: self.corner as usize }]);
                    v.push(two("A la derecha (cm)", TILE[1], "Hacia abajo (cm)", TILE[2]));
                }
            }
            _ => {}
        }
        if let (GRADIENT..=PATTERN, Ok(Some((look, _)))) = (self.kind, self.look(d)) {
            v.push(vec![tag("Muestra"), Control::Area(Box::new(look), SAMPLE)]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(KIND, k) => {
                let k = self.offered().map_or((k as usize).min(AS_IS), |of| of.get(k as usize).copied().unwrap_or(AS_IS));
                // The angle of a gradient is not the one of a hatch.
                if k != self.kind && matches!(k, GRADIENT | HATCH) {
                    d.set(ANGLE, &trim(if k == GRADIENT { self.gradient.angle } else { self.angle }));
                }
                // Of a plain colour already, each in its own: it is choosing the colour what makes them alike.
                (self.kind, self.vague) = (k, self.vague && k == 1 && k == self.kind);
            }
            Act::Choose(SPREAD, k) => self.gradient.spread = SPREADS[k as usize % SPREADS.len()],
            Act::Choose(LINES, k) => self.crossed = k == 1,
            Act::Choose(PRESET, k) => self.preset = k as usize % PATTERNS.len(),
            Act::Choose(PLACE, k) => self.place = k as usize % 4,
            Act::Choose(CORNER, k) => self.corner = k as u8 % CORNERS.len() as u8,
            Act::Color(COLOR, c) => (self.color, self.vague) = (c.unwrap_or(self.color), self.vague && c.is_none()),
            Act::Color(SECOND, c) => self.front = c.unwrap_or(self.front),
            Act::Color(BACK, c) => self.back = c,
            Act::Color(id, Some(c)) if (STOP..AT).contains(&id) => {
                let mut v = self.gradient.stops.to_vec();
                if let Some(s) = v.get_mut((id - STOP) as usize) {
                    s.1 = c;
                    self.gradient.stops = Stops::new(&v).unwrap_or(self.gradient.stops);
                }
            }
            Act::Button(id) if id == ADD || (DROP..DROP + MAX_STOPS as u8).contains(&id) => {
                // With what is written so far.
                let mut v = match self.gradient(d) {
                    Ok(g) => g.stops.to_vec(),
                    Err(e) => return d.note = Some(e),
                };
                if id == ADD {
                    // In the middle of the widest gap, with the colour that is there now.
                    let gap = |k: &usize| v[k + 1].0 - v[*k].0;
                    let k = (0..v.len() - 1).max_by(|a, b| gap(a).total_cmp(&gap(b)).then(b.cmp(a))).unwrap_or(0);
                    let (a, b) = (v[k], v[(k + 1).min(v.len() - 1)]);
                    v.insert(k + 1, ((a.0 + b.0) / 2., ooxml::theme::mix(a.1, b.1, 0.5), (a.2 + b.2) / 2.));
                } else if v.len() > 2 && ((id - DROP) as usize) < v.len() {
                    v.remove((id - DROP) as usize);
                }
                self.set_stops(d, &v);
            }
            Act::Button(PICTURE) if self.home == Home::Text => app.ask_area_picture(),
            Act::Button(PICTURE) => {
                if let Some(v) = app.slides() {
                    v.extra.fill_ask = Some(true);
                    v.extra.fill_picture = self.shapes.clone();
                }
            }
            _ => {}
        }
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        match x.downcast::<Result<Chosen, String>>().map(|x| *x) {
            Ok(Ok(p)) => (self.picture, d.note) = (Some(p), None),
            Ok(Err(e)) => d.note = Some(trf!("No se ha puesto la imagen: {}", e)),
            Err(_) => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if self.kind == AS_IS {
            return Ok(());
        }
        if let (true, Some((fill, _))) = (self.page.is_some(), self.look(d)?) {
            if fill != self.first {
                app.with_slides(|v, _| {
                    let slides = v.picked();
                    v.editor.as_mut().ok_or("no se puede editar")?.set_backgrounds(&slides, presentation::edit::Background::Fill(fill))
                });
            }
            return Ok(());
        }
        // Nothing for all of them: at most, how much is seen through them.
        if self.vague {
            let Some(t) = changed(d, &[], TRANSPARENCY, 0., 100.)?.filter(|t| self.kind == 1 && (self.several || trim(*t) != trim(self.transparency * 100.))) else { return Ok(()) };
            let t = whole(t.into())? as u8;
            return app.restyle(self.home, &self.shapes, &|e, i, s| e.set_transparency(i, &ids(s), t));
        }
        if let Some((fill, transparency)) = self.look(d)? {
            // Left blank, each one keeps its own.
            if self.several && self.kind == 1 && d.text(TRANSPARENCY).trim().is_empty() {
                return app.restyle(self.home, &self.shapes, &|e, i, s| s.iter().try_for_each(|f| e.set_fill(i, &[f.id], &fill, f.look.transparency.unwrap_or(0.))));
            }
            if self.shapes.len() == 1 && fill == self.first && (self.kind != 1 || transparency == self.transparency) {
                return Ok(());
            }
            return app.restyle(self.home, &self.shapes, &|e, i, s| e.set_fill(i, &ids(s), &fill, transparency));
        }
        let place = match self.place {
            0 => PicturePlace::Stretched,
            1 => PicturePlace::Covering,
            2 => {
                let (size, moved) = if let PicturePlace::Tiled { size, moved, .. } = self.first_place { (size, moved) } else { ([100.; 2], [0.; 2]) };
                // What was not typed stays as exact as it was.
                let part = |id: u8, k: usize| Ok::<_, String>(if d.text(id).trim() == trim(size[k]) { size[k] } else { changed(d, &[], id, 1., 1000.)?.unwrap_or(100.) });
                let far = |id: u8, k: usize| match d.text(id).trim() {
                    "" => Ok(0.),
                    s if s == cm(moved[k]) => Ok(moved[k]),
                    s => measures::between(s, -100. * measures::CM..=100. * measures::CM),
                };
                PicturePlace::Tiled { size: [part(SIZE, 0)?, part(TILE[0], 1)?], corner: self.corner, moved: [far(TILE[1], 0)?, far(TILE[2], 1)?] }
            }
            _ => PicturePlace::Once,
        };
        if self.picture.is_none() && self.first != FillLook::Picture {
            return Err("elige antes una imagen".into());
        }
        let picture = self.picture.take();
        if picture.is_none() && place == self.first_place {
            return Ok(());
        }
        app.restyle(self.home, &self.shapes, &|e, i, s| {
            if let Some(p) = &picture {
                e.set_picture_fill(i, &ids(s), p.bytes.clone(), p.ext)?;
                if place == PicturePlace::Stretched {
                    return Ok(());
                }
            }
            e.set_picture_place(i, &s.iter().map(|f| (f.id, f.bbox)).collect::<Vec<_>>(), place)
        })
    }
}
fn ids(s: &[ShapeView]) -> Vec<u32> {
    s.iter().map(|f| f.id).collect()
}
