//! The pages as an ODG package: text boxes (`draw:frame` with `draw:text-box`), rectangles,
//! lines and paths with their styles, and pictures. Lengths are in points.
use crate::annots::Note;
use crate::content::{apply, bbox_of, Item, PathItem, Seg, Stroke};
use crate::embed::{self, Embed, Made};
use crate::file::File;
use crate::image;
use crate::text::{self, Block};
use crate::Options;
use std::collections::HashMap;
use std::fmt::Write;
use std::io::Write as _;

/// Whether a path covers the whole page.
fn covers(segs: &[Seg], w: f64, h: f64) -> bool {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for s in segs {
        if let Seg::M(x, y) | Seg::L(x, y) = *s {
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    b[0] <= 1. && b[1] <= 1. && b[2] >= w - 1. && b[3] >= h - 1.
}

/// Elements and attributes in some XML (text and values have no `<` nor `="` of their own).
fn nodes(x: &str) -> usize {
    let b = x.as_bytes();
    b.iter().enumerate().filter(|(i, c)| (**c == b'<' && b.get(i + 1) != Some(&b'/')) || (**c == b'=' && b.get(i + 1) == Some(&b'"'))).count()
}

/// Most elements and attributes of the drawing, with room for the rest of the file below the
/// four million the ODG reader takes.
const MAX_NODES: usize = 3_900_000;

/// Most bytes of pictures in one drawing.
const MAX_PICTURES: usize = 256 << 20;

/// The namespaces of the files written.
pub(crate) const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" xmlns:ro="urn:rustyoffice:odf" office:version="1.3""#;

pub struct Writer<'a> {
    opts: &'a Options<'a>,
    styles: HashMap<String, String>,
    auto: String,
    dashes: String,
    ndash: HashMap<String, String>,
    /// Gradients and pictures to fill with, by what they are.
    fills: HashMap<String, String>,
    pages: String,
    /// Sizes of the pages as they are written, and the place of each: its layout and master.
    sizes: Vec<[String; 2]>,
    size_index: HashMap<[String; 2], usize>,
    pictures: Vec<(String, Vec<u8>)>,
    /// Pictures already written, by stream and colour; the streams are kept so that their
    /// addresses stay theirs.
    seen: HashMap<(usize, u32, [i64; 6]), String>,
    kept: Vec<std::rc::Rc<crate::object::Stream>>,
    picture_bytes: usize,
    /// Some pictures were written with fewer pixels to fit.
    pub downscaled: bool,
    /// Elements and attributes written, as the ODG reader counts them.
    nodes: usize,
    /// Pages still to come, to share what is left for pictures.
    pub pages_left: usize,
    /// A page did not fit.
    pub full: bool,
    max_pictures: usize,
    families: HashMap<String, String>,
    npage: usize,
}

fn pt(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0. };
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}pt", if s == "-0" || s.is_empty() { "0" } else { s })
}
/// Name of the master page of a size.
fn master(k: usize) -> String {
    if k == 0 { "M".into() } else { format!("M{}", k + 1) }
}
fn hex(c: u32) -> String {
    format!("#{:06x}", c & 0xFF_FFFF)
}
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            // Not allowed in XML, or not text.
            c if (c as u32) < 0x20 && c != '\t' || ('\u{fffe}'..='\u{ffff}').contains(&c) => o.push(' '),
            c => o.push(c),
        }
    }
    o
}
/// Spaces kept as they are: runs of them become `text:s`.
fn spaces(s: &str) -> String {
    let e = esc(s);
    let mut o = String::with_capacity(e.len());
    let mut n = 0;
    for c in e.chars() {
        if c == ' ' {
            n += 1;
            continue;
        }
        flush(&mut o, &mut n);
        if c == '\t' {
            o.push_str("<text:tab/>");
            continue;
        }
        o.push(c);
    }
    flush(&mut o, &mut n);
    o
}
fn flush(o: &mut String, n: &mut usize) {
    if *n > 0 {
        o.push(' ');
        if *n > 1 {
            let _ = write!(o, "<text:s text:c=\"{}\"/>", *n - 1);
        }
    }
    *n = 0;
}

