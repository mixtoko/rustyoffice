//! Sending the document by mail: the mail program of the system opens a new message with a copy
//! attached, and it is always the user who sends it.
use super::*;
use std::path::PathBuf;

/// A name that any mail program takes: some of them split what they receive at these characters.
fn safe_name(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_control() || crate::file_link::is_hidden_mark(c) || "/\\:*?\"'<>|,;&%#$`".contains(c) { '_' } else { c }).collect();
    let s = s.trim().trim_start_matches(['-', '.']).to_string();
    // The extension is at the end and has to stay.
    let n = s.chars().count();
    if n > 150 { s.chars().skip(n - 150).collect() } else { s }
}

impl App {
    pub(super) fn send_by_mail(&mut self) {
        if self.tabs.get(self.current).is_none_or(|p| p.is_loading) || !self.confirm_cell(0, 0) {
            return;
        }
        if !self.marks_ask_mail() {
            self.send_mail_now();
        }
    }
    pub(in crate::ui) fn send_mail_now(&mut self) {
        match self.mail_copy() {
            Ok(f) => {
                let id = self.tabs[self.current].id;
                self.notify("Abriendo el programa de correo…");
                let send = self.sender.clone();
                std::thread::spawn(move || {
                    // No window opens in the tests.
                    let r = if cfg!(test) { Ok(()) } else { crate::outside::compose_mail(&f) };
                    send(Event::Shared(Message::Mail(id, f, r)));
                });
            }
            Err(e) => self.notify(e),
        }
    }
    /// What is on screen, in a file with its name in a private folder that is emptied by itself.
    fn mail_copy(&mut self) -> Result<PathBuf, String> {
        let p = &self.tabs[self.current];
        let same = !p.is_modified() && p.path.is_file();
        let name = safe_name(&if same { p.path.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { crate::ui::file::suggestion(p).0 });
        let f = crate::libreoffice::new_dir().map_err(|e| e.to_string())?.join(name);
        if same {
            // As it is, with its password if it has one.
            std::fs::copy(&p.path, &f).map_err(|e| e.to_string())?;
            crate::platform::make_private(&f);
            return Ok(f);
        }
        let id = p.id;
        self.save_copy_to(id, f.clone());
        let p = &mut self.tabs[self.current];
        let note = p.note.take();
        if f.is_file() { Ok(f) } else { Err(note.unwrap_or_else(|| "No se ha podido preparar la copia".into())) }
    }
    pub(super) fn mail_done(&mut self, id: u64, f: PathBuf, r: Result<(), String>) {
        let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) else { return };
        p.note = Some(match r {
            Ok(()) => "Correo preparado: revísalo y envíalo tú".into(),
            Err(e) => {
                if let Some(d) = f.parent() {
                    let _ = std::fs::remove_dir_all(d);
                }
                e
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn names() {
        assert_eq!(safe_name("a, 'b' & c;.docx"), "a_ _b_ _ c_.docx");
        assert_eq!(safe_name("--attach.docx"), "attach.docx");
        assert!(safe_name(&format!("{}.docx", "ñ".repeat(400))).ends_with("ñ.docx"));
    }
    #[test]
    fn attaches_what_is_on_screen() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.key(Key::Char('a'), Mods::default(), Some("a"));
        // Never saved: the copy has what is written, and the document stays without a file.
        let f = b.app.mail_copy().unwrap();
        assert!(f.extension().is_some_and(|e| e == "docx") && document::Document::open(&f).is_ok());
        assert!(b.app.tabs[0].path.as_os_str().is_empty() && b.app.tabs[0].is_modified());
        b.app.make(Action::Shared(Cmd::Mail));
        b.wait_for(|e| matches!(e, Event::Shared(Message::Mail(..))));
        assert!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.starts_with("Correo preparado")));
        let t = testdir::TempDir::new("mail");
        let p = t.join("b.csv");
        std::fs::write(&p, b"dos\n").unwrap();
        let mut b = Bench::new();
        b.app.open(p.clone());
        b.wait();
        let f = b.app.mail_copy().unwrap();
        assert!(f != p && f.ends_with("b.csv") && std::fs::read(&f).unwrap() == b"dos\n");
        let id = b.app.tabs[0].id;
        b.app.mail_done(id, f.clone(), Err("no".into()));
        assert!(!f.exists() && b.app.tabs[0].path == p && !b.app.tabs[0].is_modified());
    }
    #[test]
    fn keeps_the_kind_of_file() {
        let t = testdir::TempDir::new("mail-kinds");
        for (n, text) in [("a.tsv", "uno\tdos\n"), ("a.tab", "uno\tdos\n"), ("a.txt", "uno\n"), ("a.md", "# Uno\n"), ("a.html", "<p>uno</p>")] {
            std::fs::write(t.join(n), text).unwrap();
            let mut b = Bench::new();
            b.app.open(t.join(n));
            b.wait();
            let f = b.app.mail_copy().unwrap_or_else(|e| panic!("{n}: {e}"));
            assert!(f.ends_with(n) && std::fs::read_to_string(&f).unwrap().to_lowercase().contains("uno"), "{f:?}");
            // And a copy to another file.
            let Some(WindowCommand::SaveAs { purpose, name, .. }) = b.app.make(Action::Shared(Cmd::File(files::Op::SaveCopy))) else { panic!("{n}") };
            assert_eq!(name, n);
            let (id, to) = (b.app.tabs[0].id, t.join(format!("copy-{n}")));
            b.app.handle_event(purpose.answer(id, Some(to.clone())));
            assert!(std::fs::read_to_string(&to).is_ok_and(|s| s.to_lowercase().contains("uno")), "{n}: {:?}", b.app.tabs[0].note);
        }
    }
}
