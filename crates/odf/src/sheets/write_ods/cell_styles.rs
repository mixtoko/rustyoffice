//! Named cell styles of the XLSX (`cellStyles`) as common ODF `table-cell` styles, the parents of
//! the automatic styles of their cells.
use super::{escaped, numbers, Xf, Xlsx};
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
    /// `xfId` → position in `list`.
    by_id: std::collections::HashMap<u32, usize>,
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
    }
}

impl Xlsx {
    pub(super) fn read_cell_styles(&mut self, n: &Node) {
        let xfs: Vec<&Node> = n.child("cellStyleXfs").iter().flat_map(|x| x.all_items("xf")).take(MAX_STYLES).collect();
        let mut taken: Vec<String> = vec!["Default".into()];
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
        }
    }
    /// The parent of the automatic style of a cell: its named style, or "Default".
    pub(super) fn parent_style(&self, x: &Xf) -> &str {
        self.named.by_id.get(&x.style).map_or("Default", |i| &self.named.list[*i].1)
    }
    /// The common styles, for `styles.xml`.
    pub(super) fn named_styles_xml(&mut self) -> String {
        let mut o = String::new();
        let base = self.fonts.first().cloned();
        for i in 0..self.named.list.len() {
            let (name, odf, x) = self.named.list[i].clone();
            let data = self.code(x.format).filter(|_| x.format != 0).and_then(|c| {
                let n = format!("N{}S{i}", x.format);
                o.push_str(&numbers::style(&n, &c)?);
                Some(n)
            });
            o.push_str(&format!("<style:style style:name=\"{odf}\" style:display-name=\"{}\" style:family=\"table-cell\" style:parent-style-name=\"Default\"", escaped(&name)));
            if let Some(d) = data {
                o.push_str(&format!(" style:data-style-name=\"{d}\""));
            }
            o.push('>');
            let fill = self.fills.get(x.fill).copied().flatten();
            let (c, p) = self.cell_props(fill, self.borders.get(x.border), x.align.as_ref(), x.protect.as_ref());
            if !c.is_empty() {
                o.push_str(&format!("<style:table-cell-properties{c}/>"));
            }
            if !p.is_empty() {
                o.push_str(&format!("<style:paragraph-properties{p}/>"));
            }
            let f = self.fonts.get(x.font).cloned().unwrap_or_default();
            let t = Self::text_props(&f, base.as_ref());
            if !t.is_empty() {
                o.push_str(&format!("<style:text-properties{t}/>"));
            }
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
