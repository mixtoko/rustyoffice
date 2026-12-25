//! Built-in designs: colours, letters and a few shapes for the master, always in colours of the
//! theme so that they follow a change of colours. One table makes the package of a new
//! presentation and the thumbnails of the gallery.
use ooxml::Package;

/// Colour of the slide: `COLOR_SLOTS` has their names in the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Back,
    Text,
    Back2,
    Text2,
    Accent1,
    Accent2,
    Accent3,
}
impl Slot {
    fn name(self) -> &'static str {
        ["bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3"][self as usize]
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Figure {
    Rect,
    Ellipse,
    /// Right angle at the bottom left corner.
    Triangle,
}
impl Figure {
    fn preset(self) -> &'static str {
        ["rect", "ellipse", "rtTriangle"][self as usize]
    }
}
/// A shape behind the text: place in thousandths of the slide, colour and opacity in hundredths.
#[derive(Clone, Copy, Debug)]
pub struct Piece(pub Figure, pub [i32; 4], pub Slot, pub u8);

/// The look of a slide: background, shapes, and colour of the title and of what goes with it.
#[derive(Clone, Copy, Debug)]
pub struct Sheet {
    pub back: Slot,
    pub pieces: &'static [Piece],
    pub title: Slot,
    pub text: Slot,
    /// Boxes of the title and the text, in thousandths.
    pub title_box: [i32; 4],
    pub text_box: [i32; 4],
    pub centered: bool,
    /// Those of the date, the footer and the number, where the usual ones would be over a shape.
    pub foot: Option<[[i32; 4]; 3]>,
}
pub struct Design {
    pub name: &'static str,
    /// dk1, lt1, dk2, lt2, accent1 to 6, hlink, folHlink.
    pub colors: [u32; 12],
    pub heading: &'static str,
    pub body: &'static str,
    /// Light text on dark.
    pub dark: bool,
    pub bold: bool,
    pub cover: Sheet,
    pub slide: Sheet,
}
impl Design {
    pub fn color(&self, s: Slot) -> u32 {
        let [dk1, lt1, dk2, lt2, a1, a2, a3, ..] = self.colors;
        let v = if self.dark { [dk1, lt1, dk2, lt2] } else { [lt1, dk1, lt2, dk2] };
        match s {
            Slot::Accent1 => a1,
            Slot::Accent2 => a2,
            Slot::Accent3 => a3,
            s => v[s as usize],
        }
    }
}

use Figure::*;
use Slot::*;
const TITLE: [i32; 4] = [69, 53, 862, 193];
const TEXT: [i32; 4] = [69, 266, 862, 634];
const COVER: [i32; 4] = [125, 164, 750, 348];
const UNDER: [i32; 4] = [125, 525, 750, 241];
const PLAIN: Sheet = Sheet { back: Back, pieces: &[], title: Text, text: Text, title_box: TITLE, text_box: TEXT, centered: false, foot: None };

