//! Character: everything about the letters in one place.
use super::super::letters::Letters;
use super::*;
use document::Underline;

const UNDERLINES: [(&str, Option<Underline>); 7] = [
    ("Ninguno", None),
    ("Simple", Some(Underline::Simple)),
    ("Doble", Some(Underline::Double)),
    ("Grueso", Some(Underline::Thick)),
    ("Puntos", Some(Underline::Points)),
    ("Rayas", Some(Underline::Dashed)),
    ("Ondulado", Some(Underline::Wave)),
];
const STRIKES: [&str; 3] = ["Ninguno", "Simple", "Doble"];
const CAPS: [&str; 3] = ["Como están escritas", "Todo en mayúsculas", "Versalitas"];
const POSITIONS: [(&str, i8); 3] = [("Normal", 0), ("Superíndice", 1), ("Subíndice", -1)];

/// From 61 on, so that it fits in the same dialog as the paragraph.
pub(super) const FONT: u8 = 61;
pub(in super::super) const SIZE: u8 = 62;
pub(in super::super) const SPACING: u8 = 63;
const RAISE: u8 = 64;
pub(in super::super) const UNDERLINE: u8 = 72;
pub(in super::super) const OVERLINE: u8 = 82;
const OVERLINE_COLOR: u8 = 83;
pub(in super::super) const LANGUAGE: u8 = 84;

pub(in super::super) const STRETCH: u8 = 85;
pub(in super::super) const OUTLINE: u8 = 86;
pub(in super::super) const SHADOW: u8 = 87;
pub(in super::super) const RELIEF: u8 = 88;
const RELIEFS: [(&str, i8); 3] = [("Ninguno", 0), ("Realzado", 1), ("Grabado", -1)];

pub(super) struct Character {
    pub now: Letters,
    pub before: Letters,
    /// Letters of a cell, which have fewer formats.
    pub cell: bool,
}

/// Languages to choose from, with the one there is.
fn languages(now: u16) -> Vec<(u16, String)> {
    let mut v = vec![(document::lang::UNSPECIFIED, crate::lang::tr("El del documento").to_string()), (document::lang::NO_PROOFING, crate::lang::tr("Ninguno (no revisar)").to_string())];
    v.extend(super::super::writer_layout::tools::languages(&::spellcheck::available()).iter().map(|l| (document::lang::number(l), super::super::spelling::lang_name(l))));
    if !v.iter().any(|l| l.0 == now) {
        v.push((now, document::lang::name(now).map_or_else(String::new, |l| super::super::spelling::lang_name(&l))));
    }
    v
}

/// Width of the letters, with its sign or not.
fn stretch(s: &str) -> Option<u16> {
    number(s.trim_end_matches('%')).map(|v| v.round()).filter(|v| (1. ..=600.).contains(v)).map(|v| v as u16)
}
fn points(v: f32) -> String {
    crate::regional::decimal(format!("{}", (v * 100.).round() / 100.))
}

impl App {
    pub(super) fn open_letters(&mut self) {
        let Some(l) = self.letters_now() else { return self.notify("Pon el cursor en el texto del documento") };
        let (f, fields) = Character::of(l, matches!(self.view(), Some(View::Sheet(_))));
        self.open_dialog(Box::new(f), fields, FONT);
    }
}

