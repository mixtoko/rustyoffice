//! Insert > Special characters, the same in every app: search by name or by code
//! (`U+20AC`, `20ac`), the recently used ones first (kept between sessions), arrows to move,
//! Enter to insert (it stays open for more), Esc to close.
use super::super::writer::SPECIAL_CHARS;
use super::*;

const PER_ROW: usize = 12;
const ROWS: usize = 8;
const MAX_RECENT: usize = 24;
const KEY: &str = "caracteres_recientes";

#[derive(Default)]
pub(in crate::ui) struct Panel {
    query: TextField,
    /// Position in what is shown.
    selected: usize,
}

/// The name of a character for the hint: from the table, or its code.
fn name(c: char) -> String {
    SPECIAL_CHARS.iter().find(|e| e.0 == c).map_or_else(|| format!("U+{:04X}", c as u32), |e| format!("{}  U+{:04X}", crate::lang::tr(e.1), c as u32))
}
/// A code typed in the search: `U+20AC`, `0x20ac` or `20ac`.
fn by_code(s: &str) -> Option<char> {
    let s = s.trim();
    let h = s.strip_prefix("U+").or_else(|| s.strip_prefix("u+")).or_else(|| s.strip_prefix("0x")).unwrap_or(s);
    if !(2..=6).contains(&h.len()) || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    // The last two have no place in a file.
    u32::from_str_radix(h, 16).ok().and_then(char::from_u32).filter(|c| !c.is_control() && !(0xFFFE..=0xFFFF).contains(&(*c as u32)))
}
/// What the grid shows for a search: recent first, then the table.
fn list(query: &str, recent: &[char]) -> Vec<char> {
    let b = query.trim().to_lowercase();
    let mut v: Vec<char> = vec![];
    if let Some(c) = by_code(&b) {
        v.push(c);
    }
    if b.chars().count() == 1 {
        v.extend(b.chars());
    }
    if b.is_empty() {
        v.extend(recent);
    }
    for (c, n) in SPECIAL_CHARS {
        let tr = crate::lang::tr(n).to_lowercase();
        if (b.is_empty() || n.contains(&b) || tr.contains(&b)) && !v.contains(c) {
            v.push(*c);
        }
    }
    v
}
/// How a character that does not show is drawn in the grid.
fn show(c: char) -> String {
    match c {
        '\u{a0}' => "⍽".into(),
        '\u{2011}' | '\u{ad}' => "-".into(),
        '\u{2009}' | '\u{200b}' => "|".into(),
        c => c.to_string(),
    }
}