pub const DESIGNS: [Design; 8] = [
    Design {
        name: "Presentación clara",
        colors: [0x000000, 0xFFFFFF, 0x1F3864, 0xE7E6E6, 0x1F6FD4, 0xED7D31, 0x8A8F98, 0xFFC000, 0x5B9BD5, 0x70AD47, 0x0563C1, 0x954F72],
        heading: "",
        body: "",
        dark: false,
        bold: true,
        cover: Sheet { title_box: COVER, text_box: UNDER, centered: true, pieces: &[Piece(Rect, [0, 978, 1000, 22], Accent1, 100)], ..PLAIN },
        slide: Sheet { pieces: &[Piece(Rect, [0, 978, 1000, 22], Accent1, 100)], ..PLAIN },
    },
    Design {
        name: "Presentación oscura",
        colors: [0x1E2430, 0xFFFFFF, 0x2C3546, 0xD5DAE3, 0x4FA3E0, 0xF2A65A, 0x9AA5B8, 0xFFD166, 0x7BC8A4, 0xE07A8B, 0x8EC5F0, 0xC3A6E0],
        heading: "",
        body: "",
        dark: true,
        bold: true,
        cover: Sheet { title_box: COVER, text_box: UNDER, centered: true, pieces: &[Piece(Rect, [0, 978, 1000, 22], Accent1, 100)], ..PLAIN },
        slide: Sheet { pieces: &[Piece(Rect, [0, 978, 1000, 22], Accent1, 100)], ..PLAIN },
    },
    Design {
        name: "Banda",
        colors: [0x20262E, 0xFFFFFF, 0x17406D, 0xE8EFF6, 0x17608F, 0xF08A24, 0x5B9AA0, 0xF2C14E, 0x7A8FA6, 0x4F9D69, 0x0563C1, 0x954F72],
        heading: "Calibri",
        body: "Calibri",
        dark: false,
        bold: true,
        cover: Sheet { back: Accent1, title: Back, text: Back, title_box: [69, 230, 862, 300], text_box: [69, 580, 862, 200], pieces: &[Piece(Rect, [77, 548, 160, 10], Accent2, 100)], ..PLAIN },
        slide: Sheet { title: Back, title_box: [69, 20, 862, 150], text_box: [69, 230, 862, 670], pieces: &[Piece(Rect, [0, 0, 1000, 190], Accent1, 100), Piece(Rect, [0, 190, 1000, 10], Accent2, 100)], ..PLAIN },
    },
    Design {
        name: "Lateral",
        colors: [0x262626, 0xFFFFFF, 0x2F4B3C, 0xEEF3EC, 0x3F7D58, 0xE0A030, 0x7C9A6D, 0xC65D3B, 0x5A8CA8, 0x9A7AA0, 0x2F6FB3, 0x7A5C8E],
        heading: "Georgia",
        body: "Calibri",
        dark: false,
        bold: false,
        cover: Sheet { title: Text2, title_box: [390, 180, 555, 350], text_box: [390, 560, 555, 200], foot: Some([[390, 907, 170, 53], [565, 907, 250, 53], [820, 907, 125, 53]]), pieces: &[Piece(Rect, [0, 0, 340, 1000], Accent1, 100), Piece(Rect, [340, 0, 12, 1000], Accent2, 100)], ..PLAIN },
        slide: Sheet { title: Text2, title_box: [90, 53, 850, 180], text_box: [90, 250, 850, 650], pieces: &[Piece(Rect, [0, 0, 36, 1000], Accent1, 100), Piece(Rect, [36, 0, 6, 1000], Accent2, 100)], ..PLAIN },
    },
    Design {
        name: "Línea",
        colors: [0x2B2B2B, 0xFFFFFF, 0x4A4A4A, 0xF4F1EC, 0xB23A48, 0x3D5A6C, 0xC9A66B, 0x6B8F71, 0x8D6A9F, 0xD17A22, 0x1F5F8B, 0x7D4F73],
        heading: "Cambria",
        body: "Calibri",
        dark: false,
        bold: false,
        cover: Sheet { back: Back2, title_box: [100, 200, 800, 300], text_box: [100, 555, 800, 200], centered: true, pieces: &[Piece(Rect, [430, 524, 140, 7], Accent1, 100)], ..PLAIN },
        slide: Sheet { title_box: [69, 60, 862, 150], text_box: [69, 260, 862, 640], pieces: &[Piece(Rect, [77, 222, 846, 4], Accent1, 100)], ..PLAIN },
    },
    Design {
        name: "Esquina",
        colors: [0x1F2937, 0xFFFFFF, 0x4C3A8C, 0xF1EFFA, 0x6A4FC2, 0xF0567A, 0x35A7C4, 0xF6B73C, 0x4DB58C, 0x8A8FA8, 0x3B6FD1, 0x8A4FA0],
        heading: "Arial",
        body: "Arial",
        dark: false,
        bold: true,
        cover: Sheet { title: Text2, title_box: [80, 130, 780, 330], text_box: [80, 480, 640, 190], foot: Some([[80, 40, 225, 53], [331, 40, 338, 53], [706, 40, 214, 53]]), pieces: &[Piece(Triangle, [0, 560, 1000, 440], Accent1, 100), Piece(Triangle, [0, 740, 640, 260], Accent2, 100)], ..PLAIN },
        slide: Sheet { title: Text2, title_box: [69, 53, 862, 180], text_box: [69, 260, 862, 600], foot: Some([[240, 907, 165, 53], [410, 907, 330, 53], [745, 907, 186, 53]]), pieces: &[Piece(Triangle, [0, 850, 300, 150], Accent1, 100), Piece(Triangle, [0, 920, 180, 80], Accent2, 100)], ..PLAIN },
    },
    Design {
        name: "Marco",
        colors: [0x3A2E28, 0xFFFDF8, 0x6B4A3A, 0xF6ECDC, 0xA65E3A, 0x6E8B5B, 0xD9A441, 0x4F7C8A, 0x9C5B6C, 0x8C7B6B, 0x2F6F8F, 0x7F5A7A],
        heading: "Georgia",
        body: "Georgia",
        dark: false,
        bold: false,
        cover: Sheet { back: Accent1, title: Text2, title_box: [130, 190, 740, 320], text_box: [130, 540, 740, 210], centered: true, foot: Some([[69, 870, 225, 53], [331, 870, 338, 53], [706, 870, 225, 53]]), pieces: &[Piece(Rect, [35, 62, 930, 876], Back, 100)], ..PLAIN },
        slide: Sheet { back: Back2, title: Text2, title_box: [75, 80, 850, 160], text_box: [75, 260, 850, 620], pieces: &[Piece(Rect, [18, 32, 964, 936], Accent1, 100), Piece(Rect, [22, 39, 956, 922], Back, 100)], ..PLAIN },
    },
    Design {
        name: "Noche",
        colors: [0x0F1B33, 0xFFFFFF, 0x1B2C50, 0xC9D6EE, 0x2EC4B6, 0xFF9F1C, 0x7A8CF0, 0xF25F5C, 0xFFE066, 0x9BC53D, 0x7FD8F5, 0xC7A8F0],
        heading: "Calibri Light",
        body: "Calibri",
        dark: true,
        bold: false,
        cover: Sheet { title: Text, text: Text2, title_box: [80, 230, 640, 290], text_box: [80, 550, 640, 200], pieces: &[Piece(Ellipse, [650, -140, 480, 853], Accent1, 30), Piece(Ellipse, [800, 470, 330, 587], Accent3, 40)], ..PLAIN },
        slide: Sheet { title: Accent1, pieces: &[Piece(Ellipse, [900, -90, 170, 302], Accent1, 30), Piece(Rect, [77, 236, 90, 7], Accent2, 100)], ..PLAIN },
    },
];

