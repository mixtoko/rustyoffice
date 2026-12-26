//! Hyperlinks in the text of slides and drawings, as RustyWriter has them: Ctrl+Alt+K (as in
//! RustyCalc and LibreOffice in Spanish, where Ctrl+K is italic) or the context menu to insert
//! or edit one, and entries to open it (web and mail only) or take it
//! away. With nothing chosen, the link under the cursor is the one edited.
use super::super::dialog::{Content, Control, Dialog};
use super::*;
use super::super::impress::action::{Target, ADDRESS, TIP};
use super::super::dialog::Act;
use presentation::edit::BodyPos;
use presentation::ClickAction;

struct LinkDialog {
    /// `None`: in a new box.
    shape: Option<u32>,
    from: BodyPos,
    until: BodyPos,
    /// Nothing chosen and no link there: the text is written too.
    new: bool,
    target: Target,
}

impl App {
    /// The text being written in a slide or drawing: slide, shape, body and chosen stretch.
    fn text_in_slide(&mut self) -> Option<(usize, u32, u32, BodyPos, BodyPos)> {
        let v = self.slides()?;
        let t = v.text.as_ref()?;
        Some((v.current, t.shape, t.body, t.cur.min(t.anchor), t.cur.max(t.anchor)))
    }
    /// The link at the cursor (or around what is chosen): address and stretch.
    fn slide_link(&mut self) -> Option<(ClickAction, BodyPos, BodyPos)> {
        let (i, _, body, a, _) = self.text_in_slide()?;
        if body == 0 {
            return None;
        }
        self.slides()?.editor.as_mut()?.link_range(i, body, a)
    }
    /// The address of the link, if it is not to a slide.
    pub(in crate::ui) fn slide_link_address(&mut self) -> Option<String> {
        match self.slide_link()?.0 {
            ClickAction::Web(d) => Some(d.strip_prefix("mailto:").map_or(d.clone(), String::from)),
            ClickAction::File(f) => Some(f),
            _ => None,
        }
    }
    pub(in crate::ui) fn open_slide_link(&mut self) {
        let Some((i, shape, body, a, b)) = self.text_in_slide() else {
            return self.link_apart();
        };
        let current = self.slide_link();
        let (from, until, target) = match current {
            Some((d, x, y)) if a == b => (x, y, Some(d)),
            Some((d, _, _)) => (a, b, Some(d)),
            None => (a, b, None),
        };
        let new = from == until;
        let text = if new || body == 0 { String::new() } else { self.slides().and_then(|v| v.editor.as_mut()).map(|e| e.text_between(i, body, from, until)).unwrap_or_default() };
        let tip = self.slides().and_then(|v| v.editor.as_mut()).filter(|_| target.is_some() && body != 0).and_then(|e| e.link_tip(i, body, from)).unwrap_or_default();
        let Some(v) = self.slides() else { return };
        let (target, address) = Target::new(v, target.as_ref(), false);
        let target = target.beside(self.tabs.get(self.current));
        // Where it leads is what has to be said: without a text, the address is read.
        self.open_dialog(Box::new(LinkDialog { shape: Some(shape), from, until, new, target }), vec![(1, text), (ADDRESS, address), (TIP, tip)], ADDRESS);
    }
    /// With no text being written: what a click on the chosen object does or, with nothing chosen,
    /// a link in a box of its own.
    fn link_apart(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        if self.in_outline() || self.slides().is_none_or(|v| v.notes_field.is_some()) {
            return self.notify("Para poner un enlace, elige un sitio de la diapositiva");
        }
        if !self.affected().is_empty() {
            return self.open_click_action();
        }
        let Some(v) = self.slides() else { return };
        let (target, address) = Target::new(v, None, false);
        let target = target.beside(self.tabs.get(self.current));
        let at = BodyPos::default();
        self.open_dialog(Box::new(LinkDialog { shape: None, from: at, until: at, new: true, target }), vec![(1, String::new()), (ADDRESS, address), (TIP, String::new())], ADDRESS);
    }
    pub(in crate::ui) fn go_to_slide_link(&mut self) -> Option<WindowCommand> {
        let (d, _, _) = self.slide_link()?;
        match d {
            ClickAction::Web(d) if ooxml::is_safe_link(&d) => return Some(WindowCommand::OpenExternal(d)),
            ClickAction::Slide(k) => {
                if let Err(e) = self.slides()?.go_to(k) {
                    self.notify(e);
                }
            }
            ClickAction::File(f) => self.ask_file_link(&f),
            ClickAction::Jump(_) => self.notify("Este enlace funciona mientras se presenta"),
            _ => self.notify("Este enlace no se abre por seguridad"),
        }
        None
    }
    pub(in crate::ui) fn remove_slide_link(&mut self) {
        let (a, b) = match (self.text_in_slide(), self.slide_link()) {
            (Some((_, _, _, a, b)), _) if a != b => (a, b),
            (_, Some((_, a, b))) => (a, b),
            _ => return,
        };
        self.in_text(|e, i, t| e.link(i, t.shape, t.body, a, b, None).map(|c| (c, t.cur)));
    }
    /// Entries for the context menu of a text being written.
    pub(in crate::ui) fn slide_link_menu(&mut self) -> Vec<bar::Choice> {
        if self.text_in_slide().is_none() {
            return vec![];
        }
        let mut v = vec![bar::rule(), bar::op("Hipervínculo…", "Ctrl+Alt+K", Action::Herr(Hr::Link))];
        if self.slide_link().is_some() {
            v.extend([bar::op("Abrir hipervínculo", "", Action::Herr(Hr::OpenLink))]);
            if self.slide_link_address().is_some() {
                v.push(bar::op("Copiar la dirección del enlace", "", Action::Herr(Hr::CopyLink)));
            }
            v.extend([bar::op("Quitar hipervínculo", "", Action::Herr(Hr::RemoveLink))]);
        }
        v
    }
    /// Ctrl+Alt+K while writing in a slide or drawing, or in a text document.
    pub(in crate::ui) fn link_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        if let Some(r) = self.object_key(k, m) {
            return Some(r);
        }
        if k != Key::Char('k') || !m.ctrl || !m.alt || m.shift || self.dialog.is_some() || self.menu.is_some() || self.writer.dialog.is_some() {
            return None;
        }
        if matches!(self.view(), Some(View::Word(v)) if v.editor().is_some()) {
            return Some(self.make(Action::Writer(super::super::writer::Extra::Link)));
        }
        self.slides()?;
        self.open_slide_link();
        Some(None)
    }
}

