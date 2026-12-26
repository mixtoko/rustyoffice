//! How a table looks: the table styles of the document (`w:tblStyle`) and a set of our own, with
//! the names other programs know them by, and which of their parts are used (`w:tblLook`).
//!
//! The style goes by the place of each cell, so rows added later look as they should.
use super::table_tools::TBLPR_ORDER;
use super::*;
use crate::reader::Parts;
use ooxml::theme::Theme;

/// The kinds of the set of our own. All but the last two come in every colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookKind {
    /// Filled header, shaded bands and a grid.
    Grid,
    /// Only a grid.
    LightGrid,
    /// Shaded bands without a grid.
    Bands,
    /// Everything filled, with white lines.
    Filled,
    /// A black grid and nothing else.
    Plain,
    /// Lines between the rows.
    Lines,
}
pub const LOOK_KINDS: [LookKind; 6] = [LookKind::Grid, LookKind::LightGrid, LookKind::Bands, LookKind::Filled, LookKind::Plain, LookKind::Lines];
/// Those of the theme: the text first, and then its six accents.
pub const LOOK_COLORS: usize = 7;
/// More styles than these are not listed.
const MOST: usize = 500;
/// Bits of `w:tblLook`, in the order of `TableLook::parts`, and if they say that it is not used.
const PARTS: [(&str, u32, bool); 6] = [("firstRow", 0x20, false), ("lastRow", 0x40, false), ("firstColumn", 0x80, false), ("lastColumn", 0x100, false), ("noHBand", 0x200, true), ("noVBand", 0x400, true)];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableLook {
    /// The identifier of the style, `+name` if it is one of ours that the document does not have,
    /// or nothing.
    pub style: String,
    /// Header row, total row, first column, last column, bands of rows and of columns.
    pub parts: [bool; 6],
}
#[derive(Clone, Debug, PartialEq)]
pub struct LookInfo {
    pub style: String,
    pub name: String,
    /// Which of ours it is, and its colour.
    pub own: Option<(LookKind, usize)>,
    /// The document has it.
    pub in_document: bool,
}

/// The name by which one of ours is known everywhere.
fn known_name(k: LookKind, color: usize) -> String {
    let base = match k {
        LookKind::Grid => "Grid Table 4",
        LookKind::LightGrid => "Grid Table 1 Light",
        LookKind::Bands => "List Table 1 Light",
        LookKind::Filled => "Grid Table 5 Dark",
        LookKind::Plain => return "Table Grid".into(),
        LookKind::Lines => return "Plain Table 2".into(),
    };
    if color == 0 { base.into() } else { format!("{base} Accent {color}") }
}
fn ours() -> impl Iterator<Item = (LookKind, usize)> {
    LOOK_KINDS.into_iter().flat_map(|k| (0..if matches!(k, LookKind::Plain | LookKind::Lines) { 1 } else { LOOK_COLORS }).map(move |c| (k, c)))
}
fn which(name: &str) -> Option<(LookKind, usize)> {
    ours().find(|(k, c)| known_name(*k, *c).eq_ignore_ascii_case(name))
}

