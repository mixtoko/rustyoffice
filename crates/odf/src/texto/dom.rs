//! Árbol XML con contenido mixto y prefijos de siempre, para leer ODF y DOCX.
//!
//! El ODF mezcla texto y elementos dentro de un párrafo (`a <text:s/>b`), así que hace falta el
//! orden exacto de los hijos. Los prefijos se cambian a los habituales (`text:`, `w:`…) según el
//! espacio de nombres declarado, para no depender de cómo los llamó quien escribió el archivo.
use ooxml::xml::desescapar;

const MAX_PROFUNDIDAD: usize = 256;
const MAX_NODOS: usize = 8_000_000;

#[derive(Debug, Default, Clone)]
pub struct E {
    /// Con el prefijo normalizado.
    pub n: String,
    pub a: Vec<(String, String)>,
    pub h: Vec<H>,
}
#[derive(Debug, Clone)]
pub enum H {
    E(E),
    T(String),
}

const ESPACIOS: &[(&str, &str)] = &[
    ("urn:oasis:names:tc:opendocument:xmlns:office:1.0", "office"),
    ("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "style"),
    ("urn:oasis:names:tc:opendocument:xmlns:text:1.0", "text"),
    ("urn:oasis:names:tc:opendocument:xmlns:table:1.0", "table"),
    ("urn:oasis:names:tc:opendocument:xmlns:drawing:1.0", "draw"),
    ("urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0", "fo"),
    ("urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0", "svg"),
    ("urn:oasis:names:tc:opendocument:xmlns:meta:1.0", "meta"),
    ("urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0", "number"),
    ("urn:oasis:names:tc:opendocument:xmlns:config:1.0", "config"),
    ("urn:oasis:names:tc:opendocument:xmlns:manifest:1.0", "manifest"),
    ("urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0", "loext"),
    ("http://www.w3.org/1999/xlink", "xlink"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    ("http://purl.org/dc/terms/", "dcterms"),
    ("http://schemas.openxmlformats.org/wordprocessingml/2006/main", "w"),
    ("http://purl.oclc.org/ooxml/wordprocessingml/main", "w"),
    ("http://schemas.openxmlformats.org/officeDocument/2006/relationships", "r"),
    ("http://purl.oclc.org/ooxml/officeDocument/relationships", "r"),
    ("http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing", "wp"),
    ("http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing", "wp"),
    ("http://schemas.openxmlformats.org/drawingml/2006/main", "a"),
    ("http://purl.oclc.org/ooxml/drawingml/main", "a"),
    ("http://schemas.openxmlformats.org/drawingml/2006/picture", "pic"),
    ("http://purl.oclc.org/ooxml/drawingml/picture", "pic"),
    ("http://schemas.microsoft.com/office/word/2010/wordprocessingShape", "wps"),
    ("http://schemas.microsoft.com/office/word/2010/wordprocessingGroup", "wpg"),
    ("http://schemas.openxmlformats.org/markup-compatibility/2006", "mc"),
    ("urn:schemas-microsoft-com:vml", "v"),
    ("http://schemas.openxmlformats.org/officeDocument/2006/math", "m"),
    ("http://schemas.openxmlformats.org/package/2006/metadata/core-properties", "cp"),
];

impl E {
    pub fn es(&self, n: &str) -> bool {
        self.n == n
    }
    pub fn atr(&self, k: &str) -> Option<&str> {
        self.a.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str())
    }
    pub fn elems(&self) -> impl Iterator<Item = &E> {
        self.h.iter().filter_map(|h| if let H::E(e) = h { Some(e) } else { None })
    }
    pub fn hijo(&self, n: &str) -> Option<&E> {
        self.elems().find(|e| e.n == n)
    }
    pub fn hijos<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a E> {
        self.elems().filter(move |e| e.n == n)
    }
    pub fn ruta(&self, p: &[&str]) -> Option<&E> {
        p.iter().try_fold(self, |e, n| e.hijo(n))
    }
    /// Primer descendiente con ese nombre.
    pub fn buscar(&self, n: &str) -> Option<&E> {
        self.elems().find_map(|e| if e.n == n { Some(e) } else { e.buscar(n) })
    }
    /// Todo el texto de dentro, seguido.
    pub fn texto(&self) -> String {
        let mut o = String::new();
        self.texto_en(&mut o);
        o
    }
    fn texto_en(&self, o: &mut String) {
        for h in &self.h {
            match h {
                H::T(t) => o.push_str(t),
                H::E(e) => e.texto_en(o),
            }
        }
    }
}

/// Lee un XML entero. Sin DOCTYPE (evita entidades expansivas), con límites de profundidad y tamaño.
pub fn leer(b: &[u8]) -> Result<E, String> {
    let mal = |s: &str| format!("XML dañado: {s}");
    let s = String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b));
    let s: &str = &s;
    // Prefijo del archivo → prefijo normal. Las declaraciones casi siempre están en la raíz,
    // así que basta una tabla para todo el archivo.
    let mut mapa: Vec<(String, String)> = vec![];
    let mut pila: Vec<E> = vec![];
    let mut nodos = 0usize;
    let mut i = 0;
    while i < s.len() {
        let r = &s[i..];
        if !r.starts_with('<') {
            let n = r.find('<').unwrap_or(r.len());
            if let Some(p) = pila.last_mut() {
                let t = desescapar(r[..n].as_bytes());
                if let Some(H::T(x)) = p.h.last_mut() {
                    x.push_str(&t);
                } else {
                    p.h.push(H::T(t.into_owned()));
                }
            }
            i += n;
            continue;
        }
        if r.starts_with("<!--") {
            i += r.find("-->").ok_or_else(|| mal("comentario sin cerrar"))? + 3;
            continue;
        }
        if let Some(c) = r.strip_prefix("<![CDATA[") {
            let f = c.find("]]>").ok_or_else(|| mal("CDATA sin cerrar"))?;
            if let Some(p) = pila.last_mut() {
                match p.h.last_mut() {
                    Some(H::T(x)) => x.push_str(&c[..f]),
                    _ => p.h.push(H::T(c[..f].to_string())),
                }
            }
            i += 9 + f + 3;
            continue;
        }
        if r.starts_with("<?") {
            i += r.find("?>").ok_or_else(|| mal("instrucción sin cerrar"))? + 2;
            continue;
        }
        if r.starts_with("<!") {
            return Err(mal("tiene DOCTYPE"));
        }
        let mut q = 0u8;
        let f = r
            .bytes()
            .position(|c| {
                if q != 0 {
                    if c == q {
                        q = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    q = c;
                } else if c == b'>' {
                    return true;
                }
                false
            })
            .ok_or_else(|| mal("etiqueta sin cerrar"))?;
        i += f + 1;
        let t = &r[1..f];
        if let Some(n) = t.strip_prefix('/') {
            let e = pila.pop().ok_or_else(|| mal("cierre de más"))?;
            let _ = n;
            match pila.last_mut() {
                Some(p) => p.h.push(H::E(e)),
                None => return Ok(e),
            }
            continue;
        }
        let (t, vacia) = t.strip_suffix('/').map_or((t, false), |t| (t, true));
        let k = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
        let crudos = atributos(&t[k..]);
        for (a, v) in &crudos {
            let p = if a == "xmlns" { Some("") } else { a.strip_prefix("xmlns:") };
            if let Some(p) = p {
                if let Some((_, c)) = ESPACIOS.iter().find(|(u, _)| *u == v.as_str()) {
                    mapa.retain(|(x, _)| x != p);
                    mapa.push((p.to_string(), c.to_string()));
                }
            }
        }
        let normal = |n: &str, elem: bool| -> String {
            let (p, l) = n.split_once(':').unwrap_or(("", n));
            // Un atributo sin prefijo no tiene espacio de nombres.
            if p.is_empty() && !elem {
                return n.to_string();
            }
            match mapa.iter().find(|(x, _)| x == p) {
                Some((_, c)) if c != p => format!("{c}:{l}"),
                _ => n.to_string(),
            }
        };
        let e = E { n: normal(&t[..k], true), a: crudos.into_iter().filter(|(a, _)| !a.starts_with("xmlns")).map(|(a, v)| (normal(&a, false), v)).collect(), h: vec![] };
        nodos += 1 + e.a.len();
        if pila.len() >= MAX_PROFUNDIDAD {
            return Err("El documento está anidado demasiado hondo.".into());
        }
        if nodos > MAX_NODOS {
            return Err("El documento es demasiado grande.".into());
        }
        if vacia {
            match pila.last_mut() {
                Some(p) => p.h.push(H::E(e)),
                None => return Ok(e),
            }
        } else {
            pila.push(e);
        }
    }
    Err(mal("incompleto"))
}

