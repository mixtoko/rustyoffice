//! Recorre XML sin convertirlo en árbol, para copiar tal cual lo que no cambia.
use ooxml::Error;

/// Un elemento dentro de un texto mayor. Las posiciones son del texto entero.
#[derive(Clone, Copy, Debug)]
pub struct Trozo<'a> {
    pub nombre: &'a str,
    pub attrs: &'a str,
    pub dentro: &'a str,
    pub ini: usize,
    pub fin: usize,
}
impl<'a> Trozo<'a> {
    pub fn local(&self) -> &'a str {
        self.nombre.rsplit(':').next().unwrap_or("")
    }
    pub fn atr(&self, n: &str) -> Option<&'a str> {
        atributos(self.attrs).find(|a| a.0 == n).map(|a| a.1)
    }
    pub fn todo(&self, s: &'a str) -> &'a str {
        &s[self.ini..self.fin]
    }
}
/// Pares nombre y valor, sin deshacer las entidades.
pub fn atributos(a: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut r = a;
    std::iter::from_fn(move || {
        let i = r.find('=')?;
        let k = r[..i].trim();
        let q = r[i + 1..].find(['"', '\''])? + i + 1;
        let c = r.as_bytes()[q] as char;
        let f = r[q + 1..].find(c)? + q + 1;
        let v = &r[q + 1..f];
        r = &r[f + 1..];
        Some((k, v))
    })
}
/// Los atributos con esos cambiados, añadidos o quitados (sin valor).
pub fn con_atributos(a: &str, cambios: &[(&str, Option<String>)]) -> String {
    let mut o = String::with_capacity(a.len() + 16);
    for (k, v) in atributos(a).filter(|x| !cambios.iter().any(|c| c.0 == x.0)) {
        let q = if v.contains('"') { '\'' } else { '"' };
        o += &format!(" {k}={q}{v}{q}");
    }
    for (k, v) in cambios {
        if let Some(v) = v {
            o += &format!(" {k}=\"{}\"", ooxml::arbol::escapar(v));
        }
    }
    o
}

fn mal() -> Error {
    Error::Danado("XML mal formado".into())
}
/// Fin de la etiqueta que empieza en `i`, incluido el `>`.
fn etiqueta(b: &[u8], i: usize) -> Result<usize, Error> {
    let mut q = 0u8;
    for (k, c) in b[i..].iter().enumerate() {
        match c {
            _ if q != 0 => {
                if *c == q {
                    q = 0
                }
            }
            b'"' | b'\'' => q = *c,
            b'>' => return Ok(i + k + 1),
            _ => {}
        }
    }
    Err(mal())
}
fn saltar(s: &str, i: usize) -> Result<Option<usize>, Error> {
    let r = &s[i..];
    let hasta = |x: &str| r.find(x).map(|k| Some(i + k + x.len())).ok_or_else(mal);
    if r.starts_with("<!--") {
        hasta("-->")
    } else if r.starts_with("<![CDATA[") {
        hasta("]]>")
    } else if r.starts_with("<?") {
        hasta("?>")
    } else if r.starts_with("<!") {
        Err(mal())
    } else {
        Ok(None)
    }
}

/// Siguiente elemento a partir de `i`, con todo lo que tiene dentro. `None` al acabar o al
/// llegar al cierre del padre.
pub fn siguiente(s: &str, mut i: usize) -> Result<Option<Trozo<'_>>, Error> {
    let b = s.as_bytes();
    loop {
        let Some(k) = s[i..].find('<') else { return Ok(None) };
        i += k;
        if let Some(f) = saltar(s, i)? {
            i = f;
            continue;
        }
        if b.get(i + 1) == Some(&b'/') {
            return Ok(None);
        }
        break;
    }
    let ini = i;
    let e = etiqueta(b, i)?;
    let vacia = b[e - 2] == b'/';
    let t = &s[i + 1..e - 1 - vacia as usize];
    let k = t.find(|c: char| c.is_ascii_whitespace()).unwrap_or(t.len());
    let (nombre, attrs) = (&t[..k], t[k..].trim_end());
    if vacia {
        return Ok(Some(Trozo { nombre, attrs, dentro: "", ini, fin: e }));
    }
    let (mut p, mut prof) = (e, 1);
    loop {
        p += s[p..].find('<').ok_or_else(mal)?;
        if let Some(f) = saltar(s, p)? {
            p = f;
            continue;
        }
        let f = etiqueta(b, p)?;
        if b[p + 1] == b'/' {
            prof -= 1;
            if prof == 0 {
                return Ok(Some(Trozo { nombre, attrs, dentro: &s[e..p], ini, fin: f }));
            }
        } else if b[f - 2] != b'/' {
            prof += 1;
        }
        p = f;
    }
}
/// Hijos directos de un fragmento.
pub fn hijos(s: &str) -> Result<Vec<Trozo<'_>>, Error> {
    let mut v = vec![];
    let mut i = 0;
    while let Some(t) = siguiente(s, i)? {
        i = t.fin;
        v.push(t);
    }
    Ok(v)
}

