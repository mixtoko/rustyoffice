//! Links in the text of the shapes over the cells: to put them, to change them and to follow them.
use super::dialog::{Act, Content, Control, Dialog, Open};
use super::*;
use super::tools::Hr;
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
        let (to, tip) = now.map_or_else(Default::default, |l| (l.0.to_string(), l.1));
        let focus = if from == until { TEXT } else { ADDRESS };
        self.open_dialog(Box::new(ShapeLink { from, until, there }), vec![(TEXT, String::new()), (ADDRESS, to), (TIP, tip)], focus);
    }
    /// Follows one: to a place of the workbook the text is left first.
    fn follow_from_shape(&mut self, to: &str) -> Option<WindowCommand> {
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
        v.push(vec![Control::Muted("Una web (https://…), un correo (ana@…) o un sitio del libro (#Hoja2!A1).".into())]);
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
        let same = self.there && app.sheet_view().and_then(|v| v.writing.as_ref()?.link()).is_some_and(|l| *l.0 == *to);
        let to = if same { to } else { ::spreadsheet::links::is_valid_target(&to)? };
        let tip: String = d.text(TIP).trim().chars().filter(|c| !c.is_control()).take(255).collect();
        let said: String = d.text(TEXT).chars().filter(|c| !c.is_control()).take(2000).collect();
        let (from, mut until) = (self.from, self.until);
        app.on_writing(|w| {
            if from == until {
                let said = if said.trim().is_empty() { to.trim_start_matches("mailto:").to_string() } else { said };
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
}
