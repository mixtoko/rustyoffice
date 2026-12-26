//! The line dialog: every value of the outline of the chosen shapes, and what it shares with the
//! one of the area (`draw_area`). Only what is touched is changed, so shapes that differ keep what they had.
use super::super::writer_layout::restyle::Home;
use super::super::dialog::docked::named;
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::draw_cmds::DrawCmd;
use super::objects::trim;
use super::*;
use presentation::edit::{LineChange, ARROWHEADS, DASHES, HEAD_SIZES, LINE_CAPS, LINE_JOINS};
use presentation::{FillLook, LineLook};

const ON: u8 = 10;
const COLOR: u8 = 11;
const WIDTH: u8 = 12;
const TRANSPARENCY: u8 = 13;
const DASH: u8 = 14;
const BEGIN: u8 = 15;
const END: u8 = 16;
const BEGIN_SIZE: u8 = 17;
const END_SIZE: u8 = 18;
const CAP: u8 = 19;
const JOIN: u8 = 20;
const LONG: u8 = 21;
const GAP: u8 = 22;

pub(super) fn tag(s: &str) -> Control {
    Control::Column(170., vec![vec![Control::Label(units::label(s))]])
}
fn names(v: &[(&str, &str)]) -> Vec<String> {
    v.iter().map(|x| crate::lang::tr(x.0).to_string()).collect()
}
fn index(v: &[(&str, &str)], k: &str) -> usize {
    v.iter().position(|x| x.1 == k).unwrap_or(0)
}
/// The number in a field, between two others, if it was changed.
pub(super) fn changed(d: &Dialog, was: &[(u8, String)], id: u8, lo: f64, hi: f64) -> Result<Option<f32>, String> {
    let s = d.text(id).trim();
    if s.is_empty() || was.iter().any(|w| w.0 == id && w.1 == s) {
        return Ok(None);
    }
    number(s).filter(|v| (lo..=hi).contains(v)).map(|v| Some(v as f32)).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", s, trim(lo as f32), trim(hi as f32)))
}

/// After those of `DASHES`: with lengths of its own.
const OWN: usize = DASHES.len();
/// The one it starts from, which is like none of those.
const FRESH: (u16, u16) = (500, 200);

/// The place in a list of what several shapes do not agree on: none of its options.
const BLANK: usize = usize::MAX;
/// From here on they are not compared one by one.
const MANY: usize = 200;

struct LineDialog {
    home: Home,
    ids: Vec<u32>,
    /// What one without a line would show.
    look: (u32, f32),
    was: Vec<(u8, String)>,
    /// Now and at first: with a line, its colour, its dashes and its ends.
    now: (bool, Option<u32>, usize, [usize; 2]),
    first: (bool, Option<u32>, usize, [usize; 2]),
    /// The dash and the gap it has of its own.
    own: Option<(u16, u16)>,
    /// Its ends, its corners and the sizes of its heads.
    finish: (usize, usize, [usize; 2]),
    finish0: (usize, usize, [usize; 2]),
    /// All of them have ends to put heads on.
    open: bool,
}

impl LineDialog {
    /// For those shapes, that show what the first of them has: `id` in its editor.
    fn of(e: &mut Editor, i: usize, id: u32, home: Home, s: &[ShapeView]) -> Option<LineDialog> {
        // One that has a line, if there is any, is the one to show.
        let shown = if home == Home::Slides { s.iter().position(|f| f.look.line.is_some()).unwrap_or(0) } else { 0 };
        let id = if home == Home::Slides { s[shown].id } else { id };
        let (dash, ends) = e.line_marks(i, id)?;
        let finish = e.line_finish(i, id);
        let look = s[shown].look.line.unwrap_or(LineLook { width: 0.75, ..Default::default() });
        // Several widths or transparencies: the field starts empty.
        let one = |f: &dyn Fn(&LineLook) -> f32| s.iter().filter_map(|x| x.look.line.as_ref()).all(|l| (f(l) - f(&look)).abs() < 0.01);
        let text = |same: bool, x: f32| if same { trim(x) } else { String::new() };
        let own = e.line_own_dash(i, id);
        // What a dash of its own starts from.
        let parts = own.unwrap_or(FRESH);
        let was = vec![
            (WIDTH, text(one(&|l| l.width), look.width)),
            (TRANSPARENCY, text(one(&|l| l.transparency), look.transparency * 100.)),
            (LONG, trim(parts.0 as f32 / 100.)),
            (GAP, trim(parts.1 as f32 / 100.)),
        ];
        let mut now = (s[shown].look.line.is_some(), Some(look.color), if own.is_some() { OWN } else { index(&DASHES, dash) }, ends.map(|e| index(&ARROWHEADS, e)));
        let mut finish = finish;
        // What they do not agree on is left blank.
        if s.iter().filter_map(|x| x.look.line.as_ref()).any(|l| l.color != look.color) {
            now.1 = None;
        }
        if home == Home::Slides && s.len() <= MANY {
            for f in s.iter().filter(|f| f.id != id && f.look.line.is_some()) {
                let Some((d, x)) = e.line_marks(i, f.id) else { continue };
                let own2 = e.line_own_dash(i, f.id);
                if own2 != own || own.is_none() && d != dash {
                    now.2 = BLANK;
                }
                let other = e.line_finish(i, f.id);
                for k in 0..2 {
                    if x[k] != ends[k] {
                        now.3[k] = BLANK;
                    }
                    if other.2[k] != finish.2[k] {
                        finish.2[k] = BLANK;
                    }
                }
                finish.0 = if other.0 == finish.0 { finish.0 } else { BLANK };
                finish.1 = if other.1 == finish.1 { finish.1 } else { BLANK };
            }
        }
        Some(LineDialog { home, ids: s.iter().map(|f| f.id).collect(), look: (look.color, look.transparency), was, now, first: now, own, finish, finish0: finish, open: s.iter().any(|f| f.line || f.look.fill == FillLook::Nothing) })
    }
}

