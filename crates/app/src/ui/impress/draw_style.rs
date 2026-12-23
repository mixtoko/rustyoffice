//! The line and the area dialogs: every value of the outline and of the fill of the chosen
//! shapes. Only what is touched is changed, so shapes that differ keep what they had.
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::draw_cmds::DrawCmd;
use super::super::measures;
use super::objects::{cm, trim};
use super::*;
use presentation::edit::{LineChange, ARROWHEADS, DASHES};
use presentation::{FillLook, LineLook};

const ON: u8 = 10;
const COLOR: u8 = 11;
const WIDTH: u8 = 12;
const TRANSPARENCY: u8 = 13;
const DASH: u8 = 14;
const BEGIN: u8 = 15;
const END: u8 = 16;
const KIND: u8 = 20;
const SECOND: u8 = 21;
const RADIAL: u8 = 22;
const ANGLE: u8 = 23;
const LINES: u8 = 24;
const DISTANCE: u8 = 25;
const BACK: u8 = 26;

fn tag(s: &str) -> Control {
    Control::Column(170., vec![vec![Control::Label(units::label(s))]])
}
fn names(v: &[(&str, &str)]) -> Vec<String> {
    v.iter().map(|x| crate::lang::tr(x.0).to_string()).collect()
}
fn index(v: &[(&str, &str)], k: &str) -> usize {
    v.iter().position(|x| x.1 == k).unwrap_or(0)
}
/// The number in a field, between two others, if it was changed.
fn changed(d: &Dialog, was: &[(u8, String)], id: u8, lo: f64, hi: f64) -> Result<Option<f32>, String> {
    let s = d.text(id).trim();
    if s.is_empty() || was.iter().any(|w| w.0 == id && w.1 == s) {
        return Ok(None);
    }
    number(s).filter(|v| (lo..=hi).contains(v)).map(|v| Some(v as f32)).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", s, trim(lo as f32), trim(hi as f32)))
}

struct LineDialog {
    ids: Vec<u32>,
    /// What each one shows.
    looks: Vec<(u32, f32)>,
    was: Vec<(u8, String)>,
    /// Now and at first: with a line, its colour, its dashes and its ends.
    now: (bool, Option<u32>, usize, [usize; 2]),
    first: (bool, Option<u32>, usize, [usize; 2]),
    /// All of them have ends to put heads on.
    open: bool,
}

struct AreaDialog {
    ids: Vec<u32>,
    was: Vec<(u8, String)>,
    kind: usize,
    colors: [u32; 2],
    back: Option<u32>,
    radial: bool,
    crossed: bool,
    first: FillLook,
}
/// Kinds of area, in the order of the list.
const KINDS: [&str; 4] = ["Sin relleno", "Color liso", "Degradado", "Trama"];
/// A picture, or something else that is not made here: only offered to leave it as it is.
const AS_IS: usize = KINDS.len();

