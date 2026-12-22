//! Undo and redo keep the cursor in the text being typed, where the change was.
use super::*;

/// Where the text of `new` stops being different from `old`, in bytes. Nothing if they are equal.
fn changed_until(old: &str, new: &str) -> Option<usize> {
    if old == new {
        return None;
    }
    let same: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    let tail: usize = old[same..].chars().rev().zip(new[same..].chars().rev()).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum();
    Some(new.len() - tail)
}

impl App {
    pub(super) fn undo_slides(&mut self, redo: bool) {
        self.with_slides(|v, _| {
            let i = v.current;
            let notes = v.notes_field.as_ref().map(|c| (c.text.clone(), c.range()));
            let mut text = v.text.take();
            v.leave_notes()?;
            v.extra.notes_pending.1.clear();
            v.leave_text();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let before = text.as_ref().and_then(|t| e.lines_of(i, t.body)).map(|p| p.join("\n"));
            let done = e.undo(redo);
            if let (Some(t), Some(before)) = (&mut text, before) {
                // Without it, the shape was undone too.
                if let Some(p) = e.lines_of(i, t.body) {
                    if let Some(mut k) = changed_until(&before, &p.join("\n")) {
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
                match changed_until(&before, &now) {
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
        assert_eq!(changed_until("uno dós", "uno dós"), None);
        assert_eq!(changed_until("uno dós tres", "uno tres"), Some(4));
        assert_eq!(changed_until("", "ñu"), Some(3));
        assert_eq!(changed_until("aaa", "aa"), Some(2));
        assert_eq!(changed_until("aé", "aè"), Some(3));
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
}
