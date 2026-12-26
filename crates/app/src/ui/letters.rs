//! Format of the letters beyond bold and colour: superscript and subscript, small capitals,
//! the case of what is written, and what the Character dialog shows and changes.
//!
//! This is the same for every application. One takes part by saying how its letters are in
//! [`App::letters_now`] and applying a [`Change`] in [`App::change_letters`], and gives its
//! brush in `brush.rs`.
use super::*;
use document::edit::{CharFormat, LetterCase};
use document::Underline;
use ooxml::font_features::{self as ff, Group};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    /// The menu with all of these.
    Menu,
    Dialog,
    /// Superscript (1) or subscript (-1); again, back to normal.
    Position(i8),
    SmallCaps,
    Caps,
    DoubleUnderline,
    /// Upper, lower, sentence, title and toggle; `None`, the next one in the round.
    Case(Option<LetterCase>),
    /// Copies the format, to paint with it.
    Brush,
    /// Keeps the format, and gives the one kept to what is selected.
    CopyLook,
    PasteLook,
}

/// How some letters are.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Letters {
    pub font: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: Option<Underline>,
    /// `None`, that of the text.
    pub underline_color: Option<u32>,
    /// The line above and its colour, as the underline; `None` where there is none to choose.
    pub overline: Option<Option<(Underline, Option<u32>)>>,
    /// 0 none, 1 single, 2 double.
    pub strike: u8,
    pub color: Option<u32>,
    pub fill: Option<u32>,
    pub position: i8,
    /// 0 as written, 1 capitals, 2 small capitals.
    pub caps: u8,
    /// Points added after each letter.
    pub spacing: f32,
    /// Points above the baseline and hidden text; `None` where they do not exist.
    pub raise: Option<f32>,
    pub hidden: Option<bool>,
    /// Width, outline, shadow and relief; `None` where there are none.
    pub fx: Option<document::LetterFx>,
    /// Of those, only the outline, the shadow and what is seen through them.
    pub few_fx: bool,
    /// What the font is asked for, as `ooxml::font_features`; `None` where nothing can be.
    pub features: Option<String>,
    /// Language, by its Windows number; `None` where it is not chosen by letters.
    pub lang: Option<u16>,
}

/// What to change in some letters; the rest stays, also where the selection is mixed.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Change {
    Font(String),
    Size(f32),
    Bold(bool),
    Italic(bool),
    Underline(Option<Underline>, Option<u32>),
    Overline(Option<(Underline, Option<u32>)>),
    Strike(u8),
    Color(Option<u32>),
    Fill(Option<u32>),
    Position(i8),
    Caps(u8),
    Spacing(f32),
    Raise(f32),
    Hidden(bool),
    Language(u16),
    Stretch(u16),
    Outline(bool),
    Shadow(bool),
    Relief(i8),
    Border(Option<document::Side>),
    Emphasis(document::Emphasis),
    Features(Group, String),
    /// How little is seen through them, and their colour.
    Opacity(u8, Option<u32>),
    Turn(u16, bool),
}

impl Letters {
    /// What takes these letters to those.
    pub fn changes(&self, to: &Letters) -> Vec<Change> {
        let mut v = vec![];
        let mut add = |on: bool, c: Change| {
            if on {
                v.push(c)
            }
        };
        add(self.font != to.font, Change::Font(to.font.clone()));
        add(self.size != to.size, Change::Size(to.size));
        add(self.bold != to.bold, Change::Bold(to.bold));
        add(self.italic != to.italic, Change::Italic(to.italic));
        add((self.underline, self.underline_color) != (to.underline, to.underline_color), Change::Underline(to.underline, to.underline_color));
        add(self.overline != to.overline, Change::Overline(to.overline.flatten()));
        add(self.strike != to.strike, Change::Strike(to.strike));
        add(self.color != to.color, Change::Color(to.color));
        add(self.fill != to.fill, Change::Fill(to.fill));
        add(self.position != to.position, Change::Position(to.position));
        add(self.caps != to.caps, Change::Caps(to.caps));
        add(self.spacing != to.spacing, Change::Spacing(to.spacing));
        add(self.raise != to.raise, Change::Raise(to.raise.unwrap_or(0.)));
        add(self.hidden != to.hidden, Change::Hidden(to.hidden.unwrap_or(false)));
        add(self.lang != to.lang, Change::Language(to.lang.unwrap_or(0)));
        if let (Some(a), Some(b)) = (self.fx, to.fx) {
            add(a.stretch != b.stretch, Change::Stretch(b.stretch));
            add(a.outline != b.outline, Change::Outline(b.outline));
            add(a.shadow != b.shadow, Change::Shadow(b.shadow));
            add(a.relief != b.relief, Change::Relief(b.relief));
            add(a.border != b.border, Change::Border(b.border));
            add(a.emphasis != b.emphasis, Change::Emphasis(b.emphasis));
            add(a.opacity != b.opacity, Change::Opacity(b.opacity, to.color));
            add((a.turn, a.fit) != (b.turn, b.fit), Change::Turn(b.turn, b.fit));
        }
        if let (Some(a), Some(b)) = (&self.features, &to.features) {
            for g in ff::GROUPS {
                let (was, now) = (ff::of(a, g), ff::of(b, g));
                if was != now {
                    // As always, also where the style says otherwise.
                    v.push(Change::Features(g, if now.is_empty() { ff::usual(g, &was) } else { now }));
                }
            }
        }
        v
    }
}

