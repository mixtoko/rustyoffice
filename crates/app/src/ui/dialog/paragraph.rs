//! Paragraph: indents, spacing, how it breaks between pages, tab stops, borders, background and
//! drop cap. Only what is touched changes, in one step, in all the selected paragraphs.
use ooxml::light_sort::LightSort as _;
use super::super::measures::{self, show_in as measure};
use super::*;
use crate::settings::Units;
use document::edit::{DropCapSettings, ParaChange};
use ooxml::shade::{Gradient, Kind as Shade};
use document::{Align, BorderStyle, LineRule, PropP, Side, TabStop};

const PAGE: u8 = 1;
pub(in super::super) const LEFT: u8 = 2;
const RIGHT: u8 = 3;
const FIRST: u8 = 4;
const BEFORE: u8 = 5;
const AFTER: u8 = 6;
const LINE: u8 = 7;
pub(in super::super) const STOP: u8 = 8;
/// Of the four sides, as `Borders`.
pub(in super::super) const GAPS: [u8; 4] = [9, 13, 14, 15];
const CAP_LINES: u8 = 10;
const CAP_LETTERS: u8 = 11;
const CAP_GAP: u8 = 12;
pub(in super::super) const ALIGN: u8 = 20;
const OUTLINE: u8 = 21;
const SPECIAL: u8 = 22;
const CONTEXTUAL: u8 = 23;
const RULE: u8 = 24;
const WIDOWS: u8 = 25;
pub(in super::super) const KEEP_NEXT: u8 = 26;
const KEEP_LINES: u8 = 27;
const NEW_PAGE: u8 = 28;
const NO_HYPHENS: u8 = 29;
const STOPS: u8 = 30;
pub(in super::super) const KIND: u8 = 31;
pub(in super::super) const LEADER: u8 = 32;
pub(in super::super) const ADD: u8 = 33;
const REMOVE: u8 = 34;
pub(in super::super) const CLEAR: u8 = 35;
/// And the next three: top, right, bottom and left.
pub(in super::super) const SIDE: u8 = 36;
const STROKE: u8 = 40;
const WIDTH: u8 = 41;
pub(in super::super) const COLOR: u8 = 42;
pub(in super::super) const ALL: u8 = 43;
const NONE: u8 = 44;
pub(in super::super) const FILL: u8 = 45;
pub(in super::super) const BETWEEN: u8 = 48;
pub(in super::super) const BOX_SHADOW: u8 = 49;
pub(in super::super) const CAP: u8 = 46;
pub(in super::super) const DIRECTION: u8 = 47;
pub(in super::super) const ON_GRID: u8 = 50;
/// The least and the wanted space between words.
pub(in super::super) const SPACES: [u8; 2] = [53, 54];
/// How the background changes from its colour to another, and that one.
pub(in super::super) const SHADE: u8 = 51;
pub(in super::super) const SECOND: u8 = 52;
const DIRECTIONS: [&str; 2] = ["De izquierda a derecha", "De derecha a izquierda"];
/// The alignment shown at place `i`: right to left, left and right are the end and the start.
fn shown_align(i: usize, rtl: bool) -> usize {
    if rtl && i < 3 && i % 2 == 0 { 2 - i } else { i }
}

pub(super) const PAGES: [&str; 5] = ["Sangrías y espaciado", "Flujo del texto", "Tabuladores", "Bordes y fondo", "Letra capital"];
const ALIGNMENTS: [(&str, Align); 6] = [("Izquierda", Align::Left), ("Centrada", Align::Center), ("Derecha", Align::Right), ("Justificada", Align::Justified), ("Justificada, también la última línea", Align::JustifiedAll), ("Justificada, la última línea centrada", Align::JustifiedCenter)];
const SPECIALS: [&str; 3] = ["Ninguna", "Primera línea", "Francesa"];
const RULES: [&str; 8] = ["Sencillo", "1,15 líneas", "1,5 líneas", "Doble", "Múltiple", "Exacto", "Al menos", "Añadido a cada línea"];
const KINDS: [(&str, Align, bool); 4] = [("Izquierda", Align::Left, false), ("Centro", Align::Center, false), ("Derecha", Align::Right, false), ("Decimal", Align::Left, true)];
const LEADERS: [(&str, Option<char>); 5] = [("Ninguno", None), ("Puntos ......", Some('.')), ("Puntos altos ······", Some('·')), ("Guiones ------", Some('-')), ("Raya ______", Some('_'))];
const STROKES: [(&str, BorderStyle); 4] = [("Simple", BorderStyle::Simple), ("Doble", BorderStyle::Double), ("Puntos", BorderStyle::Points), ("Rayas", BorderStyle::Dashed)];
const WIDTHS: [f32; 8] = [0.25, 0.5, 0.75, 1., 1.5, 2.25, 3., 6.];
const SHADES: [(&str, Shade); 4] = [("Degradado vertical", Shade::Linear(90.)), ("Degradado horizontal", Shade::Linear(0.)), ("Degradado diagonal", Shade::Linear(45.)), ("Degradado radial", Shade::Round(0.5, 0.5))];
const LABEL: f32 = 140.;

