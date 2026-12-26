//! Common ODF `table-cell` styles ("Good", "Heading 1"…) as named cell styles of the XLSX:
//! `cellStyleXfs`, `cellStyles` and the `xfId` of the cell styles based on them.
use ooxml::light_sort::LightSort as _;
use super::super::PARTS;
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
    /// The one that each of them is based on, but for the default one.
    parents: Vec<Option<String>>,
}

/// The format of a percentage or an amount of money, by how it is seen: «12,50 %», «-1.234,50 €» or «$3.00».
fn shown_format(text: &str) -> Option<String> {
    let t = text.trim();
    let ends = (t.chars().next()?, t.chars().next_back()?);
    let money = |c: char| Some(match c {
        '€' => "[$€-C0A]",
        '$' => "[$$-409]",
        '£' => "[$£-809]",
        '¥' => "[$¥-411]",
        _ => return None,
    });
    let t = t.trim_start_matches('-');
    let (before, after) = (t.chars().next().and_then(money), money(ends.1));
    if ends.1 != '%' && before.is_none() && after.is_none() {
        return None;
    }
    let number = t.trim_matches(|c: char| money(c).is_some() || matches!(c, '%' | ' ' | '\u{a0}' | '\u{202f}'));
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ' ' | '\'' | '\u{a0}' | '\u{202f}')) {
        return None;
    }
    // One or two digits after the last mark are decimals; three, a thousand.
    let decimals = number.rfind(['.', ',']).map_or(0, |i| number.len() - i - 1);
    let decimals = if decimals == 3 && before.or(after).is_some() || decimals > 15 { 0 } else { decimals };
    let zeros = if decimals > 0 { format!(".{}", "0".repeat(decimals)) } else { String::new() };
    let space = t.chars().find(|c| matches!(c, ' ' | '\u{a0}' | '\u{202f}'));
    Some(match (before, after) {
        (Some(m), _) => format!("{m}#,##0{zeros}"),
        (_, Some(m)) => format!("#,##0{zeros}{}{m}", space.map(String::from).unwrap_or_default()),
        _ => format!("0{zeros}{}%", space.map(|s| format!("\"{s}\"")).unwrap_or_default()),
    })
}

