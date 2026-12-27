//! Named cell styles ("Good", "Heading 1"…): the `cellStyleXfs` and `cellStyles` lists of
//! `styles.xml`. A cell with a named style has an `xf` whose `xfId` points to that style; what
//! the cell changes on top of it stays when the style is modified.
use super::{Restyle, Sheets, BorderSide, ORDER};
use crate::edit::Editor;
use crate::styles::{Styles, Stroke};
use crate::{Workbook, Range};
use ooxml::theme::Theme;
use ooxml::tree::{insert, Elem, Child};
use ooxml::xml::Node;
use std::sync::Arc;

type R<T> = Result<T, String>;

/// A named style of the workbook.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedStyle {
    pub name: String,
    /// Position in `cellStyleXfs`.
    pub xf: u16,
    /// Excel's built-in id, which Excel shows in its own language.
    pub builtin: Option<u32>,
}

/// Styles offered even when the workbook does not have them yet, with Excel's built-in ids.
pub const PRESETS: &[(&str, u32)] = &[
    ("Normal", 0),
    ("Title", 15),
    ("Heading 1", 16),
    ("Heading 2", 17),
    ("Good", 26),
    ("Neutral", 28),
    ("Bad", 27),
    ("Warning Text", 11),
    ("Note", 10),
    ("Accent1", 29),
    ("Accent2", 33),
    ("Accent3", 37),
    ("Total", 25),
    ("Input", 20),
    ("Output", 21),
    ("Calculation", 22),
];

/// Position in `PRESETS` of a style name, also as LibreOffice calls some of them.
pub fn preset_index(name: &str) -> Option<usize> {
    let name = match name {
        "Default" => "Normal",
        "Accent 1" => "Accent1",
        "Accent 2" => "Accent2",
        "Accent 3" => "Accent3",
        n => n,
    };
    PRESETS.iter().position(|p| p.0.eq_ignore_ascii_case(name))
}

/// No workbook needs more; the rest are ignored.
const MAX_STYLES: usize = 2000;
const MAX_NAME: usize = 255;
const XF_CHILDREN: &[&str] = &["alignment", "protection", "extLst"];

/// The format of a preset, as changes to the default style. Those that Excel gives the colours of the
/// theme have them.
fn preset_format(name: &str, theme: &Theme) -> Vec<Restyle> {
    use Restyle::*;
    let c = |slot, tone| theme.picked(slot, tone);
    let all = |t: Stroke, c: u32| [BorderSide::Left, BorderSide::Right, BorderSide::Up, BorderSide::Down].map(|l| Border(l, Some((t, c))));
    match name {
        "Title" => vec![Size(18.), Bold(true), Color(Some(c(2, 0)))],
        "Heading 1" => vec![Size(15.), Bold(true), Color(Some(c(2, 0))), Border(BorderSide::Down, Some((Stroke::Thick, c(4, 0))))],
        "Heading 2" => vec![Size(13.), Bold(true), Color(Some(c(2, 0))), Border(BorderSide::Down, Some((Stroke::Thick, c(4, 50))))],
        "Good" => vec![Fill(Some(0xC6EFCE)), Color(Some(0x006100))],
        "Neutral" => vec![Fill(Some(0xFFEB9C)), Color(Some(0x9C5700))],
        "Bad" => vec![Fill(Some(0xFFC7CE)), Color(Some(0x9C0006))],
        "Warning Text" => vec![Color(Some(0xFF0000))],
        "Note" => [vec![Fill(Some(0xFFFFCC))], all(Stroke::Thin, 0xB2B2B2).to_vec()].concat(),
        "Accent1" => vec![Fill(Some(c(4, 0))), Color(Some(c(1, 0)))],
        "Accent2" => vec![Fill(Some(c(5, 0))), Color(Some(c(1, 0)))],
        "Accent3" => vec![Fill(Some(c(6, 0))), Color(Some(c(1, 0)))],
        "Total" => vec![Bold(true), Border(BorderSide::Up, Some((Stroke::Thin, c(4, 0)))), Border(BorderSide::Down, Some((Stroke::Double, c(4, 0))))],
        "Input" => [vec![Fill(Some(0xFFCC99)), Color(Some(0x3F3F76))], all(Stroke::Thin, 0x7F7F7F).to_vec()].concat(),
        "Output" => [vec![Fill(Some(0xF2F2F2)), Color(Some(0x3F3F3F)), Bold(true)], all(Stroke::Thin, 0x3F3F3F).to_vec()].concat(),
        "Calculation" => [vec![Fill(Some(0xF2F2F2)), Color(Some(0xFA7D00)), Bold(true)], all(Stroke::Thin, 0x7F7F7F).to_vec()].concat(),
        _ => vec![],
    }
}

