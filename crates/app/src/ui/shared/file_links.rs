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
/// Lines of the name and of the folder at most.
const LINES: (usize, usize) = (7, 12);

/// The name of the file alone, and then its folder, whole: nobody can say yes to what is not seen. `None` if it
/// does not fit, and then it is not opened.
pub(in crate::ui) fn lines(p: &Path) -> Option<(Vec<String>, Vec<String>)> {
    let clean = |s: String, most: usize| {
        let v: Vec<char> = s.chars().map(|c| if file_link::is_hidden_mark(c) { '?' } else { c }).collect();
        let (mut left, mut lines) = (&v[..], vec![]);
        while !left.is_empty() {
            if lines.len() == most {
                return None;
            }
            let end = left.len().min(LINE);
            // Between words or folders, if there is where.
            let cut = (LINE / 2..end).rev().find(|k| matches!(left[*k], ' ' | '/' | '\\')).map_or(end, |k| k + 1);
            let (line, rest) = left.split_at(if end == left.len() { end } else { cut });
            lines.push(line.iter().collect());
            left = rest;
        }
        Some(lines)
    };
    Some((clean(p.file_name()?.to_string_lossy().into_owned(), LINES.0)?, clean(p.parent()?.display().to_string(), LINES.1)?))
}
/// The same in one line each, for what only lists files: what does not fit is taken from the middle.
pub(in crate::ui) fn brief(p: &Path) -> (String, String) {
    let clean = |s: String, max: usize| {
        let v: Vec<char> = s.chars().map(|c| if file_link::is_hidden_mark(c) { '?' } else { c }).collect();
        if v.len() <= max {
            return v.into_iter().collect::<String>();
        }
        let half = (max - 1) / 2;
        v[..max - 1 - half].iter().chain(&['…']).chain(&v[v.len() - half..]).collect()
    };
    (clean(p.file_name().unwrap_or_default().to_string_lossy().into_owned(), LINE), clean(p.parent().map(|d| d.display().to_string()).unwrap_or_default(), LINE * 6))
}
/// Where the links of a document that are relative begin.
pub(super) fn folder(document: &Path) -> Option<PathBuf> {
    (!document.as_os_str().is_empty()).then(|| std::path::absolute(document).ok()).flatten().and_then(|p| p.parent().map(Path::to_path_buf))
}
/// The file of a link to ask about, or why it is not opened.
pub(in crate::ui) fn to_ask(target: &str, base: Option<&Path>) -> Result<PathBuf, file_link::Refusal> {
    let f = file_link::check(target, base)?;
    if lines(&f).is_none() { Err(file_link::Refusal::Long) } else { Ok(f) }
}
impl Content for Ask {
    fn title(&self) -> String {
        "¿Abrir este archivo?".into()
    }
    fn width(&self) -> f32 {
        580.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let (name, folder) = lines(&self.file).unwrap_or_default();
        let mut v: Vec<Vec<Control>> = name.into_iter().map(|l| vec![Control::Label(l)]).collect();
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
    /// The folder of the document, if it has one.
    pub(in crate::ui) fn folder(&self) -> Option<PathBuf> {
        self.tabs.get(self.current).and_then(|t| folder(&t.path))
    }
    /// A link that is not to the web: if it leads to a file that can be opened, asks.
    pub(in crate::ui) fn ask_file_link(&mut self, target: &str) {
        let Some(t) = self.tabs.get(self.current) else { return };
        let base = folder(&t.path);
        match to_ask(target, base.as_deref()) {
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
    fn the_whole_path_is_seen() {
        let path = format!("/a/{}b/uno{}.exe.pdf", "carpeta larga/".repeat(25), " ".repeat(200));
        let (n, f) = lines(Path::new(&path)).unwrap();
        assert_eq!(format!("{}/{}", f.concat(), n.concat()), path);
        assert!(n.iter().chain(&f).all(|l| l.chars().count() <= LINE));
        assert!(f.iter().rev().skip(1).all(|l| l.ends_with([' ', '/'])), "{f:?}");
        assert_eq!(lines(Path::new("/a/fac\u{202e}tura.pdf")).unwrap().0, ["fac?tura.pdf"]);
        // Too long to be seen.
        assert_eq!(lines(Path::new(&format!("/{}b/a.pdf", "carpeta larga/".repeat(40)))), None);
        assert_eq!(lines(Path::new(&format!("/{}.pdf", "a".repeat(LINE * LINES.0)))), None);
    }
}
