//! Cell comments (notes): write, change, remove, show or hide.
//! They go in two parts: the text in `commentsN.xml` and the box in a VML drawing.
use crate::edicion::{err, Editor, R};
use crate::volcar::{alrededor, insertar, ORDEN};
use crate::{letras, referencia, Libro, Rango};
use ooxml::arbol::{escapar, Arbol, Elem, Hijo};
use ooxml::partes::anadir_parte;
use ooxml::xml::Nodo;
use std::collections::BTreeSet;
use std::sync::Arc;

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const VML: &str = "xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"";
const MAX_TEXTO: usize = 30_000;

/// Cells with the note always visible, according to their VML drawing.
pub fn visibles(vml: &Nodo) -> BTreeSet<(u32, u32)> {
    let mut v = BTreeSet::new();
    vml.recorrer(&mut |e| {
        if e.es("ClientData") && e.atr("ObjectType") == Some("Note") && e.hijo("Visible").is_some() {
            if let (Some(f), Some(c)) = (e.hijo("Row").and_then(|x| x.texto.trim().parse().ok()), e.hijo("Column").and_then(|x| x.texto.trim().parse().ok())) {
                v.insert((f, c));
            }
        }
    });
    v
}

fn ancla(f: u32, c: u32) -> String {
    format!("{}, 15, {}, 10, {}, 15, {}, 4", c + 1, f.saturating_sub(1), c + 3, f + 3)
}
/// The VML box of a new note.
fn forma(id: u32, f: u32, c: u32, ver: bool) -> String {
    let (vis, marca) = if ver { ("visible", "<x:Visible/>") } else { ("hidden", "") };
    format!(
        "<v:shape {VML} id=\"_x0000_s{id}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:108pt;height:59.25pt;z-index:{id};visibility:{vis}\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{}</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{f}</x:Row><x:Column>{c}</x:Column>{marca}</x:ClientData></v:shape>",
        ancla(f, c)
    )
}
const TIPO_202: &str = "<v:shapetype xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>";

fn es_nota(e: &Elem, f: u32, c: u32) -> bool {
    let n = |k: &str| e.hijo("ClientData").and_then(|d| d.hijo(k)).and_then(|x| x.texto().trim().parse::<u32>().ok());
    e.es("shape") && e.hijo("ClientData").and_then(|d| d.atr("ObjectType")).as_deref() == Some("Note") && n("Row") == Some(f) && n("Column") == Some(c)
}
fn ver_forma(e: &mut Elem, ver: bool, marca: Elem) {
    let estilo = e.atr("style").unwrap_or_default();
    let mut partes: Vec<String> = estilo.split(';').filter(|p| !p.trim().starts_with("visibility")).map(String::from).collect();
    partes.push(format!("visibility:{}", if ver { "visible" } else { "hidden" }));
    e.poner_atr("style", &partes.join(";"));
    let Some(d) = e.hijo_mut("ClientData") else { return };
    d.quitar("Visible");
    if ver {
        let mut m = marca;
        let pre = d.prefijo();
        m.nombre = if pre.is_empty() { "Visible".into() } else { format!("{pre}:Visible").into() };
        d.hijos.push(Hijo::E(m));
    }
}

