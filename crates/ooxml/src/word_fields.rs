//! Word field instructions shared by the document model and the ODF translation: index entries
//! (`XE`), merge fields and table formulas (`=SUM(ABOVE)`).

/// `w:tag` of the content controls that hold the placeholders of a template (ODF's
/// `text:placeholder`): what they say is for whoever fills the document in, and is not printed.
pub const PLACEHOLDER_TAG: &str = "rustyoffice.placeholder";
/// The text of a `MACROBUTTON Macro Text to show`, the usual "click here" of Word's templates: it
/// is in the instruction, and the field has no result.
pub fn button_text(instr: &str) -> Option<String> {
    let (name, rest) = instr.trim_start().split_once(char::is_whitespace)?;
    let (_, text) = rest.trim_start().split_once(char::is_whitespace)?;
    (name.eq_ignore_ascii_case("MACROBUTTON") && !text.trim().is_empty()).then(|| text.trim().to_string())
}
/// Main entry and sub-entry of an `XE` instruction (`XE "Fruit:Apple"`); `\:` is a literal colon.
pub fn parse_xe(instr: &str) -> Option<(String, String)> {
    let v = xe_levels(instr)?;
    Some((v[0].clone(), clean(&v[1..].join(", "))))
}
/// The levels of the entry an `XE` marks, the first one always with something.
pub fn xe_levels(instr: &str) -> Option<Vec<String>> {
    let t = instr.trim_start();
    let (name, rest) = t.split_at(t.find(char::is_whitespace).unwrap_or(t.len()));
    if !name.eq_ignore_ascii_case("XE") {
        return None;
    }
    let rest = rest.trim_start();
    let body = match rest.strip_prefix('"').or_else(|| rest.strip_prefix('“')) {
        Some(r) => {
            // Up to the closing quote that is not escaped.
            let mut out = String::new();
            let mut it = r.chars();
            while let Some(c) = it.next() {
                match c {
                    '\\' => match it.next() {
                        Some('"') => out.push('"'),
                        Some(':') => out.push_str("\\:"),
                        Some(x) => {
                            out.push('\\');
                            out.push(x);
                        }
                        None => {}
                    },
                    '"' | '”' => break,
                    _ => out.push(c),
                }
            }
            out
        }
        None => rest.split_whitespace().next()?.to_string(),
    };
    let mut levels = vec![String::new()];
    let mut it = body.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' && it.peek() == Some(&':') {
            it.next();
            levels.last_mut()?.push(':');
        } else if c == ':' {
            levels.push(String::new());
        } else {
            levels.last_mut()?.push(c);
        }
    }
    let mut levels: Vec<String> = levels.iter().map(|l| clean(l)).collect();
    if levels[0].is_empty() {
        return None;
    }
    levels.retain(|l| !l.is_empty());
    Some(levels)
}
pub fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(250).collect()
}
/// The `XE` instruction of an entry.
pub fn xe_instruction(main: &str, sub: &str) -> String {
    xe_of(&[main, sub])
}
pub fn xe_of(levels: &[&str]) -> String {
    let esc = |s: &&str| clean(s).replace('"', "").replace(':', "\\:");
    format!("XE \"{}\"", levels.iter().map(esc).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(":"))
}

