//! Paste HTML from other applications and copy the selection as HTML.
use super::*;
use crate::html::{BloqueHtml, TrozoHtml};

impl Editor {
    /// Heading style of the document for a level (0 is Heading 1), creating it if there is none.
    fn estilo_titulo(&mut self, n: u8) -> Option<String> {
        let nombre = format!("heading {}", n + 1);
        let estilos = self.parte_de("styles").and_then(|p| self.q.xml(&p).ok());
        if let Some(e) = &estilos {
            let id = e.todos("style").find(|s| {
                s.atr("type") == Some("paragraph") && (s.hijo("name").and_then(|x| x.atr("val")).is_some_and(|v| v.eq_ignore_ascii_case(&nombre)) || s.hijo("pPr").and_then(|p| p.hijo("outlineLvl")).and_then(|o| o.num::<u8>("val")) == Some(n))
            });
            if let Some(id) = id.and_then(|s| s.atr("styleId")) {
                return Some(id.to_string());
            }
        }
        self.estilo_id(&format!("+{nombre}")).ok()
    }
    fn tiradas_html(&mut self, v: &[TrozoHtml], base: Option<&Elem>) -> R<Vec<Hijo>> {
        let mut o: Vec<Hijo> = vec![];
        let mut enlace: Option<(String, Elem)> = None;
        for t in v {
            let mut r = self.tirada(&t.texto.replace('\n', " "), base);
            let mut f = vec![];
            for (si, x) in [(t.negrita, FormatoC::Negrita(true)), (t.cursiva, FormatoC::Cursiva(true)), (t.subrayado, FormatoC::Subrayado(true)), (t.tachado, FormatoC::Tachado(true))] {
                if si {
                    f.push(x);
                }
            }
            if t.enlace.is_some() {
                f.extend([FormatoC::Color(Some(0x0563C1)), FormatoC::Subrayado(true)]);
            }
            if !f.is_empty() {
                self.formatear_tirada(&mut r, &f);
            }
            if enlace.as_ref().map(|e| &e.0) != t.enlace.as_ref() {
                if let Some((_, h)) = enlace.take() {
                    o.push(Hijo::E(h));
                }
                if let Some(d) = &t.enlace {
                    enlace = Some((d.clone(), self.elem_enlace_pub(d)?));
                }
            }
            match &mut enlace {
                Some((_, h)) => h.hijos.push(Hijo::E(r)),
                None => o.push(Hijo::E(r)),
            }
        }
        if let Some((_, h)) = enlace {
            o.push(Hijo::E(h));
        }
        Ok(o)
    }
    /// Pastes HTML with its format: paragraphs, headings, lists and simple tables.
    pub fn pegar_html(&mut self, sel: Seleccion, html: &str) -> R<Seleccion> {
        let v = crate::html::leer(html);
        if v.is_empty() {
            return Err("no hay nada que pegar".into());
        }
        let (a, _) = self.ordenada(sel);
        let base = {
            let f = self.fuentes(a.p);
            self.raiz(a.p).buscar(a.p).and_then(|p| formato_en(p, &f, a.i))
        };
        // No bold or anything else coming from the place: the HTML sets that.
        let base = base.map(|mut b| {
            b.hijos.retain(|h| !matches!(h, Hijo::E(x) if matches!(x.local(), "b" | "bCs" | "i" | "iCs" | "u" | "strike" | "dstrike" | "color" | "highlight" | "shd" | "rStyle" | "vertAlign")));
            b
        });
        let mut titulos: [Option<String>; 3] = Default::default();
        let mut listas: [Option<i64>; 2] = [None, None];
        let mut elems = vec![];
        for b in &v {
            match b {
                BloqueHtml::Parrafo { titulo, lista, trozos } => {
                    let mut p = self.e("p", &[]);
                    let mut q = self.e("pPr", &[]);
                    if let Some(n) = titulo {
                        let k = *n.min(&2) as usize;
                        if titulos[k].is_none() {
                            titulos[k] = self.estilo_titulo(k as u8);
                        }
                        if let Some(id) = &titulos[k] {
                            let s = self.e("pStyle", &[("val", id)]);
                            q.hijos.push(Hijo::E(s));
                        }
                    }
                    if let Some(num) = lista {
                        let k = *num as usize;
                        if listas[k].is_none() {
                            listas[k] = self.lista(*num, None).ok();
                        }
                        if let Some(n) = listas[k] {
                            let x = self.xml(&format!("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{n}\"/></w:numPr>"));
                            insertar(&mut q, x, ORDEN_P);
                        }
                    }
                    p.hijos.push(Hijo::E(q));
                    let r = self.tiradas_html(trozos, if titulo.is_some() { None } else { base.as_ref() })?;
                    p.hijos.extend(r);
                    elems.push(p);
                }
                BloqueHtml::Tabla(filas) => {
                    let cols = filas.iter().map(|f| f.len()).max().unwrap_or(1).clamp(1, 64);
                    let ancho = self.doc.secciones.first().map_or(451., |s| s.ancho - s.margen[1] - s.margen[3]).max(72.);
                    let w = (ancho * 20. / cols as f32) as i32;
                    let lados: String = ["top", "left", "bottom", "right", "insideH", "insideV"].iter().map(|l| format!("<w:{l} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>")).collect();
                    let mut t = self.xml(&format!(
                        "<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>{lados}</w:tblBorders><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>{}</w:tblGrid></w:tbl>",
                        format!("<w:gridCol w:w=\"{w}\"/>").repeat(cols)
                    ));
                    for f in filas {
                        let mut tr = self.e("tr", &[]);
                        for k in 0..cols {
                            let mut tc = self.xml(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/></w:pPr></w:p></w:tc>"));
                            if let Some(c) = f.get(k) {
                                let r = self.tiradas_html(c, base.as_ref())?;
                                if let Some(p) = tc.elems_mut().find(|x| x.es("p")) {
                                    p.hijos.extend(r);
                                }
                            }
                            tr.hijos.push(Hijo::E(tc));
                        }
                        t.hijos.push(Hijo::E(tr));
                    }
                    elems.push(t);
                }
            }
        }
        // It is pasted between paragraphs: before and after a table one is needed.
        if elems.first().is_some_and(|e| e.es("tbl")) {
            let p = self.e("p", &[]);
            elems.insert(0, p);
        }
        if elems.last().is_some_and(|e| e.es("tbl")) {
            let p = self.e("p", &[]);
            elems.push(p);
        }
        self.pegar(sel, &Recorte(elems))
    }
    /// The selection as HTML, to paste it with format in other applications.
    pub fn html_de(&self, sel: Seleccion) -> String {
        let (a, b) = self.ordenada(sel);
        let mut o = String::new();
        for p in self.abarca((a, b)) {
            let Some(par) = self.parrafo(p) else { continue };
            let (d, h) = (if p == a.p { a.i as usize } else { 0 }, if p == b.p { b.i as usize } else { usize::MAX });
            let x = crate::exportar::parrafo_html(par, d, h);
            let et = match par.prop.esquema {
                Some(n) if n < 6 && (a.p != b.p) => format!("h{}", n + 1),
                _ => "p".into(),
            };
            o.push_str(&format!("<{et}>{x}</{et}>"));
        }
        format!("<html><head><meta charset=\"utf-8\"></head><body><!--StartFragment-->{o}<!--EndFragment--></body></html>")
    }
}
