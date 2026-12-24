//! Headers and footers in three zones: Excel's codes to and from something a person can read,
//! a different one for the first page and for even pages, and what each page finally prints.
use ooxml::light_sort::LightSort as _;
use crate::edit::{Editor, R};
use crate::{Print, Range, Workbook};
use ooxml::tree::{Child, Elem, Tree};
use std::sync::Arc;

/// The fields a header can have: Excel's letter and the name shown while editing.
pub const FIELDS: [(char, &str); 7] = [('P', "Página"), ('N', "Páginas"), ('D', "Fecha"), ('T', "Hora"), ('F', "Archivo"), ('A', "Hoja"), ('G', "Imagen")];

/// Header and footer of a kind of page.
pub type Pair = (String, String);

/// A piece of a header: a code (without its `&`) or plain text.
enum Piece<'a> {
    Code(&'a str),
    Text(&'a str),
}

/// Reads the codes. `&&` comes out as a text `&`.
fn pieces(s: &str) -> Vec<Piece<'_>> {
    let mut v = vec![];
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        if i > 0 {
            v.push(Piece::Text(&rest[..i]));
        }
        let t = &rest[i + 1..];
        let Some(c) = t.chars().next() else { return v };
        let n = match c {
            '&' => {
                v.push(Piece::Text("&"));
                rest = &t[1..];
                continue;
            }
            '"' => t[1..].find('"').map_or(t.len(), |k| k + 2),
            // A colour: `K` and six digits, or a theme one, `K01+023`.
            'K' => t.char_indices().nth(7).map_or(t.len(), |k| k.0),
            '0'..='9' => t.find(|x: char| !x.is_ascii_digit()).unwrap_or(t.len()),
            _ => c.len_utf8(),
        };
        v.push(Piece::Code(&t[..n]));
        rest = &t[n..];
    }
    if !rest.is_empty() {
        v.push(Piece::Text(rest));
    }
    v
}

/// The left, centre and right parts, each still with its codes.
pub fn zones(s: &str) -> [String; 3] {
    let mut v: [String; 3] = Default::default();
    let mut k = 1;
    for p in pieces(s) {
        match p {
            Piece::Code("L") => k = 0,
            Piece::Code("C") => k = 1,
            Piece::Code("R") => k = 2,
            Piece::Code(c) => {
                v[k].push('&');
                v[k] += c;
            }
            Piece::Text("&") => v[k] += "&&",
            Piece::Text(t) => v[k] += t,
        }
    }
    v
}

/// The other way round.
pub fn join(z: &[String; 3]) -> String {
    ["&L", "&C", "&R"].iter().zip(z).filter(|x| !x.1.is_empty()).map(|(k, t)| format!("{k}{t}")).collect()
}

/// A zone as it is edited: `Página &[Página]`. `name` translates the name of a field.
/// Format codes in front are left out (`from_text` puts them back); others stay as they are.
pub fn to_text(zone: &str, name: &dyn Fn(&str) -> String) -> String {
    let mut o = String::new();
    for p in pieces(zone) {
        match p {
            Piece::Text(t) => o += t,
            Piece::Code(c) => match FIELDS.iter().find(|f| c.len() == 1 && c.starts_with(f.0)) {
                Some(f) => o += &format!("&[{}]", name(f.1)),
                None if o.is_empty() => {}
                None => {
                    o.push('&');
                    o += c;
                }
            },
        }
    }
    o
}

