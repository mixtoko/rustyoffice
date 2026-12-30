//! Paragraphs of the texts of shapes: line spacing, space before and after, indents, bullets and
//! numbers to choose, superscript and subscript.
use super::super::dialog::docked::named;
use super::super::dialog::letters::Unlike;
use super::super::dialog::{number, whole, Act, Content, Control, Dialog};
use super::super::measures;
use super::objects::{cm, obj, trim, OpO};
use super::*;
use presentation::edit::{number_kind, number_sample, MAX_STOPS, NUMBERS, SIGNS};
use presentation::{ParaInfo, Spacing};

const LINE: u8 = 10;
const LINE_VALUE: u8 = 11;
const BEFORE: u8 = 12;
const AFTER: u8 = 13;
const LEFT: u8 = 14;
const FIRST: u8 = 15;
const FIRST_VALUE: u8 = 16;
pub(super) const LIST: u8 = 17;
const START: u8 = 18;
const ALIGN: u8 = 19;
const RIGHT: u8 = 20;
const PAGE: u8 = 21;
const OWN: u8 = 22;
const COLOR: u8 = 23;
pub(super) const AS_TEXT: u8 = 24;
const SIZE: u8 = 25;
const STOPS: u8 = 26;
const STOP: u8 = 27;
const KIND: u8 = 28;
const ADD: u8 = 29;
const REMOVE: u8 = 30;
const CLEAR: u8 = 31;
const PAGES: [&str; 3] = ["Sangrías y espaciado", "Viñetas y números", "Tabuladores"];
const ALIGNMENTS: [&str; 4] = ["Izquierda", "Centrada", "Derecha", "Justificada"];
const KINDS: [&str; 4] = ["Izquierda", "Centro", "Derecha", "Decimal"];
/// After the bullets and the numbers of the list: another character, and what the file has that is not one of them.
const OTHER: usize = 1 + SIGNS.len() + NUMBERS.len();
const OF_FILE: usize = OTHER + 1;
/// Line spacings with a name; then a multiple and an exact height.
const LINES: [(&str, f32); 4] = [("Sencillo", 1.), ("1,15 líneas", 1.15), ("1,5 líneas", 1.5), ("Doble", 2.)];

/// The place in a list of what several paragraphs do not agree on: none of its options.
const BLANK: usize = usize::MAX;

struct Paragraph {
    line: usize,
    /// First line: none, further in or out of the rest.
    first: usize,
    list: usize,
    page: usize,
    align: usize,
    /// Of the bullet: none is that of the text.
    color: Option<u32>,
    /// It was changed here, and whether only to stop being that of the text: then each shape goes on with its own.
    painted: Option<bool>,
    stops: Vec<(f32, u8)>,
    stop: usize,
    kind: usize,
    /// The kind of number of the file, or nothing if its bullet is a picture.
    file: Option<Option<&'static str>>,
    was: Vec<(u8, String)>,
    /// The line, the first line, the list and the alignment as they were.
    before: (usize, usize, usize, usize),
    para: ParaInfo,
}

impl SlidesView {
    /// The first paragraph the paragraph orders apply to.
    pub(super) fn current_paragraph(&self) -> Option<ParaInfo> {
        if let Some(t) = &self.text {
            let p = t.cur.p.min(t.anchor.p);
            return self.current_text_view()?.paragraphs.get(p).cloned();
        }
        let f = self.shape(*self.sel.first()?)?;
        f.text.as_ref().or(f.cells.first().map(|c| &c.text))?.paragraphs.first().cloned()
    }
}
impl SlidesView {
    /// Those that the orders apply to with whole shapes chosen; none when writing.
    fn whole_paragraphs(&self) -> impl Iterator<Item = &ParaInfo> {
        let some = self.text.is_none();
        let shapes = self.sel.iter().filter(move |_| some).filter_map(|id| self.shape(*id));
        shapes.flat_map(|f| f.text.iter().chain(f.cells.iter().map(|c| &c.text))).flat_map(|t| &t.paragraphs)
    }
    /// What the letters of the chosen shapes do not have alike.
    pub(in crate::ui) fn unlike_letters(&self) -> Unlike {
        let mut u = Unlike::default();
        let mut v = self.whole_paragraphs().map(|p| &p.letter);
        let Some(a) = v.next() else { return u };
        for b in v {
            u.font |= a.font != b.font;
            u.size |= a.size != b.size;
            u.bold |= a.bold != b.bold;
            u.italic |= a.italic != b.italic;
            u.underline |= (a.underline, a.line) != (b.underline, b.line);
            u.strike |= (a.strike, a.double_strike) != (b.strike, b.double_strike);
            u.color |= a.color != b.color;
            u.spacing |= a.spacing != b.spacing;
        }
        u
    }
}
/// Place in the list of lists: none, the bullets and the numbers.
fn list_of(p: &ParaInfo) -> usize {
    match p.bullet {
        1 if p.sign.is_empty() => OF_FILE,
        1 => SIGNS.iter().position(|s| p.sign.starts_with(*s)).map_or(OTHER, |k| 1 + k),
        2 => NUMBERS.iter().position(|n| n.1 == p.sign).map_or(OF_FILE, |k| 1 + SIGNS.len() + k),
        _ => 0,
    }
}

