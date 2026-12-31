//! Styles brought from another document (DOCX, ODT or any other that is read): the file is read on
//! another thread, and then a dialog offers what it has.
use ooxml::light_sort::LightSort;
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use crate::ui::impress::deck::FilesFor;
use document::edit::ForeignStyles;

const LIST: u8 = 1;
const ALL: u8 = 2;
const NONE: u8 = 3;
const USED: u8 = 4;
const REPLACE: u8 = 5;
const MAX_FILE: u64 = 500 << 20;

pub struct Loaded {
    tab: u64,
    name: String,
    r: Result<ForeignStyles, String>,
}

struct LoadStyles {
    from: ForeignStyles,
    name: String,
    /// Which ones are already in this document.
    here: Vec<bool>,
    on: Vec<bool>,
    /// The lines of the list, by name.
    lines: Vec<usize>,
    replace: bool,
    last: usize,
}
impl Content for LoadStyles {
    fn title(&self) -> String {
        "Cargar estilos de un archivo".into()
    }
    fn button(&self) -> Option<&'static str> {
        Some("Cargar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options = self
            .lines
            .iter()
            .map(|k| {
                let s = &self.from.list[*k];
                let kind = if s.character { "a" } else { "¶" };
                let here = if self.here[*k] { format!(" ({})", crate::lang::tr("ya está aquí")) } else { String::new() };
                format!("{}{kind} {}{here}", if self.on[*k] { "✓ " } else { "     " }, crate::lang::style_name(&s.name, s.own))
            })
            .collect();
        let n = self.on.iter().filter(|x| **x).count();
        vec![
            vec![Control::Muted(self.name.clone())],
            vec![Control::List { id: LIST, width: 448., rows: 12, options, selected: self.last }],
            vec![
                Control::Button { id: ALL, text: "Todos".into() },
                Control::Button { id: NONE, text: "Ninguno".into() },
                Control::Button { id: USED, text: "Los que usa".into() },
                Control::Muted(trf!("{} de {}", n, self.on.len())),
            ],
            vec![Control::Checkbox { id: REPLACE, text: "Sustituir los que ya están".into(), on: self.replace }],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, i) => {
                if let Some(k) = self.lines.get(i as usize) {
                    self.on[*k] = !self.on[*k];
                    self.last = i as usize;
                }
            }
            Act::Button(ALL) => self.on.fill(true),
            Act::Button(NONE) => self.on.fill(false),
            Act::Button(USED) => self.on.iter_mut().zip(&self.from.list).for_each(|(on, s)| *on = s.used),
            Act::Toggle(REPLACE) => self.replace = !self.replace,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let v: Vec<usize> = self.lines.iter().copied().filter(|k| self.on[*k]).collect();
        if v.is_empty() {
            return Err("Elige algún estilo".into());
        }
        let (from, replace) = (&self.from, self.replace);
        let mut n = 0;
        let done = app.edit_in_background(|e, s| {
            let r = e.import_styles(s, from, &v, replace)?;
            n = r.1;
            Ok(r.0)
        });
        if !done {
            return Err(app.tabs.get_mut(app.current).and_then(|p| p.note.take()).unwrap_or_default());
        }
        if app.writer_layout.styles.is_some() {
            app.refresh_styles_panel();
        }
        app.notify(trf!("Estilos cargados: {}", n));
        Ok(())
    }
}

fn read(path: &Path) -> Result<ForeignStyles, String> {
    let m = std::fs::metadata(path).map_err(ooxml::why_not_read)?;
    if !m.is_file() || m.len() > MAX_FILE || class(path) != Class::Word {
        return Err("no es un documento de texto".into());
    }
    let q = crate::formats::package(path).map_err(|e| match crate::encrypted::prompt(&e) {
        Some(_) => crate::lang::tr("Ese archivo tiene contraseña: ábrelo antes y repítelo").to_string(),
        None => e.trim_start_matches(crate::formats::FOREIGN).to_string(),
    })?;
    ForeignStyles::read(q.0)
}

