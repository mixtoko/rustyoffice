//! The formulas that take something out of the document, or bring something in: from the network, from other
//! workbooks or from other programs. Whoever writes a formula for somebody else asks here first, once it is
//! as the file will have it: before that, the same function can be typed in many ways.
use crate::functions::{tokens, Token};
use crate::{Formula, Sheet, Workbook};

const OUT: [&str; 20] = ["WEBSERVICE", "IMAGE", "RTD", "DDE", "CALL", "REGISTER", "REGISTER.ID", "EXEC", "SQL.REQUEST", "IMPORTDATA", "IMPORTXML", "IMPORTHTML", "IMPORTFEED", "IMPORTRANGE", "IMPORTCSV", "IMPORTTEXT", "STOCKHISTORY", "TRANSLATE", "DETECTLANGUAGE", "COPILOT"];

/// What a formula of the file (without `=`) has to go out with, in capitals.
pub fn reaches(l: &Workbook, f: &str) -> Option<&'static str> {
    reaches_with(f, &|n| l.defined(n))
}
/// `defined` says which names are of the workbook: one can be called `Call`.
fn reaches_with(f: &str, defined: &dyn Fn(&str) -> bool) -> Option<&'static str> {
    // Most formulas have none of it, and looking for it costs less than reading them.
    let up = f.to_ascii_uppercase();
    if !(up.contains(['|']) || up.contains("INDIRECT") || OUT.iter().any(|o| up.contains(o))) {
        return None;
    }
    let v = tokens(f);
    let called = |(i, t): (usize, &Token)| {
        let Token::Ident(n) = t else { return None };
        let alone = v.get(i + 1) != Some(&Token::Op("("));
        // Nor the names of a LET or a LAMBDA, but one that is called as a function would be it once typed again.
        if alone && (n.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("_xlpm.")) || defined(n)) {
            return None;
        }
        // A sheet, or a column of a table: neither of them is a function.
        if n.starts_with('\'') || n.ends_with('!') {
            return None;
        }
        let n = n.split('[').next().unwrap_or_default().to_ascii_uppercase();
        // Whatever is written before the name (`_xlfn.`, `_xleta.`, `ORG.LIBREOFFICE.`, as many times as it is).
        // Without parentheses too: MAP and the like take the name alone.
        OUT.into_iter().find(|o| n.strip_suffix(o).is_some_and(|p| p.is_empty() || p.ends_with('.')))
    };
    if let Some(o) = v.iter().enumerate().find_map(called) {
        return Some(o);
    }
    // `program|'file'!item`, which is DDE.
    if v.contains(&Token::Op("|")) {
        return Some("DDE");
    }
    let at = v.iter().enumerate().filter(|(i, t)| matches!(t, Token::Ident(n) if n.to_ascii_uppercase().ends_with("INDIRECT")) && v.get(i + 1) == Some(&Token::Op("(")));
    at.map(|x| x.0).any(|i| other_book(&v[i + 1..])).then_some("INDIRECT")
}
/// The first function that a formula of the file calls and that does not exist, nor is a name of the workbook, and
/// what it is called in the file if somebody has written it in another language. Other programs would not know it
/// either, but the one of the user could, once the cell is typed again: that of a function that goes out is never
/// good, not even alone or as a name.
pub fn unknown(l: &Workbook, f: &str) -> Option<(String, Option<&'static str>)> {
    let v = tokens(f);
    v.iter().enumerate().find_map(|(i, t)| {
        let Token::Ident(n) = t else { return None };
        if n.starts_with('\'') || n.contains(['!', '[', ':']) {
            return None;
        }
        let up = n.to_uppercase();
        // The arguments of a LAMBDA and the names of a LET, unless they pass for a function that goes out.
        if let Some(r) = up.strip_prefix("_XLPM.") {
            let is = crate::catalog::in_any_language(r).map(|f| f.english).filter(|n| OUT.contains(n));
            return is.filter(|_| v.get(i + 1) == Some(&Token::Op("("))).map(|e| (n.to_string(), Some(e)));
        }
        let mut bare = up.as_str();
        while let Some(r) = ["_XLFN.", "_XLWS.", "_XLETA.", "_XLUDF.", "ORG.LIBREOFFICE.", "ORG.OPENOFFICE.", "COM.MICROSOFT.", "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GET"].iter().find_map(|p| bare.strip_prefix(p)) {
            bare = r;
        }
        if crate::catalog::by_en_name(bare).is_some() || crate::parse::signature(bare).is_some() {
            return None;
        }
        let called = v.get(i + 1) == Some(&Token::Op("("));
        let is = crate::catalog::in_any_language(bare).map(|f| f.english);
        let out = is.is_some_and(|n| OUT.contains(&n));
        (out && (called || !l.defined(n)) || called && !l.defined(n)).then(|| (n.to_string(), is))
    })
}
/// Whether the texts of an INDIRECT, from its parenthesis on, name another workbook.
fn other_book(v: &[Token]) -> bool {
    let (mut open, mut said) = (0, String::new());
    for t in v {
        match t {
            Token::Op("(") => open += 1,
            Token::Op(")") => open -= 1,
            Token::Str(s) => said.push_str(&s[1..s.len().max(2) - 1]),
            _ => {}
        }
        if open == 0 {
            break;
        }
    }
    let low = said.to_ascii_lowercase();
    // `[book]sheet!A1`; the columns of a table have brackets and nothing after them.
    let book = low.find('[').and_then(|i| low[i..].find(']').map(|j| i + j)).is_some_and(|i| low[i..].contains('!'));
    book || ["://", "file:", r"\\", "'#", "#$"].iter().any(|x| low.contains(x))
}
impl Sheet {
    fn outward(&self, l: &Workbook) -> usize {
        let reaches = |f: &str| reaches(l, f);
        // Those that share a formula all have the same functions.
        let shared: std::collections::HashSet<u32> = self.bases.iter().filter(|b| reaches(&b.1 .2).is_some()).map(|b| *b.0).collect();
        let cells = self.formulas.iter().filter(|(_, _, x)| match x {
            Formula::Own(t) => reaches(t).is_some(),
            Formula::Shared(on) => shared.contains(on),
        });
        let rules = self.conditional.iter().flat_map(|c| c.def.formulas.iter().chain(c.def.limits.iter().map(|l| &l.value)));
        cells.count() + rules.chain(self.validations.iter().flat_map(|v| [&v.f1, &v.f2])).filter(|f| reaches(f).is_some()).count()
    }
}
/// How many formulas of a workbook go out: of its cells, names, validations and conditional formats.
pub fn count(l: &Workbook) -> usize {
    l.sheets.iter().map(|h| h.outward(l)).sum::<usize>() + l.names.iter().filter(|n| reaches(l, &n.formula).is_some()).count()
}

