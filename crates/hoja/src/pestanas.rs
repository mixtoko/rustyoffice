//! Lo que se hace con una hoja entera: ocultarla, moverla, copiarla, su color de pestaña,
//! su área de impresión y su protección.
use crate::edicion::{err, Editor, R};
use crate::funciones::citar_hoja;
use crate::volcar::{alrededor, insertar, ORDEN};
use crate::{Libro, Nombre, Rango};
use ooxml::arbol::{Arbol, Elem, Hijo};
use ooxml::partes::{anadir_parte, editar};
use std::sync::Arc;

const LIBRO: &[&str] = &[
    "fileVersion", "fileSharing", "workbookPr", "workbookProtection", "bookViews", "sheets", "functionGroups", "externalReferences", "definedNames", "calcPr",
    "oleSize", "customWorkbookViews", "pivotCaches",
];
/// Lo que una copia de hoja no se lleva: apunta a partes que no pueden compartirse.
const NO_SE_COPIA: &[&str] = &["drawing", "legacyDrawing", "legacyDrawingHF", "picture", "oleObjects", "controls", "tableParts", "webPublishItems"];
const AREA: &str = "_xlnm.Print_Area";

impl Editor {
    fn libro_xml<T>(&mut self, f: impl FnOnce(&mut Arbol) -> T) -> R<T> {
        let p = self.parte_libro.clone();
        editar(&mut self.paquete, &p, |a| Ok(f(a))).map_err(err)
    }
    /// Las posiciones de hojas que guarda el libro, con otro orden.
    fn permutar(&mut self, nueva: &dyn Fn(usize) -> usize) -> R<()> {
        self.libro_xml(|a| {
            let mover = |e: &mut Elem, k: &str| {
                if let Some(i) = e.atr(k).and_then(|i| i.parse::<usize>().ok()) {
                    e.poner_atr(k, &nueva(i).to_string());
                }
            };
            if let Some(n) = a.raiz.hijo_mut("definedNames") {
                n.elems_mut().for_each(|e| mover(e, "localSheetId"));
            }
            if let Some(v) = a.raiz.hijo_mut("bookViews") {
                for e in v.elems_mut() {
                    mover(e, "activeTab");
                    mover(e, "firstSheet");
                }
            }
        })
    }

