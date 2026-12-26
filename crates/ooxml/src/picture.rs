//! How a picture is shown besides its pixels: brightness, contrast, its colours and transparency,
//! as DrawingML says it in `a:blip`.
use crate::tree::{Child, Elem, Tree};
use crate::xml::Node;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tone {
    #[default]
    Color,
    Grey,
    BlackWhite,
    /// From the first colour, where it is dark, to the second one: `a:duotone`.
    Two([u8; 3], [u8; 3]),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// From -1 to 1; 0 leaves it as it is.
    pub bright: f32,
    pub contrast: f32,
    pub tone: Tone,
    /// 1 is opaque.
    pub alpha: f32,
    /// The colour of its pixels (red, green and blue) that is not seen: `a:clrChange`, the
    /// transparent colour of Office.
    pub clear: Option<[u8; 3]>,
}
impl Default for Look {
    fn default() -> Look {
        Look { bright: 0., contrast: 0., tone: Tone::Color, alpha: 1., clear: None }
    }
}
impl Look {
    pub fn is_plain(&self) -> bool {
        *self == Look::default()
    }
    /// Within what it may say, to the thousandth.
    pub fn tidy(self) -> Look {
        let f = |v: f32, least: f32, or: f32| if v.is_finite() { (v.clamp(least, 1.) * 1000.).round() / 1000. } else { or };
        Look { bright: f(self.bright, -1., 0.), contrast: f(self.contrast, -1., 0.), alpha: f(self.alpha, 0., 1.), ..self }
    }
    /// Word's washout, for watermarks.
    pub fn washed(&self) -> bool {
        self.bright >= 0.6 && self.contrast <= -0.6
    }
    /// Attributes for the `style:graphic-properties` of ODF, which knows of no transparent colour:
    /// the picture has to be written with it already gone.
    pub fn odf(&self) -> String {
        let l = self.tidy();
        let mut o = String::new();
        let mut put = |k: &str, v: f32| o += &format!(" draw:{k}=\"{}%\"", (v * 1000.).round() / 10.);
        // There the brightness is not subject to the contrast, as it is in Office.
        let bright = l.bright * (1. + slope(l.contrast)) / 2.;
        if bright != 0. {
            put("luminance", bright.clamp(-1., 1.));
        }
        if l.contrast != 0. {
            put("contrast", l.contrast);
        }
        if l.alpha < 1. {
            put("image-opacity", l.alpha);
        }
        match l.tone {
            Tone::Color => {}
            Tone::Grey => o += " draw:color-mode=\"greyscale\"",
            Tone::BlackWhite => o += " draw:color-mode=\"mono\"",
            // There is not such a thing there.
            Tone::Two(..) => {}
        }
        o
    }
    /// From those attributes, looked for by `prop`.
    pub fn from_odf<'a>(prop: impl Fn(&str) -> Option<&'a str>) -> Look {
        let part = |k: &str| prop(k).and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v / 100.);
        let mode = prop("draw:color-mode");
        let (light, dark) = if mode == Some("watermark") { (0.5, -0.7) } else { (0., 0.) };
        let contrast = (part("draw:contrast").unwrap_or(0.) + dark).clamp(-1., 1.);
        let bright = (part("draw:luminance").unwrap_or(0.) + light) * 2. / (1. + slope(contrast));
        let tone = match mode {
            Some("greyscale") => Tone::Grey,
            Some("mono") => Tone::BlackWhite,
            _ => Tone::Color,
        };
        Look { bright, contrast, tone, alpha: part("draw:image-opacity").unwrap_or(1.), clear: None }.tidy()
    }
    /// Of an `a:blip`.
    pub fn of(blip: &Node) -> Look {
        let l = Look::said(|e, k| e.split('/').try_fold(blip, |n, e| n.child(e)).map(|e| e.attr(k).unwrap_or("").to_string()));
        l.with_two(blip.child("duotone").map(|d| d.children.iter().take(3).map(plain).collect()))
    }
    /// The same when the colours of its two tones may be those of a theme.
    pub fn themed(blip: &Node, theme: &crate::theme::Theme) -> Look {
        let of = |c: &Node| {
            let mut n = Node::default();
            n.children.push(c.clone());
            theme.color_alpha(&n, None).map(|c| c.0)
        };
        Look::of(blip).with_two(blip.child("duotone").map(|d| d.children.iter().take(3).map(of).collect()))
    }
    fn with_two(self, colours: Option<Vec<Option<u32>>>) -> Look {
        let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8];
        match colours.as_deref() {
            Some(&[Some(a), Some(b)]) => Look { tone: Tone::Two(rgb(a), rgb(b)), ..self },
            _ => self,
        }
    }
    /// The same, of one that is being edited.
    pub fn of_elem(blip: &Elem) -> Look {
        let l = Look::said(|e, k| e.split('/').try_fold(blip, |n, e| n.child(e)).map(|e| e.attr(k).unwrap_or_default().to_string()));
        l.with_two(blip.child("duotone").map(|d| d.to_node().children.iter().take(3).map(plain).collect()))
    }
    /// `get` gives an attribute of an element inside the `a:blip`, by its path, empty if only the
    /// element is there.
    pub fn said(get: impl Fn(&str, &str) -> Option<String>) -> Look {
        let part = |e: &str, k: &str| percent(&get(e, k)?);
        let (bright, contrast, alpha) = (part("lum", "bright"), part("lum", "contrast"), part("alphaModFix", "amt"));
        let tone = if get("biLevel", "").is_some() { Tone::BlackWhite } else if get("grayscl", "").is_some() { Tone::Grey } else { Tone::Color };
        // Office only offers to make a colour transparent; one that becomes another is not told.
        let gone = part("clrChange/clrTo/srgbClr/alpha", "val").is_some_and(|a| a <= 0.);
        let clear = get("clrChange/clrFrom/srgbClr", "val").filter(|_| gone).and_then(|c| crate::theme::hex(&c)).map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        Look { bright: bright.unwrap_or(0.), contrast: contrast.unwrap_or(0.), tone, alpha: alpha.unwrap_or(1.), clear }.tidy()
    }
    /// Leaves an `a:blip` as this says. Only what differs is touched.
    pub fn put(&self, x: &mut Tree, blip: &mut Elem) {
        let (new, old) = (self.tidy(), Look::of_elem(blip));
        let pre = if blip.prefix().is_empty() { String::new() } else { format!("{}:", blip.prefix()) };
        let mut add = |blip: &mut Elem, n: &str, v: &[(&str, f32)]| {
            let mut e = x.new(&format!("{pre}{n}"));
            for (k, v) in v {
                e.set_attr(k, &((v * 100_000.).round() as i64).to_string());
            }
            blip.children.insert(0, Child::E(e));
        };
        if (new.bright, new.contrast) != (old.bright, old.contrast) {
            blip.remove("lum");
            let v: Vec<(&str, f32)> = [("bright", new.bright), ("contrast", new.contrast)].into_iter().filter(|x| x.1 != 0.).collect();
            if !v.is_empty() {
                add(blip, "lum", &v);
            }
        }
        if new.tone != old.tone {
            blip.remove("grayscl");
            blip.remove("biLevel");
            blip.remove("duotone");
            match new.tone {
                Tone::Color => {}
                Tone::Grey => add(blip, "grayscl", &[]),
                Tone::BlackWhite => add(blip, "biLevel", &[("thresh", 0.5)]),
                Tone::Two(..) => {}
            }
        }
        if new.alpha != old.alpha {
            blip.remove("alphaModFix");
            if new.alpha < 1. {
                add(blip, "alphaModFix", &[("amt", new.alpha)]);
            }
        }
        if let (Tone::Two(a, b), true) = (new.tone, new.tone != old.tone) {
            let e = x.from_text(&two_xml(a, b, &pre));
            blip.children.insert(0, Child::E(e));
        }
        if new.clear != old.clear {
            blip.remove("clrChange");
            if let Some(c) = new.clear {
                let e = x.from_text(&clear_xml(c, &pre));
                blip.children.insert(0, Child::E(e));
            }
        }
    }
    /// What goes inside an `a:blip`.
    pub fn xml(&self) -> String {
        let l = self.tidy();
        let n = |v: f32| (v * 100_000.).round() as i64;
        let mut o = l.clear.map_or(String::new(), |c| clear_xml(c, "a:"));
        if l.alpha < 1. {
            o += &format!("<a:alphaModFix amt=\"{}\"/>", n(l.alpha));
        }
        match l.tone {
            Tone::Color => {}
            Tone::Grey => o += "<a:grayscl/>",
            Tone::BlackWhite => o += "<a:biLevel thresh=\"50000\"/>",
            Tone::Two(a, b) => o += &two_xml(a, b, "a:"),
        }
        if l.bright != 0. || l.contrast != 0. {
            o += &format!("<a:lum bright=\"{}\" contrast=\"{}\"/>", n(l.bright), n(l.contrast));
        }
        o
    }
}
fn clear_xml([r, g, b]: [u8; 3], p: &str) -> String {
    let c = format!("{p}srgbClr val=\"{r:02X}{g:02X}{b:02X}\"");
    format!("<{p}clrChange><{p}clrFrom><{c}/></{p}clrFrom><{p}clrTo><{c}><{p}alpha val=\"0\"/></{p}srgbClr></{p}clrTo></{p}clrChange>")
}
/// A colour that is said by itself.
fn plain(c: &Node) -> Option<u32> {
    crate::theme::hex(c.attr("val").filter(|_| c.is("srgbClr") && c.children.is_empty())?)
}
fn two_xml(a: [u8; 3], b: [u8; 3], p: &str) -> String {
    let c = |[r, g, b]: [u8; 3]| format!("<{p}srgbClr val=\"{r:02X}{g:02X}{b:02X}\"/>");
    format!("<{p}duotone>{}{}</{p}duotone>", c(a), c(b))
}
/// How much that contrast stretches the levels.
pub fn slope(contrast: f32) -> f32 {
    let c = contrast * 127.;
    if c >= 0. { 128. / (128. - c) } else { (128. + c) / 128. }
}
/// `50000` or `50%`.
fn percent(s: &str) -> Option<f32> {
    let s = s.trim();
    match s.strip_suffix('%') {
        Some(s) => s.parse::<f32>().ok().map(|v| v / 100.),
        None => s.parse::<f32>().ok().map(|v| v / 100_000.),
    }
}