/// The declarations of the fonts that go in the drawing.
fn faces(fonts: &[Made]) -> String {
    let mut o = String::new();
    for (i, m) in fonts.iter().enumerate() {
        // All the styles of a family in one declaration, where its first one is.
        if fonts[..i].iter().any(|x| x.family == m.family) {
            continue;
        }
        let kind = if m.fixed { "modern\" style:font-pitch=\"fixed" } else if m.serif { "roman" } else { "swiss" };
        let _ = write!(o, "<style:font-face style:name=\"{0}\" svg:font-family=\"&apos;{0}&apos;\" style:font-family-generic=\"{kind}\"><svg:font-face-src>", esc(&m.family));
        for (k, x) in fonts.iter().enumerate().filter(|x| x.1.family == m.family) {
            let _ = write!(o, "<svg:font-face-uri loext:font-style=\"{}\" loext:font-weight=\"{}\" xlink:href=\"Fonts/{}.ttf\" xlink:type=\"simple\"><svg:font-face-format svg:string=\"truetype\"/></svg:font-face-uri>", if x.italic { "italic" } else { "normal" }, if x.bold { "bold" } else { "normal" }, k + 1);
        }
        o += "</svg:font-face-src></style:font-face>";
    }
    if o.is_empty() { o } else { format!("<office:font-face-decls>{o}</office:font-face-decls>") }
}

/// The size a text is written with.
fn rounded(size: f64) -> f64 {
    (size * 10.).round() / 10.
}

/// The size of the letters of a span as it is written, that they are seen with, and how high they
/// are, in parts of a hundred of the first: those over or under the line are drawn at 0.66.
fn size(s: &text::Span) -> (f64, f64, i32) {
    let full = rounded(s.size / 0.66);
    let part = (s.rise / full * 100.).round();
    if s.rise == 0. || part == 0. || !(-100. ..=100.).contains(&part) {
        return (rounded(s.size), rounded(s.size), 0);
    }
    (full, full * 0.66, part as i32)
}

/// Space between the letters of each line of a box `width` wide, in hundredths of a point. The
/// PDF moves words and letters by hand (justified lines, kerning): a line alone gets what makes
/// it as long as it was, and those of a paragraph only what makes it break where it did.
/// Only for the fonts of the file, whose widths are known.
fn spacing(b: &Block, width: f64) -> Vec<i32> {
    // Length as the drawing would show it, and letters.
    let plain = |l: &text::Line| {
        let own = l.spans.iter().all(|s| s.variant != crate::embed::NONE);
        own.then(|| (l.spans.iter().map(|s| s.ems * size(s).1).sum::<f64>(), l.spans.iter().map(|s| s.text.chars().count()).sum::<usize>()))
    };
    (0..b.lines.len())
        .map(|i| {
            let l = &b.lines[i];
            let width = if i > 0 { width - b.lines[0].hang.unwrap_or(0.) } else { width };
            let Some((plain, n)) = plain(l) else { return l.apart.map_or(0, |a| (a * 100.).round() as i32) };
            let differs = l.width - plain;
            let needed = l.apart.is_some() || match b.lines.get(i + 1) {
                _ if b.lines.len() == 1 => differs.abs() > (0.003 * l.width).max(0.3),
                Some(next) => plain > width - 0.3 || plain + 0.2 * l.size + next.first_word < width + 0.3,
                None => plain > width - 0.3,
            };
            // In a justified paragraph there is nothing to spare on the right.
            let differs = if b.justify && plain > width - 0.3 { differs - 0.3 } else { differs };
            if !needed || n < 2 || !differs.is_finite() {
                return 0;
            }
            ((differs / (n - 1) as f64).clamp(-0.15 * l.size, if l.apart.is_some() { l.size } else { 0.3 * l.size }) * 100.).round() as i32
        })
        .collect()
}