/// Whether a program that opens a CSV could take this text of a cell, or a piece of it if it cuts the lines
/// somewhere else, for a formula that does something. One of a telephone, a dash, a handle or a sum of letters that
/// calls nothing does not.
pub fn like_formula(t: &str) -> bool {
    let starts = std::iter::once(0).chain(t.match_indices([';', ',', '\t', '|', '\n', '\r']).map(|(i, s)| i + s.len()));
    starts.map(|i| &t[i..]).any(|t| {
        // The bar cuts and also calls: `=program|topic`.
        let t = t.split([';', ',', '\t', '\n', '\r']).next().unwrap_or_default();
        // Also what is not seen: the mark of the start of a file goes away when it is opened.
        let unseen = |c: char| matches!(c, '\u{feff}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{ad}');
        let t = t.trim_start_matches(|c: char| c.is_whitespace() || c.is_control() || c == '"' || unseen(c));
        let calls = |v: &[char]| t.contains(v);
        match t.chars().next() {
            Some('=' | '＝') => calls(&['|', '!', '(']) || t.contains(char::is_alphabetic),
            Some('+' | '-' | '@' | '＋' | '－' | '＠') => calls(&['|', '!', '(']) && t.contains(char::is_alphabetic),
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_out() {
        for f in [
            "WEBSERVICE(\"http://a/\"&A1)", "1+webservice (A1)", "_xlfn.WEBSERVICE(A1)", "_xlpm.WEBSERVICE(A1)", "_xlfn._xlws.WEBSERVICE(A1)", "_xlfn._xlfn.WEBSERVICE(A1)",
            "ORG.LIBREOFFICE.WEBSERVICE(A1)", "_xlfn.ORG.OPENOFFICE.WEBSERVICE(A1)", "COM.MICROSOFT.WEBSERVICE(A1)", "MAP(A1:A2,_xleta.WEBSERVICE)", "MAP(A1:A2,WEBSERVICE)",
            "'x\"y'!A1&WEBSERVICE(A1)", "\"\"&WEBSERVICE(A1)&\"\"", "IF(1,RTD(\"a\",\"b\"))", "CALL(\"a\",\"b\")", "REGISTER.ID(\"a\",\"b\")", "_xlfn.IMAGE(A1)", "DDE(\"a\",\"b\")", "cmd|'/C x'!A0",
            "IMPORTDATA(A1)", "IMPORTXML(A1,B1)", "IMPORTHTML(A1,B1,1)", "IMPORTFEED(A1)", "IMPORTRANGE(A1,B1)", "_xlfn.IMPORTCSV(A1)", "_xlfn._xlws.IMPORTTEXT(A1)", "_xlfn.COPILOT(A1)", "_xlfn.TRANSLATE(A1)", "_xlfn.STOCKHISTORY(A1)", "Call(1)",
            "INDIRECT(\"'file:///etc/x'#$Sheet1.A1\")", "INDIRECT(\"[a.xlsx]S!A1\")", "INDIRECT(\"'\\\\h\\s\\[\"&A1&\".xlsx]S'!A1\")", "SUM(indirect(\"http://h/a.ods\"))",
        ] {
            assert!(reaches_with(f, &|_| false).is_some(), "{f}");
        }
        for f in ["SUM(A1:A3)", "\"WEBSERVICE(\"&A1", "MYIMAGE(1)", "Image!A1+1", "'WEBSERVICE'!A1", "Table1[Image]", "INDIRECT(\"Table1[Col]\")", "INDIRECT(\"A\"&B1)", "INDIRECT(\"S!A1\")&\"[x]!\"", "HYPERLINK(\"http://a/\",\"b\")", "", "Call*2", "_xlfn.LET(_xlpm.image,A2,_xlpm.image*2)"] {
            assert_eq!(reaches_with(f, &|n| n.eq_ignore_ascii_case("Call")), None, "{f}");
        }
    }
    #[test]
    fn functions_that_do_not_exist() {
        let l = crate::csv::read("a,1\n".into(), "a".into());
        for (f, is) in [
            ("SERVICIOWEB(A1)", Some("WEBSERVICE")), ("1+webdienst(A1)", Some("WEBSERVICE")), ("_xlpm.SERVICIOWEB(A1)", Some("WEBSERVICE")), ("_xlfn.USŁ.INTER(A1)", Some("WEBSERVICE")), ("MAP(A1:A2,SERVICIOWEB)", Some("WEBSERVICE")),
            ("SUMA(A1:A2)", Some("SUM")), ("SOMMA(A1)", Some("SUM")), ("SUMM(A1)", None), ("_xlfn.NOTHING(A1)", None), ("ORG.LIBREOFFICE.NOTHING(1)", None),
        ] {
            assert_eq!(unknown(&l, f).unwrap_or_else(|| panic!("{f}")).1, is, "{f}");
        }
        for f in ["SUM(A1:A2)*(1+2)", "_xlfn.STDEV.S(A1:A2)", "_xlfn.LET(_xlpm.x,1,_xlpm.x+1)", "_xlfn.LET(_xlpm.f,1,_xlpm.f(1))", "_xlfn.LET(_xlpm.image,1,_xlpm.image+1)", "_xlfn._xlws.SORT(A1:A2)", "Total+1", "'SUMA'!A1", "\"SUMA(1)\"", "MAP(A1:A2,_xleta.LEN)", "A1"] {
            assert_eq!(unknown(&l, f), None, "{f}");
        }
    }
    #[test]
    fn texts_that_a_csv_would_make_formulas() {
        for t in ["=WEBSERVICE(A1)", " =a1", "\t@SUM(1)", "+cmd|'/C calc'!A0", "-1+f(2)", "=1|2", "x;=a1", "x,=cmd|'/C calc'!A0", "x\n=b", "x\ty\t@f(1)", "a|=b", "x;\"=b", "\u{feff}=cmd|'/C calc'!A0", "\u{200b}\u{feff}=a1"] {
            assert!(like_formula(t), "{t}");
        }
        for t in ["-3", "+1.5e3", "-", "+34 600 123 456", "a=b", "", "'=A1", "- buy milk", "@ana", "+1 (600) 12", "eggs, - milk; +2", "x;-3"] {
            assert!(!like_formula(t), "{t}");
        }
    }
}
