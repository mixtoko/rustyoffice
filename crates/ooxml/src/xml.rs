//! Lector XML en flujo, pequeño y con límites, y un árbol ligero para partes pequeñas.
use crate::Error;
use memchr::{memchr, memchr2, memmem};
use std::borrow::Cow;
use std::io::Read;
use std::ops::Range;

const BLOQUE: usize = 64 * 1024;
const MAX_FICHA: usize = 64 << 20;
pub const MAX_PROFUNDIDAD: usize = 256;
/// Elementos y atributos que se guardan en árboles por cada parte (unos 600 MB).
const MAX_NODOS: usize = 6_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ev {
    Abre,
    Cierra,
    Texto,
    Fin,
}

/// Cada `sig` invalida los datos del evento anterior.
pub struct Lector<R> {
    r: R,
    buf: Vec<u8>,
    pos: usize,
    fin_datos: bool,
    nombre: Range<usize>,
    datos: Range<usize>,
    cdata: bool,
    cierre_pendiente: bool,
    profundidad: usize,
    nodos: usize,
}

pub fn local(n: &[u8]) -> &[u8] {
    match memchr(b':', n) {
        Some(i) => &n[i + 1..],
        None => n,
    }
}

pub fn desescapar(b: &[u8]) -> Cow<'_, str> {
    let s = String::from_utf8_lossy(b);
    if memchr(b'&', b).is_none() {
        return s;
    }
    let mut o = String::with_capacity(s.len());
    let mut resto: &str = &s;
    while let Some(i) = resto.find('&') {
        o.push_str(&resto[..i]);
        resto = &resto[i..];
        let fin = resto.bytes().take(12).position(|c| c == b';');
        let c = fin.and_then(|f| match &resto[1..f] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            e => {
                let e = e.strip_prefix('#')?;
                let n = match e.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok()?,
                    None => e.parse().ok()?,
                };
                char::from_u32(n)
            }
        });
        match (c, fin) {
            (Some(c), Some(f)) => {
                o.push(c);
                resto = &resto[f + 1..];
            }
            _ => {
                o.push('&');
                resto = &resto[1..];
            }
        }
    }
    o.push_str(resto);
    Cow::Owned(o)
}

impl<R: Read> Lector<R> {
    pub fn nuevo(r: R) -> Result<Self, Error> {
        let mut l = Lector {
            r,
            buf: Vec::new(),
            pos: 0,
            fin_datos: false,
            nombre: 0..0,
            datos: 0..0,
            cdata: false,
            cierre_pendiente: false,
            profundidad: 0,
            nodos: 0,
        };
        l.leer_mas()?;
        match l.buf.get(..2) {
            Some([0xFF, 0xFE]) => l.de_utf16(u16::from_le_bytes)?,
            Some([0xFE, 0xFF]) => l.de_utf16(u16::from_be_bytes)?,
            _ => {}
        }
        if l.buf.starts_with(&[0xEF, 0xBB, 0xBF]) {
            l.pos = 3;
        }
        Ok(l)
    }

    fn de_utf16(&mut self, f: fn([u8; 2]) -> u16) -> Result<(), Error> {
        while !self.fin_datos {
            self.leer_mas()?;
            if self.buf.len() > MAX_FICHA {
                return Err(Error::Grande);
            }
        }
        let u: Vec<u16> = self.buf[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect();
        self.buf = String::from_utf16_lossy(&u).into_bytes();
        Ok(())
    }

    /// Añade datos al final sin mover lo ya leído.
    fn leer_mas(&mut self) -> Result<(), Error> {
        let n = self.buf.len();
        if n - self.pos.min(n) > MAX_FICHA {
            return Err(Error::Grande);
        }
        self.buf.resize(n + BLOQUE, 0);
        let mut leido = 0;
        while leido < BLOQUE {
            match self.r.read(&mut self.buf[n + leido..]) {
                Ok(0) => {
                    self.fin_datos = true;
                    break;
                }
                Ok(k) => leido += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    self.buf.truncate(n);
                    return Err(Error::de_io(e));
                }
            }
        }
        self.buf.truncate(n + leido);
        Ok(())
    }

