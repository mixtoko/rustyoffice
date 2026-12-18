//! Lectura tolerante del HTML que dejan otras aplicaciones en el portapapeles: párrafos con
//! negrita, cursiva, subrayado, tachado, enlaces, títulos, listas y tablas sencillas.
//! Es un dato no fiable: tamaño y profundidad limitados, sin scripts ni estilos.

const MAX: usize = 4 << 20;
const MAX_BLOQUES: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrozoHtml {
    pub texto: String,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: bool,
    pub tachado: bool,
    pub enlace: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum BloqueHtml {
    Parrafo {
        /// Nivel de título: 0 es `h1`.
        titulo: Option<u8>,
        /// Numerada o con viñetas.
        lista: Option<bool>,
        trozos: Vec<TrozoHtml>,
    },
    /// Filas de celdas, cada una con su texto.
    Tabla(Vec<Vec<Vec<TrozoHtml>>>),
}

#[derive(Clone, Default)]
struct Estilo {
    negrita: bool,
    cursiva: bool,
    subrayado: bool,
    tachado: bool,
    enlace: Option<String>,
}

fn entidad(s: &str) -> Option<char> {
    Some(match s {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "laquo" => '«',
        "raquo" => '»',
        "iexcl" => '¡',
        "iquest" => '¿',
        "euro" => '€',
        "copy" => '©',
        "reg" => '®',
        "deg" => '°',
        "middot" => '·',
        "bull" => '•',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        _ => {
            let n = s.strip_prefix('#')?;
            let v = match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok()?,
                None => n.parse().ok()?,
            };
            char::from_u32(v).filter(|c| !c.is_control() || matches!(c, '\t' | '\n'))?
        }
    })
}
fn desescapar(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut r = s;
    while let Some(i) = r.find('&') {
        o.push_str(&r[..i]);
        r = &r[i..];
        match r[1..].find(';').filter(|f| *f <= 10).and_then(|f| entidad(&r[1..1 + f]).map(|c| (c, f))) {
            Some((c, f)) => {
                o.push(c);
                r = &r[f + 2..];
            }
            None => {
                o.push('&');
                r = &r[1..];
            }
        }
    }
    o.push_str(r);
    o
}
/// Valor de un atributo de una etiqueta ya en minúsculas.
fn atributo(tag: &str, nombre: &str) -> Option<String> {
    let l = tag.to_ascii_lowercase();
    let mut desde = 0;
    while let Some(i) = l[desde..].find(nombre).map(|i| i + desde) {
        desde = i + nombre.len();
        let antes = l[..i].chars().last();
        if !antes.is_some_and(char::is_whitespace) {
            continue;
        }
        let resto = l[desde..].trim_start();
        let Some(resto) = resto.strip_prefix('=') else { continue };
        let resto = resto.trim_start();
        let k = tag.len() - resto.len();
        let original = &tag[k..];
        let v = match original.chars().next() {
            Some(q @ ('"' | '\'')) => original[1..].split(q).next().unwrap_or(""),
            _ => original.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or(""),
        };
        return Some(desescapar(v));
    }
    None
}

pub fn leer(html: &str) -> Vec<BloqueHtml> {
    let html = &html[..html.len().min(MAX)];
    let html = &html[..(0..=html.len()).rev().find(|i| html.is_char_boundary(*i)).unwrap_or(0)];
    // Lo que va entre los marcadores de fragmento, si los hay.
    let html = match (html.find("<!--StartFragment-->"), html.find("<!--EndFragment-->")) {
        (Some(a), Some(b)) if a < b => &html[a + 20..b],
        _ => html,
    };
    let mut l = Lector { v: vec![], actual: vec![], pila: vec![Estilo::default()], titulo: None, listas: vec![], tabla: None, celda: None, salta: 0 };
    let mut r = html;
    while !r.is_empty() && l.v.len() < MAX_BLOQUES {
        if let Some(c) = r.strip_prefix("<!--") {
            r = c.find("-->").map_or("", |f| &c[f + 3..]);
            continue;
        }
        let Some(i) = r.find('<') else {
            l.texto(r);
            break;
        };
        l.texto(&r[..i]);
        r = &r[i..];
        let Some(f) = r.find('>') else { break };
        let tag = &r[1..f];
        r = &r[f + 1..];
        let cierra = tag.starts_with('/');
        let nombre: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        // Scripts y estilos no se leen.
        if !cierra && matches!(nombre.as_str(), "script" | "style" | "head" | "title") {
            let fin = format!("</{nombre}");
            r = r.to_ascii_lowercase().find(&fin).map_or("", |k| {
                let resto = &r[k..];
                resto.find('>').map_or("", |g| &resto[g + 1..])
            });
            continue;
        }
        l.etiqueta(&nombre, tag, cierra);
    }
    l.cerrar_parrafo();
    l.v
}

