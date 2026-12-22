//! Insert a picture in a sheet, on the active cell.
use super::*;

impl App {
    /// Asks for the file; the answer comes back as `Event::Image`.
    pub(in super::super) fn request_sheet_image(&mut self) -> Option<WindowCommand> {
        if !self.can_edit() {
            return None;
        }
        Some(WindowCommand::Image(self.tabs.get(self.current)?.id))
    }
    pub(in super::super) fn set_sheet_image(&mut self, id: u64, path: PathBuf) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
        // For the dialog that asked for it.
        if self.dialog.is_some() {
            return self.give_dialog(id, Box::new(path));
        }
        let Some((sheet, _, cell)) = self.active() else { return };
        match super::super::pictures::from_file(&path, &mut self.fonts) {
            Ok(p) => {
                self.edit(|e, v| e.insert_picture(&mut v.workbook, sheet, cell, p.bytes, p.svg, p.ext, p.size));
                if let Some(n) = p.note {
                    self.notify(n);
                }
            }
            Err(e) => self.notify(trf!("No se ha insertado: {}", e)),
        }
    }
}