    fn buscar(&mut self, desde: usize, aguja: &[u8]) -> Result<usize, Error> {
        let mut d = desde;
        loop {
            if d <= self.buf.len() {
                if let Some(i) = memmem::find(&self.buf[d..], aguja) {
                    return Ok(d + i);
                }
            }
            if self.fin_datos {
                return Err(Error::Danado("XML incompleto".into()));
            }
            d = self.buf.len().saturating_sub(aguja.len()).max(desde);
            self.leer_mas()?;
        }
    }

    /// Posición del `>` que cierra la etiqueta, sin confundirse con las comillas.
    fn fin_etiqueta(&mut self) -> Result<usize, Error> {
        let mut i = self.pos + 1;
        let mut comilla = 0u8;
        loop {
            while i < self.buf.len() {
                let c = self.buf[i];
                if comilla != 0 {
                    match memchr(comilla, &self.buf[i..]) {
                        Some(k) => {
                            i += k;
                            comilla = 0;
                        }
                        None => {
                            i = self.buf.len();
                            continue;
                        }
                    }
                } else if c == b'"' || c == b'\'' {
                    comilla = c;
                } else if c == b'>' {
                    return Ok(i);
                }
                i += 1;
            }
            if self.fin_datos {
                return Err(Error::Danado("XML incompleto".into()));
            }
            self.leer_mas()?;
        }
    }

    pub fn sig(&mut self) -> Result<Ev, Error> {
        if self.cierre_pendiente {
            self.cierre_pendiente = false;
            self.profundidad -= 1;
            return Ok(Ev::Cierra);
        }
        loop {
            if self.pos >= BLOQUE {
                let p = self.pos;
                self.buf.copy_within(p.., 0);
                self.buf.truncate(self.buf.len() - p);
                self.pos = 0;
            }
            while self.buf.len() - self.pos < 9 && !self.fin_datos {
                self.leer_mas()?;
            }
            if self.pos >= self.buf.len() {
                if self.profundidad > 0 {
                    return Err(Error::Danado("XML incompleto".into()));
                }
                return Ok(Ev::Fin);
            }
            if self.buf[self.pos] != b'<' {
                let ini = self.pos;
                let mut d = ini;
                let fin = loop {
                    if let Some(i) = memchr(b'<', &self.buf[d..]) {
                        break d + i;
                    }
                    if self.fin_datos {
                        break self.buf.len();
                    }
                    d = self.buf.len();
                    self.leer_mas()?;
                };
                self.pos = fin;
                self.datos = ini..fin;
                self.cdata = false;
                return Ok(Ev::Texto);
            }
            let r = &self.buf[self.pos..];
            if r.starts_with(b"<!--") {
                self.pos = self.buscar(self.pos + 4, b"-->")? + 3;
            } else if r.starts_with(b"<![CDATA[") {
                let ini = self.pos + 9;
                let f = self.buscar(ini, b"]]>")?;
                self.datos = ini..f;
                self.cdata = true;
                self.pos = f + 3;
                return Ok(Ev::Texto);
            } else if r.starts_with(b"<?") {
                self.pos = self.buscar(self.pos + 2, b"?>")? + 2;
            } else if r.starts_with(b"<!") {
                // OOXML prohíbe DOCTYPE: evita entidades expansivas.
                return Err(Error::Danado("XML con DOCTYPE".into()));
            } else {
                let f = self.fin_etiqueta()?;
                let mut ini = self.pos + 1;
                self.pos = f + 1;
                let cierra = self.buf.get(ini) == Some(&b'/');
                if cierra {
                    ini += 1;
                }
                let ini = ini.min(f);
                let vacia = !cierra && f > ini && self.buf[f - 1] == b'/';
                let fin = if vacia { f - 1 } else { f };
                let fin_nombre = self.buf[ini..fin]
                    .iter()
                    .position(|c| c.is_ascii_whitespace())
                    .map_or(fin, |i| ini + i);
                let l = local(&self.buf[ini..fin_nombre]).len();
                self.nombre = fin_nombre - l..fin_nombre;
                self.datos = fin_nombre..fin;
                if cierra {
                    if self.profundidad == 0 {
                        return Err(Error::Danado("XML mal cerrado".into()));
                    }
                    self.profundidad -= 1;
                    return Ok(Ev::Cierra);
                }
                self.profundidad += 1;
                if self.profundidad > MAX_PROFUNDIDAD {
                    return Err(Error::Danado("XML demasiado profundo".into()));
                }
                self.cierre_pendiente = vacia;
                return Ok(Ev::Abre);
            }
        }
    }

