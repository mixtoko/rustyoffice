//! Character: everything about the letters in one place.
use super::super::letters::Letters;
use super::docked::{named, ROOM};
use super::*;
use document::{BorderStyle, Side, Underline};
use ooxml::font_features::{self as ff, Group};

const UNDERLINES: [(&str, Option<Underline>); 8] = [
    ("Ninguno", None),
    ("Simple", Some(Underline::Simple)),
    ("Doble", Some(Underline::Double)),
    ("Grueso", Some(Underline::Thick)),
    ("Puntos", Some(Underline::Points)),
    ("Rayas", Some(Underline::Dashed)),
    ("Ondulado", Some(Underline::Wave)),
    ("Solo las palabras", Some(Underline::Words)),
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
/// The second page: what is asked of the font, transparency and turned letters.
const TAB: u8 = 89;
pub(in super::super) const LIGATURES: u8 = 90;
pub(in super::super) const FIGURES: u8 = 91;
const WIDTHS: u8 = 92;
const CONTEXTUAL: u8 = 93;
pub(in super::super) const OWN_CAPS: u8 = 94;
pub(in super::super) const SETS: u8 = 95;
const OTHERS: u8 = 96;
pub(in super::super) const SEEN_THROUGH: u8 = 97;
pub(in super::super) const TURN: u8 = 98;
const FIT: u8 = 99;
pub(in super::super) const BORDER: u8 = 105;
pub(in super::super) const BORDER_WIDTH: u8 = 106;
pub(in super::super) const BORDER_COLOR: u8 = 107;
const BORDERS: [(&str, Option<BorderStyle>); 5] = [("Ninguno", None), ("Simple", Some(BorderStyle::Simple)), ("Doble", Some(BorderStyle::Double)), ("Puntos", Some(BorderStyle::Points)), ("Rayas", Some(BorderStyle::Dashed))];
/// Points: those that Word offers.
const WIDTHS_OF_LINE: [f32; 9] = [0.25, 0.5, 0.75, 1., 1.5, 2.25, 3., 4.5, 6.];
/// The place of the nearest thickness.
fn nearest(v: f32) -> usize {
    let far = |k: &usize| ((WIDTHS_OF_LINE[*k] - v).abs() * 1000.) as u32;
    (0..WIDTHS_OF_LINE.len()).min_by_key(far).unwrap_or(1)
}
pub(in super::super) const EMPHASIS: u8 = 110;
/// In the order of `document::Emphasis::ALL`.
const MARKS: [&str; 5] = ["Ninguno", "Punto", "Coma", "Círculo", "Punto debajo"];
const PAGES: [&str; 2] = ["Letra", "Avanzado"];
const LIGATURE_KINDS: [(&str, &str); 5] = [("Las habituales", ""), ("Ninguna", "liga=0&clig=0"), ("También las opcionales", "dlig"), ("También las históricas", "hlig"), ("Todas", "dlig&hlig")];
const FIGURE_KINDS: [(&str, &str); 3] = [("Las de la fuente", ""), ("Alineadas", "lnum"), ("De estilo antiguo", "onum")];
const WIDTH_KINDS: [(&str, &str); 3] = [("El de la fuente", ""), ("Proporcional", "pnum"), ("Igual en todas", "tnum")];
const TURNS: [(&str, u16); 3] = [("No", 0), ("90° hacia arriba", 90), ("270° hacia abajo", 270)];
const RELIEFS: [(&str, i8); 3] = [("Ninguno", 0), ("Realzado", 1), ("Grabado", -1)];

pub(super) struct Character {
    pub now: Letters,
    pub before: Letters,
    /// Letters of a cell, which have fewer formats.
    pub cell: bool,
    /// The second page is the one on show.
    pub advanced: bool,
    /// What the font can be asked for.
    has: Vec<String>,
    /// The fields left blank: the letters chosen do not agree.
    blank: Vec<u8>,
}
/// What some letters do not have all alike.
#[derive(Default)]
pub(in super::super) struct Unlike {
    pub font: bool,
    pub size: bool,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: bool,
    pub spacing: bool,
}
/// The place in a list of what is said of a group; one more, for what is not in the list.
fn place(list: &[(&str, &str)], said: &str) -> usize {
    let same = |a: &str| {
        let (mut a, mut b): (Vec<_>, Vec<_>) = (ff::tags(a).collect(), ff::tags(said).collect());
        a.sort_unstable();
        b.sort_unstable();
        a == b
    };
    list.iter().position(|x| same(x.1)).unwrap_or(list.len())
}
/// `1, 3` for `ss01&ss03`, and the other way round.
fn sets_text(f: &str) -> String {
    ff::tags(&ff::of(f, Group::Sets)).filter(|t| t.1 > 0).map(|t| format!("{}", (t.0[2] - b'0') as u32 * 10 + (t.0[3] - b'0') as u32)).collect::<Vec<_>>().join(", ")
}
fn sets_of(s: &str) -> Option<String> {
    let mut v = vec![];
    for x in s.split([',', ' ', ';']).filter(|x| !x.is_empty()) {
        v.push(x.parse::<u8>().ok().filter(|n| (1..=20).contains(n))?);
    }
    v.sort_unstable();
    v.dedup();
    Some(v.iter().map(|n| format!("ss{n:02}")).collect::<Vec<_>>().join("&"))
}
/// What there is besides small capitals, which have their own box.
fn others_text(f: &str) -> String {
    ff::of(f, Group::Other).split('&').filter(|t| *t != "smcp").collect::<Vec<_>>().join("&")
}
/// As it is typed: with spaces or commas between them too.
fn others_of(s: &str) -> Option<String> {
    let v: Vec<&str> = s.split(['&', ',', ' ', ';']).filter(|x| !x.is_empty()).collect();
    v.iter().all(|t| ff::tags(t).count() == 1).then(|| v.join("&")).filter(|s| s.len() < ff::MAX / 2)
}
/// What is wrong with a percentage: its decimals, or that it is out of its limits.
fn wrong(s: &str, limits: &str) -> String {
    number(s.trim_end_matches('%')).map(whole).and_then(Result::err).unwrap_or_else(|| limits.into())
}
fn seen_through(s: &str) -> Option<u8> {
    number(s.trim_end_matches('%')).filter(|v| v.fract() == 0. && (0. ..=100.).contains(v)).map(|v| v as u8)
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
    number(s.trim_end_matches('%')).filter(|v| v.fract() == 0. && (1. ..=600.).contains(v)).map(|v| v as u16)
}
fn points(v: f32) -> String {
    crate::regional::decimal(format!("{}", (v * 100.).round() / 100.))
}

impl App {
    pub(super) fn open_letters(&mut self) {
        let Some(mut l) = self.letters_now() else { return self.notify("Pon el cursor en el texto del documento") };
        let x = if let Some(View::Slides(v)) = self.view() { v.unlike_letters() } else { Unlike::default() };
        // What is not touched changes in none of them.
        (l.bold, l.italic) = (l.bold && !x.bold, l.italic && !x.italic);
        l.underline = l.underline.filter(|_| !x.underline);
        l.strike = if x.strike { 0 } else { l.strike };
        l.color = l.color.filter(|_| !x.color);
        let (mut f, mut fields) = Character::of(l, matches!(self.view(), Some(View::Sheet(_))));
        f.look_at_font(self, None);
        f.blank = [(FONT, x.font), (SIZE, x.size), (SPACING, x.spacing)].into_iter().filter(|b| b.1).map(|b| b.0).collect();
        fields.iter_mut().filter(|c| f.blank.contains(&c.0)).for_each(|c| c.1.clear());
        self.open_dialog(Box::new(f), fields, FONT);
    }
}

impl Character {
    /// The dialog for some letters, with what its fields say.
    pub fn of(l: Letters, cell: bool) -> (Character, Vec<(u8, String)>) {
        let fields = vec![(FONT, l.font.clone()), (SIZE, picker::size_text(l.size)), (SPACING, points(l.spacing)), (RAISE, points(l.raise.unwrap_or(0.))), (STRETCH, l.fx.unwrap_or_default().stretch.to_string())];
        let mut fields = fields;
        if let Some(f) = &l.features {
            fields.extend([(SETS, sets_text(f)), (OTHERS, others_text(f))]);
        }
        if let Some(x) = l.fx.filter(|_| l.features.is_some() || l.few_fx) {
            fields.push((SEEN_THROUGH, (100 - x.opacity.min(100)).to_string()));
        }
        (Character { now: l.clone(), before: l, cell, advanced: false, has: vec![], blank: vec![] }, fields)
    }
    /// One page or the other.
    pub fn show(&mut self, app: &mut App, d: &mut Dialog, advanced: bool) {
        self.touch(app, d, Act::Choose(TAB, advanced as _));
    }
    /// What the font of these letters, or the one being typed, can be asked for.
    fn look_at_font(&mut self, app: &mut App, name: Option<&str>) {
        if self.now.features.is_none() {
            return;
        }
        let name = name.filter(|n| !n.trim().is_empty()).unwrap_or(&self.now.font);
        let face = app.fonts.find(ff::split(name).0, self.now.bold, self.now.italic);
        // Those that every text needs are not asked for.
        self.has = face.features().iter().filter_map(|t| String::from_utf8(t.to_vec()).ok()).filter(|t| ff::choosable(t)).collect();
    }
    /// What has to change, or what is wrong.
    pub fn changes(&self, d: &Dialog) -> Result<Vec<super::super::letters::Change>, String> {
        // What was there does, also out of what can be typed.
        let same = |id: u8, was: String| d.text(id).trim() == was || self.blank(d, id);
        let raise = self.before.raise.unwrap_or(0.);
        picker::read_size(d.text(SIZE)).or(same(SIZE, picker::size_text(self.before.size)).then_some(self.before.size)).ok_or("El tamaño va de 1 a 1638 puntos")?;
        let spacing = number(d.text(SPACING).trim_end_matches("pt")).filter(|v| v.abs() <= 200. || same(SPACING, points(self.before.spacing)));
        spacing.or(self.blank(d, SPACING).then_some(0.)).ok_or("El espacio entre letras va de -200 a 200 puntos")?;
        number(d.text(RAISE).trim_end_matches("pt")).filter(|v| v.abs() <= 200. || same(RAISE, points(raise))).ok_or("La altura va de -200 a 200 puntos")?;
        let wide = self.before.fx.unwrap_or_default().stretch;
        stretch(d.text(STRETCH)).or(same(STRETCH, wide.to_string()).then_some(wide)).ok_or_else(|| wrong(d.text(STRETCH), "La anchura de las letras va del 1 al 600 %"))?;
        if let Some(f) = &self.before.features {
            sets_of(d.text(SETS)).ok_or("Los conjuntos de estilo son números del 1 al 20")?;
            others_of(d.text(OTHERS)).or(same(OTHERS, others_text(f)).then(String::new)).ok_or("Las funciones de la fuente tienen cuatro letras, como «frac» o «zero=1»")?;
        }
        if self.sees_through() {
            seen_through(d.text(SEEN_THROUGH)).ok_or_else(|| wrong(d.text(SEEN_THROUGH), "La transparencia va del 0 al 100 %"))?;
        }
        Ok(self.before.changes(&self.result(d)))
    }
    /// Left blank as it was, because they do not agree.
    fn blank(&self, d: &Dialog, id: u8) -> bool {
        self.blank.contains(&id) && d.text(id).trim().is_empty()
    }
    /// Whether how much is seen through them can be chosen.
    fn sees_through(&self) -> bool {
        self.before.features.is_some() || self.before.few_fx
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
            if l.features.is_some() || l.few_fx {
                now.opacity = 100 - seen_through(d.text(SEEN_THROUGH)).unwrap_or(100 - was.opacity.min(100));
            }
            if let Some(f) = &mut l.features {
                if let Some(s) = sets_of(d.text(SETS)).filter(|_| sets_text(f) != d.text(SETS)) {
                    *f = ff::with(f, Group::Sets, &s);
                }
                if let Some(s) = others_of(d.text(OTHERS)).filter(|_| others_text(f) != d.text(OTHERS)) {
                    let own = if ff::value(f, "smcp").is_some_and(|v| v > 0) { "smcp&" } else { "" };
                    *f = ff::with(f, Group::Other, &format!("{own}{s}"));
                }
            }
        }
        l
    }
}

