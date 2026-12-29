//! The speaker notes as they are typed and formatted. The field holds only the text; its format
//! lives in the presentation, which gets what is typed as soon as it is drawn.
use super::rich::Rich;
use super::*;
use crate::typed_past::Made;
use presentation::edit::Place;
use presentation::{NoteList, Notes};

/// The word around byte `i`, or nothing.
pub(in crate::ui) fn word(s: &str, i: usize) -> (usize, usize) {
    let part = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’');
    let a = s[..i].rfind(|c| !part(c)).map_or(0, |k| k + s[k..].chars().next().map_or(1, char::len_utf8));
    let b = s[i..].find(|c| !part(c)).map_or(s.len(), |k| i + k);
    (a, b)
}

/// What is seen of notes that do not fit.
#[derive(Default)]
pub(in crate::ui) struct NotesSight {
    slide: usize,
    /// Pixels above what is seen, and the most there can be.
    pub down: f32,
    most: f32,
    /// Where the cursor was, and how long the text.
    caret: Option<(usize, usize)>,
}

impl SlidesView {
    /// Notes of a slide, including whatever is being typed.
    pub fn notes_of(&mut self, i: usize) -> String {
        if let Some(c) = self.notes_field.as_ref().filter(|_| i == self.current) {
            return c.text.clone();
        }
        self.rich_notes_of(i).text
    }
    /// The same, with their format.
    pub fn rich_notes_of(&mut self, i: usize) -> Notes {
        if i == self.current && self.shown_notes.as_ref().is_none_or(|n| n.0 != i) {
            let n = self.read_notes(i);
            self.shown_notes = Some((i, n));
        }
        match &self.shown_notes {
            Some((_, n)) if i == self.current => match &self.notes_field {
                Some(c) => n.follow(&c.text),
                None => n.clone(),
            },
            _ => self.read_notes(i),
        }
    }
    /// The languages of the notes of a slide, by where each one ends; none, if all is in the usual one.
    pub(in crate::ui) fn note_languages(&mut self, i: usize) -> Vec<(usize, u16)> {
        let n = self.rich_notes_of(i);
        if n.runs.iter().all(|r| r.1.lang == document::lang::UNSPECIFIED) { vec![] } else { n.runs.iter().map(|r| (r.0, r.1.lang)).collect() }
    }
    fn read_notes(&mut self, i: usize) -> Notes {
        match &mut self.editor {
            Some(e) => e.rich_notes(i),
            None => self.notes.get(i).cloned().unwrap_or_else(|| Notes::from("")),
        }
    }
    /// What the notes master says of the pages with notes.
    pub fn notes_page(&mut self) -> presentation::NotesPage {
        match &mut self.editor {
            Some(e) => e.notes_page(),
            None => self.read_notes_page.clone(),
        }
    }
    /// Hands what was typed since the last time to the editor, so that each change is a single
    /// place of the text.
    pub(in crate::ui) fn sync_notes(&mut self) {
        let i = self.current;
        let Some(text) = self.notes_field.as_ref().map(|c| c.text.clone()) else { return };
        let before = self.rich_notes_base(i);
        let field = self.notes_field.clone().unwrap_or_default();
        let cur = field.range().1;
        let (seen, last) = std::mem::take(&mut self.extra.notes_seen);
        if before == text.as_str() {
            let last = last.filter(|_| seen == field);
            self.extra.notes_seen = (field, last);
            if (self.extra.notes_pending.0.0, self.extra.notes_pending.0.2) != (i, cur) {
                self.extra.notes_pending.1.clear();
            }
            return;
        }
        let ((slide, start, until), pending) = std::mem::take(&mut self.extra.notes_pending);
        // Letters just typed where a format was asked for the ones to come: there, and with the rest as it was.
        let rest = |s: &str, k: usize| s.get(..until).zip(s.get(k..)).map(|(a, b)| (a.to_string(), b.to_string()));
        let there = until < cur && rest(&before.text, until).is_some_and(|r| rest(&text, cur) == Some(r));
        let typed = !pending.is_empty() && slide == i && there && text.get(start..cur).is_some();
        // Letters, those erased and what is changed at once are undone apart.
        let known = before == seen.text.as_str();
        let made = if known { Made::between(&seen, &field) } else { Made::Other };
        let place = |c: &TextField| Place { slide: i, notes: Some((c.anchor, c.cur)), ..Default::default() };
        let (from, to) = (place(if known { &seen } else { &field }), place(&field));
        self.extra.notes_seen = (field, Some(made.followed()));
        let Some(e) = self.editor.as_mut() else { return };
        if made.apart(last) {
            e.close_group();
        }
        e.begin_at(from);
        if typed && !text[start..cur].trim().is_empty() {
            let r = e.group(|e| {
                e.type_notes(i, &text)?;
                pending.iter().try_for_each(|f| e.format_notes(i, start..cur, f))
            });
            e.now_at(to.clone());
            if r.is_ok() {
                e.notes_go_on(i);
                let n = e.rich_notes(i);
                self.shown_notes = Some((i, n.follow(&text)));
                return;
            }
        }
        let written = e.type_notes(i, &text).is_ok();
        e.now_at(to);
        if written {
            // Spaces at the end are not notes, but they are still being typed.
            self.shown_notes = Some((i, before.follow(&text)));
            if typed {
                // Only spaces so far: still to come.
                self.extra.notes_pending = ((i, start, cur), pending);
            }
        }
    }
    fn rich_notes_base(&mut self, i: usize) -> Notes {
        match &self.shown_notes {
            Some((j, n)) if *j == i => n.clone(),
            _ => self.read_notes(i),
        }
    }
    /// Closes the notes being typed.
    pub(in crate::ui) fn leave_notes(&mut self) -> Result<(), String> {
        let Some(c) = &self.notes_field else { return Ok(()) };
        let (i, text) = (self.current, c.text.clone());
        let r = match self.shown_notes.as_ref().is_some_and(|n| n.0 == i && n.1 == text.as_str()) {
            true => Ok(()),
            false => self.editor.as_mut().ok_or("no se puede editar")?.type_notes(i, &text),
        };
        self.notes_field = None;
        self.shown_notes = None;
        if let Some(e) = &mut self.editor {
            e.close_group();
        }
        r
    }
    /// The notes in view in rows `w` points wide.
    pub(super) fn notes_laid_out(&mut self, w: f32, font: &str, size: f32, f: &mut Fonts) -> Arc<Rich> {
        let n = self.rich_notes_of(self.current);
        self.extra.notes_rows.of(f, &n, font, w, size)
    }
    /// How far down the notes are, with `rows` of that height in a box that high. While they are
    /// typed the row of the cursor is brought into sight, but only when it moves: the wheel can take it out.
    pub(super) fn notes_down(&mut self, rows: usize, step: f32, height: f32, caret: Option<(&TextField, usize)>) -> f32 {
        let s = &mut self.extra.notes_sight;
        if s.slide != self.current {
            *s = NotesSight { slide: self.current, ..Default::default() };
        }
        let now = caret.map(|(c, _)| (c.cur, c.text.len()));
        if let Some((_, row)) = caret.filter(|_| s.caret != now) {
            s.down = s.down.min(row as f32 * step).max((row + 1) as f32 * step - height + 2.);
        }
        s.caret = now;
        s.most = (rows as f32 * step - height + 2.).max(0.);
        s.down = s.down.clamp(0., s.most);
        s.down
    }
    /// The wheel over the notes. Whether it was, and there are more than what is seen.
    pub(super) fn notes_wheel(&mut self, x: f32, y: f32, dy: f32) -> bool {
        let s = &mut self.extra.notes_sight;
        if s.slide != self.current || s.most <= 0. || self.in_master() || !inside(self.position.notes, x, y) {
            return false;
        }
        let s = &mut self.extra.notes_sight;
        s.down = (s.down + dy).clamp(0., s.most);
        true
    }
    /// Gives a format to a stretch of the notes in view, as a step of its own.
    pub(in crate::ui) fn format_notes_in(&mut self, from: usize, until: usize, f: &TextFormat) -> Result<(), String> {
        let i = self.current;
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        e.close_group();
        e.format_notes(i, from..until, f)?;
        self.shown_notes = None;
        self.rich_notes_of(i);
        Ok(())
    }
    /// What the format bar shows while the notes are typed.
    pub(super) fn notes_appearance(&self, c: &TextField, mut a: bar::Appearance) -> bar::Appearance {
        a.size = 12.;
        let Some((_, n)) = &self.shown_notes else { return a };
        let (from, until) = c.range();
        let l = n.look_at(if from < until { from + 1 } else { from });
        (a.bold, a.italic, a.underline, a.strike, a.color) = (l.bold, l.italic, l.underline, l.strike, l.color);
        if (self.extra.notes_pending.0.0, self.extra.notes_pending.0.2) == (self.current, until) {
            for f in &self.extra.notes_pending.1 {
                match f {
                    TextFormat::Bold(b) => a.bold = *b,
                    TextFormat::Italic(b) => a.italic = *b,
                    TextFormat::Underline(b) => a.underline = *b,
                    TextFormat::Strike(b) => a.strike = *b,
                    TextFormat::Color(c) => a.color = *c,
                    TextFormat::Clear => (a.bold, a.italic, a.underline, a.strike, a.color) = (false, false, false, false, None),
                    _ => {}
                }
            }
        }
        let k = c.text[..from].matches('\n').count();
        a.list = match n.lines.get(k).map(|l| &l.list) {
            Some(NoteList::Bullet(_)) => 1,
            Some(NoteList::Number(..)) => 2,
            _ => 0,
        };
        a
    }
}