/// What a style has of the format of a cell, and it gives to the cells it is applied to: the attribute
/// that says it in its `xf`, and what it goes with.
const PARTS: [(&str, Option<&str>, Option<&str>); 6] = [
    ("applyNumberFormat", Some("numFmtId"), None),
    ("applyFont", Some("fontId"), None),
    ("applyFill", Some("fillId"), None),
    ("applyBorder", Some("borderId"), None),
    ("applyAlignment", None, Some("alignment")),
    ("applyProtection", None, Some("protection")),
];
/// Which of `PARTS` the built-in styles of Excel have, by their ids; all if it is not one of those.
fn built_in_parts(id: u32) -> [bool; 6] {
    match id {
        // The formats of the numbers.
        3..=7 => [true, false, false, false, false, false],
        10 => [false, false, true, true, false, false],
        11 | 15 => [false, true, false, false, false, false],
        16..=19 | 25 => [false, true, false, true, false, false],
        20..=22 => [false, true, true, true, false, false],
        23 | 24 => [false, true, false, true, false, false],
        26..=52 => [false, true, true, false, false, false],
        _ => [true; 6],
    }
}
/// Puts a part of a format as another one has it.
fn copy_part(x: &mut Elem, from: &Elem, (_, id, child): (&str, Option<&str>, Option<&str>)) {
    if let Some(a) = id {
        x.set_attr(a, &from.attr(a).unwrap_or_else(|| "0".into()));
    }
    if let Some(c) = child {
        x.remove(c);
        if let Some(n) = from.child(c) {
            insert(x, n.clone(), XF_CHILDREN);
        }
    }
}
fn same_part(x: &Elem, y: &Elem, (_, id, child): (&str, Option<&str>, Option<&str>)) -> bool {
    let v = |e: &Elem, a: &str| e.attr(a).unwrap_or_else(|| "0".into());
    id.is_none_or(|a| v(x, a) == v(y, a)) && child.is_none_or(|c| text(x.child(c)) == text(y.child(c)))
}

/// The named styles of a `styleSheet`.
pub(crate) fn read(n: &Node) -> Vec<NamedStyle> {
    let Some(l) = n.child("cellStyles") else { return vec![] };
    let mut v: Vec<NamedStyle> = vec![];
    for s in l.all_items("cellStyle").take(MAX_STYLES) {
        let (Some(name), Some(xf)) = (s.attr("name"), s.num::<u16>("xfId")) else { continue };
        if name.is_empty() || v.iter().any(|x| x.name.eq_ignore_ascii_case(name)) {
            continue;
        }
        v.push(NamedStyle { name: name.chars().take(MAX_NAME).collect(), xf, builtin: s.num("builtinId") });
    }
    v
}

impl Styles {
    /// The named style a cell style (`cellXfs` position) is based on.
    pub fn named_style(&self, cell: u16) -> Option<&NamedStyle> {
        let k = self.style(cell).named;
        self.cell_styles.iter().find(|s| s.xf == k)
    }
    /// Whether the cells with this style look like what is being looked for.
    pub fn has_format(&self, cell: u16, f: &search::Format) -> bool {
        let l = self.font(self.style(cell));
        let letters = search::Letters { font: &l.name, size: l.size, bold: l.bold, italic: l.italic, underline: l.underline, strike: l.strike, color: l.color };
        f.fits(&letters) && f.style.as_ref().is_none_or(|s| self.named_style(cell).map_or("Normal", |n| n.name.as_str()).eq_ignore_ascii_case(s))
    }
    /// Every style to offer: the workbook's, then the presets it does not have.
    pub fn style_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.cell_styles.iter().map(|s| s.name.clone()).collect();
        if !v.iter().any(|n| n.eq_ignore_ascii_case("Normal")) && !self.cell_styles.iter().any(|s| s.builtin == Some(0)) {
            v.insert(0, "Normal".into());
        }
        for (p, id) in PRESETS {
            let has = self.cell_styles.iter().any(|s| s.name.eq_ignore_ascii_case(p) || s.builtin == Some(*id));
            if !has && !v.iter().any(|n| n.eq_ignore_ascii_case(p)) {
                v.push(p.to_string());
            }
        }
        v
    }
}

