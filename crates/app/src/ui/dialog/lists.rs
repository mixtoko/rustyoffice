//! A list made to measure, level by level, or the numbering of the headings.
use super::super::lists::first_mark;
use super::super::measures::{self, show as cm, CM};
use super::*;
use document::edit::{chapter_library, number_library, ListLevel, ListLevels};

const FORMATS: [(&str, &str); 11] = [
    ("Viñeta", "bullet"),
    ("1, 2, 3…", "decimal"),
    ("01, 02, 03…", "decimalZero"),
    ("001, 002, 003…", "001, 002, 003, ..."),
    ("0001, 0002, 0003…", "0001, 0002, 0003, ..."),
    ("00001, 00002, 00003…", "00001, 00002, 00003, ..."),
    ("a, b, c…", "lowerLetter"),
    ("A, B, C…", "upperLetter"),
    ("i, ii, iii…", "lowerRoman"),
    ("I, II, III…", "upperRoman"),
    ("Sin número", "none"),
];

const BULLET: u8 = 1;
pub(in super::super) const BEFORE: u8 = 2;
const AFTER: u8 = 3;
pub(in super::super) const START: u8 = 4;
const LEFT: u8 = 5;
const HANGING: u8 = 6;
const LEVEL: u8 = 10;
const FORMAT: u8 = 11;
const SHOWN: u8 = 12;
const PRESET: u8 = 13;
pub(in super::super) const ON: u8 = 14;
pub(in super::super) const BOLD: u8 = 15;
const ITALIC: u8 = 16;
pub(in super::super) const COLOR: u8 = 17;
pub(in super::super) const FONT: u8 = 20;
pub(in super::super) const ALIGN: u8 = 18;
pub(in super::super) const FOLLOW: u8 = 19;

struct Form {
    levels: ListLevels,
    level: usize,
    chapters: bool,
    /// The headings are numbered.
    on: bool,
    preset: usize,
}

/// What goes before the numbers, how many levels show and what goes after: `(%1.%2)` in the
/// second level is `(`, 2, `)`. Anything else, all before.
fn parts(l: &ListLevel, i: usize) -> (String, usize, String) {
    for n in (1..=i + 1).rev() {
        let v = numbers(n, i);
        if let Some(k) = l.text.find(&v) {
            let (a, b) = (&l.text[..k], &l.text[k + v.len()..]);
            if !shows_level(a) && !shows_level(b) {
                return (a.into(), n, b.into());
            }
        }
    }
    (l.text.clone(), 0, String::new())
}
/// Whether a text has the number of a level in it: any other `%` is only a sign.
fn shows_level(s: &str) -> bool {
    s.as_bytes().windows(2).any(|w| w[0] == b'%' && matches!(w[1], b'1'..=b'9'))
}
/// The numbers of the last `n` levels up to the `i`-th one.
fn numbers(n: usize, i: usize) -> String {
    (i + 1 - n.min(i + 1)..i + 1).map(|k| format!("%{}", k + 1)).collect::<Vec<_>>().join(".")
}

impl App {
    pub(super) fn open_list_form(&mut self, chapters: bool) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let (levels, level) = if chapters {
            (self.current_chapters().unwrap_or_else(|| presets().remove(0)), 0)
        } else {
            self.current_list().unwrap_or_else(|| (number_library().remove(0), 0))
        };
        let preset = if chapters { presets().iter().position(|p| *p == levels).map_or(0, |i| i + 1) } else { 0 };
        let f = Form { levels, level, chapters, on: true, preset };
        let fields = f.fields();
        self.open_dialog(Box::new(f), fields, LEVEL);
    }
}
fn presets() -> Vec<ListLevels> {
    chapter_library(crate::lang::tr("Capítulo"))
}

