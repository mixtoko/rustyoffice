//! What the X11 clipboard needs from the app: the selected text for PRIMARY, where a middle
//! click pastes, and images pasted from another program.
use super::*;

impl App {
    fn writer(&self) -> Option<&crate::vista_word::VistaWord> {
        match self.vista() {
            Some(Vista::Word(v)) if v.laminas.is_none() => Some(v),
            _ => None,
        }
    }
    /// Nothing over the document that a click or a paste would go to instead.
    fn nothing_over(&mut self) -> bool {
        self.pase.is_none()
            && self.menu.is_none()
            && self.pregunta.is_none()
            && self.dialogo.is_none()
            && self.folio.dialogo.is_none()
            && self.comun.dialogo.is_none()
            && self.imp.dialogo.is_none()
            && !self.datos.abierto()
            && self.zona_papel.is_none()
            && self.ecuacion.is_none()
            && self.filtro.is_none()
            && self.combinar.is_none()
    }
    /// Whether some text is selected: cheap, it runs after every click and key.
    pub fn has_text_selection(&mut self) -> bool {
        if let Some(c) = self.foco {
            return self.campo(c).is_some_and(|c| c.cur != c.ancla);
        }
        if let Some(c) = self.campo_comun() {
            return c.cur != c.ancla;
        }
        self.writer().is_some_and(|v| v.hay_seleccion())
    }
    /// The selected text, only when another program asks for it.
    pub fn primary_text(&mut self) -> Option<String> {
        let s = if let Some(c) = self.foco {
            self.campo(c)?.elegido().to_string()
        } else if let Some(c) = self.campo_comun() {
            c.elegido().to_string()
        } else {
            self.writer()?.copiar()
        };
        (!s.is_empty()).then_some(s)
    }
    /// A middle click on a document puts the cursor there before pasting PRIMARY, as in other
    /// X11 programs. False where it does not paste (tabs, bars, dialogs).
    pub fn place_for_primary_paste(&mut self, x: f32, y: f32) -> bool {
        if !self.nothing_over() || !dentro(self.contenido, x, y) || self.zona(x, y).is_some() {
            return false;
        }
        let writer = matches!(self.vista(), Some(Vista::Word(v)) if v.laminas.is_none());
        if !writer && !matches!(self.vista(), Some(Vista::Hoja(_))) {
            return false;
        }
        // A plain click: what it would ask of the window (a link, say) is not wanted here.
        let _ = self.pulsar(x, y, Mods::default(), 1);
        let _ = self.soltar(x, y);
        self.nothing_over()
    }
    /// An image from another program's clipboard, where the cursor or the active cell is.
    pub fn paste_image(&mut self, b: Vec<u8>) {
        if !self.nothing_over() || self.foco.is_some() || self.busca.is_some() {
            return;
        }
        if b.len() > 50 << 20 {
            return self.anotar(trf!("No se ha insertado: {}", crate::idioma::tr("la imagen es demasiado grande")));
        }
        let Some((w, h, ext)) = dibujo::medir_imagen(&b) else {
            return self.anotar(trf!("No se ha insertado: {}", crate::idioma::tr("ese archivo no es una imagen PNG, JPEG, GIF o BMP")));
        };
        match self.vista() {
            Some(Vista::Word(v)) if v.laminas.is_none() => {
                if let Err(e) = self.preparar_word() {
                    return self.anotar(e);
                }
                self.editar_word(|e, s| e.insertar_imagen(s, b, ext, w, h));
            }
            Some(Vista::Hoja(_)) => {
                if !self.poder_editar() {
                    return;
                }
                let Some((hoja, _, celda)) = self.activa() else { return };
                self.editar(|e, v| e.insertar_imagen(&mut v.libro, hoja, celda, b, ext, (w, h)));
            }
            Some(Vista::Laminas(_)) => {
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    let n = v.editor.as_mut().ok_or("no se puede editar")?.insertar_imagen(v.actual, b, ext, w, h)?;
                    v.sel = vec![n];
                    Ok(())
                });
            }
            _ => {}
        }
    }
}
