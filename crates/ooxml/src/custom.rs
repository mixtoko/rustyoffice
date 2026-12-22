//! The properties a document makes up for itself (`docProps/custom.xml`, `meta:user-defined`) and
//! its variables (`w:docVars`, the user fields of OpenDocument), which fields show in the text.
use crate::tree::escape;
use crate::xml::Node;
use crate::Package;

pub const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties";
pub const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.custom-properties+xml";
pub const PART: &str = "docProps/custom.xml";
const NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/custom-properties";
const VT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes";
const FMTID: &str = "{D5CDD505-2E9C-101B-9397-08002B2CF9AE}";
/// Most of each kind that are read, and the longest name and value.
pub const MAX: usize = 1000;
pub const MAX_NAME: usize = 255;
pub const MAX_VALUE: usize = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Text,
    /// With a point for the decimals.
    Number,
    /// `true` or `false`.
    YesNo,
    /// ISO 8601.
    Date,
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Property {
    pub name: String,
    pub kind: Kind,
    pub value: String,
}

fn cut(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(n).collect()
}
/// A name that can be used, without the spaces around it.
pub fn name(s: &str) -> String {
    cut(&s.replace(['\n', '\t'], " "), MAX_NAME).trim().to_string()
}
impl Property {
    /// Cleans what comes from a file. `None` if it has no name.
    pub fn new(n: &str, kind: Kind, value: &str) -> Option<Property> {
        let n = name(n);
        let mut p = Property { name: n, kind, value: cut(value, MAX_VALUE) };
        let ok = match kind {
            Kind::Text => true,
            Kind::Number => p.value.trim().parse::<f64>().is_ok_and(f64::is_finite),
            Kind::YesNo => {
                let v = p.value.trim().to_ascii_lowercase();
                if matches!(v.as_str(), "1" | "true") {
                    p.value = "true".into();
                } else if matches!(v.as_str(), "0" | "false") {
                    p.value = "false".into();
                }
                matches!(p.value.as_str(), "true" | "false")
            }
            Kind::Date => date(&p.value).is_some(),
        };
        if !ok {
            p.kind = Kind::Text;
        }
        (!p.name.is_empty()).then_some(p)
    }
    /// With another value, of the same kind if it can be.
    pub fn with(&self, value: &str) -> Property {
        let v = value.trim();
        let v = match self.kind {
            Kind::Number => crate::word_fields::parse_number(v).filter(|_| !v.ends_with('%')).map_or_else(|| v.to_string(), |n| n.to_string()),
            _ => v.to_string(),
        };
        Property::new(&self.name, self.kind, &v).unwrap_or_default()
    }
    pub fn to_xml(&self, pid: usize) -> String {
        let (t, v) = match self.kind {
            Kind::Text => ("lpwstr", self.value.clone()),
            Kind::Number if self.value.trim().parse::<i32>().is_ok() => ("i4", self.value.trim().to_string()),
            Kind::Number => ("r8", self.value.trim().to_string()),
            Kind::YesNo => ("bool", self.value.clone()),
            // Word wants the time too.
            Kind::Date if self.value.len() == 10 => ("filetime", format!("{}T00:00:00Z", self.value)),
            Kind::Date => ("filetime", self.value.clone()),
        };
        format!("<property xmlns=\"{NS}\" fmtid=\"{FMTID}\" pid=\"{pid}\" name=\"{}\"><vt:{t} xmlns:vt=\"{VT}\">{}</vt:{t}></property>", escape(&self.name), escape(&v))
    }
}
/// Year, month and day of an ISO 8601 date.
pub fn date(s: &str) -> Option<(i64, i64, i64)> {
    let d = s.trim().get(..10)?;
    let mut p = d.split('-');
    let (y, m, d) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    ((1..=12).contains(&m) && (1..=31).contains(&d) && (0..=9999).contains(&y)).then_some((y, m, d))
}
pub fn empty_xml() -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"{NS}\" xmlns:vt=\"{VT}\"></Properties>")
}
/// The whole part.
pub fn to_xml(v: &[Property]) -> String {
    let all: String = v.iter().zip(2..).map(|(p, i)| p.to_xml(i)).collect();
    empty_xml().replace("</Properties>", &(all + "</Properties>"))
}
/// From the root of `docProps/custom.xml`. Those of kinds that are not known are left out.
pub fn from_node(n: &Node) -> Vec<Property> {
    n.all_items("property")
        .filter_map(|p| {
            let v = p.children.first()?;
            let kind = ["lpwstr", "lpstr", "bstr"].iter().any(|k| v.is(k)).then_some(Kind::Text);
            let kind = kind.or_else(|| ["i1", "i2", "i4", "i8", "int", "ui1", "ui2", "ui4", "ui8", "uint", "r4", "r8", "decimal"].iter().any(|k| v.is(k)).then_some(Kind::Number));
            let kind = kind.or_else(|| v.is("bool").then_some(Kind::YesNo)).or_else(|| ["filetime", "date"].iter().any(|k| v.is(k)).then_some(Kind::Date))?;
            Property::new(p.attr("name")?, kind, &v.text)
        })
        .take(MAX)
        .collect()
}
/// Where a package keeps them.
pub fn path(q: &mut Package) -> Option<String> {
    q.relationships("").into_values().find(|r| r.kind == "custom-properties" && !r.external).map(|r| r.target)
}
pub fn read(q: &mut Package) -> Vec<Property> {
    path(q).and_then(|p| q.xml(&p).ok()).map(|n| from_node(&n)).unwrap_or_default()
}
/// The variables in the settings of a document: names, which ignore the case, and values.
pub fn variables(settings: &Node) -> Vec<(String, String)> {
    let Some(v) = settings.child("docVars") else { return vec![] };
    v.all_items("docVar").filter_map(|x| Some((name(x.attr("name")?), cut(x.attr("val").unwrap_or_default(), MAX_VALUE)))).filter(|x| !x.0.is_empty()).take(MAX).collect()
}
/// The value of a name, without looking at the case.
pub fn find<'a>(v: &'a [(String, String)], n: &str) -> Option<&'a str> {
    let n = n.to_lowercase();
    v.iter().find(|x| x.0.to_lowercase() == n).map(|x| x.1.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_of_each_kind() {
        let v: Vec<Property> = [("Cliente", Kind::Text, "Ñandú & Cía"), ("Total", Kind::Number, "12.5"), ("Copias", Kind::Number, "3"), ("Pagado", Kind::YesNo, "true"), ("Vence", Kind::Date, "2026-12-22")]
            .iter()
            .filter_map(|x| Property::new(x.0, x.1, x.2))
            .collect();
        let back = from_node(&Node::read(to_xml(&v).as_bytes()).unwrap());
        assert_eq!(back[..4], v[..4]);
        assert_eq!((back[4].kind, date(&back[4].value)), (Kind::Date, Some((2026, 12, 22))));
        // A new value keeps the kind if it can.
        assert_eq!(v[1].with("1.300,25"), Property { name: "Total".into(), kind: Kind::Number, value: "1300.25".into() });
        assert_eq!(v[1].with("mucho").kind, Kind::Text);
        assert_eq!(v[3].with("quizá").kind, Kind::Text);
    }

    #[test]
    fn hostile_properties() {
        let many: String = (0..3 * MAX).map(|i| format!("<property name=\"p{i}\"><vt:lpwstr>x</vt:lpwstr></property>")).collect();
        let odd = "<property/><property name=\"\"><i4>1</i4></property><property name=\"a\"/><property name=\"b\"><vector><i4>1</i4></vector></property><property name=\"c\"><i4>NaN</i4></property><property name=\"d\"><filetime>é2026-99-99</filetime></property>";
        let n = Node::read(format!("<Properties xmlns:vt=\"v\">{odd}{many}</Properties>").as_bytes()).unwrap();
        let v = from_node(&n);
        assert_eq!(v.len(), MAX);
        assert_eq!((v[0].name.as_str(), v[0].kind, v[1].kind), ("c", Kind::Text, Kind::Text));
        let long = "x".repeat(100_000);
        let n = Node::read(format!("<w:settings xmlns:w=\"w\"><w:docVars><w:docVar w:name=\"{long}\" w:val=\"{long}\"/><w:docVar/></w:docVars></w:settings>").as_bytes()).unwrap();
        let v = variables(&n);
        assert_eq!((v.len(), v[0].0.len(), v[0].1.len()), (1, MAX_NAME, MAX_VALUE));
    }
}