fn solid(s: Slot, alpha: u8) -> String {
    let n = s.name();
    if alpha >= 100 { format!("<a:solidFill><a:schemeClr val=\"{n}\"/></a:solidFill>") } else { format!("<a:solidFill><a:schemeClr val=\"{n}\"><a:alpha val=\"{}000\"/></a:schemeClr></a:solidFill>", alpha) }
}
/// `x`, `y`, `cx` and `cy` in EMU of a box in thousandths.
fn frame([x, y, w, h]: [i32; 4], (cw, ch): (i64, i64)) -> String {
    let (a, b) = (|v: i32| v as i64 * cw / 1000, |v: i32| v as i64 * ch / 1000);
    format!("<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>", a(x), b(y), a(w), b(h))
}
fn pieces(s: &Sheet, size: (i64, i64)) -> String {
    let one = |(k, Piece(f, c, color, alpha)): (usize, &Piece)| {
        format!(
            "<p:sp><p:nvSpPr><p:cNvPr id=\"{}\" name=\"{}\"/><p:cNvSpPr/><p:nvPr userDrawn=\"1\"/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"{}\"><a:avLst/></a:prstGeom>{}<a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr/></a:p></p:txBody></p:sp>",
            20 + k,
            ooxml::numbered("Forma", k + 1),
            frame(*c, size),
            f.preset(),
            solid(*color, *alpha)
        )
    };
    s.pieces.iter().enumerate().map(one).collect()
}
fn background(s: &Sheet) -> String {
    format!("<p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg>", solid(s.back, 100))
}
/// Puts the box and the list style of the `k`-th placeholder of a part.
fn place(xml: &mut String, k: usize, xfrm: &str, style: Option<&str>) {
    let Some(at) = xml.match_indices("<p:ph").nth(k).map(|m| m.0) else { return };
    let put = |xml: &mut String, from: usize, open: &str, close: &str, empty: &str, new: &str| {
        let Some(a) = xml[from..].find(open).map(|a| a + from) else { return };
        let b = if xml[a..].starts_with(empty) { a + empty.len() } else { xml[a..].find(close).map_or(a, |b| a + b + close.len()) };
        xml.replace_range(a..b, new);
    };
    put(xml, at, "<p:spPr>", "</p:spPr>", "<p:spPr/>", &format!("<p:spPr>{xfrm}</p:spPr>"));
    if let Some(s) = style {
        put(xml, at, "<a:lstStyle", "</a:lstStyle>", "<a:lstStyle/>", &format!("<a:lstStyle><a:lvl1pPr{s}</a:lvl1pPr></a:lstStyle>"));
    }
}