fn nth_mut(l: &mut Elem, i: usize) -> Option<&mut Elem> {
    l.children.iter_mut().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None }).nth(i)
}
fn text(e: Option<&Elem>) -> String {
    let mut s = String::new();
    if let Some(e) = e {
        e.write(&mut s);
    }
    s
}

impl Sheets {
    /// `cellStyleXfs` and `cellStyles` with at least the default style.
    fn style_lists(&mut self) -> R<()> {
        let pre = self.pre();
        if self.tree.root.child("cellStyleXfs").is_none_or(|l| l.elems().next().is_none()) {
            self.tree.root.remove("cellStyleXfs");
            let e = self.tree.from_text(&format!("<{pre}cellStyleXfs count=\"1\"><{pre}xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></{pre}cellStyleXfs>"));
            insert(&mut self.tree.root, e, ORDER);
            self.is_modified = true;
        }
        if self.tree.root.child("cellStyles").is_none_or(|l| l.elems().next().is_none()) {
            self.tree.root.remove("cellStyles");
            let e = self.tree.from_text(&format!("<{pre}cellStyles count=\"1\"><{pre}cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></{pre}cellStyles>"));
            insert(&mut self.tree.root, e, ORDER);
            self.is_modified = true;
        }
        Ok(())
    }
    fn named(&self) -> Vec<NamedStyle> {
        let Some(l) = self.tree.root.child("cellStyles") else { return vec![] };
        let mut v: Vec<NamedStyle> = vec![];
        for s in l.elems().filter(|e| e.is("cellStyle")).take(MAX_STYLES) {
            let (Some(name), Some(xf)) = (s.attr("name"), s.attr("xfId").and_then(|x| x.parse().ok())) else { continue };
            if name.is_empty() || v.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                continue;
            }
            v.push(NamedStyle { name: name.chars().take(MAX_NAME).collect(), xf, builtin: s.attr("builtinId").and_then(|x| x.parse().ok()) });
        }
        v
    }
    /// Adds at the end, even if an equal one exists.
    fn push(&mut self, list: &str, e: Elem) -> R<usize> {
        self.forget_said();
        let l = self.tree.root.child_mut(list).ok_or("estilos dañados")?;
        let n = l.elems().count();
        if n >= MAX_STYLES {
            return Err("El libro ya tiene demasiados estilos".into());
        }
        l.children.push(Child::E(e));
        l.set_attr("count", &(n + 1).to_string());
        self.is_modified = true;
        Ok(n)
    }
    fn add_named(&mut self, name: &str, xf: Elem, builtin: Option<u32>) -> R<u16> {
        let k = self.push("cellStyleXfs", xf)?;
        let pre = self.pre();
        let mut s = self.tree.new(&format!("{pre}cellStyle"));
        s.set_attr("name", name);
        s.set_attr("xfId", &k.to_string());
        if let Some(b) = builtin {
            s.set_attr("builtinId", &b.to_string());
        }
        self.push("cellStyles", s)?;
        Ok(k as u16)
    }
    /// A cell style as a style xf with those of its parts: without the link to its own named style.
    fn as_style_xf(&self, cell: u16, parts: [bool; 6]) -> R<Elem> {
        let mut x = self.elem("cellXfs", cell as usize).or_else(|| self.elem("cellXfs", 0)).ok_or("estilos dañados")?;
        x.remove_attr("xfId");
        for (p, on) in PARTS.iter().zip(parts) {
            // Said or not, it has it unless it says no.
            if on { x.remove_attr(p.0) } else { x.set_attr(p.0, "0") }
        }
        Ok(x)
    }
    /// The parts of a format that the named style `k` has.
    fn parts_of(&self, k: u16, xf: &Elem) -> [bool; 6] {
        let said = PARTS.map(|p| !matches!(xf.attr(p.0).as_deref(), Some("0" | "false")));
        if said != [true; 6] {
            return said;
        }
        // Excel always says what its own ones do not have; other programs, not always.
        let entry = self.tree.root.child("cellStyles").and_then(|l| l.elems().find(|s| s.attr("xfId").and_then(|x| x.parse().ok()) == Some(k)));
        let own = entry.filter(|s| !matches!(s.attr("customBuiltin").as_deref(), Some("1" | "true"))).and_then(|s| s.attr("builtinId")?.parse().ok());
        own.map_or(said, built_in_parts)
    }
    /// The `cellStyleXfs` position of a style; a preset is created the first time.
    pub(crate) fn find_style(&mut self, name: &str, theme: &Theme) -> R<u16> {
        self.style_lists()?;
        let v = self.named();
        let preset = PRESETS.iter().find(|p| p.0.eq_ignore_ascii_case(name));
        if let Some(s) = v.iter().find(|s| s.name.eq_ignore_ascii_case(name) || preset.is_some_and(|p| s.builtin == Some(p.1))) {
            return Ok(s.xf);
        }
        let Some((p, id)) = preset else { return Err(format!("No hay ningún estilo «{name}»")) };
        let mut xf = 0u16;
        for c in preset_format(p, theme) {
            xf = self.derive(xf, &c)?;
        }
        let x = self.as_style_xf(xf, built_in_parts(*id))?;
        self.add_named(p, x, Some(*id))
    }
    /// Whether the named style `k` has a letter for its cells.
    pub(crate) fn has_letters(&self, k: u16) -> bool {
        self.elem("cellStyleXfs", k as usize).is_none_or(|x| self.parts_of(k, &x)[1])
    }
    /// The cell style `base` with the named style `k`: what the style does not have stays as it was.
    pub(crate) fn named_xf(&mut self, base: u16, k: u16) -> R<usize> {
        let style = self.elem("cellStyleXfs", k as usize).ok_or("estilos dañados")?;
        let mut x = self.elem("cellXfs", base as usize).or_else(|| self.elem("cellXfs", 0)).ok_or("estilos dañados")?;
        for (p, on) in PARTS.into_iter().zip(self.parts_of(k, &style)) {
            if on {
                copy_part(&mut x, &style, p);
                x.remove_attr(p.0);
            } else if !same_part(&x, &style, p) {
                x.set_attr(p.0, "1");
            }
        }
        x.set_attr("xfId", &k.to_string());
        self.put("cellXfs", x)
    }
    fn new_style(&mut self, name: &str, from: u16) -> R<u16> {
        self.style_lists()?;
        let taken = self.named().iter().any(|s| s.name.eq_ignore_ascii_case(name)) || PRESETS.iter().any(|p| p.0.eq_ignore_ascii_case(name));
        if taken {
            return Err("Ya hay un estilo con ese nombre".into());
        }
        let x = self.as_style_xf(from, [true; 6])?;
        self.add_named(name, x, None)
    }
    /// The style `k` takes the format of the cell style `from`. Cells based on it change what
    /// they did not change themselves.
    fn update_style(&mut self, k: u16, from: u16) -> R<()> {
        self.style_lists()?;
        let old = self.elem("cellStyleXfs", k as usize).ok_or("estilos dañados")?;
        // It goes on having the same parts.
        let parts = self.parts_of(k, &old);
        let mut new = self.as_style_xf(from, parts)?;
        for (p, _) in PARTS.into_iter().zip(parts).filter(|x| !x.1) {
            copy_part(&mut new, &old, p);
        }
        let l = self.tree.root.child_mut("cellStyleXfs").ok_or("estilos dañados")?;
        *nth_mut(l, k as usize).ok_or("estilos dañados")? = new.clone();
        let l = self.tree.root.child_mut("cellXfs").ok_or("estilos dañados")?;
        let id = |x: &Elem| x.attr("xfId").and_then(|v| v.parse::<u16>().ok()).unwrap_or(0);
        for x in l.elems_mut().filter(|x| id(x) == k) {
            for (p, _) in PARTS.into_iter().zip(parts).filter(|x| x.1) {
                if same_part(x, &old, p) {
                    copy_part(x, &new, p);
                }
            }
        }
        if let Some(l) = self.tree.root.child_mut("cellStyles") {
            let of = |s: &&mut Elem| s.attr("xfId").and_then(|x| x.parse().ok()) == Some(k) && s.attr("builtinId").is_some();
            l.elems_mut().filter(of).for_each(|s| s.set_attr("customBuiltin", "1"));
        }
        self.forget_said();
        self.is_modified = true;
        Ok(())
    }
    /// Removes a style of the workbook; its cells keep the format they show.
    fn delete_style(&mut self, name: &str) -> R<()> {
        let v = self.named();
        let s = v.iter().find(|s| s.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("No hay ningún estilo «{name}»"))?;
        if s.xf == 0 || s.builtin == Some(0) {
            return Err("El estilo predeterminado no se puede borrar".into());
        }
        let k = s.xf;
        let l = self.tree.root.child_mut("cellStyles").ok_or("estilos dañados")?;
        l.children.retain(|h| !matches!(h, Child::E(e) if e.attr("name").is_some_and(|n| n.eq_ignore_ascii_case(name))));
        let n = l.elems().count();
        l.set_attr("count", &n.to_string());
        let l = self.tree.root.child_mut("cellXfs").ok_or("estilos dañados")?;
        for x in l.elems_mut().filter(|x| x.attr("xfId").and_then(|v| v.parse::<u16>().ok()) == Some(k)) {
            x.set_attr("xfId", "0");
        }
        self.forget_said();
        self.is_modified = true;
        Ok(())
    }
}