/// What was typed in a zone, as Excel's codes. `before` is the zone it replaces: its format codes
/// are kept, and an `&` that is none of them is just an `&`.
pub fn from_text(text: &str, before: &str, name: &dyn Fn(&str) -> String) -> String {
    let old = pieces(before);
    let codes: Vec<&str> = old.iter().filter_map(|p| if let Piece::Code(c) = p { Some(*c) } else { None }).filter(|c| !FIELDS.iter().any(|f| c.len() == 1 && c.starts_with(f.0))).collect();
    let mut o = String::new();
    if !text.is_empty() {
        for p in &old {
            match p {
                Piece::Code(c) if codes.contains(c) => {
                    o.push('&');
                    o += c;
                }
                _ => break,
            }
        }
    }
    let names: Vec<(char, String)> = FIELDS.iter().map(|f| (f.0, format!("[{}]", name(f.1).to_lowercase()))).collect();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let t = &rest[c.len_utf8()..];
        if c != '&' {
            // A digit just after a size would become part of it.
            if c.is_ascii_digit() && o.ends_with(|x: char| x.is_ascii_digit()) && ends_in_size(&o) {
                o.push(' ');
            }
            if !c.is_control() || c == '\n' {
                o.push(c);
            }
            rest = t;
            continue;
        }
        let field = names.iter().find_map(|(k, n)| {
            let end = t.char_indices().nth(n.chars().count()).map_or(t.len(), |x| x.0);
            (t[..end].to_lowercase() == *n).then_some((*k, end))
        });
        if let Some((k, end)) = field {
            o.push('&');
            o.push(k);
            rest = &t[end..];
        } else if let Some(k) = codes.iter().find(|k| t.starts_with(**k)) {
            o.push('&');
            o += k;
            rest = &t[k.len()..];
        } else {
            o += "&&";
            rest = t.strip_prefix('&').unwrap_or(t);
        }
    }
    o
}
/// Whether the last thing in `s` is a size code, like `&12`.
fn ends_in_size(s: &str) -> bool {
    let t = s.trim_end_matches(|c: char| c.is_ascii_digit());
    t.len() < s.len() && t.ends_with('&') && !t.ends_with("&&")
}

/// What the fields stand for on a page.
pub struct Fields<'a> {
    pub page: usize,
    pub pages: usize,
    pub date: &'a str,
    pub time: &'a str,
    pub file: &'a str,
    pub sheet: &'a str,
}

/// A stretch of a header with the same look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    /// The one of the workbook if it says none.
    pub font: Option<String>,
    /// In points; 10 if it says none.
    pub size: Option<f32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Option<u32>,
    /// Here goes the picture of the zone.
    pub picture: bool,
}

impl Run {
    /// A code of the look, without its `&`.
    fn code(&mut self, c: &str) {
        match c.as_bytes()[0] {
            b'B' => self.bold = !self.bold,
            b'I' => self.italic = !self.italic,
            b'U' | b'E' => self.underline = !self.underline,
            b'0'..=b'9' => self.size = c.parse::<f32>().ok().filter(|x| (1. ..=400.).contains(x)),
            b'K' => self.color = c.get(1..7).and_then(|x| u32::from_str_radix(x, 16).ok()).filter(|x| *x != 0),
            b'"' => {
                let (name, style) = c.trim_matches('"').split_once(',').unwrap_or((c.trim_matches('"'), ""));
                self.font = (!matches!(name, "" | "-")).then(|| name.to_string());
                let style = style.to_lowercase();
                self.bold = ["bold", "negrita"].iter().any(|x| style.contains(x));
                self.italic = ["italic", "oblique", "cursiva"].iter().any(|x| style.contains(x));
            }
            _ => {}
        }
    }
}
/// The codes of the look that a zone starts with, and what goes after them.
fn front(zone: &str) -> (Vec<&str>, &str) {
    let (mut v, mut rest) = (vec![], zone);
    for p in pieces(zone) {
        match p {
            Piece::Code(c) if !FIELDS.iter().any(|f| c.len() == 1 && c.starts_with(f.0)) => {
                v.push(c);
                rest = &rest[c.len() + 1..];
            }
            _ => break,
        }
    }
    (v, rest)
}
/// The look that a zone starts with; its text is empty.
pub fn look(zone: &str) -> Run {
    let mut r = Run::default();
    front(zone).0.iter().for_each(|c| r.code(c));
    r
}
/// A zone starting with another look. The codes of what does not change stay as they are.
pub fn with_look(zone: &str, to: &Run) -> String {
    let was = look(zone);
    let to = Run { text: String::new(), picture: false, ..to.clone() };
    if was == to {
        return zone.to_string();
    }
    let (codes, rest) = front(zone);
    let font = (&was.font, was.bold, was.italic) != (&to.font, to.bold, to.italic);
    let (size, underline, color) = (was.size != to.size, was.underline != to.underline, was.color != to.color);
    let mut o = String::new();
    for c in codes {
        let goes = match c.as_bytes()[0] {
            b'"' | b'B' | b'I' => font,
            b'0'..=b'9' => size,
            b'U' | b'E' => underline,
            b'K' => color,
            _ => false,
        };
        if !goes {
            o.push('&');
            o += c;
        }
    }
    // A size goes first: a digit after it would be another size.
    let mut first = String::new();
    if let Some(s) = to.size.filter(|_| size) {
        first += &format!("&{}", s.round().clamp(1., 400.));
    }
    if let Some(c) = to.color.filter(|_| color) {
        first += &format!("&K{:06X}", c & 0xFFFFFF);
    }
    if underline && to.underline {
        first += "&U";
    }
    if font && (to.font.is_some() || to.bold || to.italic) {
        let style = ["Regular", "Bold", "Italic", "Bold Italic"][to.bold as usize + 2 * to.italic as usize];
        let name: String = to.font.as_deref().unwrap_or("-").chars().filter(|c| !matches!(c, '"' | ',' | '&') && !c.is_control()).collect();
        first += &format!("&\"{name},{style}\"");
    }
    let space = if rest.starts_with(|c: char| c.is_ascii_digit()) && ends_in_size(&format!("{first}{o}")) { " " } else { "" };
    format!("{first}{o}{space}{rest}")
}

