//! Footnotes and endnotes: inserted at the cursor and their text is edited in place.
use super::comentarios::meter_en;
use super::*;

impl Editor {
    /// Inserts a note at the cursor and leaves the cursor in its text.
    pub fn insertar_nota(&mut self, sel: Seleccion, final_: bool) -> R<Seleccion> {
        let (tipo, plural) = if final_ { ("endnote", "endnotes") } else { ("footnote", "footnotes") };
        if !self.en_cuerpo(sel.1.p) {
            return Err("las notas solo se ponen en el texto del documento".into());
        }
        let vacia = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:{plural} xmlns:w=\"{W}\">\
             <w:{tipo} w:type=\"separator\" w:id=\"-1\"><w:p><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:r><w:separator/></w:r></w:p></w:{tipo}>\
             <w:{tipo} w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:r><w:continuationSeparator/></w:r></w:p></w:{tipo}></w:{plural}>"
        );
        let mime = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{plural}+xml");
        let k = self.parte_editable(plural, plural, &mime, &vacia, None)?;
        let mut max = 0i64;
        self.otras[k].arbol.raiz.recorrer(&mut |x| {
            if x.es(tipo) {
                max = max.max(x.atr("id").and_then(|v| v.parse().ok()).unwrap_or(0));
            }
        });
        let id = (max + 1).to_string();
        let mut dentro = 0;
        let r = self.paso(sel, false, |e| {
            let a = e.borrar_sel(sel)?;
            e.releer()?;
            let a = e.fuera_de_borrado(a);
            let refe = e.xml(&format!("<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:{tipo}Reference w:id=\"{id}\"/></w:r>"));
            let (pp, i, mut x) = e.donde(a.p)?;
            let mut f = e.fuentes(a.p);
            meter_en(&mut e.arbol, &mut x, &mut f, a.i, vec![refe]);
            e.poner_parrafo(pp, i, x);
            let nota = e.xml(&format!(
                "<w:{tipo} w:id=\"{id}\"><w:p><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
                 <w:r><w:rPr><w:vertAlign w:val=\"superscript\"/><w:sz w:val=\"20\"/></w:rPr><w:{tipo}Ref/></w:r>\
                 <w:r><w:rPr><w:sz w:val=\"20\"/></w:rPr><w:t xml:space=\"preserve\"> </w:t></w:r></w:p></w:{tipo}>"
            ));
            dentro = nota.elems().find(|p| p.es("p")).map_or(0, |p| p.id);
            let raiz = &e.otras[k].arbol.raiz;
            let (rid, n) = (raiz.id, raiz.hijos.len());
            e.sust(rid, n, 0, vec![Hijo::E(nota)]);
            let s = Sitio { p: a.p, i: a.i + 1 };
            Ok((s, s))
        })?;
        // The cursor ends up in the text of the note, after the space.
        let s = Sitio { p: dentro, i: self.largo(dentro) };
        Ok(if self.existe(s) { (s, s) } else { r })
    }
    /// Text paragraph a note leads to: that of its reference, to come back from the note.
    pub fn referencia_de_nota(&self, p: u32) -> Option<Sitio> {
        let g = *self.grupos.get(&p)?;
        let n = self.doc.notas.get(g.checked_sub(1)? as usize)?;
        let tipo = if n.final_ { "endnoteReference" } else { "footnoteReference" };
        let mut r = None;
        self.arbol.raiz.recorrer(&mut |x| {
            if r.is_none() && x.es(tipo) && x.atr("id").as_deref() == Some(n.id.as_str()) {
                r = Some(x.id);
            }
        });
        let r = r?;
        let par = self.ids.iter().find(|q| self.arbol.raiz.buscar(**q).is_some_and(|e| e.buscar(r).is_some()))?;
        let f = self.fuentes(*par);
        let i = tramos(&f).find(|(_, x)| self.arbol.raiz.buscar(*par).and_then(|e| e.buscar(r)).is_some_and(|y| y.buscar(x.id).is_some() || x.id == r)).map(|(a, x)| a + x.largo);
        Some(Sitio { p: *par, i: i.unwrap_or(0) })
    }
}
