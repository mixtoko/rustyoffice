//! The document as RTF, for programs that read nothing else: page size and margins, fonts,
//! sizes, colours, bold, italic, underline, strikeout, raised and lowered text, alignment,
//! indents and spacing, lists, links, footnotes and tables (nested ones as text).
//! Changes are shown as accepted, like the other exports.
use crate::ruby::Ruby;
use crate::*;
use std::collections::HashMap;
use std::fmt::Write;

/// Points to twips.
fn tw(pt: f32) -> i64 {
    (pt * 20.).round().clamp(-1e7, 1e7) as i64
}
fn deleted(t: &Run) -> bool {
    t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted)
}
/// Text with the RTF specials escaped and everything past ASCII as `\uN?`.
fn escape(s: &str, o: &mut String) {
    for c in s.chars() {
        match c {
            '\\' | '{' | '}' => {
                o.push('\\');
                o.push(c);
            }
            '\t' => o.push_str("\\tab "),
            '\n' => o.push_str("\\line "),
            c if c.is_control() => {}
            c if c.is_ascii() => o.push(c),
            c => {
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b) {
                    let _ = write!(o, "\\u{}?", *u as i16);
                }
            }
        }
    }
}
fn is_safe_link(d: &str) -> bool {
    let l = d.trim().to_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:")
}

/// Fonts and colours, numbered in order of appearance.
#[derive(Default)]
struct Tables {
    fonts: Vec<Arc<str>>,
    colors: Vec<Color>,
    from_font: HashMap<Arc<str>, usize>,
    from_color: HashMap<Color, usize>,
}
impl Tables {
    fn font(&mut self, f: &Arc<str>) -> usize {
        if let Some(i) = self.from_font.get(f) {
            return *i;
        }
        if self.fonts.len() >= 500 {
            return 0;
        }
        self.fonts.push(f.clone());
        self.from_font.insert(f.clone(), self.fonts.len() - 1);
        self.fonts.len() - 1
    }
    /// Index in the colour table; 0 is the automatic colour.
    fn color(&mut self, c: Color) -> usize {
        if let Some(i) = self.from_color.get(&c) {
            return *i;
        }
        if self.colors.len() >= 500 {
            return 0;
        }
        self.colors.push(c);
        self.from_color.insert(c, self.colors.len());
        self.colors.len()
    }
}

