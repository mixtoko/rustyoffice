//! Headings and bookmarks of a text document with their page, for the PDF outline and internal links.
use dibujo::Fuentes;
use maquetacion::Pagina;
use ooxml::xml::Nodo;
use std::collections::HashMap;

/// A heading and where it sits in the pages.
#[derive(Clone, Debug, PartialEq)]
pub struct Ancla {
    pub titulo: String,
    /// 1 is the level of the main headings.
    pub nivel: u8,
    pub pagina: usize,
    pub y: f32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Esquema {
    pub titulos: Vec<Ancla>,
    /// `#name` of each bookmark: page and height.
    pub destinos: HashMap<String, (usize, f32)>,
}

/// Level from the style id, for styles without a known name: Heading1, Título2, Titre3…
fn nivel_de_id(id: &str) -> Option<u8> {
    let l = id.to_lowercase();
    let n = l.trim_start_matches(|c: char| !c.is_ascii_digit());
    let base = &l[..l.len() - n.len()];
    let base: String = base.chars().filter(|c| c.is_alphabetic()).collect();
    let d: u8 = n.parse().ok()?;
    (["heading", "ttulo", "titulo", "título", "titre", "berschrift", "überschrift", "titolo", "kop"].contains(&base.as_str()) && (1..=9).contains(&d)).then_some(d)
}

/// Outline level of each paragraph style: from its name ("heading 2") or its `outlineLvl`, inherited.
pub fn niveles(estilos: Option<&Nodo>) -> HashMap<String, u8> {
    let mut propio: HashMap<&str, (Option<u8>, Option<&str>)> = HashMap::new();
    for s in estilos.iter().flat_map(|e| e.todos("style")).filter(|s| s.atr("type") == Some("paragraph")) {
        let Some(id) = s.atr("styleId") else { continue };
        let nombre = s.hijo("name").and_then(|n| n.atr("val")).unwrap_or("").to_lowercase();
        let por_nombre = nombre.strip_prefix("heading ").and_then(|d| d.trim().parse::<u8>().ok()).filter(|d| (1..=9).contains(d));
        let esquema = s.ruta(&["pPr", "outlineLvl"]).and_then(|o| o.num::<u8>("val")).map(|v| if v < 9 { v + 1 } else { 0 });
        let basado = s.hijo("basedOn").and_then(|b| b.atr("val"));
        propio.insert(id, (por_nombre.or(esquema), basado));
    }
    let mut v = HashMap::new();
    for id in propio.keys() {
        // Walk up the base styles, without looping.
        let (mut a, mut n) = (Some(*id), None);
        for _ in 0..20 {
            let Some((nivel, base)) = a.and_then(|x| propio.get(x)) else { break };
            if nivel.is_some() {
                n = *nivel;
                break;
            }
            a = *base;
        }
        if let Some(n) = n.or_else(|| nivel_de_id(id)).filter(|n| *n > 0) {
            v.insert(id.to_string(), n);
        }
    }
    v
}

/// Paragraphs that are headings (id and level) and bookmarks with their paragraph.
fn del_xml(cuerpo: &Nodo, niveles: &HashMap<String, u8>) -> (Vec<(u32, u8)>, Vec<(String, u32)>) {
    let (mut titulos, mut marcas) = (vec![], vec![]);
    // Bookmarks outside a paragraph belong to the next one.
    let mut sueltos: Vec<String> = vec![];
    fn recorrer<'a>(n: &'a Nodo, f: &mut dyn FnMut(&'a Nodo), hondo: usize) {
        for h in &n.hijos {
            f(h);
            if !h.es("p") && hondo < 64 {
                recorrer(h, f, hondo + 1);
            }
        }
    }
    recorrer(
        cuerpo,
        &mut |x| {
            if x.es("bookmarkStart") {
                sueltos.extend(x.atr("name").map(String::from));
                return;
            }
            if !x.es("p") || x.id == 0 {
                return;
            }
            let ppr = x.hijo("pPr");
            let directo = ppr.and_then(|p| p.hijo("outlineLvl")).and_then(|o| o.num::<u8>("val")).filter(|v| *v < 9).map(|v| v + 1);
            let estilo = ppr.and_then(|p| p.hijo("pStyle")).and_then(|s| s.atr("val"));
            if let Some(n) = directo.or_else(|| niveles.get(estilo?).copied()) {
                titulos.push((x.id, n));
            }
            let mut dentro = std::mem::take(&mut sueltos);
            x.recorrer(&mut |b| {
                if b.es("bookmarkStart") {
                    dentro.extend(b.atr("name").map(String::from));
                }
            });
            marcas.extend(dentro.into_iter().take(1000).map(|m| (m, x.id)));
        },
        0,
    );
    (titulos, marcas)
}

/// Places each heading and bookmark on its page, with the text shown.
pub fn situar(pags: &[Pagina], titulos: &[(u32, u8)], marcas: &[(String, u32)]) -> Esquema {
    let mut quiero: HashMap<u32, Option<(usize, f32, String)>> = titulos.iter().map(|t| (t.0, None)).chain(marcas.iter().map(|m| (m.1, None))).collect();
    for (i, p) in pags.iter().enumerate() {
        for t in &p.textos {
            let Some(e) = quiero.get_mut(&t.sale.p) else { continue };
            let (pag, _, s) = e.get_or_insert_with(|| (i, t.y, String::new()));
            if *pag == i && s.len() < 300 {
                s.push_str(&t.forma.texto);
                if t.tras != maquetacion::Tras::Nada {
                    s.push(' ');
                }
            }
        }
    }
    let sitio = |id: &u32| quiero.get(id).and_then(|x| x.as_ref());
    let titulos = titulos
        .iter()
        .filter_map(|(id, nivel)| {
            let (pagina, y, s) = sitio(id)?;
            let titulo = s.split_whitespace().collect::<Vec<_>>().join(" ");
            (!titulo.is_empty()).then(|| Ancla { titulo: titulo.chars().take(200).collect(), nivel: *nivel, pagina: *pagina, y: (y - 6.).max(0.) })
        })
        .collect();
    let destinos = marcas.iter().filter_map(|(m, id)| sitio(id).map(|(p, y, _)| (format!("#{m}"), (*p, (y - 6.).max(0.))))).collect();
    Esquema { titulos, destinos }
}

/// Reads an unedited document and lays it out with ids, as when editing starts.
/// The pages match the ones shown, so we know where each paragraph lands.
pub fn de_archivo(b: Vec<u8>) -> Result<Esquema, String> {
    let mut q = ooxml::Paquete::de_bytes(b.clone()).map_err(|e| e.to_string())?;
    let parte = q.principal().map_err(|e| e.to_string())?;
    let arbol = ooxml::arbol::Arbol::leer(&q.parte(&parte).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let rels = q.relaciones(&parte);
    let estilos = rels.values().find(|r| r.tipo == "styles").and_then(|r| q.xml(&r.destino).ok());
    let nodo = arbol.raiz.a_nodo();
    let cuerpo = nodo.hijo("body").ok_or("no es un documento de texto")?;
    let (titulos, marcas) = del_xml(cuerpo, &niveles(estilos.as_ref()));
    if titulos.is_empty() && marcas.is_empty() {
        return Ok(Esquema::default());
    }
    let ed = documento::edicion::Editor::nuevo(b)?;
    let (pags, _) = maquetacion::maquetar_editable(&ed.doc, &mut Fuentes::default());
    Ok(situar(&pags, &titulos, &marcas))
}

/// Style levels of a file on disk, or none.
pub fn niveles_de(ruta: &std::path::Path) -> HashMap<String, u8> {
    let Ok(mut q) = ooxml::Paquete::abrir(ruta) else { return HashMap::new() };
    let Ok(parte) = q.principal() else { return HashMap::new() };
    let rels = q.relaciones(&parte);
    let e = rels.values().find(|r| r.tipo == "styles").and_then(|r| q.xml(&r.destino).ok());
    niveles(e.as_ref())
}

/// Headings of a document being edited: its paragraphs (id and style) already carry ids that match the pages.
pub fn de_editado(parrafos: &[(u32, String)], ruta: Option<&std::path::Path>, pags: &[Pagina]) -> Esquema {
    let n = ruta.map(niveles_de).unwrap_or_default();
    let t: Vec<(u32, u8)> = parrafos.iter().filter_map(|(id, e)| Some((*id, n.get(e).copied().or_else(|| nivel_de_id(e))?))).collect();
    situar(pags, &t, &[])
}

#[cfg(test)]
pub(super) mod pruebas {
    use super::*;

    #[test]
    fn niveles_por_nombre_esquema_herencia_e_id() {
        let x = Nodo::leer(
            br#"<w:styles xmlns:w="w"><w:style w:type="paragraph" w:styleId="Ttulo1"><w:name w:val="heading 1"/></w:style>
            <w:style w:type="paragraph" w:styleId="Mio"><w:name w:val="Mine"/><w:pPr><w:outlineLvl w:val="2"/></w:pPr></w:style>
            <w:style w:type="paragraph" w:styleId="Hijo"><w:name w:val="Hijo"/><w:basedOn w:val="Mio"/></w:style>
            <w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="Raro"/></w:style>
            <w:style w:type="paragraph" w:styleId="Cuerpo"><w:name w:val="Body"/><w:pPr><w:outlineLvl w:val="9"/></w:pPr></w:style>
            <w:style w:type="paragraph" w:styleId="Bucle"><w:basedOn w:val="Bucle"/></w:style></w:styles>"#,
        )
        .unwrap();
        let n = niveles(Some(&x));
        let mut v: Vec<_> = n.into_iter().collect();
        v.sort();
        assert_eq!(v, [("Heading4".into(), 4), ("Hijo".into(), 3), ("Mio".into(), 3), ("Ttulo1".into(), 1)]);
        assert_eq!([nivel_de_id("Título2"), nivel_de_id("berschrift3"), nivel_de_id("Normal"), nivel_de_id("Heading0")], [Some(2), Some(3), None, None]);
    }

    /// Minimal Word document: a heading with a bookmark, others without, and a page break.
    pub fn docx() -> Vec<u8> {
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let doc = format!(
            r#"<w:document xmlns:w="{w}"><w:body><w:p><w:r><w:t>Portada</w:t></w:r><w:hyperlink w:anchor="_Toc1"><w:r><w:t> ver</w:t></w:r></w:hyperlink></w:p>
            <w:bookmarkStart w:id="1" w:name="_Toc1"/><w:p><w:pPr><w:pStyle w:val="T1"/><w:pageBreakBefore/></w:pPr><w:r><w:t>Primero</w:t></w:r></w:p><w:bookmarkEnd w:id="1"/>
            <w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>Directo</w:t></w:r><w:bookmarkStart w:id="2" w:name="aqui"/></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:pPr><w:pStyle w:val="T1"/></w:pPr><w:r><w:t>En tabla</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr/></w:body></w:document>"#
        );
        let estilos = format!(r#"<w:styles xmlns:w="{w}"><w:style w:type="paragraph" w:styleId="T1"><w:name w:val="heading 1"/></w:style></w:styles>"#);
        let rels = |v: &[(&str, &str)]| {
            let s: String = v.iter().enumerate().map(|(i, (t, d))| format!(r#"<Relationship Id="r{i}" Type="{r}/{t}" Target="{d}"/>"#)).collect();
            format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{s}</Relationships>"#)
        };
        let mut q = ooxml::Paquete::nuevo(&[
            ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#),
            ("_rels/.rels", &rels(&[("officeDocument", "word/document.xml")])),
            ("word/document.xml", &doc),
            ("word/_rels/document.xml.rels", &rels(&[("styles", "styles.xml")])),
            ("word/styles.xml", &estilos),
        ]);
        q.escribir().unwrap()
    }

    #[test]
    fn titulos_y_marcadores_en_su_pagina() {
        let e = de_archivo(docx()).unwrap();
        let t: Vec<_> = e.titulos.iter().map(|a| (a.titulo.as_str(), a.nivel, a.pagina)).collect();
        assert_eq!(t, [("Primero", 1, 1), ("Directo", 2, 1), ("En tabla", 1, 1)]);
        assert!(e.titulos[0].y < e.titulos[1].y);
        assert_eq!(e.destinos.len(), 2);
        assert_eq!(e.destinos["#_Toc1"], (1, e.titulos[0].y));
        assert_eq!(e.destinos["#aqui"].0, 1);
        assert!(de_archivo(b"no es un zip".to_vec()).is_err());
    }
}