impl Content for Character {
    fn limits(&self, id: u8) -> Option<(f64, f64)> {
        Some(match id {
            RAISE | SPACING => (-200., 200.),
            STRETCH => (1., 600.),
            SEEN_THROUGH => (0., 100.),
            _ => return None,
        })
    }
    fn example(&self, id: u8) -> Option<String> {
        let s = match id {
            SETS => "1, 3",
            OTHERS => "frac, zero=1",
            _ => return None,
        };
        Some(trf!("Ej.: {}", s))
    }
    fn list_name(&self, id: u8) -> &'static str {
        match id {
            73 => "Color del subrayado",
            _ => "",
        }
    }
    fn title(&self) -> String {
        "Carácter".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn brief(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let l = &self.now;
        let check = |id: u8, s: &str, on: bool| Control::Column(ROOM / 2., vec![vec![Control::Checkbox { id, text: s.into(), on }]]);
        let position = POSITIONS.iter().position(|x| x.1 == l.position).unwrap_or(0);
        vec![
            named("Fuente", Control::Combo { id: FONT, width: 250., kind: picker::Kind::Font }),
            named("Tamaño", Control::Combo { id: SIZE, width: 76., kind: picker::Kind::Size }),
            vec![check(70, "Negrita", l.bold), check(71, "Cursiva", l.italic)],
            vec![check(80, "Subrayado", l.underline.is_some()), check(81, "Tachado", l.strike > 0)],
            named("Color", Control::Color { id: 78, color: l.color }),
            named("Resaltado", Control::Color { id: 79, color: l.fill }),
            named("Posición", Control::Dropdown { id: 75, width: 0., options: POSITIONS.iter().map(|x| x.0.to_string()).collect(), selected: position }),
            named("Espacio entre letras (pt)", Control::TextField { id: SPACING, width: 60. }),
        ]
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
        let tabs = vec![Control::Tabs { id: TAB, options: PAGES.to_vec(), selected: self.advanced as usize }];
        if let (true, Some(f), Some(fx)) = (self.advanced, &l.features, l.fx) {
            let kinds = |id: u8, width: f32, v: &[(&'static str, &str)], g: Group| {
                let i = place(v, &ff::of(f, g));
                let mut names: Vec<&str> = v.iter().map(|x| x.0).collect();
                if i == v.len() {
                    names.push("Otras");
                }
                list(id, width, names, i)
            };
            let on = |t: &str, usual: bool| ff::value(f, t).map_or(usual, |v| v > 0);
            let known = if self.has.is_empty() { crate::lang::tr("Esta fuente no tiene funciones que elegir.").to_string() } else { trf!("Esta fuente tiene: {}", self.has.join(", ")) };
            let mut turn = vec![tag("Transparencia (%)"), Control::TextField { id: SEEN_THROUGH, width: 60. }, tag("Girar"), list(TURN, 170., TURNS.iter().map(|x| x.0).collect(), TURNS.iter().position(|x| x.1 == fx.turn).unwrap_or(0))];
            if fx.turn != 0 {
                turn.push(check(FIT, "Ajustar a la línea", fx.fit));
            }
            let mut border = vec![tag("Borde"), list(BORDER, 110., BORDERS.iter().map(|x| x.0).collect(), BORDERS.iter().position(|x| x.1 == fx.border.map(|l| l.style)).unwrap_or(0))];
            if let Some(l) = fx.border {
                let widths: Vec<String> = WIDTHS_OF_LINE.iter().map(|v| format!("{} pt", points(*v))).collect();
                border.extend([Control::Dropdown { id: BORDER_WIDTH, width: 90., options: widths, selected: nearest(l.thickness) }, tag("Color"), Control::Color { id: BORDER_COLOR, color: Some(l.color) }]);
            }
            return vec![
                tabs,
                vec![Control::Heading("Funciones de la fuente")],
                vec![tag("Ligaduras"), kinds(LIGATURES, 220., &LIGATURE_KINDS, Group::Ligatures)],
                vec![tag("Cifras"), kinds(FIGURES, 160., &FIGURE_KINDS, Group::Figures), tag("Ancho"), kinds(WIDTHS, 150., &WIDTH_KINDS, Group::Widths)],
                vec![check(OWN_CAPS, "Versalitas de la propia fuente", on("smcp", false)), check(CONTEXTUAL, "Formas según el contexto", on("calt", true))],
                vec![tag("Conjuntos de estilo"), Control::TextField { id: SETS, width: 90. }, tag("Otras"), Control::TextField { id: OTHERS, width: 170. }],
                vec![Control::Text(known)],
                vec![Control::Heading("Efectos")],
                turn,
                border,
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
            vec![tag("Color"), Control::Color { id: 78, color: l.color }, tag("Resaltado"), Control::Color { id: 79, color: l.fill }],
            vec![tag("Subrayado"), list(UNDERLINE, 130., UNDERLINES.iter().map(|x| x.0).collect(), UNDERLINES.iter().position(|x| x.1 == l.underline).unwrap_or(0)), tag("Color"), Control::Color { id: 73, color: l.underline_color }],
            vec![tag("Tachado"), list(74, 110., STRIKES.to_vec(), l.strike.min(2) as usize), tag("Mayúsculas"), list(76, 180., CAPS.to_vec(), l.caps.min(2) as usize)],
            position,
            vec![tag("Espacio entre letras (pt)"), Control::TextField { id: SPACING, width: 60. }],
            vec![Control::Sample(Box::new(self.result(d)))],
        ];
        if l.few_fx {
            v[6].extend([tag("Transparencia (%)"), Control::TextField { id: SEEN_THROUGH, width: 60. }]);
        } else if l.fx.is_some() {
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
            if let Some(x) = l.fx.filter(|_| !l.few_fx) {
                row.extend([tag("Relieve"), list(RELIEF, 120., RELIEFS.iter().map(|x| x.0).collect(), RELIEFS.iter().position(|r| r.1 == x.relief).unwrap_or(0))]);
            }
            v.insert(4, row);
            if let Some(x) = l.fx.filter(|_| !l.few_fx) {
                let at = document::Emphasis::ALL.iter().position(|e| e.1 == x.emphasis).unwrap_or(0);
                v.insert(5, vec![tag("Signos de énfasis"), list(EMPHASIS, 150., MARKS.to_vec(), at)]);
            }
        }
        if l.features.is_some() {
            v.insert(0, tabs);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        if let Act::Choose(TAB, i) = a {
            self.advanced = i > 0;
            return self.look_at_font(app, Some(d.text(FONT)));
        }
        // What is in the fields of this group goes with it.
        if matches!(a, Act::Toggle(OWN_CAPS)) {
            self.now = self.result(d);
        }
        let l = &mut self.now;
        let ask = |l: &mut Letters, g: Group, s: &str| l.features.iter_mut().for_each(|f| *f = ff::with(f, g, s));
        match a {
            Act::Choose(LIGATURES, i) => LIGATURE_KINDS.get(i as usize).into_iter().for_each(|x| ask(l, Group::Ligatures, x.1)),
            Act::Choose(FIGURES, i) => FIGURE_KINDS.get(i as usize).into_iter().for_each(|x| ask(l, Group::Figures, x.1)),
            Act::Choose(WIDTHS, i) => WIDTH_KINDS.get(i as usize).into_iter().for_each(|x| ask(l, Group::Widths, x.1)),
            Act::Toggle(CONTEXTUAL) => {
                let off = l.features.as_deref().and_then(|f| ff::value(f, "calt")) == Some(0);
                ask(l, Group::Contextual, if off { "" } else { "calt=0" });
            }
            Act::Toggle(OWN_CAPS) => {
                let f = l.features.clone().unwrap_or_default();
                let on = ff::value(&f, "smcp").is_some_and(|v| v > 0);
                ask(l, Group::Other, &format!("{}{}", if on { "" } else { "smcp&" }, others_text(&f)));
            }
            Act::Choose(TURN, i) => l.fx.iter_mut().for_each(|x| x.turn = TURNS[i as usize % 3].1),
            Act::Choose(BORDER, i) => l.fx.iter_mut().for_each(|x| {
                let now = x.border.unwrap_or(Side { thickness: 0.5, color: 0, style: BorderStyle::Simple, space: 0. });
                x.border = BORDERS[i as usize % BORDERS.len()].1.map(|style| Side { style, ..now });
            }),
            Act::Choose(BORDER_WIDTH, i) => l.fx.iter_mut().flat_map(|x| &mut x.border).for_each(|b| b.thickness = WIDTHS_OF_LINE[i as usize % WIDTHS_OF_LINE.len()]),
            Act::Color(BORDER_COLOR, c) => l.fx.iter_mut().flat_map(|x| &mut x.border).for_each(|b| b.color = c.unwrap_or(0)),
            Act::Toggle(FIT) => l.fx.iter_mut().for_each(|x| x.fit = !x.fit),
            Act::Toggle(70) => l.bold = !l.bold,
            Act::Toggle(71) => l.italic = !l.italic,
            Act::Toggle(80) => l.underline = if l.underline.is_some() { None } else { Some(Underline::Simple) },
            Act::Toggle(81) => l.strike = (l.strike == 0) as u8,
            Act::Toggle(OUTLINE) => l.fx.iter_mut().for_each(|x| x.outline = !x.outline),
            Act::Toggle(SHADOW) => l.fx.iter_mut().for_each(|x| x.shadow = !x.shadow),
            Act::Choose(RELIEF, i) => l.fx.iter_mut().for_each(|x| x.relief = RELIEFS[i as usize % 3].1),
            Act::Choose(EMPHASIS, i) => l.fx.iter_mut().for_each(|x| x.emphasis = document::Emphasis::ALL[i as usize % 5].1),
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
