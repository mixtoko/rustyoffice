//! Named cell styles of the XLSX (`cellStyles`) as common ODF `table-cell` styles, the parents of
//! the automatic styles of their cells.
use super::{escaped, Xf, Xlsx};
use ooxml::xml::Node;

/// No workbook needs more; the rest are left out.
const MAX_STYLES: usize = 2000;

/// An ODF style name is an NCName: what it cannot have goes as `_xx_` (hexadecimal), as
/// LibreOffice does (`Heading 1` → `Heading_20_1`).
pub(crate) fn encode(name: &str) -> String {
    let mut o = String::new();
    for (i, c) in name.chars().enumerate() {
        let ok = c.is_alphanumeric() || c == '_' || i > 0 && matches!(c, '-' | '.');
        if ok && !(i == 0 && c.is_ascii_digit()) {
            o.push(c);
        } else {
            o.push_str(&format!("_{:x}_", c as u32));
        }
    }
    o
}

/// Named styles read from `styles.xml`.
#[derive(Default)]
pub(super) struct NamedStyles {
    /// Display name, ODF name and format, in workbook order.
    list: Vec<(String, String, Xf)>,
    /// Which parts of a format each one gives to its cells, for `ro:parts`.
    parts: Vec<String>,
    /// `xfId` → position in `list`.
    by_id: std::collections::HashMap<u32, usize>,
    /// The one that each of them is based on.
    parents: Vec<Option<usize>>,
}
impl NamedStyles {
    pub(super) fn formats(&self) -> impl Iterator<Item = &Xf> {
        self.list.iter().map(|x| &x.2)
    }
    pub(super) fn format(&self, k: usize) -> u32 {
        self.list[k].2.format
    }
    /// The named style of a cell format.
    pub(super) fn at(&self, x: &Xf) -> Option<usize> {
        self.by_id.get(&x.style).copied()
    }
}

pub(super) fn read_xf(x: &Node) -> Xf {
    Xf {
        format: x.num("numFmtId").unwrap_or(0),
        font: x.num("fontId").unwrap_or(0),
        fill: x.num("fillId").unwrap_or(0),
        border: x.num("borderId").unwrap_or(0),
        align: x.child("alignment").cloned(),
        protect: x.child("protection").cloned(),
        style: 0,
        plain: None,
        kept: super::super::cell_kept::Looks::from_xlsx(x),
        checkbox: false,
        quoted: matches!(x.attr("quotePrefix"), Some("1" | "true")),
    }
}

impl Xlsx {
    pub(super) fn read_cell_styles(&mut self, n: &Node) {
        let xfs: Vec<&Node> = n.child("cellStyleXfs").iter().flat_map(|x| x.all_items("xf")).take(MAX_STYLES).collect();
        let mut taken: Vec<String> = vec!["Default".into()];
        let mut parents: Vec<Option<String>> = vec![];
        for s in n.child("cellStyles").iter().flat_map(|x| x.all_items("cellStyle")).take(MAX_STYLES) {
            let (Some(name), Some(k)) = (s.attr("name"), s.num::<u32>("xfId")) else { continue };
            // The default style is the ODF "Default".
            if k == 0 || s.num::<u32>("builtinId") == Some(0) || name.is_empty() || self.named.by_id.contains_key(&k) {
                continue;
            }
            let Some(x) = xfs.get(k as usize) else { continue };
            let mut odf = encode(name);
            while taken.iter().any(|t| t.eq_ignore_ascii_case(&odf)) {
                odf.push('_');
            }
            taken.push(odf.clone());
            self.named.by_id.insert(k, self.named.list.len());
            self.named.list.push((name.to_string(), odf, read_xf(x)));
            let has = super::super::PARTS.iter().filter(|p| !matches!(x.attr(p.0), Some("0" | "false"))).map(|p| p.1);
            self.named.parts.push(has.collect::<Vec<_>>().join(" "));
            parents.push(s.plain_attr("ro:parent").map(String::from));
        }
        // Those that go round and round are based on the default one.
        let place: std::collections::HashMap<&str, usize> = self.named.list.iter().enumerate().map(|(i, x)| (x.0.as_str(), i)).collect();
        let up: Vec<Option<usize>> = parents.iter().map(|p| place.get(p.as_deref()?).copied()).collect();
        let ends = |i: usize| std::iter::successors(Some(i), |k| up[*k]).nth(20).is_none();
        self.named.parents = (0..up.len()).map(|i| up[i].filter(|_| ends(i))).collect();
    }
    /// The parent of the automatic style of a cell: its named style, or "Default".
    pub(super) fn parent_style(&self, x: &Xf) -> &str {
        self.named.by_id.get(&x.style).map_or("Default", |i| &self.named.list[*i].1)
    }
    /// The style that the rule with that format had in LibreOffice, if it is still there and the format is as it was.
    pub(super) fn named_of_dxf(&self, i: usize) -> Option<&str> {
        let d = self.dxfs.get(i)?;
        let (stamp, name) = d.plain_attr("ro:style")?.split_once(' ')?;
        let s = self.named.list.iter().find(|s| s.0 == name)?;
        (super::super::cell_kept::stamp(d) == stamp).then_some(s.1.as_str())
    }
    /// The common styles, for `styles.xml`.
    pub(super) fn named_styles_xml(&mut self) -> String {
        let mut o = String::new();
        for i in 0..self.named.list.len() {
            let (name, odf, x) = self.named.list[i].clone();
            let on = self.named.parents[i];
            let n = format!("N{}S{i}", x.format);
            let code = self.data_xml(&n, x.format).filter(|_| x.format != 0);
            let code = code.or_else(|| on.filter(|k| self.named.format(*k) != 0).map(|_| format!("<number:number-style style:name=\"{n}\"><number:number number:min-integer-digits=\"1\"/></number:number-style>")));
            let data = code.map(|c| {
                o.push_str(&c);
                n
            });
            o.push_str(&format!("<style:style style:name=\"{odf}\" style:display-name=\"{}\" style:family=\"table-cell\" style:parent-style-name=\"{}\"", escaped(&name), on.map_or("Default", |k| &self.named.list[k].1)));
            o.push_str(&format!(" ro:parts=\"{}\"", self.named.parts[i]));
            if let Some(d) = data {
                o.push_str(&format!(" style:data-style-name=\"{d}\""));
            }
            o.push('>');
            o.push_str(&super::super::cell_kept::xml(&self.looks_on(&x, on)));
            o.push_str("</style:style>");
        }
        o
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn encodes_names() {
        assert_eq!(super::encode("Heading 1"), "Heading_20_1");
        assert_eq!(super::encode("Good"), "Good");
        assert_eq!(super::encode("1st"), "_31_st");
    }
}
