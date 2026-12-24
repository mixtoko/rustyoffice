//! «Versiones…»: those an OpenDocument file keeps of itself. One is saved, opened as a new document or
//! deleted; what changes is written at once, with the document.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use crate::ui::file::Prompt;
use ::odf::versions::{self, Change, Version, MOST};

const LIST: u8 = 1;
const OPEN: u8 = 2;
const DELETE: u8 = 3;
const COMMENT: u8 = 4;

const CHANGE: Action = Action::Shared(Cmd::File(files::Op::ChangeVersions));

struct Versions {
    tab: u64,
    path: PathBuf,
    /// The last one first.
    all: Vec<Version>,
    more: bool,
    chosen: usize,
}
/// `2020-01-02T03:04:05` → `2020-01-02 03:04`.
fn date(v: &Version) -> String {
    let (d, h) = v.date.split_once('T').unwrap_or((&v.date, ""));
    format!("{d} {}", h.get(..5).unwrap_or(h)).trim().to_string()
}

impl App {
    pub(super) fn open_versions(&mut self) {
        if !self.confirm_cell(0, 0) {
            return;
        }
        let Some(p) = self.tabs.get(self.current).filter(|p| !p.is_loading) else { return };
        if crate::formats::odf(&p.path).is_none() || crate::formats::read_only(&p.path) {
            return self.notify("Solo guardan versiones los documentos de OpenDocument: guarda antes este como .odt, .ods, .odp u .odg");
        }
        let (tab, path) = (p.id, p.path.clone());
        match crate::formats::opendocument(&path).and_then(|b| versions::list(&b)) {
            Ok((mut all, more)) => {
                all.reverse();
                self.open_dialog(Box::new(Versions { tab, path, all, more, chosen: 0 }), vec![(COMMENT, String::new())], COMMENT);
            }
            Err(e) => self.notify(e),
        }
    }
    fn open_version(&mut self, path: &Path, v: &Version) {
        let base = path.file_stem().unwrap_or_default().to_string_lossy();
        let title = self.free_title(&format!("{base} ({})", date(v)));
        let r = crate::formats::opendocument(path).and_then(|b| versions::open(&b, &v.name)).and_then(|b| crate::formats::from_opendocument(&b));
        if let Err(e) = r.and_then(|(b, ext)| self.tab_from_bytes(title, ext, b)) {
            self.notify(e);
        }
    }
}