/// Whether an `XE` marks the main place of its entry, which Word has in bold.
pub fn xe_is_main(instr: &str) -> bool {
    words(instr).iter().skip(2).any(|w| w.eq_ignore_ascii_case("\\b"))
}
/// What else an `XE` says of its entry: its number in italics, the pages of a bookmark, a text instead of the
/// number, the index it is of and how it is read. As it goes at the end of the instruction.
pub fn xe_more(instr: &str) -> String {
    let w = words(instr);
    let mut o = String::new();
    let mut k = 2;
    while let Some(x) = w.get(k) {
        k += 1;
        let x = x.to_ascii_lowercase();
        if x == "\\i" && !o.contains(" \\i") {
            o.push_str(" \\i");
        } else if matches!(x.as_str(), "\\r" | "\\t" | "\\f" | "\\y") {
            let Some(v) = w.get(k).filter(|v| !v.starts_with('\\')) else { continue };
            k += 1;
            let v: String = v.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\')).take(200).collect();
            if !v.trim().is_empty() && !o.contains(&format!(" {x} ")) {
                o.push_str(&format!(" {x} \"{v}\""));
            }
        }
    }
    o
}
/// The entry of an index that a `TC` marks: its text, its level and what the index is called, if it is not the table of contents.
pub fn parse_tc(instr: &str) -> Option<(String, u8, Option<String>)> {
    let w = words(instr);
    let text = clean(w.get(1).filter(|_| w[0].eq_ignore_ascii_case("TC"))?);
    let after = |k: &str| w.iter().skip(2).position(|x| x.eq_ignore_ascii_case(k)).and_then(|i| w.get(i + 3));
    let level = after("\\l").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).clamp(1, 9);
    let name = after("\\f").map(|n| clean(n)).filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("C"));
    (!text.is_empty()).then_some((text, level, name))
}
/// The `TC` entries that a `TOC` lists besides its headings (`\\f` and `\\l`).
#[derive(Clone, Debug, PartialEq)]
pub struct TocMarks {
    /// The letter they are marked with. Without one it is `C`, the one of the table of contents.
    pub name: Option<String>,
    pub levels: [u8; 2],
}
impl TocMarks {
    pub fn read(toc: &str) -> Option<TocMarks> {
        let w = words(toc);
        let after = |k: &str| w.iter().position(|x| x.eq_ignore_ascii_case(k)).map(|i| w.get(i + 1).filter(|x| !x.starts_with('\\')));
        let name = after("\\f")?.map(|n| clean(n)).filter(|n| !n.is_empty() && !n.eq_ignore_ascii_case("C"));
        let level = |n: &str| n.trim().parse::<u8>().ok().map(|n| n.clamp(1, 9));
        let levels = after("\\l").flatten().and_then(|r| r.split_once('-')).and_then(|(a, b)| Some([level(a)?, level(b)?]));
        Some(TocMarks { name, levels: levels.unwrap_or([1, 9]) })
    }
    /// What goes in the instruction of the `TOC`, after a space.
    pub fn switches(&self) -> String {
        let name = self.name.as_ref().map_or(String::new(), |n| format!(" \"{}\"", n.replace('\\', "\\\\").replace('"', "\\\"")));
        let levels = if self.levels == [1, 9] { String::new() } else { format!(" \\l \"{}-{}\"", self.levels[0], self.levels[1]) };
        format!(" \\f{name}{levels}")
    }
    pub fn lists(&self, level: u8, name: Option<&str>) -> bool {
        (self.levels[0]..=self.levels[1]).contains(&level) && self.name.as_deref().unwrap_or("C").eq_ignore_ascii_case(name.unwrap_or("C"))
    }
}
/// The levels of headings that a `TOC` lists: none if it only says other things to list.
pub fn toc_levels(toc: &str) -> u8 {
    let w = words(toc);
    let has = |k: &str| w.iter().any(|x| x.eq_ignore_ascii_case(k));
    let said = w.iter().position(|x| x.eq_ignore_ascii_case("\\o")).and_then(|i| w.get(i + 1)).and_then(|r| r.rsplit('-').next()?.trim().parse::<u8>().ok());
    match said {
        Some(n) => n.clamp(1, 9),
        None if has("\\o") || has("\\u") => 9,
        None if has("\\f") || has("\\t") => 0,
        None => 3,
    }
}

pub fn tc_instruction(text: &str, level: u8, name: Option<&str>) -> String {
    let quoted = |s: &str| format!("\"{}\"", clean(s).replace('\\', "\\\\").replace('"', "\\\""));
    format!("TC {}{} \\l {level}", quoted(text), name.map_or(String::new(), |n| format!(" \\f {}", quoted(n))))
}

