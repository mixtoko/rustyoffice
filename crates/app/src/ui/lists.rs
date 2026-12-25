//! RustyWriter lists: the library of bullets and numbers, lists made to measure and the
//! numbering of the headings.
use super::*;
use document::edit::{bullet_library, number_library, ListLevels};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    /// The library.
    Menu,
    /// One of the numbered lists of the library (or, with `false`, of the bulleted ones).
    Pick(bool, u8),
    Remove,
    /// The items chosen lose their number, and their text stays where it is.
    NoNumber,
    Custom,
    Chapters,
}

/// How a level looks when every level is at its first number.
pub(super) fn first_mark(v: &ListLevels, i: usize) -> String {
    let Some(l) = v.get(i) else { return String::new() };
    if l.format == "bullet" {
        return l.text.clone();
    }
    let mut o = l.text.clone();
    for (k, x) in v.iter().enumerate().take(9) {
        let n = if x.start == 0 && x.format != "decimal" { 1 } else { x.start };
        o = o.replace(&format!("%{}", k + 1), &document::number(n as i64, &x.format));
    }
    o
}
fn sample(v: &ListLevels) -> String {
    (0..3).map(|i| first_mark(v, i)).collect::<Vec<_>>().join("   ")
}

impl App {
    /// Levels of the list at the cursor.
    pub(super) fn current_list(&mut self) -> Option<(ListLevels, usize)> {
        let View::Word(v) = self.tabs.get_mut(self.current).map(|p| &mut p.view)? else { return None };
        let p = v.current_selection()?.1.p;
        v.editor_mut()?.list_levels(p)
    }
    /// How the headings are numbered.
    pub(super) fn current_chapters(&mut self) -> Option<ListLevels> {
        let View::Word(v) = self.tabs.get_mut(self.current).map(|p| &mut p.view)? else { return None };
        v.editor_mut()?.chapters()
    }
    pub(super) fn set_list(&mut self, v: &ListLevels) {
        self.edit_word(|e, s| e.set_list(s, v));
    }
    pub(super) fn set_chapters(&mut self, v: Option<&ListLevels>) {
        self.in_word(|w, f| {
            w.edit(f, |e, s| e.set_chapters(s, v.map(|v| v.as_slice())))?;
            w.refresh_styles();
            Ok(())
        });
    }
    pub(super) fn lists_op(&mut self, a: Op) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        match a {
            Op::Pick(numbered, i) => {
                let v = if numbered { number_library() } else { bullet_library() };
                if let Some(l) = v.get(i as usize) {
                    self.set_list(l);
                }
            }
            Op::Remove => self.edit_word(|e, s| e.paragraphs_with(s, &document::edit::ParaFormat::List(None))),
            Op::NoNumber => self.edit_word(|e, s| e.without_number(s)),
            Op::Custom => self.dialog_action(dialog::Act::Open(dialog::Open::List(false))),
            Op::Chapters => self.dialog_action(dialog::Act::Open(dialog::Open::List(true))),
            Op::Menu => {
                let Some(c) = self.areas.iter().find(|z| z.1 == Action::Lists(Op::Menu)).map(|z| z.0) else { return };
                let now = self.current_list().map(|l| l.0);
                let entry = |l: &ListLevels, a: Op| op(format!("{}{}", if now.as_ref() == Some(l) { "✓ " } else { "     " }, sample(l)), "", Action::Lists(a));
                let mut v: Vec<bar::Choice> = bullet_library().iter().enumerate().map(|(i, l)| entry(l, Op::Pick(false, i as u8))).collect();
                v.push(rule());
                v.extend(number_library().iter().enumerate().map(|(i, l)| entry(l, Op::Pick(true, i as u8))));
                v.push(rule());
                let o = |s: &str, a: Op| op(format!("     {}", crate::lang::tr(s)), "", Action::Lists(a));
                if now.is_some() {
                    v.push(o("Entrada sin número", Op::NoNumber));
                    v.push(o("Sin lista", Op::Remove));
                }
                v.extend([o("Lista a medida…", Op::Custom), o("Numerar los títulos…", Op::Chapters)]);
                self.open_menu(c[0], c[1] + c[3] + 1., v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn marks(b: &Bench) -> Vec<String> {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let mut o = vec![];
        document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| o.push(p.mark.as_ref().map(|m| m.text.clone()).unwrap_or_default()));
        o
    }
    fn writer(lines: &[&str]) -> Bench {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        for (i, t) in lines.iter().enumerate() {
            b.app.edit_word(|e, s| {
                let s = if i > 0 { e.split(s)? } else { s };
                e.write(s, t, &[])
            });
        }
        b.paint();
        b
    }

    #[test]
    fn samples() {
        let n = number_library();
        assert_eq!(sample(&n[0]), "1.   a.   i.");
        assert_eq!(sample(&n[4]), "1   1.1   1.1.1");
        assert_eq!(sample(&bullet_library()[0]), "•   ◦   ▪");
    }

    /// An item without a number inside a list: the next one goes on counting, and its text stays in line.
    #[test]
    fn an_item_without_number() {
        let mut b = writer(&["uno", "sigue", "dos"]);
        let of = |e: &document::edit::Editor| { let mut o = vec![]; document::paragraphs(&e.doc.sections[0].blocks, &mut |p| o.push(document::edit::TextPos { p: p.id, i: 0 })); o };
        b.app.edit_word(|e, _| Ok((of(e)[0], of(e)[2])));
        b.app.lists_op(Op::Pick(true, 0));
        assert_eq!(marks(&b), ["1.", "2.", "3."]);
        b.app.edit_word(|e, _| Ok((of(e)[1], of(e)[1])));
        b.app.lists_op(Op::NoNumber);
        assert_eq!(marks(&b), ["1.", "", "2."]);
        let left = |b: &Bench| { let Some(View::Word(v)) = b.app.view() else { panic!() }; let mut o = vec![]; document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| o.push(p.prop.left)); o };
        let l = left(&b);
        assert!(l[0] > 0. && l[0] == l[1] && l[1] == l[2], "{l:?}");
        b.app.make(Action::Undo);
        assert_eq!(marks(&b), ["1.", "2.", "3."]);
    }

    /// LibreOffice puts its headings in a list whose marker is nothing: they are not bullets.
    #[test]
    fn a_list_without_marker_is_not_shown_as_bullets() {
        let mut b = writer(&["uno"]);
        b.action(Action::Lists(Op::Menu));
        b.action(Action::Lists(Op::Pick(true, 1)));
        let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
        let bytes = v.with_editor_mut(|e| e.bytes().unwrap()).unwrap();
        let dir = testdir::TempDir::new("list-marker");
        let mut list = |level: &str| {
            let mut q = ooxml::Package::from_bytes(bytes.clone()).unwrap();
            let x = String::from_utf8(q.part("word/numbering.xml").unwrap()).unwrap();
            assert!(x.contains("w:val=\"%1)\""), "{x}");
            q.set("word/numbering.xml", x.replace("w:val=\"%1)\"", level).into_bytes());
            let name = format!("{}.docx", level.len());
            std::fs::write(dir.join(&name), q.write().unwrap()).unwrap();
            b.app.open(dir.join(&name));
            b.wait();
            b.app.prepare_word().unwrap();
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            v.appearance().list
        };
        assert_eq!([list("w:val=\"%1)\""), list("w:val=\"-\""), list("w:val=\"\"")], [2, 1, 0]);
    }

    #[test]
    fn library_and_made_to_measure() {
        let mut b = writer(&["uno", "dos"]);
        b.key(Key::Char('a'), true);
        b.action(Action::Lists(Op::Menu));
        b.action(Action::Lists(Op::Pick(true, 1)));
        assert_eq!(marks(&b), ["1)", "2)"]);
        b.app.make(Action::Lists(Op::Custom));
        b.paint();
        let d = b.app.dialog.as_mut().expect("the dialog");
        d.set(dialog::LIST_BEFORE, "Art. ");
        d.set(dialog::LIST_START, "5");
        d.set(dialog::LIST_FONT, "Liberation Mono");
        b.paint();
        use dialog::Act;
        for x in [Act::Toggle(dialog::LIST_BOLD), Act::Color(dialog::LIST_COLOR, Some(0xC00000)), Act::Choose(dialog::LIST_FOLLOW, 1)] {
            b.app.make(Action::Dialog(x));
        }
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        assert_eq!(marks(&b), ["Art. 5)", "Art. 6)"]);
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let e = v.editor().unwrap();
        let m = e.paragraph(e.start().p).unwrap().mark.clone().unwrap();
        assert_eq!((m.prop.bold, m.prop.color, m.tab, m.space, &*m.prop.font), (true, Some(0xC00000), false, true, "Liberation Mono"));
    }

    #[test]
    fn numbered_headings_from_the_dialog() {
        let mut b = writer(&["uno", "dos"]);
        b.key(Key::Char('a'), true);
        let i = {
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            v.styles().iter().position(|s| s == "Título 2").unwrap()
        };
        b.app.make(Action::Style(i as u16));
        b.app.make(Action::Lists(Op::Chapters));
        b.paint();
        b.key(Key::Enter, false);
        assert_eq!(marks(&b), ["1.1", "1.2"]);
        b.app.make(Action::Lists(Op::Chapters));
        b.paint();
        // Without the check mark they go away.
        b.app.make(Action::Dialog(dialog::Act::Toggle(dialog::LIST_ON)));
        b.key(Key::Enter, false);
        assert_eq!(marks(&b), ["", ""]);
    }
}
