//! What each format calls the rarer looks of the letters (underlines, emphasis marks, relief and
//! borders) and the formats of the numbers.
use super::dom::{xml_escape, E};
use super::model::*;
use std::fmt::Write;

/// Underline, Word's name, ODF's style, type, width and mode, and RTF's word.
type Underline = (Sub, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str);
const UNDERLINES: [Underline; 18] = [
    (Sub::No, "none", "none", "", "", "", "\\ulnone"),
    (Sub::Simple, "single", "solid", "", "auto", "", "\\ul"),
    (Sub::Double, "double", "solid", "double", "auto", "", "\\uldb"),
    (Sub::Thick, "thick", "solid", "", "bold", "", "\\ulth"),
    (Sub::Points, "dotted", "dotted", "", "auto", "", "\\uld"),
    (Sub::ThickPoints, "dottedHeavy", "dotted", "", "bold", "", "\\ulthd"),
    (Sub::Dashed, "dash", "dash", "", "auto", "", "\\uldash"),
    (Sub::ThickDashed, "dashedHeavy", "dash", "", "bold", "", "\\ulthdash"),
    (Sub::LongDash, "dashLong", "long-dash", "", "auto", "", "\\ulldash"),
    (Sub::ThickLongDash, "dashLongHeavy", "long-dash", "", "bold", "", "\\ulthldash"),
    (Sub::DotDash, "dotDash", "dot-dash", "", "auto", "", "\\uldashd"),
    (Sub::ThickDotDash, "dashDotHeavy", "dot-dash", "", "bold", "", "\\ulthdashd"),
    (Sub::DotDotDash, "dotDotDash", "dot-dot-dash", "", "auto", "", "\\uldashdd"),
    (Sub::ThickDotDotDash, "dashDotDotHeavy", "dot-dot-dash", "", "bold", "", "\\ulthdashdd"),
    (Sub::Wave, "wave", "wave", "", "auto", "", "\\ulwave"),
    (Sub::ThickWave, "wavyHeavy", "wave", "", "bold", "", "\\ulhwave"),
    (Sub::DoubleWave, "wavyDouble", "wave", "double", "auto", "", "\\ululdbwave"),
    (Sub::Words, "words", "solid", "", "auto", "skip-white-space", "\\ulw"),
];
fn row(u: Sub) -> &'static Underline {
    UNDERLINES.iter().find(|r| r.0 == u).unwrap_or(&UNDERLINES[1])
}
pub fn word_underline(v: &str) -> Sub {
    UNDERLINES.iter().find(|r| r.1 == v).map_or(Sub::Simple, |r| r.0)
}
pub fn underline_word(u: Sub) -> &'static str {
    row(u).1
}
pub fn underline_rtf(u: Sub) -> &'static str {
    row(u).6
}
/// The underline or the overline (`which`) of an ODF style.
pub fn odf_line(t: &E, which: &str) -> Option<Sub> {
    let of = |k: &str| t.attr(&format!("style:text-{which}-{k}"));
    let style = of("style")?;
    let double = of("type") == Some("double");
    let width = match of("width") {
        Some("bold" | "thick") => "bold",
        _ => "auto",
    };
    let words = of("mode") == Some("skip-white-space");
    if style == "none" {
        return Some(Sub::No);
    }
    let like = |r: &&Underline| r.2 == style && (r.3 == "double") == double;
    let found = UNDERLINES.iter().filter(like).find(|r| r.4 == width && (r.5.is_empty() != words)).or_else(|| UNDERLINES.iter().filter(like).find(|r| r.4 == width)).or_else(|| UNDERLINES.iter().find(like));
    Some(found.map_or(Sub::Simple, |r| r.0))
}
pub fn underline_odf(c: &PropC, o: &mut String) {
    line_odf("underline", c.underline, c.underline_color.as_deref(), o);
    line_odf("overline", c.overline, c.overline_color.as_deref(), o);
}
fn line_odf(which: &str, u: Option<Sub>, color: Option<&str>, o: &mut String) {
    let Some(u) = u else { return };
    let (_, _, style, kind, width, mode, _) = *row(u);
    let _ = write!(o, " style:text-{which}-style=\"{style}\"");
    if u == Sub::No {
        return;
    }
    for (k, v) in [("type", kind), ("mode", mode), ("width", width)] {
        if !v.is_empty() {
            let _ = write!(o, " style:text-{which}-{k}=\"{v}\"");
        }
    }
    let color = color.filter(|k| *k != "auto").map_or("font-color".to_string(), |k| format!("#{}", xml_escape(k)));
    let _ = write!(o, " style:text-{which}-color=\"{color}\"");
}