fn atributos(mut r: &str) -> Vec<(String, String)> {
    let mut v = vec![];
    while let Some(i) = r.find('=') {
        let k = r[..i].trim();
        let Some(q) = r[i + 1..].find(['"', '\'']) else { break };
        let ini = i + 1 + q + 1;
        let Some(f) = r[ini..].find(r.as_bytes()[ini - 1] as char) else { break };
        v.push((k.to_string(), desescapar(r[ini..ini + f].as_bytes()).into_owned()));
        r = &r[ini + f + 1..];
    }
    v
}

/// Escapa texto y atributos.
pub fn esc(s: &str) -> String {
    ooxml::arbol::escapar(s)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn mixto_y_prefijos() {
        let x = r#"<?xml version="1.0"?><o:doc xmlns:o="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:t="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><t:p t:style-name="P&amp;1">a <t:s t:c="2"/>b<![CDATA[<c>]]></t:p></o:doc>"#;
        let e = leer(x.as_bytes()).unwrap();
        assert_eq!(e.n, "office:doc");
        let p = e.hijo("text:p").unwrap();
        assert_eq!(p.atr("text:style-name"), Some("P&1"));
        assert_eq!(p.h.len(), 3);
        assert_eq!(p.texto(), "a b<c>");
        assert!(leer(b"<!DOCTYPE x><x/>").is_err());
        assert!(leer("<a>".repeat(400).as_bytes()).is_err());
        assert!(leer(b"<a").is_err());
    }
}
