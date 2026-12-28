//! The data that a document says it has: it comes from whoever wrote it, so its file is not even looked for
//! before checking where it leads, and it is only read once its whole path has been seen and accepted.
use super::*;
use crate::file_link::{self, Refusal};
use crate::ui::dialog::{Content, Control, Dialog};
use crate::ui::shared::{file_link_brief, file_link_lines, file_to_ask};

struct Ask {
    tab: u64,
    file: PathBuf,
    target: String,
    base: Option<PathBuf>,
    sheet: Option<String>,
}
impl Content for Ask {
    fn title(&self) -> String {
        "¿Leer los datos de este archivo?".into()
    }
    fn width(&self) -> f32 {
        580.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let (name, folder) = file_link_lines(&self.file).unwrap_or_default();
        let mut v: Vec<Vec<Control>> = name.into_iter().map(|l| vec![Control::Label(l)]).collect();
        v.extend(folder.into_iter().map(|l| vec![Control::Muted(l)]));
        v.push(vec![Control::Muted("El documento dice que los datos para combinar están ahí.".into())]);
        v.push(vec![Control::Muted("Hazlo solo si te fías de quien te ha dado el documento.".into())]);
        v
    }
    fn button(&self) -> Option<&'static str> {
        Some("Leer")
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        // It could have been changed while the question was there.
        let f = file_link::check(&self.target, self.base.as_deref()).map_err(|e| e.message().to_string())?;
        if f != self.file {
            return Err(Refusal::Name.message().into());
        }
        let Some(p) = app.merge.as_mut().filter(|p| p.tab == self.tab) else { return Ok(()) };
        p.asking = false;
        app.merge_accepted.push((Some(self.tab), f.clone()));
        app.load_merge(f, self.sheet.take());
        Ok(())
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        if let Some(p) = app.merge.as_mut().filter(|p| p.tab == self.tab) {
            (p.asking, p.waiting) = (false, None);
            p.note = Some("Primero elige los datos".into());
        }
    }
}

impl App {
    /// A file that the person chose: it is not asked about again.
    pub(super) fn data_chosen(&mut self, f: &Path) {
        self.merge_accepted.push((None, f.to_path_buf()));
    }
    /// Reads the data that the document of the panel says, or asks for them.
    pub(super) fn linked_data(&mut self, tab: u64) -> Option<WindowCommand> {
        let v = self.merge_view(tab)?;
        let (said, (target, sheet)) = (v.merge_source()?, v.merge_target()?);
        // Compared as they are written: nothing is touched.
        if let Some(f) = self.merge_accepted.iter().find(|a| a.0.is_none_or(|t| t == tab) && a.1 == said.path).map(|a| a.1.clone()) {
            self.load_merge(f, sheet);
            return None;
        }
        let base = self.folder();
        match file_to_ask(&target, base.as_deref()) {
            Ok(file) => {
                self.merge.as_mut()?.asking = true;
                self.open_dialog(Box::new(Ask { tab, file, target, base, sheet }), vec![], 0);
                None
            }
            Err(e) => {
                let name = file_link_brief(Path::new(&said.path.to_string_lossy().replace('\\', "/"))).0;
                self.merge_note(if e == Refusal::Missing { trf!("No se encuentra {}: elige dónde están los datos", name) } else { trf!("{} no se lee por seguridad: elige dónde están los datos", name) });
                Some(WindowCommand::Merge(Request { id: tab, what: What::Data, name: String::new(), folder: None }))
            }
        }
    }
}

#[cfg(test)]
#[path = "linked_tests.rs"]
mod tests;
