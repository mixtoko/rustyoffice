//! Lossless XML tree, to edit one part and give back the rest exactly as it was.
use crate::xml::{desescapar, local, Nodo, MAX_PROFUNDIDAD};
use crate::Error;

#[derive(Clone, Debug)]
pub struct Elem {
    /// Unique within its tree and never zero.
    pub id: u32,
    /// With prefix.
    pub nombre: Box<str>,
    /// As written, with the leading space.
    attrs: Box<str>,
    pub hijos: Vec<Hijo>,
}
#[derive(Clone, Debug)]
pub enum Hijo {
    E(Elem),
    /// Escaped text, CDATA, comments and processing instructions.
    T(Box<str>),
}
#[derive(Clone, Debug)]
pub struct Arbol {
    antes: Box<str>,
    pub raiz: Elem,
    sig: u32,
}

pub fn escapar(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' | '\n' => o.push(c),
            '\r' => o.push_str("&#13;"),
            // XML 1.0 does not allow the other control characters.
            c if (c as u32) < 32 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => o.push(c),
        }
    }
    o
}

/// Inserts a child where it belongs according to `orden`.
pub fn insertar(padre: &mut Elem, e: Elem, orden: &[&str]) {
    let k = |n: &str| orden.iter().position(|x| *x == n).unwrap_or(orden.len());
    let mio = k(e.local());
    let i = padre.hijos.iter().rposition(|h| matches!(h, Hijo::E(x) if k(x.local()) <= mio)).map_or(0, |i| i + 1);
    padre.hijos.insert(i, Hijo::E(e));
}

