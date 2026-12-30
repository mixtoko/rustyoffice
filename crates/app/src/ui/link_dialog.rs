//! Where a link of a text leads: a page of the web or an address of mail, a heading or a bookmark of
//! the document, or a file, which is always asked about before opening it.
use super::dialog::{Act, Content, Control, Dialog};
use super::impress::action::file_address;
use super::*;
use crate::file_link::{seen, written};
use document::edit::{RefKind, Selection};
use std::path::{Path, PathBuf};

const TEXT: u8 = 1;
const ADDRESS: u8 = 2;
const KIND: u8 = 3;
const PLACE: u8 = 4;
const CHOOSE: u8 = 5;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Web,
    Heading,
    Bookmark,
    File,
}
const KINDS: [(Kind, &str); 4] = [(Kind::Web, "Página web o correo"), (Kind::Heading, "Un título del documento"), (Kind::Bookmark, "Un marcador"), (Kind::File, "Un archivo")];

struct LinkDialog {
    at: Selection,
    /// Nothing chosen and no link there: the text is written too.
    new: bool,
    kind: Kind,
    /// The headings, with the paragraph of each and as they are listed.
    headings: Vec<(u32, String, String)>,
    bookmarks: Vec<String>,
    heading: usize,
    bookmark: usize,
    /// Folder of the document: files are named from it when they can.
    folder: Option<PathBuf>,
    /// The address that was there.
    was: String,
}