impl App {
    /// Format of the notes being typed: that of what is chosen, of the word the cursor is in or, if it is in none, of what is typed next.
    /// Whether the action was one of those.
    pub(super) fn format_notes(&mut self, a: Action) -> bool {
        let Some(v) = self.slides() else { return false };
        v.sync_notes();
        let look = v.appearance();
        let Some(c) = &v.notes_field else { return false };
        let (i, (mut from, mut until)) = (v.current, c.range());
        enum F {
            Letters(TextFormat),
            Lines(ParaFormat),
        }
        let f = match a {
            Action::Bold => F::Letters(TextFormat::Bold(!look.bold)),
            Action::Italic => F::Letters(TextFormat::Italic(!look.italic)),
            Action::Underline => F::Letters(TextFormat::Underline(!look.underline)),
            Action::Strike => F::Letters(TextFormat::Strike(!look.strike)),
            Action::Color(false, c) => F::Letters(TextFormat::Color(c)),
            Action::ClearFormat => F::Letters(TextFormat::Clear),
            Action::Indent(d) => F::Lines(ParaFormat::Level(d as i32)),
            Action::ListText(n) => F::Lines(ParaFormat::Bullet(if look.list == 1 + n as u8 { 0 } else { 1 + n as u8 })),
            _ => return false,
        };
        if let (true, F::Letters(x)) = (from == until, &f) {
            let (a, b) = word(&c.text, from);
            // Not inside a word, it is for what is typed next, as in the slide.
            if a == from || b == from {
                let p = &mut v.extra.notes_pending;
                if (p.0.0, p.0.2) != (i, from) || matches!(x, TextFormat::Clear) {
                    p.1.clear();
                }
                p.0 = (i, from, from);
                p.1.retain(|y| std::mem::discriminant(y) != std::mem::discriminant(x));
                p.1.push(x.clone());
                return true;
            }
            (from, until) = (a, b);
        }
        self.with_slides(|v, _| {
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            e.close_group();
            match &f {
                F::Letters(f) => e.format_notes(i, from..until, f)?,
                F::Lines(f) => e.format_note_lines(i, from..until, f.clone())?,
            }
            v.shown_notes = None;
            v.rich_notes_of(i);
            Ok(())
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    /// A format was asked for the letters to come, and what changed at once is another part of the text: it closed
    /// the program inside a letter of two bytes, or the format went to what was not typed there.
    #[test]
    fn a_format_to_come_is_only_for_what_is_typed_there() {
        // Where it was asked for, the text then, and how many bytes from its start the cursor is at.
        for (asked, now, cur, bold) in [(2, "abœcd", 4, true), (4, "abcdœ", 6, true), (3, "abœœcd", 7, false), (3, "xyabcd", 5, false), (3, "abcxy", 5, false)] {
            let mut b = Bench::presentation();
            let n = b.app.slides().unwrap().position.notes;
            b.click(n[0] + 40., n[1] + 20.);
            b.type_text("abcd");
            let v = b.app.slides().unwrap();
            v.sync_notes();
            v.extra.notes_pending = ((0, asked, asked), vec![TextFormat::Bold(true)]);
            let field = v.notes_field.as_mut().unwrap();
            (field.text, field.cur, field.anchor) = (now.to_string(), cur, cur);
            v.sync_notes();
            let notes = v.rich_notes_of(0);
            assert_eq!(notes.text, now);
            let mut from = 0;
            let said: String = notes.runs.iter().map(|r| { let s = &now[from..r.0]; from = r.0; if r.1.bold { s } else { "" } }).collect();
            assert_eq!(said, if bold { &now[asked..cur] } else { "" }, "{asked} {now}");
        }
    }

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            if c == '\n' {
                b.app.key(Key::Enter, Mods::default(), None);
            } else {
                b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
            }
            b.paint();
        }
    }

    /// Up, down, home and end go by the rows that are seen, not by the lines of the text.
    #[test]
    fn keys_go_by_rows() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let n = b.app.slides().unwrap().position.notes;
        b.app.press(n[0] + 30., n[1] + 15., Mods::default(), 1);
        b.app.release(n[0] + 30., n[1] + 15.);
        write(&mut b, &"palabra ".repeat(60));
        let cur = |b: &mut Bench| b.app.slides().unwrap().notes_field.as_ref().unwrap().cur;
        let key = |b: &mut Bench, k| {
            b.app.key(k, Mods::default(), None);
            b.paint();
        };
        let end = cur(&mut b);
        key(&mut b, Key::Up);
        let up = cur(&mut b);
        assert!(up > 0 && up < end);
        key(&mut b, Key::Home);
        assert!(cur(&mut b) > 0);
        key(&mut b, Key::End);
        key(&mut b, Key::Down);
        assert!(cur(&mut b) > up);
        // Twice, the word.
        b.app.press(n[0] + 30., n[1] + 15., Mods::default(), 2);
        assert_eq!(b.app.slides().unwrap().notes_field.as_ref().unwrap().selected(), "palabra");
    }
    #[test]
    fn words() {
        assert_eq!((word("uno dós, tres", 7), word("uno dós, tres", 0), word("a  b", 2), word("", 0)), ((4, 8), (0, 3), (2, 2), (0, 0)));
    }

