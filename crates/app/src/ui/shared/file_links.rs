//! Links to files of this computer: they are always asked about before opening them.
use super::*;
use crate::file_link;
use crate::ui::dialog::{Content, Control, Dialog};
use std::path::{Path, PathBuf};

struct Ask {
    file: PathBuf,
    target: String,
    base: Option<PathBuf>,
}

/// In lines that fit, since it is a path what has to be read whole.
fn lines(p: &Path) -> Vec<String> {
    let v: Vec<char> = p.display().to_string().chars().map(|c| if file_link::is_hidden_mark(c) { '?' } else { c }).collect();
    v.chunks(56).take(12).map(|c| c.iter().collect()).collect()
}
impl Content for Ask {
    fn title(&self) -> String {
        "¿Abrir este archivo?".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v: Vec<Vec<Control>> = lines(&self.file).into_iter().map(|l| vec![Control::Label(l)]).collect();
        v.push(vec![Control::Muted("El enlace del documento lleva a este archivo de tu equipo.".into())]);
        v.push(vec![Control::Muted("Ábrelo solo si te fías de quien te ha dado el documento.".into())]);
        v
    }
    fn button(&self) -> Option<&'static str> {
        Some("Abrir")
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        // It could have been changed while the question was there.
        let f = file_link::check(&self.target, self.base.as_deref()).map_err(|e| e.message().to_string())?;
        if f != self.file {
            return Err(file_link::Refusal::Name.message().into());
        }
        app.shared.file_to_open = Some(f);
        Ok(())
    }
}

impl App {
    /// A link that is not to the web: if it leads to a file that can be opened, asks.
    pub(in crate::ui) fn ask_file_link(&mut self, target: &str) {
        let Some(t) = self.tabs.get(self.current) else { return };
        let base = (!t.path.as_os_str().is_empty()).then(|| std::path::absolute(&t.path).ok()).flatten().and_then(|p| p.parent().map(Path::to_path_buf));
        match file_link::check(target, base.as_deref()) {
            Ok(file) => self.open_dialog(Box::new(Ask { file, target: target.into(), base }), vec![], 0),
            Err(e) => self.notify(e.message()),
        }
    }
    /// Once the dialog has closed: in another tab, or with its program.
    pub(in crate::ui) fn open_linked(&mut self) {
        let Some(f) = self.shared.file_to_open.take() else { return };
        if file_link::own(&f) {
            return self.open(f);
        }
        #[cfg(test)]
        {
            self.shared.opened_outside = Some(f);
        }
        #[cfg(not(test))]
        if let Err(e) = crate::libreoffice::open_external(f.as_os_str()) {
            self.notify(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn asks_first() {
        let t = testdir::TempDir::new("ask-file-link");
        std::fs::write(t.join("a.csv"), b"x").unwrap();
        std::fs::write(t.join("b.csv"), b"y\n").unwrap();
        std::fs::write(t.join("c.pdf"), b"%PDF").unwrap();
        std::fs::write(t.join("d.sh"), b"").unwrap();
        let mut b = Bench::new();
        b.app.open(t.join("a.csv"));
        b.wait();
        b.app.ask_file_link("d.sh");
        assert!(b.app.dialog.is_none() && b.app.tabs[0].note.is_some());
        for t in ["\\\\server\\x\\a.pdf", "file://server/a.pdf", "../../no.pdf"] {
            b.app.ask_file_link(t);
            assert!(b.app.dialog.is_none(), "{t}");
        }
        b.app.ask_file_link("c.pdf");
        assert!(b.app.dialog.is_some() && b.app.shared.opened_outside.is_none());
        b.key(Key::Esc, false);
        assert!(b.app.dialog.is_none() && b.app.shared.opened_outside.is_none());
        b.app.ask_file_link("c.pdf");
        b.key(Key::Enter, false);
        assert!(b.app.shared.opened_outside.as_ref().is_some_and(|f| f.ends_with("c.pdf")));
        // One of ours, in another tab.
        b.app.ask_file_link("b.csv");
        b.key(Key::Enter, false);
        assert_eq!((b.app.tabs.len(), b.app.tabs[1].path.ends_with("b.csv")), (2, true));
    }
}