impl<'a> Writer<'a> {
    pub fn new(opts: &'a Options<'a>) -> Writer<'a> {
        #[cfg_attr(not(test), allow(unused_mut))]
        let mut w = Writer { opts, styles: HashMap::new(), auto: String::new(), dashes: String::new(), ndash: HashMap::new(), fills: HashMap::new(), pages: String::new(), sizes: vec![], size_index: HashMap::new(), pictures: vec![], seen: HashMap::new(), kept: vec![], picture_bytes: 0, downscaled: false, nodes: 0, pages_left: 1, full: false, max_pictures: MAX_PICTURES, families: HashMap::new(), npage: 0 };
        #[cfg(test)]
        if opts.picture_budget > 0 {
            w.max_pictures = opts.picture_budget;
        }
        w
    }

    /// The name of an automatic style with these properties (made once).
    fn style(&mut self, family: &str, props: String) -> String {
        let key = format!("{family}|{props}");
        if let Some(n) = self.styles.get(&key) {
            return n.clone();
        }
        let prefix = match family {
            "graphic" => "gr",
            "paragraph" => "P",
            _ => "T",
        };
        let n = format!("{prefix}{}", self.styles.len() + 1);
        self.nodes += 3 + nodes(&props);
        let _ = write!(self.auto, "<style:style style:name=\"{n}\" style:family=\"{family}\">{props}</style:style>");
        self.styles.insert(key, n.clone());
        n
    }

    fn family(&mut self, f: &crate::font::Style) -> String {
        let key = f.families.join("|") + if f.serif { "|s" } else { "" } + if f.fixed { "|m" } else { "" };
        if let Some(x) = self.families.get(&key) {
            return x.clone();
        }
        let generic: &[&str] = if f.fixed {
            &["Liberation Mono", "DejaVu Sans Mono", "Courier New"]
        } else if f.serif {
            &["Liberation Serif", "Times New Roman", "DejaVu Serif"]
        } else {
            &["Liberation Sans", "Arial", "DejaVu Sans"]
        };
        let chosen = match self.opts.installed {
            Some(ok) => f.families.iter().map(|s| s.as_str()).chain(generic.iter().copied()).find(|n| ok(n)).map(String::from),
            None => None,
        };
        let chosen = chosen.or_else(|| f.families.first().cloned()).unwrap_or_else(|| generic[0].to_string());
        self.families.insert(key, chosen.clone());
        chosen
    }

    fn dash(&mut self, s: &Stroke) -> Option<String> {
        if s.dash.is_empty() {
            return None;
        }
        let d = &s.dash;
        let (a, gap, b) = match d.len() {
            1 => (d[0], d[0], None),
            2 | 3 => (d[0], d[1], None),
            _ => (d[0], (d[1] + d[3]) / 2., Some(d[2])),
        };
        let mut props = format!("draw:style=\"rect\" draw:dots1=\"1\" draw:dots1-length=\"{}\" draw:distance=\"{}\"", pt(a.max(0.1)), pt(gap.max(0.1)));
        if let Some(b) = b {
            let _ = write!(props, " draw:dots2=\"1\" draw:dots2-length=\"{}\"", pt(b.max(0.1)));
        }
        if let Some(n) = self.ndash.get(&props) {
            return Some(n.clone());
        }
        let n = format!("Dash{}", self.ndash.len() + 1);
        let _ = write!(self.dashes, "<draw:stroke-dash draw:name=\"{n}\" {props}/>");
        self.ndash.insert(props, n.clone());
        Some(n)
    }

    /// The name of a definition of `office:styles` (made once).
    fn fill(&mut self, prefix: &str, def: String, write: impl FnOnce(&str, &str) -> String) -> String {
        if let Some(n) = self.fills.get(&def) {
            return n.clone();
        }
        let n = format!("{prefix}{}", self.fills.len() + 1);
        let x = write(&n, &def);
        self.nodes += nodes(&x);
        self.dashes += &x;
        self.fills.insert(def, n.clone());
        n
    }

    fn path_style(&mut self, p: &PathItem, b: [f64; 4]) -> String {
        let mut g = String::new();
        match p.fill {
            Some(f) if p.shade.is_some() => {
                let def = p.shade.as_ref().map(|s| s.gradient(b)).unwrap_or_default();
                let n = self.fill("G", def, |n, d| format!("<draw:gradient draw:name=\"{n}\" {d}</draw:gradient>"));
                let _ = write!(g, " draw:fill=\"gradient\" draw:fill-gradient-name=\"{n}\" draw:fill-color=\"{}\"", hex(f.rgb));
                if f.alpha < 1. {
                    let _ = write!(g, " draw:opacity=\"{:.0}%\"", f.alpha * 100.);
                }
            }
            Some(f) => {
                let _ = write!(g, " draw:fill=\"solid\" draw:fill-color=\"{}\"", hex(f.rgb));
                if f.alpha < 1. {
                    let _ = write!(g, " draw:opacity=\"{:.0}%\"", f.alpha * 100.);
                }
            }
            None => g.push_str(" draw:fill=\"none\""),
        }
        match &p.stroke {
            Some(s) => {
                let dash = self.dash(s);
                let _ = write!(g, " draw:stroke=\"{}\" svg:stroke-color=\"{}\" svg:stroke-width=\"{}\"", if dash.is_some() { "dash" } else { "solid" }, hex(s.paint.rgb), pt(s.width));
                if let Some(d) = dash {
                    let _ = write!(g, " draw:stroke-dash=\"{d}\"");
                }
                if s.paint.alpha < 1. {
                    let _ = write!(g, " svg:stroke-opacity=\"{:.0}%\"", s.paint.alpha * 100.);
                }
                let _ = write!(g, " svg:stroke-linecap=\"{}\"", ["butt", "round", "square"][s.cap as usize % 3]);
                let _ = write!(g, " draw:stroke-linejoin=\"{}\"", ["miter", "round", "bevel"][s.join as usize % 3]);
            }
            None => g.push_str(" draw:stroke=\"none\""),
        }
        self.style("graphic", format!("<style:graphic-properties{g}/>"))
    }

    fn path(&mut self, p: &PathItem, out: &mut String) {
        let Some(b) = bbox_of(&p.segs) else { return };
        let st = self.path_style(p, b);
        self.outline(p, &st, b, out);
    }

    /// The shape of a path, with a style.
    fn outline(&mut self, p: &PathItem, st: &str, b: [f64; 4], out: &mut String) {
        // An axis-aligned rectangle, and a single straight line, are shapes of their own.
        let lines: Vec<(f64, f64)> = p.segs.iter().filter_map(|s| if let Seg::M(x, y) | Seg::L(x, y) = *s { Some((x, y)) } else { None }).collect();
        let only_lines = p.segs.iter().all(|s| !matches!(s, Seg::C(..))) && p.segs.iter().filter(|s| matches!(s, Seg::M(..))).count() == 1;
        if only_lines && lines.len() == 2 && p.fill.is_none() {
            let _ = write!(out, "<draw:line draw:style-name=\"{st}\" svg:x1=\"{}\" svg:y1=\"{}\" svg:x2=\"{}\" svg:y2=\"{}\"/>", pt(lines[0].0), pt(lines[0].1), pt(lines[1].0), pt(lines[1].1));
            return;
        }
        // Corners without the points in the middle of a side.
        let mut corners: Vec<(f64, f64)> = vec![];
        for q in &lines {
            if corners.last().is_some_and(|c: &(f64, f64)| (c.0 - q.0).abs() < 0.01 && (c.1 - q.1).abs() < 0.01) {
                continue;
            }
            corners.push(*q);
            while corners.len() >= 3 {
                let n = corners.len();
                let (a, m, c) = (corners[n - 3], corners[n - 2], corners[n - 1]);
                let straight = ((a.0 - m.0).abs() < 0.01 && (m.0 - c.0).abs() < 0.01) || ((a.1 - m.1).abs() < 0.01 && (m.1 - c.1).abs() < 0.01);
                if !straight {
                    break;
                }
                corners.remove(n - 2);
            }
        }
        if corners.len() > 4 && (corners[0].0 - corners[corners.len() - 1].0).abs() < 0.01 && (corners[0].1 - corners[corners.len() - 1].1).abs() < 0.01 {
            corners.pop();
        }
        // The first point may be in the middle of a side too.
        if corners.len() == 5 {
            let (a, m, c) = (corners[4], corners[0], corners[1]);
            if ((a.0 - m.0).abs() < 0.01 && (m.0 - c.0).abs() < 0.01) || ((a.1 - m.1).abs() < 0.01 && (m.1 - c.1).abs() < 0.01) {
                corners.remove(0);
            }
        }
        let closed = p.fill.is_some() || p.segs.last() == Some(&Seg::Z);
        let rect = only_lines && closed && corners.len() == 4 && (0..4).all(|i| {
            let (a, c) = (corners[i], corners[(i + 1) % 4]);
            (a.0 - c.0).abs() < 0.01 || (a.1 - c.1).abs() < 0.01
        }) && b[2] - b[0] > 0.01 && b[3] - b[1] > 0.01;
        if rect {
            let _ = write!(out, "<draw:rect draw:style-name=\"{st}\" svg:x=\"{}\" svg:y=\"{}\" svg:width=\"{}\" svg:height=\"{}\"/>", pt(b[0]), pt(b[1]), pt(b[2] - b[0]), pt(b[3] - b[1]));
            return;
        }
        let (w, h) = ((b[2] - b[0]).max(0.01), (b[3] - b[1]).max(0.01));
        let u = |v: f64, o: f64| ((v - o) * 100.).round() as i64;
        let mut d = String::with_capacity(p.segs.len() * 12);
        for s in p.segs.iter() {
            let _ = match *s {
                Seg::M(x, y) => write!(d, "M{} {}", u(x, b[0]), u(y, b[1])),
                Seg::L(x, y) => write!(d, "L{} {}", u(x, b[0]), u(y, b[1])),
                Seg::C(a, bb, c, dd, x, y) => write!(d, "C{} {} {} {} {} {}", u(a, b[0]), u(bb, b[1]), u(c, b[0]), u(dd, b[1]), u(x, b[0]), u(y, b[1])),
                Seg::Z => write!(d, "Z"),
            };
        }
        let _ = write!(out, "<draw:path draw:style-name=\"{st}\" svg:x=\"{}\" svg:y=\"{}\" svg:width=\"{}\" svg:height=\"{}\" svg:viewBox=\"0 0 {} {}\" svg:d=\"{d}\"/>", pt(b[0]), pt(b[1]), pt(w), pt(h), (w * 100.).round().max(1.), (h * 100.).round().max(1.));
    }

    fn block(&mut self, embed: &Embed, b: &Block, out: &mut String) {
        let first = &b.lines[0];
        let multi = b.lines.len() > 1;
        let x = b.lines.iter().map(|l| l.x).fold(f64::MAX, f64::min);
        let right = b.lines.iter().map(|l| l.x + l.width).fold(f64::MIN, f64::max);
        // Some room, for the lines to break where they did. A justified one would show it: with the
        // letters of the file it takes hardly any.
        let own = || b.lines.iter().flat_map(|l| &l.spans).all(|s| s.variant != crate::embed::NONE);
        let width = if b.justify && own() { right - x + 0.2 } else if multi { (right - x) * 1.01 + 1. } else { first.width.max(1.) };
        let top_gap = first.ascent;
        let height = if multi { b.step * b.lines.len() as f64 } else { first.size * 1.17 };
        let frame = if multi {
            "<style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\" fo:padding=\"0pt\" draw:auto-grow-height=\"true\" draw:auto-grow-width=\"false\" draw:textarea-vertical-align=\"top\" fo:min-height=\"0pt\"/>"
        } else {
            "<style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\" fo:padding=\"0pt\" draw:auto-grow-height=\"true\" draw:auto-grow-width=\"true\" fo:wrap-option=\"no-wrap\" draw:textarea-vertical-align=\"top\" fo:min-height=\"0pt\"/>"
        };
        let gs = self.style("graphic", frame.into());
        let mut para = String::from("<style:paragraph-properties");
        if multi {
            let _ = write!(para, " fo:line-height=\"{}\"", pt(b.step));
        }
        para.push_str(if b.justify { " fo:text-align=\"justify\"" } else { " fo:text-align=\"start\"" });
        match first.hang {
            Some(h) => {
                let _ = write!(para, " fo:margin-left=\"{}\" fo:text-indent=\"{}\"><style:tab-stops><style:tab-stop style:position=\"{}\"/></style:tab-stops></style:paragraph-properties>", pt(h), pt(-h), pt(0.));
            }
            None => para.push_str("/>"),
        }
        let ps = self.style("paragraph", para);
        let mut body = String::new();
        let mut spans: Vec<(String, String)> = vec![];
        let spaced = spacing(b, width);
        for (k, l) in b.lines.iter().enumerate() {
            for (j, s) in l.spans.iter().enumerate() {
                let st = &s.font.style;
                let (fam, bold, italic) = embed.family(s.variant).map(|v| (v.0.to_string(), v.1, v.2)).unwrap_or_else(|| (self.family(st), st.bold, st.italic));
                let props = format!(
                    "<style:text-properties fo:font-family=\"{}\" fo:font-size=\"{}\" fo:font-weight=\"{}\" fo:font-style=\"{}\" fo:color=\"{}\"{}{}/>",
                    esc(&fam),
                    pt(size(s).0),
                    if bold || s.strong { "bold" } else { "normal" },
                    if italic { "italic" } else { "normal" },
                    hex(s.paint.rgb),
                    if spaced[k] == 0 { String::new() } else { format!(" fo:letter-spacing=\"{}\"", pt(spaced[k] as f64 / 100.)) },
                    match size(s).2 {
                        0 => String::new(),
                        up => format!(" style:text-position=\"{up}% 66%\""),
                    }
                );
                let ts = self.style("text", props);
                let mut t = s.text.clone();
                // The only tab is the one after the bullet of an item.
                if (k, j) != (0, 0) || l.hang.is_none() {
                    t = t.replace('\t', " ");
                }
                // Lines of one paragraph are joined by a space, or by nothing after a hyphen.
                if k > 0 && j == 0 {
                    let prev = b.lines[k - 1].spans.last().map(|s| s.text.ends_with('-')).unwrap_or(false);
                    if !prev {
                        t.insert(0, ' ');
                    }
                }
                match spans.last_mut() {
                    Some((n, text)) if *n == ts => text.push_str(&t),
                    _ => spans.push((ts, t)),
                }
            }
        }
        for (ts, t) in spans {
            let _ = write!(body, "<text:span text:style-name=\"{ts}\">{}</text:span>", spaces(&t));
        }
        // Layout puts half a line gap above a single line; in a paragraph with its exact height,
        // the baseline is what goes below it over the end of the line.
        let largest = first.spans.iter().map(|s| s.size).fold(0., f64::max);
        let top_gap = if multi { b.step - embed::DESCENT as f64 * largest } else { top_gap + 0.033 * first.size };
        let (bx, by) = if first.angle.abs() < 0.001 { (x, first.y - top_gap) } else { (first.x, first.y) };
        if !first.angle.is_finite() {
            return;
        }
        let place = if first.angle.abs() < 0.001 {
            format!("svg:x=\"{}\" svg:y=\"{}\"", pt(bx), pt(by))
        } else {
            let (s, c) = first.angle.sin_cos();
            let (cx, cy) = (first.x + top_gap * s, first.y - top_gap * c);
            format!("draw:transform=\"rotate({:.6}) translate({} {})\"", -first.angle, pt(cx), pt(cy))
        };
        let _ = write!(out, "<draw:frame draw:style-name=\"{gs}\" {place} svg:width=\"{}\" svg:height=\"{}\"><draw:text-box><text:p text:style-name=\"{ps}\">{body}</text:p></draw:text-box></draw:frame>", pt(width), pt(height));
    }

    fn image(&mut self, f: &File, im: &crate::content::ImageItem, warnings: &mut Vec<&'static str>, out: &mut String) {
        let m = im.m;
        if !m.iter().all(|v| v.is_finite()) {
            return;
        }
        let (a, b, c, d) = (m[0], m[1], m[2], m[3]);
        let angle = b.atan2(a);
        let (w, h) = (a.hypot(b), c.hypot(d));
        if w < 0.01 || h < 0.01 {
            return;
        }
        // Row 0 of the image is at v = 1. Unflipped, "down" in the picture is (-sin, cos).
        let (s, co) = angle.sin_cos();
        let flip_v = -(c * -s + d * co) < 0.;
        let flip_h = false;
        let axis = angle.abs() < 0.001;
        let (top_left, mut fw, mut fh) = if flip_v { (apply(&m, 0., 0.), w, h) } else { (apply(&m, 0., 1.), w, h) };
        let mut crop = [0., 0., 1., 1.];
        let mut origin = top_left;
        if let (Some(cl), true) = (im.clip, axis) {
            // Cut to the clip's box, as fractions of the frame.
            let (x0, y0) = top_left;
            crop = [((cl[0] - x0) / fw).clamp(0., 1.), ((cl[1] - y0) / fh).clamp(0., 1.), ((cl[2] - x0) / fw).clamp(0., 1.), ((cl[3] - y0) / fh).clamp(0., 1.)];
            if crop[2] <= crop[0] || crop[3] <= crop[1] {
                return;
            }
            origin = (x0 + crop[0] * fw, y0 + crop[1] * fh);
            fw *= crop[2] - crop[0];
            fh *= crop[3] - crop[1];
        }
        let key = (std::rc::Rc::as_ptr(&im.stream) as usize, im.paint.rgb, crop.map(|v| (v * 1e4) as i64).into_iter().chain([flip_v as i64, im.shape.is_some() as i64]).collect::<Vec<_>>().try_into().unwrap_or([0; 6]));
        // A picture that shows through a path has to be cut to it; in a frame, a JPEG is cut as
        // it is drawn.
        let cut = crop != [0., 0., 1., 1.];
        let name = match self.seen.get(&key) {
            Some(n) => n.clone(),
            None => {
                // Each page may take its share of what is left for pictures (what pages without
                // them leave goes to those after); a larger picture is written with fewer pixels.
                let left = self.max_pictures.saturating_sub(self.picture_bytes);
                let share = left / self.pages_left.max(1);
                let decoded = match image::picture(f, &im.stream, im.paint, im.resources.as_deref(), (flip_h, flip_v), crop, im.shape.is_some() && cut) {
                    Ok(d) => d,
                    Err(e) => {
                        if !warnings.contains(&e) {
                            warnings.push(e);
                        }
                        return;
                    }
                };
                // Read once, written smaller until it fits.
                let mut most = image::MAX_PIXELS;
                let mut tries = 0;
                let p = loop {
                    let p = decoded.encode(most);
                    tries += 1;
                    // Each smaller one is written again: counted as decoding it again.
                    if p.data.len() <= share || !p.png || tries == 4 || p.pixels <= 4096 || !f.spend_samples(p.pixels.saturating_mul(4)) {
                        break p;
                    }
                    most = ((p.pixels as f64 * share as f64 / p.data.len() as f64 * 0.8) as usize).max(4096);
                    self.downscaled = true;
                };
                drop(decoded);
                if self.picture_bytes + p.data.len() > self.max_pictures {
                    f.exhausted.set(true);
                    return;
                }
                self.picture_bytes += p.data.len();
                let n = format!("Pictures/{}.{}", self.pictures.len() + 1, if p.png { "png" } else { "jpg" });
                self.pictures.push((n.clone(), p.data));
                self.seen.insert(key, n.clone());
                self.kept.push(im.stream.clone());
                n
            }
        };
        let mut clip = String::new();
        if cut && name.ends_with(".jpg") {
            let size = name.trim_start_matches("Pictures/").split('.').next().and_then(|i| i.parse::<usize>().ok()).and_then(|i| self.pictures.get(i - 1)).and_then(|p| image::jpeg_size(&p.1));
            match size.filter(|_| im.shape.is_none()) {
                Some((nw, nh)) => {
                    let _ = write!(clip, " fo:clip=\"rect({}, {}, {}, {})\"", pt(crop[1] * nh), pt((1. - crop[2]) * nw), pt((1. - crop[3]) * nh), pt(crop[0] * nw));
                }
                // The whole picture where it would be.
                None => (origin, fw, fh) = (top_left, w, h),
            }
        }
        if let Some(segs) = im.shape.as_ref().filter(|_| !cut || !name.ends_with(".jpg")) {
            // A shape filled with the picture.
            let n = self.fill("I", name, |n, d| format!("<draw:fill-image draw:name=\"{n}\" xlink:href=\"{d}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>"));
            let gs = self.style("graphic", format!("<style:graphic-properties draw:fill=\"bitmap\" draw:fill-image-name=\"{n}\" style:repeat=\"stretch\" draw:stroke=\"none\"/>"));
            let p = PathItem { segs: segs.clone(), fill: Some(im.paint), shade: None, stroke: None };
            self.outline(&p, &gs, [origin.0, origin.1, origin.0 + fw, origin.1 + fh], out);
            return;
        }
        let gs = self.style("graphic", format!("<style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\"{clip}/>"));
        let place = if axis { format!("svg:x=\"{}\" svg:y=\"{}\"", pt(origin.0), pt(origin.1)) } else { format!("draw:transform=\"rotate({:.6}) translate({} {})\"", -angle, pt(origin.0), pt(origin.1)) };
        let _ = write!(out, "<draw:frame draw:style-name=\"{gs}\" {place} svg:width=\"{}\" svg:height=\"{}\"><draw:image xlink:href=\"{name}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame>", pt(fw), pt(fh));
    }

    /// Adds a page, with its notes as comments. Gives what could not be converted.
    pub fn page(&mut self, f: &File, embed: &Embed, size: (f64, f64), items: Vec<Item>, notes: &[Note]) -> Vec<&'static str> {
        self.npage += 1;
        let mut warnings = vec![];
        let mut out = String::new();
        // Text is gathered in reading order; shapes and pictures keep their place in the stack,
        // with the text of each stretch of runs where its first run was.
        let mut runs = vec![];
        let flush_text = |w: &mut Writer, runs: &mut Vec<crate::content::Run>, out: &mut String| {
            if runs.is_empty() {
                return;
            }
            for b in text::blocks(text::lines(std::mem::take(runs))) {
                w.block(embed, &b, out);
            }
        };
        let mut pending: Option<PathItem> = None;
        let mut drawn = false;
        let (pw, ph) = size;
        let mut items = items.into_iter().peekable();
        // What is left for the text of the drawing.
        let room = crate::MAX_XML.saturating_sub(self.xml_len());
        while let Some(it) = items.next() {
            if out.len() > room {
                // The rest of the page, and the pages after it, are left out.
                self.full = true;
                f.exhausted.set(true);
                (runs, pending) = (vec![], None);
                break;
            }
            if !matches!(it, Item::Path(_)) {
                if let Some(p) = pending.take() {
                    self.path(&p, &mut out);
                }
            }
            match it {
                Item::Text(r) => runs.push(r),
                Item::Path(mut p) => {
                    flush_text(self, &mut runs, &mut out);
                    // The white page that some writers paint first is not a shape.
                    if !drawn && p.stroke.is_none() && p.shade.is_none() && p.fill.is_some_and(|f| f.rgb == 0xFFFFFF && f.alpha == 1.) && covers(&p.segs, pw, ph) {
                        continue;
                    }
                    drawn = true;
                    // A fill and then a stroke of the same path: one shape with both.
                    if let Some(prev) = pending.take() {
                        if prev.stroke.is_none() && p.fill.is_none() && prev.segs == p.segs {
                            (p.fill, p.shade) = (prev.fill, prev.shade.clone());
                        } else {
                            self.path(&prev, &mut out);
                        }
                    }
                    if p.stroke.is_none() && matches!(items.peek(), Some(Item::Path(_))) {
                        pending = Some(p);
                    } else {
                        self.path(&p, &mut out);
                    }
                }
                Item::Image(im) => {
                    drawn = true;
                    flush_text(self, &mut runs, &mut out);
                    self.image(f, &im, &mut warnings, &mut out);
                }
                Item::Break => flush_text(self, &mut runs, &mut out),
            }
        }
        if let Some(p) = pending.take() {
            self.path(&p, &mut out);
        }
        flush_text(self, &mut runs, &mut out);
        for n in notes {
            if out.len() > room {
                f.exhausted.set(true);
                break;
            }
            let _ = write!(out, "<office:annotation svg:x=\"{}\" svg:y=\"{}\"><dc:creator>{}</dc:creator>", pt(n.at.0), pt(n.at.1), esc(&n.author));
            if !n.date.is_empty() {
                let _ = write!(out, "<dc:date>{}</dc:date>", n.date);
            }
            for l in n.text.split('\n') {
                let _ = write!(out, "<text:p>{}</text:p>", esc(l));
            }
            out += "</office:annotation>";
        }
        let n = 3 + nodes(&out);
        if self.nodes + n > MAX_NODES {
            // The ODG reader would not take it: this page and those after are left out.
            self.full = true;
            f.exhausted.set(true);
            return vec![];
        }
        self.nodes += n;
        let sheet = self.sheet(size);
        let _ = write!(self.pages, "<draw:page draw:name=\"{}\" draw:master-page-name=\"{}\">{out}</draw:page>", self.npage, master(sheet));
        warnings.into_iter().map(|_| "algunas imágenes del PDF no se han podido leer").collect()
    }

    /// Place of the layout of pages of this size.
    fn sheet(&mut self, size: (f64, f64)) -> usize {
        let key = [size.0, size.1].map(|v| pt(v.min(crate::MAX_SIDE)));
        *self.size_index.entry(key).or_insert_with_key(|k| {
            self.sizes.push(k.clone());
            self.sizes.len() - 1
        })
    }
    /// Elements and attributes written so far.
    pub fn nodes(&self) -> usize {
        self.nodes
    }
    /// Bytes of drawing XML so far.
    pub fn xml_len(&self) -> usize {
        self.pages.len() + self.auto.len()
    }

    pub fn finish(mut self, fonts: Vec<Made>) -> Vec<u8> {
        if self.sizes.is_empty() {
            self.sheet((612., 792.));
        }
        // One master for all, repeated for each other size.
        let (mut layouts, mut masters) = (String::new(), String::new());
        for (k, [w, h]) in self.sizes.iter().enumerate() {
            let _ = write!(layouts, r#"<style:page-layout style:name="PM{0}"><style:page-layout-properties fo:margin-top="0pt" fo:margin-bottom="0pt" fo:margin-left="0pt" fo:margin-right="0pt" fo:page-width="{w}" fo:page-height="{h}"/></style:page-layout>"#, k + 1);
            let _ = write!(masters, r#"<style:master-page style:name="{}" style:page-layout-name="PM{}"{}/>"#, master(k), k + 1, if k > 0 { r#" ro:repeats="M""# } else { "" });
        }
        let styles = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {NS}><office:styles>{}</office:styles><office:automatic-styles>{layouts}</office:automatic-styles><office:master-styles>{masters}</office:master-styles></office:document-styles>"#,
            self.dashes
        );
        // Put together in place: the pages may be large.
        let mut content = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS}>{}<office:automatic-styles>"#, faces(&fonts));
        let tail = "</office:drawing></office:body></office:document-content>";
        content.reserve(self.auto.len() + self.pages.len() + tail.len() + 64);
        content.push_str(&self.auto);
        content.push_str("</office:automatic-styles><office:body><office:drawing>");
        let pages = self.pages;
        content.push_str(&pages);
        drop(pages);
        content.push_str(tail);
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        // Read again at once: compressing would only cost time.
        let mut parts: Vec<(&str, &[u8])> = vec![("mimetype", b"application/vnd.oasis.opendocument.graphics"), ("content.xml", content.as_bytes()), ("styles.xml", styles.as_bytes())];
        for (n, b) in &self.pictures {
            parts.push((n, b));
        }
        let files: Vec<String> = (1..=fonts.len()).map(|i| format!("Fonts/{i}.ttf")).collect();
        parts.extend(files.iter().zip(&fonts).map(|(n, m)| (n.as_str(), &m.data[..])));
        for (n, b) in parts {
            // Writing to memory does not fail.
            let _ = z.start_file(n, stored).and_then(|_| z.write_all(b).map_err(Into::into));
        }
        z.finish().map(|c| c.into_inner()).unwrap_or_default()
    }
}