/// The parts hidden on each side (left, top, right, bottom), of a `blipFill`.
pub fn crop_of(fill: &Node) -> [f32; 4] {
    let r = fill.child("srcRect");
    some_seen(["l", "t", "r", "b"].map(|k| r.and_then(|r| percent(r.attr(k)?)).filter(|v| v.is_finite()).map_or(0., |v| v.clamp(0., 0.95))))
}
/// The same, with something left to see between two sides that together hide it all.
pub fn some_seen([l, t, r, b]: [f32; 4]) -> [f32; 4] {
    [l, t, r.min((0.99 - l).max(0.)), b.min((0.99 - t).max(0.))]
}
/// Leaves the crop of a `blipFill`.
pub fn put_crop(x: &mut Tree, fill: &mut Elem, c: [f32; 4]) {
    let pre = fill.child("blip").map_or("a".to_string(), |b| b.prefix().to_string());
    fill.remove("srcRect");
    if c.iter().any(|v| *v > 0.) {
        let mut e = x.new(&if pre.is_empty() { "srcRect".into() } else { format!("{pre}:srcRect") });
        for (k, v) in ["l", "t", "r", "b"].iter().zip(c) {
            if v > 0. {
                e.set_attr(k, &((v * 100_000.).round() as i64).to_string());
            }
        }
        crate::tree::insert(fill, e, &["blip", "srcRect", "tile", "stretch"]);
    }
}

