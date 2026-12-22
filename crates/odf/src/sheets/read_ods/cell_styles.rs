//! Common ODF `table-cell` styles ("Good", "Heading 1"…) as named cell styles of the XLSX:
//! `cellStyleXfs`, `cellStyles` and the `xfId` of the cell styles based on them.
use ooxml::light_sort::LightSort as _;
use super::{escaped, Ods};

/// No workbook needs more; the rest are read as plain formatting.
const MAX_STYLES: usize = 1000;

/// Excel's built-in ids of the names it knows, so that Excel shows them in its language.
const BUILTIN: &[(&str, u32)] = &[
    ("Note", 10),
    ("Warning Text", 11),
    ("Title", 15),
    ("Heading 1", 16),
    ("Heading 2", 17),
    ("Heading 3", 18),
    ("Heading 4", 19),
    ("Input", 20),
    ("Output", 21),
    ("Calculation", 22),
    ("Total", 25),
    ("Good", 26),
    ("Bad", 27),
    ("Neutral", 28),
    ("Accent1", 29),
    ("Accent2", 33),
    ("Accent3", 37),
];

#[derive(Default)]
pub(super) struct NamedStyles {
    /// ODF name → `xfId`.
    ids: std::collections::HashMap<String, u32>,
    /// `cellStyleXfs` after the default one, and the display names.
    xfs: Vec<String>,
    names: Vec<String>,
}

impl Ods {
    /// The common style a cell style is or is based on; `None` for "Default".
    fn named_parent(&self, name: &str) -> Option<String> {
        let mut n = name.to_string();
        for _ in 0..20 {
            let k = format!("table-cell/{n}");
            if let Some(a) = self.auto.get(&k) {
                n = a.attr("parent-style-name")?.to_string();
            } else {
                return (self.common.contains_key(&k) && n != "Default").then_some(n);
            }
        }
        None
    }
    /// The `xfId` for the cell style `name`: 0, or its named style, which is added the first time.
    pub(super) fn style_id(&mut self, name: &str) -> u32 {
        let Some(n) = self.named_parent(name) else { return 0 };
        if let Some(k) = self.named.ids.get(&n) {
            return *k;
        }
        if self.named.xfs.len() >= MAX_STYLES {
            return 0;
        }
        let k = self.named.xfs.len() as u32 + 1;
        self.named.ids.insert(n.clone(), k);
        self.named.xfs.push(String::new());
        let display = self.common.get(&format!("table-cell/{n}")).and_then(|s| s.attr("display-name")).unwrap_or(&n).to_string();
        self.named.names.push(display);
        // Its own cell style already says `xfId="k"`: the style xf is the same without it.
        let j = self.xf(&n) as usize;
        self.named.xfs[k as usize - 1] = self.x.xfs.get(j).map(|s| s.replace(&format!(" xfId=\"{k}\""), "")).unwrap_or_default();
        k
    }
    /// Also the named styles no cell uses, so that they are not lost.
    pub(super) fn import_named_styles(&mut self) {
        let mut v: Vec<String> = self.common.keys().filter_map(|k| k.strip_prefix("table-cell/").map(String::from)).collect();
        v.light_sort();
        for n in v.into_iter().filter(|n| n != "Default" && !n.starts_with("Excel_Condicional_")) {
            self.style_id(&n);
        }
    }
    pub(super) fn cell_style_xfs_xml(&self) -> String {
        let mut o = format!("<cellStyleXfs count=\"{}\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/>", self.named.xfs.len() + 1);
        self.named.xfs.iter().for_each(|x| o.push_str(x));
        o.push_str("</cellStyleXfs>");
        o
    }
    pub(super) fn cell_styles_xml(&self) -> String {
        let mut o = format!("<cellStyles count=\"{}\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/>", self.named.names.len() + 1);
        for (i, n) in self.named.names.iter().enumerate() {
            let n = if n.eq_ignore_ascii_case("Normal") { "Normal 2" } else { n };
            let b = BUILTIN.iter().find(|b| b.0 == n).map(|b| format!(" builtinId=\"{}\"", b.1)).unwrap_or_default();
            o.push_str(&format!("<cellStyle name=\"{}\" xfId=\"{}\"{b}/>", escaped(n), i + 1));
        }
        o.push_str("</cellStyles>");
        o
    }
}