    /// Nombre sin prefijo.
    pub fn nombre(&self) -> &[u8] {
        &self.buf[self.nombre.clone()]
    }

    pub fn texto(&self) -> Cow<'_, str> {
        let b = &self.buf[self.datos.clone()];
        if self.cdata {
            String::from_utf8_lossy(b)
        } else {
            desescapar(b)
        }
    }

    pub fn atributos(&self) -> Atributos<'_> {
        Atributos(&self.buf[self.datos.clone()])
    }

    /// Valor sin desescapar; para números y referencias.
    pub fn atr_b(&self, n: &[u8]) -> Option<&[u8]> {
        self.atributos().find(|(k, _)| *k == n).map(|(_, v)| v)
    }

    pub fn atr(&self, n: &str) -> Option<Cow<'_, str>> {
        self.atr_b(n.as_bytes()).map(desescapar)
    }

    pub fn atr_num<T: std::str::FromStr>(&self, n: &str) -> Option<T> {
        std::str::from_utf8(self.atr_b(n.as_bytes())?).ok()?.trim().parse().ok()
    }

    /// Tras un `Abre`, reúne el texto hasta su cierre.
    pub fn texto_hasta_cierre(&mut self) -> Result<String, Error> {
        let mut o = String::new();
        let mut p = 1;
        while p > 0 {
            match self.sig()? {
                Ev::Abre => p += 1,
                Ev::Cierra => p -= 1,
                Ev::Texto => o.push_str(&self.texto()),
                Ev::Fin => return Err(Error::Danado("XML incompleto".into())),
            }
        }
        Ok(o)
    }

    /// Tras un `Abre`, construye el árbol de ese elemento.
    pub fn nodo(&mut self) -> Result<Nodo, Error> {
        let mut n = Nodo {
            nombre: String::from_utf8_lossy(self.nombre()).into(),
            atributos: self
                .atributos()
                .map(|(k, v)| (String::from_utf8_lossy(k).into(), desescapar(v).into()))
                .collect(),
            hijos: Vec::new(),
            texto: String::new(),
            id: 0,
        };
        self.nodos += 1 + n.atributos.len();
        if self.nodos > MAX_NODOS {
            return Err(Error::Grande);
        }
        loop {
            match self.sig()? {
                Ev::Abre => n.hijos.push(self.nodo()?),
                Ev::Cierra => return Ok(n),
                Ev::Texto => n.texto.push_str(&self.texto()),
                Ev::Fin => return Err(Error::Danado("XML incompleto".into())),
            }
        }
    }
}

pub struct Atributos<'a>(&'a [u8]);

