//! The picture watermark: in every header, behind the text, centred on the page, as Word writes it.
use super::*;

/// A picture for the watermark.
pub struct PictureWatermark {
    pub bytes: Vec<u8>,
    /// `png`, `jpg`, `gif` or `bmp`.
    pub ext: &'static str,
    /// Size in pixels.
    pub width: u32,
    pub height: u32,
    /// Lighter, as Word's "washout".
    pub washout: bool,
}

impl Editor {
    /// Puts a picture as the watermark of the whole document (taking away any other); `None`
    /// takes away the watermark, whichever it is.
    pub fn set_picture_watermark(&mut self, sel: Seleccion, pic: Option<PictureWatermark>) -> R<Seleccion> {
        // Any watermark goes away first; a header is made if there is none.
        self.marca_agua(sel, None)?;
        let Some(pic) = pic else { return Ok(sel) };
        let mut new = None;
        if self.doc.secciones.first().is_some_and(|s| s.cabeceras[0].is_none()) {
            new = Some(self.zona_vacia(false)?);
        }
        let first = self.primera_seccion();
        if let Some(rel) = &new {
            self.en_seccion((first, first), |e, s| {
                let x = e.xml(&format!("<w:headerReference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"default\" r:id=\"{rel}\"/>"));
                s.hijos.insert(0, Hijo::E(x));
                Ok(())
            })?;
        }
        let parts = self.partes_cabecera();
        // As big as fits the text area, keeping its shape.
        let s = self.doc.secciones.first();
        let (aw, ah) = s.map_or((451., 648.), |s| (s.ancho - s.margen[1] - s.margen[3], s.alto - s.margen[0] - s.margen[2]));
        let (pw, ph) = (pic.width.max(1) as f32, pic.height.max(1) as f32);
        let k = (aw.max(36.) / pw).min(ah.max(36.) / ph);
        let (w, h) = (pw * k, ph * k);
        let mime = if pic.ext == "jpg" { "image/jpeg".to_string() } else { format!("image/{}", pic.ext) };
        let mut rels = vec![];
        self.q.renovar();
        for &i in &parts {
            let from = self.otras[i].nombre.clone();
            let dir = from.rsplit_once('/').map_or("word", |d| d.0).to_string();
            let n = (1..).find(|n| !self.q.existe(&format!("{dir}/media/watermark{n}.{}", pic.ext))).unwrap_or(1);
            let rel = ooxml::partes::anadir_parte(&mut self.q, &from, &format!("{dir}/media/watermark{n}.{}", pic.ext), pic.bytes.clone(), "image", &mime).map_err(err)?;
            rels.push((i, rel));
        }
        let wash = if pic.washout { " gain=\"19661f\" blacklevel=\"22938f\"" } else { "" };
        self.paso(sel, false, |e| {
            for (n, (k, rel)) in rels.into_iter().enumerate() {
                let run = e.xml(&format!(
                    "<w:r><w:rPr><w:noProof/></w:rPr><w:pict xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
<v:shapetype id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\" o:preferrelative=\"t\" path=\"m@4@5l@4@11@9@11@9@5xe\" filled=\"f\" stroked=\"f\"><v:stroke joinstyle=\"miter\"/><v:path o:extrusionok=\"f\" gradientshapeok=\"t\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" aspectratio=\"t\"/></v:shapetype>\
<v:shape id=\"WordPictureWatermark{}\" o:spid=\"_x0000_s{}\" type=\"#_x0000_t75\" style=\"position:absolute;margin-left:0;margin-top:0;width:{w:.1}pt;height:{h:.1}pt;z-index:-251657216;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin\" o:allowincell=\"f\"><v:imagedata r:id=\"{rel}\" o:title=\"\"{wash}/></v:shape></w:pict></w:r>",
                    n + 1,
                    3049 + n
                ));
                let root = &e.otras[k].arbol.raiz;
                let id = root.id;
                let p = root.elems().find(|x| x.es("p")).map(|p| (p.id, p.hijos.iter().position(|h| matches!(h, Hijo::E(x) if !x.es("pPr"))).unwrap_or(p.hijos.len())));
                match p {
                    Some((id, i)) => e.sust(id, i, 0, vec![Hijo::E(run)]),
                    None => {
                        let mut p = e.e("p", &[]);
                        p.hijos.push(Hijo::E(run));
                        e.sust(id, 0, 0, vec![Hijo::E(p)]);
                    }
                }
            }
            Ok(sel)
        })?;
        // One step to undo, with the removal and the new header.
        self.juntar_pasos();
        if new.is_some() {
            self.juntar_pasos();
        }
        Ok(sel)
    }

    /// Whether the document has a picture watermark, and if it is washed out.
    pub fn picture_watermark(&self) -> Option<bool> {
        let mut r = None;
        for s in &self.doc.secciones {
            for z in s.cabeceras.iter().flatten() {
                parrafos(z, &mut |p| {
                    for t in &p.trozos {
                        if let Cont::Objeto(o) = &t.cont {
                            match &o.dibujo {
                                Dibujo::Washout(_) if o.ancla.as_ref().is_some_and(|a| a.detras) => r = r.or(Some(true)),
                                Dibujo::Imagen { .. } if o.ancla.as_ref().is_some_and(|a| a.detras) => r = r.or(Some(false)),
                                _ => {}
                            }
                        }
                    }
                });
            }
        }
        r
    }
}