/// What is written for a language: `zxx` is none, and nothing, that of the document.
pub(super) fn language_tag(l: u16) -> String {
    if l == document::lang::NO_PROOFING { "zxx".into() } else { document::lang::name(l).map_or_else(String::new, |n| n.to_string()) }
}
pub(super) fn of_document(c: &document::PropC) -> Letters {
    Letters {
        font: c.font.to_string(),
        size: c.size,
        bold: c.bold,
        italic: c.italic,
        underline: c.underline,
        underline_color: c.underline_color,
        overline: Some(c.overline),
        strike: if c.double_strike { 2 } else { c.strike as u8 },
        color: c.color,
        fill: c.background,
        position: c.position.signum(),
        caps: if c.caps { 1 } else if c.small_caps { 2 } else { 0 },
        spacing: c.char_spacing,
        raise: Some(c.raise),
        hidden: Some(c.hidden),
        fx: Some(c.fx),
        few_fx: false,
        features: Some(c.features.as_deref().map(ff::plain).unwrap_or_default()),
        lang: Some(c.lang),
    }
}
pub(super) fn for_document(c: &Change) -> CharFormat {
    match c.clone() {
        Change::Font(f) => CharFormat::Font(f),
        Change::Size(t) => CharFormat::Size(t),
        Change::Bold(b) => CharFormat::Bold(b),
        Change::Italic(b) => CharFormat::Italic(b),
        Change::Underline(u, c) => CharFormat::UnderlineKind(u, c),
        Change::Overline(l) => CharFormat::Overline(l),
        Change::Strike(2) => CharFormat::DoubleStrike(true),
        Change::Strike(n) => CharFormat::Strike(n == 1),
        Change::Color(c) => CharFormat::Color(c),
        Change::Fill(c) => CharFormat::Background(c),
        Change::Position(p) => CharFormat::Position(p),
        Change::Caps(2) => CharFormat::SmallCaps(true),
        Change::Caps(n) => CharFormat::Caps(n == 1),
        Change::Spacing(p) => CharFormat::Spacing(p),
        Change::Raise(p) => CharFormat::Raise(p),
        Change::Hidden(b) => CharFormat::Hidden(b),
        Change::Stretch(p) => CharFormat::Stretch(p),
        Change::Outline(b) => CharFormat::Outline(b),
        Change::Shadow(b) => CharFormat::Shadow(b),
        Change::Relief(n) => CharFormat::Relief(n),
        Change::Border(l) => CharFormat::Border(l),
        Change::Emphasis(k) => CharFormat::Emphasis(k),
        Change::Features(g, f) => CharFormat::Features(g, f),
        Change::Opacity(v, c) => CharFormat::Opacity(v, c),
        Change::Turn(d, fit) => CharFormat::Turn(d, fit),
        Change::Language(l) => CharFormat::Language(language_tag(l)),
    }
}

/// Names of the ways of changing the case, in the order of the menu.
pub(super) const CASES: [(&str, LetterCase); 5] = [
    ("Tipo oración", LetterCase::Sentence),
    ("minúsculas", LetterCase::Lower),
    ("MAYÚSCULAS", LetterCase::Upper),
    ("Poner En Mayúsculas Cada Palabra", LetterCase::Title),
    ("iNVERTIR mAYÚSCULAS y minúsculas", LetterCase::Toggle),
];