impl Elem {
    /// The same element without content.
    pub fn sin_hijos(&self) -> Elem {
        Elem { id: self.id, nombre: self.nombre.clone(), attrs: self.attrs.clone(), hijos: vec![] }
    }
    pub fn local(&self) -> &str {
        self.nombre.rsplit(':').next().unwrap_or("")
    }
    pub fn prefijo(&self) -> &str {
        self.nombre.split_once(':').map_or("", |p| p.0)
    }
    pub fn es(&self, n: &str) -> bool {
        self.local() == n
    }
    /// Prefix with which a namespace was declared here.
    pub fn nombre_espacio(&self, uri: &str) -> Option<String> {
        self.lista().into_iter().find(|a| a.1 == uri).and_then(|a| a.0.strip_prefix("xmlns:").map(String::from))
    }
    pub fn elems(&self) -> impl DoubleEndedIterator<Item = &Elem> {
        self.hijos.iter().filter_map(|h| if let Hijo::E(e) = h { Some(e) } else { None })
    }
    pub fn elems_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Elem> {
        self.hijos.iter_mut().filter_map(|h| if let Hijo::E(e) = h { Some(e) } else { None })
    }
    pub fn hijo(&self, n: &str) -> Option<&Elem> {
        self.elems().find(|e| e.es(n))
    }
    pub fn hijo_mut(&mut self, n: &str) -> Option<&mut Elem> {
        self.elems_mut().find(|e| e.es(n))
    }
    pub fn quitar(&mut self, n: &str) -> bool {
        let a = self.hijos.len();
        self.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es(n)));
        a != self.hijos.len()
    }
    fn lista(&self) -> Vec<(&str, &str)> {
        let mut v = vec![];
        let mut r: &str = &self.attrs;
        while let Some(i) = r.find('=') {
            let k = r[..i].trim();
            let Some(q) = r[i + 1..].find(['"', '\'']) else { break };
            let ini = i + 1 + q + 1;
            let Some(f) = r[ini..].find(r.as_bytes()[ini - 1] as char) else { break };
            v.push((k, &r[ini..ini + f]));
            r = &r[ini + f + 1..];
        }
        v
    }
    /// By full name or, if not found, without prefix.
    pub fn atr(&self, n: &str) -> Option<String> {
        let l = self.lista();
        let v = l.iter().find(|a| a.0 == n).or_else(|| l.iter().find(|a| local(a.0.as_bytes()) == n.as_bytes()))?.1;
        Some(desescapar(v.as_bytes()).into_owned())
    }
    /// Changes the attribute if it exists, keeping whatever prefix it has; otherwise adds it as `n`.
    pub fn poner_atr(&mut self, n: &str, v: &str) {
        let mut o = String::with_capacity(self.attrs.len() + n.len() + v.len() + 4);
        let mut hecho = false;
        let sin = local(n.as_bytes()).to_vec();
        for (k, x) in self.lista() {
            if !hecho && (k == n || !k.starts_with("xmlns") && local(k.as_bytes()) == sin) {
                hecho = true;
                o += &format!(" {k}=\"{}\"", escapar(v));
            } else if x.contains('"') {
                o += &format!(" {k}='{x}'");
            } else {
                o += &format!(" {k}=\"{x}\"");
            }
        }
        if !hecho {
            o += &format!(" {n}=\"{}\"", escapar(v));
        }
        self.attrs = o.into();
    }
    pub fn quitar_atr(&mut self, n: &str) {
        let mut o = String::new();
        for (k, x) in self.lista() {
            if k != n && local(k.as_bytes()) != n.as_bytes() {
                let q = if x.contains('"') { '\'' } else { '"' };
                o += &format!(" {k}={q}{x}{q}");
            }
        }
        self.attrs = o.into();
    }
    pub fn texto(&self) -> String {
        self.hijos
            .iter()
            .filter_map(|h| match h {
                Hijo::T(t) if t.starts_with("<![CDATA[") => Some(t[9..t.len() - 3].to_string()),
                Hijo::T(t) if t.starts_with("<!--") || t.starts_with("<?") => None,
                Hijo::T(t) => Some(desescapar(t.as_bytes()).into_owned()),
                _ => None,
            })
            .collect()
    }
    pub fn poner_texto(&mut self, s: &str) {
        self.hijos.retain(|h| matches!(h, Hijo::E(_)));
        if !s.is_empty() {
            self.hijos.insert(0, Hijo::T(escapar(s).into()));
        }
    }
    pub fn buscar(&self, id: u32) -> Option<&Elem> {
        if self.id == id {
            return Some(self);
        }
        self.elems().find_map(|e| e.buscar(id))
    }
    pub fn buscar_mut(&mut self, id: u32) -> Option<&mut Elem> {
        if self.id == id {
            return Some(self);
        }
        self.elems_mut().find_map(|e| e.buscar_mut(id))
    }
    /// Child positions from here down to the element.
    pub fn camino(&self, id: u32) -> Option<Vec<usize>> {
        if self.id == id {
            return Some(vec![]);
        }
        self.hijos.iter().enumerate().find_map(|(i, h)| match h {
            Hijo::E(e) => e.camino(id).map(|mut c| {
                c.insert(0, i);
                c
            }),
            _ => None,
        })
    }
    pub fn en(&self, camino: &[usize]) -> Option<&Elem> {
        camino.iter().try_fold(self, |e, i| match e.hijos.get(*i) {
            Some(Hijo::E(x)) => Some(x),
            _ => None,
        })
    }
    pub fn en_mut(&mut self, camino: &[usize]) -> Option<&mut Elem> {
        camino.iter().try_fold(self, |e, i| match e.hijos.get_mut(*i) {
            Some(Hijo::E(x)) => Some(x),
            _ => None,
        })
    }
    pub fn recorrer<'a>(&'a self, f: &mut dyn FnMut(&'a Elem)) {
        f(self);
        self.elems().for_each(|e| e.recorrer(f));
    }
    pub fn recorrer_mut(&mut self, f: &mut dyn FnMut(&mut Elem)) {
        f(self);
        self.elems_mut().for_each(|e| e.recorrer_mut(f));
    }
    pub fn escribir(&self, o: &mut String) {
        o.push('<');
        o.push_str(&self.nombre);
        o.push_str(&self.attrs);
        if self.hijos.is_empty() {
            o.push_str("/>");
            return;
        }
        o.push('>');
        for h in &self.hijos {
            match h {
                Hijo::E(e) => e.escribir(o),
                Hijo::T(t) => o.push_str(t),
            }
        }
        o.push_str("</");
        o.push_str(&self.nombre);
        o.push('>');
    }
    /// The same tree in the form the readers use, with the identifiers.
    pub fn a_nodo(&self) -> Nodo {
        let a = self.lista().into_iter().map(|(k, v)| (k.into(), desescapar(v.as_bytes()).into())).collect();
        Nodo::con(local(self.nombre.as_bytes()), a, self.elems().map(Elem::a_nodo).collect(), self.texto(), self.id)
    }
}