/// The three parts as they are printed, each with the looks its codes ask for.
pub fn printed_runs(s: &str, f: &Fields) -> [Vec<Run>; 3] {
    let mut v: [Vec<Run>; 3] = Default::default();
    let mut k = 1;
    let mut look = Run::default();
    let page = [f.page.to_string(), f.pages.to_string()];
    for p in pieces(s) {
        let t = match p {
            Piece::Code(c @ ("L" | "C" | "R")) => {
                k = "LCR".find(c).unwrap_or(1);
                // Each part begins without the looks of the one before.
                look = Run::default();
                continue;
            }
            Piece::Code("P") => &page[0],
            Piece::Code("N") => &page[1],
            Piece::Code("D") => f.date,
            Piece::Code("T") => f.time,
            Piece::Code("F") => f.file,
            Piece::Code("A") => f.sheet,
            Piece::Code("G") => {
                if !v[k].iter().any(|r| r.picture) {
                    v[k].push(Run { picture: true, ..look.clone() });
                }
                continue;
            }
            Piece::Code(c) => {
                look.code(c);
                continue;
            }
            Piece::Text(t) => t,
        };
        match v[k].last_mut().filter(|r| !r.picture && Run { text: String::new(), ..(**r).clone() } == look) {
            Some(r) => r.text += t,
            None => v[k].push(Run { text: t.to_string(), ..look.clone() }),
        }
    }
    v
}

/// The three parts as they are printed, only their text.
pub fn printed(s: &str, f: &Fields) -> [String; 3] {
    printed_runs(s, f).map(|v| v.into_iter().map(|r| r.text).collect())
}

impl Print {
    /// Header and footer of page `n`, which starts at 1.
    pub fn header_footer(&self, first: bool, n: usize) -> (&str, &str) {
        match (&self.first, &self.even) {
            (Some(p), _) if first => (&p.0, &p.1),
            (_, Some(p)) if n.is_multiple_of(2) => (&p.0, &p.1),
            _ => (&self.header, &self.footer),
        }
    }
}

