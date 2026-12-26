//! The pictures that a document only names, in files of this computer. They are never read by opening it:
//! only from here, once their whole paths have been seen, and for as long as the document is open.
use super::*;
use crate::file_link::{self, Refusal};
use crate::ui::dialog::brought::Read;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

const LIST: u8 = 1;
/// Bytes of all of them at once.
const MAX_BYTES: usize = 256 << 20;
/// The letters of a path that is still seen whole.
const MAX_SHOWN: usize = 400;

struct Load {
    tab: u64,
    /// Where the relative ones begin.
    base: Option<PathBuf>,
    /// What the document says, and the file that it is or why it is not read.
    list: Vec<(String, Result<PathBuf, Refusal>)>,
    selected: usize,
    working: bool,
}

/// The file of a picture, if its whole path can be shown.
fn file_of(target: &str, base: Option<&Path>) -> Result<PathBuf, Refusal> {
    let f = file_link::check(target, base)?;
    let s = f.to_str().ok_or(Refusal::Name)?;
    let is_picture = f.extension().and_then(|e| e.to_str()).is_some_and(|e| crate::ui::pictures::IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
    if !is_picture {
        return Err(Refusal::Kind);
    }
    if s.chars().any(file_link::is_hidden_mark) || s.chars().count() > MAX_SHOWN { Err(Refusal::Name) } else { Ok(f) }
}
/// What the document says, to be seen even if it is a trick.
fn as_said(target: &str) -> String {
    target.chars().take(MAX_SHOWN).map(|c| if file_link::is_hidden_mark(c) { '?' } else { c }).collect()
}

impl Content for Load {
    fn title(&self) -> String {
        "Cargar las imágenes enlazadas".into()
    }
    fn width(&self) -> f32 {
        660.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let line = |(target, f): &(String, Result<PathBuf, Refusal>)| match f {
            Ok(f) => f.display().to_string(),
            Err(_) => format!("✕ {}", as_said(target)),
        };
        let mut v = vec![
            vec![Control::Muted("Este documento enseña imágenes que no lleva dentro, sino en estos archivos de tu equipo:".into())],
            vec![Control::List { id: LIST, width: 620., rows: 8, options: self.list.iter().map(line).collect(), selected: self.selected }],
        ];
        if let Some((target, f)) = self.list.get(self.selected) {
            // Whole, in as many lines as it needs.
            v.push(vec![Control::Text(match f {
                Ok(f) => f.display().to_string(),
                Err(_) => as_said(target),
            })]);
            if let Err(e) = f {
                v.push(vec![Control::Muted(e.message().into())]);
            }
        }
        if self.working {
            v.push(vec![Control::Muted("Leyendo…".into())]);
            return v;
        }
        v.push(vec![Control::Muted("Cárgalas solo si te fías de quien te ha dado el documento.".into())]);
        v.push(vec![Control::Muted("Se ven hasta que lo cierres: no se guardan en él, y la próxima vez se vuelve a preguntar.".into())]);
        v
    }
    fn button(&self) -> Option<&'static str> {
        self.list.iter().any(|x| x.1.is_ok()).then_some("Cargar")
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(LIST, i) = a {
            self.selected = (i as usize).min(self.list.len().saturating_sub(1));
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        if app.tabs.get(app.current).is_none_or(|t| t.id != self.tab) || self.button().is_none() {
            return Ok(());
        }
        if self.working {
            return Err(String::new());
        }
        let (list, base) = (self.list.clone(), self.base.clone());
        app.read_apart(self.tab, move |stop| Read::Pictures(read(&list, base.as_deref(), stop)))?;
        self.working = true;
        Err(String::new())
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        if self.working {
            app.stop_reading();
        }
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let Ok(r) = x.downcast::<LinkedRead>() else { return };
        self.working = false;
        let n = r.pictures.len();
        if n == 0 {
            d.note = Some("Ninguno de esos archivos es una imagen que se pueda enseñar".into());
            return;
        }
        if let Err(e) = app.show_linked(Arc::new(r.pictures)) {
            d.note = Some(e);
            return;
        }
        let mut s = if n == 1 { crate::lang::tr("1 imagen cargada").to_string() } else { trf!("{} imágenes cargadas", n) };
        if r.missing > 0 {
            s += &format!(". {}", trf!("No se han podido cargar: {}", r.missing));
        }
        app.notify(s);
        d.close = true;
    }
}

/// What came of reading them.
pub(crate) struct LinkedRead {
    pictures: HashMap<String, Arc<Vec<u8>>>,
    missing: usize,
}
fn read(list: &[(String, Result<PathBuf, Refusal>)], base: Option<&Path>, stop: &AtomicBool) -> LinkedRead {
    let mut out = LinkedRead { pictures: HashMap::new(), missing: 0 };
    let mut left = MAX_BYTES;
    for (target, seen) in list {
        // It could have been changed while the question was there: it is only read if it is the one seen.
        let same = seen.as_ref().ok().filter(|f| left > 0 && !stop.load(Relaxed) && file_of(target, base).as_ref() == Ok(*f));
        let Some(b) = same.and_then(|f| crate::ui::pictures::plain_image(f).ok()).map(|p| p.0) else {
            out.missing += 1;
            continue;
        };
        // Those that are left out have been read too.
        let fits = b.len() <= left;
        left = left.saturating_sub(b.len());
        if fits && render::image_size(&b).is_some_and(|(w, h, _)| w as u64 * h as u64 <= render::canvas::MAX_PIXELS) {
            out.pictures.insert(target.clone(), Arc::new(b));
        } else {
            out.missing += 1;
        }
    }
    out
}

impl App {
    /// The names of the pictures that the document at hand does not have inside.
    fn linked_names(&mut self) -> Option<Vec<String>> {
        match self.view()? {
            View::Word(_) => {
                if let Err(e) = self.load_word() {
                    self.notify(e);
                    return None;
                }
                self.writer_editor(|e| e.linked_names())
            }
            View::Slides(_) => {
                if let Err(e) = self.load_slides() {
                    self.notify(e);
                    return None;
                }
                let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|t| &mut t.view) else { return None };
                v.editor.as_mut().map(|e| e.linked_names())
            }
            View::Sheet(_) => {
                if !self.load_editing() {
                    return None;
                }
                self.tabs.get_mut(self.current)?.editor.as_mut().map(|e| e.linked_names())
            }
            _ => None,
        }
    }
    pub(super) fn ask_linked_pictures(&mut self) {
        let Some(names) = self.linked_names() else { return };
        if names.is_empty() {
            return self.notify("Este documento no tiene imágenes enlazadas");
        }
        let Some(t) = self.tabs.get(self.current) else { return };
        let base = super::file_links::folder(&t.path);
        let list = names.into_iter().map(|n| (n.clone(), file_of(&n, base.as_deref()))).collect();
        self.open_dialog(Box::new(Load { tab: t.id, base, list, selected: 0, working: false }), vec![], LIST);
    }
    /// Puts them in the view. The document does not change.
    fn show_linked(&mut self, l: ooxml::outside::Linked) -> Result<(), String> {
        let t = self.tabs.get_mut(self.current).ok_or("no hay nada abierto")?;
        match &mut t.view {
            View::Word(v) => v.show_linked(&mut self.fonts, l),
            View::Slides(v) => {
                v.editor.as_mut().ok_or("sin editor")?.show_linked(l);
                v.drawn_again();
                Ok(())
            }
            View::Sheet(v) => t.editor.as_mut().ok_or("sin editor")?.show_linked(&mut v.workbook, l),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "linked_pictures_tests.rs"]
mod tests;