impl Arbol {
    pub fn leer(b: &[u8]) -> Result<Arbol, Error> {
        let dano = |s: &str| Error::Danado(s.into());
        let s = match b.get(..2) {
            Some([0xFF, 0xFE]) => utf16(&b[2..], u16::from_le_bytes),
            Some([0xFE, 0xFF]) => utf16(&b[2..], u16::from_be_bytes),
            _ => String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b)).into_owned(),
        };
        let mut sig = 1u32;
        let mut pila: Vec<Elem> = vec![];
        let mut antes = String::new();
        let mut i = 0;
        while i < s.len() {
            let r = &s[i..];
            let n = if !r.starts_with('<') {
                r.find('<').unwrap_or(r.len())
            } else if r.starts_with("<!--") {
                r.find("-->").ok_or_else(|| dano("XML incompleto"))? + 3
            } else if r.starts_with("<![CDATA[") {
                r.find("]]>").ok_or_else(|| dano("XML incompleto"))? + 3
            } else if r.starts_with("<?") {
                r.find("?>").ok_or_else(|| dano("XML incompleto"))? + 2
            } else if r.starts_with("<!") {
                return Err(dano("XML con DOCTYPE"));
            } else {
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
                let f = f.ok_or_else(|| dano("XML incompleto"))?;
                i += f + 1;
                let t = &r[1..f];
                let cerrado = if let Some(n) = t.strip_prefix('/') {
                    let e = pila.pop().ok_or_else(|| dano("XML mal cerrado"))?;
                    if *e.nombre != *n.trim() {
                        return Err(dano("XML mal cerrado"));
                    }
                    Some(e)
                } else {
                    let (t, vacia) = t.strip_suffix('/').map_or((t, false), |t| (t, true));
                    let k = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
                    let e = Elem { id: sig, nombre: t[..k].into(), attrs: t[k..].trim_end().into(), hijos: vec![] };
                    sig += 1;
                    if pila.len() >= MAX_PROFUNDIDAD || sig > 20_000_000 {
                        return Err(Error::Grande);
                    }
                    if vacia {
                        Some(e)
                    } else {
                        pila.push(e);
                        None
                    }
                };
                if let Some(e) = cerrado {
                    match pila.last_mut() {
                        Some(p) => p.hijos.push(Hijo::E(e)),
                        None => return Ok(Arbol { antes: antes.into(), raiz: e, sig }),
                    }
                }
                continue;
            };
            match pila.last_mut() {
                Some(p) => p.hijos.push(Hijo::T(r[..n].into())),
                None if r.starts_with("<?xml") => antes = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n".into(),
                None => {}
            }
            i += n;
        }
        Err(dano("XML incompleto"))
    }
    pub fn nuevo_id(&mut self) -> u32 {
        self.sig += 1;
        self.sig - 1
    }
    pub fn nuevo(&mut self, nombre: &str) -> Elem {
        Elem { id: self.nuevo_id(), nombre: nombre.into(), attrs: "".into(), hijos: vec![] }
    }
    /// Copy with its own identifiers.
    pub fn copia(&mut self, e: &Elem) -> Elem {
        let mut c = e.clone();
        c.recorrer_mut(&mut |x| {
            x.id = self.sig;
            self.sig += 1;
        });
        c
    }
    /// Standalone XML fragment with a single element.
    pub fn de_texto(&mut self, s: &str) -> Elem {
        let a = Arbol::leer(s.as_bytes()).expect("XML propio");
        self.copia(&a.raiz)
    }
    pub fn escribir(&self) -> Vec<u8> {
        let mut o = self.antes.to_string();
        self.raiz.escribir(&mut o);
        o.into_bytes()
    }
}

fn utf16(b: &[u8], f: fn([u8; 2]) -> u16) -> String {
    String::from_utf16_lossy(&b.chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:a xmlns:w=\"u\" r:id='a\"b'><w:b  w:v=\"1 &gt; 0\"/> x&amp;y <!-- c --><![CDATA[<z>]]><w:c><d/></w:c></w:a>";
    #[test]
    fn sin_perdidas() {
        let a = Arbol::leer(X.as_bytes()).unwrap();
        assert_eq!(String::from_utf8(a.escribir()).unwrap(), X);
        assert_eq!(a.raiz.texto(), " x&y <z>");
        let n = a.raiz.a_nodo();
        assert_eq!((n.hijo("b").unwrap().atr("v"), n.rel("id")), (Some("1 > 0"), Some("a\"b")));
        assert!(n.id > 0 && n.hijo("c").unwrap().id > n.id);
    }
    #[test]
    fn edita() {
        let mut a = Arbol::leer(X.as_bytes()).unwrap();
        let b = a.raiz.hijo_mut("b").unwrap();
        b.poner_atr("w:v", "a<\"b\"");
        b.poner_atr("w:n", "2");
        assert_eq!((b.atr("v"), b.atr("n")), (Some("a<\"b\"".into()), Some("2".into())));
        b.quitar_atr("v");
        b.poner_texto("uno\u{1} & dos");
        let mut o = String::new();
        b.escribir(&mut o);
        assert_eq!(o, "<w:b w:n=\"2\">uno &amp; dos</w:b>");
        let c = a.raiz.hijo("c").unwrap().clone();
        let d = a.copia(&c);
        assert!(d.id != c.id && a.raiz.camino(c.id).map(|p| a.raiz.en(&p).unwrap().id) == Some(c.id));
    }
    #[test]
    fn basura() {
        for s in ["", "<", "<a", "<a>", "</a>", "<a></b>", "<a b='>", "<!DOCTYPE a><a/>", "<a><!--", "x"] {
            assert!(Arbol::leer(s.as_bytes()).is_err(), "{s}");
        }
    }
}
