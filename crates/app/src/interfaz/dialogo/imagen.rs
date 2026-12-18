//! Insert a picture in a sheet, on the active cell.
use super::*;

impl App {
    /// Asks for the file; the answer comes back as `Evento::Imagen`.
    pub(in super::super) fn pedir_imagen_hoja(&mut self) -> Option<Orden2> {
        if !self.poder_editar() {
            return None;
        }
        Some(Orden2::Imagen(self.pestanas.get(self.actual)?.id))
    }
    pub(in super::super) fn poner_imagen_hoja(&mut self, id: u64, ruta: PathBuf) {
        let Some(i) = self.pestanas.iter().position(|p| p.id == id) else { return };
        self.elegir(i);
        let leida = (|| {
            let m = std::fs::metadata(&ruta).map_err(|e| e.to_string())?;
            if m.len() > 50 << 20 {
                return Err("la imagen es demasiado grande".to_string());
            }
            let b = std::fs::read(&ruta).map_err(|e| e.to_string())?;
            let (w, h, ext) = dibujo::medir_imagen(&b).ok_or("ese archivo no es una imagen PNG, JPEG, GIF o BMP")?;
            Ok((b, w, h, ext))
        })();
        let Some((hoja, _, celda)) = self.activa() else { return };
        match leida {
            Ok((b, w, h, ext)) => {
                self.editar(|e, v| e.insertar_imagen(&mut v.libro, hoja, celda, b, ext, (w, h)));
            }
            Err(e) => self.anotar(trf!("No se ha insertado: {}", e)),
        }
    }
}