impl App {
    /// The chosen shapes as drawn, ready to edit; it says why if there are none.
    fn shapes_to_style(&mut self) -> Option<Vec<ShapeView>> {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return None;
        }
        let ids = self.affected();
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
        v.ensure(fonts);
        let s: Vec<ShapeView> = ids.iter().filter_map(|id| v.shape(*id)).filter(|f| f.cells.is_empty()).cloned().collect();
        if s.is_empty() {
            self.notify("Elige antes una forma");
            return None;
        }
        Some(s)
    }
    pub(super) fn open_line_dialog(&mut self) {
        let Some(s) = self.shapes_to_style() else { return };
        let Some(v) = self.slides() else { return };
        let i = v.current;
        let Some((dash, ends)) = v.editor.as_mut().and_then(|e| e.line_marks(i, s[0].id)) else { return self.notify("Esta forma no tiene una línea propia") };
        let look = s[0].look.line.unwrap_or(LineLook { width: 0.75, ..Default::default() });
        // Several widths or transparencies: the field starts empty.
        let one = |f: &dyn Fn(&LineLook) -> f32| s.iter().filter_map(|x| x.look.line.as_ref()).all(|l| (f(l) - f(&look)).abs() < 0.01);
        let text = |same: bool, x: f32| if same { trim(x) } else { String::new() };
        let was = vec![(WIDTH, text(one(&|l| l.width), look.width)), (TRANSPARENCY, text(one(&|l| l.transparency), look.transparency * 100.))];
        let now = (s[0].look.line.is_some(), Some(look.color), index(&DASHES, dash), ends.map(|e| index(&ARROWHEADS, e)));
        let looks = s.iter().map(|x| x.look.line.map_or((look.color, look.transparency), |l| (l.color, l.transparency))).collect();
        let d = LineDialog { ids: s.iter().map(|f| f.id).collect(), looks, was: was.clone(), now, first: now, open: s.iter().any(|f| f.line || f.look.fill == FillLook::Nothing) };
        self.open_dialog(Box::new(d), was, WIDTH);
    }
    pub(super) fn open_area_dialog(&mut self) {
        let Some(s) = self.shapes_to_style() else { return };
        let look = s.iter().find(|f| !f.line).map(|f| f.look);
        let Some(look) = look else { return self.notify("Elige antes una forma con relleno") };
        let mut d = AreaDialog { ids: s.iter().filter(|f| !f.line).map(|f| f.id).collect(), was: vec![], kind: 1, colors: [0x4472C4, 0xFFFFFF], back: None, radial: false, crossed: false, first: look.fill };
        let (mut angle, mut distance) = (0., 8.5);
        match look.fill {
            FillLook::Nothing => d.kind = 0,
            FillLook::Solid(c) => d.colors[0] = c,
            FillLook::Gradient { from, to, angle: a, radial } => {
                (d.kind, d.colors, d.radial, angle) = (2, [from, to], radial, a);
            }
            FillLook::Hatch { color, back, angle: a, distance: s, lines } => {
                (d.kind, d.colors[0], d.back, d.crossed, angle, distance) = (3, color, back, lines > 1, a, s);
            }
            FillLook::Picture | FillLook::Other => d.kind = AS_IS,
        }
        let was = vec![(TRANSPARENCY, trim(look.transparency.unwrap_or(0.) * 100.)), (ANGLE, trim(angle)), (DISTANCE, cm(distance))];
        d.was = was.clone();
        self.open_dialog(Box::new(d), was, KIND);
    }
    /// Asks for the picture that will fill what is chosen.
    pub(in crate::ui) fn ask_picture_fill(&mut self) -> Option<WindowCommand> {
        let ids: Vec<u32> = self.shapes_to_style()?.iter().filter(|f| !f.line).map(|f| f.id).collect();
        if ids.is_empty() {
            self.notify("Elige antes una forma con relleno");
            return None;
        }
        self.slides()?.extra.fill_picture = ids;
        Some(WindowCommand::Image(self.tabs[self.current].id))
    }
    /// A picture chosen to fill shapes (instead of inserting it). True if it was that.
    pub(in crate::ui) fn picture_fill_from(&mut self, path: &Path) -> bool {
        let ids = self.slides().map(|v| std::mem::take(&mut v.extra.fill_picture)).unwrap_or_default();
        if ids.is_empty() {
            return false;
        }
        match crate::ui::pictures::from_file(path, &mut self.fonts).map(|p| (p.bytes, p.ext)) {
            Ok((b, ext)) => {
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_picture_fill(v.current, &ids, b, ext));
            }
            Err(e) => self.notify(trf!("No se ha puesto la imagen: {}", e)),
        }
        true
    }
}

impl Content for LineDialog {
    fn title(&self) -> String {
        "Línea".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Checkbox { id: ON, text: "Con línea".into(), on: self.now.0 }]];
        if !self.now.0 {
            return v;
        }
        v.push(vec![tag("Color"), Control::Color { id: COLOR, color: self.now.1 }]);
        v.push(vec![tag("Grosor (pt)"), Control::TextField { id: WIDTH, width: 80. }]);
        v.push(vec![tag("Transparencia (%)"), Control::TextField { id: TRANSPARENCY, width: 80. }]);
        v.push(vec![tag("Trazo"), Control::Dropdown { id: DASH, width: 190., options: names(&DASHES), selected: self.now.2 }]);
        if self.open {
            v.push(vec![tag("Principio"), Control::Dropdown { id: BEGIN, width: 190., options: names(&ARROWHEADS), selected: self.now.3[0] }]);
            v.push(vec![tag("Final"), Control::Dropdown { id: END, width: 190., options: names(&ARROWHEADS), selected: self.now.3[1] }]);
        }
        v
    }
    fn touch(&mut self, _app: &mut App, _d: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(ON) => self.now.0 = !self.now.0,
            Act::Color(COLOR, c) => self.now.1 = c.or(self.now.1),
            Act::Choose(DASH, k) => self.now.2 = k as usize % DASHES.len(),
            Act::Choose(k @ (BEGIN | END), x) => self.now.3[(k - BEGIN) as usize] = x as usize % ARROWHEADS.len(),
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (now, first) = (&self.now, &self.first);
        let mut c = LineChange::default();
        if !now.0 {
            if !first.0 {
                return Ok(());
            }
            c.on = Some(false);
        } else {
            c.on = (!first.0).then_some(true);
            c.color = now.1.filter(|_| now.1 != first.1);
            c.width = changed(d, &self.was, WIDTH, 0., 200.)?;
            c.transparency = changed(d, &self.was, TRANSPARENCY, 0., 100.)?.map(|t| t / 100.);
            c.dash = (now.2 != first.2).then(|| DASHES[now.2].1);
            c.ends = [0, 1].map(|k| (now.3[k] != first.3[k]).then(|| ARROWHEADS[now.3[k]].1));
        }
        if c != LineChange::default() {
            app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.change_line(v.current, &self.ids, &self.looks, &c));
        }
        Ok(())
    }
}

