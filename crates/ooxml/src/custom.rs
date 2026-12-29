//! The properties a document makes up for itself (`docProps/custom.xml`, `meta:user-defined`) and
//! its variables (`w:docVars`, the user fields of OpenDocument), which fields show in the text.
use crate::tree::{escape, Child, Elem};
use crate::xml::Node;
use crate::{Package, Relationships};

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

/// A variable of the document: a `w:docVar`, or a user field of OpenDocument.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Variable {
    pub name: String,
    /// What it shows.
    pub value: String,
    /// What OpenDocument keeps if it is not text, until it gets another value.
    pub typed: Option<Typed>,
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Typed {
    /// `office:value-type`.
    pub kind: String,
    /// `office:currency`, or empty.
    pub currency: String,
    /// The value itself: `1234.5` for one that shows «1.234,50 €».
    pub value: String,
}
impl Variable {
    /// Cleans what comes from a file. `None` if it has no name.
    pub fn new(n: &str, value: &str) -> Option<Variable> {
        let v = Variable { name: name(n), value: cut(value, MAX_VALUE), typed: None };
        (!v.name.is_empty()).then_some(v)
    }
    /// With its value in OpenDocument, if it is one of that type.
    pub fn of_type(mut self, kind: &str, currency: &str, value: &str) -> Variable {
        let v = value;
        let ok = match kind {
            "float" | "percentage" | "currency" => v.parse::<f64>().is_ok_and(f64::is_finite),
            "boolean" => matches!(v, "true" | "false"),
            "date" => date(v).is_some() && v.len() <= 40,
            "time" => v.trim_start_matches('-').starts_with('P') && v.len() <= 40,
            _ => false,
        };
        self.typed = ok.then(|| Typed { kind: kind.into(), currency: cut(if kind == "currency" { currency } else { "" }, 20), value: cut(v, MAX_VALUE) });
        self
    }
    /// What a condition compares: the number, if what it shows would be read as another one
    /// («1.234»).
    pub fn compared(&self) -> &str {
        let shown = crate::word_fields::parse_number(&self.value);
        match &self.typed {
            Some(t) if shown.is_some() && shown != t.value.parse().ok() => &t.value,
            _ => &self.value,
        }
    }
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
/// A property that gets another value, or goes (`None`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub name: String,
    pub to: Option<Property>,
}
/// Makes the changes in a package of OOXML. What it has of kinds that are not known stays.
pub fn change(q: &mut Package, changes: &[Change]) -> Result<(), crate::Error> {
    let part = match path(q) {
        Some(p) => p,
        None if changes.iter().all(|c| c.to.is_none()) => return Ok(()),
        None => {
            q.set(PART, empty_xml().into_bytes());
            crate::parts::add_type(q, PART, CONTENT_TYPE)?;
            crate::parts::add_relationship(q, "", PART, REL)?;
            PART.into()
        }
    };
    crate::parts::edit(q, &part, |t| {
        let number = |x: &Elem| x.attr("pid").and_then(|p| p.parse::<usize>().ok());
        for c in changes {
            let at = t.root.children.iter().position(|h| matches!(h, Child::E(x) if x.is("property") && x.attr("name").is_some_and(|n| same(&n, &c.name))));
            let old = at.and_then(|i| if let Child::E(x) = &t.root.children[i] { number(x) } else { None });
            let pid = old.unwrap_or_else(|| t.root.elems().filter_map(number).max().unwrap_or(1).min(1_000_000) + 1);
            let new = c.to.as_ref().map(|p| Child::E(t.from_text(&p.to_xml(pid))));
            let k = at.unwrap_or(t.root.children.len());
            t.root.children.splice(k..k + at.is_some() as usize, new);
        }
        Ok(())
    })
}
/// Those of a `meta.xml`: a text called as the category is the category (`properties`).
pub fn from_meta(b: &[u8]) -> Vec<Property> {
    let Ok(n) = Node::read(b) else { return vec![] };
    let Some(m) = n.child("meta") else { return vec![] };
    m.all_items("user-defined")
        .filter_map(|p| {
            let kind = match p.attr("value-type") {
                None | Some("string") => Kind::Text,
                Some("float") => Kind::Number,
                Some("boolean") => Kind::YesNo,
                Some("date") => Kind::Date,
                _ => return None,
            };
            let name = p.attr("name")?;
            (kind != Kind::Text || name != "Category").then(|| Property::new(name, kind, &p.text))?
        })
        .take(MAX)
        .collect()
}
impl Property {
    /// As one of the user in OpenDocument.
    pub fn to_meta(&self) -> String {
        let kind = match self.kind {
            Kind::Text => "",
            Kind::Number => " meta:value-type=\"float\"",
            Kind::YesNo => " meta:value-type=\"boolean\"",
            Kind::Date => " meta:value-type=\"date\"",
        };
        // Word writes the time of all of them.
        let v = self.value.trim_end_matches('Z');
        let v = if self.kind == Kind::Date { v.trim_end_matches("T00:00:00") } else { v };
        format!("<meta:user-defined meta:name=\"{}\"{kind}>{}</meta:user-defined>", escape(&self.name), escape(v))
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
pub fn variables(settings: &Node) -> Vec<Variable> {
    let Some(v) = settings.child("docVars") else { return vec![] };
    v.all_items("docVar").filter_map(|x| Some(Variable::new(x.attr("name")?, x.attr("val").unwrap_or_default())?.of_type(x.attr("type").unwrap_or_default(), x.attr("currency").unwrap_or_default(), x.attr("value").unwrap_or_default()))).take(MAX).collect()
}
/// Whether two names are the same, without looking at the case.
pub fn same(a: &str, b: &str) -> bool {
    a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}
/// The variable with a name.
pub fn find<'a>(v: &'a [Variable], n: &str) -> Option<&'a Variable> {
    v.iter().find(|x| same(&x.name, n))
}

