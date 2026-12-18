//! One laid-out page as SVG, for RustyDraw's export. Text stays text (with the font name, not
//! the glyphs), images go inside as data URIs, and fills, gradients, strokes and clips are kept.
use dibujo::figura::{Figura, Pintura};
use dibujo::{Orden, Patron};
use maquetacion::Pagina;
use std::fmt::Write;

fn color(c: u32) -> String {
    format!("#{:06X}", c & 0xFFFFFF)
}
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c if c.is_control() => o.push(' '),
            c => o.push(c),
        }
    }
    o
}
/// Numbers with at most two decimals and no trailing zeros.
fn n(v: f32) -> String {
    let v = if v.is_finite() { (v * 100.).round() / 100. } else { 0. };
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}
fn guion(p: Patron, g: f32) -> String {
    match p {
        Patron::Continuo => String::new(),
        Patron::Puntos => format!(" stroke-dasharray=\"{} {}\"", n(g), n(g * 2.)),
        Patron::Rayas => format!(" stroke-dasharray=\"{} {}\"", n(g * 4.), n(g * 3.)),
    }
}
pub(super) fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                o.push(T[(v >> (18 - 6 * k)) as usize & 63] as char);
            } else {
                o.push('=');
            }
        }
    }
    o
}
fn mime(b: &[u8]) -> &'static str {
    match b {
        [0x89, b'P', ..] => "image/png",
        [0xFF, 0xD8, ..] => "image/jpeg",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'<', ..] => "image/svg+xml",
        _ => "application/octet-stream",
    }
}
fn ruta(f: &Figura) -> String {
    let mut d = String::new();
    for (c, cerrado) in &f.contornos {
        for (k, p) in c.iter().enumerate() {
            let _ = write!(d, "{}{} {} ", if k == 0 { "M" } else { "L" }, n(p.0), n(p.1));
        }
        if *cerrado {
            d.push_str("Z ");
        }
    }
    d.trim_end().to_string()
}