/// What is not on a page this wide is a mistake.
fn read_measure(s: &str, u: Units) -> Option<f32> {
    measures::read_in(s, u).filter(|v| v.abs() <= 1500.)
}
fn points(v: f32) -> String {
    crate::regional::decimal(format!("{}", (v * 100.).round() / 100.))
}
fn read_points(s: &str) -> Option<f32> {
    number(s.trim().trim_end_matches("pt")).map(|v| v as f32)
}

/// How far a paragraph hangs, and where it starts: a hanging indent is counted from where its first line
/// is, as Word does, and what is kept is where the others are.
fn hanging(p: &PropP) -> (f32, f32) {
    let by = -p.first_line.min(0.);
    (by, p.left - by)
}

pub(super) struct Form {
    pub before: PropP,
    now: PropP,
    cap_before: Option<DropCapSettings>,
    cap: bool,
    pub page: usize,
    special: usize,
    rule: usize,
    stop: usize,
    kind: usize,
    leader: usize,
    /// What the next side that is put looks like.
    side: Side,
    /// How far from the text each side was, or would be.
    gaps: [f32; 4],
    units: Units,
    /// There is a grid to follow, or not to.
    pub grid: bool,
}

impl App {
    /// The paragraph dialog; `page` 2 is that of the tab stops and 4 that of the drop cap.
    pub(in super::super) fn open_para_form(&mut self, page: usize) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        self.into_chosen_text();
        let found = match self.view() {
            Some(View::Word(v)) => v.current_selection().and_then(|s| v.with_editor(|e| e.paragraph(s.1.p).map(|p| (p.prop.clone(), e.drop_cap_at(s.1.p)))).flatten()),
            _ => None,
        };
        let Some((p, cap)) = found else { return self.notify("Pon el cursor en el texto del documento") };
        let (mut f, fields) = Form::of(p, cap, page);
        f.grid |= matches!(self.view(), Some(View::Word(v)) if v.document().is_some_and(|d| d.sections.iter().any(|s| s.grid > 0.)));
        self.open_dialog(Box::new(f), fields, match page {
            0 => LEFT,
            2 => STOP,
            4 => CAP_LINES,
            _ => PAGE,
        });
    }
}

/// Which of the `SHADES` a gradient is, counted from 1; the next one is any other.
fn shade_of(g: Option<&Gradient>) -> usize {
    g.map_or(0, |g| SHADES.iter().position(|s| s.1 == g.kind && g.stops.len() == 2 && g.stops[0].0 == 0. && g.stops[1].0 == 1.).unwrap_or(SHADES.len()) + 1)
}