impl App {
    pub(in crate::ui) fn ask_styles(&mut self) -> Option<WindowCommand> {
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        Some(WindowCommand::Files(self.tabs.get(self.current)?.id, FilesFor::Styles))
    }
    /// The file that was asked for.
    pub(in crate::ui) fn read_styles(&mut self, tab: u64, path: PathBuf) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.notify(trf!("Leyendo {}…", name));
        let em = self.sender.clone();
        let thread = move || {
            let r = catch_unwind(AssertUnwindSafe(|| read(&path))).unwrap_or_else(|_| Err("no se ha podido leer".into()));
            em(Event::Styles(Loaded { tab, name, r }));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_err() {
            self.notify("no se ha podido empezar");
        }
    }
    pub(in crate::ui) fn styles_read(&mut self, l: Loaded) {
        let Some(i) = self.tabs.iter().position(|p| p.id == l.tab) else { return };
        let from = match l.r {
            Ok(f) => f,
            Err(e) => {
                self.tabs[i].note = Some(trf!("No se puede leer {}: {}", l.name, crate::lang::message(&e)));
                return;
            }
        };
        self.tabs[i].note = None;
        self.choose(i);
        if self.dialog.is_some() || self.writer_layout.dialog.is_some() {
            return;
        }
        let Some(here) = self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.already_here(&from))) else { return };
        let mut lines: Vec<usize> = (0..from.list.len()).collect();
        lines.light_sort_by_cached_key(|k| (!from.list[*k].used, from.list[*k].character, crate::lang::style_name(&from.list[*k].name, from.list[*k].own).to_lowercase()));
        // What that document uses, which is what is usually wanted of it.
        let on = from.list.iter().map(|s| s.used).collect();
        self.open_dialog(Box::new(LoadStyles { from, name: l.name, here, on, lines, replace: false, last: 0 }), vec![], LIST);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tools_tests::{bench, vw};
    use super::*;

    #[test]
    fn chosen_from_another_file() {
        let mut other = document::blank::template();
        let x = String::from_utf8(other.part("word/styles.xml").unwrap()).unwrap();
        let extra = r#"<w:style w:type="paragraph" w:customStyle="1" w:styleId="Aviso"><w:name w:val="Aviso"/><w:rPr><w:b/><w:sz w:val="40"/></w:rPr></w:style></w:styles>"#;
        other.set("word/styles.xml", x.replace("</w:styles>", extra).into_bytes());
        let mut b = bench("Hola");
        let tab = b.app.tabs[b.app.current].id;
        assert_eq!(b.app.ask_styles(), Some(WindowCommand::Files(tab, FilesFor::Styles)));
        let load = |b: &mut crate::ui::tests::Bench, q: ooxml::Package| {
            b.app.styles_read(Loaded { tab, name: "otro.docx".into(), r: ForeignStyles::read(q) });
            b.paint();
            assert!(b.app.dialog.is_some());
        };
        let bytes = other.write().unwrap();
        load(&mut b, ooxml::Package::from_bytes(bytes.clone()).unwrap());
        // Only one of them.
        b.app.dialog_action(Act::Button(NONE));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_some());
        let at = {
            let f = ForeignStyles::read(ooxml::Package::from_bytes(bytes).unwrap()).unwrap();
            let mut v: Vec<_> = f.list.iter().map(|s| (!s.used, s.character, s.name.to_lowercase())).collect();
            v.sort();
            v.iter().position(|x| x.2 == "aviso").unwrap()
        };
        b.app.dialog_action(Act::Choose(LIST, at as u16));
        b.app.dialog_action(Act::Accept);
        b.paint();
        assert!(b.app.dialog.is_none());
        let s = vw(&mut b).with_editor_mut(|e| e.list_styles()).unwrap().into_iter().find(|s| s.data.name == "Aviso").unwrap();
        assert!(s.data.bold && s.data.size == 20.);
        // A broken file says so and opens nothing.
        b.app.styles_read(Loaded { tab, name: "x".into(), r: Err("roto".into()) });
        assert!(b.app.dialog.is_none() && b.app.tabs[b.app.current].note.is_some());
    }
}