/// `\\* ROMAN` and the like, for the format of a page number.
pub fn number_switch(instr: &str) -> Option<&'static str> {
    let w = words(instr);
    w.windows(2).filter(|p| p[0] == "\\*").find_map(|p| match p[1].as_str() {
        "ROMAN" => Some("upperRoman"),
        "roman" => Some("lowerRoman"),
        "ALPHABETIC" => Some("upperLetter"),
        "alphabetic" => Some("lowerLetter"),
        x if x.eq_ignore_ascii_case("arabic") => Some("decimal"),
        x if x.eq_ignore_ascii_case("ordinal") => Some("ordinal"),
        x if x.eq_ignore_ascii_case("cardtext") => Some("cardinalText"),
        x if x.eq_ignore_ascii_case("ordtext") => Some("ordinalText"),
        _ => None,
    })
}
/// `PAGE` or `NUMPAGES` with a format of its own.
pub fn page_instruction(name: &str, format: &str) -> String {
    let s = match format {
        "upperRoman" => "ROMAN",
        "lowerRoman" => "roman",
        "upperLetter" => "ALPHABETIC",
        "lowerLetter" => "alphabetic",
        "ordinal" => "Ordinal",
        "cardinalText" => "CardText",
        "ordinalText" => "OrdText",
        _ => "Arabic",
    };
    format!(" {name} \\* {s} ")
}
/// Words of some field instructions: quotes group and `\"` is a quote.
pub fn words(s: &str) -> Vec<String> {
    words_up_to(s, 40)
}
/// The same, with as many as `most` and one.
pub fn words_up_to(s: &str, most: usize) -> Vec<String> {
    let mut v = vec![];
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        if x.is_whitespace() {
            continue;
        }
        let mut p = String::new();
        if x == '"' {
            while let Some(y) = c.next() {
                match y {
                    '\\' if matches!(c.peek(), Some('"' | '\\')) => p.extend(c.next()),
                    '"' => break,
                    y => p.push(y),
                }
            }
        } else {
            p.push(x);
            while let Some(y) = c.peek().copied().filter(|y| !y.is_whitespace() && *y != '"') {
                p.push(y);
                c.next();
            }
        }
        v.push(p);
        if v.len() > most {
            break;
        }
    }
    v
}
/// The Word field that stands for one that only OpenDocument has (`odf`, `odf_fields`): its element and,
/// quoted, its attributes.
pub const ODF_FIELD: &str = "RustyOffice.OdfField";
/// Words of the longest of them.
pub const ODF_WORDS: usize = 300;
/// The one that says what the field has and nobody sees.
pub const ODF_UNSEEN: &str = "ro:text";
/// The instruction of an OpenDocument field.
pub fn odf_field(element: &str, attrs: impl Iterator<Item = (String, String)>) -> String {
    let mut o = format!(" ADDIN {ODF_FIELD} \"{element}\"");
    for (k, v) in attrs {
        // The marks of a field inside another are not to be found here.
        let v: String = v.chars().filter(|c| !c.is_control()).collect();
        o += &format!(" \"{k}={}\"", v.replace('\\', "\\\\").replace('"', "\\\""));
    }
    o + " "
}
/// What a field has and nobody sees: those of the sender, their data (a telephone, an address), and a
/// hidden text, that text.
fn unseen(element: &str, attrs: &[(String, String)]) -> Option<&'static str> {
    let has = |k: &str| attrs.iter().any(|a| a.0 == k);
    let shown = attrs.iter().any(|a| a.0 == "text:is-hidden" && a.1 == "false");
    match element {
        e if e.starts_with("text:sender-") => Some(ODF_UNSEEN),
        "text:hidden-text" if !shown => Some("text:string-value"),
        _ => None,
    }
    .filter(|k| has(k))
}
/// The instruction without what nobody sees, if it has something, for a file that goes to others.
pub fn without_unseen(instr: &str) -> Option<String> {
    if !instr.contains(ODF_FIELD) {
        return None;
    }
    let v = words_up_to(instr, ODF_WORDS);
    let element = v.get(2)?;
    let mut all: Vec<_> = v.iter().skip(3).filter_map(|x| x.split_once('=')).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let k = unseen(element, &all)?;
    all.retain(|a| a.0 != k);
    Some(odf_field(element, all.into_iter()))
}
/// Instructions for a new merge field, as Word writes them.
pub fn merge_instruction(name: &str) -> String {
    if name.chars().any(|c| c.is_whitespace() || c == '"' || c == '\\') {
        format!(" MERGEFIELD \"{}\" ", name.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!(" MERGEFIELD {name} ")
    }
}

/// A number written in a cell: `1.234,56`, `1,234.56`, `-12`, `(3)`, `15 %`, `12 €`, `$7`.
pub fn parse_number(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() || t.len() > 64 {
        return None;
    }
    let (neg, t) = match t.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        Some(x) => (true, x.trim()),
        None => (false, t),
    };
    let t = t.trim_start_matches(['$', '€', '£']).trim_end_matches(['€', '$', '£']).trim();
    let (pct, t) = match t.strip_suffix('%') {
        Some(x) => (true, x.trim()),
        None => (false, t),
    };
    let (neg2, t) = match t.strip_prefix('-').or_else(|| t.strip_prefix('−')) {
        Some(x) => (true, x.trim_start()),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let t: String = t.chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'')).collect();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') || !t.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let (dots, commas) = (t.matches('.').count(), t.matches(',').count());
    // The last separator is the decimal one when both appear; a separator repeated groups thousands.
    let normal = match (dots, commas) {
        (0, 0) => t.clone(),
        (_, 0) if dots > 1 => t.replace('.', ""),
        (0, _) if commas > 1 => t.replace(',', ""),
        (_, 0) => t.clone(),
        (0, _) => t.replace(',', "."),
        _ => {
            if t.rfind('.') > t.rfind(',') {
                t.replace(',', "")
            } else {
                t.replace('.', "").replace(',', ".")
            }
        }
    };
    let v: f64 = normal.parse().ok().filter(|v: &f64| v.is_finite())?;
    let v = if pct { v / 100. } else { v };
    Some(if neg != neg2 { -v } else { v })
}


