//! Mail merge in the view: preview with a record's data, and access to the editor.
use super::*;
use documento::combinar::{sustituir_bloques, CampoVisto, Datos, Origen, Plantilla};
use documento::{parrafos, Bloque, Documento};
use std::collections::HashMap;

/// Pages showing a record's data. The document's own pages wait aside, untouched.
pub(crate) struct Previa {
    originales: Vec<Pagina>,
    sel: Option<(Pos, Pos)>,
    doc: Documento,
    hitos: maquetacion::Hitos,
    campos: HashMap<u32, Vec<CampoVisto>>,
    /// Body blocks that hold fields, as they are: section, index and content.
    bloques: Vec<(usize, usize, Bloque)>,
    fila: usize,
}

/// Replacements for one record, by paragraph.
fn cambios(c: &HashMap<u32, Vec<CampoVisto>>, d: &Datos, fila: usize) -> HashMap<u32, Vec<(u32, u32, String)>> {
    c.iter().map(|(p, v)| (*p, v.iter().map(|x| (x.a, x.b, x.campo.de(d, fila))).collect())).collect()
}

impl VistaWord {
    /// Shows the document with a record's data without changing it. Only blocks holding fields
    /// are laid out again, starting where they begin.
    pub fn poner_previa(&mut self, f: &mut Fuentes, d: &Datos, fila: usize) -> Result<(), String> {
        if let Some(p) = &mut self.previa {
            if p.fila == fila {
                return Ok(());
            }
            p.fila = fila;
            let c = cambios(&p.campos, d, fila);
            let mut pags = std::mem::take(&mut self.paginas);
            let mut todo = false;
            for (s, b, x) in &p.bloques {
                let mut x = x.clone();
                sustituir_bloques(std::slice::from_mut(&mut x), &c);
                p.doc.secciones[*s].bloques[*b] = x;
                // If a partial relayout fails, lay out everything at the end.
                todo = todo || !maquetacion::retocar(&p.doc, f, *s, *b, &mut pags, &mut p.hitos);
            }
            if todo {
                (pags, p.hitos) = maquetacion::maquetar_editable(&p.doc, f);
            }
            let (x, y) = (self.x, self.y);
            self.poner_paginas(pags);
            (self.x, self.y) = (x, y);
            return Ok(());
        }
        let e = self.edita.as_ref().ok_or("Pon el cursor en el documento para poder combinarlo")?;
        let mut campos: HashMap<u32, Vec<CampoVisto>> = HashMap::new();
        for c in e.ed.campos_combinar() {
            campos.entry(c.p).or_default().push(c);
        }
        if campos.is_empty() {
            return Err("El documento no tiene campos de combinación: ponlos con los botones del panel".into());
        }
        let mut doc = e.ed.doc.clone();
        let mut bloques = vec![];
        for (s, sec) in doc.secciones.iter().enumerate() {
            for (b, x) in sec.bloques.iter().enumerate() {
                let mut hay = false;
                parrafos(std::slice::from_ref(x), &mut |p| hay |= campos.contains_key(&p.id));
                if hay {
                    bloques.push((s, b, x.clone()));
                }
            }
        }
        let c = cambios(&campos, d, fila);
        for (s, b, _) in &bloques {
            sustituir_bloques(std::slice::from_mut(&mut doc.secciones[*s].bloques[*b]), &c);
        }
        let (pags, hitos) = maquetacion::maquetar_editable(&doc, f);
        let (x, y) = (self.x, self.y);
        let originales = std::mem::take(&mut self.paginas);
        let sel = self.sel.take();
        self.poner_paginas(pags);
        (self.x, self.y) = (x, y);
        self.previa = Some(Box::new(Previa { originales, sel, doc, hitos, campos, bloques, fila }));
        Ok(())
    }
    /// Back to the document as is, with the cursor where it was.
    pub fn salir_previa(&mut self) {
        if let Some(p) = self.previa.take() {
            let (x, y) = (self.x, self.y);
            self.poner_paginas(p.originales);
            (self.x, self.y, self.sel) = (x, y, p.sel);
        }
    }
    /// Record shown, if previewing.
    pub fn fila_previa(&self) -> Option<usize> {
        self.previa.as_ref().map(|p| p.fila)
    }
    pub fn origen_combinar(&mut self) -> Option<Origen> {
        self.edita.as_mut()?.ed.origen_combinar()
    }
    pub fn poner_origen_combinar(&mut self, o: Option<&Origen>) -> Result<(), String> {
        self.edita.as_mut().ok_or("sin editor")?.ed.poner_origen_combinar(o)
    }
    pub fn plantilla_combinar(&mut self) -> Result<Plantilla, String> {
        self.edita.as_mut().ok_or("sin editor")?.ed.plantilla_combinar()
    }
}
