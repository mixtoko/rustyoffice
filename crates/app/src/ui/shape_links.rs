//! Links in the text of the shapes over the cells: to put them, to change them and to follow them.
use super::dialog::{Act, Content, Control, Dialog, Open};
use super::*;
use super::tools::Hr;
use crate::file_link::seen;
use ooxml::text_edit::BodyPos;

const TEXT: u8 = 1;
const ADDRESS: u8 = 2;
const TIP: u8 = 3;
const REMOVE: u8 = 20;

struct ShapeLink {
    from: BodyPos,
    until: BodyPos,
    /// There is already one.
    there: bool,
}

impl App {
    /// The orders of the links while the text of a shape is being written. `None` if it is another one.
    pub(super) fn shape_link_order(&mut self, a: Action) -> Option<Option<WindowCommand>> {
        let is = |x| a == Action::Herr(x);
        let open = matches!(a, Action::Dialog(Act::Open(Open::Link)));
        if !(open || is(Hr::OpenLink) || is(Hr::RemoveLink) || is(Hr::CopyLink)) || !self.writes_in_shape() {
            return None;
        }
        if open {
            self.open_shape_link();
            return Some(None);
        }
        let v = self.sheet_view()?;
        let Some((to, _, a, b)) = v.writing.as_ref()?.link() else { return Some(None) };
        if is(Hr::CopyLink) {
            return Some(Some(WindowCommand::Copy(to.strip_prefix("mailto:").unwrap_or(&to).to_string())));
        }
        if is(Hr::OpenLink) {
            return Some(self.follow_from_shape(&to));
        }
        self.on_writing(|w| {
            let (from, until) = w.range();
            let (a, b) = if from == until { (a, b) } else { (from, until) };
            w.set_link(a, b, None, "");
        });
        Some(None)
    }
    fn open_shape_link(&mut self) {
        let Some(w) = self.sheet_view().and_then(|v| v.writing.as_deref()) else { return };
        let (from, until) = w.range();
        let now = w.link();
        let (from, until) = match &now {
            Some((_, _, a, b)) if from == until => (*a, *b),
            _ => (from, until),
        };
        let there = now.is_some();
        let (to, tip) = now.map_or_else(Default::default, |l| (seen(&l.0), l.1));
        let focus = if from == until { TEXT } else { ADDRESS };
        self.open_dialog(Box::new(ShapeLink { from, until, there }), vec![(TEXT, String::new()), (ADDRESS, to), (TIP, tip)], focus);
    }
    /// Follows one: to a place of the workbook the text is left first.
    pub(super) fn follow_from_shape(&mut self, to: &str) -> Option<WindowCommand> {
        if to.starts_with('#') {
            if self.leave_shape_text() {
                self.sheet_view()?.go_to_reference(to);
            }
            return None;
        }
        self.follow_link(to.to_string())
    }
    /// A press with Ctrl on the link of a shape. `None` if there is not one there.
    pub(super) fn shape_link_press(&mut self, a: Option<Action>, m: Mods, x: f32, y: f32, times: u32) -> Option<Option<WindowCommand>> {
        if a.is_some() || !m.ctrl || m.shift || m.alt || times > 1 || self.menu.is_some() || self.dialog.is_some() || self.prompt.is_some() || !inside(self.content, x, y) {
            return None;
        }
        let Some(View::Sheet(v)) = self.view() else { return None };
        let to = v.shape_link_at(self.sheet_x(x, y), y)?.target.clone();
        Some(self.follow_from_shape(&to))
    }
    /// The entries of the menu of the text.
    pub(super) fn shape_link_menu(&mut self) -> Vec<bar::Choice> {
        let there = self.sheet_view().and_then(|v| v.writing.as_ref()?.link()).is_some();
        let open = Action::Dialog(Act::Open(Open::Link));
        if !there {
            return vec![rule(), op("Insertar hipervínculo…", "Ctrl+Alt+K", open)];
        }
        vec![rule(), op("Editar hipervínculo…", "Ctrl+Alt+K", open), op("Abrir hipervínculo", "", Action::Herr(Hr::OpenLink)), op("Copiar la dirección del enlace", "", Action::Herr(Hr::CopyLink)), op("Quitar hipervínculo", "", Action::Herr(Hr::RemoveLink))]
    }
}