/// A cell name (`B3`) as row and column from 0.
pub fn cell_ref(s: &str) -> Option<(usize, usize)> {
    let k = s.find(|c: char| c.is_ascii_digit())?;
    let (l, n) = s.split_at(k);
    if l.is_empty() || l.len() > 3 || !l.chars().all(|c| c.is_ascii_alphabetic()) || !n.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let col = l.chars().fold(0usize, |a, c| a * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1)) - 1;
    let row = n.parse::<usize>().ok().filter(|r| *r >= 1 && *r <= 100_000)? - 1;
    Some((row, col))
}
/// Column letters of a column from 0: `A`, `Z`, `AA`.
pub fn column_name(mut c: usize) -> String {
    let mut s = vec![];
    loop {
        s.push((b'A' + (c % 26) as u8) as char);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.iter().rev().collect()
}

/// Word's functions and LibreOffice Writer's.
const FUNCTIONS: [(&str, &str); 8] = [("SUM", "sum"), ("AVERAGE", "mean"), ("MIN", "min"), ("MAX", "max"), ("PRODUCT", "product"), ("COUNT", "count"), ("ABS", "abs"), ("SIGN", "sign")];

/// Pieces of a formula of either syntax.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    /// A cell or range: `A1`, `A1:B3` (LibreOffice writes them between `<` and `>`).
    Cell(String),
    Name(String),
    Num(String),
    Op(char),
    Open,
    Close,
    /// Argument separator: `,` or `;` in Word, `|` in LibreOffice.
    Sep,
}
fn pieces(s: &str) -> Option<Vec<Piece>> {
    let c: Vec<char> = s.chars().collect();
    let mut v = vec![];
    let mut i = 0;
    while i < c.len() {
        if v.len() > 1000 {
            return None;
        }
        let x = c[i];
        match x {
            ' ' | '\t' => i += 1,
            '<' => {
                let end = c[i..].iter().position(|y| *y == '>')? + i;
                let r: String = c[i + 1..end].iter().filter(|y| **y != '$').collect();
                let ok = r.split(':').all(|p| cell_ref(p).is_some()) && r.split(':').count() <= 2;
                if !ok {
                    return None;
                }
                v.push(Piece::Cell(r.to_ascii_uppercase()));
                i = end + 1;
            }
            '0'..='9' | '.' => {
                let a = i;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                    i += 1;
                }
                v.push(Piece::Num(c[a..i].iter().collect()));
            }
            'a'..='z' | 'A'..='Z' | '$' => {
                let a = i;
                while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '$' || c[i] == ':') {
                    i += 1;
                }
                let n: String = c[a..i].iter().filter(|y| **y != '$').collect();
                let cell = n.split(':').all(|p| cell_ref(p).is_some()) && n.split(':').count() <= 2;
                v.push(if cell { Piece::Cell(n.to_ascii_uppercase()) } else { Piece::Name(n) });
            }
            '+' | '-' | '*' | '/' | '^' | '%' => {
                v.push(Piece::Op(x));
                i += 1;
            }
            '(' => {
                v.push(Piece::Open);
                i += 1;
            }
            ')' => {
                v.push(Piece::Close);
                i += 1;
            }
            ',' | ';' | '|' => {
                v.push(Piece::Sep);
                i += 1;
            }
            _ => return None,
        }
    }
    Some(v)
}

