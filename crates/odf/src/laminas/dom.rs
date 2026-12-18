//! Árbol XML pequeño que conserva el orden del texto mezclado con elementos (lo pide ODF).
//!
//! Los prefijos se normalizan por su espacio de nombres: `draw:frame` es siempre `draw:frame`
//! aunque el archivo lo declare con otro prefijo.
use ooxml::xml::desescapar;
use std::fmt::Write;

const MAX_PROF: usize = 200;
const MAX_NODOS: usize = 4_000_000;

#[derive(Debug, Clone, Default)]
pub struct El {
    /// Con prefijo normalizado.
    pub n: String,
    pub a: Vec<(String, String)>,
    pub h: Vec<Nodo>,
}
#[derive(Debug, Clone)]
pub enum Nodo {
    E(El),
    T(String),
}

/// Prefijos de siempre para cada espacio de nombres conocido.
const ESPACIOS: &[(&str, &str)] = &[
    ("urn:oasis:names:tc:opendocument:xmlns:office:1.0", "office"),
    ("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "style"),
    ("urn:oasis:names:tc:opendocument:xmlns:text:1.0", "text"),
    ("urn:oasis:names:tc:opendocument:xmlns:table:1.0", "table"),
    ("urn:oasis:names:tc:opendocument:xmlns:drawing:1.0", "draw"),
    ("urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0", "fo"),
    ("http://www.w3.org/1999/xlink", "xlink"),
    ("http://purl.org/dc/elements/1.1/", "dc"),
    ("urn:oasis:names:tc:opendocument:xmlns:meta:1.0", "meta"),
    ("urn:oasis:names:tc:opendocument:xmlns:presentation:1.0", "presentation"),
    ("urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0", "svg"),
    ("urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0", "smil"),
    ("urn:oasis:names:tc:opendocument:xmlns:animation:1.0", "anim"),
    ("urn:oasis:names:tc:opendocument:xmlns:manifest:1.0", "manifest"),
    ("urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0", "loext"),
    ("http://openoffice.org/2010/draw", "drawooo"),
    ("http://schemas.openxmlformats.org/drawingml/2006/main", "a"),
    ("http://schemas.openxmlformats.org/presentationml/2006/main", "p"),
    ("http://schemas.openxmlformats.org/officeDocument/2006/relationships", "r"),
    ("http://schemas.openxmlformats.org/markup-compatibility/2006", "mc"),
    ("http://schemas.openxmlformats.org/package/2006/relationships", ""),
];

impl El {
    pub fn nuevo(n: &str) -> El {
        El { n: n.into(), ..Default::default() }
    }
    pub fn es(&self, n: &str) -> bool {
        self.n == n
    }
    /// Nombre sin prefijo.
    pub fn local(&self) -> &str {
        self.n.rsplit(':').next().unwrap_or("")
    }
    pub fn atr(&self, k: &str) -> Option<&str> {
        self.a.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str())
    }
    pub fn elems(&self) -> impl DoubleEndedIterator<Item = &El> {
        self.h.iter().filter_map(|h| if let Nodo::E(e) = h { Some(e) } else { None })
    }
    pub fn hijo(&self, n: &str) -> Option<&El> {
        self.elems().find(|e| e.n == n)
    }
    pub fn todos<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a El> {
        self.elems().filter(move |e| e.n == n)
    }
    pub fn ruta(&self, p: &[&str]) -> Option<&El> {
        p.iter().try_fold(self, |e, n| e.hijo(n))
    }
    /// Primer descendiente con ese nombre.
    pub fn buscar(&self, n: &str) -> Option<&El> {
        self.elems().find_map(|e| if e.n == n { Some(e) } else { e.buscar(n) })
    }
    /// Todo el texto de dentro, seguido.
    pub fn texto(&self) -> String {
        let mut o = String::new();
        self.juntar(&mut o);
        o
    }
    fn juntar(&self, o: &mut String) {
        for h in &self.h {
            match h {
                Nodo::T(t) => o.push_str(t),
                Nodo::E(e) => e.juntar(o),
            }
        }
    }
}