/// The style of one of ours, with the colours of the theme both by name and as they are now.
fn definition(k: LookKind, color: usize, id: &str, based: Option<&str>, theme: &Theme) -> String {
    let main = if color == 0 { "text1".to_string() } else { format!("accent{color}") };
    // A colour of the theme with this much of it, the rest white.
    let shade = |c: &str, tint: u32| {
        let v = theme.by_name(c).unwrap_or(0);
        let part = |s: u32| (((v >> s) & 0xFF) * tint + 255 * (255 - tint) + 127) / 255;
        format!("{:02X}{:02X}{:02X}", part(16), part(8), part(0))
    };
    let tinted = |what: &str, tint: u32| if tint == 255 { String::new() } else { format!(" w:{what}=\"{tint:02X}\"") };
    let line = |side: &str, val: &str, sz: u32, c: &str, tint: u32| format!("<w:{side} w:val=\"{val}\" w:sz=\"{sz}\" w:space=\"0\" w:color=\"{}\" w:themeColor=\"{c}\"{}/>", shade(c, tint), tinted("themeTint", tint));
    let no = |side: &str| format!("<w:{side} w:val=\"nil\"/>");
    let fill = |c: &str, tint: u32| format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\" w:themeFill=\"{c}\"{}/>", shade(c, tint), tinted("themeFillTint", tint));
    let part = |kind: &str, bold: bool, white: bool, borders: String, back: String| {
        let b = if bold { "<w:b/><w:bCs/>" } else { "" };
        let c = if white { format!("<w:color w:val=\"{}\" w:themeColor=\"background1\"/>", shade("background1", 255)) } else { String::new() };
        let r = if bold || white { format!("<w:rPr>{b}{c}</w:rPr>") } else { String::new() };
        let borders = if borders.is_empty() { borders } else { format!("<w:tcBorders>{borders}</w:tcBorders>") };
        format!("<w:tblStylePr w:type=\"{kind}\">{r}<w:tblPr/><w:tcPr>{borders}{back}</w:tcPr></w:tblStylePr>")
    };
    const ALL: [&str; 6] = ["top", "left", "bottom", "right", "insideH", "insideV"];
    let grid = |c: &str, tint: u32| ALL.map(|s| line(s, "single", 4, c, tint)).concat();
    let bold = |kind: &str| part(kind, true, false, String::new(), String::new());
    let none = String::new;
    let m = main.as_str();
    let bands = |tint: u32| ["band1Vert", "band1Horz"].map(|b| part(b, false, false, none(), fill(m, tint))).concat();
    let (borders, whole, parts) = match k {
        LookKind::Plain => (grid("text1", 255), none(), none()),
        LookKind::Grid => {
            let edge = ["top", "left", "bottom", "right"].map(|s| line(s, "single", 4, m, 255)).concat() + &no("insideH") + &no("insideV");
            (grid(m, 0x99), none(), part("firstRow", true, true, edge, fill(m, 255)) + &part("lastRow", true, false, line("top", "double", 4, m, 255), none()) + &bold("firstCol") + &bold("lastCol") + &bands(0x33))
        }
        LookKind::LightGrid => (grid(m, 0x66), none(), part("firstRow", true, false, line("bottom", "single", 12, m, 0x99), none()) + &part("lastRow", true, false, line("top", "double", 2, m, 0x99), none()) + &bold("firstCol") + &bold("lastCol")),
        LookKind::Bands => (none(), none(), part("firstRow", true, false, line("bottom", "single", 4, m, 0x99), none()) + &part("lastRow", true, false, line("top", "single", 4, m, 0x99), none()) + &bold("firstCol") + &bold("lastCol") + &bands(0x33)),
        LookKind::Filled => {
            let full = |kind: &str| part(kind, true, true, none(), fill(m, 255));
            (grid("background1", 255), fill(m, 0x33), ["firstRow", "lastRow", "firstCol", "lastCol"].map(full).concat() + &bands(0x66))
        }
        LookKind::Lines => {
            let ends = line("top", "single", 4, "text1", 0x80) + &line("bottom", "single", 4, "text1", 0x80);
            (ends.clone(), none(), part("firstRow", true, false, line("bottom", "single", 4, "text1", 0x80), none()) + &part("lastRow", true, false, line("top", "single", 4, "text1", 0x80), none()) + &bold("firstCol") + &bold("lastCol") + &part("band1Horz", false, false, ends, none()))
        }
    };
    let name = known_name(k, color);
    let esc = ooxml::tree::escape;
    let based = based.map(|b| format!("<w:basedOn w:val=\"{}\"/>", esc(b))).unwrap_or_default();
    let whole = if whole.is_empty() { whole } else { format!("<w:tcPr>{whole}</w:tcPr>") };
    let borders = if borders.is_empty() { borders } else { format!("<w:tblBorders>{borders}</w:tblBorders>") };
    format!(
        "<w:style xmlns:w=\"{W}\" w:type=\"table\" w:styleId=\"{}\"><w:name w:val=\"{name}\"/>{based}<w:uiPriority w:val=\"{}\"/><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:tblPr><w:tblStyleRowBandSize w:val=\"1\"/><w:tblStyleColBandSize w:val=\"1\"/>{borders}<w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr>{whole}{parts}</w:style>",
        esc(id),
        match k {
            LookKind::Grid => 49,
            LookKind::LightGrid | LookKind::Bands => 46,
            LookKind::Filled => 50,
            LookKind::Plain => 39,
            LookKind::Lines => 42,
        }
    )
}