impl App {
    pub(super) fn open_text_link(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let folder = self.tabs.get(self.current).filter(|t| !t.path.as_os_str().is_empty()).and_then(|t| std::path::absolute(&t.path).ok()).and_then(|p| p.parent().map(Path::to_path_buf));
        let Some(View::Word(v)) = self.view() else { return };
        let Some(e) = v.editor() else { return };
        let Some(at) = v.current_selection() else { return self.notify("Pon el cursor en el texto del documento") };
        let now = e.link_at(at.1).unwrap_or_default();
        let line = |t: document::edit::RefTarget| {
            let number = if t.number.is_empty() { String::new() } else { format!("{}  ", t.number) };
            (t.p, format!("{}{number}{}", "    ".repeat(t.level.min(8) as usize), t.text), t.text)
        };
        let headings: Vec<_> = e.reference_targets().into_iter().filter(|t| t.kind == RefKind::Heading).map(line).collect();
        let bookmarks: Vec<String> = e.bookmarks().into_iter().map(|m| m.0).collect();
        let place = now.strip_prefix('#');
        let bookmark = place.and_then(|n| bookmarks.iter().position(|b| b == n));
        let heading = place.filter(|_| bookmark.is_none()).and_then(|n| e.go_to_bookmark(n)).and_then(|s| headings.iter().position(|h| h.0 == s.p));
        let kind = match () {
            _ if bookmark.is_some() => Kind::Bookmark,
            _ if heading.is_some() => Kind::Heading,
            _ if place.is_none() && !ooxml::is_safe_link(&now) && ooxml::is_file_link(&now) => Kind::File,
            _ => Kind::Web,
        };
        let new = at.0 == at.1 && now.is_empty();
        let address = if matches!(kind, Kind::Web | Kind::File) { now } else { String::new() };
        let d = LinkDialog { at, new, kind, headings, bookmarks, heading: heading.unwrap_or(0), bookmark: bookmark.unwrap_or(0), folder, was: address.clone() };
        let focus = if matches!(kind, Kind::Web | Kind::File) { ADDRESS } else { PLACE };
        self.open_dialog(Box::new(d), vec![(TEXT, String::new()), (ADDRESS, if kind == Kind::File { seen(&address) } else { address })], focus);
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
        let list = |options: Vec<String>, selected: usize| vec![Control::List { id: PLACE, width: 440., rows: 8, options, selected }];
        let mut v = vec![];
        if self.new {
            v.push(vec![tag("Texto"), Control::TextField { id: TEXT, width: 350. }]);
        }
        v.push(vec![tag("Lleva a"), Control::Dropdown { id: KIND, width: 350., options: KINDS.iter().map(|k| crate::lang::tr(k.1).to_string()).collect(), selected: KINDS.iter().position(|k| k.0 == self.kind).unwrap_or(0) }]);
        match self.kind {
            Kind::Web => {
                v.push(vec![tag("Dirección"), Control::TextField { id: ADDRESS, width: 350. }]);
                v.push(vec![Control::Muted("Sin dirección se quita el enlace".into())]);
            }
            Kind::File => {
                v.push(vec![tag("Archivo"), Control::TextField { id: ADDRESS, width: 260. }, Control::Button { id: CHOOSE, text: "Elegir…".into() }]);
                v.push(vec![Control::Muted("Se pregunta siempre antes de abrirlo".into())]);
            }
            Kind::Heading if self.headings.is_empty() => v.push(vec![Control::Muted("El documento no tiene títulos".into())]),
            Kind::Bookmark if self.bookmarks.is_empty() => v.push(vec![Control::Muted("El documento no tiene marcadores".into())]),
            Kind::Heading => v.push(list(self.headings.iter().map(|h| h.1.clone()).collect(), self.heading)),
            Kind::Bookmark => v.push(list(self.bookmarks.clone(), self.bookmark)),
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(KIND, k) => {
                if let Some(k) = KINDS.get(k as usize) {
                    self.kind = k.0;
                    d.note = None;
                }
            }
            Act::Choose(PLACE, i) if self.kind == Kind::Heading => self.heading = i as usize,
            Act::Choose(PLACE, i) => self.bookmark = i as usize,
            Act::Button(CHOOSE) => app.ask_dialog_file(),
            _ => {}
        }
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        if let Ok(p) = x.downcast::<PathBuf>() {
            d.set(ADDRESS, &seen(&file_address(&p, self.folder.as_deref())));
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let typed: String = d.text(TEXT).chars().filter(|c| !c.is_control()).take(1000).collect();
        let address = d.text(ADDRESS).trim().to_string();
        let text = |usual: &str| if typed.trim().is_empty() { usual.to_string() } else { typed.clone() };
        let at = self.at;
        match self.kind {
            Kind::Web if address.is_empty() => app.dialog_edit_word(|e| e.remove_link(at)),
            Kind::Web => app.dialog_edit_word(|e| e.set_link(at, &address, &text(""))),
            Kind::File if address.is_empty() => app.dialog_edit_word(|e| e.remove_link(at)),
            Kind::File => {
                let address = written(&address, &self.was);
                let name = address.rsplit(['/', '\\']).next().unwrap_or(&address).replace("%20", " ");
                app.dialog_edit_word(|e| e.set_file_link(at, &address, &text(&name)))
            }
            Kind::Heading => {
                let (p, _, said) = self.headings.get(self.heading).ok_or_else(|| crate::lang::tr("El documento no tiene títulos").to_string())?;
                app.dialog_edit_word(|e| e.set_heading_link(at, *p, &text(said)))
            }
            Kind::Bookmark => {
                let n = self.bookmarks.get(self.bookmark).ok_or_else(|| crate::lang::tr("El documento no tiene marcadores").to_string())?;
                app.dialog_edit_word(|e| e.set_link(at, &format!("#{n}"), &text(n)))
            }
        }
    }
}
impl App {
    /// An edit of the text whose error is said in the dialog that asks for it.
    fn dialog_edit_word(&mut self, op: impl FnOnce(&mut document::edit::Editor) -> Result<Selection, String>) -> Result<(), String> {
        let mut failed = None;
        self.in_word(|v, f| {
            let r = v.edit(f, |e, _| op(e));
            failed = r.as_ref().err().cloned();
            r
        });
        let Some(e) = failed else { return Ok(()) };
        if let Some(t) = self.tabs.get_mut(self.current) {
            t.note = None;
        }
        Err(e)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::super::writer::Extra;
    use super::*;

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            let k = if c == '\n' { Key::Enter } else { Key::Char(c.to_lowercase().next().unwrap()) };
            b.app.key(k, Mods::default(), (c != '\n').then(|| c.to_string()).as_deref());
        }
        b.paint();
    }
    fn target(b: &Bench) -> Option<String> {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        v.editor()?.link_at(v.current_selection()?.1)
    }
    fn text(b: &Bench) -> String {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let mut t = String::new();
        document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| t += &format!("{}|", p.logical()));
        t
    }
    fn open(b: &mut Bench) {
        b.app.make(Action::Writer(Extra::Link));
        b.paint();
        assert!(b.app.dialog.is_some());
    }
    fn act(b: &mut Bench, a: Act) {
        b.app.make(Action::Dialog(a));
        b.paint();
    }

    #[test]
    fn to_a_heading_a_bookmark_and_a_file() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "Uno\nDos\nver ");
        for (n, i) in [(0, 0), (1, 0)] {
            let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|t| &mut t.view) else { panic!() };
            let mut ids = vec![];
            document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| ids.push(p.id));
            let at = document::edit::TextPos { p: ids[n], i };
            v.go_to_pos((at, at));
            b.app.make(Action::Keys(keys::Do::Heading(1)));
        }
        let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|t| &mut t.view) else { panic!() };
        v.at_end();
        // No bookmarks: it is said, and nothing is done.
        open(&mut b);
        act(&mut b, Act::Choose(KIND, 2));
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
        act(&mut b, Act::Choose(KIND, 1));
        act(&mut b, Act::Choose(PLACE, 1));
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.is_none());
        assert_eq!(text(&b), "Uno|Dos|ver Dos|");
        let t = target(&b).unwrap();
        assert!(t.starts_with("#_Ref"), "{t}");
        // It is there when it is opened again, and one step to undo.
        open(&mut b);
        let shown = b.app.dialog.as_ref().unwrap();
        assert!(shown.text(ADDRESS).is_empty());
        act(&mut b, Act::Accept);
        assert_eq!(target(&b), Some(t));
        b.app.make(Action::Undo);
        b.app.make(Action::Undo);
        assert_eq!(text(&b), "Uno|Dos|ver |");
        // A file is only an address, and one that is not a file is refused.
        let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|t| &mut t.view) else { panic!() };
        v.at_end();
        open(&mut b);
        act(&mut b, Act::Choose(KIND, 3));
        for bad in ["javascript:alert(1)", "vbscript:x", "ms-word:ofe|u|x"] {
            b.app.dialog.as_mut().unwrap().set(ADDRESS, bad);
            act(&mut b, Act::Accept);
            assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()), "{bad}");
        }
        let tab = b.app.tabs[0].id;
        b.app.give_dialog(tab, Box::new(PathBuf::from("/a/mis cuentas.ods")));
        act(&mut b, Act::Accept);
        assert_eq!((text(&b).as_str(), target(&b).as_deref()), ("Uno|Dos|ver mis cuentas.ods|", Some("file:///a/mis%20cuentas.ods")));
        // Edited, it is a file; without an address, there is no link.
        open(&mut b);
        assert_eq!(b.app.dialog.as_ref().unwrap().text(ADDRESS), "file:///a/mis cuentas.ods");
        act(&mut b, Act::Accept);
        assert_eq!(target(&b).as_deref(), Some("file:///a/mis%20cuentas.ods"));
        open(&mut b);
        b.app.dialog.as_mut().unwrap().set(ADDRESS, "");
        act(&mut b, Act::Accept);
        assert_eq!((text(&b).as_str(), target(&b)), ("Uno|Dos|ver mis cuentas.ods|", None));
    }
}