impl App {
    /// The letters at the cursor or at the start of the selection, in the applications that
    /// have the Character dialog.
    pub(super) fn letters_now(&self) -> Option<Letters> {
        match self.view()? {
            View::Word(v) if v.slides.is_none() => v.letters().map(|c| of_document(&c)),
            View::Slides(v) => v.letters(),
            View::Sheet(_) => self.cell_letters(),
            _ => None,
        }
    }
    pub(super) fn change_letters(&mut self, v: &[Change]) {
        if v.is_empty() {
            return;
        }
        if let Some(View::Word(_)) = self.view() {
            let odt = self.tabs.get(self.current).and_then(|p| p.path.extension()).is_some_and(|e| ["odt", "ott"].iter().any(|x| e.eq_ignore_ascii_case(x)));
            let unseen = !odt && v.iter().any(|c| matches!(c, Change::Overline(Some(_))));
            let v: Vec<CharFormat> = v.iter().map(for_document).collect();
            self.in_word(|w, f| w.format_values(f, &v));
            if unseen {
                self.notify("Word no tiene suprarrayado y no lo enseñará. En ODT se ve también en LibreOffice.");
            }
        } else if self.is_presentation() {
            self.change_slide_letters(v);
        } else {
            self.change_cell_letters(v);
        }
    }
    /// Changes the case of what is selected, or of the word at the cursor.
    fn change_case(&mut self, case: Option<LetterCase>) {
        if let Some(View::Word(_)) = self.view() {
            self.edit_word(|e, s| e.letter_case(s, case));
        } else if self.is_presentation() {
            self.slide_case(case);
        }
    }
    /// The button with the rest of the letters' format is in the format bar.
    pub(super) fn has_letters_menu(&self) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.slides.is_none()) || self.is_presentation()
    }
    pub(super) fn letters_op(&mut self, a: Op) {
        if matches!(self.view(), Some(View::Word(_))) {
            if let Err(e) = self.prepare_word() {
                return self.notify(e);
            }
        }
        match a {
            Op::Brush => return self.take_brush(),
            Op::CopyLook => return self.keep_look(),
            Op::PasteLook => return self.give_look(),
            Op::Case(c) => return self.change_case(c),
            _ if self.sheet_letters_op(a) => return,
            Op::Menu => return self.letters_menu(),
            _ => {}
        }
        self.into_chosen_text();
        let Some(now) = self.letters_now() else { return };
        match a {
            Op::Position(p) => self.change_letters(&[Change::Position(if now.position == p { 0 } else { p })]),
            Op::SmallCaps => self.change_letters(&[Change::Caps(if now.caps == 2 { 0 } else { 2 })]),
            Op::Caps => self.change_letters(&[Change::Caps(if now.caps == 1 { 0 } else { 1 })]),
            Op::DoubleUnderline => {
                let u = (now.underline != Some(Underline::Double)).then_some(Underline::Double);
                self.change_letters(&[Change::Underline(u, now.underline_color)])
            }
            _ => self.dialog_action(dialog::Act::Open(dialog::Open::Letters)),
        }
    }
    fn letters_menu(&mut self) {
        let Some(now) = self.letters_now() else { return };
        let Some(c) = self.areas.iter().find(|z| z.1 == Action::Letters(Op::Menu)).map(|z| z.0) else { return };
        let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
        let o = |a: Op| Action::Letters(a);
        let mut v = vec![
            op(mark(now.position > 0, "Superíndice"), "", o(Op::Position(1))),
            op(mark(now.position < 0, "Subíndice"), "", o(Op::Position(-1))),
            op(mark(now.strike > 0, "Tachado"), "", Action::Strike),
            op(mark(now.underline == Some(Underline::Double), "Subrayado doble"), "", o(Op::DoubleUnderline)),
            op(mark(now.caps == 2, "Versalitas"), "", o(Op::SmallCaps)),
            op(mark(now.caps == 1, "Todo en mayúsculas"), "", o(Op::Caps)),
            rule(),
        ];
        v.extend(CASES.iter().map(|k| op(mark(false, k.0), "", o(Op::Case(Some(k.1))))));
        v.extend([op(mark(false, "Pasar a la siguiente"), "", o(Op::Case(None))), rule(), op(mark(false, "Borrar el formato"), "", Action::ClearFormat), op(mark(false, "Carácter…"), "", o(Op::Dialog))]);
        self.open_menu(c[0], c[1] + c[3] + 1., v);
    }
    /// Some letters as they will be, on white.
    pub(super) fn paint_letters(&mut self, o: &mut Vec<Command>, c: Rect, l: &Letters, t: &Theme) {
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        o.push(Command::Clip { x: c[0] + 2., y: c[1] + 2., w: c[2] - 4., h: c[3] - 4. });
        let full = (l.size * 96. / 72.).clamp(8., c[3] * 0.62);
        // Between letters that do not change, so the height shows.
        let around = self.fonts.find(&l.font, false, false);
        let face = self.fonts.find(&l.font, l.bold, l.italic);
        let small = if l.position != 0 { 0.65 } else { 1. };
        let rise = full * match l.position {
            1 => 0.34,
            -1 => -0.14,
            _ => l.raise.unwrap_or(0.) / l.size.max(1.),
        };
        let word = crate::lang::tr("Muestra").to_string();
        let mut parts: Vec<(String, f32)> = vec![];
        match l.caps {
            1 => parts.push((word.to_uppercase(), 1.)),
            2 => {
                let first: String = word.chars().take(1).collect();
                parts.push((word[first.len()..].to_uppercase(), 0.8));
                parts.insert(0, (first, 1.));
            }
            _ => parts.push((word, 1.)),
        }
        if l.features.as_deref().is_some_and(|f| !f.is_empty()) {
            parts.extend([(" 0123 ".into(), 1.), ("fi".into(), 1.)]);
        }
        let gap = l.spacing / l.size.max(1.) * full;
        let base = c[1] + c[3] / 2. + around.x_height * full * 0.6;
        let color = l.color.unwrap_or(0);
        let color = if l.hidden == Some(true) { 0xBBBBBB } else { color };
        // Everything is placed first, to centre it.
        let look = l.fx.map(layout::look_of).unwrap_or_default();
        let mut w = 0.;
        let mut v = vec![];
        for (s, k) in &parts {
            // With ligatures and the like, the letters count together.
            let asked: Option<Arc<str>> = l.features.as_deref().filter(|f| !f.is_empty()).map(Into::into);
            let pieces: Vec<String> = if asked.is_some() { vec![s.clone()] } else { s.chars().map(String::from).collect() };
            for piece in pieces {
                let shape = match &asked {
                    Some(f) => self.fonts.shape_with(&face, &piece, true, false, f),
                    None => self.fonts.shape_text(&face, &piece),
                };
                let shape = if look == Default::default() { shape } else { Arc::new(shape.dressed(look, 0.)) };
                let size = full * small * k;
                let a = shape.width * size + gap;
                v.push((w, size, shape));
                w += a;
            }
        }
        let side = self.fonts.shape_text(&around, "Aa");
        let sw = side.width * full + full * 0.25;
        let x0 = c[0] + ((c[2] - w - 2. * sw) / 2.).max(8.);
        let x = x0 + sw;
        if let Some(k) = l.fill {
            o.push(Command::Rect { x, y: base - full, w, h: full * 1.25, color: k });
        }
        for a in [x0, x + w + full * 0.25] {
            o.push(Command::Text { x: a, y: base, size: full, color: 0xA0A0A0, shape: side.clone(), rotation: 0. });
        }
        let ends = (base - rise - face.ascent * full * small, base - rise + face.descent * full * small);
        let words = v.iter().flat_map(|(dx, size, f)| layout::words(&f.text).map(move |(a, t)| (x + dx + f.x_of(a) * size, x + dx + f.x_of(a + t.len()) * size)));
        let words: Vec<(f32, f32)> = words.collect();
        let emphasis = l.fx.map(|f| f.emphasis).unwrap_or_default();
        for (dx, size, shape) in v {
            if emphasis != Default::default() {
                layout::marks(o, &shape, &face, x + dx, base - rise, size, emphasis, color, 1.);
            }
            o.push(Command::Text { x: x + dx, y: base - rise, size, color, shape, rotation: 0. });
        }
        if let Some(b) = l.fx.and_then(|x| x.border) {
            let away = b.space * full / l.size.max(1.);
            layout::around(o, b, [x - away, ends.0 - away, x + w + away, ends.1 + away], 96. / 72.);
        }
        let g = (full / 16.).max(1.);
        let whole = (x, x + w);
        let mut part = |(x0, x1): (f32, f32), y: f32, thickness: f32, color: u32, dash: render::Dash| o.push(Command::Line { x0, y0: y, x1, y1: y, thickness, color, dash });
        // Each one, away from the letters.
        let over = l.overline.flatten();
        for (kind, c, y, away) in [(l.underline, l.underline_color, base + full * 0.12, g), (over.map(|x| x.0), over.and_then(|x| x.1), base - rise - full * small * 0.9, -g)] {
            let k = c.unwrap_or(color);
            match kind {
                None => {}
                Some(Underline::Words) => words.iter().for_each(|w| part(*w, y, g, k, render::Dash::Solid)),
                Some(Underline::Double) => {
                    part(whole, y, g, k, render::Dash::Solid);
                    part(whole, y + 2. * away, g, k, render::Dash::Solid);
                }
                Some(Underline::Thick) => part(whole, y + away / 2., g * 2., k, render::Dash::Solid),
                Some(Underline::Points) => part(whole, y, g, k, render::Dash::Points),
                Some(Underline::Dashed) => part(whole, y, g, k, render::Dash::Dashed),
                Some(_) => part(whole, y, g, k, render::Dash::Solid),
            }
        }
        let y = base - rise - full * small * 0.26;
        match l.strike {
            0 => {}
            1 => part(whole, y, g, color, render::Dash::Solid),
            _ => {
                part(whole, y - g, g, color, render::Dash::Solid);
                part(whole, y + g, g, color, render::Dash::Solid);
            }
        }
        o.push(Command::EndClip);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn writer(text: &str) -> Bench {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        b.app.edit_word(|e, s| e.write(s, text, &[]));
        b.paint();
        b
    }
    fn chunks(b: &Bench) -> Vec<(String, document::PropC)> {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let e = v.editor().unwrap();
        let p = e.paragraph(e.start().p).unwrap();
        p.chunks.iter().filter_map(|c| if let document::RunContent::Text(t) = &c.content { Some((t.to_string(), c.prop.as_ref().clone())) } else { None }).collect()
    }

    #[test]
    fn overline_from_the_dialog() {
        use dialog::Act;
        let mut b = writer("agua");
        b.key(Key::Char('a'), true);
        b.app.make(Action::Letters(Op::Dialog));
        b.app.make(Action::Dialog(Act::Choose(dialog::LETTERS_OVERLINE, 2)));
        b.paint();
        b.app.make(Action::Dialog(Act::Accept));
        b.paint();
        assert_eq!(chunks(&b)[0].1.overline, Some((Underline::Double, None)));
        // A DOCX: Word will not show it.
        assert!(b.app.tabs[0].note.as_ref().unwrap().contains("Word"));
        b.app.make(Action::Undo);
        assert_eq!(chunks(&b)[0].1.overline, None);
    }
    #[test]
    fn outline_shadow_relief_and_width_from_the_dialog() {
        use dialog::Act;
        let mut b = writer("agua");
        b.key(Key::Char('a'), true);
        for (width, fine) in [("0", false), ("601", false), ("150 %", true)] {
            b.app.make(Action::Letters(Op::Dialog));
            b.app.make(Action::Dialog(Act::Toggle(dialog::LETTERS_OUTLINE)));
            b.app.make(Action::Dialog(Act::Toggle(dialog::LETTERS_SHADOW)));
            b.app.make(Action::Dialog(Act::Choose(dialog::LETTERS_RELIEF, 2)));
            b.app.make(Action::Dialog(Act::Choose(dialog::LETTERS_EMPHASIS, 3)));
            b.app.dialog.as_mut().unwrap().set(dialog::LETTERS_STRETCH, width);
            b.paint();
            b.app.make(Action::Dialog(Act::Accept));
            assert_eq!(b.app.dialog.is_none(), fine);
            b.app.dialog = None;
        }
        b.paint();
        assert_eq!(chunks(&b)[0].1.fx, document::LetterFx { stretch: 150, outline: true, shadow: true, relief: -1, emphasis: document::Emphasis::Circle, ..Default::default() });
        b.app.make(Action::Undo);
        assert_eq!(chunks(&b)[0].1.fx, Default::default());
    }
    #[test]
    fn a_border_and_the_words_only_from_the_dialog() {
        use dialog::Act;
        use document::{BorderStyle, Side};
        let mut b = writer("agua fresca");
        b.key(Key::Char('a'), true);
        b.app.make(Action::Letters(Op::Dialog));
        for (id, i) in [(dialog::LETTERS_UNDERLINE, 7), (89, 1), (dialog::LETTERS_BORDER, 2), (dialog::LETTERS_BORDER_WIDTH, 5)] {
            b.app.make(Action::Dialog(Act::Choose(id, i as u16)));
        }
        b.app.make(Action::Dialog(Act::Color(dialog::LETTERS_BORDER_COLOR, Some(0xC00000))));
        b.paint();
        b.app.make(Action::Dialog(Act::Accept));
        b.paint();
        let p = &chunks(&b)[0].1;
        assert_eq!((p.underline, p.fx.border), (Some(Underline::Words), Some(Side { thickness: 2.25, color: 0xC00000, style: BorderStyle::Double, space: 0. })));
        // Opened again and accepted, nothing changes.
        b.app.make(Action::Letters(Op::Dialog));
        b.app.make(Action::Dialog(Act::Accept));
        b.app.make(Action::Undo);
        assert_eq!(chunks(&b)[0].1.fx, Default::default());
    }
    /// An empty field says what can be typed in it, and stops when something is.
    #[test]
    fn the_stylistic_sets_have_an_example() {
        let mut b = writer("agua 12");
        b.key(Key::Char('a'), true);
        b.app.make(Action::Letters(Op::Dialog));
        b.app.make(Action::Dialog(dialog::Act::Choose(89, 1)));
        let mut inked = |s: &str| {
            b.app.dialog.as_mut().unwrap().set(dialog::LETTERS_SETS, s);
            b.paint();
            let [x, y, w, h] = b.app.dialog.as_ref().unwrap().place_of(dialog::LETTERS_SETS).unwrap();
            let at = |x: f32, y: f32| b.pixel(x as usize, y as usize);
            let paper = at(x + w - 5., y + 5.);
            (4..w as usize - 4).any(|i| (4..h as usize - 4).any(|k| at(x + i as f32, y + k as f32) != paper))
        };
        assert!(inked("") && !inked(" "));
    }
    #[test]
    fn what_the_font_is_asked_for_transparency_and_turn_from_the_dialog() {
        use dialog::Act;
        let mut b = writer("agua 12");
        b.key(Key::Char('a'), true);
        for (sets, clear, fine) in [("21", "0", false), ("1", "101", false), ("1, 3", "40 %", true)] {
            b.app.make(Action::Letters(Op::Dialog));
            b.app.make(Action::Dialog(Act::Choose(89, 1)));
            b.paint();
            b.app.make(Action::Dialog(Act::Choose(dialog::LETTERS_LIGATURES, 1)));
            b.app.make(Action::Dialog(Act::Choose(dialog::LETTERS_FIGURES, 2)));
            b.app.make(Action::Dialog(Act::Toggle(dialog::LETTERS_OWN_CAPS)));
            b.app.make(Action::Dialog(Act::Choose(dialog::LETTERS_TURN, 1)));
            b.app.dialog.as_mut().unwrap().set(dialog::LETTERS_SETS, sets);
            b.app.dialog.as_mut().unwrap().set(dialog::LETTERS_SEEN_THROUGH, clear);
            b.paint();
            b.app.make(Action::Dialog(Act::Accept));
            assert_eq!(b.app.dialog.is_none(), fine, "{sets} {clear}");
            b.app.dialog = None;
        }
        b.paint();
        let c = chunks(&b)[0].1.clone();
        assert_eq!((c.features.as_deref(), c.fx.opacity, c.fx.turn), (Some("liga=0&clig=0&onum&ss01&ss03&smcp"), 60, 90));
        // Opened again, nothing changes; and each thing goes back to as always.
        b.app.make(Action::Letters(Op::Dialog));
        b.app.make(Action::Dialog(Act::Choose(89, 1)));
        b.app.make(Action::Dialog(Act::Accept));
        assert_eq!(chunks(&b)[0].1, c);
        b.app.make(Action::Letters(Op::Dialog));
        b.app.make(Action::Dialog(Act::Choose(89, 1)));
        for id in [dialog::LETTERS_LIGATURES, dialog::LETTERS_FIGURES, dialog::LETTERS_TURN] {
            b.app.make(Action::Dialog(Act::Choose(id, 0)));
        }
        b.app.make(Action::Dialog(Act::Toggle(dialog::LETTERS_OWN_CAPS)));
        b.app.dialog.as_mut().unwrap().set(dialog::LETTERS_SETS, "");
        b.app.dialog.as_mut().unwrap().set(dialog::LETTERS_SEEN_THROUGH, "0");
        b.app.make(Action::Dialog(Act::Accept));
        let c = chunks(&b)[0].1.clone();
        assert_eq!((c.features, c.fx), (None, Default::default()));
        b.app.make(Action::Undo);
        b.app.make(Action::Undo);
        assert_eq!((chunks(&b)[0].1.features.as_deref(), chunks(&b)[0].1.fx.opacity), (None, 100));
        b.app.make(Action::Redo);
        assert_eq!(chunks(&b)[0].1.fx.opacity, 60);
    }
    #[test]
    fn positions_and_capitals() {
        let mut b = writer("agua");
        b.key(Key::Char('a'), true);
        b.app.make(Action::Letters(Op::Position(1)));
        b.app.make(Action::Letters(Op::SmallCaps));
        let c = chunks(&b)[0].1.clone();
        assert!(c.position == 1 && c.small_caps);
        // The other one takes its place, and the same one again removes it.
        b.app.make(Action::Letters(Op::Position(-1)));
        b.app.make(Action::Letters(Op::Caps));
        let c = chunks(&b)[0].1.clone();
        assert!(c.position == -1 && c.caps && !c.small_caps);
        b.app.make(Action::Letters(Op::Position(-1)));
        assert_eq!(chunks(&b)[0].1.position, 0);
        // What is typed next, with nothing selected.
        b.key(Key::End, false);
        b.app.make(Action::Letters(Op::Caps));
        b.app.make(Action::Letters(Op::Position(1)));
        b.app.key(Key::Char('2'), Mods::default(), Some("2"));
        let v = chunks(&b);
        assert_eq!(v.iter().map(|x| (x.0.as_str(), x.1.position)).collect::<Vec<_>>(), [("agua", 0), ("2", 1)]);
        assert!(!v[1].1.caps);
    }

    #[test]
    fn case_goes_round() {
        let mut b = writer("hola mundo");
        b.key(Key::Char('a'), true);
        let mut v = vec![];
        for _ in 0..4 {
            b.app.make(Action::Letters(Op::Case(None)));
            v.push(chunks(&b)[0].0.clone());
        }
        assert_eq!(v, ["Hola mundo", "Hola Mundo", "HOLA MUNDO", "hola mundo"]);
    }

    #[test]
    fn character_dialog_changes_only_what_is_touched() {
        let mut b = writer("uno dos");
        b.key(Key::Char('a'), true);
        b.action(Action::Bold);
        b.app.edit_word(|e, s| {
            let a = document::edit::TextPos { i: 3, ..s.0 };
            e.format_value((s.0, a), &[CharFormat::Italic(true)]).map(|_| s)
        });
        b.app.make(Action::Letters(Op::Dialog));
        b.paint();
        assert!(b.app.dialog.is_some());
        b.app.make(Action::Dialog(dialog::Act::Choose(dialog::LETTERS_UNDERLINE, 6)));
        b.app.dialog.as_mut().unwrap().set(dialog::LETTERS_SPACING, "1,5");
        // The language: the second one is «not to be checked».
        b.app.make(Action::Dialog(dialog::Act::Choose(dialog::LETTERS_LANGUAGE, 1)));
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        let v = chunks(&b);
        assert!(v.iter().all(|c| c.1.bold && c.1.underline == Some(Underline::Wave) && c.1.char_spacing == 1.5));
        assert_eq!(v.iter().map(|c| c.1.italic).collect::<Vec<_>>(), [true, false]);
        assert!(v.iter().all(|c| c.1.lang == document::lang::NO_PROOFING));
        // One step to undo.
        b.action(Action::Undo);
        assert!(chunks(&b).iter().all(|c| c.1.underline.is_none() && c.1.char_spacing == 0.));
    }
}