struct Lector {
    v: Vec<BloqueHtml>,
    actual: Vec<TrozoHtml>,
    pila: Vec<Estilo>,
    titulo: Option<u8>,
    /// Listas abiertas: numerada o no.
    listas: Vec<bool>,
    tabla: Option<Vec<Vec<Vec<TrozoHtml>>>>,
    celda: Option<Vec<TrozoHtml>>,
    salta: usize,
}
impl Lector {
    fn texto(&mut self, s: &str) {
        if s.is_empty() || self.salta > 0 {
            return;
        }
        // Los blancos del HTML valen un espacio.
        let t = desescapar(s);
        let mut x = String::with_capacity(t.len());
        for c in t.chars() {
            if c.is_whitespace() && c != '\u{a0}' {
                if !x.ends_with(' ') {
                    x.push(' ');
                }
            } else {
                x.push(if c == '\u{a0}' { ' ' } else { c });
            }
        }
        let destino = if self.celda.is_some() { self.celda.as_mut() } else { Some(&mut self.actual) };
        let Some(d) = destino else { return };
        if d.is_empty() || d.last().is_some_and(|t| t.texto.ends_with(['\n', ' '])) {
            x = x.trim_start().to_string();
        }
        if x.is_empty() {
            return;
        }
        let e = self.pila.last().cloned().unwrap_or_default();
        let nuevo = TrozoHtml { texto: x, negrita: e.negrita, cursiva: e.cursiva, subrayado: e.subrayado, tachado: e.tachado, enlace: e.enlace };
        match d.last_mut() {
            Some(u) if TrozoHtml { texto: String::new(), ..u.clone() } == TrozoHtml { texto: String::new(), ..nuevo.clone() } => u.texto.push_str(&nuevo.texto),
            _ => d.push(nuevo),
        }
    }
    fn cerrar_parrafo(&mut self) {
        if let Some(u) = self.actual.last_mut() {
            let t = u.texto.trim_end().to_string();
            u.texto = t;
        }
        self.actual.retain(|t| !t.texto.is_empty());
        if self.actual.is_empty() {
            return;
        }
        let trozos = std::mem::take(&mut self.actual);
        self.v.push(BloqueHtml::Parrafo { titulo: self.titulo, lista: self.listas.last().copied().filter(|_| self.titulo.is_none()), trozos });
    }
    fn etiqueta(&mut self, n: &str, tag: &str, cierra: bool) {
        let bloque = matches!(n, "p" | "div" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "pre" | "section" | "article" | "header" | "footer" | "ul" | "ol" | "table" | "tr");
        if bloque && self.celda.is_none() {
            self.cerrar_parrafo();
        }
        match n {
            "br" => {
                let d = if self.celda.is_some() { self.celda.as_mut() } else { None };
                match d {
                    Some(c) => c.push(TrozoHtml { texto: " ".into(), ..Default::default() }),
                    None => self.cerrar_parrafo(),
                }
                return;
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.titulo = (!cierra).then(|| n[1..].parse::<u8>().unwrap_or(1).saturating_sub(1).min(2));
                return;
            }
            "ul" | "ol" => {
                if cierra {
                    self.listas.pop();
                } else if self.listas.len() < 10 {
                    self.listas.push(n == "ol");
                }
                return;
            }
            "table" => {
                if cierra {
                    if let Some(t) = self.tabla.take().filter(|t| !t.is_empty()) {
                        self.v.push(BloqueHtml::Tabla(t));
                    }
                } else if self.tabla.is_none() {
                    self.tabla = Some(vec![]);
                } else {
                    // Tablas dentro de tablas: su texto va a la celda.
                }
                return;
            }
            "tr" => {
                if let (false, Some(t)) = (cierra, self.tabla.as_mut()) {
                    if t.len() < 1000 {
                        t.push(vec![]);
                    }
                }
                return;
            }
            "td" | "th" => {
                if cierra {
                    let c = self.celda.take().unwrap_or_default();
                    if let Some(f) = self.tabla.as_mut().and_then(|t| t.last_mut()).filter(|f| f.len() < 64) {
                        f.push(c);
                    }
                    self.pila.truncate(1);
                } else if self.tabla.is_some() {
                    if self.tabla.as_ref().is_some_and(|t| t.is_empty()) {
                        self.tabla.as_mut().map(|t| t.push(vec![]));
                    }
                    self.celda = Some(vec![]);
                    if n == "th" {
                        let mut e = self.pila.last().cloned().unwrap_or_default();
                        e.negrita = true;
                        self.pila.push(e);
                    }
                }
                return;
            }
            "img" | "hr" | "meta" | "link" | "input" => return,
            _ => {}
        }
        if bloque {
            return;
        }
        if cierra {
            if self.pila.len() > 1 {
                self.pila.pop();
            }
            return;
        }
        // Etiquetas de formato y `span` con estilo.
        let mut e = self.pila.last().cloned().unwrap_or_default();
        match n {
            "b" | "strong" => e.negrita = true,
            "i" | "em" | "cite" | "var" => e.cursiva = true,
            "u" | "ins" => e.subrayado = true,
            "s" | "strike" | "del" => e.tachado = true,
            "a" => e.enlace = atributo(tag, "href").filter(|h| crate::edicion::destino_valido(h).is_some()),
            _ => {}
        }
        if let Some(st) = atributo(tag, "style") {
            let st = st.to_lowercase().replace(' ', "");
            if st.contains("font-weight:bold") || st.contains("font-weight:700") || st.contains("font-weight:600") || st.contains("font-weight:800") {
                e.negrita = true;
            }
            if st.contains("font-weight:normal") || st.contains("font-weight:400") {
                e.negrita = false;
            }
            if st.contains("font-style:italic") {
                e.cursiva = true;
            }
            if st.contains("text-decoration:underline") || st.contains("text-decoration-line:underline") {
                e.subrayado = true;
            }
            if st.contains("line-through") {
                e.tachado = true;
            }
        }
        // Lo que no se cierra (o se cierra mal) no debe crecer sin límite.
        if self.pila.len() < 200 {
            self.pila.push(e);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn lee_formato_titulos_listas_y_tablas() {
        let h = "<html><head><style>p{}</style></head><body><!--StartFragment--><h1>Título</h1><p>Hola <b>negrita</b> y <span style=\"font-style: italic\">cursiva</span> &amp; <a href=\"https://x.es\">enlace</a><a href=\"javascript:x\">malo</a></p>\
                 <ul><li>uno</li><li>dos</li></ul><ol><li>tres</li></ol><table><tr><th>A</th><td>B</td></tr><tr><td>C</td><td>D &lt;</td></tr></table><p>fin<br>línea</p><script>alert(1)</script><!--EndFragment--></body></html>";
        let v = leer(h);
        assert_eq!(v.len(), 8, "{v:#?}");
        assert!(matches!(&v[0], BloqueHtml::Parrafo { titulo: Some(0), .. }));
        let BloqueHtml::Parrafo { trozos, .. } = &v[1] else { panic!() };
        let t: Vec<(&str, bool, bool, Option<&str>)> = trozos.iter().map(|t| (t.texto.as_str(), t.negrita, t.cursiva, t.enlace.as_deref())).collect();
        assert_eq!(t, [("Hola ", false, false, None), ("negrita", true, false, None), (" y ", false, false, None), ("cursiva", false, true, None), (" & ", false, false, None), ("enlace", false, false, Some("https://x.es")), ("malo", false, false, None)]);
        assert!(matches!(&v[2], BloqueHtml::Parrafo { lista: Some(false), .. }));
        assert!(matches!(&v[4], BloqueHtml::Parrafo { lista: Some(true), .. }));
        let BloqueHtml::Tabla(t) = &v[5] else { panic!() };
        assert_eq!(t.len(), 2);
        assert!(t[0][0][0].negrita && t[1][1][0].texto == "D <");
        assert!(matches!(&v[6], BloqueHtml::Parrafo { trozos, .. } if trozos[0].texto == "fin"));
        assert!(matches!(&v[7], BloqueHtml::Parrafo { trozos, .. } if trozos[0].texto == "línea"));
    }
    #[test]
    fn entradas_rotas_no_fallan() {
        for h in ["<", "<b", "&#xFFFFFFFF;", "&#0;<p>a", "<table><td>x", "</b></b></i><p>", &"<b>".repeat(10_000), "<a href=>x</a>", "<p style=>x", "ñ<p>á&"] {
            let _ = leer(h);
        }
    }
}
