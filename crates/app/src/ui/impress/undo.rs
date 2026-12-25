//! Undo and redo keep the cursor in the text being typed, where the change was.
use super::*;

/// Where the text of `new` stops being different from `old`, in bytes. Nothing if they are equal.
/// With the cursor of `old` a little after that, where a correction leaves it (behind the rest of the
/// word, a space, or the next word), it stays there: what is typed next goes there.
fn changed_until(old: &str, new: &str, cur: usize) -> Option<usize> {
    if old == new {
        return None;
    }
    let same: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    let tail: usize = old[same..].chars().rev().zip(new[same..].chars().rev()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    let between = old.get(old.len() - tail..cur).unwrap_or("");
    let near = !between.contains('\n') && between.split_whitespace().count() < 3;
    Some(new.len() - tail + if near { between.len() } else { 0 })
}

use presentation::edit::{Place, MASTER};

impl SlidesView {
    /// Tells the editor where the user is, before a change and after it.
    pub(super) fn note_place(&mut self, before: bool) {
        if self.editor.is_none() {
            return;
        }
        let place = Place {
            slide: self.current,
            picked: self.extra.picked.clone(),
            shapes: self.sel.clone(),
            text: self.text.as_ref().map(|t| (t.shape, t.body, t.cur, t.anchor)),
            cells: self.extra.cells.map(|c| [c.from, c.to]),
            notes: self.notes_field.as_ref().map(|c| (c.anchor, c.cur)),
        };
        if let Some(e) = &mut self.editor {
            if before { e.begin_at(place) } else { e.now_at(place) }
        }
    }
    /// Back to where the user was when it was done, or was left after it. False if it cannot be.
    fn go_back(&mut self, p: Place, f: &mut Fonts) -> Result<bool, String> {
        if (p.slide >= MASTER) != (self.current >= MASTER) {
            return Ok(false);
        }
        if p.slide >= MASTER {
            self.go_to_master(p.slide);
        } else {
            self.go_to(p.slide)?;
        }
        self.extra.picked = p.picked;
        self.sel.clear();
        self.ensure(f);
        self.sel = p.shapes.into_iter().filter(|id| self.shape(*id).is_some()).collect();
        self.text = p.text.and_then(|(shape, body, cur, anchor)| {
            let lines = self.editor.as_mut()?.lines_of(p.slide, body)?;
            let fits = |x: BodyPos| lines.get(x.p).is_some_and(|l| l.is_char_boundary(x.i));
            (fits(cur) && fits(anchor)).then(|| InText { shape, body, cur, anchor, pending: vec![], x: None })
        });
        self.extra.cells = p.cells.zip(p.text).filter(|_| self.text.is_some()).map(|([from, to], t)| cells::ChosenCells { shape: t.0, from, to });
        // Those in view are from before undoing.
        self.shown_notes = None;
        self.notes_field = p.notes.map(|(anchor, cur)| {
            let mut c = TextField::new(&self.notes_of(p.slide));
            c.set(anchor, false);
            c.set(cur, true);
            c
        });
        Ok(true)
    }
    /// After undoing or redoing: the slides that were chosen still are, wherever they went, and
    /// what changed is in view. `before`: the versions of the slides, which go with them.
    fn follow_undo(&mut self, before: &[u64], picked: Vec<usize>, typing: bool) -> Result<(), String> {
        let Some(e) = &self.editor else { return Ok(()) };
        let (n, was) = (e.num(), self.current);
        let now = e.versions();
        if was >= MASTER || n == 0 {
            return Ok(());
        }
        let at = |i: usize| before.get(i).and_then(|v| now[..n].iter().position(|x| x == v));
        self.extra.picked = picked.into_iter().filter_map(at).collect();
        if typing {
            return Ok(());
        }
        let to = match at(was) {
            // Untouched: if another one was changed or came back, that one.
            Some(i) => now[..n].iter().position(|v| !before.contains(v)).unwrap_or(i),
            None => was.min(n - 1),
        };
        if to != was {
            self.go_to(to)?;
        }
        if !self.extra.picked.contains(&self.current) {
            self.extra.picked.clear();
        }
        Ok(())
    }
}

impl App {
    pub(super) fn undo_slides(&mut self, redo: bool) {
        self.with_slides(|v, f| {
            let i = v.current;
            let notes = v.notes_field.as_ref().map(|c| (c.text.clone(), c.range()));
            let mut text = v.text.take();
            v.leave_notes()?;
            v.extra.notes_pending.1.clear();
            v.leave_text();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let (shown, picked) = (e.versions(), v.extra.picked.clone());
            let before = text.as_ref().and_then(|t| {
                let p = e.lines_of(i, t.body)?;
                let cur = p.iter().take(t.cur.p).map(|x| x.len() + 1).sum::<usize>() + t.cur.i;
                Some((p.join("\n"), cur))
            });
            let done = e.undo(redo);
            if let Some(p) = e.went_back_to() {
                if v.go_back(p, f)? {
                    v.clamp_scroll();
                    return Ok(());
                }
            }
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            if let (Some(t), Some((before, cur))) = (&mut text, before) {
                // Without it, the shape was undone too.
                if let Some(p) = e.lines_of(i, t.body) {
                    if let Some(mut k) = changed_until(&before, &p.join("\n"), cur) {
                        let mut at = 0;
                        while at + 1 < p.len() && k > p[at].len() {
                            k -= p[at].len() + 1;
                            at += 1;
                        }
                        t.cur = BodyPos { p: at, i: k };
                        t.anchor = t.cur;
                    }
                    t.pending.clear();
                    t.x = None;
                    v.text = text;
                }
            }
            if let Some((before, (from, until))) = notes {
                let now = v.notes_of(i);
                let mut c = TextField::new(&now);
                match changed_until(&before, &now, 0) {
                    Some(k) => c.set(k, false),
                    None => {
                        c.set(from, false);
                        c.set(until, true);
                    }
                }
                v.notes_field = Some(c);
            }
            if !done {
                return Err(if redo { "No hay nada que rehacer" } else { "No hay nada que deshacer" }.into());
            }
            let typing = v.text.is_some() || v.notes_field.is_some();
            v.follow_undo(&shown, picked, typing)?;
            v.clamp_scroll();
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            let k = if c == '\n' { Key::Enter } else { Key::Char(c) };
            let t = (c != '\n').then(|| c.to_string());
            b.app.key(k, Mods::default(), t.as_deref());
            b.paint();
        }
    }

    #[test]
    fn where_two_texts_differ() {
        assert_eq!(changed_until("uno dós", "uno dós", 0), None);
        assert_eq!(changed_until("uno dós tres", "uno tres", 0), Some(4));
        assert_eq!(changed_until("", "ñu", 0), Some(3));
        assert_eq!(changed_until("aaa", "aa", 0), Some(2));
        assert_eq!(changed_until("aé", "aè", 0), Some(3));
        // After the space, but not after a word.
        assert_eq!(changed_until("la que ", "la qeu ", 7), Some(7));
        assert_eq!(changed_until("la que ", "la qeu ", 6), Some(6));
        assert_eq!(changed_until("la que y", "la qeu y", 8), Some(8));
        assert_eq!(changed_until("Ñu ", "ñu ", 4), Some(4));
        assert_eq!(changed_until("la que y uno más", "la qeu y uno más", 17), Some(6));
    }

    #[test]
    fn typing_goes_on_where_it_was_undone() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        write(&mut b, "one\ntwo");
        b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
        b.app.make(Action::Bold);
        b.app.key(Key::End, Mods::default(), None);
        write(&mut b, " more");
        b.app.make(Action::Undo);
        write(&mut b, "!");
        let v = b.app.slides().unwrap();
        let (t, i) = (v.text.clone().expect("still typing"), v.current);
        assert_eq!(v.editor.as_mut().unwrap().lines_of(i, t.body).unwrap(), ["one!", "two"]);
        // The notes too.
        let n = v.position.notes;
        b.app.move_to(n[0] + 40., n[1] + 20.);
        b.app.press(n[0] + 40., n[1] + 20., Mods::default(), 1);
        b.app.release(n[0] + 40., n[1] + 20.);
        write(&mut b, "note");
        b.app.key(Key::Left, Mods::default(), None);
        b.app.make(Action::Bold);
        b.app.make(Action::Undo);
        b.app.key(Key::End, Mods::default(), None);
        write(&mut b, "s");
        assert_eq!(b.app.slides().unwrap().notes_field.as_ref().unwrap().text, "notes");
    }

    fn title(b: &mut Bench) -> String {
        let v = b.app.slides().unwrap();
        let body = v.text.clone().expect("still typing").body;
        v.editor.as_mut().unwrap().lines_of(v.current, body).unwrap().join("\n")
    }

    /// The cursor goes where it was, which what changed in the text does not always say.
    #[test]
    fn the_cursor_goes_back_with_the_undo() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        write(&mut b, "aa");
        b.app.key(Key::Left, Mods::default(), None);
        b.app.make(Action::Undo);
        b.app.make(Action::Redo);
        write(&mut b, "|");
        assert_eq!(title(&mut b), "aa|");
        b.app.make(Action::Undo);
        b.app.key(Key::Left, Mods::default(), None);
        write(&mut b, "a ");
        b.app.make(Action::Undo);
        write(&mut b, "x");
        assert_eq!(title(&mut b), "axa");
        // What was chosen, again, and with the box closed too.
        b.app.key(Key::Home, SHIFT, None);
        b.app.make(Action::Bold);
        b.app.key(Key::Esc, Mods::default(), None);
        b.app.key(Key::Esc, Mods::default(), None);
        b.app.make(Action::Undo);
        write(&mut b, "z");
        assert_eq!(title(&mut b), "za");
        // A new slide takes the cursor with it, and gives it back.
        b.app.key(Key::Char('m'), CTRL, None);
        b.app.make(Action::Undo);
        write(&mut b, "y");
        assert_eq!(title(&mut b), "zya");
    }
    /// The notes are undone as they were typed.
    #[test]
    fn what_is_typed_in_the_notes_is_undone_by_steps() {
        let mut b = Bench::new();
        b.app.spell.autocorrect = true;
        b.app.new_presentation();
        b.paint();
        let n = b.app.slides().unwrap().position.notes;
        b.app.press(n[0] + 40., n[1] + 20., Mods::default(), 1);
        b.app.release(n[0] + 40., n[1] + 20.);
        write(&mut b, "One two");
        b.app.key(Key::Backspace, Mods::default(), None);
        write(&mut b, "x (c) ");
        let notes = |b: &mut Bench| b.app.slides().unwrap().notes_field.as_ref().map(|c| c.text.clone()).unwrap();
        let mut seen = vec![];
        for _ in 0..5 {
            seen.push(notes(&mut b));
            b.app.key(Key::Char('z'), CTRL, None);
        }
        assert_eq!(seen, ["One twx © ", "One twx (c) ", "One tw", "One two", ""]);
        for _ in 0..4 {
            b.app.key(Key::Char('y'), CTRL, None);
        }
        assert_eq!(notes(&mut b), "One twx © ");
        // The letters of a format asked for go together.
        b.app.make(Action::Bold);
        write(&mut b, "bold");
        b.app.make(Action::Undo);
        assert_eq!(notes(&mut b), "One twx © ");
        // In the middle, and over what was chosen.
        b.app.key(Key::Home, Mods::default(), None);
        b.app.key(Key::Right, Mods { ctrl: true, shift: true, alt: false }, None);
        write(&mut b, "ab");
        b.app.make(Action::Undo);
        write(&mut b, "c");
        assert!(["ctwx © ", "c twx © "].contains(&notes(&mut b).as_str()), "{}", notes(&mut b));
    }

    const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false };
    const SHIFT: Mods = Mods { ctrl: false, shift: true, alt: false };
    /// Five slides, with the panel answering the keys on the second.
    fn five() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        for _ in 0..4 {
            b.app.key(Key::Char('m'), CTRL, Some("m"));
        }
        b.paint();
        thumb(&mut b, 1);
        b
    }
    fn thumb(b: &mut Bench, i: usize) {
        let s = b.app.slides().unwrap().position;
        let (x, y) = (s.panel[0] + s.panel[2] / 2., s.panel[1] + 10. + (i as f32 + 0.4) * s.step - b.app.slides().unwrap().scroll_off);
        b.app.move_to(x, y);
        b.app.press(x, y, Mods::default(), 1);
        b.app.release(x, y);
        b.paint();
        assert_eq!(b.app.slides().unwrap().current, i);
    }
    fn order(b: &mut Bench) -> Vec<u64> {
        let v = b.app.slides().unwrap();
        (0..v.num()).map(|i| v.show(i)).collect()
    }

    #[test]
    fn slides_picked_with_the_keys_follow_the_undo() {
        let mut b = five();
        let was = order(&mut b);
        b.app.key(Key::Down, SHIFT, None);
        b.app.key(Key::Down, SHIFT, None);
        assert_eq!(b.app.slides().unwrap().picked(), [1, 2, 3]);
        b.app.key(Key::Up, SHIFT, None);
        assert_eq!(b.app.slides().unwrap().picked(), [1, 2]);
        let both = Mods { ctrl: true, shift: true, alt: false };
        b.app.key(Key::Down, both, None);
        assert_eq!(order(&mut b), [was[0], was[3], was[1], was[2], was[4]]);
        b.app.key(Key::Up, both, None);
        b.app.key(Key::Up, both, None);
        assert_eq!(order(&mut b), [was[1], was[2], was[0], was[3], was[4]]);
        assert_eq!(b.app.slides().unwrap().picked(), [0, 1]);
        // Undone, the same two are the ones picked: deleting takes them and no others.
        b.app.make(Action::Undo);
        assert_eq!(b.app.slides().unwrap().picked(), [1, 2]);
        b.app.key(Key::Delete, Mods::default(), None);
        assert_eq!(order(&mut b), [was[0], was[3], was[4]]);
        // In the panel, everything is all the slides.
        b.app.make(Action::All);
        assert_eq!(b.app.slides().unwrap().picked(), [0, 1, 2]);
    }

    #[test]
    fn notes_are_undone_from_outside_them() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let n = b.app.slides().unwrap().position.notes;
        b.app.move_to(n[0] + 40., n[1] + 20.);
        b.app.press(n[0] + 40., n[1] + 20., Mods::default(), 1);
        b.app.release(n[0] + 40., n[1] + 20.);
        write(&mut b, "note");
        let leave = |b: &mut Bench| {
            b.app.key(Key::Esc, Mods::default(), None);
            b.paint();
            let v = b.app.slides().unwrap();
            assert!(v.notes_field.is_none());
            v.editor.as_mut().unwrap().notes(0)
        };
        assert_eq!(leave(&mut b), "note");
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(b.app.slides().unwrap().notes_of(0), "");
        assert_eq!(leave(&mut b), "");
        b.app.make(Action::Redo);
        b.paint();
        assert_eq!(b.app.slides().unwrap().notes_of(0), "note");
        assert_eq!(leave(&mut b), "note");
    }

    /// Among the other changes, each at its turn and in its slide, whatever is chosen meanwhile.
    #[test]
    fn notes_are_undone_in_their_turn() {
        let mut b = five();
        thumb(&mut b, 0);
        let notes = |b: &mut Bench, s: &str| {
            let n = b.app.slides().unwrap().position.notes;
            b.app.press(n[0] + 40., n[1] + 20., Mods::default(), 1);
            b.app.release(n[0] + 40., n[1] + 20.);
            write(b, s);
        };
        let state = |b: &mut Bench| {
            let v = b.app.slides().unwrap();
            let e = v.editor.as_mut().unwrap();
            (v.current, e.notes(0), e.notes(2), e.draw(0, &mut Fonts::default()).unwrap().1.len(), e.num())
        };
        let mut seen = vec![state(&mut b)];
        notes(&mut b, "first");
        seen.push(state(&mut b));
        // From the notes straight to other things: a shape, another slide and its notes, a new slide.
        b.app.make(Action::Impress(Op::Shape(0)));
        b.paint();
        seen.push(state(&mut b));
        thumb(&mut b, 2);
        notes(&mut b, "third");
        seen.push(state(&mut b));
        b.app.key(Key::Char('m'), CTRL, None);
        b.paint();
        seen.push(state(&mut b));
        thumb(&mut b, 0);
        let content = |s: &(usize, String, String, usize, usize)| (s.1.clone(), s.2.clone(), s.3, s.4);
        for k in (0..4).rev() {
            b.app.make(Action::Undo);
            b.paint();
            let now = state(&mut b);
            assert_eq!(content(&now), content(&seen[k]), "undo {k}");
            assert_eq!(now.0, if k == 3 || k == 2 { 2 } else { 0 }, "undo {k} is seen");
        }
        for k in 1..5 {
            b.app.make(Action::Redo);
            b.paint();
            assert_eq!(content(&state(&mut b)), content(&seen[k]), "redo {k}");
        }
    }

    #[test]
    fn undo_shows_the_slide_it_changes() {
        let mut b = five();
        write(&mut b, "x");
        b.app.key(Key::Tab, Mods::default(), None);
        write(&mut b, "Changed");
        b.app.key(Key::Esc, Mods::default(), None);
        thumb(&mut b, 4);
        b.app.make(Action::Undo);
        assert_eq!(b.app.slides().unwrap().current, 1);
        thumb(&mut b, 3);
        b.app.make(Action::Redo);
        assert_eq!(b.app.slides().unwrap().current, 1);
    }

    #[test]
    fn a_click_in_the_panel_gives_the_keys_to_the_slides() {
        let mut b = five();
        b.app.make(Action::Impress(Op::Shape(0)));
        b.paint();
        let shapes = b.app.slides().unwrap().shapes().len();
        thumb(&mut b, 1);
        b.app.key(Key::Delete, Mods::default(), None);
        assert_eq!(b.app.slides().unwrap().num(), 4);
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(b.app.slides().unwrap().shapes().len(), shapes);
    }

    #[test]
    fn duplicating_while_typing_takes_the_box_and_not_the_slide() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b.app.make(Action::Impress(Op::Shape(0)));
        b.paint();
        let shapes = b.app.slides().unwrap().shapes().len();
        write(&mut b, "a");
        assert!(b.app.slides().unwrap().text.is_some());
        b.app.key(Key::Char('d'), Mods { ctrl: true, ..Mods::default() }, None);
        b.paint();
        let v = b.app.slides().unwrap();
        assert_eq!((v.num(), v.shapes().len(), v.sel.len()), (1, shapes + 1, 1));
    }

    #[test]
    fn saving_leaves_the_cursor_where_it_was() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        write(&mut b, "one\ntwo");
        b.app.key(Key::Up, Mods::default(), None);
        b.app.key(Key::Home, Mods::default(), None);
        let id = b.app.tabs[b.app.current].id;
        let p = testdir::shared_file("saving-leaves-the-cursor.pptx");
        b.app.save_to(id, p);
        assert!(!b.app.tabs[b.app.current].is_modified());
        write(&mut b, "x");
        let v = b.app.slides().unwrap();
        let (t, i) = (v.text.clone().expect("still typing"), v.current);
        assert_eq!(v.editor.as_mut().unwrap().lines_of(i, t.body).unwrap(), ["xone", "two"]);
        // What was typed before saving is another step.
        b.app.make(Action::Undo);
        assert!(!b.app.tabs[b.app.current].is_modified());
        // The notes too.
        let n = b.app.slides().unwrap().position.notes;
        b.app.move_to(n[0] + 40., n[1] + 20.);
        b.app.press(n[0] + 40., n[1] + 20., Mods::default(), 1);
        b.app.release(n[0] + 40., n[1] + 20.);
        write(&mut b, "ab");
        b.app.key(Key::Left, Mods::default(), None);
        b.app.make(Action::Save);
        assert!(!b.app.tabs[b.app.current].is_modified());
        write(&mut b, "x");
        assert_eq!(b.app.slides().unwrap().notes_field.as_ref().unwrap().text, "axb");
        assert!(b.app.tabs[b.app.current].is_modified());
    }
}