impl Form {
    fn fields(&self) -> Vec<(u8, String)> {
        let l = &self.levels[self.level];
        let (a, _, b) = parts(l, self.level);
        let bullet = l.format == "bullet";
        vec![(BULLET, if bullet { l.text.clone() } else { "•".into() }), (BEFORE, if bullet { String::new() } else { a }), (AFTER, if bullet { ".".into() } else { b }), (START, l.start.to_string()), (LEFT, cm(l.left)), (HANGING, cm(l.hanging)), (FONT, l.look.font.clone().unwrap_or_default())]
    }
    fn show(&self, d: &mut Dialog) {
        for (id, s) in self.fields() {
            d.set(id, &s);
        }
    }
    /// The level chosen with what its fields say now.
    fn read(&self, d: &Dialog) -> Result<ListLevel, String> {
        let mut l = self.levels[self.level].clone();
        if l.format == "bullet" {
            l.text = d.text(BULLET).trim().chars().take(1).collect();
            if l.text.is_empty() {
                return Err("Escribe la viñeta".into());
            }
        } else {
            let n = parts(&self.levels[self.level], self.level).1;
            l.text = format!("{}{}{}", d.text(BEFORE), if n > 0 { numbers(n, self.level) } else { String::new() }, d.text(AFTER)).chars().take(60).collect();
            l.start = d.text(START).trim().parse().ok().filter(|n| *n <= 99_999 || *n == self.levels[self.level].start).ok_or("El número va de 0 a 99999")?;
        }
        // As shown they have fewer decimals: what was not touched stays as it was.
        let measure = |id: u8, was: f32, least: f32| if d.text(id).trim() == cm(was) { Ok(was) } else { measures::between(d.text(id), least * CM..=50. * CM) };
        l.left = measure(LEFT, l.left, 0.)?;
        l.hanging = measure(HANGING, l.hanging, -50.)?;
        // Empty, that of the text.
        l.look.font = Some(d.text(FONT).trim().chars().take(100).collect::<String>()).filter(|f| !f.is_empty());
        Ok(l)
    }
    fn keep(&mut self, d: &Dialog) {
        if let Ok(l) = self.read(d) {
            self.levels[self.level] = l;
        }
    }
}

impl Content for Form {
    fn title(&self) -> String {
        if self.chapters { "Numeración de los títulos".into() } else { "Lista a medida".into() }
    }
    fn width(&self) -> f32 {
        620.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Label(s.into());
        let mut now = self.levels.clone();
        if let Ok(l) = self.read(d) {
            now[self.level] = l;
        }
        let l = &now[self.level];
        let mut rows = vec![];
        if self.chapters {
            let mut v = vec![crate::lang::tr("A medida").to_string()];
            v.extend(presets().iter().map(|p| (0..3).map(|i| first_mark(p, i)).collect::<Vec<_>>().join("   ")));
            rows.push(vec![Control::Checkbox { id: ON, text: "Numerar los títulos".into(), on: self.on }, Control::Dropdown { id: PRESET, width: 240., options: v, selected: self.preset }]);
        }
        let mut right = vec![vec![tag("Tipo"), Control::Dropdown { id: FORMAT, width: 160., options: FORMATS.iter().map(|f| f.0.to_string()).collect(), selected: FORMATS.iter().position(|f| f.1 == l.format).unwrap_or(1) }, tag("Fuente"), Control::Combo { id: FONT, width: 140., kind: picker::Kind::Font }]];
        if l.format == "bullet" {
            right.push(vec![tag("Viñeta"), Control::TextField { id: BULLET, width: 50. }]);
        } else {
            right.push(vec![tag("Antes"), Control::TextField { id: BEFORE, width: 120. }, tag("Después"), Control::TextField { id: AFTER, width: 60. }]);
            let shown: Vec<String> = (0..=self.level + 1).map(|n| if n == 0 { crate::lang::tr("Ninguno").to_string() } else { first_mark(&{
                let mut v = now.clone();
                v[self.level].text = numbers(n, self.level);
                v
            }, self.level) }).collect();
            right.push(vec![tag("Números"), Control::Dropdown { id: SHOWN, width: 120., options: shown, selected: parts(l, self.level).1 }, tag("Empieza en"), Control::TextField { id: START, width: 60. }]);
        }
        right.push(vec![tag("Texto a (cm)"), Control::TextField { id: LEFT, width: 60. }, tag("Número antes (cm)"), Control::TextField { id: HANGING, width: 60. }]);
        let k = &l.look;
        let list = |id: u8, v: [&str; 3], selected: u8| Control::Dropdown { id, width: 110., options: v.iter().map(|s| s.to_string()).collect(), selected: selected as usize };
        right.push(vec![Control::Checkbox { id: BOLD, text: "Negrita".into(), on: k.bold == Some(true) }, Control::Checkbox { id: ITALIC, text: "Cursiva".into(), on: k.italic == Some(true) }, tag("Color"), Control::Color { id: COLOR, color: k.color }]);
        right.push(vec![tag("Alineación"), list(ALIGN, ["Izquierda", "Centro", "Derecha"], k.align), tag("Seguido de"), list(FOLLOW, ["Tabulación", "Espacio", "Nada"], k.follow)]);
        right.push(vec![Control::Marks((0..9).map(|i| (now[i].left - now[i].hanging, now[i].left, first_mark(&now, i), i == self.level)).collect())]);
        let names = (1..=9).map(|n| if self.chapters { format!("{} {n}", crate::lang::trc("nivel", "Título")) } else { trf!("Nivel {}", n) }).collect();
        rows.push(vec![Control::List { id: LEVEL, width: 120., rows: 9, options: names, selected: self.level }, Control::Column(450., right)]);
        rows
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        self.keep(d);
        match a {
            Act::Toggle(ON) => self.on = !self.on,
            Act::Choose(PRESET, i) => {
                self.preset = i as usize;
                if let Some(p) = presets().into_iter().nth((i as usize).wrapping_sub(1)) {
                    (self.levels, self.on) = (p, true);
                }
            }
            Act::Choose(LEVEL, i) => self.level = i.min(8) as usize,
            Act::Choose(FORMAT, i) => {
                let l = &mut self.levels[self.level];
                let f = FORMATS[i as usize % FORMATS.len()].1;
                if (f == "bullet") != (l.format == "bullet") || f != "none" && l.format == "none" && !l.text.contains('%') {
                    l.text = if f == "bullet" { "•".into() } else { numbers(1, self.level) + "." };
                }
                l.format = f.into();
                self.preset = 0;
            }
            Act::Toggle(id @ (BOLD | ITALIC)) => {
                let k = &mut self.levels[self.level].look;
                let v = if id == BOLD { &mut k.bold } else { &mut k.italic };
                *v = if *v == Some(true) { None } else { Some(true) };
                self.preset = 0;
            }
            Act::Color(COLOR, c) => (self.levels[self.level].look.color, self.preset) = (c, 0),
            Act::Choose(ALIGN, i) => (self.levels[self.level].look.align, self.preset) = (i.min(2) as u8, 0),
            Act::Choose(FOLLOW, i) => (self.levels[self.level].look.follow, self.preset) = (i.min(2) as u8, 0),
            Act::Choose(SHOWN, n) => {
                let i = self.level;
                let (a, _, b) = parts(&self.levels[i], i);
                let n = (n as usize).min(i + 1);
                self.levels[i].text = format!("{a}{}{b}", if n > 0 { numbers(n, i) } else { String::new() });
                self.preset = 0;
            }
            _ => {}
        }
        self.show(d);
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.levels[self.level] = self.read(d)?;
        if self.chapters {
            app.set_chapters(self.on.then_some(&self.levels));
        } else {
            app.set_list(&self.levels);
        }
        Ok(())
    }
}

