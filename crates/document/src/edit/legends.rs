//! Captions (numbered with a `SEQ` field) and the table of figures built from them.
use super::*;

/// The sequence name of a caption label: what Word and LibreOffice accept as an identifier.
pub fn nombre_secuencia(etiqueta: &str) -> String {
    let n: String = etiqueta.trim().chars().take(40).map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    if n.is_empty() { "Ilustracion".into() } else { n }
}

/// Whether a field instruction is `SEQ nombre`.
fn es_secuencia(instr: &str, nombre: &str) -> bool {
    let mut t = instr.split_whitespace();
    t.next().is_some_and(|x| x.eq_ignore_ascii_case("SEQ")) && t.next().is_some_and(|x| x.trim_matches('"') == nombre)
}

/// Whether the paragraph holds a `SEQ nombre` field, simple or complex.
fn tiene_secuencia(x: &Elem, nombre: &str) -> bool {
    let mut si = false;
    x.recorrer(&mut |y| {
        if (y.es("fldSimple") && y.atr("instr").is_some_and(|i| es_secuencia(&i, nombre))) || (y.es("instrText") && es_secuencia(&y.texto(), nombre)) {
            si = true;
        }
    });
    si
}

impl Editor {
    fn parrafos_con_secuencia(&self, nombre: &str) -> Vec<u32> {
        self.ids.iter().copied().filter(|p| self.donde(*p).is_ok_and(|(_, _, x)| tiene_secuencia(&x, nombre))).collect()
    }

    /// Adds a caption paragraph («Ilustración 3: texto») below the paragraph at the cursor,
    /// or below the table it is in, and renumbers the captions after it.
    pub fn insertar_leyenda(&mut self, sel: Seleccion, etiqueta: &str, texto: &str) -> R<Seleccion> {
        let etiqueta: String = etiqueta.chars().filter(|c| !c.is_control()).take(40).collect();
        let texto: String = texto.chars().filter(|c| !c.is_control()).take(1000).collect();
        let nombre = nombre_secuencia(&etiqueta);
        let p = sel.1.p;
        let k = *self.orden.get(&p).ok_or("el cursor no está en el documento")?;
        // Below the outermost table holding the cursor, else below its paragraph.
        let r = self.raiz(p);
        let c = r.camino(p).ok_or("el cursor no está en el documento")?;
        let (padre, i) = match (1..c.len()).find(|n| r.en(&c[..*n]).is_some_and(|x| x.es("tbl"))) {
            Some(n) => (r.en(&c[..n - 1]).ok_or("tabla sin padre")?.id, c[n - 1]),
            None => {
                let (pp, i, _) = self.donde(p)?;
                (pp, i)
            }
        };
        let con = self.parrafos_con_secuencia(&nombre);
        let antes = con.iter().filter(|q| self.orden.get(q).is_some_and(|o| *o <= k)).count();
        let despues: Vec<u32> = con.iter().copied().filter(|q| self.orden.get(q).is_some_and(|o| *o > k)).collect();
        let estilo = self.estilos().into_iter().find(|e| e.0 == "+caption" || e.1 == "Leyenda").map(|e| e.0);
        self.paso(sel, false, |e| {
            // Later captions move up by one (only simple fields carry a result we can renumber).
            for (j, q) in despues.iter().enumerate() {
                let (pp, i, mut x) = e.donde(*q)?;
                let n = (antes + j + 2).to_string();
                let mut cambia = false;
                for f in x.elems_mut().filter(|f| f.es("fldSimple") && f.atr("instr").is_some_and(|i| es_secuencia(&i, &nombre))) {
                    if let Some(t) = f.elems_mut().filter(|r| r.es("r")).find_map(|r| r.elems_mut().find(|t| t.es("t"))) {
                        poner_t(t, &n);
                        cambia = true;
                    }
                }
                if cambia {
                    e.poner_parrafo(pp, i, x);
                }
            }
            let id = match &estilo {
                Some(k) => Some(e.estilo_id(k)?),
                None => None,
            };
            let ppr = id.map_or(String::new(), |id| format!("<w:pPr><w:pStyle w:val=\"{}\"/></w:pPr>", ooxml::arbol::escapar(&id)));
            let resto = if texto.trim().is_empty() { String::new() } else { format!(": {}", texto.trim()) };
            let x = e.xml(&format!(
                "<w:p>{ppr}<w:r><w:t xml:space=\"preserve\">{} </w:t></w:r><w:fldSimple w:instr=\" SEQ {nombre} \\* ARABIC \"><w:r><w:t>{}</w:t></w:r></w:fldSimple><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                ooxml::arbol::escapar(&etiqueta),
                antes + 1,
                ooxml::arbol::escapar(&resto)
            ));
            let nuevo = x.id;
            e.sust(padre, i + 1, 0, vec![Hijo::E(x)]);
            let s = Sitio { p: nuevo, i: 0 };
            Ok((s, s))
        })
    }

