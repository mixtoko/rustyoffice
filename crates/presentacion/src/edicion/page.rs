//! Document-wide settings of a drawing that live in `presentation.xml` and must be undoable: the
//! page size and the layer set. They are kept in the undo state (`Estado::doc`) and written into
//! `presentation.xml` only when saving. Also page names (`p:cSld name`).
use super::*;

/// Extension URI and namespace of RustyOffice's ODF attributes (as in `odf::laminas::extras`).
pub(crate) const ODF_URI: &str = "urn:rustyoffice:odf";
/// Smallest and largest page side, in points (as PowerPoint allows).
const MIN_SIDE: f32 = 72.;
const MAX_SIDE: f32 = 4032.;

/// A drawing layer: whether its shapes are shown, printed and can be changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub printable: bool,
    pub locked: bool,
}

/// What changed in `presentation.xml`; `None` is "as in the file".
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Doc {
    pub size: Option<(f32, f32)>,
    pub layers: Option<Vec<Layer>>,
}

/// Layers carried in `p:presentation`'s extension.
pub(crate) fn layers_in(pres: &Elem) -> Vec<Layer> {
    let Some(e) = pres.hijo("extLst").and_then(|l| l.elems().find(|e| e.es("ext") && e.atr("uri").as_deref() == Some(ODF_URI))).and_then(|e| e.hijo("layers")) else { return vec![] };
    e.elems().filter(|l| l.es("layer")).take(256).filter_map(|l| Some(Layer { name: l.atr("name").filter(|n| !n.is_empty())?, visible: l.atr("visible").as_deref() != Some("0"), printable: l.atr("printable").as_deref() != Some("0"), locked: l.atr("locked").as_deref() == Some("1") })).collect()
}

