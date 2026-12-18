//! Cell hyperlinks: to a web page, to an email address or to another place in the workbook.
use crate::edicion::{err, Editor, R};
use crate::validacion::restar;
use crate::volcar::{alrededor, insertar, ORDEN};
use crate::{Enlace, Estilizar, Libro, Rango};
use ooxml::arbol::{Elem, Hijo};
use ooxml::partes::{editar, rels_de};
use std::collections::BTreeSet;
use std::sync::Arc;

const TIPO: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// What is stored for a typed target: web or email outside, `#Hoja!A1` inside.
pub fn destino_valido(d: &str) -> Result<String, String> {
    let d = d.trim();
    if d.is_empty() {
        return Err("Escribe a dónde lleva el enlace".into());
    }
    if let Some(x) = d.strip_prefix('#') {
        return if x.trim().is_empty() { Err("Escribe la celda o el nombre al que lleva".into()) } else { Ok(d.to_string()) };
    }
    let l = d.to_ascii_lowercase();
    let d = if l.starts_with("www.") { format!("https://{d}") } else if !l.contains(':') && d.contains('@') && !d.contains(' ') { format!("mailto:{d}") } else { d.to_string() };
    if ooxml::enlace_seguro(&d) && d.len() < 2000 {
        Ok(d)
    } else {
        Err("Solo se admiten enlaces web (http, https), de correo (mailto) o a un sitio del libro (#Hoja!A1)".into())
    }
}