impl Form {
    /// The gradient that is there with something changed, and its mean colour below.
    fn shade(&mut self, f: impl FnOnce(&mut Gradient)) {
        let Some(g) = &mut self.now.gradient else { return };
        f(std::sync::Arc::make_mut(g));
        self.now.background = Some(g.mean());
    }
    /// The dialog for a paragraph, with what its fields say.
    pub fn of(p: PropP, cap: Option<DropCapSettings>, page: usize) -> (Form, Vec<(u8, String)>) {
        let units = measures::unit();
        let c = cap.unwrap_or(DropCapSettings { lines: 3, letters: 1, distance: 0. });
        let (rule, line) = match p.line_spacing {
            LineRule::Multiple(m) => ([1., 1.15, 1.5, 2.].iter().position(|x| (x - m).abs() < 0.005).unwrap_or(4), points(m)),
            LineRule::Exact(v) => (5, points(v)),
            LineRule::AtLeast(v) => (6, points(v)),
            LineRule::Added(v) => (7, points(v)),
        };
        let side = p.borders.iter().flatten().next().copied().unwrap_or(Side { thickness: 0.5, color: 0, style: BorderStyle::Simple, space: 4. });
        let gaps = p.borders.each_ref().map(|b| b.map_or(side.space, |b| b.space));
        let mut fields = vec![
            (LEFT, measure(hanging(&p).1, units)),
            (RIGHT, measure(p.right, units)),
            (FIRST, measure(p.first_line.abs(), units)),
            (BEFORE, points(p.before)),
            (AFTER, points(p.after)),
            (LINE, line),
            (STOP, p.tabs.first().map_or(String::new(), |t| measure(t.pos, units))),
            (CAP_LINES, c.lines.to_string()),
            (CAP_LETTERS, c.letters.to_string()),
            (CAP_GAP, measure(c.distance, units)),
        ];
        let share = |v: u16| if v == 0 { String::new() } else { v.to_string() };
        fields.extend(SPACES.into_iter().zip(p.word_spaces.map_or([0; 2], |w| [w.min, w.wanted]).map(share)));
        fields.extend(GAPS.iter().zip(gaps).map(|(id, v)| (*id, points(v))));
        let special = if p.first_line > 0. { 1 } else if p.first_line < 0. { 2 } else { 0 };
        let mut f = Form { grid: p.no_grid, before: p.clone(), now: p, cap_before: cap, cap: cap.is_some() || page == 4, page: page.min(4), special, rule, stop: 0, kind: 0, leader: 0, side, gaps, units };
        f.show_stop();
        (f, fields)
    }
    /// The leaders offered, and those that the paragraph had and are none of them.
    fn leaders(&self) -> Vec<(String, Option<char>)> {
        let mut v: Vec<_> = LEADERS.iter().map(|l| (crate::lang::tr(l.0).to_string(), l.1)).collect();
        for c in self.before.tabs.iter().filter_map(|t| t.leader) {
            if v.iter().all(|l| l.1 != Some(c)) {
                v.push((c.to_string().repeat(6), Some(c)));
            }
        }
        v
    }
    fn show_stop(&mut self) {
        if let Some(t) = self.now.tabs.get(self.stop) {
            self.kind = KINDS.iter().position(|k| (k.1, k.2) == (t.kind, t.decimal)).unwrap_or(if t.decimal { 3 } else { 0 });
            self.leader = self.leaders().iter().position(|l| l.1 == t.leader).unwrap_or(0);
        }
    }
    /// Puts the tab stop that is typed, in place of the one that was there.
    fn add_stop(&mut self, s: &str) -> Result<(), String> {
        let pos = read_measure(s, self.units).ok_or("Escribe la posición de la tabulación")?;
        if self.now.tabs.len() >= 64 {
            return Err("Un párrafo no lleva más de 64 tabulaciones".into());
        }
        // The same place, as it is shown: the exact one is kept.
        let same = self.now.tabs.iter().position(|t| (t.pos - pos).abs() < 0.5);
        let pos = same.map_or(pos, |i| self.now.tabs.remove(i).pos);
        let (_, kind, decimal) = KINDS[self.kind];
        let leader = self.leaders().get(self.leader).and_then(|l| l.1);
        self.now.tabs.push(TabStop { pos, kind, decimal, leader });
        self.now.tabs.light_sort_by(|a, b| a.pos.total_cmp(&b.pos));
        self.stop = self.now.tabs.iter().position(|t| t.pos == pos).unwrap_or(0);
        Ok(())
    }
    /// The lines that are on take what was chosen, and keep the rest: they may not be all the same.
    fn dress(&mut self, f: impl Fn(&mut Side)) {
        self.now.borders.iter_mut().flatten().chain(&mut self.now.border_between).for_each(f);
    }
    /// The paragraph with what is typed in the fields.
    fn result(&self, d: &Dialog) -> Result<PropP, (usize, String)> {
        let mut p = self.now.clone();
        let u = self.units;
        // What is not touched keeps its exact value, not the one shown.
        let length = |id: u8, was: f32| -> Result<f32, (usize, String)> {
            let s = d.text(id);
            if s == measure(was, u) {
                return Ok(was);
            }
            read_measure(s, u).ok_or((0, "Revisa los números del párrafo".into()))
        };
        let space = |id: u8, was: f32| -> Result<f32, (usize, String)> {
            let s = d.text(id);
            if s == points(was) {
                return Ok(was);
            }
            read_points(s).filter(|v| (0. ..=1500.).contains(v)).ok_or((0, "El espacio va de 0 a 1500 puntos".into()))
        };
        p.right = length(RIGHT, p.right)?;
        let first = length(FIRST, self.before.first_line.abs())?.abs();
        p.first_line = match self.special {
            0 => 0.,
            1 => first,
            _ => -first,
        };
        let (was, start) = hanging(&self.before);
        let typed = length(LEFT, start)?;
        if typed != start || hanging(&p).0 != was {
            p.left = typed + hanging(&p).0;
        }
        (p.before, p.after) = (space(BEFORE, p.before)?, space(AFTER, p.after)?);
        let typed = || read_points(d.text(LINE)).filter(|v| *v > 0.).ok_or((0, "Revisa el interlineado".to_string()));
        p.line_spacing = match self.rule {
            0 => LineRule::Multiple(1.),
            1 => LineRule::Multiple(1.15),
            2 => LineRule::Multiple(1.5),
            3 => LineRule::Multiple(2.),
            4 => LineRule::Multiple(typed()?),
            5 => LineRule::Exact(typed()?),
            6 => LineRule::AtLeast(typed()?),
            _ => LineRule::Added(typed()?),
        };
        // Written with two decimals: closer than that is the same.
        let near = |a: LineRule, b: LineRule| match (a, b) {
            (LineRule::Multiple(a), LineRule::Multiple(b)) | (LineRule::Exact(a), LineRule::Exact(b)) | (LineRule::AtLeast(a), LineRule::AtLeast(b)) | (LineRule::Added(a), LineRule::Added(b)) => (a - b).abs() < 0.006,
            _ => false,
        };
        if near(p.line_spacing, self.before.line_spacing) {
            p.line_spacing = self.before.line_spacing;
        } else {
            p.line_spacing = match p.line_spacing {
                LineRule::Multiple(v) => LineRule::Multiple(v.clamp(0.5, 10.)),
                LineRule::Exact(v) => LineRule::Exact(v.clamp(1., 1500.)),
                LineRule::AtLeast(v) => LineRule::AtLeast(v.clamp(1., 1500.)),
                LineRule::Added(v) => LineRule::Added(v.clamp(0., 1500.)),
            };
        }
        // Nothing in them: as the document does.
        let was = p.word_spaces.unwrap_or_default();
        let share = |id: u8, most: u16, was: u16| match d.text(id).trim().trim_end_matches('%').trim() {
            "" => Ok(0),
            // What the file says, however strange.
            s if s == was.to_string() => Ok(was),
            s => s.parse::<u16>().ok().filter(|v| (1..=most).contains(v)).ok_or((1, "El espacio mínimo va de 1 a 100 %, y el deseado hasta 1000 %".to_string())),
        };
        let (min, wanted) = (share(SPACES[0], 100, was.min)?, share(SPACES[1], 1000, was.wanted)?);
        if (min, wanted) != (was.min, was.wanted) {
            if wanted > 0 && wanted < min {
                return Err((1, "El espacio deseado no puede ser menor que el mínimo".into()));
            }
            let max = if was.max > 0 { was.max.max(wanted).max(100) } else { 0 };
            p.word_spaces = ((min, wanted) != (0, 0)).then_some(document::WordSpaces { min, wanted, max });
        }
        for (i, id) in GAPS.iter().enumerate() {
            let Some(b) = &mut p.borders[i] else { continue };
            b.space = if d.text(*id) == points(self.gaps[i]) { self.gaps[i] } else { read_points(d.text(*id)).filter(|v| (0. ..=31.).contains(v)).ok_or((3, "La separación del borde va de 0 a 31 puntos".to_string()))?.round() };
        }
        Ok(p)
    }
    /// What has to change in the paragraph; if something is wrong, its page is shown.
    pub fn changes(&mut self, d: &Dialog) -> Result<ParaChange, String> {
        // One that was typed and not put.
        let typed = d.text(STOP).to_string();
        let shown = self.now.tabs.get(self.stop).map_or(String::new(), |t| measure(t.pos, self.units));
        if self.page == 2 && !typed.trim().is_empty() && (typed != shown || d.focus == STOP) {
            self.add_stop(&typed)?;
        }
        let to = self.result(d).map_err(|(page, e)| {
            self.page = page;
            e
        })?;
        let mut c = ParaChange::between(&self.before, &to);
        // The others may hang more, or less: what was typed is where they start.
        let (was, start) = hanging(&self.before);
        let typed = hanging(&to).1;
        if c.left.is_some() || hanging(&to).0 != was {
            (c.left, c.start) = (None, Some(((typed - start).abs() > 0.001).then_some(typed)));
        }
        Ok(c)
    }
    fn result_cap(&self, d: &Dialog) -> Result<Option<Option<DropCapSettings>>, (usize, String)> {
        let cap = if self.cap {
            let n = |id: u8| number(d.text(id)).filter(|v| v.fract() == 0.);
            let lines = n(CAP_LINES).filter(|v| (2. ..=10.).contains(v)).ok_or((4, "La letra capital ocupa de 2 a 10 líneas".to_string()))?;
            let letters = n(CAP_LETTERS).filter(|v| (1. ..=20.).contains(v)).ok_or((4, "La letra capital tiene de 1 a 20 letras".to_string()))?;
            let was = self.cap_before.map_or(0., |c| c.distance);
            let s = d.text(CAP_GAP);
            let distance = if s == measure(was, self.units) { was } else { read_measure(s, self.units).ok_or((4, "Revisa los números del párrafo".to_string()))?.clamp(0., 200.) };
            Some(DropCapSettings { lines: lines as u8, letters: letters as u8, distance })
        } else {
            None
        };
        Ok((cap != self.cap_before).then_some(cap))
    }
    fn stop_text(&self, t: &TabStop) -> String {
        let kind = KINDS.iter().find(|k| k.2 == t.decimal && (t.decimal || k.1 == t.kind)).map_or("", |k| k.0);
        let fill = self.leaders().into_iter().find(|l| l.1 == t.leader && t.leader.is_some()).map_or(String::new(), |l| l.0);
        format!("{} {}   {}\t{}", measure(t.pos, self.units), self.units.symbol(), crate::lang::tr(kind), fill)
    }
}