/// How many figures the numbers of these formats have at least. Word has no name for them, only
/// this text, in a format of its own that older versions do not have.
pub fn zeros(format: &str) -> Option<usize> {
    ["001, 002, 003, ...", "0001, 0002, 0003, ...", "00001, 00002, 00003, ..."].iter().position(|f| *f == format).map(|i| i + 3)
}
/// The two lines and the space of a border of several, from the width that Word gives of it.
/// `None` if its name is not one of them.
pub fn compound_border(kind: &str, width: f32) -> Option<f32> {
    // The thin line and the space next to it: of fixed width, or as wide as half the thick one.
    let whole = match kind {
        "double" | "triple" | "doubleWave" => return Some(width),
        "thinThickSmallGap" | "thickThinSmallGap" => width + 1.5,
        "thinThickThinSmallGap" => width + 3.,
        "thinThickMediumGap" | "thickThinMediumGap" => 2. * width,
        "thinThickThinMediumGap" => 3. * width,
        "thinThickLargeGap" | "thickThinLargeGap" => width + 2.25,
        "thinThickThinLargeGap" => width + 4.5,
        _ => return None,
    };
    Some(whole / 3.)
}

/// LibreOffice Writer's table formula (`ooow:sum <A1:A3>`, `<A1>*<B2>`) as Word's, without
/// `=`. `None` if it uses something Word's formulas do not have.
pub fn lo_to_word(f: &str) -> Option<String> {
    let f = f.trim();
    let f = f.strip_prefix("ooow:").or_else(|| f.strip_prefix("of:")).unwrap_or(f).trim().trim_start_matches('=');
    let p = pieces(f)?;
    let mut o = String::new();
    let mut i = 0;
    while i < p.len() {
        match &p[i] {
            Piece::Cell(c) => o.push_str(c),
            Piece::Num(n) => o.push_str(n),
            Piece::Op(x) => o.push(*x),
            Piece::Open => o.push('('),
            Piece::Close => o.push(')'),
            Piece::Sep => o.push(','),
            Piece::Name(n) => {
                let lower = n.to_ascii_lowercase();
                match lower.as_str() {
                    "add" => o.push('+'),
                    "sub" => o.push('-'),
                    "mul" => o.push('*'),
                    "div" => o.push('/'),
                    "pow" => o.push('^'),
                    _ => {
                        let w = FUNCTIONS.iter().find(|x| x.1 == lower)?.0;
                        o.push_str(w);
                        if matches!(p.get(i + 1), Some(Piece::Open)) {
                            // Its own parentheses: copied as they are.
                            i += 1;
                            continue;
                        }
                        o.push('(');
                        // Operands joined by `|`.
                        i += 1;
                        while let Some(x @ (Piece::Cell(_) | Piece::Num(_))) = p.get(i) {
                            match x {
                                Piece::Cell(c) | Piece::Num(c) => o.push_str(c),
                                _ => {}
                            }
                            if matches!(p.get(i + 1), Some(Piece::Sep)) && matches!(p.get(i + 2), Some(Piece::Cell(_) | Piece::Num(_))) {
                                o.push(',');
                                i += 2;
                            } else {
                                i += 1;
                                break;
                            }
                        }
                        o.push(')');
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    (!o.is_empty()).then_some(o)
}

/// Word's formula (without `=` and switches) as LibreOffice Writer's, for the cell at `row` and
/// `col` (from 0) of a table with `rows` rows and `cols` columns. Directions such as `ABOVE`
/// become ranges.
pub fn word_to_lo(f: &str, row: usize, col: usize, rows: usize, cols: usize) -> Option<String> {
    let f = f.split("\\#").next()?.split("\\*").next()?.trim().trim_start_matches('=');
    let p = pieces(f)?;
    let range = |d: &str| -> Option<String> {
        let c = column_name(col);
        Some(match d {
            "ABOVE" if row > 0 => format!("<{c}1:{c}{row}>"),
            "BELOW" if row + 1 < rows => format!("<{c}{}:{c}{rows}>", row + 2),
            "LEFT" if col > 0 => format!("<A{0}:{1}{0}>", row + 1, column_name(col - 1)),
            "RIGHT" if col + 1 < cols => format!("<{}{1}:{2}{1}>", column_name(col + 1), row + 1, column_name(cols - 1)),
            _ => return None,
        })
    };
    let mut o = String::new();
    let mut i = 0;
    while i < p.len() {
        match &p[i] {
            Piece::Cell(c) => {
                let _ = std::fmt::Write::write_fmt(&mut o, format_args!("<{c}>"));
            }
            Piece::Num(n) => o.push_str(n),
            Piece::Op(x) => o.push(*x),
            Piece::Open => o.push('('),
            Piece::Close => o.push(')'),
            Piece::Sep => return None,
            Piece::Name(n) => {
                let upper = n.to_ascii_uppercase();
                let lo = FUNCTIONS.iter().find(|x| x.0 == upper)?.1;
                if !matches!(p.get(i + 1), Some(Piece::Open)) {
                    return None;
                }
                // Simple arguments only: cells, ranges, numbers and directions.
                let mut args = vec![];
                let mut k = i + 2;
                loop {
                    match p.get(k)? {
                        Piece::Cell(c) => args.push(format!("<{c}>")),
                        Piece::Num(x) => args.push(x.clone()),
                        Piece::Name(d) => args.push(range(&d.to_ascii_uppercase())?),
                        _ => return None,
                    }
                    match p.get(k + 1)? {
                        Piece::Sep => k += 2,
                        // LibreOffice writes `max <A1>|<B1>` in a DOCX as `max (A1)|(B1)`.
                        Piece::Close if p.get(k + 2) == Some(&Piece::Sep) && p.get(k + 3) == Some(&Piece::Open) => k += 4,
                        Piece::Close => break,
                        _ => return None,
                    }
                }
                if !o.is_empty() && !o.ends_with(['(', ' ']) {
                    o.push(' ');
                }
                o.push_str(lo);
                o.push(' ');
                o.push_str(&args.join("|"));
                i = k + 2;
                continue;
            }
        }
        i += 1;
    }
    (!o.is_empty()).then_some(o)
}

/// The decimal separator of a language (`es-ES`); without one, that of the interface.
pub fn decimal_of(language: &str) -> char {
    use crate::regional::{current, Regional};
    match Regional::from_code(language) {
        Some(r) => r.conventions().decimal,
        None if language.is_empty() => current().decimal,
        None => {
            let l = language.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
            if matches!(l.as_str(), "ja" | "zh" | "ko" | "he" | "hi" | "th") { '.' } else { ',' }
        }
    }
}

/// The same as [`parse_number`] where decimals go after `decimal`: with a comma `1.200` is one
/// thousand two hundred, and with a dot `1,200` is.
pub fn parse_number_in(s: &str, decimal: char) -> Option<f64> {
    let group = if decimal == ',' { '.' } else { ',' };
    let digits: String = s.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    if let Some((a, b)) = digits.split_once(group) {
        let whole = (1..=3).contains(&a.len()) && !a.starts_with('0') && b.len() == 3;
        if whole && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()) {
            return parse_number(&s.replacen(group, "", 1));
        }
    }
    parse_number(s)
}

/// What an old form field for text asks for, in the order of the numbers of RTF.
pub const FORM_TEXTS: [&str; 6] = ["regular", "number", "date", "currentDate", "currentTime", "calculated"];

/// A number picture (`\#`) with the dot for decimals and the comma for thousands. Word writes and
/// reads them as the system does: `#.##0,00` in Spanish is `#,##0.00`.
pub fn us_picture(p: &str) -> String {
    let (Some(first), Some(last)) = (p.find(['0', '#']), p.rfind(['0', '#'])) else { return p.into() };
    let body = &p[first..=last];
    let swapped = match (body.rfind('.'), body.rfind(',')) {
        (Some(dot), Some(comma)) => comma > dot,
        // `#.##0` groups thousands: no decimals are written so.
        (Some(k), None) => &body[k + 1..] == "##0" || body.matches('.').count() > 1,
        (None, Some(k)) => body.matches(',').count() == 1 && !matches!(&body[k + 1..], "##0" | "000" | "###"),
        (None, None) => false,
    };
    if swapped { swap_separators(p) } else { p.into() }
}
/// A picture with the dot for decimals, as Word writes it where they go after `decimal`.
pub fn local_picture(p: &str, decimal: char) -> String {
    if decimal == ',' { swap_separators(p) } else { p.into() }
}
/// Changes dots for commas between the first and the last digit, and the other way round.
fn swap_separators(p: &str) -> String {
    let (Some(first), Some(last)) = (p.find(['0', '#']), p.rfind(['0', '#'])) else { return p.into() };
    let body: String = p[first..=last].chars().map(|c| match c { '.' => ',', ',' => '.', c => c }).collect();
    format!("{}{body}{}", &p[..first], &p[last + 1..])
}

/// The picture of a date (`dd\/MM`) with each escaped character as it is shown: between quotes
/// if it is a letter, which would be a part of the date.
pub fn date_picture(p: &str) -> String {
    let mut o = String::with_capacity(p.len());
    let mut it = p.chars();
    while let Some(c) = it.next() {
        match if c == '\\' { it.next() } else { None } {
            Some(x) if x.is_ascii_alphabetic() => o.extend(['\'', x, '\'']),
            Some(x) => o.push(x),
            None if c == '\\' => {}
            None => o.push(c),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marked_entries() {
        for (text, level, name) in [("a \"b\" c\\d", 3, None), ("x", 9, Some("My \"list\"")), ("\\l 5", 1, Some("B"))] {
            assert_eq!(parse_tc(&tc_instruction(text, level, name)), Some((text.into(), level, name.map(String::from))));
        }
        assert_eq!(parse_tc(" TC \"one\" \\f C \\l \"2\" \\n "), Some(("one".into(), 2, None)));
        assert_eq!(parse_tc("tc one \\l 77"), Some(("one".into(), 9, None)));
        for x in ["", "TC", "TC \"\"", "TOC \"x\"", "TC \" \" \\l 2"] {
            assert_eq!(parse_tc(x), None, "{x}");
        }
        assert_eq!(xe_more("XE \"a\" \\b \\I \\t \"See c\" \\r mark \\r other \\z \\y"), " \\i \\t \"See c\" \\r \"mark\"");
        assert_eq!(xe_more(&format!("XE \"a\"{}", xe_more("XE \"a\" \\f \"x\\\"y\" \\i"))), " \\f \"xy\" \\i");
        assert!(xe_is_main("XE \"a\" \\b") && !xe_is_main("XE \"\\\\b\"") && !xe_is_main("XE \"a\" \\i"));
    }
    #[test]
    fn numbers_and_pictures_as_each_language_writes_them() {
        assert_eq!(parse_number_in("1.200 €", ','), Some(1200.));
        assert_eq!(parse_number_in("-1.200", ','), Some(-1200.));
        assert_eq!(parse_number_in("$1,200", '.'), Some(1200.));
        assert_eq!(parse_number_in("1.200", '.'), Some(1.2));
        assert_eq!(parse_number_in("0.125", ','), Some(0.125));
        assert_eq!(parse_number_in("12.50", ','), Some(12.5));
        assert_eq!(parse_number_in("1.234,56", ','), Some(1234.56));
        assert_eq!(parse_number_in("1.234.567", ','), Some(1_234_567.));
        for (es, us) in [("#.##0,00 €", "#,##0.00 €"), ("0,00", "0.00"), ("#.##0", "#,##0"), ("0", "0"), ("#,0", "#.0"), ("€", "€")] {
            assert_eq!(us_picture(es), us);
            assert_eq!(us_picture(us), us, "it is already so");
            assert_eq!(local_picture(us, ','), es);
        }
        assert_eq!((decimal_of("es-ES"), decimal_of("en-US"), decimal_of("sv-SE"), decimal_of("ja-JP")), (',', '.', ',', '.'));
    }
    #[test]
    fn formulas_between_word_and_libreoffice() {
        assert_eq!(lo_to_word("ooow:sum <A1:A3>").as_deref(), Some("SUM(A1:A3)"));
        assert_eq!(lo_to_word("ooow:<A1>*<B2>+1").as_deref(), Some("A1*B2+1"));
        assert_eq!(lo_to_word("ooow:mean <A1>|<A2>|<B3>").as_deref(), Some("AVERAGE(A1,A2,B3)"));
        assert_eq!(lo_to_word("ooow:sum(<A1:A2>)").as_deref(), Some("SUM(A1:A2)"));
        assert_eq!(lo_to_word("ooow:<A1> mul <A2>").as_deref(), Some("A1*A2"));
        assert_eq!(lo_to_word("ooow:sqrt <A1>"), None);
        assert_eq!(word_to_lo("SUM(ABOVE)", 3, 1, 4, 2).as_deref(), Some("sum <B1:B3>"));
        assert_eq!(word_to_lo("SUM(LEFT) \\# \"0.00\"", 2, 2, 4, 3).as_deref(), Some("sum <A3:B3>"));
        assert_eq!(word_to_lo("A2*B3+1", 3, 1, 4, 2).as_deref(), Some("<A2>*<B3>+1"));
        assert_eq!(word_to_lo("AVERAGE(A1:A3, 7)", 0, 0, 4, 2).as_deref(), Some("mean <A1:A3>|7"));
        assert_eq!(word_to_lo("ROUND(A1, 2)", 0, 0, 4, 2), None);
        assert_eq!(word_to_lo("max (A1:B2)|(A1)|(C3)", 0, 0, 4, 2).as_deref(), Some("max <A1:B2>|<A1>|<C3>"));
        assert_eq!(word_to_lo("max (A1:B2)|", 0, 0, 4, 2), None);
        assert_eq!(word_to_lo("SUM(ABOVE)", 0, 0, 4, 2), None);
        assert_eq!(parse_number("1.234,5"), Some(1234.5));
    }
}