impl Character {
    /// The dialog for some letters, with what its fields say.
    pub fn of(l: Letters, cell: bool) -> (Character, Vec<(u8, String)>) {
        let fields = vec![(FONT, l.font.clone()), (SIZE, picker::size_text(l.size)), (SPACING, points(l.spacing)), (RAISE, points(l.raise.unwrap_or(0.))), (STRETCH, l.fx.unwrap_or_default().stretch.to_string())];
        (Character { now: l.clone(), before: l, cell }, fields)
    }
    /// What has to change, or what is wrong.
    pub fn changes(&self, d: &Dialog) -> Result<Vec<super::super::letters::Change>, String> {
        // What was there does, also out of what can be typed.
        let same = |id: u8, was: String| d.text(id).trim() == was;
        let raise = self.before.raise.unwrap_or(0.);
        picker::read_size(d.text(SIZE)).or(same(SIZE, picker::size_text(self.before.size)).then_some(self.before.size)).ok_or("El tamaño va de 1 a 1638 puntos")?;
        number(d.text(SPACING).trim_end_matches("pt")).filter(|v| v.abs() <= 200. || same(SPACING, points(self.before.spacing))).ok_or("El espacio entre letras va de -200 a 200 puntos")?;
        number(d.text(RAISE).trim_end_matches("pt")).filter(|v| v.abs() <= 200. || same(RAISE, points(raise))).ok_or("La altura va de -200 a 200 puntos")?;
        let wide = self.before.fx.unwrap_or_default().stretch;
        stretch(d.text(STRETCH)).or(same(STRETCH, wide.to_string()).then_some(wide)).ok_or("La anchura de las letras va del 1 al 600 %")?;
        Ok(self.before.changes(&self.result(d)))
    }
    /// With what is in the fields; those that make no sense, as they were.
    fn result(&self, d: &Dialog) -> Letters {
        let mut l = self.now.clone();
        let changed = |id: u8, was: String| Some(d.text(id).trim()).filter(|s| *s != was);
        if let Some(f) = changed(FONT, self.before.font.clone()).filter(|f| !f.is_empty()) {
            l.font = f.to_string();
        }
        if let Some(t) = changed(SIZE, picker::size_text(self.before.size)).and_then(picker::read_size) {
            l.size = t;
        }
        let measure = |id: u8, was: f32| changed(id, points(was)).and_then(|s| number(s.trim_end_matches("pt"))).map(|v| (v as f32).clamp(-200., 200.));
        if let Some(v) = measure(SPACING, self.before.spacing) {
            l.spacing = v;
        }
        if let Some(v) = self.before.raise.and_then(|r| measure(RAISE, r)) {
            l.raise = Some(v);
        }
        if let (Some(now), Some(was)) = (&mut l.fx, self.before.fx) {
            now.stretch = changed(STRETCH, was.stretch.to_string()).and_then(stretch).unwrap_or(was.stretch);
        }
        l
    }
}