/// The lists in use, numbered in order of appearance.
#[derive(Default)]
struct Lists {
    of: Arc<Numbering>,
    /// `\ls` of each list.
    nums: Vec<i64>,
    index: HashMap<i64, usize>,
}
impl Lists {
    /// `\ls` of a list, if it can be written as one.
    fn number(&mut self, num: i64, level: usize) -> Option<usize> {
        if let Some(i) = self.index.get(&num) {
            return Some(*i);
        }
        if self.nums.len() >= 2000 || self.of.level(num, level).is_none() {
            return None;
        }
        self.nums.push(num);
        self.index.insert(num, self.nums.len());
        Some(self.nums.len())
    }
    /// `\listtable` and `\listoverridetable`.
    fn write(&self, o: &mut String) {
        if self.nums.is_empty() {
            return;
        }
        // Lists with the same definition share it, and so their count.
        let mut ids: HashMap<i64, usize> = HashMap::new();
        let mut over = String::new();
        o.push_str("{\\*\\listtable");
        let mut n = 0;
        for (k, num) in self.nums.iter().enumerate() {
            let shared = self.of.shared(*num);
            let id = match shared.and_then(|a| ids.get(&a)) {
                Some(id) => *id,
                None => {
                    n += 1;
                    if let Some(a) = shared {
                        ids.insert(a, n);
                    }
                    let _ = write!(o, "\n{{\\list\\listtemplateid{n}");
                    for l in 0..9 {
                        self.level(*num, l, o);
                    }
                    let _ = write!(o, "{{\\listname ;}}\\listid{n}}}");
                    n
                }
            };
            let restarts = self.of.restarts(*num);
            let levels = restarts.iter().rposition(Option::is_some).map_or(0, |l| l + 1);
            let _ = write!(over, "\n{{\\listoverride\\listid{id}\\listoverridecount{levels}");
            for (l, r) in restarts.iter().enumerate().take(levels) {
                let start = r.or_else(|| self.of.level(*num, l).map(|x| x.start)).unwrap_or(1);
                let _ = write!(over, "{{\\lfolevel\\listoverridestartat\\levelstartat{}}}", start.clamp(0, 32_767));
            }
            let _ = write!(over, "\\ls{}}}", k + 1);
        }
        let _ = write!(o, "}}\n{{\\*\\listoverridetable{over}}}\n");
    }
    fn level(&self, num: i64, l: usize, o: &mut String) {
        let Some(v) = self.of.level(num, l) else {
            // All nine have to be there: the ones the document lacks are empty.
            let _ = write!(o, "{{\\listlevel\\levelnfc255\\levelnfcn255\\leveljc0\\leveljcn0\\levelfollow2\\levelstartat1{{\\leveltext\\'00;}}{{\\levelnumbers;}}}}");
            return;
        };
        let nfc = match v.format.as_str() {
            "upperRoman" => 1,
            "lowerRoman" => 2,
            "upperLetter" => 3,
            "lowerLetter" => 4,
            "ordinal" => 5,
            "cardinalText" => 6,
            "ordinalText" => 7,
            "chicago" => 9,
            "decimalZero" => 22,
            "bullet" => 23,
            "numberInDash" => 57,
            "none" => 255,
            _ => 0,
        };
        let jc = match v.align {
            Align::Center => 1,
            Align::Right => 2,
            _ => 0,
        };
        let follow = if v.tab { 0 } else if v.space { 1 } else { 2 };
        let _ = write!(o, "{{\\listlevel\\levelnfc{nfc}\\levelnfcn{nfc}\\leveljc{jc}\\leveljcn{jc}\\levelfollow{follow}\\levelstartat{}", v.start.clamp(0, 32_767));
        if v.legal {
            o.push_str("\\levellegal1");
        }
        // The text, with its length first and the levels it shows as characters 0 to 8;
        // then, where those are.
        let (mut text, mut places, mut len) = (String::new(), String::new(), 0);
        let mut it = v.text.chars().map(|c| if nfc == 23 { symbol(c) } else { c }).peekable();
        while let Some(c) = it.next() {
            let level = it.peek().and_then(|d| d.to_digit(10)).filter(|d| c == '%' && nfc != 23 && (1..=9).contains(d));
            let size = level.map_or(c.len_utf16(), |_| 1);
            if len + size > 255 {
                break;
            }
            len += size;
            match level {
                Some(d) => {
                    it.next();
                    let _ = write!(text, "\\'{:02x}", d - 1);
                    let _ = write!(places, "\\'{len:02x}");
                }
                None if c == ';' => text.push_str("\\'3b"),
                None => escape(c.encode_utf8(&mut [0; 4]), &mut text),
            }
        }
        let _ = write!(o, "{{\\leveltext\\'{len:02x}{text};}}{{\\levelnumbers{places};}}");
        for (tag, key) in [("b", "\\b"), ("i", "\\i")] {
            if v.rpr.as_ref().and_then(|r| r.child(tag)).is_some_and(|x| x.active()) {
                o.push_str(key);
            }
        }
        let ind = v.ppr.as_ref().and_then(|p| p.child("ind"));
        let of = |k: &str| ind.and_then(|i| i.num::<i64>(k)).map(|v| v.clamp(-31_680, 31_680));
        let first = of("hanging").map(|h| -h).or(of("firstLine")).unwrap_or(0);
        let _ = write!(o, "\\fi{first}\\li{}}}", of("left").or(of("start")).unwrap_or(0));
    }
}