    pub fn ocultar_hoja(&mut self, l: &mut Libro, i: usize, ocultar: bool) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV solo tiene una hoja".into());
        }
        let h = l.hojas.get(i).ok_or("No existe esa hoja")?;
        if h.oculta == ocultar {
            return Ok(());
        }
        if ocultar && l.hojas.iter().enumerate().filter(|(j, h)| *j != i && !h.oculta).count() == 0 {
            return Err("El libro necesita al menos una hoja a la vista".into());
        }
        let visible = l.hojas.iter().enumerate().find(|(j, h)| *j != i && !h.oculta).map_or(0, |x| x.0);
        self.entero(l, (if ocultar { visible } else { i }, Rango::una(0, 0)), |s, l| {
            s.hoja_xml(|v, _| {
                if let Some(e) = v.get_mut(i) {
                    if ocultar {
                        e.poner_atr("state", "hidden");
                    } else {
                        e.quitar_atr("state");
                    }
                }
            })?;
            // La pestaña activa al abrir no puede ser una oculta.
            s.libro_xml(|a| {
                if let Some(v) = a.raiz.hijo_mut("bookViews") {
                    for e in v.elems_mut() {
                        if ocultar && e.atr("activeTab").and_then(|x| x.parse::<usize>().ok()).unwrap_or(0) == i {
                            e.poner_atr("activeTab", &visible.to_string());
                        }
                        if e.atr("firstSheet").and_then(|x| x.parse::<usize>().ok()).is_some_and(|x| x >= i) {
                            e.quitar_atr("firstSheet");
                        }
                    }
                }
            })?;
            Arc::make_mut(&mut l.hojas[i]).oculta = ocultar;
            if ocultar && l.activa == i {
                l.activa = visible;
            }
            Ok(())
        })
    }

    /// Lleva la hoja `i` a la posición `a`.
    pub fn mover_hoja(&mut self, l: &mut Libro, i: usize, a: usize) -> R<()> {
        let n = l.hojas.len();
        if i >= n || a >= n {
            return Err("No existe esa hoja".into());
        }
        if i == a {
            return Ok(());
        }
        if l.hojas.iter().any(|h| !h.dinamicas.is_empty()) {
            return Err("El libro tiene tablas dinámicas: esta operación no se puede hacer aquí".into());
        }
        let nueva = move |k: usize| match k {
            k if k == i => a,
            k if i < a && k > i && k <= a => k - 1,
            k if a < i && k >= a && k < i => k + 1,
            k => k,
        };
        self.entero(l, (a, Rango::una(0, 0)), |s, l| {
            s.volcar(l)?;
            s.hoja_xml(|v, _| {
                let e = v.remove(i);
                v.insert(a, e);
            })?;
            s.permutar(&nueva)?;
            let activa = nueva(l.activa);
            s.releer(l)?;
            l.activa = activa;
            Ok(())
        })
    }

    /// Copia la hoja `i` detrás de ella, con otro nombre. Devuelve su posición.
    /// Gráficos, imágenes, comentarios y tablas no van en la copia: se avisa.
    pub fn copiar_hoja(&mut self, l: &mut Libro, i: usize) -> R<(usize, bool)> {
        if self.es_csv() {
            return Err("Un CSV solo tiene una hoja: guárdalo como Excel para añadir más".into());
        }
        if l.hojas.iter().any(|h| !h.dinamicas.is_empty()) {
            return Err("El libro tiene tablas dinámicas: esta operación no se puede hacer aquí".into());
        }
        let base = l.hojas.get(i).ok_or("No existe esa hoja")?.nombre.clone();
        let corto: String = base.chars().take(25).collect();
        let nombre = (2..).map(|k| format!("{corto} ({k})")).find(|n| self.nombre_valido(l, None, n).is_ok()).unwrap_or_default();
        let tras = i + 1;
        self.entero(l, (tras, Rango::una(0, 0)), |s, l| {
            s.volcar(l)?;
            let origen = s.partes[i].clone();
            let x = crate::trozos::texto(&s.paquete.parte(&origen).map_err(err)?).map_err(err)?;
            // Los enlaces de fuera necesitan su relación en la copia.
            let rels = s.paquete.relaciones(&origen);
            let mut fuera = vec![];
            let mut perdido = false;
            let (copia, ()) = alrededor(
                &x,
                |a, _| {
                    for k in NO_SE_COPIA {
                        perdido |= a.raiz.quitar(k);
                    }
                    // Lo de extLst que apunta a otras partes (segmentaciones, escalas de tiempo).
                    if let Some(ext) = a.raiz.hijo_mut("extLst") {
                        let antes = ext.hijos.len();
                        ext.hijos.retain(|h| {
                            let mut r = false;
                            if let Hijo::E(e) = h {
                                e.recorrer(&mut |x| r |= x.atr("r:id").is_some());
                            }
                            !r
                        });
                        perdido |= antes != ext.hijos.len();
                    }
                    if let Some(hl) = a.raiz.hijo_mut("hyperlinks") {
                        for e in hl.elems_mut() {
                            if let Some(id) = e.atr("r:id").or_else(|| e.atr("id")) {
                                match rels.get(&id).filter(|r| r.externa) {
                                    Some(r) => fuera.push((id, r.destino.clone())),
                                    None => {
                                        e.quitar_atr("r:id");
                                        perdido = true;
                                    }
                                }
                            }
                        }
                    }
                    // Una sola hoja elegida en el libro: la copia no.
                    if let Some(v) = a.raiz.hijo_mut("sheetViews") {
                        v.elems_mut().for_each(|e| e.quitar_atr("tabSelected"));
                    }
                    Ok(())
                },
                |f, _| Ok(f.to_string()),
            )
            .map_err(err)?;
            let parte = (1..).map(|k| format!("xl/worksheets/sheet{k}.xml")).find(|p| !s.paquete.existe(p)).unwrap_or_default();
            let libro = s.parte_libro.clone();
            let id = anadir_parte(&mut s.paquete, &libro, &parte, copia.into_bytes(), "worksheet", "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml").map_err(err)?;
            if !fuera.is_empty() {
                let r = ooxml::partes::rels_de(&parte);
                let mut t = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
                for (id, d) in &fuera {
                    t += &format!("<Relationship Id=\"{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>", ooxml::arbol::escapar(id), ooxml::arbol::escapar(d));
                }
                s.paquete.poner(&r, (t + "</Relationships>").into_bytes());
            }
            s.hoja_xml(|v, a| {
                let num = v.iter().filter_map(|e| e.atr("sheetId")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
                let mut e = a.copia(&v[i]);
                e.poner_atr("name", &nombre);
                e.poner_atr("sheetId", &num.to_string());
                e.quitar_atr("state");
                match a.raiz.nombre_espacio("http://schemas.openxmlformats.org/officeDocument/2006/relationships") {
                    Some(r) => e.poner_atr(&format!("{r}:id"), &id),
                    None => {
                        e.poner_atr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
                        e.poner_atr("r:id", &id);
                    }
                }
                v.insert(tras, e);
            })?;
            s.permutar(&|k| if k >= tras { k + 1 } else { k })?;
            // Área de impresión y títulos, con el nombre nuevo.
            let (viejo, nuevo) = (citar_hoja(&base), citar_hoja(&nombre));
            s.libro_xml(|a| {
                let Some(n) = a.raiz.hijo("definedNames") else { return };
                let suyas: Vec<Elem> = n.elems().filter(|e| e.atr("localSheetId").as_deref() == Some(&i.to_string()) && e.atr("name").is_some_and(|x| x.starts_with("_xlnm."))).cloned().collect();
                let nuevas: Vec<Elem> = suyas
                    .iter()
                    .map(|e| {
                        let mut c = a.copia(e);
                        c.poner_atr("localSheetId", &tras.to_string());
                        let t = c.texto().replace(&format!("{viejo}!"), &format!("{nuevo}!"));
                        c.poner_texto(&t);
                        c
                    })
                    .collect();
                if let Some(n) = a.raiz.hijo_mut("definedNames") {
                    n.hijos.extend(nuevas.into_iter().map(Hijo::E));
                }
            })?;
            let activa = tras;
            s.releer(l)?;
            l.activa = activa;
            Ok((tras, perdido))
        })
    }

    /// Color de la pestaña; `None` lo quita.
    pub fn color_pestana(&mut self, l: &mut Libro, i: usize, color: Option<u32>) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no guarda colores".into());
        }
        if l.hojas.get(i).ok_or("No existe esa hoja")?.color_pestana == color {
            return Ok(());
        }
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            s.volcar(l)?;
            let parte = s.partes[i].clone();
            let x = crate::trozos::texto(&s.paquete.parte(&parte).map_err(err)?).map_err(err)?;
            let (n, ()) = alrededor(
                &x,
                |a, pre| {
                    let tab = color.map(|c| {
                        let mut t = a.nuevo(&format!("{pre}tabColor"));
                        t.poner_atr("rgb", &format!("FF{:06X}", c & 0xFFFFFF));
                        t
                    });
                    if a.raiz.hijo("sheetPr").is_none() {
                        if tab.is_none() {
                            return Ok(());
                        }
                        let p = a.nuevo(&format!("{pre}sheetPr"));
                        insertar(&mut a.raiz, p, ORDEN);
                    }
                    let Some(p) = a.raiz.hijo_mut("sheetPr") else { return Ok(()) };
                    p.quitar("tabColor");
                    if let Some(t) = tab {
                        p.hijos.insert(0, Hijo::E(t));
                    }
                    Ok(())
                },
                |f, _| Ok(f.to_string()),
            )
            .map_err(err)?;
            s.paquete.poner(&parte, n.into_bytes());
            Arc::make_mut(&mut l.hojas[i]).color_pestana = color;
            Ok(())
        })
    }

    /// Protege la hoja sin contraseña, o la desprotege si no la tiene.
    pub fn proteger(&mut self, l: &mut Libro, i: usize, si: bool) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no se puede proteger".into());
        }
        if l.hojas.get(i).ok_or("No existe esa hoja")?.protegida == si {
            return Ok(());
        }
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            s.volcar(l)?;
            let parte = s.partes[i].clone();
            let x = crate::trozos::texto(&s.paquete.parte(&parte).map_err(err)?).map_err(err)?;
            let (n, ()) = alrededor(
                &x,
                |a, pre| {
                    let clave = a.raiz.hijo("sheetProtection").is_some_and(|p| ["password", "hashValue", "algorithmName"].iter().any(|k| p.atr(k).is_some()));
                    if clave {
                        return Err(ooxml::Error::Danado("Esta hoja tiene contraseña: quítala en Excel o Calc".into()));
                    }
                    a.raiz.quitar("sheetProtection");
                    if si {
                        let mut p = a.nuevo(&format!("{pre}sheetProtection"));
                        for k in ["sheet", "objects", "scenarios"] {
                            p.poner_atr(k, "1");
                        }
                        insertar(&mut a.raiz, p, ORDEN);
                    }
                    Ok(())
                },
                |f, _| Ok(f.to_string()),
            )
            .map_err(|e| match e {
                ooxml::Error::Danado(m) => m,
                e => err(e),
            })?;
            s.paquete.poner(&parte, n.into_bytes());
            Arc::make_mut(&mut l.hojas[i]).protegida = si;
            Ok(())
        })
    }

    /// Área de impresión de la hoja; `None` la quita.
    pub fn area_impresion(&mut self, l: &mut Libro, i: usize, r: Option<Rango>) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no guarda el área de impresión".into());
        }
        let h = l.hojas.get(i).ok_or("No existe esa hoja")?;
        let formula = r.map(|r| {
            let a = |f: u32, c: u32| format!("${}${}", crate::letras(c), f + 1);
            format!("{}!{}:{}", citar_hoja(&h.nombre), a(r.f0, r.c0), a(r.f1, r.c1))
        });
        self.entero(l, (i, r.unwrap_or(Rango::una(0, 0))), |s, l| {
            s.libro_xml(|a| {
                let es = |e: &Elem| e.atr("name").is_some_and(|n| n.eq_ignore_ascii_case(AREA)) && e.atr("localSheetId").as_deref() == Some(&i.to_string());
                let pre = match a.raiz.prefijo() {
                    "" => String::new(),
                    p => format!("{p}:"),
                };
                let nuevo = formula.as_ref().map(|t| {
                    let mut e = a.nuevo(&format!("{pre}definedName"));
                    e.poner_atr("name", AREA);
                    e.poner_atr("localSheetId", &i.to_string());
                    e.poner_texto(t);
                    e
                });
                if a.raiz.hijo("definedNames").is_none() {
                    if nuevo.is_none() {
                        return;
                    }
                    let d = a.nuevo(&format!("{pre}definedNames"));
                    insertar(&mut a.raiz, d, LIBRO);
                }
                let Some(n) = a.raiz.hijo_mut("definedNames") else { return };
                n.hijos.retain(|h| !matches!(h, Hijo::E(e) if es(e)));
                if let Some(e) = nuevo {
                    n.hijos.push(Hijo::E(e));
                }
                if n.elems().next().is_none() {
                    a.raiz.quitar("definedNames");
                }
            })?;
            let v = Arc::make_mut(&mut l.nombres);
            v.retain(|x| !(x.hoja == Some(i) && x.nombre.eq_ignore_ascii_case(AREA)));
            if let Some(t) = formula {
                v.push(Nombre { nombre: AREA.into(), hoja: Some(i), formula: t });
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
    fn tres() -> (Libro, Editor) {
        let mut q = crate::nuevo::plantilla("A");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        e.hoja_nueva(&mut l, 0).unwrap();
        e.hoja_nueva(&mut l, 1).unwrap();
        for (i, n) in ["A", "B", "C"].iter().enumerate() {
            e.renombrar(&mut l, i, n).unwrap();
            e.escribir(&mut l, i, vec![(0, 0, format!("soy {n}"))]).unwrap();
        }
        (l, e)
    }
    fn nombres(l: &Libro) -> Vec<String> {
        l.hojas.iter().map(|h| h.nombre.clone()).collect()
    }

    #[test]
    fn ocultar_mover_y_copiar() {
        let (mut l, mut e) = tres();
        e.area_impresion(&mut l, 0, Rango::leer("A1:C9")).unwrap();
        e.ocultar_hoja(&mut l, 1, true).unwrap();
        assert!(releer(&mut e, &l).hojas[1].oculta);
        e.ocultar_hoja(&mut l, 0, true).unwrap();
        assert!(e.ocultar_hoja(&mut l, 2, true).is_err());
        e.ocultar_hoja(&mut l, 0, false).unwrap();
        e.ocultar_hoja(&mut l, 1, false).unwrap();
        // Mover A al final: su área de impresión la sigue.
        e.mover_hoja(&mut l, 0, 2).unwrap();
        assert_eq!(nombres(&l), ["B", "C", "A"]);
        let r = releer(&mut e, &l);
        assert_eq!(nombres(&r), ["B", "C", "A"]);
        assert_eq!(r.zona_impresa(2).0, vec![Rango::leer("A1:C9").unwrap()]);
        assert!(r.zona_impresa(0).0.is_empty());
        assert_eq!(r.visible(&r.hojas[2], 0, 0), "soy A");
        // Copiar A, con su área.
        let (k, _) = e.copiar_hoja(&mut l, 2).unwrap();
        assert_eq!(nombres(&l), ["B", "C", "A", "A (2)"]);
        let r = releer(&mut e, &l);
        assert_eq!(r.visible(&r.hojas[k], 0, 0), "soy A");
        assert_eq!(r.zona_impresa(k).0, vec![Rango::leer("A1:C9").unwrap()]);
        let n = r.nombres.iter().find(|x| x.hoja == Some(k)).unwrap();
        assert!(n.formula.starts_with("'A (2)'!"));
        // Cada paso se deshace.
        e.deshacer(&mut l, false).unwrap();
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(nombres(&l), ["A", "B", "C"]);
    }

    #[test]
    fn color_proteccion_y_area() {
        let (mut l, mut e) = tres();
        e.color_pestana(&mut l, 1, Some(0xFF0000)).unwrap();
        e.proteger(&mut l, 2, true).unwrap();
        assert!(e.escribir(&mut l, 2, vec![(1, 1, "x".into())]).is_err());
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[1].color_pestana, Some(0xFF0000));
        assert!(r.hojas[2].protegida);
        e.proteger(&mut l, 2, false).unwrap();
        e.color_pestana(&mut l, 1, None).unwrap();
        e.area_impresion(&mut l, 1, Rango::leer("B2:D4")).unwrap();
        let r = releer(&mut e, &l);
        assert_eq!((r.hojas[1].color_pestana, r.hojas[2].protegida), (None, false));
        assert_eq!(r.zona_impresa(1).0, vec![Rango::leer("B2:D4").unwrap()]);
        e.area_impresion(&mut l, 1, None).unwrap();
        assert!(releer(&mut e, &l).zona_impresa(1).0.is_empty());
    }

    #[test]
    fn con_clave_no_se_desprotege() {
        let mut q = crate::nuevo::plantilla("H");
        let s = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        q.poner("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", "<sheetData/><sheetProtection password=\"CC3D\" sheet=\"1\"/>").into_bytes());
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        assert!(l.hojas[0].protegida);
        assert!(e.proteger(&mut l, 0, false).unwrap_err().contains("contraseña"));
        assert!(l.hojas[0].protegida);
    }
}