/// Emphasis marks: Word's name, ODF's and RTF's.
const EMPHASIS: [(&str, &str, &str); 5] =
    [("none", "none", "\\accnone"), ("dot", "dot above", "\\accdot"), ("comma", "accent above", "\\acccomma"), ("circle", "circle above", "\\acccircle"), ("underDot", "dot below", "\\accunderdot")];
/// Word's name of the marks, as the model keeps it.
pub fn word_emphasis(v: &str) -> Option<&'static str> {
    EMPHASIS.iter().find(|e| e.0 == v).map(|e| e.0)
}
fn odf_emphasis(v: &str) -> Option<&'static str> {
    EMPHASIS.iter().find(|e| e.1 == v).map(|e| e.0).or(match v.split(' ').next()? {
        "disc" | "dot" => Some("dot"),
        "circle" => Some("circle"),
        "accent" => Some("comma"),
        _ => None,
    })
}
pub fn emphasis_rtf(v: &str) -> &'static str {
    EMPHASIS.iter().find(|e| e.0 == v).map_or("", |e| e.2)
}

/// Emphasis, relief and border of the letters.
pub const SOME_SIDES: &str = "Los bordes de letra que no son iguales en los cuatro lados se guardan en ODT, pero en DOCX y RTF quedan como un recuadro.";
/// Whether a DOCX has some of those, that came from an ODT and are still so.
pub fn uneven_in_docx(b: &[u8]) -> bool {
    ooxml::archive(b).is_ok_and(|mut z| uneven_in(&mut z))
}
/// Whether a DOCX has some and the one there was `before` had none.
pub fn first_uneven_in_docx(b: &[u8], before: &std::path::Path) -> bool {
    uneven_in_docx(b) && !std::fs::File::open(before).is_ok_and(|f| zip::ZipArchive::new(f).is_ok_and(|mut z| uneven_in(&mut z)))
}
fn uneven_in<R: std::io::Read + std::io::Seek>(z: &mut zip::ZipArchive<R>) -> bool {
    use std::io::Read;
    const MOST: u64 = 256 << 20;
    let parts: Vec<usize> = (0..z.len()).filter(|k| z.name_for_index(*k).is_some_and(|n| n.is_ok_and(|n| n.starts_with("word/") && n.ends_with(".xml")))).collect();
    parts.into_iter().any(|k| {
        let mut x = vec![];
        z.by_index(k).is_ok_and(|p| p.take(MOST).read_to_end(&mut x).is_ok()) && uneven_letters(&x)
    })
}
fn uneven_letters(x: &[u8]) -> bool {
    use memchr::memmem::{find, find_iter, rfind};
    // Those of some letters are near: a file made on purpose is not read whole for each of them.
    const NEAR: usize = 1 << 16;
    find_iter(x, b"<ro:odf ").any(|at| {
        let (start, x) = (at.saturating_sub(NEAR), &x[..x.len().min(at + NEAR)]);
        let Some(own) = x[at..].iter().position(|c| *c == b'>').and_then(|n| std::str::from_utf8(&x[at..at + n]).ok()) else { return false };
        // What it was goes before the bar.
        let was = own.split('&').map(|g| g.trim_start_matches("amp;")).find(|g| g.contains("loext:border-top=")).map_or("", |g| g.split('|').next().unwrap_or(""));
        let side = |s: &str| was.split_once(&format!("loext:border-{s}=")).map(|w| w.1.split(['|', ';', '"']).next().unwrap_or(""));
        if ["bottom", "left", "right"].iter().all(|s| side(s) == side("top")) {
            return false;
        }
        // Whoever took the border away, or put another, left nothing uneven.
        let from = rfind(&x[start..at], b"<w:rPr").map_or(at, |n| start + n);
        let end = find(&x[at..], b"</w:rPr>").map_or(x.len(), |n| at + n);
        find(&x[from..end], b"<w:bdr ").is_some_and(|b| !x[from + b..end].starts_with(b"<w:bdr w:val=\"n"))
    })
}
/// What some letters say, with their border as LibreOffice says it now, and the sides that are not there.
pub fn of_letters(t: &E) -> Vec<(&str, &str)> {
    const OLD: [(&str, &str); 10] = [
        ("fo:border", "loext:border"),
        ("fo:border-top", "loext:border-top"),
        ("fo:border-bottom", "loext:border-bottom"),
        ("fo:border-left", "loext:border-left"),
        ("fo:border-right", "loext:border-right"),
        ("fo:padding", "loext:padding"),
        ("fo:padding-top", "loext:padding-top"),
        ("fo:padding-bottom", "loext:padding-bottom"),
        ("fo:padding-left", "loext:padding-left"),
        ("fo:padding-right", "loext:padding-right"),
    ];
    let mut v: Vec<(&str, &str)> = t.a.iter().map(|(n, x)| (OLD.iter().find(|o| o.0 == n.as_str() && t.attr(o.1).is_none()).map_or(n.as_str(), |o| o.1), x.as_str())).collect();
    if some_sides(t) && !v.iter().any(|x| x.0 == "loext:border") {
        for (_, n) in &OLD[1..5] {
            if !v.iter().any(|x| x.0 == *n) {
                v.push((n, "none"));
            }
        }
    }
    v
}
/// If some letters do not have the same border on their four sides. Only an ODT can say it.
pub fn some_sides(t: &E) -> bool {
    let line = |s: &str| ["loext", "fo"].iter().find_map(|x| t.attr(&format!("{x}:border-{s}")).or_else(|| t.attr(&format!("{x}:border")))).unwrap_or("none");
    t.n == "style:text-properties" && ["bottom", "left", "right"].iter().any(|s| line(s) != line("top"))
}
pub fn from_odf(t: &E, c: &mut PropC) {
    c.emphasis = t.attr("style:text-emphasize").and_then(odf_emphasis);
    c.relief = t.attr("style:font-relief").map(|v| match v {
        "embossed" => Relief::Raised,
        "engraved" => Relief::Sunken,
        _ => Relief::No,
    });
    // LibreOffice says it in its own space; it has one for each side, and Word one for them all.
    let side = |k: &str| ["loext", "fo"].iter().find_map(|s| ["", "-top", "-bottom", "-left", "-right"].iter().find_map(|x| t.attr(&format!("{s}:{k}{x}"))));
    // The first one that is drawn: a side with none does not take the others away.
    let drawn = ["loext", "fo"].iter().flat_map(|s| ["", "-top", "-bottom", "-left", "-right"].map(|x| format!("{s}:border{x}"))).filter_map(|k| t.attr(&k)).find(|v| super::odt_read::border(v).is_some());
    c.border = drawn.or_else(|| side("border")).map(|v| super::odt_read::border(v).map(|mut b| {
        super::borders::read(t.attr("ro:border"), &mut b);
        Border { space: side("padding").and_then(length).unwrap_or(0.).clamp(0., 31.), ..b }
    }));
}
pub fn to_odf(c: &PropC, o: &mut String) {
    if let Some(e) = c.emphasis.and_then(|v| EMPHASIS.iter().find(|e| e.0 == v)) {
        let _ = write!(o, " style:text-emphasize=\"{}\"", e.1);
    }
    if let Some(r) = c.relief {
        let v = match r {
            Relief::No => "none",
            Relief::Raised => "embossed",
            Relief::Sunken => "engraved",
        };
        let _ = write!(o, " style:font-relief=\"{v}\"");
    }
    match &c.border {
        Some(Some(b)) => {
            if b.style == BorderStyle::Double {
                let w = pt(b.width);
                let _ = write!(o, " loext:border-line-width=\"{w} {w} {w}\"");
            }
            o.push_str(&super::borders::beside(b, "", "loext"));
            let _ = write!(o, " loext:border=\"{}\" loext:padding=\"{}\"", super::odt_write::border(b), pt(b.space));
        }
        Some(None) => o.push_str(" loext:border=\"none\""),
        None => {}
    }
}