impl Content for ShapeLink {
    fn title(&self) -> String {
        crate::lang::tr("Hipervínculo").to_string()
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let row = |s: &str, id| vec![Control::Label(s.into()), Control::TextField { id, width: 360. }];
        let mut v = vec![];
        if self.from == self.until {
            v.push(row("Texto", TEXT));
        }
        v.extend([row("Dirección", ADDRESS), row("Ayuda al pasar el ratón", TIP)]);
        v.push(vec![Control::Muted("Una web (https://…), un correo (ana@…), un archivo o un sitio del libro (#Hoja2!A1).".into())]);
        v.push(vec![Control::Muted("En la hoja se abre con Ctrl+clic.".into())]);
        if self.there {
            v.push(vec![Control::Button { id: REMOVE, text: "Quitar el hipervínculo".into() }]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        if a == Act::Button(REMOVE) {
            app.on_writing(|w| w.set_link(self.from, self.until, None, ""));
            d.close = true;
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        // One to a file, that was already there, can stay.
        let to = d.text(ADDRESS).trim().to_string();
        let now = app.sheet_view().and_then(|v| v.writing.as_ref()?.link()).filter(|_| self.there).map(|l| l.0.to_string());
        let to = match now.filter(|l| seen(l).trim() == to) {
            Some(now) => now,
            None => app.link_target(&to)?,
        };
        let tip: String = d.text(TIP).trim().chars().filter(|c| !c.is_control()).take(255).collect();
        let said: String = d.text(TEXT).chars().filter(|c| !c.is_control()).take(2000).collect();
        let (from, mut until) = (self.from, self.until);
        app.on_writing(|w| {
            if from == until {
                let said = if said.trim().is_empty() { seen(to.trim_start_matches("mailto:")) } else { said };
                w.write_over(from, from, &said);
                until = w.cur;
            }
            w.set_link(from, until, Some(&to), &tip);
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::sheet_text_tests::{click, middle, sheet, types, view};
    use super::*;
    use super::super::tests::Bench;
    use ::spreadsheet::objects_many::Item;

    fn link(b: &mut Bench, text: &str, to: &str) {
        b.app.key(Key::Char('k'), Mods { ctrl: true, alt: true, ..Default::default() }, None);
        let d = b.app.dialog.as_mut().expect("the dialog");
        d.set(TEXT, text);
        d.set(ADDRESS, to);
        b.app.key(Key::Enter, Mods::default(), None);
        b.paint();
    }
    fn at_link(b: &mut Bench) -> (f32, f32) {
        let v = view(b);
        let c = v.letters.links.last().expect("a link").corners;
        let p = ((c[0].0 + c[2].0) / 2., (c[0].1 + c[2].1) / 2.);
        (if v.rtl() { v.mirror_x(p.0) } else { p.0 }, p.1)
    }
    fn ctrl_click(b: &mut Bench, p: (f32, f32)) -> Option<WindowCommand> {
        b.app.move_to(p.0, p.1);
        let ctrl = Mods { ctrl: true, ..Default::default() };
        let r = b.app.press(p.0, p.1, ctrl, 1);
        r.or(b.app.release(p.0, p.1))
    }

    #[test]
    fn put_followed_and_kept() {
        for rtl in [false, true] {
            let mut b = sheet(&["See ", "Other"]);
            b.app.edit(|e, v| {
                e.right_to_left(&mut v.workbook, 0, rtl)?;
                e.turn_shape(&mut v.workbook, 0, 0, 30.)
            });
            b.paint();
            let p = middle(&mut b, 0);
            let p = (if rtl { view(&mut b).mirror_x(p.0) } else { p.0 }, p.1);
            click(&mut b, p, 2);
            assert!(view(&mut b).is_writing(), "{rtl}");
            b.app.key(Key::End, Mods { ctrl: true, ..Default::default() }, None);
            link(&mut b, "our page", "www.example.org");
            assert!(b.app.dialog.is_none() && view(&mut b).is_writing());
            types(&mut b, " now");
            b.paint();
            let web = || Some(WindowCommand::OpenExternal("https://www.example.org".into()));
            let p = at_link(&mut b);
            assert_eq!(ctrl_click(&mut b, p), web(), "while it is written");
            b.app.key(Key::Esc, Mods::default(), None);
            b.paint();
            assert_eq!(b.app.move_to(p.0, p.1).1, Cursor::Hand);
            assert_eq!((ctrl_click(&mut b, p), b.app.target.as_deref()), (web(), Some("https://www.example.org")), "{rtl}");
            // Copied with its shape, saved and undone.
            b.app.edit(|e, v| e.duplicate_items(&mut v.workbook, 0, &[Item::Object(0)], (0., 200.)).map(|_| ()));
            b.paint();
            assert_eq!(view(&mut b).letters.links.len(), 2);
            let l = view(&mut b).workbook.clone();
            let q = b.app.tabs[b.app.current].editor.as_mut().unwrap().bytes(&l).unwrap();
            testdir::package::check("links of shapes", &q);
        }
    }
    /// What is typed over a link that was chosen is all in the link, also after a correction and going back.
    #[test]
    fn typed_over() {
        let ctrl = Mods { ctrl: true, ..Default::default() };
        for (typed, whole) in [("Tienda nueva", "Tienda nueva"), ("ab (c) si", "ab © si"), ("ab\u{8}cd ef", "acd ef")] {
            let mut b = sheet(&["", "Other"]);
            b.app.spell.autocorrect = true;
            let p = middle(&mut b, 0);
            click(&mut b, p, 2);
            link(&mut b, "web", "www.example.org");
            b.app.key(Key::Char('a'), ctrl, None);
            for c in typed.chars() {
                if c == '\u{8}' {
                    b.app.key(Key::Backspace, Mods::default(), None);
                } else {
                    types(&mut b, &c.to_string());
                }
                b.paint();
            }
            let w = view(&mut b).writing.as_ref().unwrap();
            let v: Vec<(String, bool)> = w.body().elems().filter(|e| e.is("p")).flat_map(|p| p.elems()).filter(|r| r.is("r")).map(|r| (r.child("t").map(|t| t.text()).unwrap_or_default(), r.child("rPr").and_then(|p| p.child("hlinkClick")).is_some())).collect();
            assert!(v.iter().all(|r| r.1), "{v:?}");
            assert_eq!(v.iter().map(|r| r.0.as_str()).collect::<String>().to_lowercase(), whole.to_lowercase());
            // Going somewhere else ends it.
            b.app.key(Key::Home, ctrl, None);
            b.app.key(Key::End, ctrl, None);
            types(&mut b, "z");
            assert!(view(&mut b).writing.as_ref().unwrap().link().is_none_or(|l| l.3.i <= whole.len()));
        }
    }
    /// To another sheet, from the text of another shape and taken away.
    #[test]
    fn to_a_cell_copied_and_removed() {
        let mut b = sheet(&["", "Other"]);
        let p = middle(&mut b, 0);
        click(&mut b, p, 2);
        link(&mut b, "", "#Hoja1!C9");
        let ctrl = Mods { ctrl: true, ..Default::default() };
        b.app.key(Key::Char('a'), ctrl, None);
        let Some(WindowCommand::Copy(said)) = b.app.make(Action::Copy) else { panic!("copied") };
        assert_eq!(said, "#Hoja1!C9");
        let p = middle(&mut b, 1);
        click(&mut b, p, 1);
        click(&mut b, p, 2);
        b.app.key(Key::End, ctrl, None);
        b.app.paste_in_shape(&said, false);
        b.paint();
        assert_eq!(view(&mut b).writing.as_ref().unwrap().link().map(|l| l.0.to_string()).as_deref(), Some("#Hoja1!C9"));
        b.app.key(Key::Esc, Mods::default(), None);
        b.paint();
        let seen = |b: &mut Bench| view(b).letters.links.len();
        assert_eq!(seen(&mut b), 2);
        let p = at_link(&mut b);
        assert_eq!(ctrl_click(&mut b, p), None);
        assert_eq!(view(&mut b).moving_cell(), (8, 2));
        // Away from the second.
        let p = middle(&mut b, 1);
        click(&mut b, p, 1);
        click(&mut b, p, 2);
        b.app.key(Key::End, ctrl, None);
        b.app.make(Action::Herr(Hr::RemoveLink));
        b.app.key(Key::Esc, Mods::default(), None);
        b.paint();
        assert_eq!(seen(&mut b), 1);
        b.key(Key::Char('z'), true);
        b.paint();
        assert_eq!(seen(&mut b), 2);
    }
    /// A workbook with two shapes whose links are of all of them: `to`, and what else each one says.
    fn leading(to: [&str; 2], more: &str, change: impl FnOnce(&mut ::spreadsheet::edit::Editor, &mut ::spreadsheet::Workbook)) -> Bench {
        const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let mut b = sheet(&["", ""]);
        b.app.edit(|e, v| {
            change(e, &mut v.workbook);
            Ok(())
        });
        let l = view(&mut b).workbook.clone();
        let mut q = ooxml::Package::from_bytes(b.app.tabs[b.app.current].editor.as_mut().unwrap().bytes(&l).unwrap()).unwrap();
        let drawing = "xl/drawings/drawing1.xml";
        let mut t = ooxml::tree::Tree::read(&q.part(drawing).unwrap()).unwrap();
        let (mut n, ids) = (0, to.map(|to| {
            let id = ooxml::parts::add_relationship(&mut q, drawing, "PLACE", "hyperlink").unwrap();
            let rels = ooxml::parts::rels_path(drawing);
            let mode = if to.starts_with('#') { "" } else { " TargetMode=\"External\"" };
            let x = String::from_utf8(q.part(&rels).unwrap()).unwrap();
            let k = x.find(&format!("Id=\"{id}\"")).unwrap();
            let end = k + x[k..].find("/>").unwrap();
            q.set(&rels, format!("{}<Relationship Id=\"{id}\" Type=\"{REL}/hyperlink\" Target=\"{}\"{mode}/>{}", &x[..x[..k].rfind('<').unwrap()], ooxml::tree::escape(to), &x[end + 2..]).into_bytes());
            id
        }));
        let links = ids.map(|id| t.from_text(&format!("<a:hlinkClick xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{REL}\" r:id=\"{id}\" tooltip=\"see it\"{more}/>")));
        t.root.walk_mut(&mut |e| if e.is("nvSpPr") {
            if let Some(h) = links.get(n) {
                e.child_mut("cNvPr").unwrap().children.push(ooxml::tree::Child::E(h.clone()));
            }
            n += 1;
        });
        q.set(drawing, t.write());
        let d = testdir::TempDir::new("links-of-shapes");
        let p = d.path().join("a.xlsx");
        std::fs::write(&p, q.write().unwrap()).unwrap();
        let mut b = Bench::new();
        b.app.open(p);
        b.wait();
        b.paint();
        b
    }
    fn over(b: &mut Bench, k: usize) -> (f32, f32) {
        let p = middle(b, k);
        let v = view(b);
        (if v.rtl() { v.mirror_x(p.0) } else { p.0 }, p.1)
    }
    /// The link of a whole shape, straight or turned, from left to right or not, also in a group.
    #[test]
    fn of_a_whole_shape() {
        let web = || Some(WindowCommand::OpenExternal("https://www.example.org/a".into()));
        for rtl in [false, true] {
            for group in [false, true] {
                let mut b = leading(["https://www.example.org/a", "#Hoja1!C9"], "", |e, l| {
                    e.right_to_left(l, 0, rtl).unwrap();
                    e.turn_shape(l, 0, 0, 30.).unwrap();
                    if group {
                        e.group_items(l, 0, &[0, 1]).unwrap();
                    }
                });
                let why = format!("rtl {rtl}, group {group}");
                let (first, second) = if group {
                    // What is in a group is not turned over with the sheet.
                    let g = over(&mut b, 0);
                    let w = view(&mut b).object_boxes(0).next().unwrap().0[2] * 0.4;
                    ((g.0 - w, g.1), (g.0 + w, g.1))
                } else {
                    (over(&mut b, 0), over(&mut b, 1))
                };
                assert_eq!(b.app.move_to(first.0, first.1).1, Cursor::Hand, "{why}");
                assert_eq!((b.app.target.as_deref(), b.app.comment.as_ref().map(|c| c.0.as_str())), (Some("https://www.example.org/a"), Some("see it")), "{why}");
                assert_eq!(ctrl_click(&mut b, first), web(), "{why}");
                assert!(b.app.picks().is_empty(), "{why}: nothing is chosen");
                // Without Ctrl it is chosen, and stays so when it is followed.
                click(&mut b, first, 1);
                assert_eq!(b.app.picks(), [Item::Object(0)], "{why}");
                assert_eq!((ctrl_click(&mut b, first), b.app.picks()), (web(), vec![Item::Object(0)]), "{why}");
                view(&mut b).pick(vec![]);
                assert_eq!(ctrl_click(&mut b, second), None);
                assert_eq!(view(&mut b).moving_cell(), (8, 2), "{why}");
            }
        }
    }
    /// Dragged with Ctrl it is copied, with its link, and what is in front of it hides it.
    #[test]
    fn copied_and_covered() {
        let mut b = leading(["https://www.example.org/a", "#Hoja1!C9"], "", |_, _| {});
        let p = over(&mut b, 0);
        let ctrl = Mods { ctrl: true, ..Default::default() };
        b.app.mods = ctrl;
        b.app.press(p.0, p.1, ctrl, 1);
        b.app.move_to(p.0 + 30., p.1 + 200.);
        assert_eq!(b.app.release(p.0 + 30., p.1 + 200.), None);
        b.app.mods = Mods::default();
        b.paint();
        assert_eq!(view(&mut b).workbook.sheets[0].objects.len(), 3);
        let q = over(&mut b, 2);
        assert_eq!(ctrl_click(&mut b, q), Some(WindowCommand::OpenExternal("https://www.example.org/a".into())));
        b.app.edit(|e, v| {
            let to = v.workbook.sheets[0].item_box(Item::Object(0)).unwrap();
            e.insert_shape(&mut v.workbook, 0, to, &::spreadsheet::shapes::Shape::new("rect")).map(|_| ())
        });
        b.paint();
        assert_eq!(ctrl_click(&mut b, p), None);
    }
    /// The same is refused as in a cell: nothing is opened that is not a web page or a mail, and a file is asked about.
    #[test]
    fn what_a_shape_cannot_open() {
        let mut b = leading(["javascript:alert(1)", "other.xlsx"], "", |_, _| {});
        let p = over(&mut b, 0);
        assert_eq!(ctrl_click(&mut b, p), None);
        assert!(b.app.dialog.is_none() && b.app.prompt.is_none());
        // The file is not there.
        let p = over(&mut b, 1);
        b.app.tabs[0].note = None;
        assert_eq!(ctrl_click(&mut b, p), None);
        assert!(b.app.tabs[0].note.is_some());
        // A link that runs something is not one.
        let mut b = leading(["https://www.example.org/a", "calc.exe"], " action=\"ppaction://program\"", |_, _| {});
        for k in 0..2 {
            let p = over(&mut b, k);
            assert!(view(&mut b).workbook.sheets[0].objects[k].content.link().is_none());
            assert_eq!(ctrl_click(&mut b, p), None);
        }
    }
}