impl Content for AreaDialog {
    fn title(&self) -> String {
        "Área".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let list = |s: &[&str]| s.iter().map(|s| crate::lang::tr(s).to_string()).collect::<Vec<_>>();
        let color = |s: &str, id: u8, c: Option<u32>| vec![tag(s), Control::Color { id, color: c }];
        let field = |s: &str, id: u8| vec![tag(s), Control::TextField { id, width: 80. }];
        let mut kinds = list(&KINDS);
        match self.first {
            FillLook::Picture => kinds.extend(list(&["Imagen"])),
            FillLook::Other => kinds.extend(list(&["Otro"])),
            _ => {}
        }
        let mut v = vec![vec![tag("Relleno"), Control::Dropdown { id: KIND, width: 190., options: kinds, selected: self.kind }]];
        match self.kind {
            0 | AS_IS => {}
            1 => v.push(color("Color", COLOR, Some(self.colors[0]))),
            2 => {
                v.push(vec![tag("Tipo"), Control::Dropdown { id: RADIAL, width: 190., options: vec![crate::lang::tr("Lineal").into(), crate::lang::trc("degradado", "Radial").into()], selected: self.radial as usize }]);
                v.push(color(if self.radial { "Color del centro" } else { "Primer color" }, COLOR, Some(self.colors[0])));
                v.push(color(if self.radial { "Color del borde" } else { "Segundo color" }, SECOND, Some(self.colors[1])));
                if !self.radial {
                    v.push(field("Ángulo (°)", ANGLE));
                }
            }
            _ => {
                v.push(vec![tag("Tipo"), Control::Dropdown { id: LINES, width: 190., options: vec![crate::lang::trc("menú", "Líneas").into(), crate::lang::tr("Líneas cruzadas").into()], selected: self.crossed as usize }]);
                v.push(color("Color de las líneas", COLOR, Some(self.colors[0])));
                v.push(color("Color de fondo", BACK, self.back));
                v.push(field("Ángulo (°)", ANGLE));
                v.push(field("Separación (cm)", DISTANCE));
            }
        }
        if matches!(self.kind, 1 | 2) {
            v.push(field("Transparencia (%)", TRANSPARENCY));
        }
        v
    }
    fn touch(&mut self, _app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(KIND, k) => {
                let k = (k as usize).min(AS_IS);
                // The angle of a gradient is not the one of a hatch.
                if k != self.kind && matches!(k, 2 | 3) {
                    d.set(ANGLE, if k == 2 { "90" } else { "45" });
                }
                self.kind = k;
            }
            Act::Choose(RADIAL, k) => self.radial = k == 1,
            Act::Choose(LINES, k) => self.crossed = k == 1,
            Act::Color(COLOR, c) => self.colors[0] = c.unwrap_or(self.colors[0]),
            Act::Color(SECOND, c) => self.colors[1] = c.unwrap_or(self.colors[1]),
            Act::Color(BACK, c) => self.back = c,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if self.kind == AS_IS {
            return Ok(());
        }
        let n = |id: u8, lo: f64, hi: f64| changed(d, &[], id, lo, hi).map(|x| x.unwrap_or(0.));
        let transparency = if matches!(self.kind, 1 | 2) { n(TRANSPARENCY, 0., 100.)? / 100. } else { 0. };
        let same = |id: u8| self.was.iter().any(|w| w.0 == id && w.1 == d.text(id).trim());
        let distance = match self.first {
            FillLook::Hatch { distance, .. } if same(DISTANCE) => distance,
            _ if self.kind == 3 => measures::between(d.text(DISTANCE), 0.02 * measures::CM..=10. * measures::CM)?,
            _ => 0.,
        };
        let fill = match self.kind {
            0 => FillLook::Nothing,
            1 => FillLook::Solid(self.colors[0]),
            2 => FillLook::Gradient { from: self.colors[0], to: self.colors[1], angle: if self.radial { 0. } else { n(ANGLE, -360., 360.)? }, radial: self.radial },
            _ => FillLook::Hatch { color: self.colors[0], back: self.back, angle: n(ANGLE, -360., 360.)?, distance, lines: 1 + self.crossed as u8 },
        };
        if self.ids.len() == 1 && fill == self.first && same(TRANSPARENCY) {
            return Ok(());
        }
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_fill(v.current, &self.ids, &fill, transparency));
        Ok(())
    }
}
/// Entries that open these dialogs, for the menu of a shape.
pub(in crate::ui) fn items(line: bool) -> Vec<bar::Choice> {
    let c = |c: DrawCmd| Action::Impress(Op::Drawing(OpD::Tool(c)));
    let mut v = vec![op("Línea…", "", c(DrawCmd::LineDialog))];
    if !line {
        v.extend([op("Área…", "", c(DrawCmd::AreaDialog)), op("Rellenar con una imagen…", "", c(DrawCmd::PictureFill))]);
    }
    v
}