/// Una hoja partida en lo de antes y después de las celdas, y sus filas.
pub struct Partes<'a> {
    /// Prefijo de los nombres, con los dos puntos.
    pub pre: &'a str,
    pub antes: &'a str,
    pub attrs: &'a str,
    pub filas: &'a str,
    pub despues: &'a str,
}
pub fn partir(s: &str) -> Result<Partes<'_>, Error> {
    let mut i = 0;
    let b = s.as_bytes();
    loop {
        i += s[i..].find('<').ok_or_else(mal)?;
        match saltar(s, i)? {
            Some(f) => i = f,
            None => break,
        }
    }
    let e = etiqueta(b, i)?;
    let n = s[i + 1..e - 1].split(|c: char| c.is_ascii_whitespace() || c == '/').next().unwrap_or("");
    let pre = n.rfind(':').map_or("", |k| &n[..=k]);
    let mut p = e;
    while let Some(k) = s[p..].find('<') {
        let a = p + k;
        if let Some(f) = saltar(s, a)? {
            p = f;
            continue;
        }
        if b.get(a + 1) == Some(&b'/') {
            break;
        }
        let f = etiqueta(b, a)?;
        let t = &s[a + 1..f - 1];
        if t.split(|c: char| c.is_ascii_whitespace() || c == '/').next() == Some(&format!("{pre}sheetData")[..]) {
            let vacia = t.ends_with('/');
            let attrs = t[pre.len() + 9..].trim_end_matches('/').trim_end();
            if vacia {
                return Ok(Partes { pre, antes: &s[..a], attrs, filas: "", despues: &s[f..] });
            }
            let c = format!("</{pre}sheetData");
            let z = s[f..].rfind(&c).ok_or_else(mal)? + f;
            return Ok(Partes { pre, antes: &s[..a], attrs, filas: &s[f..z], despues: &s[etiqueta(b, z)?..] });
        }
        p = siguiente(s, a)?.ok_or_else(mal)?.fin;
    }
    Err(Error::Danado("la hoja no tiene celdas".into()))
}
/// Texto de una parte, sea cual sea su codificación.
pub fn texto(b: &[u8]) -> Result<String, Error> {
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        return Ok(String::from_utf8_lossy(&ooxml::arbol::Arbol::leer(b)?.escribir()).into_owned());
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    std::str::from_utf8(b).map(String::from).map_err(|_| Error::Danado("codificación no compatible para editar".into()))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn recorre() {
        let s = "<?xml?><x:a b='1'><x:p/><!-- <x:sheetData> --><x:sheetData k=\"2\"><x:row r=\"1\" s='>'><x:c><![CDATA[</x:row>]]></x:c></x:row><x:row/></x:sheetData><x:z/></x:a>";
        let p = partir(s).unwrap();
        assert_eq!((p.pre, p.attrs, p.despues), ("x:", " k=\"2\"", "<x:z/></x:a>"));
        let h = hijos(p.filas).unwrap();
        assert_eq!((h.len(), h[0].atr("s"), h[0].local(), hijos(h[0].dentro).unwrap().len()), (2, Some(">"), "row", 1));
        assert_eq!(con_atributos(" a=\"1\" b='x\"y'", &[("a", None), ("c", Some("<".into()))]), " b='x\"y' c=\"&lt;\"");
        assert_eq!(partir("<a><sheetData/></a>").unwrap().filas, "");
        for m in ["", "<", "<a>", "<a><sheetData>", "<a><b></a>", "<a><sheetData><row></a>"] {
            assert!(partir(m).is_err(), "{m}");
        }
    }
}