/// The indents that some paragraphs need when they get numbers: two figures and a full stop are wider
/// than a bullet, and the text of the tenth would not be under that of the others.
pub(super) fn room_for_numbers(t: &presentation::TextView, a: usize, b: usize) -> Vec<(usize, ParaFormat)> {
    let wide = |p: &ParaInfo| {
        // Without a list it gets the indents of a new one (`text_edit::paragraphs_with`).
        let (left, hanging) = if p.bullet == 0 { (27. + 36. * p.level as f32, 27.) } else { (p.left, -p.indent) };
        let more = p.letter.size * 1.45 - hanging;
        (p.bullet < 2 && hanging > 0. && more > 0.).then_some(ParaFormat::Indent { left: Some(left + more), first: Some(-hanging - more) })
    };
    (a..=b).filter_map(|k| Some((k, wide(t.paragraphs.get(k)?)?))).collect()
}
/// What an order of the bar changes in some paragraphs that are now with that level and that list.
pub(in crate::ui) fn paragraph_asked(a: Action, now: &[(usize, u8)]) -> Option<ParaFormat> {
    Some(match a {
        Action::HAlign(k) => ParaFormat::Align(k % 4),
        Action::Indent(d) => ParaFormat::Level(d as i32),
        Action::ListText(n) => {
            let wants = 1 + n as u8;
            ParaFormat::Bullet(if now.iter().all(|x| x.1 == wants) { 0 } else { wants })
        }
        Action::LineRule(k) => {
            let v = crate::ui::word::LINE_SPACINGS;
            ParaFormat::Spacing { line: Some(Spacing::Lines(v[k as usize % v.len()])), before: None, after: None }
        }
        _ => return None,
    })
}