/// Lee un XML entero. Los datos no son de fiar: límites de profundidad y de nodos, sin DOCTYPE.
pub fn leer(b: &[u8]) -> Result<El, String> {
    let s = String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b));
    let s: &str = &s;
    let mal = || "XML dañado".to_string();
    let mut pila: Vec<El> = vec![];
    // Prefijo del archivo → prefijo normalizado. Casi siempre todo se declara en la raíz.
    let mut prefijos: Vec<(String, String)> = vec![];
    let mut nodos = 0usize;
    let mut i = 0;
    let bs = s.as_bytes();
    while i < bs.len() {
        if bs[i] != b'<' {
            let f = s[i..].find('<').map_or(bs.len(), |f| i + f);
            if let Some(p) = pila.last_mut() {
                let t = desescapar(&bs[i..f]);
                match p.h.last_mut() {
                    Some(Nodo::T(x)) => x.push_str(&t),
                    _ => p.h.push(Nodo::T(t.into_owned())),
                }
            }
            i = f;
            continue;
        }
        let r = &s[i..];
        if r.starts_with("<!--") {
            i += r.find("-->").ok_or_else(mal)? + 3;
        } else if let Some(c) = r.strip_prefix("<![CDATA[") {
            let f = c.find("]]>").ok_or_else(mal)?;
            if let Some(p) = pila.last_mut() {
                p.h.push(Nodo::T(c[..f].to_string()));
            }
            i += 9 + f + 3;
        } else if r.starts_with("<?") {
            i += r.find("?>").ok_or_else(mal)? + 2;
        } else if r.starts_with("<!") {
            return Err("XML con DOCTYPE".into());
        } else if let Some(c) = r.strip_prefix("</") {
            let f = c.find('>').ok_or_else(mal)?;
            i += 2 + f + 1;
            let e = pila.pop().ok_or_else(mal)?;
            match pila.last_mut() {
                Some(p) => p.h.push(Nodo::E(e)),
                None => return Ok(e),
            }
        } else {
            // Etiqueta de apertura: hay que saltar las comillas de los atributos.
            let mut q = 0u8;
            let f = r.bytes().position(|c| {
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
            });
            let f = f.ok_or_else(mal)?;
            i += f + 1;
            let t = &r[1..f];
            let (t, vacia) = t.strip_suffix('/').map_or((t, false), |t| (t, true));
            let k = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
            let mut e = El { n: t[..k].to_string(), a: atributos(&t[k..]), h: vec![] };
            nodos += 1 + e.a.len();
            if nodos > MAX_NODOS || pila.len() >= MAX_PROF {
                return Err("XML demasiado grande o profundo".into());
            }
            for (k, v) in &e.a {
                let p = if k == "xmlns" { Some("") } else { k.strip_prefix("xmlns:") };
                if let Some(p) = p {
                    if let Some((_, canon)) = ESPACIOS.iter().find(|(u, _)| u == v) {
                        if p != *canon {
                            prefijos.retain(|x| x.0 != p);
                            prefijos.push((p.to_string(), canon.to_string()));
                        }
                    }
                }
            }
            if !prefijos.is_empty() {
                e.n = normal(&e.n, &prefijos, true);
                for (k, _) in e.a.iter_mut() {
                    if k.contains(':') && !k.starts_with("xmlns") {
                        *k = normal(k, &prefijos, false);
                    }
                }
            }
            if vacia {
                match pila.last_mut() {
                    Some(p) => p.h.push(Nodo::E(e)),
                    None => return Ok(e),
                }
            } else {
                pila.push(e);
            }
        }
    }
    Err(mal())
}

fn normal(n: &str, prefijos: &[(String, String)], elemento: bool) -> String {
    let (p, l) = n.split_once(':').unwrap_or(("", n));
    if p.is_empty() && !elemento {
        return n.into();
    }
    match prefijos.iter().find(|x| x.0 == p) {
        Some((_, c)) if c.is_empty() => l.into(),
        Some((_, c)) => format!("{c}:{l}"),
        None => n.into(),
    }
}

fn atributos(mut r: &str) -> Vec<(String, String)> {
    let mut v = vec![];
    while let Some(i) = r.find('=') {
        let k = r[..i].trim();
        let resto = r[i + 1..].trim_start();
        let Some(q) = resto.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let Some(f) = resto[1..].find(q) else { break };
        v.push((k.to_string(), desescapar(resto[1..1 + f].as_bytes()).into_owned()));
        r = &resto[1 + f + 1..];
    }
    v
}

/// Texto escapado para XML (contenido y atributos).
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' | '\n' => o.push(c),
            // XML 1.0 no admite los demás controles.
            c if (c as u32) < 32 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => o.push(c),
        }
    }
    o
}

/// Escritor de XML con atributos en línea: `x.abre("a:p", &[("algn", "ctr")])`.
#[derive(Default)]
pub struct Xml(pub String);
impl Xml {
    pub fn abre(&mut self, n: &str, a: &[(&str, &str)]) {
        self.etiqueta(n, a, false);
    }
    pub fn vacio(&mut self, n: &str, a: &[(&str, &str)]) {
        self.etiqueta(n, a, true);
    }
    fn etiqueta(&mut self, n: &str, a: &[(&str, &str)], vacia: bool) {
        self.0.push('<');
        self.0.push_str(n);
        for (k, v) in a {
            let _ = write!(self.0, " {k}=\"{}\"", esc(v));
        }
        self.0.push_str(if vacia { "/>" } else { ">" });
    }
    pub fn cierra(&mut self, n: &str) {
        self.0.push_str("</");
        self.0.push_str(n);
        self.0.push('>');
    }
    pub fn texto(&mut self, t: &str) {
        self.0.push_str(&esc(t));
    }
    pub fn crudo(&mut self, t: &str) {
        self.0.push_str(t);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn mezcla_texto_y_prefijos() {
        let x = leer("<?xml version='1.0'?><o:raiz xmlns:o='urn:oasis:names:tc:opendocument:xmlns:text:1.0' o:a='1 &amp; 2'>uno <o:s>dos</o:s> tres<![CDATA[<x>]]></o:raiz>".as_bytes()).unwrap();
        assert_eq!(x.n, "text:raiz");
        assert_eq!(x.atr("text:a"), Some("1 & 2"));
        assert_eq!(x.texto(), "uno dos tres<x>");
        assert!(matches!(&x.h[1], Nodo::E(e) if e.es("text:s")));
        assert!(leer(b"<!DOCTYPE a><a/>").is_err());
        assert!(leer(b"<a><b>").is_err());
        assert!(leer("<a>".repeat(1000).as_bytes()).is_err());
        assert!(leer(b"").is_err());
    }
}
