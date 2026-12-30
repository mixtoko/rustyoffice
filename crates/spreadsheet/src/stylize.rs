//! Creates new styles in `styles.xml` from the existing ones.
use crate::styles::{HAlign, VAlign, Stroke};
use crate::dump::insert;
use ooxml::theme::picked::sml_text;
use ooxml::tree::{Tree, Elem, Child};
use ooxml::{Error, Package};
use std::collections::HashMap;

pub mod cell_styles;
mod look;

#[derive(Clone, Debug, PartialEq)]
pub enum Restyle {
    Bold(bool),
    Italic(bool),
    Underline(bool),
    /// Underlined, with two lines and with those of accounting.
    Underlined { double: bool, accounting: bool },
    Strike(bool),
    Size(f32),
    /// The next size or, with a negative one, the one before: each letter from its own.
    Grow(i32),
    Font(String),
    /// Without a color, the automatic one.
    Color(Option<u32>),
    Fill(Option<u32>),
    /// A pattern or a gradient.
    Fancy(crate::styles::Fancy),
    /// TRUE and FALSE are seen as a box.
    Checkbox(bool),
    HAlign(HAlign),
    VAlign(VAlign),
    Fit(bool),
    /// Code in English.
    Format(String),
    Decimals(i32),
    /// Left, right, top and bottom: set, remove or leave.
    Borders([Option<bool>; 4]),
    /// A side with its line style and its color, or no border.
    Border(BorderSide, Option<(Stroke, u32)>),
    /// The line, the colour or both of a side, only where there is one.
    BorderLine(BorderSide, Option<Stroke>, Option<u32>),
    /// All the borders of another style, at that position of `cellXfs`.
    BordersOf(u16),
    Indent(u32),
    /// Degrees from -90 to 90, or 255 for stacked text.
    Rotation(i16),
    Shrink(bool),
    /// 1 superscript, -1 subscript.
    Position(i8),
    /// Locked when the sheet is protected.
    Locked(bool),
    HideFormula(bool),
    Clear,
    /// The named style at that position of `cellStyleXfs`, with the parts of a format that it has.
    NamedStyle(u16),
}
impl Restyle {
    /// The colour it gives.
    pub(crate) fn color(&self) -> Option<u32> {
        match self {
            Restyle::Color(c) | Restyle::Fill(c) => *c,
            Restyle::Border(_, b) => b.map(|b| b.1),
            Restyle::BorderLine(_, _, c) => *c,
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BorderSide {
    Left,
    Right,
    Up,
    Down,
    DiagDown,
    DiagUp,
}
impl BorderSide {
    /// Its element, and for a diagonal the attribute that shows it.
    fn names(self) -> (&'static str, Option<&'static str>) {
        match self {
            BorderSide::Left => ("left", None),
            BorderSide::Right => ("right", None),
            BorderSide::Up => ("top", None),
            BorderSide::Down => ("bottom", None),
            BorderSide::DiagDown => ("diagonal", Some("diagonalDown")),
            BorderSide::DiagUp => ("diagonal", Some("diagonalUp")),
        }
    }
}
/// Name of the underline in the XML, unless it is the usual one.
pub(crate) fn underline_name(double: bool, accounting: bool) -> Option<&'static str> {
    match (double, accounting) {
        (false, false) => None,
        (true, false) => Some("double"),
        (false, true) => Some("singleAccounting"),
        (true, true) => Some("doubleAccounting"),
    }
}
/// Name of the line style in the XML.
pub(crate) fn border_style_name(t: Stroke) -> &'static str {
    match t {
        Stroke::Thin => "thin",
        Stroke::Medium => "medium",
        Stroke::Thick => "thick",
        Stroke::Double => "double",
        Stroke::Points => "dotted",
        Stroke::Dashed => "dashed",
        Stroke::Hair => "hair",
        Stroke::DashDot => "dashDot",
        Stroke::DashDotDot => "dashDotDot",
        Stroke::MediumDashed => "mediumDashed",
        Stroke::MediumDashDot => "mediumDashDot",
        Stroke::MediumDashDotDot => "mediumDashDotDot",
        Stroke::SlantDashDot => "slantDashDot",
    }
}

#[derive(Clone)]
pub(crate) struct Sheets {
    pub part: String,
    pub tree: Tree,
    pub is_modified: bool,
    /// What there is, by what it says, to add thousands one after another.
    said: Said,
    /// The number that a format has to say to be a checkbox, once there is one.
    pub checkbox: Option<u32>,
}
/// The elements of each list, as written, with their positions.
#[derive(Clone, Default)]
struct Said {
    /// With how many the list has.
    lists: HashMap<String, (HashMap<String, usize>, usize)>,
    /// The numbers of the codes of formats, and the highest one.
    formats: Option<(HashMap<String, u32>, i64)>,
}
const ORDER: &[&str] = &["numFmts", "fonts", "fills", "borders", "cellStyleXfs", "cellXfs", "cellStyles", "dxfs", "tableStyles", "colors", "extLst"];
const SIDES: &[&str] = &["start", "left", "end", "right", "top", "bottom", "diagonal", "vertical", "horizontal"];
pub(crate) const FONT: &[&str] = &["b", "i", "strike", "condense", "extend", "outline", "shadow", "u", "vertAlign", "sz", "color", "name", "family", "charset", "scheme"];

impl Sheets {
    pub fn open(q: &mut Package, workbook: &str) -> Result<Sheets, Error> {
        let rels = q.relationships(workbook);
        let part = rels.values().find(|r| r.kind == "styles").map(|r| r.target.clone());
        let part = match part {
            Some(p) => p,
            None => {
                // Its letters are not those of the theme there may be.
                let b = crate::blank::template("a").part("xl/styles.xml")?;
                let b = String::from_utf8_lossy(&b).replace("<scheme val=\"minor\"/>", "").into_bytes();
                crate::structure::add_part(q, workbook, "xl/styles.xml", b, "styles", "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml")?;
                "xl/styles.xml".into()
            }
        };
        let mut tree = Tree::read(&q.part(&part)?)?;
        let pre = tree.root.prefix().to_string();
        let pre = if pre.is_empty() { pre } else { pre + ":" };
        // With the minimal lists always present.
        for (n, x) in [
            ("fonts", "<@font><@sz val=\"11\"/><@name val=\"Calibri\"/></@font>"),
            ("fills", "<@fill><@patternFill patternType=\"none\"/></@fill><@fill><@patternFill patternType=\"gray125\"/></@fill>"),
            ("borders", "<@border><@left/><@right/><@top/><@bottom/><@diagonal/></@border>"),
            ("cellXfs", "<@xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/>"),
        ] {
            if tree.root.child(n).is_none_or(|e| e.elems().next().is_none()) {
                tree.root.remove(n);
                let e = tree.from_text(&format!("<@{n}>{x}</@{n}>").replace('@', &pre));
                insert(&mut tree.root, e, ORDER);
            }
        }
        Ok(Sheets { part, tree, is_modified: false, said: Said::default(), checkbox: None })
    }
    fn pre(&self) -> String {
        let p = self.tree.root.prefix();
        if p.is_empty() { String::new() } else { format!("{p}:") }
    }
    fn elem(&self, list: &str, i: usize) -> Option<Elem> {
        self.tree.root.child(list)?.elems().nth(i).cloned()
    }
    /// The items of the font of a style, as they are written in a run of text.
    pub fn font_items(&self, style: u16) -> Vec<(Box<str>, Box<str>)> {
        let x = self.elem("cellXfs", style as usize).or_else(|| self.elem("cellXfs", 0));
        let id = x.and_then(|x| x.attr("fontId")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let Some(f) = self.elem("fonts", id).or_else(|| self.elem("fonts", 0)) else { return vec![] };
        f.elems()
            .filter(|e| matches!(e.local(), "b" | "i" | "strike" | "condense" | "extend" | "outline" | "shadow" | "u" | "vertAlign" | "sz" | "color" | "name" | "family" | "charset" | "scheme"))
            .map(|e| {
                let a: String = e.attributes().iter().filter(|a| !a.0.contains(':')).map(|a| format!(" {}=\"{}\"", a.0, ooxml::tree::escape(&a.1))).collect();
                (if e.local() == "name" { "rFont" } else { e.local() }.into(), a.into())
            })
            .collect()
    }
    /// Adds the element if there is no equal one. Returns its position.
    fn put(&mut self, list: &str, e: Elem) -> Result<usize, String> {
        let t = |e: &Elem| {
            #[cfg(test)]
            crate::edit::STYLES_READ.set(crate::edit::STYLES_READ.get() + 1);
            let mut s = String::new();
            e.write(&mut s);
            s
        };
        let new = t(&e);
        let l = self.tree.root.child_mut(list).ok_or("estilos dañados")?;
        let (said, count) = self.said.lists.entry(list.into()).or_insert_with(|| {
            let mut m = HashMap::new();
            for (i, x) in l.elems().enumerate() {
                m.entry(t(x)).or_insert(i);
            }
            (m, l.elems().count())
        });
        if let Some(i) = said.get(&new) {
            return Ok(*i);
        }
        let n = *count;
        if n >= 64_000 {
            return Err("El libro ya tiene demasiados formatos distintos".into());
        }
        said.insert(new, n);
        *count += 1;
        l.children.push(Child::E(e));
        l.set_attr("count", &(n + 1).to_string());
        self.is_modified = true;
        Ok(n)
    }
    /// After changing what a list has without [`Sheets::put`].
    pub fn forget_said(&mut self) {
        self.said = Said::default();
    }
    /// Differential format for a conditional rule. Returns its number.
    pub fn dxf(&mut self, f: &crate::rules::Format) -> Result<usize, String> {
        let pre = self.pre();
        if self.tree.root.child("dxfs").is_none() {
            let mut e = self.tree.new(&format!("{pre}dxfs"));
            e.set_attr("count", "0");
            insert(&mut self.tree.root, e, ORDER);
        }
        let mut font = String::new();
        for (on, n) in [(f.bold, "b"), (f.italic, "i"), (f.strike, "strike")] {
            if on {
                font += &format!("<{pre}{n}/>");
            }
        }
        if f.underline {
            font += &format!("<{pre}u/>");
        }
        if let Some(c) = f.color {
            font += &format!("<{pre}color{}/>", sml_text(c));
        }
        let mut x = String::new();
        if !font.is_empty() {
            x += &format!("<{pre}font>{font}</{pre}font>");
        }
        if let Some(c) = f.fill {
            x += &format!("<{pre}fill><{pre}patternFill><{pre}bgColor{}/></{pre}patternFill></{pre}fill>", sml_text(c));
        }
        let e = self.tree.from_text(&format!("<{pre}dxf>{x}</{pre}dxf>"));
        self.put("dxfs", e)
    }
    /// Differential format for a filter by colour. Whatever is coloured, it goes in the fill;
    /// without a colour it means no background, or the automatic colour.
    pub fn filter_dxf(&mut self, color: Option<u32>) -> Result<usize, String> {
        let pre = self.pre();
        let fill = match color.map(|c| c & 0xFFFFFF) {
            Some(c) => format!("<{pre}patternFill patternType=\"solid\"><{pre}fgColor rgb=\"FF{c:06X}\"/><{pre}bgColor rgb=\"FF{c:06X}\"/></{pre}patternFill>"),
            None => format!("<{pre}patternFill patternType=\"none\"/>"),
        };
        let e = self.tree.from_text(&format!("<{pre}dxf><{pre}fill>{fill}</{pre}fill></{pre}dxf>"));
        self.add_dxf(e)
    }
    /// A differential format, and its place in the list.
    pub(crate) fn add_dxf(&mut self, e: Elem) -> Result<usize, String> {
        let pre = self.pre();
        if self.tree.root.child("dxfs").is_none() {
            let l = self.tree.from_text(&format!("<{pre}dxfs count=\"0\"/>"));
            insert(&mut self.tree.root, l, ORDER);
        }
        self.put("dxfs", e)
    }
    pub(crate) fn add_table_style(&mut self, x: &str) {
        let pre = self.pre();
        if self.tree.root.child("tableStyles").is_none() {
            let l = self.tree.from_text(&format!("<{pre}tableStyles count=\"0\"/>"));
            insert(&mut self.tree.root, l, ORDER);
        }
        let e = self.tree.from_text(x);
        if let Some(l) = self.tree.root.child_mut("tableStyles") {
            l.children.push(Child::E(e));
            let n = l.elems().count();
            l.set_attr("count", &n.to_string());
        }
    }
    fn code(&self, id: u32) -> String {
        let own = self.tree.root.child("numFmts").and_then(|l| l.elems().find(|f| f.attr("numFmtId").and_then(|i| i.parse().ok()) == Some(id)).and_then(|f| f.attr("formatCode")));
        own.unwrap_or_else(|| ooxml::format::builtin(id).unwrap_or("General").into())
    }
    fn format_id(&mut self, c: &str) -> Result<u32, String> {
        // The built-in ones that do not depend on the language.
        if let Some(i) = [0, 1, 2, 3, 4, 9, 10, 11, 14, 16, 17, 20, 21, 22, 49].into_iter().find(|i| ooxml::format::builtin(*i) == Some(c)) {
            return Ok(i);
        }
        // The system short date as the locale writes it is that same built-in.
        if let Some(i) = [14, 22].into_iter().find(|i| ooxml::format::Format::builtin(*i).local_code() == c) {
            return Ok(i);
        }
        let pre = self.pre();
        if self.tree.root.child("numFmts").is_none() {
            let e = self.tree.new(&format!("{pre}numFmts"));
            insert(&mut self.tree.root, e, ORDER);
        }
        let l = self.tree.root.child("numFmts").ok_or("estilos dañados")?;
        let id = |f: &Elem| f.attr("numFmtId").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0);
        let (codes, last) = self.said.formats.get_or_insert_with(|| {
            let mut m = HashMap::new();
            // One that says more than its code (`odf`, `numbers::whole`) is not what is being asked for.
            for f in l.elems().filter(|f| f.plain_attr("ro:odf").is_none()) {
                if let Some(c) = f.attr("formatCode") {
                    m.entry(c.to_string()).or_insert(id(f));
                }
            }
            (m, l.elems().map(|f| id(f) as i64).max().unwrap_or(0))
        });
        if let Some(n) = codes.get(c) {
            return Ok(*n);
        }
        let n = match *last {
            last if last >= u16::MAX as i64 => ooxml::parts::free_number(l.elems().map(|f| id(f) as i64), 164, u16::MAX as i64),
            last => (last + 1).max(164),
        } as u32;
        let mut e = self.tree.new(&format!("{pre}numFmt"));
        e.set_attr("numFmtId", &n.to_string());
        e.set_attr("formatCode", c);
        self.put("numFmts", e)?;
        if let Some((codes, last)) = &mut self.said.formats {
            codes.insert(c.into(), n);
            *last = (*last).max(n as i64);
        }
        Ok(n)
    }
    /// Style `s` of another workbook, in this one. `ours` makes an element of its file be of this one.
    pub fn adopt(&mut self, from: &Sheets, s: u16, ours: impl Fn(&mut Elem, &str, &str)) -> Result<u16, String> {
        let pre = (from.pre(), self.pre());
        let mut x = from.elem("cellXfs", s as usize).ok_or("estilos dañados")?;
        ours(&mut x, &pre.0, &pre.1);
        // Its number is of the other book.
        not_a_checkbox(&mut x);
        let num = |x: &Elem, k: &str| x.attr(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        for (list, k) in [("fonts", "fontId"), ("fills", "fillId"), ("borders", "borderId")] {
            let mut e = from.elem(list, num(&x, k) as usize).or_else(|| from.elem(list, 0)).ok_or("estilos dañados")?;
            ours(&mut e, &pre.0, &pre.1);
            let e = self.tree.copy(&e);
            let n = self.put(list, e)?;
            x.set_attr(k, &n.to_string());
        }
        let id = num(&x, "numFmtId");
        // The built-in ones are the same everywhere.
        let id = if id < 164 && ooxml::format::builtin(id).is_some() { id } else { self.format_id(&from.code(id))? };
        x.set_attr("numFmtId", &id.to_string());
        // What it had from its named style, it has by itself.
        x.set_attr("xfId", "0");
        for k in ["applyNumberFormat", "applyFont", "applyFill", "applyBorder", "applyAlignment", "applyProtection"] {
            x.set_attr(k, "1");
        }
        let x = self.tree.copy(&x);
        self.put("cellXfs", x).map(|i| i as u16)
    }
    /// The same with a differential format. `None` if there is no such one.
    pub fn adopt_dxf(&mut self, from: &Sheets, k: usize, ours: impl Fn(&mut Elem, &str, &str)) -> Result<Option<usize>, String> {
        let Some(mut x) = from.elem("dxfs", k) else { return Ok(None) };
        ours(&mut x, &from.pre(), &self.pre());
        if let Some(f) = x.child("numFmt") {
            let id = f.attr("numFmtId").and_then(|v| v.parse().ok()).unwrap_or(0);
            let code = f.attr("formatCode").unwrap_or_else(|| from.code(id));
            let new = self.format_id(&code)?;
            if let Some(f) = x.child_mut("numFmt") {
                f.set_attr("numFmtId", &new.to_string());
                f.set_attr("formatCode", &code);
            }
        }
        let x = self.tree.copy(&x);
        self.add_dxf(x).map(Some)
    }
    /// Style `s` with a note of the one it was made from (see `for_ods`).
    pub fn marked(&mut self, s: u16, base: u16) -> Result<u16, String> {
        let mut x = self.elem("cellXfs", s as usize).ok_or("estilos dañados")?;
        x.set_attr("roBase", &base.to_string());
        self.put("cellXfs", x).map(|i| i as u16)
    }
    /// Style like `base` but with that change.
    pub fn derive(&mut self, base: u16, what: &Restyle) -> Result<u16, String> {
        let pre = self.pre();
        let mut x = self.elem("cellXfs", base as usize).or_else(|| self.elem("cellXfs", 0)).ok_or("estilos dañados")?;
        let num = |x: &Elem, k: &str| x.attr(k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        use Restyle::*;
        match what {
            Clear => return Ok(0),
            NamedStyle(k) => return self.named_xf(base, *k).map(|i| i as u16),
            Bold(_) | Italic(_) | Underline(_) | Underlined { .. } | Strike(_) | Size(_) | Grow(_) | Font(_) | Color(_) | Position(_) => {
                let mut f = self.elem("fonts", num(&x, "fontId")).or_else(|| self.elem("fonts", 0)).ok_or("estilos dañados")?;
                let now = f.child("sz").and_then(|s| s.attr("val")?.parse::<f32>().ok()).unwrap_or(11.);
                let mut mark = |n: &str, on: bool, v: Vec<(&str, String)>| {
                    f.remove(n);
                    if on {
                        let mut e = self.tree.new(&format!("{pre}{n}"));
                        for (k, v) in v {
                            e.set_attr(k, &v);
                        }
                        insert(&mut f, e, FONT);
                    }
                };
                match what {
                    Bold(b) => mark("b", *b, vec![]),
                    Italic(b) => mark("i", *b, vec![]),
                    Underline(b) => mark("u", *b, vec![]),
                    Underlined { double, accounting } => mark("u", true, underline_name(*double, *accounting).map(|n| ("val", n.into())).into_iter().collect()),
                    Strike(b) => mark("strike", *b, vec![]),
                    Size(t) => mark("sz", true, vec![("val", t.clamp(1., 409.).to_string())]),
                    Grow(d) => mark("sz", true, vec![("val", ooxml::letter_sizes::step(now, *d).clamp(1., 409.).to_string())]),
                    Font(n) => {
                        mark("name", true, vec![("val", n.clone())]);
                        mark("scheme", false, vec![]);
                        mark("family", false, vec![]);
                        mark("charset", false, vec![]);
                    }
                    Color(c) => mark("color", c.is_some(), c.map_or(vec![], ooxml::theme::picked::sml)),
                    Position(p) => mark("vertAlign", *p != 0, vec![("val", if *p > 0 { "superscript" } else { "subscript" }.into())]),
                    _ => {}
                }
                let i = self.put("fonts", f)?;
                x.set_attr("fontId", &i.to_string());
                x.set_attr("applyFont", "1");
            }
            Fill(c) => {
                let i = match c {
                    None => 0,
                    Some(c) => {
                        let e = self.tree.from_text(&format!("<{pre}fill><{pre}patternFill patternType=\"solid\"><{pre}fgColor{}/><{pre}bgColor indexed=\"64\"/></{pre}patternFill></{pre}fill>", sml_text(*c)));
                        self.put("fills", e)?
                    }
                };
                x.set_attr("fillId", &i.to_string());
                x.set_attr("applyFill", "1");
            }
            Fancy(f) => {
                let e = self.tree.from_text(&fancy_text(&pre, f));
                let i = self.put("fills", e)?;
                x.set_attr("fillId", &i.to_string());
                x.set_attr("applyFill", "1");
            }
            Checkbox(on) => {
                not_a_checkbox(&mut x);
                if *on {
                    let i = self.checkbox.ok_or("estilos dañados")?;
                    let e = self.tree.from_text(&format!("<{pre}ext uri=\"{}\" xmlns:xfpb=\"{}\"><xfpb:xfComplement i=\"{i}\"/></{pre}ext>", crate::checkboxes::URI, crate::checkboxes::NS));
                    if x.child("extLst").is_none() {
                        let l = self.tree.new(&format!("{pre}extLst"));
                        x.children.push(Child::E(l));
                    }
                    x.child_mut("extLst").ok_or("estilos dañados")?.children.push(Child::E(e));
                }
            }
            Borders(l) => {
                let mut b = self.elem("borders", num(&x, "borderId")).or_else(|| self.elem("borders", 0)).ok_or("estilos dañados")?;
                for (n, v) in ["left", "right", "top", "bottom"].iter().zip(l) {
                    let Some(v) = v else { continue };
                    b.remove(n);
                    let e = if *v { format!("<{pre}{n} style=\"thin\"><{pre}color auto=\"1\"/></{pre}{n}>") } else { format!("<{pre}{n}/>") };
                    let e = self.tree.from_text(&e);
                    insert(&mut b, e, SIDES);
                }
                let i = self.put("borders", b)?;
                x.set_attr("borderId", &i.to_string());
                x.set_attr("applyBorder", "1");
            }
            Border(side, t) => {
                let mut b = self.elem("borders", num(&x, "borderId")).or_else(|| self.elem("borders", 0)).ok_or("estilos dañados")?;
                let (n, diag) = side.names();
                // Both diagonals share the line style: removing one does not delete the other.
                let another = diag.map(|d| if d == "diagonalDown" { "diagonalUp" } else { "diagonalDown" });
                let remaining = another.is_some_and(|o| matches!(b.attr(o).as_deref(), Some("1" | "true")));
                if let Some(d) = diag {
                    if t.is_some() { b.set_attr(d, "1") } else { b.remove_attr(d) }
                }
                if t.is_some() || !remaining {
                    b.remove(n);
                    let e = match t {
                        Some((k, c)) => format!("<{pre}{n} style=\"{}\"><{pre}color{}/></{pre}{n}>", border_style_name(*k), sml_text(*c)),
                        None => format!("<{pre}{n}/>"),
                    };
                    let e = self.tree.from_text(&e);
                    insert(&mut b, e, SIDES);
                }
                let i = self.put("borders", b)?;
                x.set_attr("borderId", &i.to_string());
                x.set_attr("applyBorder", "1");
            }
            BorderLine(side, line, color) => {
                let mut b = self.elem("borders", num(&x, "borderId")).or_else(|| self.elem("borders", 0)).ok_or("estilos dañados")?;
                let (n, diag) = side.names();
                let on = diag.is_none_or(|d| matches!(b.attr(d).as_deref(), Some("1" | "true")));
                if let Some(e) = b.child_mut(n).filter(|e| on && e.attr("style").is_some_and(|s| s != "none")) {
                    if let Some(k) = line {
                        e.set_attr("style", border_style_name(*k));
                    }
                    if let Some(c) = color {
                        e.remove("color");
                        e.children.insert(0, Child::E(self.tree.from_text(&format!("<{pre}color{}/>", sml_text(*c)))));
                    }
                    let i = self.put("borders", b)?;
                    x.set_attr("borderId", &i.to_string());
                    x.set_attr("applyBorder", "1");
                }
            }
            BordersOf(k) => {
                let of = self.elem("cellXfs", *k as usize).map_or(0, |o| num(&o, "borderId"));
                if num(&x, "borderId") != of {
                    x.set_attr("borderId", &of.to_string());
                    x.set_attr("applyBorder", "1");
                }
            }
            Locked(_) | HideFormula(_) => {
                if x.child("protection").is_none() {
                    let e = self.tree.new(&format!("{pre}protection"));
                    x.children.push(Child::E(e));
                }
                let p = x.child_mut("protection").ok_or("estilos dañados")?;
                match what {
                    Locked(b) => p.set_attr("locked", if *b { "1" } else { "0" }),
                    HideFormula(b) => p.set_attr("hidden", if *b { "1" } else { "0" }),
                    _ => {}
                }
                x.set_attr("applyProtection", "1");
            }
            Format(_) | Decimals(_) => {
                let c = match what {
                    Format(c) => c.clone(),
                    Decimals(d) => with_decimals(&self.code(num(&x, "numFmtId") as u32), *d),
                    _ => return Ok(base),
                };
                let i = self.format_id(&c)?;
                x.set_attr("numFmtId", &i.to_string());
                x.set_attr("applyNumberFormat", "1");
            }
            HAlign(_) | VAlign(_) | Fit(_) | Indent(_) | Rotation(_) | Shrink(_) => {
                if x.child("alignment").is_none() {
                    let e = self.tree.new(&format!("{pre}alignment"));
                    x.children.insert(0, Child::E(e));
                }
                let a = x.child_mut("alignment").ok_or("estilos dañados")?;
                match what {
                    HAlign(h) => {
                        let v = match h {
                            crate::styles::HAlign::Left => "left",
                            crate::styles::HAlign::Center => "center",
                            crate::styles::HAlign::Right => "right",
                            crate::styles::HAlign::Justify => "justify",
                            crate::styles::HAlign::Fill => "fill",
                            crate::styles::HAlign::CenterContinuous => "centerContinuous",
                            _ => "general",
                        };
                        a.set_attr("horizontal", v);
                        // Indent only applies on one side.
                        if !matches!(h, crate::styles::HAlign::Left | crate::styles::HAlign::Right) {
                            a.remove_attr("indent");
                        }
                    }
                    Indent(n) => {
                        if *n == 0 {
                            a.remove_attr("indent");
                        } else {
                            a.set_attr("indent", &(*n).min(250).to_string());
                            if !matches!(a.attr("horizontal").as_deref(), Some("left" | "right" | "distributed")) {
                                a.set_attr("horizontal", "left");
                            }
                        }
                    }
                    Rotation(g) => {
                        let v = match *g {
                            255 => 255,
                            g if g < 0 => 90 - g.max(-90),
                            g => g.min(90),
                        };
                        if v == 0 { a.remove_attr("textRotation") } else { a.set_attr("textRotation", &v.to_string()) }
                    }
                    Shrink(b) => if *b { a.set_attr("shrinkToFit", "1") } else { a.remove_attr("shrinkToFit") },
                    VAlign(v) => a.set_attr("vertical", match v {
                        crate::styles::VAlign::Top => "top",
                        crate::styles::VAlign::Center => "center",
                        crate::styles::VAlign::Bottom => "bottom",
                    }),
                    Fit(b) => a.set_attr("wrapText", if *b { "1" } else { "0" }),
                    _ => {}
                }
                x.set_attr("applyAlignment", "1");
            }
        }
        self.put("cellXfs", x).map(|i| i as u16)
    }
}

/// Takes from a format what makes it a checkbox; what else it has there stays.
fn not_a_checkbox(x: &mut Elem) {
    if let Some(l) = x.child_mut("extLst") {
        l.children.retain(|c| !matches!(c, Child::E(e) if e.attr("uri").as_deref() == Some(crate::checkboxes::URI)));
        if l.elems().next().is_none() {
            x.remove("extLst");
        }
    }
}
/// A `fill` with a pattern or a gradient.
fn fancy_text(pre: &str, f: &crate::styles::Fancy) -> String {
    use crate::styles::Fancy;
    let rgb = |c: u32| format!("rgb=\"FF{:06X}\"", c & 0xFFFFFF);
    let inside = match f {
        Fancy::Pattern { kind, front, back } => format!("<{pre}patternFill patternType=\"{kind}\"><{pre}fgColor {}/><{pre}bgColor {}/></{pre}patternFill>", rgb(*front), rgb(*back)),
        Fancy::Gradient { degrees, from, stops } => {
            let how = match from {
                Some([l, t, r, b]) => format!(" type=\"path\" left=\"{l}\" right=\"{r}\" top=\"{t}\" bottom=\"{b}\""),
                None if *degrees != 0. => format!(" degree=\"{degrees}\""),
                None => String::new(),
            };
            let stops: String = stops.iter().map(|(p, c)| format!("<{pre}stop position=\"{p}\"><{pre}color {}/></{pre}stop>", rgb(*c))).collect();
            format!("<{pre}gradientFill{how}>{stops}</{pre}gradientFill>")
        }
    };
    format!("<{pre}fill>{inside}</{pre}fill>")
}

/// One decimal more or less in every section of the format.
pub(crate) fn with_decimals(c: &str, d: i32) -> String {
    if c.eq_ignore_ascii_case("general") {
        return if d > 0 { "0.0".into() } else { "0".into() };
    }
    let v: Vec<char> = c.chars().collect();
    let mut o: Vec<char> = vec![];
    let (mut i, mut q, mut in_brackets) = (0, false, false);
    let digit = |c: Option<&char>| matches!(c, Some('0' | '#' | '?'));
    while i < v.len() {
        let x = v[i];
        if x == '\\' && !q {
            o.extend(v[i..(i + 2).min(v.len())].iter());
            i += 2;
            continue;
        }
        q ^= x == '"';
        in_brackets = (in_brackets || x == '[') && x != ']';
        o.push(x);
        i += 1;
        if q || in_brackets || !digit(Some(&x)) {
            continue;
        }
        // End of the integer part.
        while digit(v.get(i)) || v.get(i) == Some(&',') && digit(v.get(i + 1)) {
            o.push(v[i]);
            i += 1;
        }
        let point = v.get(i) == Some(&'.');
        let mut dec = vec![];
        if point {
            i += 1;
            while digit(v.get(i)) {
                dec.push(v[i]);
                i += 1;
            }
        }
        if d > 0 && dec.len() < 15 {
            dec.push('0');
        } else if d < 0 {
            dec.pop();
        }
        if !dec.is_empty() {
            o.push('.');
            o.extend(dec);
        }
        // The rest of the section is not decimals: exponents and fractions.
        while i < v.len() && (q || v[i] != ';') {
            q ^= v[i] == '"';
            o.push(v[i]);
            i += 1;
        }
    }
    o.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::{Workbook, Range};
    use ooxml::Package;

    fn open(b: &[u8]) -> (Workbook, Editor) {
        let l = Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
        (l, Editor::new(b.to_vec(), false).unwrap())
    }
    #[test]
    fn borders_rotation_indent_and_protection() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let (mut l, mut e) = open(&b);
        let r = Range::read("B2:C3").unwrap();
        let v = vec![
            Restyle::Border(BorderSide::Left, Some((Stroke::Medium, 0xFF0000))),
            Restyle::Border(BorderSide::DiagDown, Some((Stroke::Dashed, 0x0000FF))),
            Restyle::HAlign(HAlign::Right),
            Restyle::Indent(2),
            Restyle::Rotation(-45),
            Restyle::Shrink(true),
            Restyle::Position(1),
            Restyle::Locked(false),
            Restyle::HideFormula(true),
            Restyle::HAlign(HAlign::CenterContinuous),
        ];
        e.style(&mut l, 0, r, &|_, _| v.clone()).unwrap();
        let scan = |l: &Workbook| {
            let h = &l.sheets[0];
            let s = l.styles.style(h.style(1, 1));
            let b = l.styles.border(s);
            (b.left, b.diag, b.diag_down, b.diag_up, s.h, s.indent, s.rotation, s.shrink, l.styles.font(s).position, s.unlocked, s.hidden)
        };
        let before = scan(&l);
        assert_eq!(before.0, Some((Stroke::Medium, 0xFF0000)));
        assert_eq!(before.1, Some((Stroke::Dashed, 0x0000FF)));
        assert_eq!((before.2, before.3, before.4, before.5, before.6, before.7, before.8, before.9, before.10), (true, false, HAlign::CenterContinuous, 0, -45, true, 1, true, true));
        // Removing one diagonal leaves the other.
        e.style(&mut l, 0, r, &|_, _| vec![Restyle::Border(BorderSide::DiagUp, Some((Stroke::Thin, 0))), Restyle::Border(BorderSide::DiagDown, None)]).unwrap();
        let d = scan(&l);
        assert_eq!((d.2, d.3, d.1.map(|x| x.0)), (false, true, Some(Stroke::Thin)));
        let g = open(&e.bytes(&l).unwrap()).0;
        assert_eq!(format!("{:?}", scan(&g)), format!("{:?}", scan(&l)));
    }
}