impl App {
    /// The chosen shapes as drawn, ready to edit; it says why if there are none.
    pub(super) fn shapes_to_style(&mut self) -> Option<Vec<ShapeView>> {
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
    pub(in crate::ui::impress) fn open_line_dialog(&mut self) {
        let Some(s) = self.shapes_to_style() else { return };
        let Some(v) = self.slides() else { return };
        let i = v.current;
        let Some(e) = v.editor.as_mut() else { return };
        let Some(d) = LineDialog::of(e, i, s[0].id, Home::Slides, &s) else { return self.notify("Esta forma no tiene una línea propia") };
        self.open_line_of(d);
    }
    /// The same for the shapes of a text. False if they are not of those that can be changed so.
    pub(in crate::ui) fn open_line_of_text(&mut self) -> bool {
        let Some((s, mut a)) = self.text_shapes() else { return false };
        let id = a.id;
        LineDialog::of(&mut a.editor, 0, id, Home::Text, &s).map(|d| self.open_line_of(d)).is_some()
    }
    fn open_line_of(&mut self, d: LineDialog) {
        let was = d.was.clone();
        self.open_dialog(Box::new(d), was, WIDTH);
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
    /// The picture that the dialog of the area asked for.
    pub(in crate::ui) fn give_area_picture(&mut self, path: &Path) {
        let read = crate::ui::pictures::from_file(path, &mut self.fonts).map(|p| (p.bytes, p.ext));
        self.give_area(path, read);
    }
    fn give_area(&mut self, path: &Path, read: Result<(Vec<u8>, &'static str), String>) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.give_dialog(self.tabs[self.current].id, Box::new(read.map(|(bytes, ext)| super::stroke::draw_area::Chosen { bytes, ext, name })));
    }
    /// A picture chosen to fill shapes (instead of inserting it). True if it was that.
    pub(in crate::ui) fn picture_fill_from(&mut self, path: &Path) -> bool {
        let ids = self.slides().map(|v| std::mem::take(&mut v.extra.fill_picture)).unwrap_or_default();
        if ids.is_empty() {
            return false;
        }
        let read = crate::ui::pictures::from_file(path, &mut self.fonts).map(|p| (p.bytes, p.ext));
        // The dialog of the area asked for it.
        if self.slides().is_some_and(|v| std::mem::take(&mut v.extra.fill_ask) == Some(false)) && self.dialog.is_some() {
            self.give_area(path, read);
            return true;
        }
        match read {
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
        520.
    }
    fn brief(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Checkbox { id: ON, text: "Con línea".into(), on: self.now.0 }]];
        if !self.now.0 {
            return v;
        }
        let field = |id: u8| Control::TextField { id, width: 70. };
        let list = |id: u8, options: Vec<String>, selected: usize| Control::Dropdown { id, width: 0., options, selected };
        v.extend([named("Color", Control::Color { id: COLOR, color: self.now.1 }), named("Grosor (pt)", field(WIDTH)), named("Transparencia (%)", field(TRANSPARENCY))]);
        v.push(named("Trazo", list(DASH, names(&DASHES).into_iter().chain([crate::lang::tr("Propio").to_string()]).collect(), self.now.2)));
        if self.now.2 == OWN {
            v.extend([named("Raya", field(LONG)), named("Hueco", field(GAP))]);
        }
        if self.open {
            v.extend([named("Principio", list(BEGIN, names(&ARROWHEADS), self.now.3[0])), named("Final", list(END, names(&ARROWHEADS), self.now.3[1]))]);
        }
        v
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Checkbox { id: ON, text: "Con línea".into(), on: self.now.0 }]];
        if !self.now.0 {
            return v;
        }
        v.push(vec![tag("Color"), Control::Color { id: COLOR, color: self.now.1 }]);
        v.push(vec![tag("Grosor (pt)"), Control::TextField { id: WIDTH, width: 80. }]);
        v.push(vec![tag("Transparencia (%)"), Control::TextField { id: TRANSPARENCY, width: 80. }]);
        v.push(vec![tag("Trazo"), Control::Dropdown { id: DASH, width: 190., options: names(&DASHES).into_iter().chain([crate::lang::tr("Propio").to_string()]).collect(), selected: self.now.2 }]);
        if self.now.2 == OWN {
            v.push(vec![tag("Raya (veces el grosor)"), Control::TextField { id: LONG, width: 60. }, Control::Label("Hueco".into()), Control::TextField { id: GAP, width: 60. }]);
        }
        if self.open {
            for (k, name) in ["Principio", "Final"].into_iter().enumerate() {
                let mut row = vec![tag(name), Control::Dropdown { id: BEGIN + k as u8, width: 190., options: names(&ARROWHEADS), selected: self.now.3[k] }];
                if (1..BLANK).contains(&self.now.3[k]) {
                    row.push(Control::Dropdown { id: BEGIN_SIZE + k as u8, width: 110., options: names(&HEAD_SIZES), selected: self.finish.2[k] });
                }
                v.push(row);
            }
        }
        v.push(vec![tag("Esquinas"), Control::Dropdown { id: JOIN, width: 190., options: names(&LINE_JOINS), selected: self.finish.1 }]);
        // Without ends or dashes there is nothing to finish.
        if self.open || self.now.2 > 0 {
            v.push(vec![tag("Extremos"), Control::Dropdown { id: CAP, width: 190., options: names(&LINE_CAPS), selected: self.finish.0 }]);
        }
        v
    }
    fn touch(&mut self, _app: &mut App, _d: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(ON) => self.now.0 = !self.now.0,
            Act::Color(COLOR, c) => self.now.1 = c.or(self.now.1),
            Act::Choose(DASH, k) => self.now.2 = k as usize % (OWN + 1),
            Act::Choose(k @ (BEGIN | END), x) => self.now.3[(k - BEGIN) as usize] = x as usize % ARROWHEADS.len(),
            Act::Choose(k @ (BEGIN_SIZE | END_SIZE), x) => self.finish.2[(k - BEGIN_SIZE) as usize] = x as usize % HEAD_SIZES.len(),
            Act::Choose(CAP, x) => self.finish.0 = x as usize % LINE_CAPS.len(),
            Act::Choose(JOIN, x) => self.finish.1 = x as usize % LINE_JOINS.len(),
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
            c.dash = DASHES.get(now.2).filter(|_| now.2 != first.2).map(|d| d.1);
            if now.2 == OWN {
                let most = ooxml::dash::LONGEST;
                let part = |id: u8, was: u16| changed(d, &self.was, id, 0.05, most).map(|v| v.map_or(was, |v| (v * 100.).round() as u16));
                let was = self.own.unwrap_or(FRESH);
                let new = (part(LONG, was.0)?, part(GAP, was.1)?);
                c.own_dash = Some(new).filter(|n| Some(*n) != self.own);
            }
            c.ends = [0, 1].map(|k| (now.3[k] != first.3[k]).then(|| ARROWHEADS[now.3[k]].1));
            let (f, f0) = (&self.finish, &self.finish0);
            c.sizes = [0, 1].map(|k| ((1..BLANK).contains(&now.3[k]) && f.2[k] != f0.2[k]).then(|| HEAD_SIZES[f.2[k]].1));
            c.cap = (f.0 != f0.0).then(|| LINE_CAPS[f.0].1);
            c.join = (f.1 != f0.1).then(|| LINE_JOINS[f.1].1);
        }
        if c != LineChange::default() {
            app.restyle(self.home, &self.ids, &|e, i, s| {
                let ids: Vec<u32> = s.iter().map(|f| f.id).collect();
                let looks: Vec<(u32, f32)> = s.iter().map(|x| x.look.line.map_or(self.look, |l| (l.color, l.transparency))).collect();
                e.change_line(i, &ids, &looks, &c)
            })?;
        }
        Ok(())
    }
}

/// Entries that open these dialogs, for the menu of a shape.
pub(in crate::ui) fn items(line: bool, measure: bool) -> Vec<bar::Choice> {
    let c = |c: DrawCmd| Action::Impress(Op::Drawing(OpD::Tool(c)));
    let mut v = vec![op("Línea…", "", c(DrawCmd::LineDialog))];
    if measure {
        v.push(op("Línea de cota…", "", c(DrawCmd::MeasureDialog)));
    }
    if !line {
        v.extend([op("Área…", "", c(DrawCmd::AreaDialog)), op("Rellenar con una imagen…", "", c(DrawCmd::PictureFill))]);
    }
    v
}