impl App {
    /// The first paragraph that those orders apply to: of a slide, or of a shape over the cells.
    fn paragraph_now(&mut self) -> Option<ParaInfo> {
        let fonts = &mut self.fonts;
        match &mut self.tabs.get_mut(self.current)?.view {
            View::Slides(v) => {
                v.ensure(fonts);
                v.current_paragraph()
            }
            View::Sheet(v) => v.paragraph_to_change(fonts),
            _ => None,
        }
    }
    /// The orders of objects that a sheet has too: those of the paragraphs of its shapes.
    pub(super) fn sheet_paragraph_op(&mut self, o: OpO) -> Option<WindowCommand> {
        if matches!(o, OpO::Paragraph | OpO::ListMenu | OpO::Sign(_) | OpO::Number(_) | OpO::NoList) {
            return self.object_op(o);
        }
        None
    }
    pub(super) fn open_paragraph(&mut self) {
        if self.sheet_view().is_some() {
            // Why not is already said.
            if !self.can_edit() {
                return;
            }
        } else if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(p) = self.paragraph_now() else { return self.notify("Elige antes un texto o una forma con texto") };
        let points = |s: Spacing, size: f32| match s {
            Spacing::Points(v) => v,
            Spacing::Lines(v) => v * size * 1.2,
        };
        let (line, value) = match p.line {
            Spacing::Lines(v) => (LINES.iter().position(|l| (l.1 - v).abs() < 0.005).unwrap_or(LINES.len()), trim(v)),
            Spacing::Points(v) => (LINES.len() + 1, trim(v)),
        };
        let first = if p.indent.abs() < 0.05 { 0 } else if p.indent > 0. { 1 } else { 2 };
        let list = list_of(&p);
        let mut was = vec![(LINE_VALUE, value), (BEFORE, trim(points(p.before, p.letter.size))), (AFTER, trim(points(p.after, p.letter.size))), (LEFT, cm(p.left)), (FIRST_VALUE, cm(p.indent.abs())), (START, p.start.to_string()), (RIGHT, cm(p.right)), (OWN, if list == OTHER { p.sign.clone() } else { String::new() }), (SIZE, trim((p.sign_size * 100.).round())), (STOP, p.tabs.first().map_or(String::new(), |t| cm(t.0)))];
        let file = (list == OF_FILE).then(|| number_kind(&p.sign));
        let kind = p.tabs.first().map_or(0, |t| t.1 as usize);
        // What they do not agree on is left blank, and only what is touched changes.
        let (mut line, mut first, mut list, mut align) = (line, first, list, p.align as usize);
        if let Some(View::Slides(v)) = self.view() {
            let mut blank = |id: u8| was.iter_mut().filter(|w| w.0 == id).for_each(|w| w.1.clear());
            let differ = |f: &dyn Fn(&ParaInfo) -> bool| v.whole_paragraphs().any(f);
            if differ(&|o| o.align != p.align) {
                align = BLANK;
            }
            if differ(&|o| o.line != p.line) {
                line = BLANK;
            }
            if differ(&|o| (o.indent - p.indent).abs() > 0.05) {
                first = BLANK;
            }
            if differ(&|o| (o.bullet, &o.sign) != (p.bullet, &p.sign)) {
                list = BLANK;
            }
            let fields: [(u8, &dyn Fn(&ParaInfo) -> bool); 5] = [
                (SIZE, &|o| (o.sign_size - p.sign_size).abs() > 0.005),
                (BEFORE, &|o| points(o.before, o.letter.size) != points(p.before, p.letter.size)),
                (AFTER, &|o| points(o.after, o.letter.size) != points(p.after, p.letter.size)),
                (LEFT, &|o| (o.left - p.left).abs() > 0.05),
                (RIGHT, &|o| (o.right - p.right).abs() > 0.05),
            ];
            fields.into_iter().filter(|f| differ(f.1)).for_each(|f| blank(f.0));
        }
        self.open_dialog(Box::new(Paragraph { line, first, list, page: 0, align, color: p.sign_color, painted: None, stops: p.tabs.clone(), stop: 0, kind, file, was: was.clone(), before: (line, first, list, align), para: p }), was, ALIGN);
    }
    pub(super) fn list_menu(&mut self) {
        let current = self.paragraph_now().map_or(0, |p| list_of(&p));
        let mark = |k: usize, s: String| format!("{}{s}", if k == current { "✓ " } else { "     " });
        let mut v = vec![op(mark(0, crate::lang::tr("Sin viñetas").to_string()), "", obj(OpO::NoList)), rule()];
        v.extend(SIGNS.iter().enumerate().map(|(k, s)| op(mark(1 + k, s.to_string()), "", obj(OpO::Sign(k as u8)))));
        v.push(rule());
        v.extend(NUMBERS.iter().enumerate().map(|(k, n)| op(mark(1 + SIGNS.len() + k, n.0.to_string()), "", obj(OpO::Number(k as u8)))));
        v.extend([rule(), op("Párrafo…", "", obj(OpO::Paragraph))]);
        self.menu_op(Op::Extra(OpX::Obj(OpO::ListMenu)), v);
    }
    pub(super) fn set_sign(&mut self, k: u8) {
        self.paragraph_format(|_| ParaFormat::Sign(SIGNS[k as usize % SIGNS.len()]));
    }
    pub(super) fn set_number(&mut self, k: u8) {
        self.paragraph_format(|_| ParaFormat::Number(NUMBERS[k as usize % NUMBERS.len()].1, 1));
    }
}

