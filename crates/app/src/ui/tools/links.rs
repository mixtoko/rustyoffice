//! Hyperlinks in the text of slides and drawings, as RustyWriter has them: Ctrl+Alt+K (as in
//! RustyCalc and LibreOffice in Spanish, where Ctrl+K is italic) or the context menu to insert
//! or edit one, and entries to open it (web and mail only) or take it
//! away. With nothing chosen, the link under the cursor is the one edited.
use super::super::dialog::{Content, Control, Dialog};
use super::*;
use presentation::edit::BodyPos;

struct LinkDialog {
    shape: u32,
    from: BodyPos,
    until: BodyPos,
    /// Nothing chosen and no link there: the text is written too.
    new: bool,
}

/// What the user typed, as an address: `sample.org` is a web page, `ana@sample.org` a mail.
fn address(s: &str) -> String {
    let s = s.trim();
    let l = s.to_lowercase();
    if s.is_empty() || l.contains(':') || s.contains(char::is_whitespace) {
        return s.to_string();
    }
    if s.contains('@') {
        format!("mailto:{s}")
    } else if s.contains('.') {
        format!("https://{s}")
    } else {
        s.to_string()
    }
}

impl App {
    /// The text being written in a slide or drawing: slide, shape, body and chosen stretch.
    fn text_in_slide(&mut self) -> Option<(usize, u32, u32, BodyPos, BodyPos)> {
        let v = self.slides()?;
        let t = v.text.as_ref()?;
        Some((v.current, t.shape, t.body, t.cur.min(t.anchor), t.cur.max(t.anchor)))
    }
    /// The link at the cursor (or around what is chosen): address and stretch.
    fn slide_link(&mut self) -> Option<(String, BodyPos, BodyPos)> {
        let (i, _, body, a, _) = self.text_in_slide()?;
        if body == 0 {
            return None;
        }
        self.slides()?.editor.as_mut()?.link_range(i, body, a)
    }
    pub(in crate::ui) fn open_slide_link(&mut self) {
        let Some((i, shape, body, a, b)) = self.text_in_slide() else {
            return self.notify("Para poner un enlace, escribe o elige texto dentro de un cuadro");
        };
        let current = self.slide_link();
        let (from, until, target) = match current {
            Some((d, x, y)) if a == b => (x, y, d),
            Some((d, _, _)) => (a, b, d),
            None => (a, b, String::new()),
        };
        let new = from == until;
        let text = if new || body == 0 { String::new() } else { self.slides().and_then(|v| v.editor.as_mut()).map(|e| e.text_between(i, body, from, until)).unwrap_or_default() };
        let fields = vec![(1, text), (2, target)];
        self.open_dialog(Box::new(LinkDialog { shape, from, until, new }), fields, if new { 1 } else { 2 });
    }
    pub(in crate::ui) fn go_to_slide_link(&mut self) -> Option<WindowCommand> {
        let (d, _, _) = self.slide_link()?;
        if ooxml::is_safe_link(&d) {
            return Some(WindowCommand::OpenExternal(d));
        }
        self.notify("Este enlace no se abre por seguridad");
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
            v.extend([bar::op("Abrir hipervínculo", "", Action::Herr(Hr::OpenLink)), bar::op("Quitar hipervínculo", "", Action::Herr(Hr::RemoveLink))]);
        }
        v
    }
    /// Ctrl+Alt+K while writing in a slide or drawing, or in a text document.
    pub(in crate::ui) fn link_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        if k != Key::Char('k') || !m.ctrl || !m.alt || m.shift || self.dialog.is_some() || self.menu.is_some() || self.writer.dialog.is_some() {
            return None;
        }
        if matches!(self.view(), Some(View::Word(v)) if v.editor().is_some()) {
            return Some(self.make(Action::Writer(super::super::writer::Extra::Link)));
        }
        self.text_in_slide()?;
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
        f.push(vec![tag("Dirección"), Control::TextField { id: 2, width: 350. }]);
        f.push(vec![Control::Muted(crate::lang::tr("Una página web o un correo. Sin dirección se quita el enlace.").to_string())]);
        f
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let dir = address(d.text(2));
        if !dir.is_empty() && !ooxml::is_safe_link(&dir) {
            return Err(crate::lang::tr("Solo se admiten enlaces a páginas web y a correos").to_string());
        }
        let (shape, from, until) = (self.shape, self.from, self.until);
        if self.new {
            if dir.is_empty() {
                return Ok(());
            }
            let t: String = d.text(1).chars().filter(|c| !c.is_control()).take(2000).collect();
            let t = if t.trim().is_empty() { dir.clone() } else { t };
            app.in_text(|e, i, x| {
                if x.shape != shape {
                    return Err("el texto ya no está".into());
                }
                e.group(|e| {
                    let (c, end) = e.write(i, shape, x.body, from, from, &t, &[])?;
                    Ok((e.link(i, shape, c, from, end, Some(&dir))?, end))
                })
            });
        } else {
            let target = (!dir.is_empty()).then_some(dir.as_str());
            app.in_text(|e, i, x| e.link(i, shape, x.body, from, until, target).map(|c| (c, until)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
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
        write(&mut b, "La web");
        b.app.key(Key::Tab, Mods::default(), None);
        b.paint();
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
        assert!(b.app.writer.dialog.is_some(), "Writer's own hyperlink dialog");
        // Ctrl+K alone is still italic.
        b.app.key(Key::Esc, Mods::default(), None);
        assert_eq!(b.app.link_key(Key::Char('k'), Mods { ctrl: true, ..Default::default() }), None);
    }
}