struct Rtf<'a> {
    /// `None` for blocks without their document: fields and notes are left out.
    d: Option<&'a Document>,
    t: Tables,
    lists: Lists,
    o: String,
}
impl Rtf<'_> {
    fn chunk(&mut self, p: &PropC, text: &str) {
        let f = self.t.font(&p.font);
        let _ = write!(self.o, "{{\\f{f}\\fs{}", (p.size * 2.).round().clamp(2., 3276.) as i64);
        for (on, k) in [(p.bold, "\\b"), (p.italic, "\\i"), (p.underline == Some(Underline::Simple), "\\ul"), (p.underline == Some(Underline::Double), "\\uldb"), (p.underline == Some(Underline::Points), "\\uld"), (p.underline == Some(Underline::Dashed), "\\uldash"), (p.underline == Some(Underline::Thick), "\\ulth"), (p.underline == Some(Underline::Wave), "\\ulwave"), (p.underline == Some(Underline::Words), "\\ulw"), (p.strike, "\\strike"), (p.double_strike, "\\striked1"), (p.caps, "\\caps"), (p.small_caps, "\\scaps"), (p.hidden, "\\v"), (p.position > 0, "\\super"), (p.position < 0, "\\sub")] {
            if on {
                self.o.push_str(k);
            }
        }
        // The words of LibreOffice: Word has none, and leaves them out.
        if let Some((k, c)) = p.overline {
            self.o.push_str(match k {
                Underline::Simple => "\\ol",
                Underline::Double => "\\oldb",
                Underline::Points => "\\old",
                Underline::Dashed => "\\oldash",
                Underline::Thick => "\\olth",
                Underline::Wave => "\\olwave",
                Underline::Words => "\\olw",
            });
            if let Some(c) = c {
                let _ = write!(self.o, "\\olc{}", self.t.color(c));
            }
        }
        if let Some(c) = p.color {
            let _ = write!(self.o, "\\cf{}", self.t.color(c));
        }
        if let Some(c) = p.background {
            let _ = write!(self.o, "\\chcbpat{}", self.t.color(c));
        }
        self.o.push(' ');
        escape(text, &mut self.o);
        self.o.push('}');
    }
    fn paragraph(&mut self, p: &Paragraph, in_table: bool, last_in_cell: bool, level: u8) {
        let no_data = Default::default();
        self.o.push_str("\\pard\\plain");
        if in_table {
            self.o.push_str("\\intbl");
        }
        if p.prop.page_break_before && !in_table {
            self.o.push_str("\\pagebb");
        }
        self.o.push_str(match p.prop.align {
            Align::Center => "\\qc",
            Align::Right => "\\qr",
            Align::Justified | Align::JustifiedCenter => "\\qj",
            Align::JustifiedAll => "\\qd",
            Align::Left => "\\ql",
        });
        let mark = p.mark.as_ref().filter(|_| p.prop.num.is_some());
        let list = p.prop.num.filter(|_| mark.is_some()).and_then(|(n, l)| Some((self.lists.number(n, l)?, l)));
        if let Some((n, l)) = list {
            let _ = write!(self.o, "\\ls{n}\\ilvl{l}");
        }
        let _ = write!(self.o, "\\li{}\\ri{}\\fi{}\\sb{}\\sa{}", tw(p.prop.left), tw(p.prop.right), tw(p.prop.first_line), tw(p.prop.before), tw(p.prop.after));
        match p.prop.line_spacing.as_multiple() {
            LineRule::Multiple(m) if (m - 1.).abs() > 0.01 => {
                let _ = write!(self.o, "\\sl{}\\slmult1", (m.clamp(0.1, 20.) * 240.).round() as i64);
            }
            LineRule::AtLeast(v) => {
                let _ = write!(self.o, "\\sl{}\\slmult0", tw(v));
            }
            LineRule::Exact(v) => {
                let _ = write!(self.o, "\\sl-{}\\slmult0", tw(v));
            }
            _ => {}
        }
        if let Some(n) = p.prop.outline.filter(|n| *n < 9) {
            let _ = write!(self.o, "\\outlinelevel{n}");
        }
        if let Some(c) = p.prop.background {
            let _ = write!(self.o, "\\cbpat{}", self.t.color(c));
        }
        self.o.push(' ');
        if let Some(m) = mark {
            // Programs that know lists skip this text.
            if list.is_some() {
                self.o.push_str("{\\listtext ");
            }
            let after = if m.tab || list.is_none() { "\t" } else if m.space { " " } else { "" };
            self.chunk(&m.prop, &format!("{}{after}", m.text.trim()));
            if list.is_some() {
                self.o.push('}');
            }
        }
        let mut under = 0;
        for (k, t) in p.chunks.iter().enumerate() {
            if deleted(t) || k < under {
                continue;
            }
            if let Some(r) = &t.prop.ruby {
                let n = p.chunks[k..].iter().take_while(|x| Ruby::same(Some(r), x.prop.ruby.as_ref())).count();
                let base: Option<String> = p.chunks[k..k + n].iter().map(|x| if let (RunContent::Text(s), false) = (&x.content, deleted(x)) { Some(s.as_str()) } else { None }).collect();
                if let Some(base) = base {
                    let q = ooxml::ruby::Eq { align: r.align, font: Some(r.prop.font.to_string()), size: Some(r.prop.size), raise: Some(r.raise.unwrap_or(t.prop.size)), guide: r.text.clone(), base };
                    self.o.push_str("{\\field{\\*\\fldinst ");
                    self.chunk(&t.prop, &format!(" {} ", q.write()));
                    self.o.push_str("}{\\fldrslt }}");
                    under = k + n;
                    continue;
                }
            }
            match &t.content {
                RunContent::Text(x) => match t.prop.link.as_deref().filter(|d| is_safe_link(d)) {
                    Some(d) => {
                        self.o.push_str("{\\field{\\*\\fldinst HYPERLINK \"");
                        escape(&d.replace(['"', '\\'], ""), &mut self.o);
                        self.o.push_str("\"}{\\fldrslt ");
                        self.chunk(&t.prop, x);
                        self.o.push_str("}}");
                    }
                    None => self.chunk(&t.prop, x),
                },
                RunContent::Tab => self.o.push_str("\\tab "),
                RunContent::LineBreak => self.o.push_str("\\line "),
                RunContent::PageBreak if !in_table => self.o.push_str("\\page "),
                RunContent::ColumnBreak if !in_table => self.o.push_str("\\column "),
                RunContent::PageNum => self.o.push_str("{\\field{\\*\\fldinst PAGE}{\\fldrslt 1}}"),
                RunContent::PageCount => self.o.push_str("{\\field{\\*\\fldinst NUMPAGES}{\\fldrslt 1}}"),
                RunContent::Field(f) if f.page_instruction().is_some() => {
                    let _ = write!(self.o, "{{\\field{{\\*\\fldinst{}}}{{\\fldrslt {}}}}}", f.page_instruction().unwrap_or_default().trim_end().replace("\\*", "\\\\*"), f.cached.trim().chars().filter(char::is_ascii_alphanumeric).collect::<String>());
                }
                RunContent::Field(f) => self.chunk(&t.prop, &f.value(self.d.map_or(&no_data, |d| &d.field_data), crate::lang::name(t.prop.lang).as_deref().unwrap_or("es-ES"))),
                // Notes inside notes or too deep are left out.
                RunContent::Note(i) if level == 0 => {
                    if let Some(n) = self.d.and_then(|d| d.notes.get(*i)) {
                        // One without a number has its own mark as text, here and in the note.
                        let number = if n.mark.is_empty() { "" } else { "{\\super\\chftn}" };
                        let _ = write!(self.o, "{number}{{\\footnote{} \\pard\\plain{number} ", if n.final_ { "\\ftnalt" } else { "" });
                        self.blocks(&n.blocks, false, 1);
                        self.o.push('}');
                    }
                }
                _ => {}
            }
        }
        self.o.push_str(if last_in_cell { "\\cell\n" } else { "\\par\n" });
    }
    fn table(&mut self, t: &Table, level: u8) {
        for f in t.rows.iter().filter(|f| !f.deleted).take(10_000) {
            self.o.push_str("\\trowd\\trgaph108");
            if let Some(f) = &t.float {
                self.o += &placed(f);
            }
            if f.header {
                self.o.push_str("\\trhdr");
            }
            if f.height > 0. {
                let _ = write!(self.o, "\\trrh{}{}", if f.exact { "-" } else { "" }, tw(f.height));
            }
            // Right edge of each cell, from the grid.
            let mut col = f.before;
            let mut x: f32 = t.grid.iter().take(col).sum();
            let mut borders = vec![];
            for c in &f.cells {
                let w: f32 = t.grid.iter().skip(col).take(c.columns.max(1)).sum();
                x += if w > 0. { w } else { c.width.unwrap_or(72.) };
                col += c.columns.max(1);
                borders.push((x, c.background, c.union));
            }
            for (x, background, union) in borders {
                self.o.push_str("\\clbrdrt\\brdrs\\brdrw10\\clbrdrl\\brdrs\\brdrw10\\clbrdrb\\brdrs\\brdrw10\\clbrdrr\\brdrs\\brdrw10");
                match union {
                    UnionV::Start => self.o.push_str("\\clvmgf"),
                    UnionV::Continue => self.o.push_str("\\clvmrg"),
                    UnionV::No => {}
                }
                if let Some(c) = background {
                    let _ = write!(self.o, "\\clcbpat{}", self.t.color(c));
                }
                let _ = write!(self.o, "\\cellx{}", tw(x));
            }
            self.o.push('\n');
            for c in &f.cells {
                let ps: Vec<&Block> = c.blocks.iter().filter(|b| !b.is_deleted()).collect();
                if ps.is_empty() {
                    self.o.push_str("\\pard\\plain\\intbl \\cell\n");
                }
                for (k, b) in ps.iter().enumerate() {
                    let last = k + 1 == ps.len();
                    match b {
                        Block::Paragraph(p) => self.paragraph(p, true, last, level),
                        // RTF nests tables in its own way: these go as text, a row per line.
                        Block::Table(t) => {
                            let mut s = String::new();
                            table_text(t, &mut s, 0);
                            self.o.push_str("\\pard\\plain\\intbl ");
                            escape(s.trim_end(), &mut self.o);
                            self.o.push_str(if last { "\\cell\n" } else { "\\par\n" });
                        }
                    }
                }
            }
            self.o.push_str("\\row\n");
        }
        self.o.push_str("\\pard\n");
    }
    fn blocks(&mut self, v: &[Block], in_table: bool, level: u8) {
        for b in v.iter().filter(|b| !b.is_deleted()) {
            match b {
                Block::Paragraph(p) => self.paragraph(p, in_table, false, level),
                Block::Table(t) => self.table(t, level),
            }
        }
    }
}
/// The place of a table with the text round it, in each of its rows.
fn placed(f: &crate::typography::TableFloat) -> String {
    use crate::{Place, RelativeTo};
    let mut o = String::new();
    for (k, v) in ["Top", "Right", "Bottom", "Left"].iter().zip(f.distance) {
        let _ = write!(o, "\\tdfrmtxt{k}{}", tw(v));
    }
    for ((from, at), axis, text, sides) in [(f.h, 'x', "\\tphcol", ["l", "c", "r"]), (f.v, 'y', "\\tpvpara", ["t", "c", "b"])] {
        o.push_str(match (from, axis) {
            (RelativeTo::Text, _) => text,
            (RelativeTo::Margin, 'x') => "\\tphmrg",
            (RelativeTo::Margin, _) => "\\tpvmrg",
            (RelativeTo::Page, 'x') => "\\tphpg",
            (RelativeTo::Page, _) => "\\tpvpg",
        });
        let _ = match at {
            Place::Aligned(k) => write!(o, "\\tpos{axis}{}", sides[(k * 2.).round().clamp(0., 2.) as usize]),
            // Across, that of the letters of the first cell, with the margin of all of them here.
            Place::Offset(v) => {
                let v = v + if axis == 'x' { 5.4 } else { 0. };
                write!(o, "\\tpos{}{axis}{}", if v < 0. { "neg" } else { "" }, tw(v))
            }
        };
    }
    if !f.overlap {
        o.push_str("\\tabsnoovrlp1");
    }
    o
}
/// A nested table as text: cells by tabs, rows by lines.
fn table_text(t: &Table, s: &mut String, level: u8) {
    for f in t.rows.iter().filter(|f| !f.deleted).take(10_000) {
        for (i, c) in f.cells.iter().enumerate() {
            if i > 0 {
                s.push('\t');
            }
            for (k, b) in c.blocks.iter().enumerate() {
                if k > 0 {
                    s.push(' ');
                }
                match b {
                    Block::Paragraph(p) => p.chunks.iter().filter(|t| !deleted(t)).for_each(|t| match &t.content {
                        RunContent::Text(x) => s.push_str(x),
                        RunContent::Tab | RunContent::LineBreak => s.push(' '),
                        _ => {}
                    }),
                    Block::Table(t) if level < 8 => {
                        let mut x = String::new();
                        table_text(t, &mut x, level + 1);
                        s.push_str(&x.replace(['\n', '\t'], " "));
                    }
                    Block::Table(_) => {}
                }
            }
        }
        s.push('\n');
    }
}