impl Editor {
    /// Sets (`Some`) or removes (`None`) the link of a cell; with text, writes it into the cell.
    pub fn enlazar(&mut self, l: &mut Libro, i: usize, (f, c): (u32, u32), destino: Option<String>, texto: Option<String>) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no guarda enlaces: guárdalo como Excel".into());
        }
        let h = l.hojas.get(i).ok_or("No existe esa hoja")?;
        if h.protegida {
            return Err("La hoja está protegida".into());
        }
        let destino = destino.map(|d| destino_valido(&d)).transpose()?;
        let habia = h.enlace(f, c).is_some();
        let celda = Rango::una(f, c);
        self.entero(l, (i, celda), |s, l| {
            s.volcar(l)?;
            let parte = s.partes[i].clone();
            let x = crate::trozos::texto(&s.paquete.parte(&parte).map_err(err)?).map_err(err)?;
            let mut quitados: BTreeSet<String> = BTreeSet::new();
            let mut nuevo_id = None;
            // A new relationship for the external target.
            if let Some(d) = destino.as_ref().filter(|d| !d.starts_with('#')) {
                let r = rels_de(&parte);
                if !s.paquete.existe(&r) {
                    s.paquete.poner(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
                }
                nuevo_id = Some(
                    editar(&mut s.paquete, &r, |a| {
                        let usados: BTreeSet<String> = a.raiz.elems().filter_map(|e| e.atr("Id")).collect();
                        let id = (1..).map(|i| format!("rId{i}")).find(|i| !usados.contains(i)).unwrap_or_default();
                        let pre = a.raiz.prefijo().to_string();
                        let mut e = a.nuevo(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
                        e.poner_atr("Id", &id);
                        e.poner_atr("Type", TIPO);
                        e.poner_atr("Target", d);
                        e.poner_atr("TargetMode", "External");
                        a.raiz.hijos.push(Hijo::E(e));
                        Ok(id)
                    })
                    .map_err(err)?,
                );
            }
            let (n, ()) = alrededor(
                &x,
                |a, pre| {
                    let mut viejos: Vec<Elem> = a.raiz.hijo("hyperlinks").map(|b| b.elems().filter(|e| e.es("hyperlink")).cloned().collect()).unwrap_or_default();
                    let bloque = a.raiz.hijo("hyperlinks").map(|b| b.sin_hijos());
                    a.raiz.quitar("hyperlinks");
                    // The ones that cover the cell keep the rest of their range.
                    let mut quedan = vec![];
                    for e in viejos.drain(..) {
                        let Some(r) = e.atr("ref").and_then(|r| Rango::leer(&r)) else {
                            quedan.push(e);
                            continue;
                        };
                        if !r.contiene(f, c) {
                            quedan.push(e);
                            continue;
                        }
                        let resto = restar(r, celda);
                        if resto.is_empty() {
                            if let Some(id) = e.atr("r:id").or_else(|| e.atr("id")) {
                                quitados.insert(id);
                            }
                        }
                        for g in resto {
                            let mut x = a.copia(&e);
                            x.poner_atr("ref", &g.a1());
                            quedan.push(x);
                        }
                    }
                    if let Some(d) = &destino {
                        let mut e = a.nuevo(&format!("{pre}hyperlink"));
                        e.poner_atr("ref", &celda.a1());
                        match (&nuevo_id, d.strip_prefix('#')) {
                            (Some(id), _) => e.poner_atr("r:id", id),
                            (None, Some(sitio)) => e.poner_atr("location", sitio),
                            _ => {}
                        }
                        if let Some(t) = texto.as_ref().filter(|t| !t.is_empty()) {
                            e.poner_atr("display", t);
                        }
                        quedan.push(e);
                    }
                    if quedan.is_empty() {
                        return Ok(());
                    }
                    let mut b = match bloque {
                        Some(b) => a.copia(&b),
                        None => a.nuevo(&format!("{pre}hyperlinks")),
                    };
                    // The r: prefix has to be declared in the sheet.
                    if !a.raiz.atr("xmlns:r").is_some_and(|v| v == REL) && nuevo_id.is_some() {
                        b.poner_atr("xmlns:r", REL);
                    }
                    b.hijos.extend(quedan.into_iter().map(Hijo::E));
                    insertar(&mut a.raiz, b, ORDEN);
                    Ok(())
                },
                |f, _| Ok(f.to_string()),
            )
            .map_err(err)?;
            s.paquete.poner(&parte, n.into_bytes());
            // The relationships nobody uses any more.
            if !quitados.is_empty() {
                let usados: BTreeSet<String> = {
                    let t = String::from_utf8_lossy(&s.paquete.parte(&parte).map_err(err)?).into_owned();
                    quitados.iter().filter(|id| t.contains(&format!("\"{id}\""))).cloned().collect()
                };
                let r = rels_de(&parte);
                if s.paquete.existe(&r) {
                    editar(&mut s.paquete, &r, |a| {
                        a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.atr("Type").as_deref() == Some(TIPO) && e.atr("Id").is_some_and(|id| quitados.contains(&id) && !usados.contains(&id))));
                        Ok(())
                    })
                    .map_err(err)?;
                }
            }
            let h = Arc::make_mut(&mut l.hojas[i]);
            let mut v = vec![];
            for e in h.enlaces.drain(..) {
                if e.rango.contiene(f, c) {
                    v.extend(restar(e.rango, celda).into_iter().map(|r| Enlace { rango: r, destino: e.destino.clone() }));
                } else {
                    v.push(e);
                }
            }
            if let Some(d) = &destino {
                v.push(Enlace { rango: celda, destino: d.clone() });
            }
            h.enlaces = v;
            if let Some(t) = texto.filter(|t| !t.is_empty()) {
                s.sin_apuntar(|s| s.escribir(l, i, vec![(f, c, t)]))?;
            }
            // With the look of a link, as Excel and Calc leave it.
            if destino.is_some() && !habia {
                s.sin_apuntar(|s| s.estilo(l, i, celda, &|_, _| vec![Estilizar::Color(Some(0x0563C1)), Estilizar::Subrayado(true)]))?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::Editor;

    fn releer(e: &mut Editor, l: &Libro) -> Libro {
        let mut q = ooxml::Paquete::de_bytes(e.bytes(l).unwrap()).unwrap();
        Libro::de_paquete(&mut q, &mut |_| {}).unwrap()
    }

    #[test]
    fn destinos() {
        assert_eq!(destino_valido("www.ejemplo.es").unwrap(), "https://www.ejemplo.es");
        assert_eq!(destino_valido("ana@ejemplo.es").unwrap(), "mailto:ana@ejemplo.es");
        assert_eq!(destino_valido("#Hoja2!A1").unwrap(), "#Hoja2!A1");
        assert!(destino_valido("file:///etc/passwd").is_err());
        assert!(destino_valido("javascript:alert(1)").is_err());
        assert!(destino_valido("").is_err());
    }

    #[test]
    fn poner_cambiar_y_quitar() {
        let mut q = crate::nuevo::plantilla("Hoja1");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        e.enlazar(&mut l, 0, (0, 0), Some("https://ejemplo.es/a?b=1&c=2".into()), Some("Web".into())).unwrap();
        e.enlazar(&mut l, 0, (1, 0), Some("#Hoja1!C5".into()), None).unwrap();
        assert_eq!(l.hojas[0].enlace(0, 0), Some("https://ejemplo.es/a?b=1&c=2"));
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[0].enlace(0, 0), Some("https://ejemplo.es/a?b=1&c=2"));
        assert_eq!(r.hojas[0].enlace(1, 0), Some("#Hoja1!C5"));
        assert_eq!(r.visible(&r.hojas[0], 0, 0), "Web");
        // Changing leaves a single relationship; removing deletes it.
        e.enlazar(&mut l, 0, (0, 0), Some("mailto:ana@ejemplo.es".into()), None).unwrap();
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[0].enlace(0, 0), Some("mailto:ana@ejemplo.es"));
        let mut q = ooxml::Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap();
        let rels = String::from_utf8(q.parte("xl/worksheets/_rels/sheet1.xml.rels").unwrap().to_vec()).unwrap();
        assert_eq!(rels.matches("hyperlink").count(), 1);
        e.enlazar(&mut l, 0, (0, 0), None, None).unwrap();
        e.enlazar(&mut l, 0, (1, 0), None, None).unwrap();
        let r = releer(&mut e, &l);
        assert!(r.hojas[0].enlaces.is_empty());
        // Undo in one step, together with the text.
        for _ in 0..5 {
            e.deshacer(&mut l, false).unwrap();
        }
        assert_eq!(l.visible(&l.hojas[0], 0, 0), "");
        assert!(l.hojas[0].enlaces.is_empty());
    }
}