    /// The table of figures that is already there for `nombre`: its element and place in the body.
    fn tabla_ilustraciones_actual(&self, nombre: &str) -> Option<(u32, usize)> {
        let cuerpo = self.arbol.raiz.hijo("body")?;
        cuerpo.hijos.iter().enumerate().find_map(|(i, h)| {
            let Hijo::E(x) = h else { return None };
            let g = x.hijo("sdtPr")?.hijo("docPartObj")?.hijo("docPartGallery")?.atr("val")?;
            let mut suyo = false;
            x.recorrer(&mut |y| {
                if y.es("instrText") && y.texto().contains(&format!("\\c \"{nombre}\"")) {
                    suyo = true;
                }
            });
            (x.es("sdt") && g == "Table of Figures" && suyo).then_some((cuerpo.id, i))
        })
    }

    /// Puts the table of figures for a caption label before the cursor, or updates it.
    /// `pagina` gives the page of a paragraph.
    pub fn insertar_tabla_ilustraciones(&mut self, sel: Seleccion, etiqueta: &str, titulo: &str, pagina: &dyn Fn(u32) -> Option<usize>) -> R<Seleccion> {
        let nombre = nombre_secuencia(etiqueta);
        let titulo: String = titulo.chars().filter(|c| !c.is_control()).take(200).collect();
        let entradas: Vec<(u32, String)> = self.parrafos_con_secuencia(&nombre).into_iter().filter_map(|p| Some((p, self.parrafo(p)?.texto()))).take(5000).collect();
        let hacer = |e: &mut Editor| -> R<Elem> {
            let ancho = e.doc.secciones.first().map_or(451., |s| s.ancho - s.margen[1] - s.margen[3]);
            let pos = ((ancho * 20.) as i32).to_string();
            let mut sdt = e.xml("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Figures\"/></w:docPartObj></w:sdtPr><w:sdtContent/></w:sdt>");
            let mut cont = vec![];
            if !titulo.trim().is_empty() {
                let mut t = e.xml("<w:p><w:pPr><w:spacing w:before=\"240\" w:after=\"120\"/></w:pPr></w:p>");
                let r = e.xml("<w:r><w:rPr><w:b/><w:sz w:val=\"28\"/></w:rPr></w:r>");
                let mut r = r;
                r.hijos.extend(e.contenido(titulo.trim()));
                t.hijos.push(Hijo::E(r));
                cont.push(t);
            }
            let mut par = e.xml(&format!("<w:p><w:pPr><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{pos}\"/></w:tabs><w:spacing w:after=\"60\"/></w:pPr></w:p>"));
            par.hijos.extend(e.campo_inicio(&format!("TOC \\h \\z \\c \"{nombre}\"")));
            let n = entradas.len();
            for (k, (p, texto)) in entradas.iter().enumerate() {
                if k > 0 {
                    par = e.xml(&format!("<w:p><w:pPr><w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{pos}\"/></w:tabs><w:spacing w:after=\"60\"/></w:pPr></w:p>"));
                }
                let marca = e.marca_indice(*p);
                let mut h = e.e("hyperlink", &[("anchor", &marca), ("history", "1")]);
                let t = e.tirada(texto, None);
                let tab = e.tirada("\t", None);
                let num = e.tirada(&pagina(*p).map_or("?".into(), |n| n.to_string()), None);
                h.hijos.extend([Hijo::E(t), Hijo::E(tab), Hijo::E(num)]);
                par.hijos.push(Hijo::E(h));
                if k + 1 < n {
                    cont.push(par.clone());
                }
            }
            if n == 0 {
                let r = e.tirada("No hay leyendas de este tipo.", None);
                par.hijos.push(Hijo::E(r));
            }
            let fin = e.xml("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
            par.hijos.push(Hijo::E(fin));
            cont.push(par);
            if let Some(c) = sdt.hijo_mut("sdtContent") {
                c.hijos = cont.into_iter().map(Hijo::E).collect();
            }
            Ok(sdt)
        };
        if let Some((cuerpo, i)) = self.tabla_ilustraciones_actual(&nombre) {
            return self.paso(sel, false, |e| {
                let x = hacer(e)?;
                e.sust(cuerpo, i, 1, vec![Hijo::E(x)]);
                Ok(sel)
            });
        }
        let cuerpo = self.arbol.raiz.hijo("body").map(|b| b.id).ok_or("el documento no tiene cuerpo")?;
        let (padre, i, _) = self.donde(sel.1.p)?;
        if padre != cuerpo {
            return Err("el índice va fuera de tablas y cuadros".into());
        }
        self.paso(sel, false, |e| {
            let x = hacer(e)?;
            e.sust(cuerpo, i, 0, vec![Hijo::E(x)]);
            Ok(sel)
        })
    }
}