    #[test]
    fn bold_color_and_lists_while_typing() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let n = b.app.slides().unwrap().position.notes;
        b.app.move_to(n[0] + 40., n[1] + 20.);
        b.app.press(n[0] + 40., n[1] + 20., Mods::default(), 1);
        b.app.release(n[0] + 40., n[1] + 20.);
        write(&mut b, "one two");
        b.app.make(Action::Bold);
        assert!(b.app.slides().unwrap().appearance().bold);
        // What is typed from there on is bold; at the start, not.
        write(&mut b, "s\npoint\nother");
        b.app.make(Action::ListText(false));
        b.app.slides().unwrap().notes_field.as_mut().unwrap().set(0, false);
        write(&mut b, "x");
        b.app.make(Action::All);
        b.app.make(Action::Color(false, Some(0x00AA00)));
        b.app.key(Key::Esc, Mods::default(), None);
        b.paint();
        let v = b.app.slides().unwrap();
        assert!(v.notes_field.is_none());
        let n = v.rich_notes_of(0);
        assert_eq!(n, "xone twos\npoint\nother");
        assert!(!n.look_at(2).bold && !n.look_at(8).bold && n.look_at(9).bold && n.look_at(8).color == Some(0x00AA00), "{n:?}");
        assert_eq!(n.marks(), ["", "", "•"]);
        // One step each: the colour, and what was typed before.
        b.app.make(Action::Undo);
        assert_eq!(b.app.slides().unwrap().rich_notes_of(0).look_at(8).color, None);
        b.app.make(Action::Undo);
        assert_eq!(b.app.slides().unwrap().rich_notes_of(0), "one twos\npoint\nother");
    }

    #[test]
    fn a_format_is_for_the_letters_to_come() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let n = b.app.slides().unwrap().position.notes;
        b.app.move_to(n[0] + 40., n[1] + 20.);
        b.app.press(n[0] + 40., n[1] + 20., Mods::default(), 1);
        b.app.release(n[0] + 40., n[1] + 20.);
        write(&mut b, "remember the ");
        b.app.make(Action::Bold);
        write(&mut b, "date");
        b.app.make(Action::Bold);
        assert!(!b.app.slides().unwrap().appearance().bold);
        write(&mut b, " please");
        // Asked for and gone elsewhere, it is forgotten.
        b.app.make(Action::Bold);
        b.app.slides().unwrap().notes_field.as_mut().unwrap().set(0, false);
        b.paint();
        write(&mut b, "x");
        b.app.key(Key::Esc, Mods::default(), None);
        b.paint();
        let n = b.app.slides().unwrap().rich_notes_of(0);
        assert_eq!(n, "xremember the date please");
        let bold: String = n.text.char_indices().filter(|(i, _)| n.look_at(i + 1).bold).map(|c| c.1).collect();
        assert_eq!(bold, "date", "{n:?}");
    }
}