impl<'a> Iterator for Atributos<'a> {
    type Item = (&'a [u8], &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let b = self.0;
        let ini = b.iter().position(|c| !c.is_ascii_whitespace())?;
        let b = &b[ini..];
        let ig = memchr(b'=', b)?;
        let q = ig + 1 + memchr2(b'"', b'\'', &b[ig + 1..])?;
        let fin = q + 1 + memchr(b[q], &b[q + 1..])?;
        self.0 = &b[fin + 1..];
        Some((b[..ig].trim_ascii(), &b[q + 1..fin]))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Nodo {
    pub nombre: Box<str>,
    atributos: Vec<(Box<str>, Box<str>)>,
    pub hijos: Vec<Nodo>,
    pub texto: String,
    /// Del elemento editable del que sale, o cero.
    pub id: u32,
}

impl Nodo {
    pub(crate) fn con(nombre: &[u8], atributos: Vec<(Box<str>, Box<str>)>, hijos: Vec<Nodo>, texto: String, id: u32) -> Nodo {
        Nodo { nombre: String::from_utf8_lossy(nombre).into(), atributos, hijos, texto, id }
    }
    pub fn leer(b: &[u8]) -> Result<Nodo, Error> {
        let mut l = Lector::nuevo(b)?;
        loop {
            match l.sig()? {
                Ev::Abre => return l.nodo(),
                Ev::Fin => return Err(Error::Danado("XML vacío".into())),
                _ => {}
            }
        }
    }
    pub fn es(&self, n: &str) -> bool {
        &*self.nombre == n
    }
    pub fn hijo(&self, n: &str) -> Option<&Nodo> {
        self.hijos.iter().find(|h| h.es(n))
    }
    pub fn todos<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a Nodo> {
        self.hijos.iter().filter(move |h| h.es(n))
    }
    pub fn ruta(&self, p: &[&str]) -> Option<&Nodo> {
        p.iter().try_fold(self, |n, x| n.hijo(x))
    }
    /// Primer descendiente con ese nombre, en orden del documento.
    pub fn buscar(&self, n: &str) -> Option<&Nodo> {
        self.hijos.iter().find_map(|h| if h.es(n) { Some(h) } else { h.buscar(n) })
    }
    pub fn recorrer<'a>(&'a self, f: &mut dyn FnMut(&'a Nodo)) {
        f(self);
        self.hijos.iter().for_each(|h| h.recorrer(f));
    }
    /// Atributo por nombre, con o sin prefijo (`val` encuentra `w:val`).
    pub fn atr(&self, n: &str) -> Option<&str> {
        self.atributos
            .iter()
            .find(|(k, _)| &**k == n)
            .or_else(|| self.atributos.iter().find(|(k, _)| local(k.as_bytes()) == n.as_bytes()))
            .map(|(_, v)| &**v)
    }
    /// Identificador de relación: solo atributos con prefijo (`r:id`, no `id`).
    pub fn rel(&self, n: &str) -> Option<&str> {
        self.atributos
            .iter()
            .find(|(k, _)| k.contains(':') && local(k.as_bytes()) == n.as_bytes())
            .map(|(_, v)| &**v)
    }
    pub fn num<T: std::str::FromStr>(&self, n: &str) -> Option<T> {
        self.atr(n)?.trim().parse().ok()
    }
    /// Valor booleano al estilo OOXML: elemento presente sin `val` es verdadero.
    pub fn activo(&self) -> bool {
        !matches!(self.atr("val"), Some("0" | "false" | "off" | "none"))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn lee_arbol_y_entidades() {
        let n = Nodo::leer("<?xml version='1.0'?><a:x r:id='k' id='3'><b v=\"1 &gt; 0\"/>a&amp;&#241;<![CDATA[<z>]]></a:x>".as_bytes()).unwrap();
        assert_eq!((&*n.nombre, n.rel("id"), n.atr("id")), ("x", Some("k"), Some("3")));
        assert_eq!(n.hijo("b").unwrap().atr("v"), Some("1 > 0"));
        assert_eq!(n.texto, "a&ñ<z>");
    }
    #[test]
    fn xml_profundo_da_error() {
        let s = "<a>".repeat(5000);
        assert!(Nodo::leer(s.as_bytes()).is_err());
    }
    #[test]
    fn rechaza_doctype_y_truncado() {
        assert!(Nodo::leer(b"<!DOCTYPE a><a/>").is_err());
        assert!(Nodo::leer(b"<a><b>").is_err());
        assert!(Nodo::leer(b"<a b='").is_err());
        assert!(Nodo::leer(b"").is_err());
    }
    #[test]
    fn utf16() {
        let mut b = vec![0xFF, 0xFE];
        "<a>ñ</a>".encode_utf16().for_each(|u| b.extend(u.to_le_bytes()));
        assert_eq!(Nodo::leer(&b).unwrap().texto, "ñ");
    }
    #[test]
    fn etiquetas_entre_bloques() {
        let mut s = String::from("<r>");
        for i in 0..20000 {
            s += &format!("<c v='{i}'>t{i}</c>");
        }
        s += "</r>";
        let n = Nodo::leer(s.as_bytes()).unwrap();
        assert_eq!(n.hijos.len(), 20000);
        assert!(n.hijos.iter().enumerate().all(|(i, c)| c.num("v") == Some(i) && c.texto == format!("t{i}")));
    }
}