impl Content for Character {
    fn title(&self) -> String {
        "Carácter".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let l = &self.now;
        let tag = |s: &str| Control::Label(s.into());
        let list = |id: u8, width: f32, v: Vec<&str>, selected: usize| Control::Dropdown { id, width, options: v.iter().map(|s| s.to_string()).collect(), selected };
        let check = |id: u8, s: &str, on: bool| Control::Checkbox { id, text: s.into(), on };
        let mut position = vec![tag("Posición"), list(75, 130., POSITIONS.iter().map(|x| x.0).collect(), POSITIONS.iter().position(|x| x.1 == l.position).unwrap_or(0))];
        if l.raise.is_some() {
            position.extend([tag("Elevar (pt)"), Control::TextField { id: RAISE, width: 60. }]);
        }
        if self.cell {
            return vec![
                vec![tag("Fuente"), Control::Combo { id: FONT, width: 250., kind: picker::Kind::Font }, tag("Tamaño"), Control::Combo { id: SIZE, width: 76., kind: picker::Kind::Size }],
                vec![check(70, "Negrita", l.bold), check(71, "Cursiva", l.italic), check(80, "Subrayado", l.underline.is_some()), check(81, "Tachado", l.strike > 0)],
                vec![tag("Color"), Control::Color { id: 78, color: l.color }],
                position,
                vec![Control::Sample(Box::new(self.result(d)))],
            ];
        }
        let mut style = vec![check(70, "Negrita", l.bold), check(71, "Cursiva", l.italic)];
        if let Some(h) = l.hidden {
            style.push(check(77, "Oculto", h));
        }
        if let Some(x) = l.fx {
            style.extend([check(OUTLINE, "Contorno", x.outline), check(SHADOW, "Sombra", x.shadow)]);
        }
        let mut v = vec![
            vec![tag("Fuente"), Control::Combo { id: FONT, width: 250., kind: picker::Kind::Font }, tag("Tamaño"), Control::Combo { id: SIZE, width: 76., kind: picker::Kind::Size }],
            style,
            vec![tag("Color"), Control::Color { id: 78, color: l.color }, tag("Fondo"), Control::Color { id: 79, color: l.fill }],
            vec![tag("Subrayado"), list(UNDERLINE, 130., UNDERLINES.iter().map(|x| x.0).collect(), UNDERLINES.iter().position(|x| x.1 == l.underline).unwrap_or(0)), tag("Color"), Control::Color { id: 73, color: l.underline_color }],
            vec![tag("Tachado"), list(74, 110., STRIKES.to_vec(), l.strike.min(2) as usize), tag("Mayúsculas"), list(76, 180., CAPS.to_vec(), l.caps.min(2) as usize)],
            position,
            vec![tag("Espacio entre letras (pt)"), Control::TextField { id: SPACING, width: 60. }],
            vec![Control::Sample(Box::new(self.result(d)))],
        ];
        if l.fx.is_some() {
            v[6].extend([tag("Anchura (%)"), Control::TextField { id: STRETCH, width: 60. }]);
        }
        if let (Some(now), Some(was)) = (l.lang, self.before.lang) {
            let v2 = languages(was);
            let at = v2.iter().position(|x| x.0 == now).unwrap_or(0);
            v.insert(7, vec![tag("Idioma"), Control::Dropdown { id: LANGUAGE, width: 170., options: v2.into_iter().map(|x| x.1).collect(), selected: at }]);
        }
        if let Some(over) = l.overline {
            let kind = over.map(|x| x.0);
            let mut row = vec![tag("Suprarrayado"), list(OVERLINE, 130., UNDERLINES.iter().map(|x| x.0).collect(), UNDERLINES.iter().position(|x| x.1 == kind).unwrap_or(0))];
            if let Some((_, color)) = over {
                row.extend([tag("Color"), Control::Color { id: OVERLINE_COLOR, color }]);
            }
            if let Some(x) = l.fx {
                row.extend([tag("Relieve"), list(RELIEF, 120., RELIEFS.iter().map(|x| x.0).collect(), RELIEFS.iter().position(|r| r.1 == x.relief).unwrap_or(0))]);
            }
            v.insert(4, row);
        }
        v
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        let l = &mut self.now;
        match a {
            Act::Toggle(70) => l.bold = !l.bold,
            Act::Toggle(71) => l.italic = !l.italic,
            Act::Toggle(80) => l.underline = if l.underline.is_some() { None } else { Some(Underline::Simple) },
            Act::Toggle(81) => l.strike = (l.strike == 0) as u8,
            Act::Toggle(OUTLINE) => l.fx.iter_mut().for_each(|x| x.outline = !x.outline),
            Act::Toggle(SHADOW) => l.fx.iter_mut().for_each(|x| x.shadow = !x.shadow),
            Act::Choose(RELIEF, i) => l.fx.iter_mut().for_each(|x| x.relief = RELIEFS[i as usize % 3].1),
            Act::Toggle(77) => l.hidden = l.hidden.map(|h| !h),
            Act::Choose(UNDERLINE, i) => l.underline = UNDERLINES[i as usize % UNDERLINES.len()].1,
            Act::Choose(OVERLINE, i) => l.overline = Some(UNDERLINES[i as usize % UNDERLINES.len()].1.map(|k| (k, l.overline.flatten().and_then(|x| x.1)))),
            Act::Color(OVERLINE_COLOR, c) => l.overline = l.overline.map(|x| x.map(|x| (x.0, c))),
            Act::Choose(74, i) => l.strike = i.min(2) as u8,
            Act::Choose(75, i) => l.position = POSITIONS[i as usize % 3].1,
            Act::Choose(76, i) => l.caps = i.min(2) as u8,
            Act::Choose(LANGUAGE, i) => l.lang = self.before.lang.map(|was| languages(was).get(i as usize).map_or(was, |x| x.0)),
            Act::Color(73, c) => l.underline_color = c,
            Act::Color(78, c) => l.color = c,
            Act::Color(79, c) => l.fill = c,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let v = self.changes(d)?;
        app.change_letters(&v);
        Ok(())
    }
}