/// The format of a date or a time, if one of the usual ones shows `value` as `text`.
fn shown_date(text: &str, value: &str, date1904: bool) -> Option<String> {
    const DATES: [&str; 11] = ["DD/MM/YYYY", "DD/MM/YY", "D/M/YYYY", "D/M/YY", "MM/DD/YYYY", "MM/DD/YY", "M/D/YYYY", "YYYY-MM-DD", "DD-MM-YYYY", "DD.MM.YYYY", "DD.MM.YY"];
    const TIMES: [&str; 3] = ["HH:MM", "HH:MM:SS", "[HH]:MM:SS"];
    let t = text.trim();
    let marks = t.bytes().skip(1).filter(|b| matches!(b, b'/' | b'-' | b'.' | b':')).count();
    if t.len() > 20 || marks == 0 || marks == 1 && !t.contains(':') || !t.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'/' | b'-' | b'.' | b':' | b' ')) {
        return None;
    }
    let v = value.parse::<f64>().ok().filter(|v| *v >= 0.)?;
    // Only those with the same marks are tried: there may be hundreds of thousands of cells.
    fn marks_of(s: &str) -> impl Iterator<Item = u8> + '_ {
        s.bytes().filter(|b| matches!(b, b'/' | b'-' | b'.' | b':'))
    }
    let same = |code: &str| ooxml::format::format_value(v, code, date1904).text == t;
    let Some((day, hour)) = t.split_once(' ') else {
        return DATES.iter().chain(&TIMES).find(|c| marks_of(c).eq(marks_of(t)) && same(c)).map(|c| c.to_string());
    };
    DATES.iter().filter(|c| marks_of(c).eq(marks_of(day))).flat_map(|d| TIMES[..2].iter().filter(|h| marks_of(h).eq(marks_of(hour))).map(move |h| format!("{d} {h}"))).find(|c| same(c))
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
    /// The cell format `xf` for a formula worth `value` that shows `text`: without a number format of its own,
    /// LibreOffice shows it with that of the cells it reads, and saves only the text.
    pub(super) fn inherited(&mut self, xf: u32, text: &str, value: &str) -> u32 {
        const GENERAL: &str = "<xf numFmtId=\"0\"";
        let Some(code) = shown_format(text).or_else(|| shown_date(text, value, self.date1904)) else { return xf };
        let Some(rest) = self.x.xfs.get(xf as usize).and_then(|x| x.strip_prefix(GENERAL)).map(String::from) else { return xf };
        let id = self.x.format(&code);
        self.x.intern(b'x', format!("<xf numFmtId=\"{id}\" applyNumberFormat=\"1\"{rest}"))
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
        let named = |n: &str| self.common.get(&format!("table-cell/{n}"));
        let on = named(&n).and_then(|s| s.attr("parent-style-name")).filter(|p| *p != "Default");
        let on = on.and_then(|p| Some(named(p)?.attr("display-name").unwrap_or(p).to_string()));
        self.named.names.push(display);
        self.named.parents.push(on);
        // Its own cell style already says `xfId="k"`: the style xf is the same without it.
        let j = self.xf(&n) as usize;
        let mut xf = self.x.xfs.get(j).map(|s| s.replace(&format!(" xfId=\"{k}\""), "")).unwrap_or_default();
        // What it does not say, it does not change in the cells it is applied to.
        let end = xf.find(" quotePrefix=").into_iter().chain(xf.find("/>")).chain(xf.find('>')).min();
        if let Some(at) = end {
            let no: String = PARTS.iter().zip(self.said_parts(&n)).filter(|(p, on)| !on && !xf[..at].contains(p.0)).map(|(p, _)| format!(" {}=\"0\"", p.0)).collect();
            xf.insert_str(at, &no);
        }
        self.named.xfs[k as usize - 1] = xf;
        k
    }
    /// Which parts of the format of a cell a common style says, by itself or by those it is based on.
    fn said_parts(&self, name: &str) -> [bool; 6] {
        let mut on = [false; 6];
        let mut next = Some(name);
        for _ in 0..20 {
            let Some(s) = next.filter(|n| *n != "Default").and_then(|n| self.common.get(&format!("table-cell/{n}"))) else { break };
            if let Some(told) = s.attr("ro:parts") {
                let told: Vec<&str> = told.split_whitespace().collect();
                PARTS.iter().zip(&mut on).for_each(|(p, on)| *on |= told.contains(&p.1));
                break;
            }
            on[0] |= s.attr("data-style-name").is_some();
            for p in &s.children {
                for (k, _) in p.attributes() {
                    let k = k.rsplit(':').next().unwrap_or(k);
                    on[1] |= p.is("text-properties");
                    on[2] |= k.starts_with("background");
                    on[3] |= k.starts_with("border") || k.starts_with("diagonal");
                    on[4] |= p.is("paragraph-properties") || ["vertical-align", "wrap-option", "rotation-angle", "shrink-to-fit", "direction", "text-align-source"].contains(&k);
                    on[5] |= k == "cell-protect";
                }
            }
            next = s.attr("parent-style-name");
        }
        on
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
            // It is based on another one.
            let on = self.named.parents[i].as_deref().map(|p| format!(" ro:parent=\"{}\"", escaped(p))).unwrap_or_default();
            o.push_str(&format!("<cellStyle name=\"{}\" xfId=\"{}\"{b}{on}/>", escaped(n), i + 1));
        }
        o.push_str("</cellStyles>");
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_by_what_is_seen() {
        for (t, code) in [
            ("395,10 €", "#,##0.00 [$€-C0A]"), ("-1.234,50 €", "#,##0.00 [$€-C0A]"), ("1.234 €", "#,##0 [$€-C0A]"), ("€3.00", "[$€-C0A]#,##0.00"), ("-$1,234.50", "[$$-409]#,##0.00"),
            ("12%", "0%"), ("4638212,97\u{a0}%", "0.00\"\u{a0}\"%"), ("3.8%", "0.0%"),
        ] {
            assert_eq!(shown_format(t).as_deref(), Some(code), "{t}");
        }
        for t in ["", "395,1", "€", "%", "1,2E+05", "a 3 €", "12:30", "1/2/26", "hola %"] {
            assert_eq!(shown_format(t), None, "{t}");
        }
        for (t, v, code) in [("18/01/2026", "46040", Some("DD/MM/YYYY")), ("01/18/26", "46040", Some("MM/DD/YY")), ("18/01/26 12:00", "46040.5", Some("DD/MM/YY HH:MM")), ("12:30:00", "0.520833333333333", Some("HH:MM:SS")), ("18/01/2026", "3", None), ("-1.5", "-1.5", None), ("1.234.567", "1234567", None)] {
            assert_eq!(shown_date(t, v, false).as_deref(), code, "{t}");
        }
    }
}