impl Content for LinkDialog {
    fn title(&self) -> String {
        crate::lang::tr("Hipervínculo").to_string()
    }
    fn width(&self) -> f32 {
        480.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Column(90., vec![vec![Control::Label(s.to_string())]]);
        let mut f = vec![];
        if self.new {
            f.push(vec![tag("Texto"), Control::TextField { id: 1, width: 350. }]);
        }
        f.extend(self.target.rows());
        if self.target.is_web() {
            f.push(vec![Control::Muted(crate::lang::tr("Una página web o un correo. Sin dirección se quita el enlace.").to_string())]);
        }
        f
    }
    fn touch(&mut self, app: &mut App, _: &mut Dialog, a: Act) {
        self.target.touch(app, a);
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        self.target.receive(d, x);
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let target = self.target.value(d)?;
        let (shape, from, until) = (self.shape, self.from, self.until);
        let tip = d.text(TIP).to_string();
        if self.new {
            let Some(target) = target else {
                // What was written is not lost without a word.
                if d.text(1).trim().is_empty() {
                    return Ok(());
                }
                d.focus = ADDRESS;
                return Err(crate::lang::tr("Falta la dirección del enlace").to_string());
            };
            let t: String = d.text(1).chars().filter(|c| !c.is_control()).take(2000).collect();
            let t = if t.trim().is_empty() {
                match &target {
                    ClickAction::Web(u) | ClickAction::File(u) => u.clone(),
                    ClickAction::Slide(k) => trf!("Diapositiva {}", k + 1),
                    ClickAction::Jump(k) => crate::lang::tr(presentation::JUMPS[*k].1).to_string(),
                }
            } else {
                t
            };
            let Some(shape) = shape else {
                // Nowhere to put it: a box of its own.
                let made = app.with_slides(|v, _| {
                    let (i, (w, h)) = (v.current, v.sizes());
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let id = e.group(|e| {
                        let id = e.insert_text_box(i, [w * 0.3, h * 0.42, w * 0.4, h * 0.1])?;
                        let (body, end) = e.write(i, id, 0, from, from, &t, &[])?;
                        e.link_and_tip(i, id, body, from, end, Some(&target), Some(&tip))?;
                        Ok(id)
                    })?;
                    v.sel = vec![id];
                    Ok(())
                });
                return made.ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default());
            };
            app.in_text(|e, i, x| {
                if x.shape != shape {
                    return Err("el texto ya no está".into());
                }
                e.group(|e| {
                    let (c, end) = e.write(i, shape, x.body, from, from, &t, &[])?;
                    Ok((e.link_and_tip(i, shape, c, from, end, Some(&target), Some(&tip))?, end))
                })
            });
        } else if let Some(shape) = shape {
            app.in_text(|e, i, x| e.link_and_tip(i, shape, x.body, from, until, target.as_ref(), Some(&tip)).map(|c| (c, until)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::super::super::impress::action::address;
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(address(" ejemplo.org "), "https://ejemplo.org");
        assert_eq!(address("ana@ejemplo.org"), "mailto:ana@ejemplo.org");
        assert_eq!(address("https://a.b"), "https://a.b");
        assert_eq!(address("file:///etc/passwd"), "file:///etc/passwd");
        assert!(!ooxml::is_safe_link(&address("file:///etc/passwd")));
    }

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }

    /// Nothing chosen: the text and the address go in a box of their own.
    #[test]
    fn with_nothing_chosen() {
        for drawing in [false, true] {
            let mut b = Bench::new();
            if drawing { b.app.new_drawing() } else { b.app.new_presentation() }
            b.paint();
            let before = b.app.slides().unwrap().shapes().len();
            b.app.key(Key::Char('k'), Mods { ctrl: true, alt: true, ..Default::default() }, Some("k"));
            b.paint();
            let d = b.app.dialog.as_mut().expect("asks");
            // What is typed at once is where it leads, as in the texts.
            assert_eq!(d.focus, ADDRESS);
            d.set(1, "La web");
            d.set(ADDRESS, "ejemplo.org");
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.is_none());
            b.paint();
            let v = b.app.slides().unwrap();
            assert_eq!((v.shapes().len(), v.sel.len()), (before + 1, 1));
            let (i, id) = (v.current, v.sel[0]);
            let body = v.shape(id).unwrap().text.as_ref().unwrap().body;
            let l = v.editor.as_mut().unwrap().link_range(i, body, BodyPos::default()).map(|l| l.0);
            assert_eq!(l, Some(ClickAction::Web("https://ejemplo.org".into())));
            // With the box chosen, it is what a click on it does; undone, it goes away at once.
            b.app.make(Action::Herr(Hr::Link));
            assert!(b.app.dialog.take().is_some_and(|d| d.text(1).is_empty()));
            b.app.make(Action::Undo);
            b.paint();
            assert_eq!(b.app.slides().unwrap().shapes().len(), before);
        }
    }
    #[test]
    fn on_a_slide() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        // Into the title, as a click would.
        let (id, body) = {
            let v = b.app.slides().unwrap();
            let f = v.shapes().iter().find(|f| f.text.is_some()).unwrap();
            (f.id, f.text.as_ref().unwrap().body)
        };
        b.app.slides().unwrap().text = Some(super::super::super::impress::InText { shape: id, body, cur: BodyPos::default(), anchor: BodyPos::default(), pending: vec![], x: None });
        // Ctrl+Alt+K with nothing chosen: text and address.
        let ctrl = Mods { ctrl: true, alt: true, ..Default::default() };
        b.app.key(Key::Char('k'), ctrl, Some("k"));
        b.paint();
        assert!(b.app.dialog.is_some());
        // The text first, over the kind of target.
        let back = Mods { shift: true, ..Default::default() };
        b.app.key(Key::Tab, back, None);
        b.app.key(Key::Tab, back, None);
        b.paint();
        write(&mut b, "La web");
        // Without an address it says so, and it goes on there.
        b.app.key(Key::Enter, Mods::default(), None);
        b.paint();
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
        write(&mut b, "ejemplo.org");
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(b.app.dialog.is_none());
        // The cursor is at its end: the menu offers to open and remove it.
        let m: Vec<String> = b.app.slide_link_menu().into_iter().map(|o| o.text).collect();
        assert!(m.contains(&"Abrir hipervínculo".to_string()), "{m:?}");
        assert_eq!(b.app.go_to_slide_link(), Some(WindowCommand::OpenExternal("https://ejemplo.org".into())));
        // Editing it keeps the text; removing it leaves the text alone.
        b.app.open_slide_link();
        b.paint();
        assert_eq!(b.app.dialog.as_ref().map(|d| d.text(2).to_string()).as_deref(), Some("https://ejemplo.org"));
        // What is read under the pointer, put and taken away.
        for t in ["Our page", ""] {
            b.app.dialog.as_mut().unwrap().set(TIP, t);
            b.app.key(Key::Enter, Mods::default(), None);
            b.app.open_slide_link();
            b.paint();
            assert_eq!(b.app.dialog.as_ref().map(|d| d.text(TIP)), Some(t));
        }
        b.app.key(Key::Esc, Mods::default(), None);
        b.app.make(Action::Herr(Hr::RemoveLink));
        assert_eq!(b.app.go_to_slide_link(), None);
        let (i, body) = (b.app.slides().unwrap().current, b.app.slides().unwrap().text.as_ref().unwrap().body);
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        assert_eq!(e.logical(i, body, 0), "La web");
        // Files and programs are not links.
        b.app.open_slide_link();
        b.paint();
        b.app.key(Key::Tab, Mods::default(), None);
        b.app.key(Key::Tab, Mods::default(), None);
        b.paint();
        write(&mut b, "file:///etc/passwd");
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(b.app.dialog.is_some(), "refused");
    }

    #[test]
    fn same_shortcut_in_texts() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        write(&mut b, "Hola");
        b.app.key(Key::Char('k'), Mods { ctrl: true, alt: true, ..Default::default() }, Some("k"));
        assert!(b.app.dialog.is_some(), "Writer's own hyperlink dialog");
        // Ctrl+K alone is still italic.
        b.app.key(Key::Esc, Mods::default(), None);
        assert_eq!(b.app.link_key(Key::Char('k'), Mods { ctrl: true, ..Default::default() }), None);
    }
}