/// Puts the date, the footer and the number where the design has them.
fn feet(xml: &mut String, s: &Sheet, size: (i64, i64)) {
    let Some(boxes) = &s.foot else { return };
    let Some(first) = xml.match_indices("<p:ph").position(|m| xml[m.0..].starts_with("<p:ph type=\"dt\"")) else { return };
    for (k, b) in boxes.iter().enumerate() {
        place(xml, first + k, &frame(*b, size), None);
    }
}

/// Package of a new presentation with a design; `font`, the letter of those that do not choose one.
pub fn designed(k: usize, font: &str) -> Package {
    let mut q = crate::template::fresh();
    let Some(d) = DESIGNS.get(k) else { return q };
    let size = (crate::template::WIDTH, crate::template::HEIGHT);
    let mut change = |part: &str, f: &dyn Fn(String) -> String| {
        if let Some(s) = q.part(part).ok().and_then(|b| String::from_utf8(b).ok()) {
            q.set(part, f(s).into_bytes());
        }
    };
    let name = ooxml::word(d.name);
    let letter = |f: &str| ooxml::tree::escape(if f.is_empty() { font } else { f });
    change("ppt/theme/theme1.xml", &|_| crate::template::theme_with(name, &d.colors, &letter(d.heading), &letter(d.body)));
    let first = "</p:grpSpPr>";
    change("ppt/slideMasters/slideMaster1.xml", &|mut s| {
        place(&mut s, 0, &frame(d.slide.title_box, size), None);
        place(&mut s, 1, &frame(d.slide.text_box, size), None);
        feet(&mut s, &d.slide, size);
        if d.dark {
            s = s.replace("bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\"", "bg1=\"dk1\" tx1=\"lt1\" bg2=\"dk2\" tx2=\"lt2\"");
        }
        let (a, b) = (s.find("<p:bg>").unwrap_or(0), s.find("</p:bg>").map_or(0, |b| b + 7));
        s.replace_range(a..b, &background(&d.slide));
        let bold = if d.bold { "sz=\"4000\" b=\"1\"" } else { "sz=\"4000\"" };
        let (a, b) = (s.find("<p:titleStyle>").unwrap_or(0), s.find("</p:titleStyle>").unwrap_or(0));
        let title = s[a..b].replace("sz=\"4400\"", bold).replace("val=\"tx1\"", &format!("val=\"{}\"", d.slide.title.name()));
        s.replace_range(a..b, &title);
        s.replacen(first, &(first.to_string() + &pieces(&d.slide, size)), 1)
    });
    // The cover and the headings of a section share background and shapes.
    for (n, sz) in [(1, 5400), (3, 4800)] {
        change(&format!("ppt/slideLayouts/slideLayout{n}.xml"), &|mut s| {
            let c = &d.cover;
            let align = if c.centered { "ctr" } else { "l" };
            let ink = |t: Slot, sz: u32| format!(" marL=\"0\" indent=\"0\" algn=\"{align}\"><a:buNone/><a:defRPr sz=\"{sz}\">{}</a:defRPr>", solid(t, 100));
            place(&mut s, 0, &frame(c.title_box, size), Some(&ink(c.title, sz)));
            place(&mut s, 1, &frame(c.text_box, size), Some(&ink(c.text, 2400)));
            feet(&mut s, c, size);
            // The date, the footer and the number, seen on this background too.
            for k in 2..5 {
                let Some(at) = s.match_indices("<p:ph").nth(k).map(|m| m.0) else { break };
                let foot = s[at..].replace("<a:schemeClr val=\"tx1\"><a:lumMod val=\"65000\"/><a:lumOff val=\"35000\"/></a:schemeClr>", &format!("<a:schemeClr val=\"{}\"/>", c.text.name()));
                s.replace_range(at.., &foot);
            }
            s = s.replacen("<p:sldLayout ", "<p:sldLayout showMasterSp=\"0\" ", 1);
            s = s.replacen("<p:spTree>", &format!("{}<p:spTree>", background(c)), 1);
            s.replacen(first, &(first.to_string() + &pieces(c, size)), 1)
        });
    }
    change("ppt/slideLayouts/slideLayout4.xml", &|mut s| {
        let [x, y, w, h] = d.slide.text_box;
        let half = (w - 13) / 2;
        place(&mut s, 1, &frame([x, y, half, h], size), None);
        place(&mut s, 2, &frame([x + w - half, y, half, h], size), None);
        s
    });
    for n in [2, 4, 5, 6] {
        change(&format!("ppt/slideLayouts/slideLayout{n}.xml"), &|mut s| {
            feet(&mut s, &d.slide, size);
            s
        });
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    #[test]
    fn every_design_is_a_presentation_to_write_in() {
        let mut f = render::Fonts::default();
        for (k, d) in DESIGNS.iter().enumerate() {
            let mut e = Editor::from_package(designed(k, "Calibri")).unwrap();
            assert_eq!(e.layouts().len(), 10, "{}", d.name);
            for l in 0..10 {
                e.new_slide(Some(l), l).unwrap();
            }
            let covers = d.cover.pieces.len();
            let (p, v) = e.draw(1, &mut f).unwrap();
            assert!(p.commands.len() >= d.slide.pieces.len() && v.len() == 2, "{}", d.name);
            let (p, _) = e.draw(0, &mut f).unwrap();
            assert!(p.commands.len() >= covers, "{}", d.name);
            // Nothing outside of the slide, and the text under the title.
            for s in [&d.cover, &d.slide] {
                for [x, y, w, h] in [s.title_box, s.text_box] {
                    assert!(x >= 0 && y >= 0 && x + w <= 1000 && y + h <= 1000 && w > 0 && h > 0, "{}", d.name);
                }
                assert!(s.title_box[1] + s.title_box[3] <= s.text_box[1], "{}", d.name);
            }
            Editor::new(e.bytes().unwrap()).unwrap();
        }
    }
    #[test]
    fn the_foot_is_clear_of_the_shapes() {
        for d in &DESIGNS {
            for s in [&d.cover, &d.slide] {
                for [x, y, w, h] in s.foot.unwrap_or([[69, 907, 225, 53], [331, 907, 338, 53], [706, 907, 225, 53]]) {
                    assert!(y + h <= s.title_box[1] || y >= s.text_box[1] + s.text_box[3], "{}", d.name);
                    for Piece(f, [a, b, c, e], ..) in s.pieces.iter().filter(|p| p.3 == 100) {
                        let apart = x + w <= *a || a + c <= x || y + h <= *b || b + e <= y;
                        let within = x >= *a && y >= *b && x + w <= a + c && y + h <= b + e;
                        // The square corner of a triangle is that of below on the left.
                        let beside = *f == Triangle && (x - a) as f32 / *c as f32 + (b + e - y - h) as f32 / *e as f32 >= 1.;
                        assert!(apart || beside || (within && *f == Rect), "{} {x} {y}", d.name);
                    }
                }
            }
        }
        // In the master and in every layout.
        let k = DESIGNS.iter().position(|d| d.name == "Esquina").unwrap();
        let mut q = designed(k, "");
        let x = DESIGNS[k].slide.foot.unwrap()[0][0] as i64 * crate::template::WIDTH as i64 / 1000;
        for part in ["ppt/slideMasters/slideMaster1.xml", "ppt/slideLayouts/slideLayout2.xml", "ppt/slideLayouts/slideLayout4.xml", "ppt/slideLayouts/slideLayout5.xml", "ppt/slideLayouts/slideLayout6.xml"] {
            let s = String::from_utf8(q.part(part).unwrap()).unwrap();
            assert!(s[s.find("type=\"dt\"").unwrap()..].split("</p:sp>").next().unwrap().contains(&format!("x=\"{x}\"")), "{part}");
        }
    }
    #[test]
    fn the_letters_can_be_read_on_their_background() {
        let light = |c: u32| [(16, 0.2126), (8, 0.7152), (0, 0.0722)].iter().map(|(s, k)| k * (((c >> s) & 0xFF) as f32 / 255.).powf(2.2)).sum::<f32>();
        let contrast = |a: u32, b: u32| (light(a).max(light(b)) + 0.05) / (light(a).min(light(b)) + 0.05);
        for d in &DESIGNS {
            for s in [&d.cover, &d.slide] {
                for (ink, [x, y, ..]) in [(s.title, s.title_box), (s.text, s.text_box)] {
                    // The last opaque shape under the start of the text.
                    let under = s.pieces.iter().rev().find(|p| p.3 == 100 && p.0 == Figure::Rect && p.1[0] <= x && p.1[1] <= y && p.1[0] + p.1[2] > x && p.1[1] + p.1[3] > y).map_or(s.back, |p| p.2);
                    assert!(contrast(d.color(ink), d.color(under)) > 4., "{} {ink:?} {under:?}", d.name);
                }
            }
        }
    }
}
