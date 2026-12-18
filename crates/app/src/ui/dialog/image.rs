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
        let read_back = (|| {
            let m = std::fs::metadata(&path).map_err(|e| e.to_string())?;
            if m.len() > 50 << 20 {
                return Err("la imagen es demasiado grande".to_string());
            }
            let b = std::fs::read(&path).map_err(|e| e.to_string())?;
            let (w, h, ext) = render::image_size(&b).ok_or("ese archivo no es una imagen PNG, JPEG, GIF o BMP")?;
            Ok((b, w, h, ext))
        })();
        let Some((sheet, _, cell)) = self.active() else { return };
        match read_back {
            Ok((b, w, h, ext)) => {
                self.edit(|e, v| e.insert_image(&mut v.workbook, sheet, cell, b, ext, (w, h)));
            }
            Err(e) => self.notify(trf!("No se ha insertado: {}", e)),
        }
    }
}