impl App {
    pub(in crate::ui) fn open_special_chars(&mut self) {
        if self.tabs.get(self.current).is_none_or(|p| !matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_))) {
            return;
        }
        if self.herr.recent.is_none() {
            let a = crate::settings::current();
            self.herr.recent = Some(a.value(KEY).unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\u{a0}').take(MAX_RECENT).collect());
        }
        self.menu = None;
        self.herr.special_chars = Some(Panel::default());
    }
    fn shown(&self) -> Vec<char> {
        let b = self.herr.special_chars.as_ref().map_or("", |p| p.query.text.as_str());
        list(b, self.herr.recent.as_deref().unwrap_or(&[]))
    }
    /// Writes the character where the cursor is, in any app.
    pub(in crate::ui) fn insert_char(&mut self, c: char) {
        let s = c.to_string();
        let panel = self.herr.special_chars.take();
        match self.view() {
            Some(View::Word(_)) => {
                self.in_word(|v, f| {
                    if let Some(e) = v.editor_mut() {
                        e.close_step();
                    }
                    let r = v.write(f, &s);
                    if let Some(e) = v.editor_mut() {
                        e.close_step();
                    }
                    r
                });
            }
            // As if typed: a cell starts or goes on being written, a shape's text too.
            Some(View::Sheet(_)) => {
                self.key(Key::Char(c), Mods::default(), Some(&s));
            }
            Some(View::Slides(v)) => {
                if v.text.is_none() {
                    self.notify("Para insertar un carácter, escribe dentro de un cuadro de texto o una forma");
                } else {
                    self.key(Key::Char(c), Mods::default(), Some(&s));
                }
            }
            _ => {}
        }
        self.herr.special_chars = panel;
        let r = self.herr.recent.get_or_insert_default();
        r.retain(|x| *x != c);
        r.insert(0, c);
        r.truncate(MAX_RECENT);
        // Not from captures or tests: only a real window keeps settings.
        if crate::IN_DESKTOP_SESSION.load(Relaxed) {
            let v: String = r.iter().collect();
            let _ = crate::settings::change(|a| a.set(KEY, v));
        }
    }
    /// Keys while the panel is open: it takes them all.
    pub(in crate::ui) fn special_chars_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        self.herr.special_chars.as_ref()?;
        let n = self.shown().len();
        let p = self.herr.special_chars.as_mut()?;
        let move_to = |p: &mut Panel, d: i64| p.selected = (p.selected as i64 + d).clamp(0, n.saturating_sub(1) as i64) as usize;
        match k {
            Key::Esc => self.herr.special_chars = None,
            Key::Left if p.query.text.is_empty() || m.ctrl => move_to(p, -1),
            Key::Right if p.query.text.is_empty() || m.ctrl => move_to(p, 1),
            Key::Up => move_to(p, -(PER_ROW as i64)),
            Key::Down => move_to(p, PER_ROW as i64),
            Key::Home if m.ctrl => p.selected = 0,
            Key::End if m.ctrl => p.selected = n.saturating_sub(1),
            Key::Enter => {
                let e = p.selected;
                if let Some(c) = self.shown().get(e).copied() {
                    self.insert_char(c);
                }
            }
            Key::Char('v') if m.ctrl => return Some(Some(WindowCommand::Paste)),
            // Of the document: the panel is only to look for them.
            Key::Char('z') if m.ctrl && !m.alt => {
                let panel = self.herr.special_chars.take();
                let r = self.make(if m.shift { Action::Redo } else { Action::Undo });
                self.herr.special_chars = panel;
                return Some(r);
            }
            Key::Char('y') if m.ctrl && !m.alt && !m.shift => {
                let panel = self.herr.special_chars.take();
                let r = self.make(Action::Redo);
                self.herr.special_chars = panel;
                return Some(r);
            }
            _ => {
                let before = p.query.text.clone();
                p.query.key(k, m, text);
                if p.query.text != before {
                    p.selected = 0;
                }
            }
        }
        Some(None)
    }
    pub(in crate::ui) fn paste_special_chars(&mut self, s: &str) -> bool {
        let Some(p) = &mut self.herr.special_chars else { return false };
        p.query.insert(&s.chars().filter(|c| !c.is_control()).take(40).collect::<String>());
        p.selected = 0;
        true
    }
    pub(in crate::ui) fn paint_special_chars(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(p) = &self.herr.special_chars else { return };
        let (query, selected) = (p.query.clone(), p.selected);
        let v = self.shown();
        let width = 500f32.min(aw - 8.);
        let side = ((width - 24.) / PER_ROW as f32).floor();
        let height = 44. + 34. + ROWS as f32 * 36. + 30. + 44.;
        let (x, y) = (((aw - width) / 2.).max(2.), ((ah - height) / 3.).max(2.));
        // Modal: clicks outside do nothing.
        self.areas.push(([0., 0., aw, ah], Action::Herr(Hr::Nothing)));
        self.dialog_panel(o, [x, y, width, height], [aw, ah], 12., "Caracteres especiales", t);
        let mut yy = y + 40.;
        let bbox = [x + 12., yy, width - 24., 28.];
        o.push(Command::Rect { x: bbox[0], y: bbox[1], w: bbox[2], h: bbox[3], color: t.field });
        o.extend(render::frame(bbox[0], bbox[1], bbox[2], bbox[3], 2., t.accent));
        if query.text.is_empty() {
            self.label(o, "Buscar por nombre o código (U+20AC)", bbox[0] + 8., bbox[1] + 14., SIZE, t.muted, false);
        }
        let face = self.fonts.find("Carlito", false, false);
        let e = self.paint_field(o, &query, [bbox[0] + 6., bbox[1] + 3., bbox[2] - 12., bbox[3] - 6.], &face, SIZE, t.text, t);
        self.drawn_fields.push((FieldId::Common, e));
        yy += 34.;
        let text_face = self.fonts.find("DejaVu Sans", false, false);
        let from = (selected / PER_ROW).saturating_sub(ROWS - 1) * PER_ROW;
        let mut track = None;
        for (k, c) in v.iter().enumerate().skip(from).take(PER_ROW * ROWS) {
            let i = k - from;
            let q = [x + 12. + (i % PER_ROW) as f32 * side, yy + (i / PER_ROW) as f32 * 36., side - 2., 34.];
            let over = inside(q, self.mouse.0, self.mouse.1);
            if over {
                track = Some(*c);
            }
            o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: if k == selected { t.active_header } else if over { t.over } else { t.field } });
            o.extend(render::frame(q[0], q[1], q[2], q[3], if k == selected { 2. } else { 1. }, if k == selected { t.accent } else { t.line }));
            let shape = self.fonts.shape_text(&text_face, &show(*c));
            o.push(Command::Text { x: q[0] + (q[2] - shape.width * 18.) / 2., y: q[1] + 24., size: 18., color: t.text, shape, rotation: 0. });
            access::row(q, k == selected);
            self.areas.push((q, Action::Herr(Hr::Character(*c))));
        }
        yy += ROWS as f32 * 36. + 4.;
        let recent = query.text.is_empty() && self.herr.recent.as_ref().is_some_and(|r| !r.is_empty());
        let s = match track.or_else(|| v.get(selected).copied()) {
            Some(c) => name(c),
            None => crate::lang::tr("No hay ninguno con ese nombre").to_string(),
        };
        self.raw_clipped(o, &s, x + 12., yy + 12., width - 24., 13., t.muted);
        let yb = y + height - 38.;
        let from = self.foot_buttons(o, x + width - 12., yb - 4., &[("Cerrar", Action::Herr(Hr::ClosePanel))], t);
        let help = if recent { "Los primeros son los últimos usados. Intro inserta; Esc cierra." } else { "Flechas para elegir, Intro inserta y Esc cierra." };
        self.clipped(o, help, x + 12., yb + 11., from - x - 12., 12., t.muted);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn search_and_codes() {
        assert_eq!(by_code("U+20AC"), Some('€'));
        assert_eq!(by_code("20ac"), Some('€'));
        assert_eq!(by_code("zz"), None);
        assert_eq!(by_code("0x0"), None);
        assert_eq!(list("euro", &[]), vec!['€']);
        let l = list("", &['Ω', 'é']);
        assert_eq!(&l[..2], &['Ω', 'é']);
        assert_eq!(l.iter().filter(|c| **c == 'é').count(), 1, "a recent one is not repeated");
        assert_eq!(list("ñ", &[])[0], 'ñ');
    }

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }

    /// One in the middle of what is typed is undone alone.
    #[test]
    fn undone_without_what_was_typed() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "ab");
        b.app.make(Action::Herr(Hr::SpecialChars));
        write(&mut b, "U+3A9");
        b.app.key(Key::Enter, Mods::default(), None);
        b.app.make(Action::Herr(Hr::ClosePanel));
        write(&mut b, "cd");
        for left in ["abΩcd", "abΩ", "ab"] {
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            let mut t = String::new();
            document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| t.push_str(&p.text()));
            assert_eq!(t, left);
            b.app.make(Action::Undo);
        }
    }

    #[test]
    fn undone_with_the_panel_open() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "ab");
        b.app.make(Action::Herr(Hr::SpecialChars));
        write(&mut b, "U+3A9");
        b.app.key(Key::Enter, Mods::default(), None);
        let text = |b: &mut Bench| {
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            v.editor().unwrap().logical(v.cursor_pos().unwrap().p)
        };
        assert_eq!(text(&mut b), "abΩ");
        b.key(Key::Char('z'), true);
        assert_eq!(text(&mut b), "ab");
        b.key(Key::Char('y'), true);
        assert_eq!(text(&mut b), "abΩ");
        assert!(b.app.herr.special_chars.as_ref().is_some_and(|p| p.query.text == "U+3A9"));
    }

    #[test]
    fn in_sheet_and_text() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.make(Action::Herr(Hr::SpecialChars));
        b.paint();
        write(&mut b, "euro");
        b.app.key(Key::Enter, Mods::default(), None);
        write(&mut b, "x");
        b.app.key(Key::Esc, Mods::default(), None);
        assert!(b.app.herr.special_chars.is_none());
        b.app.key(Key::Enter, Mods::default(), None);
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        assert_eq!(v.workbook.visible(&v.sheet().unwrap(), 0, 0), "€");
        // The last one used comes first next time.
        b.app.make(Action::Herr(Hr::SpecialChars));
        assert_eq!(b.app.shown()[0], '€');
        // In a text document, by code and with arrows.
        b.app.key(Key::Esc, Mods::default(), None);
        b.app.make(Action::NewDocument);
        b.app.make(Action::Herr(Hr::SpecialChars));
        write(&mut b, "U+3A9");
        b.app.key(Key::Enter, Mods::default(), None);
        b.app.make(Action::Herr(Hr::ClosePanel));
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let mut t = vec![];
        document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| t.push(p.text()));
        assert_eq!(t, ["Ω"]);
    }

    /// By its code goes any that has a place in a file, all of the list among them, and the rest are not offered.
    #[test]
    fn every_one_is_kept() {
        for n in ["0", "1", "8", "b", "c", "1f", "7f", "85", "fffe", "ffff", "d800", "110000", "-1", "+41", "fffffffff"] {
            assert_eq!(by_code(n), None, "{n}");
            assert_eq!(by_code(&format!("U+{n}")), None, "{n}");
        }
        let all: String = SPECIAL_CHARS.iter().map(|c| c.0).chain(['\u{10fffd}', '\u{e000}', '\u{fffd}', '&', '<', ']']).collect();
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        for c in all.chars() {
            b.app.insert_char(c);
        }
        let text = |b: &mut Bench| {
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            v.editor().unwrap().logical(v.cursor_pos().unwrap().p)
        };
        assert_eq!(text(&mut b), all);
        let dir = testdir::TempDir::new("special-chars");
        for ext in ["docx", "odt"] {
            let r = dir.join(format!("all.{ext}"));
            b.app.save_to(b.app.tabs[b.app.current].id, r.clone());
            b.wait();
            let mut c = Bench::new();
            c.app.open(r);
            c.wait();
            c.app.prepare_word().unwrap();
            assert_eq!(text(&mut c), all, "{ext}");
        }
    }
}
