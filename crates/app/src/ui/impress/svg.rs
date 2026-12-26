//! One laid-out page as SVG, for RustyDraw's export. Text stays text (with the font name, not
//! the glyphs), images go inside as data URIs, and fills, gradients, strokes and clips are kept.
use pdf::curves::Piece;
use render::figure::{Figure, Paint};
use render::look::{adjusted, Budget};
use render::{Command, Dash};
use layout::Page;
use std::fmt::Write;

fn color(c: u32) -> String {
    format!("#{:06X}", c & 0xFFFFFF)
}
fn xml_escape(s: &str) -> String {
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
fn dash_attr(p: Dash, g: f32) -> String {
    match p {
        Dash::Solid => String::new(),
        Dash::Points => format!(" stroke-dasharray=\"{} {}\"", n(g), n(g * 2.)),
        Dash::Dashed => format!(" stroke-dasharray=\"{} {}\"", n(g * 4.), n(g * 3.)),
        Dash::Own(a, b) => format!(" stroke-dasharray=\"{} {}\"", n(g * a as f32 / 100.), n(g * b as f32 / 100.)),
        Dash::Pattern(v) => format!(" stroke-dasharray=\"{}\"", v.iter().map(|k| n(g * *k as f32)).collect::<Vec<_>>().join(" ")),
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
fn path(f: &Figure) -> String {
    let mut d = String::new();
    for (c, closed) in &f.contours {
        let Some(p) = c.first() else { continue };
        let _ = write!(d, "M{} {} ", n(p.0), n(p.1));
        pdf::curves::trace(c, |p| {
            let _ = match p {
                Piece::Line(p) => write!(d, "L{} {} ", n(p.0), n(p.1)),
                Piece::Curve(a, b, p) => write!(d, "C{} {} {} {} {} {} ", n(a.0), n(a.1), n(b.0), n(b.1), n(p.0), n(p.1)),
            };
        });
        if *closed {
            d.push_str("Z ");
        }
    }
    d.trim_end().to_string()
}

/// The page as an SVG document, sized in points.
pub(super) fn from_page(p: &Page) -> String {
    let mut s = String::new();
    let _ = write!(
        s,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}pt\" height=\"{h}pt\" viewBox=\"0 0 {w} {h}\">\n",
        w = n(p.width),
        h = n(p.height)
    );
    let mut defs = 0usize;
    let mut open = 0usize;
    let mut looks = Budget::default();
    let mut id = || {
        defs += 1;
        format!("d{defs}")
    };
    let expanded = render::metafile::expand(&p.commands, &mut None);
    for o in expanded.as_ref().unwrap_or(&p.commands) {
        match o {
            Command::Rect { x, y, w, h, color: c } => {
                let _ = writeln!(s, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>", n(*x), n(*y), n(*w), n(*h), color(*c));
            }
            Command::Overlay { x, y, w, h, color: c, alpha } => {
                let _ = writeln!(s, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" fill-opacity=\"{}\"/>", n(*x), n(*y), n(*w), n(*h), color(*c), n(*alpha));
            }
            Command::Line { x0, y0, x1, y1, thickness, color: c, dash } => {
                let _ = writeln!(s, "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"{}/>", n(*x0), n(*y0), n(*x1), n(*y1), color(*c), n(*thickness), dash_attr(*dash, *thickness));
            }
            Command::Polygon { points, color: c } => {
                let v: Vec<String> = points.iter().map(|p| format!("{},{}", n(p.0), n(p.1))).collect();
                let _ = writeln!(s, "<polygon points=\"{}\" fill=\"{}\"/>", v.join(" "), color(*c));
            }
            Command::Figure(f) => {
                let fill = match &f.fill {
                    None => "none".to_string(),
                    Some(Paint::Solid(c, a)) => format!("{}\" fill-opacity=\"{}", color(*c), n(*a)),
                    Some(Paint::Linear { a, b, stops }) => {
                        let i = id();
                        let _ = write!(s, "<defs><linearGradient id=\"{i}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">", n(a.0), n(a.1), n(b.0), n(b.1));
                        for (t, c, al) in stops {
                            let _ = write!(s, "<stop offset=\"{}\" stop-color=\"{}\" stop-opacity=\"{}\"/>", n(*t), color(*c), n(*al));
                        }
                        s.push_str("</linearGradient></defs>\n");
                        format!("url(#{i})")
                    }
                    Some(Paint::Radial { center, radio, stops }) => {
                        let i = id();
                        let _ = write!(s, "<defs><radialGradient id=\"{i}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\">", n(center.0), n(center.1), n(*radio));
                        for (t, c, al) in stops {
                            let _ = write!(s, "<stop offset=\"{}\" stop-color=\"{}\" stop-opacity=\"{}\"/>", n(*t), color(*c), n(*al));
                        }
                        s.push_str("</radialGradient></defs>\n");
                        format!("url(#{i})")
                    }
                    Some(Paint::Oval { m, stops }) => {
                        let i = id();
                        let _ = write!(s, "<defs><radialGradient id=\"{i}\" gradientUnits=\"userSpaceOnUse\" cx=\"0\" cy=\"0\" r=\"1\" gradientTransform=\"matrix({})\">", m.map(n).join(" "));
                        for (t, c, al) in stops {
                            let _ = write!(s, "<stop offset=\"{}\" stop-color=\"{}\" stop-opacity=\"{}\"/>", n(*t), color(*c), n(*al));
                        }
                        s.push_str("</radialGradient></defs>\n");
                        format!("url(#{i})")
                    }
                    Some(Paint::Rectangular { m, focus, stops }) => {
                        // SVG has none: a straight one towards each side, cut by the outline.
                        let i = id();
                        let _ = writeln!(s, "<defs><clipPath id=\"{i}\"><path clip-rule=\"evenodd\" d=\"{}\"/></clipPath></defs><g clip-path=\"url(#{i})\">", path(f));
                        let opaque = stops.iter().all(|q| q.2 >= 1.);
                        let quad = |v: [(f32, f32); 4]| v.map(|p| format!("{},{}", n(p.0), n(p.1))).join(" ");
                        if let Some((_, c, al)) = stops.first() {
                            let at = |u: f32, v: f32| (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]);
                            let [l, t, r, b] = *focus;
                            let _ = writeln!(s, "<polygon points=\"{}\" fill=\"{}\" fill-opacity=\"{}\"/>", quad([at(l, t), at(r, t), at(r, b), at(l, b)]), color(*c), n(*al));
                        }
                        for (v, a, b) in Paint::sides(m, focus, 0., 1., opaque) {
                            let i = id();
                            let _ = write!(s, "<defs><linearGradient id=\"{i}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">", n(a.0), n(a.1), n(b.0), n(b.1));
                            for (t, c, al) in stops {
                                let _ = write!(s, "<stop offset=\"{}\" stop-color=\"{}\" stop-opacity=\"{}\"/>", n(*t), color(*c), n(*al));
                            }
                            let _ = writeln!(s, "</linearGradient></defs><polygon points=\"{}\" fill=\"url(#{i})\"/>", quad(v));
                        }
                        s.push_str("</g>\n");
                        "none".to_string()
                    }
                    Some(Paint::Tiled(t)) => {
                        // Two by two, if every other one is turned over.
                        let data = &adjusted(&t.data, looks.allows(&t.data, t.look));
                        let (r, m) = (t.clip, t.m);
                        let (vw, vh) = ((1. - r[0] - r[2]).max(0.001), (1. - r[1] - r[3]).max(0.001));
                        let [across, down] = t.flips.map(|f| if f.is_some() { 2 } else { 1 });
                        let (i, one) = (id(), id());
                        let _ = write!(s, "<defs><symbol id=\"{one}\" viewBox=\"{} {} {vw} {vh}\" preserveAspectRatio=\"none\"><image width=\"1\" height=\"1\" preserveAspectRatio=\"none\" xlink:href=\"data:{};base64,{}\"/></symbol>", r[0], r[1], mime(data), base64(data));
                        let _ = write!(s, "<pattern id=\"{i}\" patternUnits=\"userSpaceOnUse\" width=\"{across}\" height=\"{down}\" patternTransform=\"matrix({} {} {} {} {} {})\">", n(m[0]), n(m[1]), n(m[2]), n(m[3]), n(m[4]), n(m[5]));
                        for (x, y) in (0..down).flat_map(|y| (0..across).map(move |x| (x, y))) {
                            let side = |way: usize, k: u32| if t.turned(way, k) { (-1, k + 1) } else { (1, k) };
                            let ((a, x), (b, y)) = (side(0, x), side(1, y));
                            let _ = write!(s, "<use xlink:href=\"#{one}\" width=\"1\" height=\"1\" transform=\"matrix({a} 0 0 {b} {x} {y})\" opacity=\"{}\"/>", n(t.alpha));
                        }
                        s.push_str("</pattern></defs>\n");
                        format!("url(#{i})")
                    }
                    Some(Paint::Image { data, clip: r, m, alpha, look }) => {
                        let data = &adjusted(data, looks.allows(data, *look));
                        // The image clipped by the outline; what is cropped lies out of it.
                        let (vw, vh) = ((1. - r[0] - r[2]).max(0.001), (1. - r[1] - r[3]).max(0.001));
                        let (u, v) = ([m[0] / vw, m[1] / vw], [m[2] / vh, m[3] / vh]);
                        let m = [u[0], u[1], v[0], v[1], m[4] - r[0] * u[0] - r[1] * v[0], m[5] - r[0] * u[1] - r[1] * v[1]];
                        let i = id();
                        let _ = writeln!(s, "<defs><clipPath id=\"{i}\"><path d=\"{}\"/></clipPath></defs>", path(f));
                        let _ = writeln!(
                            s,
                            "<g clip-path=\"url(#{i})\"><image transform=\"matrix({} {} {} {} {} {})\" width=\"1\" height=\"1\" preserveAspectRatio=\"none\" opacity=\"{}\" xlink:href=\"data:{};base64,{}\"/></g>",
                            n(m[0]), n(m[1]), n(m[2]), n(m[3]), n(m[4]), n(m[5]), n(*alpha), mime(data), base64(data)
                        );
                        "none".to_string()
                    }
                };
                let stroke = match f.stroke {
                    Some(t) => format!(" stroke=\"{}\" stroke-opacity=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"{}\"{} stroke-linecap=\"{}\"{}", color(t.color), n(t.alpha), n(t.thickness), ["miter", "round", "bevel"][t.join.index()], if let render::LineJoin::Miter(l) = t.join { format!(" stroke-miterlimit=\"{}\"", n(l as f32 / 100.)) } else { String::new() }, ["butt", "round", "square"][t.cap as usize], if t.cap == render::LineCap::Flat || t.dash == Dash::Solid { dash_attr(t.dash, t.thickness) } else { format!(" stroke-dasharray=\"{}\"", t.dashes(t.thickness).into_iter().map(n).collect::<Vec<_>>().join(" ")) }),
                    None => String::new(),
                };
                let _ = writeln!(s, "<path d=\"{}\" fill=\"{fill}\" fill-rule=\"evenodd\"{stroke}/>", path(f));
            }
            Command::Text { x, y, size, color: c, shape, rotation } => {
                let family = shape.faces.first().map_or("sans-serif", |c| c.family.as_str());
                let (bold, italic) = shape.faces.first().map_or((false, false), |c| c.bold_italic());
                let look = [(bold, " font-weight=\"bold\""), (italic, " font-style=\"italic\"")].into_iter().filter(|l| l.0).map(|l| l.1).collect::<String>();
                let rot = if *rotation != 0. { format!(" transform=\"rotate({} {} {})\"", n(-rotation), n(*x), n(*y)) } else { String::new() };
                let _ = writeln!(
                    s,
                    "<text x=\"{}\" y=\"{}\" font-family=\"{}\"{look} font-size=\"{}\" fill=\"{}\" textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\" xml:space=\"preserve\"{rot}>{}</text>",
                    n(*x), n(*y), xml_escape(family), n(*size), color(*c), n(shape.width * size), xml_escape(&shape.text)
                );
            }
            Command::Image { x, y, w, h, data, clip: r } => {
                // The crop is the part of the picture that is left out on each side.
                let (vw, vh) = ((1. - r[0] - r[2]).max(0.001), (1. - r[1] - r[3]).max(0.001));
                let (iw, ih) = (w / vw, h / vh);
                let i = id();
                let _ = writeln!(
                    s,
                    "<defs><clipPath id=\"{i}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath></defs><image clip-path=\"url(#{i})\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" xlink:href=\"data:{};base64,{}\"/>",
                    n(*x), n(*y), n(*w), n(*h), n(x - r[0] * iw), n(y - r[1] * ih), n(iw), n(ih), mime(data), base64(data)
                );
            }
            Command::Clip { x, y, w, h } => {
                let i = id();
                let _ = writeln!(s, "<defs><clipPath id=\"{i}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath></defs><g clip-path=\"url(#{i})\">", n(*x), n(*y), n(*w), n(*h));
                open += 1;
            }
            Command::ScreenOnly(_) => {}
            Command::EndClip => {
                if open > 0 {
                    open -= 1;
                    s.push_str("</g>\n");
                }
            }
        }
    }
    s.push_str(&"</g>\n".repeat(open));
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn base64_as_usual() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
    /// Cropped, with its own look: the file goes changed and whole, and what is cropped lies out.
    #[test]
    fn a_picture_with_its_look() {
        use ooxml::picture::{Look, Tone};
        let d = Arc::new(render::image_write::png(&[200, 100, 50].repeat(16), 4, 4, image::ExtendedColorType::Rgb8).unwrap());
        let grey = Look { tone: Tone::Grey, ..Look::default() }.into();
        let c = render::look::command([10., 20., 30., 40.], d.clone(), [0.5, 0., 0., 0.2], grey);
        let s = from_page(&Page { width: 100., height: 100., commands: vec![c], ..Default::default() });
        assert!(s.contains("matrix(60 0 0 50 -20 20)"), "{s}");
        assert!(s.contains(&base64(&adjusted(&d, grey))) && !s.contains(&base64(&d)));
    }
    #[test]
    fn bold_and_italic_letters() {
        let mut f = render::Fonts::default();
        let mut svg = |bold, italic| {
            let face = f.find("Carlito", bold, italic);
            let shape = f.shape_text(&face, "Hola");
            from_page(&Page { width: 100., height: 100., commands: vec![Command::Text { x: 1., y: 9., size: 12., color: 0, shape, rotation: 0. }], ..Default::default() })
        };
        for (b, i) in [(false, false), (true, false), (false, true), (true, true)] {
            let s = svg(b, i);
            assert_eq!((s.contains("font-weight=\"bold\""), s.contains("font-style=\"italic\"")), (b, i), "{s}");
        }
    }
    #[test]
    fn page_as_svg() {
        let f = Figure { contours: vec![(vec![(0., 0.), (10., 0.), (10., 5.)], true)], fill: Some(Paint::Solid(0xFF0000, 1.)), stroke: None };
        let p = Page {
            width: 100.,
            height: 50.,
            commands: vec![
                Command::Clip { x: 0., y: 0., w: 100., h: 50. },
                Command::Rect { x: 1., y: 2., w: 3., h: 4., color: 0x00FF00 },
                Command::Figure(Box::new(f)),
                Command::Image { x: 0., y: 0., w: 10., h: 10., data: Arc::new(vec![0x89, b'P']), clip: [0.; 4] },
            ],
            ..Default::default()
        };
        let s = from_page(&p);
        assert!(s.contains("viewBox=\"0 0 100 50\""));
        assert!(s.contains("<path d=\"M0 0 L10 0 L10 5 Z\" fill=\"#FF0000\""));
        assert!(s.contains("data:image/png;base64,iVA="));
        assert_eq!(s.matches("<g ").count(), s.matches("</g>").count());
    }    /// A repeated picture is in the file once, however many copies there are.
    #[test]
    fn a_repeated_picture_is_a_pattern() {
        let t = render::tiles::Tiled { data: Arc::new(vec![0x89, b'P']), clip: [0.; 4], m: [10., 0., 0., 5., 3., 4.], count: [20, 30], flips: [Some(false), None], alpha: 0.5, look: Default::default() };
        let f = Figure { contours: vec![(vec![(3., 4.), (90., 4.), (90., 45.)], true)], fill: Some(Paint::Tiled(Box::new(t))), stroke: None };
        let s = from_page(&Page { width: 100., height: 50., commands: vec![Command::Figure(Box::new(f))], ..Default::default() });
        assert_eq!((s.matches("iVA=").count(), s.matches("<use ").count(), s.matches("<pattern ").count()), (1, 2, 1), "{s}");
        assert!(s.contains("patternTransform=\"matrix(10 0 0 5 3 4)\"") && s.contains("matrix(-1 0 0 1 2 0)"), "{s}");
    }
}
