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

/// Letters that fit in a line, however wide.
const LINE: usize = 40;
/// Lines of the folder at most.
const LINES: usize = 6;

/// The name of the file alone, and then its folder. What does not fit is taken from the middle:
/// the beginning and the end are what says where it leads and what it is.
pub(in crate::ui) fn lines(p: &Path) -> (String, Vec<String>) {
    let clean = |s: String, max: usize| {
        let v: Vec<char> = s.chars().map(|c| if file_link::is_hidden_mark(c) { '?' } else { c }).collect();
        if v.len() <= max {
            return v;
        }
        let half = (max - 1) / 2;
        [&v[..max - 1 - half], &['…'], &v[v.len() - half..]].concat()
    };
    let name = clean(p.file_name().unwrap_or_default().to_string_lossy().into_owned(), LINE);
    let folder = clean(p.parent().map(|d| d.display().to_string()).unwrap_or_default(), LINE * LINES);
    (name.into_iter().collect(), folder.chunks(LINE).map(|c| c.iter().collect()).collect())
}
/// Where the links of a document that are relative begin.
pub(super) fn folder(document: &Path) -> Option<PathBuf> {
    (!document.as_os_str().is_empty()).then(|| std::path::absolute(document).ok()).flatten().and_then(|p| p.parent().map(Path::to_path_buf))
}
impl Content for Ask {
    fn title(&self) -> String {
        "¿Abrir este archivo?".into()
    }
    fn width(&self) -> f32 {
        580.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let (name, folder) = lines(&self.file);
        let mut v = vec![vec![Control::Label(name)]];
        v.extend(folder.into_iter().map(|l| vec![Control::Muted(l)]));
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
        let base = folder(&t.path);
        match file_link::check(target, base.as_deref()) {
            Ok(file) => self.open_dialog(Box::new(Ask { file, target: target.into(), base }), vec![], 0),
            Err(e) => self.notify(e.message()),
        }
    }
    /// Once the dialog has closed: in another tab, or with its program.
    pub(in crate::ui) fn open_linked(&mut self) {
        let Some(f) = self.shared.file_to_open.take() else { return };
        self.open_file_of_link(f);
    }
    /// One that has been checked and asked about.
    pub(in crate::ui) fn open_file_of_link(&mut self, f: PathBuf) {
        if file_link::own(&f) {
            return self.open(f);
        }
        #[cfg(test)]
        {
            self.shared.opened_outside = Some(f);
        }
        #[cfg(not(test))]
        if let Err(e) = crate::outside::open(f.as_os_str()) {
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
    #[test]
    fn the_name_is_always_seen() {
        let (n, f) = lines(Path::new(&format!("/a/{}b/factura.pdf", "carpeta larga/".repeat(300))));
        assert_eq!(n, "factura.pdf");
        assert!(f.len() == LINES && f[0].starts_with("/a/carpeta") && f[LINES - 1].ends_with("larga/b") && f.concat().contains('…'), "{f:?}");
        let (n, f) = lines(Path::new(&format!("/a/uno{}.exe.pdf", " ".repeat(200))));
        assert!(n.chars().count() == LINE && n.starts_with("uno") && n.ends_with(".exe.pdf") && n.contains('…'), "{n}");
        assert_eq!(f, ["/a"]);
    }
}