/// Pixels and dots per inch of PNG, JPEG, GIF or BMP.
pub fn dimensions(b: &[u8]) -> Option<(u32, u32, f64, f64)> {
    let be32 = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let be16 = |i: usize| Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32);
    let le16 = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32);
    let le32 = |i: usize| Some(i32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    if b.starts_with(b"\x89PNG") {
        let (w, h) = (be32(16)?, be32(20)?);
        let (mut dx, mut dy) = (96., 96.);
        let mut i = 8;
        while i + 8 < b.len() {
            let len = be32(i)? as usize;
            if &b[i + 4..i + 8] == b"pHYs" && b.get(i + 16) == Some(&1) {
                let (x, y) = (be32(i + 8)? as f64 * 0.0254, be32(i + 12)? as f64 * 0.0254);
                if x > 1. && y > 1. {
                    (dx, dy) = (x, y);
                }
            }
            if &b[i + 4..i + 8] == b"IDAT" {
                break;
            }
            i += 12 + len;
        }
        return Some((w, h, dx, dy));
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let (mut dx, mut dy) = (96., 96.);
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            let len = be16(i + 2)? as usize;
            if m == 0xE0 && b.get(i + 4..i + 9) == Some(b"JFIF\0") {
                let (u, x, y) = (*b.get(i + 11)?, be16(i + 12)? as f64, be16(i + 14)? as f64);
                if x > 1. && y > 1. && (u == 1 || u == 2) {
                    let f = if u == 2 { 2.54 } else { 1. };
                    (dx, dy) = (x * f, y * f);
                }
            }
            if matches!(m, 0xC0..=0xCF) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                return Some((be16(i + 7)?, be16(i + 5)?, dx, dy));
            }
            i += 2 + len;
        }
        return None;
    }
    if b.starts_with(b"GIF8") {
        return Some((le16(6)?, le16(8)?, 96., 96.));
    }
    if b.starts_with(b"BM") {
        let (w, h) = (le32(18)?.unsigned_abs(), le32(22)?.unsigned_abs());
        let (x, y) = (le32(38)? as f64 * 0.0254, le32(42)? as f64 * 0.0254);
        let (dx, dy) = if x > 1. && y > 1. { (x, y) } else { (96., 96.) };
        return Some((w, h, dx, dy));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odf_and_back() {
        for l in [Look::default(), Look { bright: 0.2, ..Look::default() }, Look { bright: -0.3, contrast: -0.4, tone: Tone::Grey, alpha: 0.5, clear: None }, Look { contrast: 0.6, tone: Tone::BlackWhite, ..Look::default() }] {
            let x = format!("<a{}/>", l.odf().replace("draw:", "draw_"));
            let n = Node::read(x.as_bytes()).unwrap();
            let r = Look::from_odf(|k| n.attr(&k.replace("draw:", "draw_")));
            assert!((r.bright - l.bright).abs() < 0.003 && (r.contrast, r.tone, r.alpha) == (l.contrast, l.tone, l.alpha), "{l:?} {r:?} {x}");
        }
        // LibreOffice's watermark mode.
        assert!(Look::from_odf(|k| (k == "draw:color-mode").then_some("watermark")).washed());
    }
    #[test]
    fn a_transparent_colour() {
        let of = |from: &str, to: &str| Look::of(&Node::read(format!("<a:blip><a:clrChange><a:clrFrom>{from}</a:clrFrom><a:clrTo>{to}</a:clrTo></a:clrChange></a:blip>").as_bytes()).unwrap()).clear;
        let white = "<a:srgbClr val=\"FFFFFF\"/>";
        let gone = |a: &str| format!("<a:srgbClr val=\"FFFFFF\"><a:alpha val=\"{a}\"/></a:srgbClr>");
        assert_eq!((of(white, &gone("0")), of(white, &gone("0%"))), (Some([255; 3]), Some([255; 3])));
        assert_eq!((of(white, white), of(white, &gone("50000")), of("<a:srgbClr val=\"x\"/>", &gone("0"))), (None, None, None));
    }
    #[test]
    fn what_is_put_is_read() {
        let s = "<p:blipFill xmlns:p=\"p\" xmlns:a=\"a\"><a:blip r:embed=\"r1\"><a:lum bright=\"20000\" contrast=\"-40%\"/><a:hslClr/><a:extLst/></a:blip><a:srcRect l=\"10000\" b=\"-5000\"/><a:stretch/></p:blipFill>";
        let mut t = Tree::read(s.as_bytes()).unwrap();
        let n = t.root.to_node();
        let l = Look::of(n.child("blip").unwrap());
        assert_eq!(l, Look { bright: 0.2, contrast: -0.4, ..Look::default() });
        assert_eq!(crop_of(&n), [0.1, 0., 0., 0.]);
        let mut root = std::mem::replace(&mut t.root, Elem::new(0, ""));
        // The same: nothing is written again.
        l.put(&mut t, root.child_mut("blip").unwrap());
        assert_eq!(root.to_node().child("blip").unwrap().child("lum").unwrap().attr("contrast"), Some("-40%"));
        for new in [Look { bright: -0.5, contrast: 0., tone: Tone::Grey, alpha: 0.3, clear: Some([1, 0xAB, 0xFF]) }, Look { tone: Tone::BlackWhite, ..Look::default() }, Look::default()] {
            new.put(&mut t, root.child_mut("blip").unwrap());
            let n = root.to_node();
            let b = n.child("blip").unwrap();
            assert_eq!(Look::of(b), new);
            assert!(b.child("hslClr").is_some() && b.children.last().unwrap().is("extLst"));
            let again = Node::read(format!("<a:blip xmlns:a=\"a\">{}</a:blip>", new.xml()).as_bytes()).unwrap();
            assert_eq!(Look::of(&again), new);
        }
        put_crop(&mut t, &mut root, [0., 0.25, 0.5, 0.]);
        assert_eq!(crop_of(&root.to_node()), [0., 0.25, 0.5, 0.]);
        assert_eq!(root.elems().map(|e| e.local().to_string()).collect::<Vec<_>>(), ["blip", "srcRect", "stretch"]);
        put_crop(&mut t, &mut root, [0.; 4]);
        assert!(root.child("srcRect").is_none());
        assert_eq!(Look { bright: f32::NAN, contrast: 9., alpha: -3., ..Look::default() }.tidy(), Look { contrast: 1., alpha: 0., ..Look::default() });
    }
    #[test]
    fn two_tones_are_kept_and_taken_away() {
        let two = Tone::Two([0, 0, 0x60], [0xFF, 0xE0, 0xC0]);
        let read = |x: &str| Node::read(x.as_bytes()).unwrap();
        let l = Look { tone: two, alpha: 0.5, ..Look::default() };
        let x = format!("<a:blip xmlns:a=\"a\">{}</a:blip>", l.xml());
        assert_eq!(Look::of(&read(&x)), l);
        // Those of a theme are only known with it.
        let x = "<a:blip xmlns:a=\"a\"><a:duotone><a:schemeClr val=\"accent1\"/><a:prstClr val=\"white\"/></a:duotone></a:blip>";
        assert_eq!(Look::of(&read(x)).tone, Tone::Color);
        assert!(matches!(Look::themed(&read(x), &Default::default()).tone, Tone::Two(_, [255, 255, 255])));
    }
}