fn tag(s: &str) -> Control {
    Control::Column(150., vec![vec![Control::Label(units::label(s))]])
}
fn beside(s: &str, c: Control) -> Vec<Control> {
    vec![tag(s), c]
}
impl Paragraph {
    /// Puts the tab stop that is typed, in place of the one that was there.
    fn add_stop(&mut self, s: &str) -> Result<(), String> {
        if s.trim().is_empty() {
            return Err("Escribe la posición de la tabulación".into());
        }
        let at = measures::between(s, 0. ..=100. * measures::CM)?;
        let same = |x: &(f32, u8)| (x.0 - at).abs() < 0.5;
        if self.stops.len() >= MAX_STOPS && !self.stops.iter().any(same) {
            return Err(trf!("Un párrafo no lleva más de {} tabulaciones", MAX_STOPS));
        }
        self.stops.retain(|x| !same(x));
        self.stop = self.stops.iter().filter(|x| x.0 < at).count();
        self.stops.insert(self.stop, (at, self.kind as u8));
        Ok(())
    }
    fn show_stop(&mut self, d: &mut Dialog) {
        let t = self.stops.get(self.stop);
        d.set(STOP, &t.map_or(String::new(), |t| cm(t.0)));
        self.kind = t.map_or(self.kind, |t| t.1 as usize);
    }
    fn bullets(&self, with: fn(&str, Control) -> Vec<Control>) -> Vec<Vec<Control>> {
        let tr = |s: &str| crate::lang::tr(s).to_string();
        let mut lists = vec![tr("Sin viñetas")];
        lists.extend(SIGNS.iter().map(|s| s.to_string()));
        lists.extend(NUMBERS.iter().map(|n| n.0.to_string()));
        lists.push(tr("Otro carácter"));
        if let Some(f) = self.file {
            lists.push(f.map_or_else(|| tr("La del archivo"), number_sample));
        }
        let mut l = with("Viñeta o número", Control::Dropdown { id: LIST, width: 200., options: lists, selected: self.list });
        if self.list == OTHER {
            l.push(Control::TextField { id: OWN, width: 60. });
        }
        let mut v = vec![l];
        if self.numbered() {
            v.push(with("Empieza en", Control::TextField { id: START, width: 70. }));
        }
        if (1..BLANK).contains(&self.list) {
            let mut color = with("Color", Control::Color { id: COLOR, color: self.color });
            color.push(Control::Checkbox { id: AS_TEXT, text: "Como el texto".into(), on: self.color.is_none() });
            v.push(color);
            v.push(with("Tamaño (%)", Control::TextField { id: SIZE, width: 70. }));
        }
        v
    }
    /// The alignment, the first line and the line spacing, each with its name.
    fn places(&self, with: fn(&str, Control) -> Vec<Control>) -> [Vec<Control>; 3] {
        let tr = |s: &str| crate::lang::tr(s).to_string();
        let mut lines: Vec<String> = LINES.iter().map(|l| tr(l.0)).collect();
        lines.extend([tr("Múltiple"), tr("Exacto (pt)")]);
        let mut a = with("Interlineado", Control::Dropdown { id: LINE, width: 200., options: lines, selected: self.line });
        if (LINES.len()..BLANK).contains(&self.line) {
            a.push(Control::TextField { id: LINE_VALUE, width: 70. });
        }
        let mut c = with("Primera línea", Control::Dropdown { id: FIRST, width: 200., options: vec![tr("Como las demás"), tr(&units::label("Hacia dentro (cm)")), tr(&units::label("Hacia fuera (cm)"))], selected: self.first });
        if (1..BLANK).contains(&self.first) {
            c.push(Control::TextField { id: FIRST_VALUE, width: 70. });
        }
        let align = with("Alineación", Control::Dropdown { id: ALIGN, width: 200., options: ALIGNMENTS.map(tr).to_vec(), selected: self.align });
        [align, c, a]
    }
    fn numbered(&self) -> bool {
        (1 + SIGNS.len()..OTHER).contains(&self.list) || self.list == OF_FILE && matches!(self.file, Some(Some(_)))
    }
    fn tab_stops(&self) -> Vec<Vec<Control>> {
        let tr = |s: &str| crate::lang::tr(s).to_string();
        let text = |s: &str| Control::Column(110., vec![vec![Control::Label(units::label(s))]]);
        let stops = self.stops.iter().map(|t| format!("{} {}   {}", cm(t.0), measures::unit().symbol(), tr(KINDS[t.1 as usize % 4]))).collect();
        let form = vec![
            vec![text("Posición"), Control::TextField { id: STOP, width: 70. }, Control::Label(measures::unit().symbol().into())],
            vec![text("Alineación"), Control::Dropdown { id: KIND, width: 140., options: KINDS.map(tr).to_vec(), selected: self.kind }],
            vec![Control::Button { id: ADD, text: "Poner".into() }, Control::Button { id: REMOVE, text: "Quitar".into() }, Control::Button { id: CLEAR, text: "Quitar todas".into() }],
        ];
        vec![vec![Control::List { id: STOPS, width: 210., rows: 6, options: stops, selected: self.stop }, Control::Column(280., form)]]
    }
}
impl Content for Paragraph {
    fn title(&self) -> String {
        "Párrafo".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn brief(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let field = |id| Control::TextField { id, width: 70. };
        let mut v = Vec::from(self.places(named));
        v.extend([named("Espacio antes (pt)", field(BEFORE)), named("Espacio después (pt)", field(AFTER)), named("Sangría izquierda (cm)", field(LEFT)), named("Sangría derecha (cm)", field(RIGHT))]);
        v.extend(self.bullets(named));
        v
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Tabs { id: PAGE, options: PAGES.to_vec(), selected: self.page }]];
        if self.page > 0 {
            v.extend(if self.page == 1 { self.bullets(beside) } else { self.tab_stops() });
            return v;
        }
        let [align, c, a] = self.places(beside);
        let field = |id| Control::TextField { id, width: 70. };
        v.extend([align, vec![tag("Sangría izquierda (cm)"), field(LEFT), tag("Sangría derecha (cm)"), field(RIGHT)], c, a, vec![tag("Espacio antes (pt)"), field(BEFORE), tag("Espacio después (pt)"), field(AFTER)]]);
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LINE, k) => {
                let k = k as usize;
                if k == LINES.len() + 1 && (self.line <= LINES.len() || self.line == BLANK) {
                    d.set(LINE_VALUE, "18");
                } else if k < LINES.len() || self.line > LINES.len() || d.text(LINE_VALUE).is_empty() {
                    d.set(LINE_VALUE, &trim(LINES.get(k).map_or(1.2, |l| l.1)));
                }
                self.line = k;
            }
            Act::Choose(FIRST, k) => {
                if matches!(self.first, 0 | BLANK) && k > 0 {
                    d.set(FIRST_VALUE, &cm(0.63 * measures::CM));
                }
                self.first = k as usize;
            }
            Act::Choose(LIST, k) => {
                self.list = k as usize;
                if self.list == OTHER {
                    d.focus = OWN;
                }
            }
            Act::Choose(PAGE, k) => {
                self.page = k as usize % PAGES.len();
                d.focus = [ALIGN, LIST, STOP][self.page];
            }
            Act::Choose(ALIGN, k) => self.align = k as usize,
            Act::Color(COLOR, c) => (self.color, self.painted) = (c, Some(false)),
            Act::Toggle(AS_TEXT) => {
                self.color = if self.color.is_some() { None } else { Some(self.para.sign_color.unwrap_or(self.para.letter.color)) };
                self.painted = Some(self.color.is_some() && self.para.sign_color.is_none());
            }
            Act::Choose(STOPS, k) => {
                self.stop = k as usize;
                self.show_stop(d);
            }
            Act::Choose(KIND, k) => {
                self.kind = k as usize;
                // The one chosen, if no other is being typed.
                if let Some(t) = self.stops.get_mut(self.stop).filter(|t| cm(t.0) == d.text(STOP).trim()) {
                    t.1 = k as u8;
                }
            }
            Act::Button(ADD) => d.note = self.add_stop(&d.text(STOP).to_string()).err(),
            Act::Button(REMOVE) if self.stop < self.stops.len() => {
                self.stops.remove(self.stop);
                self.stop = self.stop.min(self.stops.len().saturating_sub(1));
                self.show_stop(d);
            }
            Act::Button(CLEAR) => {
                self.stops.clear();
                self.stop = 0;
                self.show_stop(d);
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        // One that was typed and not put.
        let typed = d.text(STOP).trim().to_string();
        if self.page == 2 && !typed.is_empty() && typed != self.stops.get(self.stop).map_or(String::new(), |t| cm(t.0)) {
            self.add_stop(&typed)?;
        }
        let changed = |id: u8| !self.was.iter().any(|w| w.0 == id && w.1 == d.text(id).trim());
        let value = |id: u8, max: f64| number(d.text(id)).filter(|v| (0.0..=max).contains(v)).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", d.text(id).trim(), 0, trim(max as f32)));
        let length = |id: u8| measures::between(d.text(id), 0. ..=100. * measures::CM);
        let mut v = vec![];
        // The list first: it sets indents of its own, which the ones written here change.
        if self.list != self.before.2 || self.numbered() && changed(START) || self.list == OTHER && changed(OWN) {
            let number = |kind| Ok::<_, String>(ParaFormat::Number(kind, whole(value(START, 32_767.)?)?.max(1.) as u32));
            let of_file = self.file.flatten();
            v.extend(match self.list {
                0 => Some(ParaFormat::Bullet(0)),
                k if k <= SIGNS.len() => Some(ParaFormat::Sign(SIGNS[k - 1])),
                OTHER => {
                    let mut c = d.text(OWN).trim().chars();
                    Some(ParaFormat::Sign(c.next().filter(|_| c.next().is_none()).ok_or("Escribe un solo carácter para la viñeta")?))
                },
                k if k < OTHER => Some(number(NUMBERS[(k - 1 - SIGNS.len()) % NUMBERS.len()].1)?),
                _ => of_file.map(number).transpose()?,
            });
        }
        if (1..BLANK).contains(&self.list) {
            let color = self.painted.map(|_| self.color);
            let size = if changed(SIZE) {
                let x = number(d.text(SIZE)).filter(|v| (25. ..=400.).contains(v));
                Some(x.ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", d.text(SIZE).trim(), 25, 400))? as f32 / 100.)
            } else {
                None
            };
            if color.is_some() || size.is_some() {
                v.push(ParaFormat::SignLook { color, size });
            }
        }
        if self.align != self.before.3 {
            v.push(ParaFormat::Align(self.align as u8));
        }
        if changed(RIGHT) {
            v.push(ParaFormat::Right(length(RIGHT)?));
        }
        if self.stops != self.para.tabs {
            v.push(ParaFormat::Tabs(self.stops.clone().into()));
        }
        let line = if self.line != self.before.0 || (LINES.len()..BLANK).contains(&self.line) && changed(LINE_VALUE) {
            Some(match self.line {
                k if k < LINES.len() => Spacing::Lines(LINES[k].1),
                k if k == LINES.len() => Spacing::Lines(value(LINE_VALUE, 20.)?.max(0.1) as f32),
                _ => Spacing::Points(value(LINE_VALUE, 1500.)?.max(1.) as f32),
            })
        } else {
            None
        };
        let space = |id: u8| -> Result<Option<Spacing>, String> { if changed(id) { Ok(Some(Spacing::Points(value(id, 1500.)? as f32))) } else { Ok(None) } };
        let (before, after) = (space(BEFORE)?, space(AFTER)?);
        if line.is_some() || before.is_some() || after.is_some() {
            v.push(ParaFormat::Spacing { line, before, after });
        }
        let left = if changed(LEFT) { Some(length(LEFT)?) } else { None };
        let first = if self.first != self.before.1 || (1..BLANK).contains(&self.first) && changed(FIRST_VALUE) {
            let x = length(FIRST_VALUE)?;
            Some([0., x, -x][self.first % 3])
        } else {
            None
        };
        if left.is_some() || first.is_some() {
            v.push(ParaFormat::Indent { left, first });
        }
        if !v.is_empty() {
            let own = self.painted == Some(true);
            app.paragraph_formats(|_, letters| {
                let mut v = v.clone();
                for f in &mut v {
                    if let (ParaFormat::SignLook { color: Some(c), .. }, true, Some(l)) = (f, own, letters) {
                        *c = Some(l);
                    }
                }
                v
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn bench() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.app.make(Action::Impress(Op::TextBox));
        b.app.paste_slides("uno\ndos", false);
        b.paint();
        b
    }
    fn para(b: &mut Bench, k: usize) -> ParaInfo {
        b.paint();
        b.app.slides().unwrap().current_text_view().unwrap().paragraphs[k].clone()
    }

    #[test]
    fn copied_letters_are_pasted_as_they_were() {
        let bold = |b: &mut Bench| {
            let v = b.app.slides().unwrap();
            let bytes = v.editor.as_mut().unwrap().bytes().unwrap();
            let mut q = ooxml::Package::from_bytes(bytes).unwrap();
            String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap().matches("b=\"1\"").count()
        };
        let mut b = bench();
        b.app.make(Action::All);
        b.app.make(Action::Bold);
        let was = bold(&mut b);
        assert!(was > 0);
        b.app.make(Action::All);
        let Some(crate::ui::WindowCommand::Copy(s)) = b.app.make(Action::Cut) else { panic!("nothing cut") };
        assert_eq!(s, "uno\ndos");
        b.app.paste_slides(&s, false);
        assert_eq!(bold(&mut b), was);
        // Something else from the clipboard, or pasting without format, is only text.
        b.app.make(Action::Impress(Op::TextBox));
        b.app.paste_slides(&s, true);
        b.app.paste_slides("tres", false);
        assert_eq!(bold(&mut b), was);
        b.app.paste_slides(&s, false);
        assert!(bold(&mut b) > was);
    }
    #[test]
    fn spacing_indent_and_list() {
        let mut b = bench();
        b.app.make(Action::All);
        b.app.make(obj(OpO::Paragraph));
        b.paint();
        b.app.dialog_action(Act::Choose(LINE, 2));
        b.app.dialog_action(Act::Choose(PAGE, 1));
        b.app.dialog_action(Act::Choose(LIST, 1 + SIGNS.len() as u16 + 5));
        let d = b.app.dialog.as_mut().unwrap();
        d.set(BEFORE, "6");
        d.set(START, "4");
        d.set(LEFT, "2");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        for k in 0..2 {
            let p = para(&mut b, k);
            assert!(p.line == Spacing::Lines(1.5) && p.before == Spacing::Points(6.) && p.bullet == 2 && p.sign == "romanLcPeriod" && p.start == 4 && (p.left - 56.7).abs() < 0.1, "{p:?}");
        }
        b.app.make(Action::Undo);
        b.app.slides().unwrap().sel = b.app.slides().unwrap().shapes().last().map(|f| f.id).into_iter().collect();
        b.paint();
        let p = b.app.slides().unwrap().current_paragraph().unwrap();
        assert!(p.bullet == 0 && p.before != Spacing::Points(6.));
    }
    #[test]
    fn alignment_right_margin_look_of_the_bullet_and_tab_stops() {
        let mut b = bench();
        b.app.make(Action::All);
        b.app.make(obj(OpO::Paragraph));
        b.app.dialog_action(Act::Choose(ALIGN, 2));
        b.app.dialog.as_mut().unwrap().set(RIGHT, "1");
        b.app.dialog_action(Act::Choose(PAGE, 1));
        b.app.dialog_action(Act::Choose(LIST, OTHER as u16));
        b.app.dialog.as_mut().unwrap().set(OWN, "→");
        b.app.dialog.as_mut().unwrap().set(SIZE, "150");
        b.app.dialog_action(Act::Color(COLOR, Some(0x12AB34)));
        b.app.dialog_action(Act::Choose(PAGE, 2));
        b.app.dialog.as_mut().unwrap().set(STOP, "4");
        b.app.dialog_action(Act::Button(ADD));
        // This one is not put, only typed.
        b.app.dialog.as_mut().unwrap().set(STOP, "2");
        b.app.dialog_action(Act::Choose(KIND, 3));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        for k in 0..2 {
            let p = para(&mut b, k);
            assert!(p.align == 2 && (p.right - measures::CM).abs() < 0.1 && p.sign == "→" && p.sign_color == Some(0x12AB34) && p.sign_size == 1.5, "{p:?}");
            assert!(p.tabs.len() == 2 && (p.tabs[0].0 - 2. * measures::CM).abs() < 0.1 && p.tabs[0].1 == 3 && p.tabs[1].1 == 0, "{p:?}");
        }
        // Back to that of the text, and without stops.
        b.app.make(obj(OpO::Paragraph));
        b.app.dialog_action(Act::Toggle(AS_TEXT));
        b.app.dialog_action(Act::Button(CLEAR));
        b.app.dialog_action(Act::Accept);
        let p = para(&mut b, 0);
        assert!(p.sign_color.is_none() && p.tabs.is_empty() && p.sign == "→", "{p:?}");
    }
    #[test]
    fn numbers_of_two_figures_fit() {
        let mut b = bench();
        b.app.make(Action::All);
        b.app.make(Action::ListText(false));
        let p = para(&mut b, 1);
        assert!(p.bullet == 1 && p.left == 27. && p.indent == -27.);
        b.app.make(Action::SetSize(280));
        b.app.make(Action::ListText(true));
        let p = para(&mut b, 1);
        assert!(p.bullet == 2 && (p.left - 40.6).abs() < 0.1 && (p.indent + 40.6).abs() < 0.1, "{p:?}");
        // Chosen again, they stay; and it is undone at once.
        b.app.make(Action::Undo);
        assert_eq!((para(&mut b, 1).bullet, para(&mut b, 1).left), (1, 27.));
    }
    #[test]
    fn a_number_of_the_file_that_is_not_offered_stays() {
        let mut b = bench();
        b.app.make(Action::All);
        b.app.paragraph_format(|_| ParaFormat::Number("arabicPlain", 3));
        b.paint();
        b.app.make(obj(OpO::Paragraph));
        b.app.dialog_action(Act::Choose(PAGE, 1));
        b.app.dialog.as_mut().unwrap().set(START, "5");
        b.app.dialog_action(Act::Accept);
        let p = para(&mut b, 0);
        assert!(p.sign == "arabicPlain" && p.start == 5, "{p:?}");
    }
    #[test]
    fn the_buttons_of_the_direction_only_with_text_to_the_left() {
        let mut b = bench();
        let rtl = |b: &mut Bench| {
            b.paint();
            b.app.slides().unwrap().appearance().rtl
        };
        assert_eq!(rtl(&mut b), None);
        b.app.make(Action::WriterLayout(crate::ui::writer_layout::Am::Direction(true)));
        assert_eq!(rtl(&mut b), Some(true));
        b.app.make(Action::WriterLayout(crate::ui::writer_layout::Am::Direction(false)));
        assert_eq!(rtl(&mut b), None);
        b.app.make(Action::All);
        b.write("\u{5e9}\u{5dc}\u{5d5}\u{5dd}");
        assert_eq!(rtl(&mut b), Some(false));
    }
    #[test]
    fn a_text_that_begins_in_hebrew_runs_from_right_to_left() {
        let mut b = bench();
        b.app.make(Action::All);
        b.app.key(Key::Backspace, Mods::default(), None);
        b.write("\u{5e9}\u{5dc}\u{5d5}\u{5dd}.");
        b.paint();
        assert_eq!(b.app.slides().unwrap().appearance().rtl, Some(true));
    }
    #[test]
    fn the_cursor_in_text_from_right_to_left() {
        let mut b = bench();
        b.app.make(Action::All);
        // Two words of four letters.
        b.write("\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}");
        let place = |b: &mut Bench, i: usize| {
            b.paint();
            let tv = b.app.slides().unwrap().current_text_view().unwrap();
            crate::ui::text_moves::cursor_pos(tv, BodyPos { p: 0, i }).unwrap().0
        };
        for rtl in [false, true] {
            b.app.make(Action::WriterLayout(crate::ui::writer_layout::Am::Direction(rtl)));
            // Each letter further to the left than the one before.
            let xs: Vec<f32> = [0, 2, 4, 6, 8, 9, 11, 13, 15, 17].map(|i| place(&mut b, i)).to_vec();
            assert!(xs.windows(2).all(|x| x[0] > x[1] + 0.5), "{rtl} {xs:?}");
            // A click at each place, and past both ends, goes to it.
            let v = b.app.slides().unwrap();
            let (id, h) = (v.text.as_ref().unwrap().shape, v.current_text_view().unwrap().checkpoints[0].clone());
            let y = h.y + h.h / 2.;
            for (i, x) in [0, 2, 4, 6, 8, 9, 11, 13, 15, 17].into_iter().zip(&xs).skip(1).take(8) {
                assert_eq!(v.pos_at(id, *x, y).i, i, "{rtl} {xs:?}");
            }
            let ends = [v.pos_at(id, xs[9] - 30., y).i, v.pos_at(id, xs[0] + 30., y).i];
            assert_eq!(ends, if rtl { [17, 0] } else { [0, 17] });
        }
        // What is chosen is marked from its left.
        b.app.make(Action::All);
        let mut o = vec![];
        let v = b.app.slides().unwrap();
        let f = v.shape(v.text.as_ref().unwrap().shape).unwrap().clone();
        v.text_marks(&mut o, &f);
        let marks: Vec<f32> = o.iter().filter_map(|c| if let render::Command::Overlay { w, .. } = c { Some(*w) } else { None }).collect();
        assert!(!marks.is_empty() && marks.iter().all(|w| *w > 0.), "{marks:?}");
    }
    #[test]
    fn superscript_with_the_keyboard() {
        let mut b = bench();
        b.app.make(Action::All);
        let m = Mods { ctrl: true, shift: true, alt: false };
        b.app.key(Key::Char('p'), m, None);
        b.paint();
        assert_eq!(b.app.slides().unwrap().current_letter().unwrap().rise, 30);
        b.app.key(Key::Char('b'), m, None);
        b.paint();
        assert_eq!(b.app.slides().unwrap().current_letter().unwrap().rise, -25);
        b.app.key(Key::Char('b'), m, None);
        b.paint();
        assert_eq!(b.app.slides().unwrap().current_letter().unwrap().rise, 0);
    }
}