impl Editor {
    /// After changing the style table: the workbook sees the new styles.
    pub(super) fn refresh_styles(&mut self, l: &mut Workbook) -> R<()> {
        let t = self.table_styles()?;
        if t.is_modified {
            t.is_modified = false;
            t.forget_said();
            let (p, b) = (t.part.clone(), t.tree.write());
            l.styles = Arc::new(l.styles.again(&t.tree.root.to_node()));
            self.package.set(&p, b);
        }
        Ok(())
    }
    /// Gives the range the named style (a preset is added to the workbook the first time).
    pub fn apply_cell_style(&mut self, l: &mut Workbook, i: usize, r: Range, name: &str) -> R<()> {
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::FormatCells)?;
        let theme = l.styles.theme.clone();
        let k = self.table_styles()?.find_style(name, &theme)?;
        if preset_index(name).is_some() {
            self.with_theme()?;
        }
        self.refresh_styles(l)?;
        self.style(l, i, r, &|_, _| vec![Restyle::NamedStyle(k)])
    }
    /// A new named style with the format of the first cell of the range, which is applied to it.
    pub fn new_cell_style(&mut self, l: &mut Workbook, i: usize, r: Range, name: &str) -> R<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err("Escribe un nombre para el estilo".into());
        }
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::FormatCells)?;
        let from = l.sheets[i].style(r.f0, r.c0);
        let k = self.table_styles()?.new_style(name, from)?;
        self.refresh_styles(l)?;
        self.style(l, i, r, &|_, _| vec![Restyle::NamedStyle(k)])
    }
    /// The named style of the first cell of the range takes that cell's format. Returns its name.
    pub fn update_cell_style(&mut self, l: &mut Workbook, i: usize, r: Range) -> R<String> {
        let from = l.sheets[i].style(r.f0, r.c0);
        let s = l.styles.named_style(from).cloned().ok_or("La celda no tiene un estilo con nombre")?;
        self.whole(l, (i, r), |e, l| {
            e.table_styles()?.update_style(s.xf, from)?;
            e.refresh_styles(l)
        })?;
        Ok(s.name)
    }
    /// Removes a named style; its cells keep their format.
    pub fn delete_cell_style(&mut self, l: &mut Workbook, i: usize, name: &str) -> R<()> {
        let r = Range { f0: 0, c0: 0, f1: 0, c1: 0 };
        self.whole(l, (i, r), |e, l| {
            e.table_styles()?.delete_style(name)?;
            e.refresh_styles(l)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::Package;

    fn open(b: &[u8]) -> (Workbook, Editor) {
        let l = Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
        (l, Editor::new(b.to_vec(), false).unwrap())
    }
    fn style_at(l: &Workbook, f: u32, c: u32) -> Option<String> {
        l.styles.named_style(l.sheets[0].style(f, c)).map(|s| s.name.clone())
    }

    #[test]
    fn presets_are_applied_saved_and_read_back() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let (mut l, mut e) = open(&b);
        assert!(l.styles.style_names().contains(&"Good".to_string()));
        let r = Range::read("B2:C3").unwrap();
        e.apply_cell_style(&mut l, 0, r, "Good").unwrap();
        let s = l.styles.style(l.sheets[0].style(1, 1));
        assert_eq!(s.fill, Some(0xC6EFCE));
        assert_eq!(style_at(&l, 2, 2).as_deref(), Some("Good"));
        // Bold on top keeps the style.
        e.style(&mut l, 0, Range::read("B2").unwrap(), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        assert_eq!(style_at(&l, 1, 1).as_deref(), Some("Good"));
        let (g, _) = open(&e.bytes(&l).unwrap());
        assert_eq!(style_at(&g, 1, 1).as_deref(), Some("Good"));
        assert_eq!(g.styles.cell_styles.iter().filter(|s| s.name == "Good").count(), 1);
        assert_eq!(g.styles.style(g.sheets[0].style(2, 2)).fill, Some(0xC6EFCE));
        // Applying it again does not add it twice.
        e.apply_cell_style(&mut l, 0, Range::read("D4").unwrap(), "good").unwrap();
        assert_eq!(l.styles.cell_styles.iter().filter(|s| s.name == "Good").count(), 1);
    }

    /// As in Excel: each style gives what it has, and the rest of the format stays, also out of an ODS.
    #[test]
    fn a_style_only_changes_what_it_has() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let (mut l, mut e) = open(&b);
        let own = [Restyle::Format("#,##0.00 [$€-C0A]".into()), Restyle::Border(BorderSide::Down, Some((Stroke::Medium, 0x123456))), Restyle::HAlign(crate::styles::HAlign::Center), Restyle::Locked(false), Restyle::Fill(Some(0x112233)), Restyle::Italic(true)];
        let look = |l: &Workbook, f: u32| {
            let (n, s) = (l.sheets[0].style(f, 0), l.styles.style(l.sheets[0].style(f, 0)));
            let bottom = l.styles.border(s).bottom.map(|b| b.1);
            (l.styles.format(n).code().to_string(), bottom, s.h, s.unlocked, s.fill, l.styles.font(s).italic)
        };
        let all = Range::read("A1:A30").unwrap();
        e.style(&mut l, 0, all, &|_, _| own.to_vec()).unwrap();
        let was = look(&l, 0);
        let check = |l: &mut Workbook, e: &mut Editor| {
            for (k, (name, _)) in PRESETS.iter().enumerate().skip(1) {
                let f = k as u32;
                e.apply_cell_style(l, 0, Range::single(f, 0), name).unwrap();
                let now = look(l, f);
                assert_eq!(style_at(l, f, 0).as_deref(), Some(*name));
                assert_eq!((&now.0, now.2, now.3), (&was.0, was.2, was.3), "{name}");
                assert_eq!(now.1 == was.1, matches!(*name, "Title" | "Good" | "Neutral" | "Bad" | "Warning Text" | "Accent1" | "Accent2" | "Accent3"), "{name}");
                assert_eq!(now.4 == was.4, matches!(*name, "Title" | "Heading 1" | "Heading 2" | "Warning Text" | "Total"), "{name}");
                assert_eq!(now.5, *name == "Note", "{name}");
            }
            // The default one is all of it.
            e.apply_cell_style(l, 0, Range::single(20, 0), "Normal").unwrap();
            assert_eq!(look(l, 20), look(l, 40));
        };
        check(&mut l, &mut e);
        let saved = |e: &mut Editor, l: &Workbook| e.bytes(l).unwrap();
        // Saved and read, in both formats: they look the same, and the styles go on having the same.
        let xlsx = saved(&mut e, &l);
        let through = odf::sheets::to_xlsx(&odf::sheets::from_xlsx(&xlsx).unwrap().bytes).unwrap().bytes;
        for b in [xlsx, through] {
            let (mut m, mut e) = open(&b);
            assert!((0..PRESETS.len() as u32).all(|f| look(&m, f) == look(&l, f) && style_at(&m, f, 0) == style_at(&l, f, 0)));
            e.style(&mut m, 0, all, &|_, _| [vec![Restyle::Clear], own.to_vec()].concat()).unwrap();
            check(&mut m, &mut e);
        }
        // A style that does not say what it leaves is that of Excel, unless somebody changed it.
        let mut q = Package::from_bytes(saved(&mut e, &l)).unwrap();
        let x = String::from_utf8(q.part("xl/styles.xml").unwrap()).unwrap();
        let (a, b) = (x.find("<cellStyleXfs").unwrap(), x.find("</cellStyleXfs>").unwrap());
        assert!(x[a..b].contains("applyNumberFormat=\"0\""));
        let plain = ["NumberFormat", "Font", "Border", "Fill", "Alignment", "Protection"].iter().fold(x[a..b].to_string(), |t, k| t.replace(&format!(" apply{k}=\"0\""), ""));
        let x = x.replace(&x[a..b], &plain);
        for (custom, kept) in [(false, true), (true, false)] {
            let x = if custom { x.replace("<cellStyle ", "<cellStyle customBuiltin=\"1\" ") } else { x.clone() };
            q.set("xl/styles.xml", x.into_bytes());
            let (mut m, mut e) = open(&q.write().unwrap());
            e.apply_cell_style(&mut m, 0, Range::single(25, 0), "Good").unwrap();
            assert_eq!(look(&m, 25).0 == was.0, kept);
        }
    }

    #[test]
    fn new_update_and_delete() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let (mut l, mut e) = open(&b);
        let a1 = Range::read("A1").unwrap();
        e.style(&mut l, 0, a1, &|_, _| vec![Restyle::Fill(Some(0x112233))]).unwrap();
        e.new_cell_style(&mut l, 0, a1, "Mine").unwrap();
        assert!(e.new_cell_style(&mut l, 0, a1, "mine").is_err());
        assert!(e.new_cell_style(&mut l, 0, a1, "Good").is_err());
        e.apply_cell_style(&mut l, 0, Range::read("C3:C4").unwrap(), "Mine").unwrap();
        // C4 changes its own color, which modifying the style must keep.
        e.style(&mut l, 0, Range::read("C4").unwrap(), &|_, _| vec![Restyle::Fill(Some(0x00FF00))]).unwrap();
        e.style(&mut l, 0, a1, &|_, _| vec![Restyle::Fill(Some(0x445566)), Restyle::Bold(true)]).unwrap();
        assert_eq!(e.update_cell_style(&mut l, 0, a1).unwrap(), "Mine");
        let st = |l: &Workbook, f, c| l.styles.style(l.sheets[0].style(f, c)).clone();
        let font = |l: &Workbook, f, c| l.styles.font(l.styles.style(l.sheets[0].style(f, c))).bold;
        assert_eq!((st(&l, 2, 2).fill, font(&l, 2, 2)), (Some(0x445566), true));
        assert_eq!((st(&l, 3, 2).fill, font(&l, 3, 2)), (Some(0x00FF00), true));
        // Undo puts the style back as it was.
        e.undo(&mut l, false);
        assert_eq!(st(&l, 2, 2).fill, Some(0x112233));
        e.undo(&mut l, true);
        let (g, _) = open(&e.bytes(&l).unwrap());
        assert_eq!(st(&g, 2, 2).fill, Some(0x445566));
        assert_eq!(style_at(&g, 2, 2).as_deref(), Some("Mine"));
        e.delete_cell_style(&mut l, 0, "Mine").unwrap();
        assert_eq!(style_at(&l, 2, 2).as_deref(), Some("Normal"));
        assert_eq!(st(&l, 2, 2).fill, Some(0x445566));
        assert!(e.delete_cell_style(&mut l, 0, "Normal").is_err());
    }
}