impl Content for Form {
    fn title(&self) -> String {
        "Párrafo".into()
    }
    fn width(&self) -> f32 {
        600.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let p = &self.now;
        // Labels in a column, so that what goes with them lines up.
        let tag = |s: &str| Control::Column(LABEL, vec![vec![Control::Label(s.into())]]);
        let text = |s: &str| Control::Label(s.into());
        let unit = || Control::Label(self.units.symbol().into());
        let field = |id: u8| Control::TextField { id, width: 70. };
        let list = |id: u8, width: f32, v: Vec<String>, selected: usize| Control::Dropdown { id, width, options: v, selected };
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let check = |id: u8, s: &str, on: bool| Control::Checkbox { id, text: s.into(), on };
        let mut v = vec![vec![Control::Tabs { id: PAGE, options: PAGES.to_vec(), selected: self.page }]];
        match self.page {
            0 => {
                let levels = std::iter::once(crate::lang::tr("Texto normal").to_string()).chain((1..=9).map(|n| trf!("Nivel {}", n))).collect();
                let mut first = vec![tag("Sangría especial"), list(SPECIAL, 150., names(&SPECIALS), self.special)];
                if self.special > 0 {
                    first.extend([field(FIRST), unit()]);
                }
                let mut line = vec![tag("Interlineado"), list(RULE, 150., names(&RULES), self.rule)];
                if self.rule > 3 {
                    line.push(field(LINE));
                    line.push(text(if self.rule == 4 { "líneas" } else { "pt" }));
                }
                // Right to left, the start indent is the right one.
                let (start, end) = if p.rtl { ("Sangría derecha", "Izquierda") } else { ("Sangría izquierda", "Derecha") };
                v.extend([
                    vec![tag("Dirección del texto"), list(DIRECTION, 200., names(&DIRECTIONS), p.rtl as usize)],
                    vec![tag("Alineación"), list(ALIGN, 260., names(&ALIGNMENTS.map(|a| a.0)), shown_align(ALIGNMENTS.iter().position(|a| a.1 == p.align).unwrap_or(0), p.rtl))],
                    vec![tag("Nivel de esquema"), list(OUTLINE, 150., levels, p.outline.map_or(0, |n| n as usize + 1))],
                    vec![tag(start), field(LEFT), unit(), text(end), field(RIGHT), unit()],
                    first,
                    vec![tag("Espacio antes"), field(BEFORE), text("pt"), text("Después"), field(AFTER), text("pt")],
                    line,
                    vec![check(CONTEXTUAL, "Sin espacio entre párrafos del mismo estilo", p.contextual)],
                ]);
                if self.grid {
                    v.push(vec![check(ON_GRID, "Ajustar las líneas a la cuadrícula de la página", !p.no_grid)]);
                }
            }
            1 => v.extend([
                vec![check(WIDOWS, "Control de viudas y huérfanas", p.widow_control)],
                vec![check(KEEP_NEXT, "Mantener con el siguiente", p.keep_next)],
                vec![check(KEEP_LINES, "No dividir el párrafo", p.keep_lines)],
                vec![check(NEW_PAGE, "Salto de página antes", p.page_break_before)],
                vec![check(NO_HYPHENS, "No separar las palabras en sílabas", p.no_hyphenation)],
                vec![Control::Label("Espacio entre palabras al justificar (%)".into()), text("Mínimo"), field(SPACES[0]), text("Deseado"), field(SPACES[1])],
            ]),
            2 => {
                let stops: Vec<String> = p.tabs.iter().map(|t| self.stop_text(t)).collect();
                let form = vec![
                    vec![Control::Column(84., vec![vec![text("Posición")]]), field(STOP), unit()],
                    vec![Control::Column(84., vec![vec![text("Alineación")]]), list(KIND, 140., names(&KINDS.map(|k| k.0)), self.kind)],
                    vec![Control::Column(84., vec![vec![text("Relleno")]]), list(LEADER, 140., self.leaders().into_iter().map(|k| k.0).collect(), self.leader)],
                    vec![Control::Button { id: ADD, text: "Poner".into() }, Control::Button { id: REMOVE, text: "Quitar".into() }, Control::Button { id: CLEAR, text: "Quitar todas".into() }],
                ];
                v.push(vec![Control::List { id: STOPS, width: 280., rows: 6, options: stops, selected: self.stop }, Control::Column(270., form)]);
            }
            3 => {
                let stroke = |s: &Side| {
                    let k = match s.style {
                        BorderStyle::Double => ::spreadsheet::styles::Stroke::Double,
                        BorderStyle::Points => ::spreadsheet::styles::Stroke::Points,
                        BorderStyle::Dashed => ::spreadsheet::styles::Stroke::Dashed,
                        BorderStyle::Simple if s.thickness > 2. => ::spreadsheet::styles::Stroke::Thick,
                        BorderStyle::Simple if s.thickness > 1. => ::spreadsheet::styles::Stroke::Medium,
                        BorderStyle::Simple => ::spreadsheet::styles::Stroke::Thin,
                    };
                    (k, s.color)
                };
                let b = p.borders.each_ref().map(|s| s.as_ref().map(stroke));
                let sample = Preview { width: 150., height: 132., text: crate::lang::tr("Párrafo").to_string(), size: 13., fill: p.background, gradient: p.gradient.clone(), align: 1, borders: [b[3], b[1], b[0], b[2], None, None], ..Default::default() };
                let widths: Vec<f32> = if WIDTHS.contains(&self.side.thickness) { WIDTHS.to_vec() } else { WIDTHS.iter().copied().chain([self.side.thickness]).collect() };
                let at = widths.iter().position(|w| *w == self.side.thickness).unwrap_or(1);
                let form = vec![
                    vec![check(SIDE, "Arriba", p.borders[0].is_some()), check(SIDE + 2, "Abajo", p.borders[2].is_some())],
                    vec![check(SIDE + 3, "Izquierda", p.borders[3].is_some()), check(SIDE + 1, "Derecha", p.borders[1].is_some())],
                    vec![Control::Button { id: ALL, text: "Todos".into() }, Control::Button { id: NONE, text: "Ninguno".into() }],
                    vec![text("Línea"), list(STROKE, 100., names(&STROKES.map(|s| s.0)), STROKES.iter().position(|s| s.1 == self.side.style).unwrap_or(0)), list(WIDTH, 90., widths.iter().map(|w| format!("{} pt", points(*w))).collect(), at), Control::Color { id: COLOR, color: Some(self.side.color) }],
                ];
                v.push(vec![Control::Preview(Box::new(sample)), Control::Column(400., form)]);
                v.push(vec![check(BETWEEN, "Línea entre párrafos iguales", p.border_between.is_some()), check(BOX_SHADOW, "Sombra", p.border_shadow)]);
                let gap = |name: &str, i: usize| vec![text(name), Control::TextField { id: GAPS[i], width: 48. }];
                v.push(vec![tag("Separación del texto (pt)")]);
                v.push([("Arriba", 0), ("Abajo", 2), ("Izquierda", 3), ("Derecha", 1)].into_iter().flat_map(|(name, i)| gap(name, i)).collect());
                let g = p.gradient.as_deref();
                let mut shades: Vec<&str> = vec!["Color liso"];
                shades.extend(SHADES.iter().map(|s| s.0));
                if shade_of(g) > SHADES.len() {
                    shades.push("Personalizado");
                }
                let mut fill = vec![tag("Color de fondo"), Control::Color { id: FILL, color: g.map_or(p.background, |g| Some(g.stops[0].1)) }, list(SHADE, 200., names(&shades), shade_of(g))];
                fill.extend(g.map(|g| Control::Color { id: SECOND, color: g.stops.last().map(|s| s.1) }));
                v.push(fill);
            }
            _ => {
                v.push(vec![check(CAP, "Empezar con una letra capital", self.cap)]);
                if self.cap {
                    v.extend([vec![tag("Líneas que ocupa"), field(CAP_LINES)], vec![tag("Letras"), field(CAP_LETTERS)], vec![tag("Distancia al texto"), field(CAP_GAP), unit()]]);
                }
            }
        }
        let _ = d;
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        let p = &mut self.now;
        match a {
            Act::Choose(PAGE, i) => self.page = (i as usize).min(PAGES.len() - 1),
            Act::Choose(ALIGN, i) => p.align = ALIGNMENTS[shown_align(i as usize % ALIGNMENTS.len(), p.rtl)].1,
            Act::Choose(DIRECTION, i) => p.rtl = i == 1,
            Act::Choose(OUTLINE, i) => p.outline = (1..=9).contains(&i).then(|| i as u8 - 1),
            Act::Choose(SPECIAL, i) => {
                // With nothing in it, the usual measure.
                if self.special == 0 && i > 0 && read_measure(d.text(FIRST), self.units).is_none_or(|v| v == 0.) {
                    let v = if self.units == Units::Inches { 36. } else { measures::CM };
                    d.set(FIRST, &measure(v, self.units));
                }
                self.special = (i as usize).min(2);
            }
            Act::Choose(RULE, i) => {
                let i = (i as usize).min(RULES.len() - 1);
                // Lines, the height of a line and what is added to it are not the same number.
                if (i == 4) != (self.rule <= 4) || i > 4 {
                    if i == 7 && self.rule != 7 {
                        d.set(LINE, "2");
                    } else if i > 4 && (self.rule <= 4 || self.rule == 7 && i < 7) {
                        d.set(LINE, "14");
                    } else if i == 4 && self.rule > 4 {
                        d.set(LINE, "1,15");
                    }
                }
                self.rule = i;
            }
            Act::Toggle(CONTEXTUAL) => p.contextual = !p.contextual,
            Act::Toggle(ON_GRID) => p.no_grid = !p.no_grid,
            Act::Toggle(WIDOWS) => p.widow_control = !p.widow_control,
            Act::Toggle(KEEP_NEXT) => p.keep_next = !p.keep_next,
            Act::Toggle(KEEP_LINES) => p.keep_lines = !p.keep_lines,
            Act::Toggle(NEW_PAGE) => p.page_break_before = !p.page_break_before,
            Act::Toggle(NO_HYPHENS) => p.no_hyphenation = !p.no_hyphenation,
            Act::Choose(STOPS, i) => {
                self.stop = i as usize;
                if let Some(t) = p.tabs.get(self.stop) {
                    let s = measure(t.pos, self.units);
                    d.set(STOP, &s);
                }
                self.show_stop();
            }
            Act::Choose(KIND, i) => self.kind = i as usize % KINDS.len(),
            Act::Choose(LEADER, i) => self.leader = i as usize,
            Act::Button(ADD) => d.note = self.add_stop(&d.text(STOP).to_string()).err(),
            Act::Button(REMOVE) => {
                if self.stop < p.tabs.len() {
                    p.tabs.remove(self.stop);
                    self.stop = self.stop.min(p.tabs.len().saturating_sub(1));
                    let s = p.tabs.get(self.stop).map_or(String::new(), |t| measure(t.pos, self.units));
                    d.set(STOP, &s);
                    self.show_stop();
                }
            }
            Act::Button(CLEAR) => {
                p.tabs.clear();
                self.stop = 0;
                d.set(STOP, "");
            }
            Act::Toggle(i) if (SIDE..SIDE + 4).contains(&i) => {
                let b = &mut p.borders[(i - SIDE) as usize];
                *b = if b.is_some() { None } else { Some(self.side) };
                p.border_shadow &= p.borders.iter().any(Option::is_some);
            }
            Act::Toggle(BETWEEN) => p.border_between = if p.border_between.is_some() { None } else { Some(Side { space: 1., ..self.side }) },
            // It is the shadow of a box: without one there would be nothing to see, nor to save.
            Act::Toggle(BOX_SHADOW) => {
                p.border_shadow = !p.border_shadow;
                if p.border_shadow && p.borders.iter().all(Option::is_none) {
                    p.borders = [Some(self.side); 4];
                }
            }
            Act::Button(ALL) => p.borders = [Some(self.side); 4],
            Act::Button(NONE) => (p.borders, p.border_between, p.border_shadow) = ([None; 4], None, false),
            Act::Choose(STROKE, i) => {
                let style = STROKES[i as usize % STROKES.len()].1;
                self.side.style = style;
                self.dress(|b| b.style = style);
            }
            Act::Choose(WIDTH, i) => {
                if let Some(w) = WIDTHS.get(i as usize) {
                    self.side.thickness = *w;
                    self.dress(|b| b.thickness = *w);
                }
            }
            Act::Color(COLOR, c) => {
                let c = c.unwrap_or(0);
                self.side.color = c;
                self.dress(|b| b.color = c);
            }
            Act::Color(FILL, Some(c)) if p.gradient.is_some() => self.shade(|g| g.stops[0].1 = c),
            Act::Color(FILL, c) => (p.background, p.gradient) = (c, None),
            Act::Color(SECOND, c) => self.shade(|g| g.stops.iter_mut().last().into_iter().for_each(|s| s.1 = c.unwrap_or(0xFFFFFF))),
            Act::Choose(SHADE, 0) => {
                if let Some(g) = p.gradient.take() {
                    p.background = Some(g.stops[0].1);
                }
            }
            Act::Choose(SHADE, i) => {
                let Some(shade) = SHADES.get(i as usize - 1) else { return };
                let ends = p.gradient.as_ref().map_or((p.background.unwrap_or(0x9DC3E6), 0xFFFFFF), |g| (g.stops[0].1, g.stops[g.stops.len() - 1].1));
                // From white to white there would be nothing to see.
                let ends = if ends == (0xFFFFFF, 0xFFFFFF) { (0xFFFFFF, 0x9DC3E6) } else { ends };
                p.gradient = Gradient::new(vec![(0., ends.0), (1., ends.1)], shade.1).map(std::sync::Arc::new);
                self.shade(|_| {});
            }
            Act::Toggle(CAP) => self.cap = !self.cap,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let change = self.changes(d)?;
        let cap = self.result_cap(d).map_err(|(page, e)| {
            self.page = page;
            e
        })?;
        if !change.is_empty() || cap.is_some() {
            app.edit_word(|e, s| e.paragraph_format(s, &change, cap));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lengths_with_and_without_their_unit() {
        assert_eq!(read_measure("2,54", Units::Cm), Some(72.));
        assert_eq!(read_measure("1", Units::Inches), Some(72.));
        assert_eq!(read_measure("1 in", Units::Cm), Some(72.));
        assert_eq!(read_measure(" 25,4 mm ", Units::Inches), Some(72.));
        assert_eq!(read_measure("-18 pt", Units::Cm), Some(-18.));
        assert_eq!((read_measure("", Units::Cm), read_measure("x", Units::Cm), read_measure("99999", Units::Cm)), (None, None, None));
        assert_eq!((measure(72., Units::Cm), measure(-0.001, Units::Inches)), ("2,54".to_string(), "0".to_string()));
    }
    /// «Más bordes…» of the ribbon goes to where they are.
    #[test]
    fn more_borders_opens_their_page() {
        use crate::ui::ribbon::parts::{part, Part};
        let mut b = crate::ui::tests::Bench::new();
        b.app.make(crate::ui::Action::NewDocument);
        b.app.make(part(Part::MoreBorders));
        b.paint();
        let seen = &b.app.dialog.as_ref().unwrap().bboxes;
        assert!(seen.contains_key(&ALL) && !seen.contains_key(&LEFT));
    }
}