/// Word's name of a number format, ODF's `style:num-format` and RTF's number. ODF has names only
/// for the first ones; the others are LibreOffice's.
const FORMATS: [(&str, &str, u8); 51] = [
    ("decimal", "1", 0),
    ("upperRoman", "I", 1),
    ("lowerRoman", "i", 2),
    ("upperLetter", "A", 3),
    ("lowerLetter", "a", 4),
    ("decimalZero", "01, 02, 03, ...", 22),
    ("001, 002, 003, ...", "001, 002, 003, ...", 62),
    ("0001, 0002, 0003, ...", "0001, 0002, 0003, ...", 63),
    ("00001, 00002, 00003, ...", "00001, 00002, 00003, ...", 64),
    ("ordinal", "1st", 5),
    ("cardinalText", "One", 6),
    ("ordinalText", "First", 7),
    ("chicago", "*, †, ‡, §, **, ††, ...", 9),
    ("chineseCounting", "一, 二, 三, ...", 37),
    ("ideographDigital", "一, 二, 三, ...", 10),
    ("japaneseCounting", "一, 二, 三, ...", 11),
    ("taiwaneseCounting", "一, 二, 三, ...", 33),
    ("taiwaneseCountingThousand", "一, 二, 三, ...", 35),
    ("chineseCountingThousand", "一, 二, 三, ...", 39),
    ("aiueo", "ｱ, ｲ, ｳ, ...", 12),
    ("iroha", "ｲ, ﾛ, ﾊ, ...", 13),
    ("aiueoFullWidth", "ア, イ, ウ, ...", 20),
    ("irohaFullWidth", "イ, ロ, ハ, ...", 21),
    ("decimalFullWidth", "1, 2, 3, ...", 14),
    ("decimalFullWidth2", "1, 2, 3, ...", 19),
    ("japaneseLegal", "壱, 弐, 参, ...", 16),
    ("decimalEnclosedCircle", "①, ②, ③, ...", 18),
    ("decimalEnclosedCircleChinese", "①, ②, ③, ...", 28),
    ("ideographEnclosedCircle", "①, ②, ③, ...", 29),
    ("ganada", "가, 나, 다, ...", 24),
    ("chosung", "ㄱ, ㄴ, ㄷ, ...", 25),
    ("ideographTraditional", "甲, 乙, 丙, ...", 30),
    ("ideographZodiac", "子, 丑, 寅, ...", 31),
    ("ideographLegalTraditional", "壹, 貳, 參, ...", 34),
    ("chineseLegalSimplified", "壹, 贰, 叁, ...", 38),
    ("koreanDigital", "일, 이, 삼, ... (ko-x-digital)", 41),
    ("koreanCounting", "일, 이, 삼, ...", 42),
    ("koreanLegal", "하나, 둘, 셋, ...", 43),
    ("koreanDigital2", "一, 二, 三, ... (ko)", 44),
    ("russianLower", "а, б, .., аа, аб, ... (ru)", 58),
    ("russianUpper", "А, Б, .., Аа, Аб, ... (ru)", 59),
    ("hebrew1", "א, י, ק, ...", 45),
    ("hebrew2", "א, ב, ג, ...", 47),
    ("arabicAlpha", "أ, ب, ت, ...", 46),
    ("arabicAbjad", "ا, ب, ج, ...", 48),
    ("hindiVowels", "क, ख, ग, ...", 49),
    ("thaiLetters", "ก, ข, ค, ...", 53),
    ("hex", "1", 8),
    ("numberInDash", "1", 57),
    ("bullet", "", 23),
    ("none", "", 255),
];
impl NumFormat {
    pub fn from_word(v: &str) -> NumFormat {
        match v {
            "decimal" => NumFormat::Decimal,
            "decimalZero" => NumFormat::DecimalZero,
            "lowerLetter" => NumFormat::LowerLetter,
            "upperLetter" => NumFormat::UpperLetter,
            "lowerRoman" => NumFormat::RomanLower,
            "upperRoman" => NumFormat::RomanUpper,
            "bullet" => NumFormat::Bullet,
            "none" => NumFormat::Nothing,
            v => FORMATS.iter().find(|f| f.0 == v).map_or(NumFormat::Decimal, |f| NumFormat::Other(f.0)),
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            NumFormat::Decimal => "decimal",
            NumFormat::DecimalZero => "decimalZero",
            NumFormat::LowerLetter => "lowerLetter",
            NumFormat::UpperLetter => "upperLetter",
            NumFormat::RomanLower => "lowerRoman",
            NumFormat::RomanUpper => "upperRoman",
            NumFormat::Bullet => "bullet",
            NumFormat::Nothing => "none",
            NumFormat::Other(v) => v,
        }
    }
    pub fn rtf(self) -> u8 {
        FORMATS.iter().find(|f| f.0 == self.word()).map_or(0, |f| f.2)
    }
}
/// Word's name for a number format of RTF (`\levelnfc`).
pub fn rtf_number(n: i32) -> &'static str {
    match n {
        23 => "bullet",
        255 => "none",
        n => FORMATS.iter().find(|f| f.2 as i32 == n).map_or("decimal", |f| f.0),
    }
}
/// `style:num-format` for one of Word's formats. Plain figures when ODF does not have it.
pub fn odf_number(word: &str) -> Option<&'static str> {
    FORMATS.iter().find(|f| f.0 == word).map(|f| f.1)
}
/// With what LibreOffice needs to go on after z as Word does: aa, bb, cc…
pub fn odf_number_attr(word: &str) -> String {
    let f = odf_number(word).unwrap_or("1");
    format!(" style:num-format=\"{f}\"{}", if matches!(f, "a" | "A") { " style:num-letter-sync=\"true\"" } else { "" })
}
/// Word's format for a `style:num-format`.
pub fn word_number(odf: &str) -> &'static str {
    if odf.is_empty() {
        return "none";
    }
    FORMATS.iter().find(|f| f.1 == odf).map_or("decimal", |f| f.0)
}