impl Editor {
    fn parte_de(&mut self, i: usize, tipo: &str) -> Option<(String, String)> {
        self.paquete.relaciones(&self.partes[i]).iter().find(|r| r.1.tipo == tipo && !r.1.externa).map(|(id, r)| (id.clone(), r.destino.clone()))
    }
    /// Sets, changes (`Some`) or removes (`None`) the note of a cell.
    pub fn comentar(&mut self, l: &mut Libro, i: usize, (f, c): (u32, u32), texto: Option<String>) -> R<()> {
        self.nota(l, i, (f, c), Some(texto), None)
    }
    /// Leaves it always visible or only on hover.
    pub fn ver_comentario(&mut self, l: &mut Libro, i: usize, (f, c): (u32, u32), ver: bool) -> R<()> {
        if !l.hojas.get(i).is_some_and(|h| h.comentarios.contains_key(&(f, c))) {
            return Err("Esa celda no tiene comentario".into());
        }
        self.nota(l, i, (f, c), None, Some(ver))
    }
    fn nota(&mut self, l: &mut Libro, i: usize, (f, c): (u32, u32), texto: Option<Option<String>>, ver: Option<bool>) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no guarda comentarios: guárdalo como Excel".into());
        }
        let h = l.hojas.get(i).ok_or("No existe esa hoja")?;
        if h.protegida {
            return Err("La hoja está protegida".into());
        }
        let texto = texto.map(|t| t.map(|t| t.trim_end().chars().filter(|c| *c == '\n' || !c.is_control()).take(MAX_TEXTO).collect::<String>()).filter(|t| !t.trim().is_empty()));
        if texto.as_ref().is_some_and(|t| t.as_deref() == h.comentarios.get(&(f, c)).map(String::as_str)) && ver.is_none() {
            return Ok(());
        }
        let celda = format!("{}{}", letras(c), f + 1);
        // Comments with replies are stored in another part that RustyOffice does not write.
        if let Some((_, p)) = self.parte_de(i, "threadedComment") {
            let n = self.paquete.xml(&p).map_err(err)?;
            if n.todos("threadedComment").any(|t| t.atr("ref").and_then(referencia) == Some((f, c))) {
                return Err("Es un comentario con respuestas: cámbialo en Excel".into());
            }
        }
        let quitar = matches!(texto, Some(None));
        if quitar && !h.comentarios.contains_key(&(f, c)) {
            return Ok(());
        }
        self.entero(l, (i, Rango::una(f, c)), |s, l| {
            s.volcar(l)?;
            s.paquete.renovar();
            // The text.
            if let Some(t) = &texto {
                let parte = match s.parte_de(i, "comments") {
                    Some(p) => p.1,
                    None => {
                        let p = (1..).map(|k| format!("xl/comments{k}.xml")).find(|p| !s.paquete.existe(p)).unwrap_or_default();
                        let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<comments xmlns=\"{NS}\"><authors><author></author></authors><commentList/></comments>");
                        anadir_parte(&mut s.paquete, &s.partes[i], &p, b.into_bytes(), "comments", "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml").map_err(err)?;
                        p
                    }
                };
                let mut a = Arbol::leer(&s.paquete.parte(&parte).map_err(err)?).map_err(err)?;
                let pre = match a.raiz.prefijo() {
                    "" => String::new(),
                    p => format!("{p}:"),
                };
                let lista = a.raiz.elems().position(|e| e.es("commentList"));
                if lista.is_none() {
                    let e = a.nuevo(&format!("{pre}commentList"));
                    a.raiz.hijos.push(Hijo::E(e));
                }
                // Empty author for new ones: RustyOffice does not know who is writing.
                let sin_autor = a.nuevo(&format!("{pre}author"));
                let mut ce = a.nuevo(&format!("{pre}comment"));
                let autor = match a.raiz.hijo_mut("authors") {
                    Some(au) => match { let k = au.elems().position(|e| e.texto().is_empty()); k } {
                        Some(k) => k,
                        None => {
                            let n = au.elems().count();
                            au.hijos.push(Hijo::E(sin_autor));
                            n
                        }
                    },
                    None => 0,
                };
                let nuevo = t.as_ref().map(|t| a.de_texto(&format!("<{pre}text xmlns{}=\"{NS}\"><{pre}t xml:space=\"preserve\">{}</{pre}t></{pre}text>", if pre.is_empty() { String::new() } else { format!(":{}", &pre[..pre.len() - 1]) }, escapar(t))));
                let l2 = a.raiz.hijo_mut("commentList").expect("puesta arriba");
                let es = |e: &Elem| e.es("comment") && e.atr("ref").and_then(|r| referencia(&r)) == Some((f, c));
                let esta = l2.hijos.iter().position(|h| matches!(h, Hijo::E(e) if es(e)));
                match (esta, nuevo) {
                    (Some(k), Some(x)) => {
                        if let Some(Hijo::E(e)) = l2.hijos.get_mut(k) {
                            e.quitar("text");
                            e.hijos.insert(0, Hijo::E(x));
                        }
                    }
                    (Some(k), None) => {
                        l2.hijos.remove(k);
                    }
                    (None, Some(x)) => {
                        ce.hijos.push(Hijo::E(x));
                        ce.poner_atr("ref", &celda);
                        ce.poner_atr("authorId", &autor.to_string());
                        // In order of rows and columns, as Excel leaves them.
                        let k = l2.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.es("comment") && x.atr("ref").and_then(|r| referencia(&r)).is_some_and(|q| q > (f, c)))).unwrap_or(l2.hijos.len());
                        l2.hijos.insert(k, Hijo::E(ce));
                    }
                    (None, None) => {}
                }
                s.paquete.poner(&parte, a.escribir());
            }
            // The box.
            let vml = match s.parte_de(i, "vmlDrawing") {
                Some(p) => p,
                None => {
                    let p = (1..).map(|k| format!("xl/drawings/vmlDrawing{k}.vml")).find(|p| !s.paquete.existe(p)).unwrap_or_default();
                    let b = format!("<xml {VML}><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{}\"/></o:shapelayout></xml>", i + 1);
                    let id = anadir_parte(&mut s.paquete, &s.partes[i], &p, b.into_bytes(), "vmlDrawing", "application/vnd.openxmlformats-officedocument.vmlDrawing").map_err(err)?;
                    (id, p)
                }
            };
            let Ok(mut a) = Arbol::leer(&s.paquete.parte(&vml.1).map_err(err)?) else { return Err("Esta hoja tiene un dibujo de notas que Oficina no sabe cambiar".into()) };
            let hay = a.raiz.elems().any(|e| es_nota(e, f, c));
            if quitar {
                a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if es_nota(e, f, c)));
            } else if hay {
                if let Some(v) = ver {
                    let m = a.nuevo("Visible");
                    if let Some(e) = a.raiz.elems_mut().find(|e| es_nota(e, f, c)) {
                        ver_forma(e, v, m);
                    }
                }
            } else {
                if !a.raiz.elems().any(|e| e.es("shapetype") && e.atr("id").as_deref() == Some("_x0000_t202")) {
                    let t = a.de_texto(TIPO_202);
                    let k = a.raiz.hijos.iter().position(|h| matches!(h, Hijo::E(e) if e.es("shape"))).unwrap_or(a.raiz.hijos.len());
                    a.raiz.hijos.insert(k, Hijo::E(t));
                }
                let mut id = 1024 * (i as u32 + 1);
                a.raiz.recorrer(&mut |e| {
                    if let Some(n) = e.atr("id").and_then(|v| v.strip_prefix("_x0000_s").and_then(|n| n.parse::<u32>().ok())) {
                        id = id.max(n);
                    }
                });
                let e = a.de_texto(&forma(id + 1, f, c, ver.unwrap_or(false)));
                a.raiz.hijos.push(Hijo::E(e));
            }
            s.paquete.poner(&vml.1, a.escribir());
            // The sheet points to the drawing.
            let parte = s.partes[i].clone();
            let x = crate::trozos::texto(&s.paquete.parte(&parte).map_err(err)?).map_err(err)?;
            if !x.contains("legacyDrawing ") && !x.contains("legacyDrawing>") {
                let (n, ()) = alrededor(
                    &x,
                    |a, pre| {
                        let e = a.de_texto(&format!("<{pre}legacyDrawing xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"{}\"/>", vml.0));
                        insertar(&mut a.raiz, e, ORDEN);
                        Ok(())
                    },
                    |f, _| Ok(f.to_string()),
                )
                .map_err(err)?;
                s.paquete.poner(&parte, n.into_bytes());
            }
            let h = Arc::make_mut(&mut l.hojas[i]);
            match &texto {
                Some(Some(t)) => {
                    h.comentarios.insert((f, c), t.clone());
                }
                Some(None) => {
                    h.comentarios.remove(&(f, c));
                    h.notas_visibles.remove(&(f, c));
                }
                None => {}
            }
            match ver {
                Some(true) => {
                    h.notas_visibles.insert((f, c));
                }
                Some(false) => {
                    h.notas_visibles.remove(&(f, c));
                }
                None => {}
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
    fn poner_cambiar_ver_y_quitar() {
        let mut q = crate::nuevo::plantilla("Hoja1");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        e.comentar(&mut l, 0, (1, 1), Some("Revisar\ncon & cuidado".into())).unwrap();
        e.comentar(&mut l, 0, (0, 3), Some("Otra".into())).unwrap();
        e.ver_comentario(&mut l, 0, (0, 3), true).unwrap();
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[0].comentarios.get(&(1, 1)).map(String::as_str), Some("Revisar\ncon & cuidado"));
        assert_eq!(r.hojas[0].comentarios.get(&(0, 3)).map(String::as_str), Some("Otra"));
        assert_eq!(r.hojas[0].notas_visibles.iter().copied().collect::<Vec<_>>(), [(0, 3)]);
        // The package stays well formed: sheet with its drawing, and the notes in order.
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        let hoja = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(hoja.contains("<legacyDrawing"));
        let n = q.xml("xl/comments1.xml").unwrap();
        let refs: Vec<String> = n.hijo("commentList").unwrap().todos("comment").filter_map(|c| c.atr("ref").map(String::from)).collect();
        assert_eq!(refs, ["D1", "B2"]);
        // Change, hide and remove.
        e.comentar(&mut l, 0, (1, 1), Some("Hecho".into())).unwrap();
        e.ver_comentario(&mut l, 0, (0, 3), false).unwrap();
        e.comentar(&mut l, 0, (0, 3), None).unwrap();
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[0].comentarios.iter().map(|x| (*x.0, x.1.as_str())).collect::<Vec<_>>(), [((1, 1), "Hecho")]);
        assert!(r.hojas[0].notas_visibles.is_empty());
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(l.hojas[0].comentarios.len(), 2);
    }

    #[test]
    fn las_de_excel_conservan_su_autor() {
        let mut q = crate::nuevo::plantilla("H");
        let rel = |t: &str| format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{t}");
        q.poner("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id='a' Type='{}' Target='../c.xml'/><Relationship Id='b' Type='{}' Target='../drawings/v.vml'/></Relationships>", rel("comments"), rel("vmlDrawing")).into_bytes());
        q.poner("xl/c.xml", format!("<comments xmlns=\"{NS}\"><authors><author>Ana</author></authors><commentList><comment ref='B2' authorId='0'><text><r><rPr><b/></rPr><t>Ana:</t></r><r><t>\nMira</t></r></text></comment></commentList></comments>").into_bytes());
        q.poner("xl/drawings/v.vml", format!("<xml {VML}><v:shape id=\"_x0000_s1025\" type=\"#_x0000_t202\" style=\"visibility:hidden\"><x:ClientData ObjectType=\"Note\"><x:Row>1</x:Row><x:Column>1</x:Column></x:ClientData></v:shape></xml>").into_bytes());
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        assert_eq!(l.hojas[0].comentarios.get(&(1, 1)).map(String::as_str), Some("Ana:\nMira"));
        e.comentar(&mut l, 0, (1, 1), Some("Ana:\nMira bien".into())).unwrap();
        e.ver_comentario(&mut l, 0, (1, 1), true).unwrap();
        e.comentar(&mut l, 0, (4, 0), Some("Nueva".into())).unwrap();
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[0].comentarios.get(&(1, 1)).map(String::as_str), Some("Ana:\nMira bien"));
        assert_eq!(r.hojas[0].comentarios.get(&(4, 0)).map(String::as_str), Some("Nueva"));
        assert!(r.hojas[0].notas_visibles.contains(&(1, 1)));
        let mut q = ooxml::Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap();
        let v = String::from_utf8(q.parte("xl/drawings/v.vml").unwrap().to_vec()).unwrap();
        assert!(v.contains("_x0000_s1026") && v.contains("_x0000_t202") && v.contains("visibility:visible"));
    }
}