impl Editor {
    /// Page size as in the file, in points.
    fn file_size(&self) -> (f32, f32) {
        let s = self.pres.raiz.hijo("sldSz");
        let v = |k: &str| s.and_then(|s| s.atr(k)).and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 1.).map(|v| (v / EMU).min(5000.));
        (v("cx").unwrap_or(960.), v("cy").unwrap_or(540.))
    }
    /// After undo or redo: the reader draws at the size of the state.
    pub(crate) fn sync_doc(&mut self) {
        let (w, h) = self.estado.doc.as_ref().and_then(|d| d.size).unwrap_or_else(|| self.file_size());
        (self.lector.ancho, self.lector.alto) = (w, h);
        let l = self.capas();
        self.lector.layers = crate::LayerState { hidden: l.iter().filter(|l| !l.visible).map(|l| l.name.clone()).collect(), locked: l.iter().filter(|l| l.locked).map(|l| l.name.clone()).collect() };
    }
    /// Writes the state's settings into a copy of `presentation.xml` that is being saved.
    pub(crate) fn apply_doc(&self, pres: &mut Arbol) {
        let Some(d) = self.estado.doc.as_deref() else { return };
        if let Some((w, h)) = d.size {
            if let Some(s) = pres.raiz.hijo_mut("sldSz") {
                s.poner_atr("cx", &emu(w));
                s.poner_atr("cy", &emu(h));
                // A custom size: PowerPoint's names (A4, letter…) no longer apply.
                s.quitar_atr("type");
            }
        }
        if let Some(layers) = &d.layers {
            let pp = pres.raiz.prefijo().to_string();
            let n = |l: &str| if pp.is_empty() { l.to_string() } else { format!("{pp}:{l}") };
            if pres.raiz.hijo("extLst").is_none() {
                let e = pres.nuevo(&n("extLst"));
                insertar(&mut pres.raiz, e, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst"]);
            }
            let esc = ooxml::arbol::escapar;
            let v: String = layers.iter().map(|l| format!("<ro:layer name=\"{}\" visible=\"{}\" printable=\"{}\" locked=\"{}\"/>", esc(&l.name), l.visible as u8, l.printable as u8, l.locked as u8)).collect();
            let ext = pres.de_texto(&format!("<{}><ro:layers xmlns:ro=\"{ODF_URI}\">{v}</ro:layers></{}>", n("ext uri=\"urn:rustyoffice:odf\""), n("ext")));
            let l = pres.raiz.hijo_mut("extLst").expect("extLst");
            l.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("ext") && e.atr("uri").as_deref() == Some(ODF_URI)));
            if !layers.is_empty() {
                l.hijos.push(Hijo::E(ext));
            }
        }
    }
    fn change_doc(&mut self, f: impl FnOnce(&mut Doc)) -> R<()> {
        self.hacer(None, |e| {
            let mut d = e.estado.doc.as_deref().cloned().unwrap_or_default();
            f(&mut d);
            e.estado.doc = Some(Arc::new(d));
            // Every page looks different.
            e.estado.gen += 1;
            Ok(())
        })?;
        self.sync_doc();
        Ok(())
    }
    /// Changes the size of every page, in points; shapes stay where they are.
    pub fn poner_tamano(&mut self, w: f32, h: f32) -> R<()> {
        if !(w.is_finite() && h.is_finite()) || !(MIN_SIDE..=MAX_SIDE).contains(&w) || !(MIN_SIDE..=MAX_SIDE).contains(&h) {
            return Err("ese tamaño de página no vale".into());
        }
        if (w, h) == self.medidas() {
            return Ok(());
        }
        self.change_doc(|d| d.size = Some((w, h)))
    }
    /// The drawing's layers that are not standard ones with their usual settings.
    pub fn capas(&self) -> Vec<Layer> {
        match self.estado.doc.as_ref().and_then(|d| d.layers.clone()) {
            Some(v) => v,
            None => layers_in(&self.pres.raiz),
        }
    }
    pub fn poner_capas(&mut self, layers: Vec<Layer>) -> R<()> {
        self.change_doc(|d| d.layers = Some(layers))
    }
    /// Name of a page, if it has its own.
    pub fn nombre_pagina(&mut self, i: usize) -> Option<String> {
        let x = self.xml(i).ok()?;
        x.0.raiz.hijo("cSld")?.atr("name").filter(|n| !n.trim().is_empty())
    }
    /// Names a page; an empty name takes it away.
    pub fn poner_nombre_pagina(&mut self, i: usize, nombre: &str) -> R<()> {
        let nombre: String = nombre.chars().filter(|c| !c.is_control()).take(200).collect();
        let nombre = nombre.trim();
        if nombre.is_empty() && self.nombre_pagina(i).is_none() {
            return Ok(());
        }
        let otra = (0..self.num()).filter(|k| *k != i).find(|k| !nombre.is_empty() && self.nombre_pagina(*k).as_deref() == Some(nombre));
        if otra.is_some() {
            return Err("ya hay otra página con ese nombre".into());
        }
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let c = x.0.raiz.hijo_mut("cSld").ok_or("la página está dañada")?;
            if nombre.is_empty() {
                c.quitar_atr("name");
            } else {
                c.poner_atr("name", nombre);
            }
            Ok(())
        })
    }
}

/// The `ro:odf` element of a shape, made if it is not there.
fn odf_ext_mut<'a>(a: &mut Arbol, s: &'a mut Elem, pp: &str) -> Option<&'a mut Elem> {
    let nv = s.hijos.iter_mut().find_map(|h| match h {
        Hijo::E(e) if e.local().starts_with("nv") => Some(e),
        _ => None,
    })?;
    if nv.hijo("nvPr").is_none() {
        let e = a.nuevo(&format!("{pp}:nvPr"));
        nv.hijos.push(Hijo::E(e));
    }
    let nvpr = nv.hijo_mut("nvPr")?;
    if nvpr.hijo("extLst").is_none() {
        let e = a.nuevo(&format!("{pp}:extLst"));
        nvpr.hijos.push(Hijo::E(e));
    }
    let l = nvpr.hijo_mut("extLst")?;
    let tiene = l.elems().any(|e| e.es("ext") && e.atr("uri").as_deref() == Some(ODF_URI) && e.hijo("odf").is_some());
    if !tiene {
        l.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("ext") && e.atr("uri").as_deref() == Some(ODF_URI)));
        let e = a.de_texto(&format!("<{pp}:ext uri=\"{ODF_URI}\"><ro:odf xmlns:ro=\"{ODF_URI}\"/></{pp}:ext>"));
        l.hijos.push(Hijo::E(e));
    }
    l.elems_mut().find(|e| e.es("ext") && e.atr("uri").as_deref() == Some(ODF_URI))?.hijo_mut("odf")
}