/// Whether a data part says something: Office saves many with all their fields empty.
pub fn has_data(x: &Node) -> bool {
    let mut some = false;
    x.walk(&mut |x| some |= !x.text.trim().is_empty() || x.has_attributes());
    some
}
/// Whether a workbook or a presentation has data of its own in `customXml`. Those of the queries are said apart.
pub fn has_data_parts(q: &mut Package, rels: &Relationships) -> bool {
    let v: Vec<&str> = rels.values().filter(|r| r.kind == "customXml" && !r.external).map(|r| r.target.as_str()).take(200).collect();
    // The changes of a workbook that are kept with it are said apart too.
    let ours = |q: &mut Package, p: &str| memchr::memmem::find(&q.head(p, 400).unwrap_or_default(), b"urn:rustyoffice").is_some();
    v.into_iter().any(|p| !ours(q, p) && q.xml(p).map_or(q.exists(p), |x| !x.is("DataMashup") && !x.is("Sources") && has_data(&x)))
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
    fn changes_in_a_package() {
        let types = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"></Types>";
        let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>";
        let mut q = Package::new(&[("[Content_Types].xml", types), ("_rels/.rels", rels)]);
        let to = |n: &str, k, v: &str| Change { name: n.into(), to: Property::new(n, k, v) };
        // Taking away what is not there makes no part.
        change(&mut q, &[Change { name: "x".into(), to: None }]).unwrap();
        assert!(path(&mut q).is_none());
        change(&mut q, &[to("Cliente", Kind::Text, "A & B"), to("Total", Kind::Number, "2.5")]).unwrap();
        let odd = "<property fmtid=\"x\" pid=\"9\" name=\"Rara\"><vt:vector xmlns:vt=\"v\"/></property></Properties>";
        let x = String::from_utf8(q.part(PART).unwrap()).unwrap().replace("</Properties>", odd);
        q.set(PART, x.into_bytes());
        change(&mut q, &[to("CLIENTE", Kind::YesNo, "true"), Change { name: "Total".into(), to: None }, to("Vence", Kind::Date, "2026-12-24")]).unwrap();
        let mut q = Package::from_bytes(q.write().unwrap()).unwrap();
        let v = read(&mut q);
        assert_eq!(v.iter().map(|p| (p.name.as_str(), p.kind)).collect::<Vec<_>>(), [("CLIENTE", Kind::YesNo), ("Vence", Kind::Date)]);
        let x = String::from_utf8(q.part(PART).unwrap()).unwrap();
        assert!(x.contains("Rara") && x.contains("pid=\"10\"") && !x.contains("Total"), "{x}");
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
        assert_eq!((v.len(), v[0].name.len(), v[0].value.len()), (1, MAX_NAME, MAX_VALUE));
        // A type its value is not of is not one.
        for (kind, value) in [("float", "NaN"), ("float", "1e999"), ("boolean", "x"), ("date", "2026-99-99"), ("time", ""), ("<x>", "1")] {
            assert_eq!(Variable::new("a", value).unwrap().of_type(kind, "EUR", value).typed, None, "{kind} {value}");
        }
    }
}