/// The marks of the levels where they will be, with a grey line for the text.
pub(super) fn paint_marks(app: &mut App, o: &mut Vec<Command>, c: Rect, v: &[(f32, f32, String, bool)], t: &Theme) {
    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
    o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
    o.push(Command::Clip { x: c[0] + 1., y: c[1] + 1., w: c[2] - 2., h: c[3] - 2. });
    // So the furthest one still shows its text.
    let far = v.iter().map(|x| x.1).fold(0f32, f32::max);
    let k = ((c[2] - 90.) / far.max(1.)).min(1.);
    let step = (c[3] - 8.) / v.len().max(1) as f32;
    for (i, (mark, text, s, on)) in v.iter().enumerate() {
        let y = c[1] + 4. + (i as f32 + 0.5) * step;
        let x = c[0] + 10. + mark.max(0.) * k;
        let w = app.raw_label(o, s, x, y, 12., if *on { crate::LIGHT.accent } else { 0x202020 }, false);
        let tx = (c[0] + 10. + text * k).max(x + w + 5.);
        o.push(Command::Rect { x: tx, y: y - 1.5, w: (c[0] + c[2] - 14. - tx).max(10.), h: 3., color: 0xD8D8D8 });
    }
    o.push(Command::EndClip);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_of_a_level_in_parts() {
        let l = |t: &str| ListLevel { format: "decimal".into(), text: t.into(), start: 1, left: 0., hanging: 0., look: Default::default() };
        assert_eq!(parts(&l("(%1.%2)"), 1), ("(".into(), 2, ")".into()));
        assert_eq!(parts(&l("%2."), 1), (String::new(), 1, ".".into()));
        assert_eq!(parts(&l("Art. %1 -"), 0), ("Art. ".into(), 1, " -".into()));
        assert_eq!(parts(&l("%1/%3"), 2), ("%1/%3".into(), 0, String::new()));
        assert_eq!(numbers(2, 2), "%2.%3");
    }
}
