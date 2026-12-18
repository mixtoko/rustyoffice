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

#[cfg(test)]
mod tests {
    use super::super::pruebas::Banco;
    use super::*;

    fn png() -> Vec<u8> {
        let mut v = vec![];
        image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
        v
    }
    fn writer() -> Banco {
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        for c in "hola mundo".chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
        b.pintar();
        b
    }
    fn images_in_writer(b: &mut Banco) -> usize {
        let bytes = b.app.pestanas[b.app.actual].bytes().unwrap();
        let p = std::env::temp_dir().join(format!("rustyoffice-clip-{}.docx", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        let d = documento::Documento::abrir(&p).unwrap();
        std::fs::remove_file(p).unwrap();
        let mut n = 0;
        documento::parrafos(&d.secciones[0].bloques, &mut |p| n += p.trozos.iter().filter(|t| matches!(t.cont, documento::Cont::Objeto(_))).count());
        n
    }

    #[test]
    fn primary_follows_the_writer_selection() {
        let mut b = writer();
        assert!(!b.app.has_text_selection());
        assert_eq!(b.app.primary_text(), None);
        b.app.hacer(Accion::Todo);
        assert!(b.app.has_text_selection());
        assert_eq!(b.app.primary_text().as_deref(), Some("hola mundo"));
        // A field with the focus wins over the document behind it.
        b.app.tecla(Tecla::Letra('f'), Mods { ctrl: true, ..Default::default() }, None);
        assert!(!b.app.has_text_selection(), "the empty find field has no selection");
    }

    #[test]
    fn middle_click_only_pastes_on_the_document() {
        let mut b = writer();
        let [x, y, w, h] = b.app.contenido;
        assert!(!b.app.place_for_primary_paste(5., 5.), "the tab bar is not a place to paste");
        assert!(b.app.place_for_primary_paste(x + w / 2., y + h / 2.));
        b.app.pegar("!");
        assert!(b.app.writer().unwrap().copiar().is_empty() && b.app.primary_text().is_none());
        b.app.hacer(Accion::Todo);
        assert_eq!(b.app.primary_text().as_deref(), Some("hola mundo!"));
    }

    #[test]
    fn pasted_images_go_into_the_document() {
        let mut b = writer();
        b.app.paste_image(b"not an image".to_vec());
        assert!(b.app.pestanas[b.app.actual].nota.is_some(), "says why");
        assert_eq!(images_in_writer(&mut b), 0);
        b.app.paste_image(png());
        assert_eq!(images_in_writer(&mut b), 1);

        let mut c = Banco::nuevo();
        c.accion(Accion::Nuevo);
        c.pintar();
        c.app.paste_image(png());
        let Some(Vista::Hoja(v)) = c.app.vista() else { panic!("not a sheet") };
        assert_eq!(v.libro.hojas[v.idx].objetos.len(), 1);
    }
}