/// The page as an SVG document, sized in points.
pub(super) fn de_pagina(p: &Pagina) -> String {
    let mut s = String::new();
    let _ = write!(
        s,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}pt\" height=\"{h}pt\" viewBox=\"0 0 {w} {h}\">\n",
        w = n(p.ancho),
        h = n(p.alto)
    );
    let mut defs = 0usize;
    let mut abiertos = 0usize;
    let mut id = || {
        defs += 1;
        format!("d{defs}")
    };
    for o in &p.ordenes {
        match o {
            Orden::Rect { x, y, w, h, color: c } => {
                let _ = writeln!(s, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>", n(*x), n(*y), n(*w), n(*h), color(*c));
            }
            Orden::Velo { x, y, w, h, color: c, alfa } => {
                let _ = writeln!(s, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" fill-opacity=\"{}\"/>", n(*x), n(*y), n(*w), n(*h), color(*c), n(*alfa));
            }
            Orden::Linea { x0, y0, x1, y1, grosor, color: c, patron } => {
                let _ = writeln!(s, "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"{}/>", n(*x0), n(*y0), n(*x1), n(*y1), color(*c), n(*grosor), guion(*patron, *grosor));
            }
            Orden::Poligono { puntos, color: c } => {
                let v: Vec<String> = puntos.iter().map(|p| format!("{},{}", n(p.0), n(p.1))).collect();
                let _ = writeln!(s, "<polygon points=\"{}\" fill=\"{}\"/>", v.join(" "), color(*c));
            }
            Orden::Figura(f) => {
                let relleno = match &f.relleno {
                    None => "none".to_string(),
                    Some(Pintura::Liso(c, a)) => format!("{}\" fill-opacity=\"{}", color(*c), n(*a)),
                    Some(Pintura::Lineal { a, b, paradas }) => {
                        let i = id();
                        let _ = write!(s, "<defs><linearGradient id=\"{i}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">", n(a.0), n(a.1), n(b.0), n(b.1));
                        for (t, c, al) in paradas {
                            let _ = write!(s, "<stop offset=\"{}\" stop-color=\"{}\" stop-opacity=\"{}\"/>", n(*t), color(*c), n(*al));
                        }
                        s.push_str("</linearGradient></defs>\n");
                        format!("url(#{i})")
                    }
                    Some(Pintura::Radial { centro, radio, paradas }) => {
                        let i = id();
                        let _ = write!(s, "<defs><radialGradient id=\"{i}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\">", n(centro.0), n(centro.1), n(*radio));
                        for (t, c, al) in paradas {
                            let _ = write!(s, "<stop offset=\"{}\" stop-color=\"{}\" stop-opacity=\"{}\"/>", n(*t), color(*c), n(*al));
                        }
                        s.push_str("</radialGradient></defs>\n");
                        format!("url(#{i})")
                    }
                    Some(Pintura::Imagen { datos, m, alfa, .. }) => {
                        // The image clipped by the outline.
                        let i = id();
                        let _ = writeln!(s, "<defs><clipPath id=\"{i}\"><path d=\"{}\"/></clipPath></defs>", ruta(f));
                        let _ = writeln!(
                            s,
                            "<g clip-path=\"url(#{i})\"><image transform=\"matrix({} {} {} {} {} {})\" width=\"1\" height=\"1\" preserveAspectRatio=\"none\" opacity=\"{}\" xlink:href=\"data:{};base64,{}\"/></g>",
                            n(m[0]), n(m[1]), n(m[2]), n(m[3]), n(m[4]), n(m[5]), n(*alfa), mime(datos), base64(datos)
                        );
                        "none".to_string()
                    }
                };
                let trazo = match f.trazo {
                    Some(t) => format!(" stroke=\"{}\" stroke-opacity=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"{}", color(t.color), n(t.alfa), n(t.grosor), guion(t.patron, t.grosor)),
                    None => String::new(),
                };
                let _ = writeln!(s, "<path d=\"{}\" fill=\"{relleno}\" fill-rule=\"evenodd\"{trazo}/>", ruta(f));
            }
            Orden::Texto { x, y, tam, color: c, forma, giro } => {
                let fam = forma.caras.first().map_or("sans-serif", |c| c.familia.as_str());
                let rot = if *giro != 0. { format!(" transform=\"rotate({} {} {})\"", n(-giro), n(*x), n(*y)) } else { String::new() };
                let _ = writeln!(
                    s,
                    "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" fill=\"{}\" textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\" xml:space=\"preserve\"{rot}>{}</text>",
                    n(*x), n(*y), esc(fam), n(*tam), color(*c), n(forma.ancho * tam), esc(&forma.texto)
                );
            }
            Orden::Imagen { x, y, w, h, datos, recorte: r } => {
                // The crop is the part of the picture that is left out on each side.
                let (vw, vh) = ((1. - r[0] - r[2]).max(0.001), (1. - r[1] - r[3]).max(0.001));
                let (iw, ih) = (w / vw, h / vh);
                let i = id();
                let _ = writeln!(
                    s,
                    "<defs><clipPath id=\"{i}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath></defs><image clip-path=\"url(#{i})\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" xlink:href=\"data:{};base64,{}\"/>",
                    n(*x), n(*y), n(*w), n(*h), n(x - r[0] * iw), n(y - r[1] * ih), n(iw), n(ih), mime(datos), base64(datos)
                );
            }
            Orden::Recorte { x, y, w, h } => {
                let i = id();
                let _ = writeln!(s, "<defs><clipPath id=\"{i}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath></defs><g clip-path=\"url(#{i})\">", n(*x), n(*y), n(*w), n(*h));
                abiertos += 1;
            }
            Orden::FinRecorte => {
                if abiertos > 0 {
                    abiertos -= 1;
                    s.push_str("</g>\n");
                }
            }
        }
    }
    s.push_str(&"</g>\n".repeat(abiertos));
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn base64_como_el_de_siempre() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
    #[test]
    fn pagina_en_svg() {
        let f = Figura { contornos: vec![(vec![(0., 0.), (10., 0.), (10., 5.)], true)], relleno: Some(Pintura::Liso(0xFF0000, 1.)), trazo: None };
        let p = Pagina {
            ancho: 100.,
            alto: 50.,
            ordenes: vec![
                Orden::Recorte { x: 0., y: 0., w: 100., h: 50. },
                Orden::Rect { x: 1., y: 2., w: 3., h: 4., color: 0x00FF00 },
                Orden::Figura(Box::new(f)),
                Orden::Imagen { x: 0., y: 0., w: 10., h: 10., datos: Arc::new(vec![0x89, b'P']), recorte: [0.; 4] },
            ],
            ..Default::default()
        };
        let s = de_pagina(&p);
        assert!(s.contains("viewBox=\"0 0 100 50\""));
        assert!(s.contains("<path d=\"M0 0 L10 0 L10 5 Z\" fill=\"#FF0000\""));
        assert!(s.contains("data:image/png;base64,iVA="));
        assert_eq!(s.matches("<g ").count(), s.matches("</g>").count());
    }
}
