//! Inserting and changing equations (OMML) with undo, keeping what was not touched.
use super::*;
use ecuaciones::omml::{conservar, escribir_fila, piezas, ESPACIO_M};
use ecuaciones::{Ecuacion, Fila};

impl Editor {
    /// The equation at a position of a paragraph, with the id of its `m:oMath`.
    pub fn ecuacion_en(&self, s: Sitio) -> Option<(u32, Arc<Ecuacion>)> {
        let p = self.parrafo(s.p)?;
        let mut pos = 0u32;
        for t in &p.trozos {
            if pos == s.i {
                if let Cont::Ecuacion(e) = &t.cont {
                    let id = tramos(&p.fuentes).find(|(a, f)| *a == s.i && f.largo == 1)?.1.id;
                    return (id != 0).then(|| (id, e.clone()));
                }
            }
            pos += t.cont.largo() as u32;
        }
        None
    }
    /// A new `m:oMath` with `f` as content. From `viejo`, the pieces that say the same are kept.
    fn omath(&mut self, viejo: Option<&Elem>, f: &Fila, medios_puntos: Option<u16>) -> Elem {
        let pre = viejo.map_or("m", |v| v.prefijo()).to_string();
        let mut raiz = match viejo {
            Some(v) => v.sin_hijos(),
            None => self.arbol.de_texto(&format!("<m:oMath xmlns:m=\"{ESPACIO_M}\"/>")),
        };
        let antiguos: Vec<&Elem> = viejo.map(|v| v.elems().collect()).unwrap_or_default();
        let plan = match viejo {
            Some(v) => conservar(&piezas(&v.a_nodo()), f),
            None => vec![None; f.len()],
        };
        for (e, k) in f.iter().zip(plan) {
            if let Some(a) = k.and_then(|k| antiguos.get(k)) {
                raiz.hijos.push(Hijo::E((*a).clone()));
                continue;
            }
            let mut s = format!("<m:oMath xmlns:m=\"{ESPACIO_M}\">{}</m:oMath>", escribir_fila(&vec![e.clone()], medios_puntos));
            if pre != "m" {
                s = s.replace("<m:", &format!("<{pre}:")).replace("</m:", &format!("</{pre}:")).replace(" m:", &format!(" {pre}:"));
            }
            let x = self.xml(&s);
            raiz.hijos.extend(x.hijos);
        }
        raiz
    }
    /// Puts an equation where the selection is. In an empty paragraph it becomes a display equation.
    pub fn insertar_ecuacion(&mut self, sel: Seleccion, f: &Fila) -> R<Seleccion> {
        if f.is_empty() {
            return Ok(sel);
        }
        self.paso(sel, false, |e| {
            let a = e.borrar_sel(sel)?;
            e.releer()?;
            let fu = e.fuentes(a.p);
            let vacio = largo(&fu) == 0;
            let (pp, i, mut x) = e.donde(a.p)?;
            // A mark is written and its run is swapped for the equation.
            e.insertar_en(&mut x, &fu, a.i, "\t");
            let viejos: HashSet<u32> = fu.iter().map(|y| y.id).collect();
            let mut tab = None;
            x.recorrer(&mut |y| {
                if y.es("tab") && !viejos.contains(&y.id) && y.id != 0 && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let c = tab.and_then(|t| x.camino(t)).filter(|c| c.len() >= 2).ok_or("no se puede poner la ecuación aquí")?;
            let mut m = e.omath(None, f, None);
            if vacio {
                let mut p = e.arbol.de_texto(&format!("<m:oMathPara xmlns:m=\"{ESPACIO_M}\"/>"));
                m.quitar_atr("xmlns:m");
                p.hijos.push(Hijo::E(m));
                m = p;
            }
            let (padre, k) = (&c[..c.len() - 2], c[c.len() - 2]);
            let h = x.en_mut(padre).and_then(|p| p.hijos.get_mut(k)).ok_or("no se puede poner la ecuación aquí")?;
            *h = Hijo::E(m);
            e.poner_parrafo(pp, i, x);
            let s = Sitio { p: a.p, i: a.i + 1 };
            Ok((s, s))
        })
    }
    /// Changes the equation `id` of the paragraph at `sel` for `f`.
    pub fn cambiar_ecuacion(&mut self, sel: Seleccion, id: u32, f: &Fila) -> R<Seleccion> {
        let p = sel.0.p;
        let tam = self.ecuacion_en(Sitio { p, i: self.ordenada(sel).0.i }).filter(|x| x.0 == id).and_then(|x| x.1.medios_puntos);
        self.paso(sel, false, |e| {
            let (pp, i, mut x) = e.donde(p)?;
            let viejo = x.buscar(id).filter(|v| v.local() == "oMath").cloned().ok_or("no se encuentra la ecuación")?;
            if f.is_empty() {
                quitar(&mut x, id);
            } else {
                let n = e.omath(Some(&viejo), f, tam);
                if let Some(v) = x.buscar_mut(id) {
                    *v = n;
                }
            }
            e.poner_parrafo(pp, i, x);
            Ok(sel)
        })
    }
}

#[cfg(test)]
mod pruebas {
    use crate::edicion::*;
    use crate::Cont;

    fn ecuaciones(e: &Editor) -> Vec<String> {
        let mut v = vec![];
        for s in &e.doc.secciones {
            crate::parrafos(&s.bloques, &mut |p| {
                for t in &p.trozos {
                    if let Cont::Ecuacion(x) = &t.cont {
                        v.push(ecuaciones::sintaxis::escribir(&x.raiz));
                    }
                }
            });
        }
        v
    }

    #[test]
    fn insertar_cambiar_deshacer_y_guardar() {
        let mut e = Editor::en_blanco();
        let s = e.inicio();
        let s = e.escribir((s, s), "Sea ", &[]).unwrap();
        let f = ecuaciones::sintaxis::leer("{a} over {b} + sqrt{x}");
        let s = e.insertar_ecuacion(s, &f).unwrap();
        assert_eq!(ecuaciones(&e), vec!["a over b + sqrt{x}"]);
        assert_eq!(e.logico(s.0.p), "Sea \u{1}");
        let s = e.escribir(s, " fin", &[]).unwrap();
        // The equation is found where it is, and changed in place.
        let a = crate::edicion::Sitio { p: s.0.p, i: 4 };
        let (id, _) = e.ecuacion_en(a).unwrap();
        let g = ecuaciones::sintaxis::leer("{a} over {b} - x^2");
        e.cambiar_ecuacion((a, crate::edicion::Sitio { i: 5, ..a }), id, &g).unwrap();
        assert_eq!(ecuaciones(&e), vec!["a over b - x^2"]);
        let b = e.bytes().unwrap();
        let x = String::from_utf8_lossy(&ooxml::Paquete::de_bytes(b.clone()).unwrap().parte("word/document.xml").unwrap()).to_string();
        assert!(x.contains("<m:oMath") && x.contains("<m:f>"), "{x}");
        e.deshacer(false).unwrap();
        assert_eq!(ecuaciones(&e), vec!["a over b + sqrt{x}"]);
        e.deshacer(false).unwrap();
        e.deshacer(false).unwrap();
        assert!(ecuaciones(&e).is_empty());
        // Saved and read again, the equation is still there.
        let mut e2 = Editor::nuevo(b).unwrap();
        assert_eq!(ecuaciones(&e2), vec!["a over b - x^2"]);
        // In an empty paragraph it is a display equation.
        let s = e2.final_();
        let s = e2.partir((s, s)).unwrap();
        e2.insertar_ecuacion(s, &ecuaciones::sintaxis::leer("x = 1")).unwrap();
        let b = e2.bytes().unwrap();
        let x = String::from_utf8_lossy(&ooxml::Paquete::de_bytes(b).unwrap().parte("word/document.xml").unwrap()).to_string();
        assert!(x.contains("<m:oMathPara"), "{x}");
    }
}