/// Reads `headerFooter`.
pub(crate) fn read(n: &ooxml::xml::Node, p: &mut Print) {
    let t = |k: &str| n.child(k).map(|x| x.text.to_string()).unwrap_or_default();
    let on = |k: &str| matches!(n.attr(k), Some("1" | "true"));
    (p.header, p.footer) = (t("oddHeader"), t("oddFooter"));
    p.header_unscaled = matches!(n.attr("scaleWithDoc"), Some("0" | "false"));
    p.even = on("differentOddEven").then(|| (t("evenHeader"), t("evenFooter")));
    p.first = on("differentFirst").then(|| (t("firstHeader"), t("firstFooter")));
}

/// Writes `headerFooter`. The texts of a kind of page that is switched off stay in the file.
pub(crate) fn write(a: &mut Tree, pre: &str, p: &Print) {
    const ORDER: [&str; 6] = ["oddHeader", "oddFooter", "evenHeader", "evenFooter", "firstHeader", "firstFooter"];
    let mut texts = vec![("oddHeader", p.header.as_str()), ("oddFooter", &p.footer)];
    for (pair, a, b) in [(&p.even, "evenHeader", "evenFooter"), (&p.first, "firstHeader", "firstFooter")] {
        if let Some(x) = pair {
            texts.extend([(a, x.0.as_str()), (b, &x.1)]);
        }
    }
    let new: Vec<Elem> = texts
        .iter()
        .filter(|t| !t.1.is_empty())
        .map(|(n, s)| {
            let mut x = a.new(&format!("{pre}{n}"));
            x.set_text(s);
            x
        })
        .collect();
    let Some(e) = a.root.child_mut("headerFooter") else { return };
    for (n, _) in &texts {
        e.remove(n);
    }
    e.children.extend(new.into_iter().map(Child::E));
    e.children.light_sort_by_key(|c| match c {
        Child::E(x) => ORDER.iter().position(|o| x.is(o)).unwrap_or(ORDER.len()),
        _ => ORDER.len(),
    });
    for (k, on) in [("differentOddEven", p.even.is_some()), ("differentFirst", p.first.is_some())] {
        e.remove_attr(k);
        if on {
            e.set_attr(k, "1");
        }
    }
}

