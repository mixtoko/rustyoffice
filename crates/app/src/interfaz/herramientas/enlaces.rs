//! Hyperlinks in the text of slides and drawings, as RustyWriter has them: Ctrl+Alt+K (as in
//! RustyCalc and LibreOffice in Spanish, where Ctrl+K is italic) or the context menu to insert
//! or edit one, and entries to open it (web and mail only) or take it
//! away. With nothing chosen, the link under the cursor is the one edited.
use super::super::dialogo::{Contenido, Control, Dialogo};
use super::*;
use presentacion::edicion::PosT;

struct DialogoEnlace {
    forma: u32,
    desde: PosT,
    hasta: PosT,
    /// Nothing chosen and no link there: the text is written too.
    nuevo: bool,
}

/// What the user typed, as an address: `ejemplo.org` is a web page, `ana@ejemplo.org` a mail.
fn direccion(s: &str) -> String {
    let s = s.trim();
    let l = s.to_lowercase();
    if s.is_empty() || l.contains(':') || s.contains(char::is_whitespace) {
        return s.to_string();
    }
    if s.contains('@') {
        format!("mailto:{s}")
    } else if s.contains('.') {
        format!("https://{s}")
    } else {
        s.to_string()
    }
}

impl App {
    /// The text being written in a slide or drawing: slide, shape, body and chosen stretch.
    fn texto_en_lamina(&mut self) -> Option<(usize, u32, u32, PosT, PosT)> {
        let v = self.laminas()?;
        let t = v.texto.as_ref()?;
        Some((v.actual, t.forma, t.cuerpo, t.cur.min(t.ancla), t.cur.max(t.ancla)))
    }
    /// The link at the cursor (or around what is chosen): address and stretch.
    fn enlace_en_lamina(&mut self) -> Option<(String, PosT, PosT)> {
        let (i, _, cuerpo, a, _) = self.texto_en_lamina()?;
        if cuerpo == 0 {
            return None;
        }
        self.laminas()?.editor.as_mut()?.tramo_enlace(i, cuerpo, a)
    }
    pub(in crate::interfaz) fn abrir_enlace_lamina(&mut self) {
        let Some((i, forma, cuerpo, a, b)) = self.texto_en_lamina() else {
            return self.anotar("Para poner un enlace, escribe o elige texto dentro de un cuadro");
        };
        let actual = self.enlace_en_lamina();
        let (desde, hasta, destino) = match actual {
            Some((d, x, y)) if a == b => (x, y, d),
            Some((d, _, _)) => (a, b, d),
            None => (a, b, String::new()),
        };
        let nuevo = desde == hasta;
        let texto = if nuevo || cuerpo == 0 { String::new() } else { self.laminas().and_then(|v| v.editor.as_mut()).map(|e| e.texto_entre(i, cuerpo, desde, hasta)).unwrap_or_default() };
        let campos = vec![(1, texto), (2, destino)];
        self.abrir_dialogo(Box::new(DialogoEnlace { forma, desde, hasta, nuevo }), campos, if nuevo { 1 } else { 2 });
    }
    pub(in crate::interfaz) fn ir_a_enlace_lamina(&mut self) -> Option<Orden2> {
        let (d, _, _) = self.enlace_en_lamina()?;
        if ooxml::enlace_seguro(&d) {
            return Some(Orden2::Fuera(d));
        }
        self.anotar("Este enlace no se abre por seguridad");
        None
    }
    pub(in crate::interfaz) fn quitar_enlace_lamina(&mut self) {
        let (a, b) = match (self.texto_en_lamina(), self.enlace_en_lamina()) {
            (Some((_, _, _, a, b)), _) if a != b => (a, b),
            (_, Some((_, a, b))) => (a, b),
            _ => return,
        };
        self.en_texto(|e, i, t| e.enlazar(i, t.forma, t.cuerpo, a, b, None).map(|c| (c, t.cur)));
    }
    /// Entries for the context menu of a text being written.
    pub(in crate::interfaz) fn menu_enlace_lamina(&mut self) -> Vec<barra::Opcion> {
        if self.texto_en_lamina().is_none() {
            return vec![];
        }
        let mut v = vec![barra::raya(), barra::op("Hipervínculo…", "Ctrl+Alt+K", Accion::Herr(Hr::Enlace))];
        if self.enlace_en_lamina().is_some() {
            v.extend([barra::op("Abrir hipervínculo", "", Accion::Herr(Hr::AbrirEnlace)), barra::op("Quitar hipervínculo", "", Accion::Herr(Hr::QuitarEnlace))]);
        }
        v
    }
    /// Ctrl+Alt+K while writing in a slide or drawing, or in a text document.
    pub(in crate::interfaz) fn tecla_enlace(&mut self, k: Tecla, m: Mods) -> Option<Option<Orden2>> {
        if k != Tecla::Letra('k') || !m.ctrl || !m.alt || m.mayus || self.dialogo.is_some() || self.menu.is_some() || self.folio.dialogo.is_some() {
            return None;
        }
        if matches!(self.vista(), Some(Vista::Word(v)) if v.editor().is_some()) {
            return Some(self.hacer(Accion::Folio(super::super::folio::Mas::Enlace)));
        }
        self.texto_en_lamina()?;
        self.abrir_enlace_lamina();
        Some(None)
    }
}

