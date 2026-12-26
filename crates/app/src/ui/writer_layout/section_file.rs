//! The condition that hides a named section and the file it comes from. The file is only read when it
//! is asked for, after its whole path has been seen: never because the document names it.
use super::*;
use crate::file_link::Refusal;
use crate::ui::dialog::{Content, Control, Dialog};
use crate::ui::shared::{file_link_lines, file_to_ask};
use document::compare::Task;
use document::{section_condition, NamedSection, SectionLink};
use std::path::{Path, PathBuf};

/// Before the conditions that LibreOffice writes.
const LANGUAGE: &str = "ooow:";

pub(super) fn shown_condition(s: &NamedSection) -> &str {
    s.condition.as_deref().map_or("", |c| c.strip_prefix(LANGUAGE).unwrap_or(c))
}
/// Its file as somebody would type it.
pub(super) fn shown(s: &NamedSection) -> String {
    let Some(l) = &s.link else { return String::new() };
    let t = crate::master::shown(&l.href);
    match t.strip_prefix("file://") {
        Some(p) if p.as_bytes().get(2) == Some(&b':') => p[1..].to_string(),
        Some(p) => p.to_string(),
        None => t,
    }
}
/// The address of a path that was typed: whole, or from the folder of the document.
fn href_of(typed: &str) -> Option<String> {
    let p = Path::new(typed);
    if p.is_absolute() {
        return ::spreadsheet::books::target_of(p);
    }
    let mut o = String::from("..");
    for c in typed.split(['/', std::path::MAIN_SEPARATOR]).filter(|c| !c.is_empty() && *c != ".") {
        o.push('/');
        for b in c.bytes() {
            match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
                _ => o += &format!("%{b:02X}"),
            }
        }
    }
    (o.len() > 2).then_some(o)
}
/// What the two fields say. What nobody has touched stays as it was written.
pub(super) fn typed(condition: &str, file: &str, was: &NamedSection) -> Result<(Option<String>, Option<SectionLink>), String> {
    let bad = |s: &str| crate::lang::tr(s).to_string();
    let condition = match condition.trim() {
        "" => None,
        c if c == shown_condition(was).trim() => was.condition.clone(),
        c => Some(section_condition(Some(&format!("{LANGUAGE}{c}"))).ok_or_else(|| bad("La condición es demasiado larga"))?),
    };
    let link = match file.trim() {
        "" => None,
        f if f == shown(was).trim() => was.link.clone(),
        f => Some(href_of(f).and_then(|h| SectionLink::read(Some(&h), None, None)).ok_or_else(|| bad("Esa ruta no vale"))?),
    };
    Ok((condition, link))
}
/// The file a link leads to, checked, if it is a text and not the document itself (`own`).
fn text_file(l: &SectionLink, base: Option<&Path>, own: Option<&Path>) -> Result<PathBuf, String> {
    let bad = |s: &str| crate::lang::tr(s).to_string();
    if !l.part.is_empty() {
        return Err(bad("El vínculo es a una sección de ese archivo, no a todo: no se puede traer"));
    }
    // Written from inside the package, that counts as a folder.
    let f = file_to_ask(l.href.strip_prefix("../").unwrap_or(&l.href), base).map_err(|e| bad(e.message()))?;
    if own.and_then(|p| p.canonicalize().ok()).is_some_and(|p| f.canonicalize().is_ok_and(|f| f == p)) {
        return Err(bad("Ese archivo es este mismo documento"));
    }
    if class(&f) == Class::Word { Ok(f) } else { Err(bad("Ese archivo no es un documento de texto")) }
}

struct Ask {
    section: String,
    link: SectionLink,
    file: PathBuf,
    base: Option<PathBuf>,
    own: Option<PathBuf>,
}
impl Content for Ask {
    fn title(&self) -> String {
        "¿Traer lo que tiene este archivo?".into()
    }
    fn width(&self) -> f32 {
        580.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Traer")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let (name, folder) = file_link_lines(&self.file).unwrap_or_default();
        let mut v: Vec<Vec<Control>> = name.into_iter().map(|l| vec![Control::Label(l)]).collect();
        v.extend(folder.into_iter().map(|l| vec![Control::Muted(l)]));
        v.push(vec![Control::Muted(trf!("Lo que hay ahora en la sección «{}» se cambia por lo de este archivo.", self.section))]);
        v.push(vec![Control::Muted("Hazlo solo si te fías de quien te ha dado el documento.".into())]);
        v
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        // It could have been changed while the question was there.
        if text_file(&self.link, self.base.as_deref(), self.own.as_deref())? != self.file {
            return Err(Refusal::Name.message().into());
        }
        let Some(id) = app.tabs.get(app.current).map(|t| t.id) else { return Ok(()) };
        app.start_compare(id, Task::Insert, self.file.clone(), Some(self.section.clone()));
        Ok(())
    }
}
impl App {
    /// Asks before reading the file of a section.
    pub(super) fn ask_section_file(&mut self, name: &str) {
        let link = self.vw_layout().and_then(|v| v.with_editor(|e| e.named_sections())).unwrap_or_default().into_iter().find(|s| s.name == name).and_then(|s| s.link);
        let Some(link) = link else { return };
        let base = self.folder();
        let own = self.tabs.get(self.current).map(|t| t.path.clone());
        match text_file(&link, base.as_deref(), own.as_deref()) {
            Ok(file) => self.open_dialog(Box::new(Ask { section: name.into(), link, file, base, own }), vec![], 0),
            Err(e) => self.notify(e),
        }
    }
}