impl Content for Versions {
    fn title(&self) -> String {
        "Versiones".into()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Guardar versión")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Label("Comentario".into()), Control::TextField { id: COMMENT, width: 400. }], vec![Control::Muted("La versión es el documento tal como está ahora. El documento se guarda con ella.".into())]];
        if self.all.is_empty() {
            v.push(vec![Control::Muted("Este documento no tiene versiones guardadas.".into())]);
            return v;
        }
        let name = |v: &Version| {
            let said = v.comment.split_whitespace().collect::<Vec<_>>().join(" ");
            [date(v), v.author.clone(), said].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ")
        };
        v.push(vec![Control::List { id: LIST, width: 528., rows: self.all.len().clamp(3, 8), options: self.all.iter().map(name).collect(), selected: self.chosen }]);
        if self.more {
            v.push(vec![Control::Muted(trf!("Solo se enseñan las {} primeras; las demás siguen en el archivo", MOST))]);
        }
        v.push(vec![Control::Button { id: OPEN, text: "Abrir".into() }, Control::Button { id: DELETE, text: "Borrar…".into() }]);
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, i) => self.chosen = (i as usize).min(self.all.len().saturating_sub(1)),
            Act::Button(OPEN) => {
                let Some(v) = self.all.get(self.chosen) else { return };
                app.open_version(&self.path, v);
                d.close = true;
            }
            Act::Button(DELETE) => {
                let Some(v) = self.all.get(self.chosen) else { return };
                app.shared.files.version = Some((self.tab, Change::Remove(v.name.clone())));
                let modified = app.tabs.get(app.current).is_some_and(|p| p.is_modified());
                app.prompt = Some(Prompt {
                    de: Some(self.tab),
                    text: trf!("¿Borrar la versión del {}?", date(v)),
                    detail: if modified { "No se podrá recuperar. Se guardan también los cambios del documento." } else { "No se podrá recuperar." }.into(),
                    buttons: vec![("Borrar", CHANGE), ("Cancelar", Action::Cancelled)],
                });
                d.close = true;
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let v = Version { comment: d.text(COMMENT).trim().to_string(), author: if crate::settings::private() { String::new() } else { crate::settings::user_name() }, date: document::edit::now().trim_end_matches('Z').into(), ..Default::default() };
        app.shared.files.version = Some((self.tab, Change::Add(v)));
        app.shared.chosen = Some(CHANGE);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn text(p: &Path) -> String {
        let mut q = crate::formats::package(p).unwrap().0;
        document::export::text(&document::Document::from_package(&mut q).unwrap()).0
    }
    fn versions_of(p: &Path) -> Vec<String> {
        versions::list(&std::fs::read(p).unwrap()).unwrap().0.into_iter().map(|v| v.comment).collect()
    }
    fn save_version(b: &mut Bench, comment: &str) {
        b.app.make(Action::Shared(Cmd::File(files::Op::Versions)));
        b.paint();
        // Enter at the end is the button.
        b.type_chars(comment);
        b.paint();
    }

    #[test]
    fn saved_kept_opened_and_deleted() {
        let d = testdir::TempDir::new("versions");
        let path = d.join("a.odt");
        let mut b = Bench::new();
        b.app.new_document();
        b.app.make(Action::Shared(Cmd::File(files::Op::Versions)));
        assert!(b.app.dialog.is_none(), "a new document has no file to keep them in");
        b.type_chars("first");
        let id = b.app.tabs[0].id;
        b.app.save_to(id, path.clone());
        let before = std::fs::read(&path).unwrap();
        save_version(&mut b, "one");
        assert_eq!(versions_of(&path), ["one"]);
        // Nothing had changed: the version is the file as it was.
        let kept = versions::open(&std::fs::read(&path).unwrap(), "Version1").unwrap();
        let content = |b: &[u8]| ::odf::repack::part(b, "content.xml").unwrap();
        assert_eq!(content(&kept), content(&before));
        b.type_chars("second");
        save_version(&mut b, "two");
        b.type_chars("third");
        b.app.save(After::Nothing);
        assert!(!b.app.tabs[0].is_modified());
        assert_eq!(versions_of(&path), ["one", "two"]);
        assert!(text(&path).contains("third"));
        // The last one goes first in the list.
        b.app.make(Action::Shared(Cmd::File(files::Op::Versions)));
        b.app.dialog_action(Act::Button(OPEN));
        assert_eq!(b.app.tabs.len(), 2);
        let p = b.app.tabs.last_mut().unwrap();
        let View::Word(v) = &mut p.view else { panic!() };
        let t = document::export::text(v.document().unwrap()).0;
        assert!(t.contains("second") && !t.contains("third") && p.path.as_os_str().is_empty(), "{t}");
        // Deleting asks, and saying no leaves nothing waiting.
        b.app.choose(0);
        for (answer, left) in [(Action::Cancelled, vec!["one", "two"]), (CHANGE, vec!["one"])] {
            b.app.make(Action::Shared(Cmd::File(files::Op::Versions)));
            b.app.dialog_action(Act::Button(DELETE));
            assert!(b.app.prompt.is_some() && versions_of(&path).len() == 2);
            b.app.reply(answer);
            assert_eq!(versions_of(&path), left);
            assert!(b.app.shared.files.version.is_none());
        }
        // In another format they stay behind, and it is said.
        let b = crate::formats::read(&path).unwrap().0;
        assert!(crate::formats::for_saving(&d.join("a.docx"), &path, b).unwrap().1.iter().any(|w| w == versions::NOTICE));
    }
}