impl Editor {
    /// Layer of a shape; `None` is the default one.
    pub fn capa_de(&mut self, i: usize, id: u32) -> Option<String> {
        let x = self.xml(i).ok()?;
        let s = arbol_de(&x.0.raiz)?.elems().find(|e| e.id == id)?;
        let nv = s.elems().find(|e| e.local().starts_with("nv"))?;
        let ext = nv.hijo("nvPr")?.hijo("extLst")?.elems().find(|e| e.es("ext") && e.atr("uri").as_deref() == Some(ODF_URI))?;
        ext.hijo("odf")?.atr("layer").filter(|l| !l.is_empty())
    }
    /// A dimension line from `a` to `b`, in points: arrows at both ends, its length drawn along
    /// it, on the `measurelines` layer as in LibreOffice. One undo step.
    pub fn insertar_cota(&mut self, i: usize, a: (f32, f32), b: (f32, f32)) -> R<u32> {
        self.agrupar(|e| {
            let id = e.insertar_linea(i, a, b, ["triangle", "triangle"], [None, None])?;
            e.hacer(None, |e| {
                let x = e.tocar(i)?;
                let pp = x.0.raiz.prefijo().to_string();
                let mut f = Self::forma_mut(&mut x.0, id)?.clone();
                f.recorrer_mut(&mut |c| {
                    if c.es("cNvPr") {
                        c.poner_atr("name", "Cota");
                    }
                });
                let o = odf_ext_mut(&mut x.0, &mut f, &pp).ok_or("la forma está dañada")?;
                o.poner_atr("measure", "1");
                o.poner_atr("layer", "measurelines");
                *Self::forma_mut(&mut x.0, id)? = f;
                Ok(())
            })?;
            Ok(id)
        })
    }
    /// Moves shapes to a layer (`None`: the default one).
    pub fn poner_capa(&mut self, i: usize, ids: &[u32], capa: Option<&str>) -> R<()> {
        if ids.is_empty() {
            return Err("elige antes una forma".into());
        }
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pp = x.0.raiz.prefijo().to_string();
            for id in ids {
                let mut f = Self::forma_mut(&mut x.0, *id)?.clone();
                let o = odf_ext_mut(&mut x.0, &mut f, &pp).ok_or("la forma está dañada")?;
                match capa {
                    Some(c) => o.poner_atr("layer", c),
                    None => o.quitar_atr("layer"),
                }
                *Self::forma_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pres_xml(b: Vec<u8>) -> String {
        let mut q = Paquete::de_bytes(b).unwrap();
        String::from_utf8(q.parte("ppt/presentation.xml").unwrap()).unwrap()
    }

    #[test]
    fn page_size_names_and_layers_undo_and_save() {
        let mut e = Editor::dibujo_en_blanco();
        let (w, h) = e.medidas();
        let v0 = e.version(0);
        e.poner_tamano(h, w).unwrap();
        assert_eq!(e.medidas(), (h, w));
        assert_ne!(e.version(0), v0, "the page is drawn again");
        let mut f = dibujo::Fuentes::default();
        let p = e.pagina(0, &mut f).unwrap();
        assert_eq!((p.ancho, p.alto), (h, w));
        assert!(e.poner_tamano(10., 10.).is_err());
        e.poner_nombre_pagina(0, " Plano  ").unwrap();
        assert_eq!(e.nombre_pagina(0).as_deref(), Some("Plano"));
        let i = e.nueva_diapositiva(Some(0), 0).unwrap();
        assert!(e.poner_nombre_pagina(i, "Plano").is_err());
        e.poner_capas(vec![Layer { name: "Notas <1>".into(), visible: false, printable: true, locked: false }]).unwrap();
        let s = pres_xml(e.bytes().unwrap());
        assert!(s.contains(&format!("cx=\"{}\"", emu(h))) && s.contains("<ro:layer name=\"Notas &lt;1&gt;\" visible=\"0\""), "{s}");
        // Read back from the file.
        let mut otra = Editor::nuevo(e.bytes().unwrap()).unwrap();
        assert_eq!(otra.medidas(), (h, w));
        assert_eq!(otra.capas().len(), 1);
        assert_eq!(otra.nombre_pagina(0).as_deref(), Some("Plano"));
        // Undo, step by step.
        assert!(e.deshacer(false));
        assert!(e.capas().is_empty());
        e.deshacer(false);
        e.deshacer(false);
        assert_eq!(e.nombre_pagina(0), None);
        e.deshacer(false);
        assert_eq!(e.medidas(), (w, h));
        assert!(e.deshacer(true));
        assert_eq!(e.medidas(), (h, w));
        // Removing the name.
        otra.poner_nombre_pagina(0, "").unwrap();
        assert_eq!(otra.nombre_pagina(0), None);
    }

    /// A new document only lives in memory: saving, undoing and saving again keeps every part.
    #[test]
    fn saving_after_undo_keeps_new_documents_whole() {
        for mut e in [Editor::en_blanco(), Editor::dibujo_en_blanco()] {
            e.insertar_geometria(0, "R", "rect", [1., 1., 10., 10.]).unwrap();
            e.bytes().unwrap();
            e.deshacer(false);
            let b = e.bytes().unwrap();
            assert!(Paquete::de_bytes(b.clone()).unwrap().parte("ppt/slides/slide1.xml").is_ok());
            assert!(Editor::nuevo(b).is_ok());
        }
    }

    #[test]
    fn hidden_layers_are_not_drawn_and_locked_ones_not_offered() {
        let mut e = Editor::dibujo_en_blanco();
        let a = e.insertar_geometria(0, "A", "rect", [10., 10., 50., 50.]).unwrap();
        let b = e.insertar_geometria(0, "B", "ellipse", [100., 10., 50., 50.]).unwrap();
        let mut f = dibujo::Fuentes::default();
        e.poner_capa(0, &[a], Some("Notas")).unwrap();
        e.poner_capa(0, &[b], Some("Fijas")).unwrap();
        assert_eq!(e.capa_de(0, a).as_deref(), Some("Notas"));
        // Twice: the extension is reused.
        e.poner_capa(0, &[a], Some("Notas")).unwrap();
        let x = String::from_utf8(e.xml(0).unwrap().0.escribir()).unwrap();
        assert_eq!(x.matches("<ro:odf ").count(), 2, "{x}");
        let n = e.pagina(0, &mut f).unwrap().ordenes.len();
        e.poner_capas(vec![Layer { name: "Notas".into(), visible: false, printable: true, locked: false }, Layer { name: "Fijas".into(), visible: true, printable: true, locked: true }]).unwrap();
        let (p, v) = e.dibujar(0, &mut f).unwrap();
        assert!(p.ordenes.len() < n, "the hidden shape is not drawn");
        assert!(v.is_empty(), "neither is offered: one hidden, one locked");
        // Back to the default layer.
        e.poner_capa(0, &[b], None).unwrap();
        assert_eq!(e.capa_de(0, b), None);
        assert_eq!(e.dibujar(0, &mut f).unwrap().1.len(), 1);
        e.deshacer(false);
        e.deshacer(false);
        assert_eq!(e.dibujar(0, &mut f).unwrap().1.len(), 2);
    }

    #[test]
    fn dimension_lines_show_their_length() {
        let mut e = Editor::dibujo_en_blanco();
        let id = e.insertar_cota(0, (100., 100.), (100. + 72. / 2.54 * 4., 100.)).unwrap();
        let x = String::from_utf8(e.xml(0).unwrap().0.escribir()).unwrap();
        assert!(x.contains("name=\"Cota\"") && x.contains("measure=\"1\" layer=\"measurelines\""), "{x}");
        let p = e.pagina(0, &mut dibujo::Fuentes::default()).unwrap();
        assert!(p.ordenes.iter().any(|o| matches!(o, Orden::Texto { forma, .. } if &*forma.texto == "4,00 cm")));
        // Moving an end changes the length.
        e.poner_extremos(0, id, (100., 100.), (100., 100. + 72. / 2.54 * 2.5), [None, None]).unwrap();
        let p = e.pagina(0, &mut dibujo::Fuentes::default()).unwrap();
        assert!(p.ordenes.iter().any(|o| matches!(o, Orden::Texto { forma, giro, .. } if &*forma.texto == "2,50 cm" && (giro - 90.).abs() < 0.1)));
        assert!(e.deshacer(false) && e.deshacer(false));
        assert!(!e.deshacer(false), "one step to insert it");
    }
}
