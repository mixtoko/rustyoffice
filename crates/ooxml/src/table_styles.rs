//! Table styles of presentations: those every program knows by their identifier, without them
//! being written in the file, and a few more of our own that are written in it.
use crate::xml::Node;

/// Kinds of style, in the order they are offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Medium,
    Light,
    Grid,
    Dark,
    /// Black lines and nothing else.
    Lines,
    Plain,
}
pub const FAMILIES: [(&str, Family); 6] = [("Medio", Family::Medium), ("Claro", Family::Light), ("Cuadrícula", Family::Grid), ("Oscuro", Family::Dark), ("Solo líneas", Family::Lines), ("Sin estilo", Family::Plain)];
/// Theme colours a style can be in.
pub const ACCENTS: [&str; 7] = ["accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "dk1"];
const MEDIUM: [&str; 7] = [
    "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}",
    "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}",
    "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}",
    "{00A15C55-8517-42AA-B614-E9B94910E393}",
    "{7DF18680-E054-41AD-8BC1-D1AEF772440D}",
    "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}",
    "{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}",
];
const LINES: &str = "{5940675A-B579-460E-94D1-54222C63F5DA}";
/// The style of a table without any: no lines and no colours.
pub const PLAIN: &str = "{2D5ABB26-0587-4C30-8999-92F81FD0307C}";
/// Our own identifiers: this, the family and the colour.
const OWN: &str = "{52555354-594F-4646-8943-4500000000";

/// Identifier of a style.
pub fn id(family: Family, accent: usize) -> String {
    let a = accent % ACCENTS.len();
    match family {
        Family::Medium => MEDIUM[a].into(),
        Family::Lines => LINES.into(),
        Family::Plain => PLAIN.into(),
        f => format!("{OWN}{}{a}}}", f as u8),
    }
}
/// Which style an identifier is, if it is one of these.
pub fn of(id: &str) -> Option<(Family, usize)> {
    let u = id.trim().to_ascii_uppercase();
    if let Some(k) = MEDIUM.iter().position(|m| *m == u) {
        return Some((Family::Medium, k));
    }
    if u == LINES || u == PLAIN {
        return Some((if u == LINES { Family::Lines } else { Family::Plain }, 0));
    }
    let r = u.strip_prefix(OWN)?.strip_suffix('}')?.as_bytes();
    let (f, a) = (*r.first()?, r.get(1)?.checked_sub(b'0')? as usize);
    let f = FAMILIES.iter().map(|f| f.1).find(|x| *x as u8 + b'0' == f)?;
    (r.len() == 2 && a < ACCENTS.len()).then_some((f, a))
}
/// Whether the file has to say what the style is like: other programs do not know it.
pub fn is_own(id: &str) -> bool {
    matches!(of(id), Some((Family::Light | Family::Grid | Family::Dark, _)))
}
/// The style as a node, with everything it says.
pub fn known(id: &str) -> Option<Node> {
    Node::read(definition(id)?.as_bytes()).ok()
}

/// `a:tblStyle` of a style.
pub fn definition(id: &str) -> Option<String> {
    let (family, accent) = of(id)?;
    let a = ACCENTS[accent];
    let color = |c: &str, m: &str| if m.is_empty() { format!("<a:schemeClr val=\"{c}\"/>") } else { format!("<a:schemeClr val=\"{c}\"><a:tint val=\"{m}\"/></a:schemeClr>") };
    let line = |k: &str, w: u32, c: &str| format!("<a:{k}><a:ln w=\"{w}\" cmpd=\"sng\"><a:solidFill><a:schemeClr val=\"{c}\"/></a:solidFill></a:ln></a:{k}>");
    let all = |w: u32, c: &str| ["left", "right", "top", "bottom", "insideH", "insideV"].map(|k| line(k, w, c)).concat();
    let fill = |c: String| format!("<a:fill><a:solidFill>{c}</a:solidFill></a:fill>");
    let part = |k: &str, text: &str, bold: bool, border: String, back: String| {
        let t = if text.is_empty() && !bold { String::new() } else { format!("<a:tcTxStyle{}><a:fontRef idx=\"minor\"><a:prstClr val=\"black\"/></a:fontRef>{}</a:tcTxStyle>", if bold { " b=\"on\"" } else { "" }, if text.is_empty() { String::new() } else { color(text, "") }) };
        format!("<a:{k}>{t}<a:tcStyle><a:tcBdr>{border}</a:tcBdr>{back}</a:tcStyle></a:{k}>")
    };
    let none = String::new;
    // From the whole table to the parts that rule over it, in the order of the format.
    let parts = match family {
        Family::Plain => vec![part("wholeTbl", "tx1", false, none(), none())],
        Family::Lines => vec![part("wholeTbl", "tx1", false, all(12_700, "tx1"), none())],
        Family::Medium => vec![
            part("wholeTbl", "dk1", false, all(12_700, "lt1"), fill(color(a, "20000"))),
            part("band1H", "", false, none(), fill(color(a, "40000"))),
            part("band1V", "", false, none(), fill(color(a, "40000"))),
            part("lastCol", "lt1", true, none(), fill(color(a, ""))),
            part("firstCol", "lt1", true, none(), fill(color(a, ""))),
            part("lastRow", "lt1", true, line("top", 38_100, "lt1"), fill(color(a, ""))),
            part("firstRow", "lt1", true, line("bottom", 38_100, "lt1"), fill(color(a, ""))),
        ],
        Family::Light => vec![
            part("wholeTbl", "tx1", false, line("top", 12_700, a) + &line("bottom", 12_700, a), none()),
            part("band1H", "", false, none(), fill(color(a, "20000"))),
            part("band1V", "", false, none(), fill(color(a, "20000"))),
            part("lastCol", "", true, none(), none()),
            part("firstCol", "", true, none(), none()),
            part("lastRow", "", true, line("top", 12_700, a), none()),
            part("firstRow", "", true, line("bottom", 12_700, a), none()),
        ],
        Family::Grid => vec![
            part("wholeTbl", "tx1", false, all(12_700, a), none()),
            part("band1H", "", false, none(), fill(color(a, "20000"))),
            part("band1V", "", false, none(), fill(color(a, "20000"))),
            part("lastCol", "", true, none(), none()),
            part("firstCol", "", true, none(), none()),
            part("lastRow", "", true, line("top", 25_400, a), none()),
            part("firstRow", "lt1", true, none(), fill(color(a, ""))),
        ],
        Family::Dark => {
            let shade = |v: u32| format!("<a:schemeClr val=\"{a}\"><a:shade val=\"{v}\"/></a:schemeClr>");
            vec![
                part("wholeTbl", "lt1", false, none(), fill(color(a, ""))),
                part("band1H", "", false, none(), fill(shade(80_000))),
                part("band1V", "", false, none(), fill(shade(80_000))),
                part("lastCol", "lt1", true, line("left", 25_400, "lt1"), fill(shade(60_000))),
                part("firstCol", "lt1", true, line("right", 25_400, "lt1"), fill(shade(60_000))),
                part("lastRow", "lt1", true, line("top", 25_400, "lt1"), fill(shade(40_000))),
                part("firstRow", "lt1", true, line("bottom", 25_400, "lt1"), fill(shade(40_000))),
            ]
        }
    };
    let name = FAMILIES.iter().find(|f| f.1 == family).map_or("", |f| f.0);
    Some(format!("<a:tblStyle styleId=\"{}\" styleName=\"{name} {}\">{}</a:tblStyle>", id.trim(), accent + 1, parts.concat()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_style_is_found_by_its_identifier() {
        for (_, f) in FAMILIES {
            for a in 0..ACCENTS.len() {
                let i = id(f, a);
                assert_eq!(i.len(), 38, "{i}");
                let (g, b) = of(&i).unwrap();
                assert!(g == f && (b == a || matches!(f, Family::Lines | Family::Plain)));
                assert!(known(&i).unwrap().child("wholeTbl").is_some());
            }
        }
        assert_eq!(of("{52555354-594F-4646-8943-450000000099}"), None);
        assert_eq!(of("otro"), None);
        assert!(is_own(&id(Family::Light, 2)) && !is_own(&id(Family::Medium, 2)));
    }
}