/// The whole document in RTF.
pub fn rtf(d: &Document) -> String {
    let mut r = Rtf { d: Some(d), t: Tables::default(), lists: Lists { of: d.lists.clone(), ..Default::default() }, o: String::new() };
    if let Some(s) = d.sections.first() {
        let _ = writeln!(r.o, "\\paperw{}\\paperh{}\\margt{}\\margr{}\\margb{}\\margl{}", tw(s.width), tw(s.height), tw(s.margin[0]), tw(s.margin[1]), tw(s.margin[2]), tw(s.margin[3]));
    }
    for (i, s) in d.sections.iter().enumerate() {
        if i > 0 {
            let _ = write!(r.o, "\\sect\\sectd\\pgwsxn{}\\pghsxn{}\\margtsxn{}\\margrsxn{}\\margbsxn{}\\marglsxn{}", tw(s.width), tw(s.height), tw(s.margin[0]), tw(s.margin[1]), tw(s.margin[2]), tw(s.margin[3]));
        }
        if s.columns > 1 {
            let _ = write!(r.o, "\\cols{}\\colsx{}", s.columns.min(20), tw(s.column_gap));
        }
        r.o.push('\n');
        r.blocks(&s.blocks, false, 0);
    }
    r.end()
}
/// Some blocks in RTF, for the clipboard: no page, no notes.
pub fn blocks(v: &[Block], lists: Arc<Numbering>) -> String {
    let mut r = Rtf { d: None, t: Tables::default(), lists: Lists { of: lists, ..Default::default() }, o: String::new() };
    r.blocks(v, false, 0);
    // Part of a paragraph is pasted into the line, without a new one.
    if let ([Block::Paragraph(_)], Some(n)) = (v, r.o.strip_suffix("\\par\n").map(str::len)) {
        r.o.truncate(n);
    }
    r.end()
}
impl Rtf<'_> {
/// The whole file: the tables that gathered while writing go before the text.
fn end(self) -> String {
    let mut r = self;
    let mut header = String::from("{\\rtf1\\ansi\\ansicpg1252\\deff0\\uc1\n{\\fonttbl");
    if r.t.fonts.is_empty() {
        r.t.fonts.push("Calibri".into());
    }
    for (i, f) in r.t.fonts.iter().enumerate() {
        let _ = write!(header, "{{\\f{i}\\fnil ");
        escape(&f.replace(';', ""), &mut header);
        header.push_str(";}");
    }
    header.push_str("}\n{\\colortbl;");
    for c in &r.t.colors {
        let _ = write!(header, "\\red{}\\green{}\\blue{};", c >> 16 & 255, c >> 8 & 255, c & 255);
    }
    header.push_str("}\n");
    r.lists.write(&mut header);
    header.push_str("\\viewkind4\n");
    header.push_str(&r.o);
    header.push_str("}\n");
    header
}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Editor, CharFormat};

    #[test]
    fn format_tables_notes_and_letters() {
        let mut e = Editor::blank();
        let s = e.start();
        let s = e.write((s, s), "Hola ", &[]).unwrap();
        let s = e.write(s, "negrita", &[CharFormat::Bold(true), CharFormat::Color(Some(0xC00000))]).unwrap();
        let s = e.write(s, " {año} \\ 日€", &[CharFormat::Bold(false), CharFormat::Color(None)]).unwrap();
        let s = e.insert_note(s, false).unwrap();
        let s = e.write(s, "La nota", &[]).unwrap();
        let _ = s;
        let begin = e.start();
        let s = e.insert_table((begin, begin), 2, 2).unwrap();
        e.write(s, "celda", &[]).unwrap();
        let r = rtf(&e.doc);
        assert!(r.starts_with("{\\rtf1") && r.ends_with("}\n"));
        assert_eq!(r.matches('{').count() - r.matches("\\{").count(), r.matches('}').count() - r.matches("\\}").count(), "balanced groups");
        assert!(r.contains("\\b ") || r.contains("\\b\\cf1 "), "{r}");
        assert!(r.contains("\\red192\\green0\\blue0;"));
        assert!(r.contains("\\{a\\u241?o\\} \\\\ \\u26085?\\u8364?"), "{r}");
        assert!(r.contains("{\\footnote") && r.contains("La nota"));
        assert_eq!(r.matches("\\row").count(), 2);
        assert_eq!(r.matches("\\cell\n").count(), 4);
        assert!(r.contains("\\paperw11906") || r.contains("\\paperw12240"), "page size in twips");
    }

    #[test]
    fn chars_outside_basic_plane() {
        let mut o = String::new();
        escape("😀", &mut o);
        assert_eq!(o, "\\u-10179?\\u-8704?");
    }
}
