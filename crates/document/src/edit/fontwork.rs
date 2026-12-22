//! WordArt: a text box of Word whose text is bent along a text warp, painted by its letters.
use super::objects::{emu, WP};
use super::*;

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WPS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";

/// A new WordArt: its text warp, its text, and how its letters are painted.
#[derive(Clone, Debug, PartialEq)]
pub struct NewFontwork {
    pub preset: String,
    pub text: String,
    /// Colour at the top and at the bottom of the letters.
    pub fill: (u32, u32),
    pub outline: Option<u32>,
    pub shadow: bool,
    /// Size of the letters, in points.
    pub size: f32,
    pub width: f32,
    pub height: f32,
    /// From the left of the page; `None`, from the column.
    pub x: Option<f32>,
    pub y: f32,
}

/// The paint of the letters, as Word writes it in their `w:rPr`.
fn letters(f: &NewFontwork) -> String {
    let rgb = |c: u32| format!("<w14:srgbClr w14:val=\"{:06X}\"/>", c & 0xFF_FFFF);
    let mut o = String::new();
    if f.shadow {
        o += "<w14:shadow w14:blurRad=\"25400\" w14:dist=\"50800\" w14:dir=\"2700000\" w14:sx=\"100000\" w14:sy=\"100000\" w14:kx=\"0\" w14:ky=\"0\" w14:algn=\"tl\"><w14:srgbClr w14:val=\"000000\"><w14:alpha w14:val=\"60000\"/></w14:srgbClr></w14:shadow>";
    }
    if let Some(c) = f.outline {
        o += &format!("<w14:textOutline w14:w=\"9525\" w14:cap=\"flat\" w14:cmpd=\"sng\" w14:algn=\"ctr\"><w14:solidFill>{}</w14:solidFill><w14:prstDash w14:val=\"solid\"/><w14:round/></w14:textOutline>", rgb(c));
    }
    if f.fill.0 == f.fill.1 {
        o += &format!("<w14:textFill><w14:solidFill>{}</w14:solidFill></w14:textFill>", rgb(f.fill.0));
    } else {
        o += &format!("<w14:textFill><w14:gradFill><w14:gsLst><w14:gs w14:pos=\"0\">{}</w14:gs><w14:gs w14:pos=\"100000\">{}</w14:gs></w14:gsLst><w14:lin w14:ang=\"5400000\" w14:scaled=\"0\"/></w14:gradFill></w14:textFill>", rgb(f.fill.0), rgb(f.fill.1));
    }
    o
}

impl Editor {
    /// Inserts a WordArt next to the cursor.
    pub fn insert_fontwork(&mut self, sel: Selection, f: &NewFontwork) -> R<Selection> {
        if f.preset.is_empty() || !f.preset.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("no es un estilo de Fontwork".into());
        }
        let n = self.max_docpr() + 1;
        let (w, h) = (f.width.clamp(4., 2000.), f.height.clamp(4., 2000.));
        let text: String = f.text.chars().filter(|c| *c == '\n' || !c.is_control()).take(2000).collect();
        let size = (f.size.clamp(4., 400.) * 2.).round() as i64;
        let paragraphs: String = text
            .split('\n')
            .map(|l| format!("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii=\"Liberation Sans\" w:hAnsi=\"Liberation Sans\"/><w:b/><w:color w:val=\"{:06X}\"/><w:sz w:val=\"{size}\"/>{}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", f.fill.0 & 0xFF_FFFF, letters(f), ooxml::tree::escape(l)))
            .collect();
        let xml = format!(
            "<w:drawing xmlns:wp=\"{WP}\" xmlns:a=\"{A}\" xmlns:wps=\"{WPS}\" xmlns:w14=\"{W14}\"><wp:anchor distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"{rel_x}\"><wp:posOffset>{pos_x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>{pos_y}</wp:posOffset></wp:positionV><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:wrapTopAndBottom/><wp:docPr id=\"{n}\" name=\"Fontwork {n}\"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri=\"{WPS}\"><wps:wsp><wps:cNvSpPr txBox=\"1\"/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></wps:spPr><wps:txbx><w:txbxContent>{paragraphs}</w:txbxContent></wps:txbx><wps:bodyPr rot=\"0\" vert=\"horz\" wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"ctr\" anchorCtr=\"0\"><a:prstTxWarp prst=\"{}\"><a:avLst/></a:prstTxWarp><a:noAutofit/></wps:bodyPr></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing>",
            251_658_240 + n,
            f.preset,
            cx = emu(w),
            cy = emu(h),
            rel_x = if f.x.is_some() { "page" } else { "column" },
            pos_x = emu(f.x.unwrap_or(0.).clamp(-2000., 4000.)),
            pos_y = emu(f.y.clamp(-4000., 4000.)),
        );
        self.insert_drawing(sel, &xml)
    }
}