impl Contenido for DialogoEnlace {
    fn titulo(&self) -> String {
        crate::idioma::tr("Hipervínculo").to_string()
    }
    fn ancho(&self) -> f32 {
        480.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let etiqueta = |s: &str| Control::Columna(90., vec![vec![Control::Rotulo(s.to_string())]]);
        let mut f = vec![];
        if self.nuevo {
            f.push(vec![etiqueta("Texto"), Control::Campo { id: 1, ancho: 350. }]);
        }
        f.push(vec![etiqueta("Dirección"), Control::Campo { id: 2, ancho: 350. }]);
        f.push(vec![Control::Tenue(crate::idioma::tr("Una página web o un correo. Sin dirección se quita el enlace.").to_string())]);
        f
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let dir = direccion(d.texto(2));
        if !dir.is_empty() && !ooxml::enlace_seguro(&dir) {
            return Err(crate::idioma::tr("Solo se admiten enlaces a páginas web y a correos").to_string());
        }
        let (forma, desde, hasta) = (self.forma, self.desde, self.hasta);
        if self.nuevo {
            if dir.is_empty() {
                return Ok(());
            }
            let t: String = d.texto(1).chars().filter(|c| !c.is_control()).take(2000).collect();
            let t = if t.trim().is_empty() { dir.clone() } else { t };
            app.en_texto(|e, i, x| {
                if x.forma != forma {
                    return Err("el texto ya no está".into());
                }
                e.agrupar(|e| {
                    let (c, fin) = e.escribir(i, forma, x.cuerpo, desde, desde, &t, &[])?;
                    Ok((e.enlazar(i, forma, c, desde, fin, Some(&dir))?, fin))
                })
            });
        } else {
            let destino = (!dir.is_empty()).then_some(dir.as_str());
            app.en_texto(|e, i, x| e.enlazar(i, forma, x.cuerpo, desde, hasta, destino).map(|c| (c, hasta)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::super::super::pruebas::Banco;
    use super::*;

    #[test]
    fn direcciones() {
        assert_eq!(direccion(" ejemplo.org "), "https://ejemplo.org");
        assert_eq!(direccion("ana@ejemplo.org"), "mailto:ana@ejemplo.org");
        assert_eq!(direccion("https://a.b"), "https://a.b");
        assert_eq!(direccion("file:///etc/passwd"), "file:///etc/passwd");
        assert!(!ooxml::enlace_seguro(&direccion("file:///etc/passwd")));
    }

    fn escribir(b: &mut Banco, s: &str) {
        for c in s.chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
        b.pintar();
    }

    #[test]
    fn en_una_diapositiva() {
        let mut b = Banco::nuevo();
        b.app.nueva_presentacion();
        b.pintar();
        // Into the title, as a click would.
        let (id, cuerpo) = {
            let v = b.app.laminas().unwrap();
            let f = v.formas().iter().find(|f| f.texto.is_some()).unwrap();
            (f.id, f.texto.as_ref().unwrap().cuerpo)
        };
        b.app.laminas().unwrap().texto = Some(super::super::super::proyector::EnTexto { forma: id, cuerpo, cur: PosT::default(), ancla: PosT::default(), pendiente: vec![], x: None });
        // Ctrl+Alt+K with nothing chosen: text and address.
        let ctrl = Mods { ctrl: true, alt: true, ..Default::default() };
        b.app.tecla(Tecla::Letra('k'), ctrl, Some("k"));
        b.pintar();
        assert!(b.app.dialogo.is_some());
        escribir(&mut b, "La web");
        b.app.tecla(Tecla::Tab, Mods::default(), None);
        b.pintar();
        escribir(&mut b, "ejemplo.org");
        b.app.tecla(Tecla::Intro, Mods::default(), None);
        assert!(b.app.dialogo.is_none());
        // The cursor is at its end: the menu offers to open and remove it.
        let m: Vec<String> = b.app.menu_enlace_lamina().into_iter().map(|o| o.texto).collect();
        assert!(m.contains(&"Abrir hipervínculo".to_string()), "{m:?}");
        assert_eq!(b.app.ir_a_enlace_lamina(), Some(Orden2::Fuera("https://ejemplo.org".into())));
        // Editing it keeps the text; removing it leaves the text alone.
        b.app.abrir_enlace_lamina();
        b.pintar();
        assert_eq!(b.app.dialogo.as_ref().map(|d| d.texto(2).to_string()).as_deref(), Some("https://ejemplo.org"));
        b.app.tecla(Tecla::Esc, Mods::default(), None);
        b.app.hacer(Accion::Herr(Hr::QuitarEnlace));
        assert_eq!(b.app.ir_a_enlace_lamina(), None);
        let (i, cuerpo) = (b.app.laminas().unwrap().actual, b.app.laminas().unwrap().texto.as_ref().unwrap().cuerpo);
        let e = b.app.laminas().unwrap().editor.as_mut().unwrap();
        assert_eq!(e.logico(i, cuerpo, 0), "La web");
        // Files and programs are not links.
        b.app.abrir_enlace_lamina();
        b.pintar();
        b.app.tecla(Tecla::Tab, Mods::default(), None);
        b.pintar();
        escribir(&mut b, "file:///etc/passwd");
        b.app.tecla(Tecla::Intro, Mods::default(), None);
        assert!(b.app.dialogo.is_some(), "refused");
    }

    #[test]
    fn el_mismo_atajo_en_textos() {
        let mut b = Banco::nuevo();
        b.accion(Accion::NuevoWord);
        escribir(&mut b, "Hola");
        b.app.tecla(Tecla::Letra('k'), Mods { ctrl: true, alt: true, ..Default::default() }, Some("k"));
        assert!(b.app.folio.dialogo.is_some(), "Writer's own hyperlink dialog");
        // Ctrl+K alone is still italic.
        b.app.tecla(Tecla::Esc, Mods::default(), None);
        assert_eq!(b.app.tecla_enlace(Tecla::Letra('k'), Mods { ctrl: true, ..Default::default() }), None);
    }
}