impl Editor {
    /// Changes every header and footer of a sheet at once: the usual ones, the ones of even
    /// pages and the ones of the first page.
    pub fn headers_and_footers(&mut self, l: &mut Workbook, i: usize, odd: Pair, even: Option<Pair>, first: Option<Pair>) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda cómo se imprime: guárdalo como Excel".into());
        }
        let all = [Some(&odd), even.as_ref(), first.as_ref()];
        if all.iter().flatten().flat_map(|p| [&p.0, &p.1]).any(|t| t.encode_utf16().count() > 255) {
            return Err("Excel no admite más de 255 caracteres ahí".into());
        }
        let p = &l.sheets[i].print;
        if (&p.header, &p.footer, &p.even, &p.first) == (&odd.0, &odd.1, &even, &first) {
            return Ok(());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.sheets[i]).print;
            (p.header, p.footer) = odd;
            (p.even, p.first) = (even, first);
            s.k[i].print = true;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_and_fields() {
        let es = |s: &str| s.to_string();
        let z = zones("&LIzq&C&\"Arial,Bold\"&12Pág. &P de &N&R&A && &F");
        assert_eq!(z, ["Izq", "&\"Arial,Bold\"&12Pág. &P de &N", "&A && &F"].map(String::from));
        assert_eq!(join(&z), "&LIzq&C&\"Arial,Bold\"&12Pág. &P de &N&R&A && &F");
        let t = to_text(&z[1], &es);
        assert_eq!(t, "Pág. &[Página] de &[Páginas]");
        // The format codes that were there come back.
        assert_eq!(from_text(&t, &z[1], &es), z[1]);
        assert_eq!(from_text(&to_text(&z[2], &es), &z[2], &es), z[2]);
        // A plain `&` is text, also when what follows looks like a code.
        assert_eq!(from_text("I&D &[fecha]", "", &es), "I&&D &D");
        assert_eq!(from_text("2026", "&12x", &es), "&12 2026");
        assert_eq!(from_text("", "&12x", &es), "");
        let f = Fields { page: 2, pages: 5, date: "d", time: "t", file: "f", sheet: "H" };
        assert_eq!(printed("&LIzq&C&\"Arial,Bold\"&12&K00FF00Pág. &P de &N&R&A && &F&D&T", &f), ["Izq", "Pág. 2 de 5", "H & fdt"].map(String::from));
        let r = printed_runs("&LA&C&\"Arial,Bold Italic\"&14&KFF0000B&\"-,Regular\"&Bc&R&9D&UE", &f);
        assert_eq!(r[0], [Run { text: "A".into(), ..Default::default() }]);
        assert_eq!(r[1], [Run { text: "B".into(), font: Some("Arial".into()), size: Some(14.), bold: true, italic: true, color: Some(0xFF0000), ..Default::default() }, Run { text: "c".into(), size: Some(14.), bold: true, color: Some(0xFF0000), ..Default::default() }]);
        assert!(r[2].len() == 2 && r[2][0].size == Some(9.) && r[2][1].underline);
        // Broken codes do not break anything.
        for s in ["&", "&\"x", "&K12", "&&&", "&é", "&12"] {
            zones(s);
            to_text(s, &es);
            from_text(s, s, &es);
        }
    }

    #[test]
    fn letters_of_a_zone() {
        let z = "&\"Arial,Bold\"&14&KFF0000&SUno &P";
        let l = look(z);
        assert_eq!((l.font.as_deref(), l.size, l.bold, l.italic, l.color), (Some("Arial"), Some(14.), true, false, Some(0xFF0000)));
        assert_eq!(with_look(z, &l), z);
        // Only what changes is written again, and what is not known stays.
        assert_eq!(with_look(z, &Run { size: Some(9.), ..l.clone() }), "&9&\"Arial,Bold\"&KFF0000&SUno &P");
        assert_eq!(with_look(z, &Run { bold: false, italic: true, font: None, ..l.clone() }), "&\"-,Italic\"&14&KFF0000&SUno &P");
        assert_eq!(with_look(z, &Run::default()), "&SUno &P");
        for to in [Run { size: Some(8.), ..Default::default() }, Run { size: Some(20.), underline: true, color: Some(0x123456), font: Some("Liberation Sans".into()), italic: true, bold: true, ..Default::default() }] {
            for z in ["", "2026", "&P", "&12 2026", "&E&Bx"] {
                let n = with_look(z, &to);
                assert_eq!((look(&n), to_text(&n, &str::to_string).trim().to_string()), (to.clone(), to_text(z, &str::to_string).trim().to_string()), "{z} {n}");
            }
        }
    }

    #[test]
    fn first_and_even_pages_round_trip() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.headers_and_footers(&mut l, 0, ("&LA & B".into(), "&C&P".into()), Some(("&Rpar".into(), String::new())), Some((String::new(), "&Cportada".into()))).unwrap();
        let read = |b: Vec<u8>| Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        let m = read(e.bytes(&l).unwrap());
        assert_eq!(m.sheets[0].print, l.sheets[0].print);
        let p = &m.sheets[0].print;
        assert_eq!([p.header_footer(true, 1), p.header_footer(false, 2), p.header_footer(false, 3)], [("", "&Cportada"), ("&Rpar", ""), ("&LA & B", "&C&P")]);
        // Switched off, one step back.
        e.headers_and_footers(&mut l, 0, ("x".into(), String::new()), None, None).unwrap();
        assert_eq!(read(e.bytes(&l).unwrap()).sheets[0].print.header_footer(true, 1), ("x", ""));
        e.undo(&mut l, false).unwrap();
        assert!(l.sheets[0].print.first.is_some());
        assert!(e.headers_and_footers(&mut l, 0, ("x".repeat(256), String::new()), None, None).is_err());
    }
}
