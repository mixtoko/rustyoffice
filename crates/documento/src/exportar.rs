//! Salidas sencillas del documento: texto plano y HTML. Se ven los cambios como aceptados.
use crate::*;

fn borrado(t: &Trozo) -> bool {
    t.prop.cambio.as_ref().is_some_and(|c| c.tipo == TipoRev::Borrado)
}
/// Texto de un párrafo entre dos posiciones de `logico`, sin lo borrado.
fn texto_de(p: &Parrafo, desde: usize, hasta: usize) -> String {
    let mut s = String::new();
    let mut q = 0;
    for t in &p.trozos {
        let fin = q + t.cont.largo();
        let (a, b) = (desde.max(q), hasta.min(fin));
        if a < b && !borrado(t) {
            match &t.cont {
                Cont::Texto(x) => s.push_str(x.get(a - q..b - q).unwrap_or("")),
                Cont::Tab => s.push('\t'),
                Cont::SaltoLinea => s.push('\n'),
                _ => {}
            }
        }
        q = fin;
    }
    s
}

/// El documento como texto: un párrafo por línea, las celdas separadas por tabuladores y las notas al final.
pub fn texto_plano(d: &Documento) -> String {
    fn bloques(v: &[Bloque], o: &mut String) {
        for b in v {
            match b {
                Bloque::Parrafo(p) => {
                    if let Some(m) = p.marca.as_ref().filter(|_| p.prop.num.is_some()) {
                        o.push_str(m.texto.trim());
                        o.push(' ');
                    }
                    o.push_str(&texto_de(p, 0, usize::MAX));
                    o.push('\n');
                }
                Bloque::Tabla(t) => {
                    for f in &t.filas {
                        let celdas: Vec<String> = f.celdas.iter().map(|c| {
                            let mut s = String::new();
                            bloques(&c.bloques, &mut s);
                            s.trim_end().replace('\n', " ")
                        }).collect();
                        o.push_str(&celdas.join("\t"));
                        o.push('\n');
                    }
                }
            }
        }
    }
    let mut o = String::new();
    for s in &d.secciones {
        bloques(&s.bloques, &mut o);
    }
    if !d.notas.is_empty() {
        o.push('\n');
        for n in &d.notas {
            let mut s = String::new();
            bloques(&n.bloques, &mut s);
            o.push_str(s.trim_end());
            o.push('\n');
        }
    }
    o
}

pub fn escapar(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '&' => o.push_str("&amp;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c if c.is_control() && !matches!(c, '\n' | '\t') => {}
            c => o.push(c),
        }
    }
    o
}
/// Enlaces que se pueden poner en una página: web, correo o un sitio del mismo documento.
fn enlace_seguro(d: &str) -> bool {
    let l = d.trim().to_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:") || l.starts_with('#')
}

/// Un párrafo entre dos posiciones, con negrita, cursiva, subrayado, tachado y enlaces.
pub fn parrafo_html(p: &Parrafo, desde: usize, hasta: usize) -> String {
    let mut o = String::new();
    let mut q = 0;
    let mut enlace: Option<&str> = None;
    for t in &p.trozos {
        let fin = q + t.cont.largo();
        let (a, b) = (desde.max(q), hasta.min(fin));
        q = fin;
        if a >= b || borrado(t) {
            continue;
        }
        let x = match &t.cont {
            Cont::Texto(x) => escapar(x.get(a - (fin - t.cont.largo())..b - (fin - t.cont.largo())).unwrap_or("")),
            Cont::Tab => "&#9;".into(),
            Cont::SaltoLinea => "<br>".into(),
            _ => continue,
        };
        let e = t.prop.enlace.as_deref().filter(|d| enlace_seguro(d));
        if e != enlace {
            if enlace.is_some() {
                o.push_str("</a>");
            }
            if let Some(d) = e {
                o.push_str(&format!("<a href=\"{}\">", escapar(d)));
            }
            enlace = e;
        }
        let mut abre = String::new();
        let mut cierra = String::new();
        for (si, et) in [(t.prop.negrita, "b"), (t.prop.cursiva, "i"), (t.prop.subrayado.is_some() && e.is_none(), "u"), (t.prop.tachado, "s")] {
            if si {
                abre.push_str(&format!("<{et}>"));
                cierra.insert_str(0, &format!("</{et}>"));
            }
        }
        o.push_str(&abre);
        o.push_str(&x);
        o.push_str(&cierra);
    }
    if enlace.is_some() {
        o.push_str("</a>");
    }
    o
}
fn alin(p: &Parrafo) -> &'static str {
    match p.prop.alin {
        Alin::Centro => " style=\"text-align:center\"",
        Alin::Derecha => " style=\"text-align:right\"",
        Alin::Justificado => " style=\"text-align:justify\"",
        Alin::Izquierda => "",
    }
}
/// Bloques en HTML: títulos, listas, párrafos y tablas.
pub fn bloques_html(v: &[Bloque], o: &mut String) {
    let mut lista: Option<bool> = None;
    for b in v {
        let numerada = match b {
            Bloque::Parrafo(p) if p.prop.num.is_some() => p.marca.as_ref().map(|m| m.texto.chars().any(char::is_alphanumeric)),
            _ => None,
        };
        if lista != numerada {
            if let Some(n) = lista {
                o.push_str(if n { "</ol>\n" } else { "</ul>\n" });
            }
            if let Some(n) = numerada {
                o.push_str(if n { "<ol>\n" } else { "<ul>\n" });
            }
            lista = numerada;
        }
        match b {
            Bloque::Parrafo(p) => {
                let x = parrafo_html(p, 0, usize::MAX);
                let et = match (numerada, p.prop.esquema) {
                    (Some(_), _) => "li".to_string(),
                    (_, Some(n)) if n < 6 => format!("h{}", n + 1),
                    _ => "p".to_string(),
                };
                o.push_str(&format!("<{et}{}>{}</{et}>\n", alin(p), if x.is_empty() { "<br>".into() } else { x }));
            }
            Bloque::Tabla(t) => {
                o.push_str("<table border=\"1\" cellspacing=\"0\" cellpadding=\"4\">\n");
                for f in &t.filas {
                    o.push_str("<tr>");
                    for c in &f.celdas {
                        let mut s = String::new();
                        bloques_html(&c.bloques, &mut s);
                        o.push_str(&format!("<td>{}</td>", s.trim_end()));
                    }
                    o.push_str("</tr>\n");
                }
                o.push_str("</table>\n");
            }
        }
    }
    if let Some(n) = lista {
        o.push_str(if n { "</ol>\n" } else { "</ul>\n" });
    }
}
/// Página HTML sencilla con el documento.
pub fn html(d: &Documento, titulo: &str) -> String {
    let mut o = format!("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>body{{max-width:46em;margin:2em auto;font-family:sans-serif;line-height:1.4}}table{{border-collapse:collapse}}</style>\n</head>\n<body>\n", escapar(titulo));
    for s in &d.secciones {
        bloques_html(&s.bloques, &mut o);
    }
    if !d.notas.is_empty() {
        o.push_str("<hr>\n");
        for n in &d.notas {
            bloques_html(&n.bloques, &mut o);
        }
    }
    o.push_str("</body>\n</html>\n");
    o
}