/// LibreOffice's `loext:num-list-format` for the text of a level: `%1.%2)` is `%1%.%2%)`.
pub fn list_format(text: &str) -> String {
    let mut o = String::new();
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        o.push(c);
        if c == '%' {
            if let Some(d) = it.next_if(|d| d.is_ascii_digit()) {
                o.extend([d, '%']);
            }
        }
    }
    o
}
/// The other way round; `None` if it does not fit in Word's.
pub fn level_text(format: &str, level: usize) -> Option<String> {
    let mut o = String::new();
    let mut rest = format;
    while let Some(i) = rest.find('%') {
        o.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let end = after.find('%')?;
        let n: usize = after[..end].parse().ok().filter(|n| (1..=level).contains(n))?;
        if n > 9 {
            return None;
        }
        let _ = write!(o, "%{n}");
        rest = &after[end + 1..];
    }
    o.push_str(rest);
    (o.chars().count() <= 200).then_some(o)
}

#[cfg(test)]
mod tests {
    /// Of a file made on purpose, with many and none with its letters around, only what is near is read.
    #[test]
    fn uneven_letters_do_not_read_all_for_each() {
        let one = "<ro:odf a=\"loext:border-top=1|\"/>";
        let x = one.repeat(150_000);
        let t = std::time::Instant::now();
        assert!(!super::uneven_letters(x.as_bytes()));
        assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
        let real = format!("<w:rPr><w:bdr w:val=\"single\"/>{one}</w:rPr>");
        assert!(super::uneven_letters((x + &real).as_bytes()));
    }
}
