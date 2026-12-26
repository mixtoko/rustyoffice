//! What a shape is painted with when it is drawn: the style `standard` in ODF, and `spDef` in the theme of a PPTX.
//! LibreOffice gives it to the next one drawn: with nothing in it, that one is not seen.
use super::dom::El;
use super::model::*;
use super::read_odp::{color, length};
use super::write_odp::{cm, hex};
use crate::theme_color::{as_elements, said};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewShapes {
    pub fill: Option<u32>,
    /// Colour and width.
    pub line: Option<(u32, Emu)>,
}
/// Those of LibreOffice.
const USUAL: NewShapes = NewShapes { fill: Some(0x729FCF), line: Some((0x3465A4, 0)) };
/// Wider lines are not for all the shapes.
const WIDEST: Emu = 1_000_000;
/// What a style leaves out, in the same order as `parts`.
const PARTS: [&str; 2] = [" draw:fill=", " draw:stroke="];

impl NewShapes {
    /// `None` if they would not be seen, as in what was saved here before.
    pub fn from_odf(standard: &El) -> Option<Self> {
        let p = standard.child("style:graphic-properties");
        let a = |k: &str| p.and_then(|p| p.attr(k));
        let fill = (a("draw:fill") != Some("none")).then(|| a("draw:fill-color").and_then(color).unwrap_or(0x729FCF));
        let line = (a("draw:stroke") != Some("none")).then(|| (a("svg:stroke-color").and_then(color).unwrap_or(0x3465A4), a("svg:stroke-width").and_then(length).unwrap_or(0).clamp(0, WIDEST)));
        Self { fill, line }.seen()
    }
    /// From the theme of a text or of a sheet.
    pub fn from_theme(n: &ooxml::xml::Node) -> Option<Self> {
        let said = n.path(&["objectDefaults", "spDef", "spPr"])?;
        let theme = ooxml::theme::Theme::read(n);
        let of = |k: Option<&ooxml::xml::Node>| k.and_then(|k| k.child("solidFill")).and_then(|f| Some(theme.color_dml(f)? | ooxml::theme::picked::from_dml(f).unwrap_or(0)));
        let fill = of(Some(said));
        if fill.is_none() && said.child("noFill").is_none() {
            return None;
        }
        let ln = said.child("ln");
        Self { fill, line: of(ln).map(|c| (c, ln.and_then(|l| l.num("w")).unwrap_or(9525).clamp(0, WIDEST))) }.seen()
    }
    /// From the default style of the shapes of a text or of a sheet, `None` if it is the one of LibreOffice.
    /// `a` gives an attribute of its graphic properties, by its name without prefix, and `of` which one of the
    /// theme a colour is.
    pub fn from_default<'a>(a: &dyn Fn(&str) -> Option<&'a str>, of: &dyn Fn(&str) -> Option<u32>) -> Option<Self> {
        let fill = (a("fill") != Some("none")).then(|| a("fill-color").and_then(color).unwrap_or(0x729FCF) | of("fill").unwrap_or(0));
        let line = (a("stroke") != Some("none")).then(|| (a("stroke-color").and_then(color).unwrap_or(0x3465A4) | of("stroke").unwrap_or(0), a("stroke-width").and_then(length).unwrap_or(0).clamp(0, WIDEST)));
        Self { fill, line }.seen().filter(|n| *n != USUAL)
    }
    /// The default style of the shapes of a text or of a sheet. LibreOffice does not wrap the text of those that
    /// do not say it when there is no default style, and does when there is one that does not say it either.
    pub fn default_style(self) -> String {
        as_elements(format!("<style:default-style style:family=\"graphic\"><style:graphic-properties{} fo:wrap-option=\"no-wrap\"/></style:default-style>", to_odf(Some(self))))
    }
    /// A theme without defaults, with these.
    pub fn in_theme(n: Option<Self>, theme: String) -> String {
        match n {
            Some(n) => theme.replacen("<a:objectDefaults/>", &n.to_pptx(), 1),
            None => theme,
        }
    }
    /// From the fill and the line of `spDef`.
    pub fn from_pptx(fill: Option<Fill>, line: Option<Line>) -> Option<Self> {
        let fill = match fill {
            Some(Fill::Solid(c)) => Some(c.rgb),
            Some(Fill::Nothing) => None,
            _ => return None,
        };
        Self { fill, line: line.and_then(|l| Some((l.color?.rgb, l.width.clamp(0, WIDEST)))) }.seen()
    }
    fn seen(self) -> Option<Self> {
        (self.fill.is_some() || self.line.is_some()).then_some(self)
    }
    pub fn to_pptx(self) -> String {
        let paint = |c: u32| format!("<a:solidFill>{}</a:solidFill>", ooxml::theme::picked::dml("a:", c, ""));
        let none = || "<a:noFill/>".to_string();
        let (width, line) = self.line.map_or((0, none()), |(c, w)| (w, paint(c)));
        format!("<a:objectDefaults><a:spDef><a:spPr>{}<a:ln w=\"{width}\">{line}</a:ln></a:spPr><a:bodyPr/><a:lstStyle/></a:spDef></a:objectDefaults>", self.fill.map_or_else(none, paint))
    }
}
/// The attributes of `standard`, for `as_elements`.
pub fn to_odf(n: Option<NewShapes>) -> String {
    let n = n.unwrap_or(USUAL);
    let fill = n.fill.map_or(" draw:fill=\"none\"".into(), |c| format!(" draw:fill=\"solid\" draw:fill-color=\"{}\"{}", hex(c), said("fill", c)));
    let line = n.line.map_or(" draw:stroke=\"none\"".into(), |(c, w)| format!(" draw:stroke=\"solid\" svg:stroke-color=\"{}\" svg:stroke-width=\"{}\"{}", hex(c), cm(w), said("stroke", c)));
    line + &fill
}
/// A style that has `standard` behind says all it does not take from there.
pub fn complete(mut body: String) -> String {
    const PROPERTIES: &str = "<style:graphic-properties";
    let Some(start) = body.starts_with(" style:parent-style-name=\"standard\"").then(|| body.find('>')).flatten().map(|k| k + 1) else { return body };
    if !body[start..].starts_with(PROPERTIES) {
        body.insert_str(start, "<style:graphic-properties/>");
    }
    let at = start + PROPERTIES.len();
    let said = &body[at..at + body[at..].find('>').unwrap_or(0)];
    let [fill, stroke] = PARTS.map(|k| said.contains(k));
    let thin = stroke && !said.contains(" draw:stroke=\"none\"") && !said.contains(" svg:stroke-width=");
    let more = [(fill, " draw:fill=\"none\""), (stroke, " draw:stroke=\"none\""), (!thin, " svg:stroke-width=\"0cm\"")];
    more.iter().filter(|m| !m.0).for_each(|m| body.insert_str(at, m.1));
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_and_a_sheet_keep_them() {
        let n = NewShapes { fill: Some(101 << 24 | 0xED7D31), line: Some((0x112233, 38_100)) };
        let theme = ooxml::theme::Theme::default();
        let x = NewShapes::in_theme(Some(n), ooxml::theme::xml("Office", &theme.colors, "A", "B"));
        assert_eq!(NewShapes::from_theme(&ooxml::xml::Node::read(x.as_bytes()).unwrap()), Some(n));
        let s = n.default_style();
        assert!(s.contains("fo:wrap-option=\"no-wrap\"") && s.contains("loext:fill-complex-color loext:theme-type=\"accent2\"") && !s.contains('\u{1}'), "{s}");
        // Nobody chose the one of LibreOffice.
        let usual = |k: &str| [("fill-color", "#729fcf"), ("stroke-color", "#3465a4")].iter().find(|x| x.0 == k).map(|x| x.1);
        assert_eq!(NewShapes::from_default(&usual, &|_| None), None);
        // There and back in a document and in a workbook.
        let part = |b: &[u8], p: &str| ooxml::xml::Node::read(&ooxml::Package::from_bytes(b.to_vec()).unwrap().part(p).unwrap()).unwrap();
        let seen = |n: Option<NewShapes>| n.map(|n| (n.fill, n.line.map(|l| l.0)));
        let with = |b: Vec<u8>, main: &str, p: &str| {
            let mut q = ooxml::Package::from_bytes(b).unwrap();
            match q.relationships(main).into_values().find(|r| r.kind == "theme") {
                Some(r) => q.set(&r.target, x.clone().into_bytes()),
                None => drop(ooxml::parts::add_part(&mut q, main, p, x.clone().into_bytes(), "theme", "application/vnd.openxmlformats-officedocument.theme+xml").unwrap()),
            }
            q.write().unwrap()
        };
        let odt = crate::text::from_docx(&with(document::edit::Editor::blank().bytes().unwrap(), "word/document.xml", "word/theme/theme1.xml")).unwrap().bytes;
        assert_eq!(seen(NewShapes::from_theme(&part(&crate::text::to_docx(&odt).unwrap().bytes, "word/theme/theme1.xml"))), seen(Some(n)));
        let ods = crate::sheets::from_xlsx(&with(spreadsheet::blank::template("a").write().unwrap(), "xl/workbook.xml", "xl/theme/theme1.xml")).unwrap().bytes;
        assert_eq!(seen(NewShapes::from_theme(&part(&crate::sheets::to_xlsx(&ods).unwrap().bytes, "xl/theme/theme1.xml"))), seen(Some(n)));
    }
}