fn on(s: Option<&str>) -> bool {
    !matches!(s, Some("0" | "false" | "off"))
}
/// The parts a `w:tblLook` uses; those of Word where there is none.
fn parts_of(look: Option<&Elem>) -> [bool; 6] {
    let bits = look.and_then(|l| l.attr("val")).and_then(|v| u32::from_str_radix(&v, 16).ok()).unwrap_or(0x04A0);
    PARTS.map(|(k, bit, not)| look.and_then(|l| l.attr(k)).map_or(bits & bit != 0, |v| on(Some(&v))) != not)
}
/// What Word notes of the place of each cell stops being true when rows come, go or move.
pub(super) fn forget_places(t: &mut Elem) {
    t.walk_mut(&mut |x| {
        if matches!(x.local(), "trPr" | "tcPr" | "pPr") {
            x.remove("cnfStyle");
        }
    });
}

impl Editor {
    /// The style and the parts of the table of a paragraph.
    pub fn table_look(&self, p: u32) -> Option<TableLook> {
        let (_, _, t) = self.table_ref(p).ok()?;
        let pr = t.child("tblPr");
        Some(TableLook { style: pr.and_then(|x| x.child("tblStyle")).and_then(|s| s.attr("val")).unwrap_or_default(), parts: parts_of(pr.and_then(|x| x.child("tblLook"))) })
    }
    /// What a table can look like: the styles of the document and then ours. `current` is there
    /// even if the document hides it.
    pub fn table_looks(&mut self, current: &str) -> Vec<LookInfo> {
        let mut v: Vec<LookInfo> = vec![];
        if let Some(n) = self.styles_node() {
            for s in n.all_items("style").filter(|s| s.attr("type") == Some("table")).take(MOST) {
                let Some(id) = s.attr("styleId") else { continue };
                let flag = |k: &str| s.child(k).is_some_and(|x| on(x.attr("val")));
                let default = s.attr("default").is_some_and(|d| on(Some(d)));
                if (default || flag("semiHidden") || flag("hidden")) && id != current {
                    continue;
                }
                let name = s.child("name").and_then(|x| x.attr("val")).unwrap_or(id).to_string();
                v.push(LookInfo { style: id.into(), own: which(&name), name, in_document: true });
            }
        }
        for (k, c) in ours() {
            if !v.iter().any(|x| x.own == Some((k, c))) {
                let name = known_name(k, c);
                v.push(LookInfo { style: format!("+{name}"), name, own: Some((k, c)), in_document: false });
            }
        }
        v
    }
    /// The definition of one of ours that the document does not have.
    fn definition_of(&mut self, name: &str, id: &str) -> R<String> {
        let (k, c) = which(name).ok_or("estilo de tabla desconocido")?;
        let based = self.styles_node().and_then(|n| n.all_items("style").find(|s| s.attr("type") == Some("table") && s.attr("default").is_some_and(|d| on(Some(d)))).and_then(|s| s.attr("styleId")).map(String::from));
        let theme = self.theme();
        Ok(definition(k, c, id, based.as_deref(), &theme))
    }
    /// A small table that looks like that, read as those of the document are.
    pub fn sample_table(&mut self, look: &TableLook, rows: usize, cols: usize) -> Option<Table> {
        const ID: &str = "sample";
        let mut parts = Parts::new();
        let styles = self.part_of("styles");
        let mut n = self.styles_node().unwrap_or_default();
        let id = match look.style.strip_prefix('+') {
            Some(name) => {
                let s = self.definition_of(name, ID).ok()?;
                n.children.push(ooxml::xml::Node::read(s.as_bytes()).ok()?);
                ID.to_string()
            }
            None => look.style.clone(),
        };
        let style = if id.is_empty() { String::new() } else { format!("<tblStyle val=\"{}\"/>", ooxml::tree::escape(&id)) };
        let cell = "<tc><p><r><t>x</t></r></p></tc>".repeat(cols.clamp(1, 20));
        let row = format!("<tr>{cell}</tr>").repeat(rows.clamp(1, 20));
        let body = format!("<w><body><tbl><tblPr>{style}{}</tblPr>{row}</tbl><p/><sectPr/></body></w>", look_xml(&look.parts, ""));
        let mut root = self.tree.root.childless().to_node();
        root.children = ooxml::xml::Node::read(body.as_bytes()).ok()?.children;
        parts.insert(styles.unwrap_or_default(), n);
        let d = Document::read_with(&mut self.q, &self.part, &root, &mut self.images, &parts).ok();
        self.q.refresh();
        d?.sections.into_iter().flat_map(|s| s.blocks).find_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
    }
    /// Gives the table of the cursor another look. With `clean`, the borders and colours that
    /// its cells had of their own go away, so that all of the style is seen.
    pub fn set_table_look(&mut self, sel: Selection, look: &TableLook, clean: bool) -> R<Selection> {
        let (parent, i, mut t) = self.table_at(sel.1.p)?;
        self.step(sel, false, |e| {
            let was = t.clone();
            let id = match look.style.strip_prefix('+') {
                Some(name) => {
                    let at = e.styles_part()?;
                    // As Word makes them: `GridTable4-Accent1`.
                    let own: String = name.replace(" Accent ", "-Accent").replace(' ', "");
                    let id = if e.in_use(at, &own) { e.free_id(at, &own) } else { own };
                    let s = e.definition_of(name, &id)?;
                    e.insert_style(&s)?;
                    id
                }
                None => look.style.clone(),
            };
            if t.child("tblPr").is_none() {
                let x = e.e("tblPr", &[]);
                t.children.insert(0, Child::E(x));
            }
            let pr = t.child_mut("tblPr").expect("just put");
            if id.is_empty() {
                pr.remove("tblStyle");
            } else {
                e.set_in(pr, "tblStyle", &[("val", &id)], TBLPR_ORDER);
            }
            pr.remove("tblLook");
            let x = e.xml(&look_xml(&look.parts, "w:"));
            insert(pr, x, TBLPR_ORDER);
            if clean {
                pr.remove("tblBorders");
                pr.remove("shd");
                clean_cells(&mut t, &mut |now, old| if e.doc.track_changes { e.note_format(now, old) });
            }
            forget_places(&mut t);
            e.note_table(&was, &mut t);
            e.subst(parent, i, 1, vec![Child::E(t)]);
            Ok(sel)
        })
    }
}
fn look_xml(parts: &[bool; 6], w: &str) -> String {
    let mut bits = 0;
    let mut s = String::new();
    for ((k, bit, not), on) in PARTS.iter().zip(parts) {
        let v = on != not;
        if v {
            bits |= bit;
        }
        s += &format!(" {w}{k}=\"{}\"", v as u8);
    }
    format!("<{w}tblLook {w}val=\"{bits:04X}\"{s}/>")
}
/// Takes away the borders and fills of the cells of a table, but not of the tables inside it,
/// and the white of the letters that were over a dark one.
/// `note` is told what the format of some letters was.
fn clean_cells(t: &mut Elem, note: &mut dyn FnMut(&mut Elem, Elem)) {
    for f in t.elems_mut().filter(|x| x.is("tr")) {
        for c in f.elems_mut().filter(|x| x.is("tc")) {
            let Some(pr) = c.child_mut("tcPr") else { continue };
            pr.remove("tcBorders");
            let dark = pr.child("shd").and_then(|s| s.attr("fill")).and_then(|f| u32::from_str_radix(&f, 16).ok()).is_some_and(|c| {
                let part = |s: u32| ((c >> s) & 0xFF) * [114, 587, 299][s as usize / 8];
                (part(0) + part(8) + part(16)) / 1000 < 170
            });
            pr.remove("shd");
            if !dark {
                continue;
            }
            for p in c.elems_mut().filter(|x| x.is("p")) {
                p.walk_mut(&mut |x| {
                    let struck = x.child("delText").is_some();
                    let Some(q) = x.child_mut("rPr").filter(|q| q.child("color").and_then(|c| c.attr("val")).is_some_and(|v| v.eq_ignore_ascii_case("FFFFFF"))) else { return };
                    let old = q.clone();
                    q.remove("color");
                    if !struck {
                        note(q, old);
                    }
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "table_styles_tests.rs"]
mod tests;
