//! What the RTF reader writes: properties as WordprocessingML (only what differs from the
//! paragraph's style), tables, sections, styles, lists and the package.
use super::*;
use crate::write::{xml_escape, Zip};
use ooxml::font_features;
use std::fmt::Write as _;

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
pub const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:ro="urn:rustyoffice:odf" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" mc:Ignorable="ro w14""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
/// Most distinct cell edges in one table: beyond, the table goes on as another one.
const MAX_EDGES: usize = 256;

fn color(o: &mut String, colors: &[Option<u32>], i: u16) {
    match colors.get(i as usize).copied().flatten() {
        Some(c) => {
            let _ = write!(o, "{c:06X}");
        }
        None => o.push_str("auto"),
    }
}
fn fill(o: &mut String, colors: &[Option<u32>], i: u16) {
    o.push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"");
    color(o, colors, i);
    o.push_str("\"/>");
}
pub(super) fn border(o: &mut String, colors: &[Option<u32>], tag: &str, b: &Border) {
    if b.kind == "nil" {
        let _ = write!(o, "<w:{tag} w:val=\"nil\"/>");
        return;
    }
    // Twips to eighths of a point.
    let _ = write!(o, "<w:{tag} w:val=\"{}\" w:sz=\"{}\" w:space=\"{}\" w:color=\"", b.kind, (b.width as u32 * 2 / 5).clamp(2, 96), (b.space / 20).min(31));
    color(o, colors, b.color);
    o.push_str("\"/>");
}
fn flag(o: &mut String, tag: &str, v: bool) {
    let _ = write!(o, "<w:{tag}{}/>", if v { "" } else { " w:val=\"0\"" });
}
fn fonts(o: &mut String, name: &str, complex: Option<&str>, asia: Option<&str>) {
    o.push_str("<w:rFonts");
    for (a, n) in [("ascii", Some(name)), ("hAnsi", Some(name)), ("eastAsia", asia), ("cs", Some(complex.unwrap_or(name)))] {
        if let Some(n) = n {
            let _ = write!(o, " w:{a}=\"");
            xml_escape(o, n);
            o.push('"');
        }
    }
    o.push_str("/>");
}

/// Emphasis marks: RTF's word and Word's name.
pub(super) const EMPHASIS: [(&str, &str); 5] = [("accnone", "none"), ("accdot", "dot"), ("acccomma", "comma"), ("acccircle", "circle"), ("accunderdot", "underDot")];
const UNDERLINES: [&str; 18] = ["none", "single", "words", "double", "dotted", "thick", "dash", "dotDash", "dotDotDash", "wave", "dottedHeavy", "dashedHeavy", "dashDotHeavy", "dashDotDotHeavy", "wavyHeavy", "dashLong", "wavyDouble", "dashLongHeavy"];

/// Letters turned: not at all, up fitted to the line or not, and the same down, which Word does not have.
const TURNS: [&str; 5] = ["<w:eastAsianLayout w:vert=\"0\"/>", "<w:eastAsianLayout w:vert=\"1\"/>", "<w:eastAsianLayout w:vert=\"1\" w:vertCompress=\"1\"/>", "<w:eastAsianLayout w:vert=\"1\" ro:turn=\"270\"/>", "<w:eastAsianLayout w:vert=\"1\" w:vertCompress=\"1\" ro:turn=\"270\"/>"];

impl Reader<'_> {
    /// Character properties that differ from `base`.
    pub(super) fn rpr(&self, c: &Chars, base: &Chars, always_font: bool) -> String {
        let mut o = String::new();
        let mut features = None;
        let name = |i: u16| self.fonts.get(i as usize).map(|f| f.name.as_str()).filter(|n| !n.is_empty());
        if (c.font, c.font_complex, c.font_asia) != (base.font, base.font_complex, base.font_asia) || always_font {
            if let Some(f) = name(c.font) {
                // LibreOffice says in the name what the font is asked for.
                let (f, asked) = font_features::split(f);
                features = asked;
                fonts(&mut o, f, name(c.font_complex).filter(|_| c.font_complex != 0), name(c.font_asia).filter(|_| c.font_asia != 0));
            }
        }
        for (k, tag) in [(BOLD, "b"), (ITALIC, "i"), (CAPS, "caps"), (SMALL_CAPS, "smallCaps"), (STRIKE, "strike"), (DOUBLE_STRIKE, "dstrike"), (HIDDEN, "vanish"), (OUTLINE, "outline"), (SHADOW, "shadow"), (RAISED, "emboss"), (SUNKEN, "imprint"), (NO_PROOF, "noProof"), (BOLD_COMPLEX, "bCs"), (ITALIC_COMPLEX, "iCs")] {
            if (c.flags ^ base.flags) & k != 0 {
                flag(&mut o, tag, c.flags & k != 0);
            }
        }
        if c.faint > 0 && self.colors.get(c.color as usize).copied().flatten().is_none() {
            // LibreOffice does not draw faded letters whose colour is automatic.
            o.push_str("<w:color w:val=\"000000\" w:themeColor=\"text1\"/>");
        } else if c.color != base.color {
            o.push_str("<w:color w:val=\"");
            color(&mut o, &self.colors, c.color);
            o.push_str("\"/>");
        }
        if c.spacing != base.spacing {
            let _ = write!(o, "<w:spacing w:val=\"{}\"/>", c.spacing);
        }
        if c.kern != base.kern {
            let _ = write!(o, "<w:kern w:val=\"{}\"/>", c.kern);
        }
        if c.raised != base.raised {
            let _ = write!(o, "<w:position w:val=\"{}\"/>", c.raised);
        }
        if c.scale != base.scale {
            let _ = write!(o, "<w:w w:val=\"{}\"/>", if c.scale == 0 { 100 } else { c.scale });
        }
        if (c.size, c.size_complex) != (base.size, base.size_complex) {
            let _ = write!(o, "<w:sz w:val=\"{}\"/><w:szCs w:val=\"{}\"/>", c.size, if c.size_complex == 0 { c.size } else { c.size_complex });
        }
        if (c.underline, c.under_color) != (base.underline, base.under_color) {
            let _ = write!(o, "<w:u w:val=\"{}\"", UNDERLINES[c.underline as usize % UNDERLINES.len()]);
            if c.under_color != 0 {
                o.push_str(" w:color=\"");
                color(&mut o, &self.colors, c.under_color);
                o.push('"');
            }
            o.push_str("/>");
        }
        if c.border != base.border {
            border(&mut o, &self.colors, "bdr", &c.border.unwrap_or_default());
        }
        if c.background != base.background {
            fill(&mut o, &self.colors, c.background);
        }
        if c.vertical != base.vertical {
            let _ = write!(o, "<w:vertAlign w:val=\"{}\"/>", ["baseline", "superscript", "subscript"][c.vertical as usize % 3]);
        }
        let said = |v: u16, b: u16| language(v).filter(|_| v != b);
        if let (l, b @ Some(_)) | (l @ Some(_), b) = (said(c.lang, base.lang), said(c.lang_complex, base.lang_complex)) {
            o.push_str("<w:lang");
            for (k, v) in [("val", l), ("bidi", b)] {
                if let Some(v) = v {
                    let _ = write!(o, " w:{k}=\"{v}\"");
                }
            }
            o.push_str("/>");
        }
        if c.emphasis != base.emphasis {
            let _ = write!(o, "<w:em w:val=\"{}\"/>", EMPHASIS[c.emphasis as usize % EMPHASIS.len()].1);
        }
        if c.turn != base.turn {
            o.push_str(TURNS[c.turn as usize % TURNS.len()]);
        }
        if (c.overline, c.over_color) != (base.overline, base.over_color) {
            let _ = write!(o, "<ro:overline w:val=\"{}\"", UNDERLINES[c.overline as usize % UNDERLINES.len()]);
            if c.over_color != 0 {
                o.push_str(" w:color=\"");
                color(&mut o, &self.colors, c.over_color);
                o.push('"');
            }
            o.push_str("/>");
        }
        if c.faint != base.faint || c.faint > 0 && c.color != base.color {
            o.push_str("<w14:textFill><w14:solidFill><w14:srgbClr w14:val=\"");
            let k = o.len();
            color(&mut o, &self.colors, c.color);
            if &o[k..] == "auto" {
                o.replace_range(k.., "000000");
            }
            let _ = write!(o, "\"><w14:alpha w14:val=\"{}\"/></w14:srgbClr></w14:solidFill></w14:textFill>", c.faint as u32 * 1000);
        }
        if let Some(f) = features {
            font_features::write(&mut o, &format!("!{f}"));
        }
        o
    }

    /// Paragraph properties that differ from `base` (without its style name).
    pub(super) fn ppr(&self, o: &mut String, p: &Para, base: &Para) {
        if p.drop.0 > 0 && p.drop.1 > 0 {
            let _ = write!(o, "<w:framePr w:dropCap=\"{}\" w:lines=\"{}\" w:hSpace=\"{}\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"{}\"/>", if p.drop.1 == 1 { "drop" } else { "margin" }, p.drop.0, p.drop.2, if p.drop.1 == 1 { "text" } else { "page" });
        }
        for (k, tag) in [(KEEP_NEXT, "keepNext"), (KEEP_LINES, "keepLines"), (PAGE_BREAK, "pageBreakBefore"), (WIDOWS, "widowControl"), (NO_LINES, "suppressLineNumbers"), (NO_HYPHENS, "suppressAutoHyphens"), (RTL, "bidi")] {
            if (p.flags ^ base.flags) & k != 0 {
                flag(o, tag, p.flags & k != 0);
            }
        }
        let listed = p.num != 0;
        if listed {
            let _ = write!(o, "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr>", p.level.min(8), p.num);
        }
        if (p.borders, p.between, p.flags & BOX_SHADOW) != (base.borders, base.between, base.flags & BOX_SHADOW) {
            o.push_str("<w:pBdr>");
            for (k, tag) in ["top", "left", "bottom", "right"].iter().enumerate() {
                match (&p.borders[k], &base.borders[k]) {
                    (Some(b), _) => {
                        border(o, &self.colors, tag, b);
                        if p.flags & BOX_SHADOW != 0 && b.kind != "nil" {
                            o.truncate(o.len() - 2);
                            o.push_str(" w:shadow=\"1\"/>");
                        }
                    }
                    (None, Some(_)) => {
                        let _ = write!(o, "<w:{tag} w:val=\"nil\"/>");
                    }
                    _ => {}
                }
            }
            match (&p.between, &base.between) {
                (Some(b), _) => border(o, &self.colors, "between", b),
                (None, Some(_)) => o.push_str("<w:between w:val=\"nil\"/>"),
                _ => {}
            }
            o.push_str("</w:pBdr>");
        }
        if p.background != base.background {
            fill(o, &self.colors, p.background);
        }
        if p.tabs != base.tabs {
            o.push_str("<w:tabs>");
            for t in base.tabs.iter().filter(|t| !p.tabs.iter().any(|x| x.pos == t.pos)) {
                let _ = write!(o, "<w:tab w:val=\"clear\" w:pos=\"{}\"/>", t.pos);
            }
            for t in &p.tabs {
                let _ = write!(o, "<w:tab w:val=\"{}\" w:leader=\"{}\" w:pos=\"{}\"/>", t.kind, t.leader, t.pos);
            }
            o.push_str("</w:tabs>");
        }
        if (p.flags ^ base.flags) & OFF_GRID != 0 {
            flag(o, "snapToGrid", p.flags & OFF_GRID == 0);
        }
        if (p.before, p.after, p.line, p.line_multiple) != (base.before, base.after, base.line, base.line_multiple) {
            let _ = write!(o, "<w:spacing w:before=\"{}\" w:after=\"{}\"", p.before.max(0), p.after.max(0));
            let (v, rule) = match p.line {
                0 => (240, "auto"),
                l if p.line_multiple => (l.unsigned_abs(), "auto"),
                l if l < 0 => (l.unsigned_abs(), "exact"),
                l => (l.unsigned_abs(), "atLeast"),
            };
            let _ = write!(o, " w:line=\"{v}\" w:lineRule=\"{rule}\"/>");
        }
        // A list level has its own indents: what the paragraph says is written always.
        if listed || (p.left, p.right, p.first) != (base.left, base.right, base.first) {
            let _ = write!(o, "<w:ind w:left=\"{}\" w:right=\"{}\"", p.left, p.right);
            let _ = if p.first < 0 { write!(o, " w:hanging=\"{}\"/>", p.first.unsigned_abs()) } else { write!(o, " w:firstLine=\"{}\"/>", p.first) };
        }
        if (p.flags ^ base.flags) & CONTEXTUAL != 0 {
            flag(o, "contextualSpacing", p.flags & CONTEXTUAL != 0);
        }
        // The sides of RTF are those of the page, and in Word, of the paragraph.
        let align = |p: &Para| match (p.align, p.flags & RTL != 0) {
            ("left", true) => "right",
            ("right", true) => "left",
            (a, _) => a,
        };
        if align(p) != align(base) {
            let _ = write!(o, "<w:jc w:val=\"{}\"/>", align(p));
        }
        if p.font_align != base.font_align {
            let _ = write!(o, "<w:textAlignment w:val=\"{}\"/>", if p.font_align.is_empty() { "auto" } else { p.font_align });
        }
        if p.outline != base.outline && p.outline != NOT_SAID {
            let _ = write!(o, "<w:outlineLvl w:val=\"{}\"/>", p.outline.min(9));
        }
    }

    /// The rows of a finished table.
    pub(super) fn table(&self, o: &mut String, rows: &[RowDone]) {
        let mut rest = rows;
        while !rest.is_empty() {
            // As many rows as share a reasonable number of edges.
            let mut edges = std::collections::BTreeSet::new();
            let mut n = 0;
            for r in rest {
                let mut more = edges.clone();
                r.edges(&mut more);
                if n > 0 && (more.len() > MAX_EDGES || !rest[n - 1].def.placed.same_table(&r.def.placed)) {
                    break;
                }
                edges = more;
                n += 1;
            }
            let (now, later) = rest.split_at(n);
            // Two with a place of their own are never one.
            let done = rows.len() - rest.len();
            if done > 0 && !(rows[done - 1].def.placed.is_placed() && now[0].def.placed.is_placed()) {
                o.push_str("<w:p/>");
            }
            self.one_table(o, now, &edges);
            rest = later;
        }
    }
    fn one_table(&self, o: &mut String, rows: &[RowDone], edges: &std::collections::BTreeSet<i32>) {
        // Edges closer than a point are the same one, written with rounding.
        let mut grid: Vec<i32> = vec![];
        for e in edges {
            if grid.last().is_none_or(|l| e - l > 20) {
                grid.push(*e);
            }
        }
        let at = |x: i32| grid.partition_point(|g| *g < x - 20).min(grid.len().saturating_sub(1));
        let Some(first) = rows.first() else { return };
        let gap = first.def.gap.clamp(0, 2000);
        o.push_str("<w:tbl><w:tblPr>");
        // As before Word 2013, the place is that of the letters of the first cell.
        first.def.placed.write(o, -gap);
        o.push_str("<w:tblW w:w=\"0\" w:type=\"auto\"/>");
        if first.def.rtl {
            o.push_str("<w:bidiVisual/>");
        }
        if first.def.align != "left" {
            let _ = write!(o, "<w:jc w:val=\"{}\"/>", first.def.align);
        }
        let _ = write!(o, "<w:tblInd w:w=\"{}\" w:type=\"dxa\"/>", grid.first().copied().unwrap_or(0));
        if first.def.borders.iter().any(Option::is_some) {
            o.push_str("<w:tblBorders>");
            for (b, tag) in first.def.borders.iter().zip(["top", "left", "bottom", "right", "insideH", "insideV"]) {
                if let Some(b) = b {
                    border(o, &self.colors, tag, b);
                }
            }
            o.push_str("</w:tblBorders>");
        }
        let _ = write!(o, "<w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:left w:w=\"{gap}\" w:type=\"dxa\"/><w:right w:w=\"{}\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>", first.def.right.unwrap_or(gap));
        for w in grid.windows(2) {
            let _ = write!(o, "<w:gridCol w:w=\"{}\"/>", w[1] - w[0]);
        }
        o.push_str("</w:tblGrid>");
        for r in rows {
            let d = &r.def;
            o.push_str("<w:tr><w:trPr>");
            let before = at(d.left);
            if before > 0 {
                let _ = write!(o, "<w:gridBefore w:val=\"{before}\"/>");
            }
            if d.keep {
                o.push_str("<w:cantSplit/>");
            }
            if d.height != 0 {
                let _ = write!(o, "<w:trHeight w:val=\"{}\" w:hRule=\"{}\"/>", d.height.unsigned_abs().min(31_680), if d.height < 0 { "exact" } else { "atLeast" });
            }
            if d.header {
                o.push_str("<w:tblHeader/>");
            }
            o.push_str(&r.mark);
            o.push_str("</w:trPr>");
            let mut k = 0;
            let mut col = before;
            while k < r.cells.len() {
                let c = r.cell(k);
                // Cells merged sideways into this one: their (empty) content goes with it.
                let mut last = k;
                while last + 1 < r.cells.len() && r.cell(last + 1).merged_left {
                    last += 1;
                }
                let end = at(r.cell(last).right).max(col + 1);
                let _ = write!(o, "<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/>", (r.cell(last).right - grid.get(col).copied().unwrap_or(0)).max(20));
                if end - col > 1 {
                    let _ = write!(o, "<w:gridSpan w:val=\"{}\"/>", end - col);
                }
                match c.vertical_merge {
                    1 => o.push_str("<w:vMerge w:val=\"restart\"/>"),
                    2 => o.push_str("<w:vMerge/>"),
                    _ => {}
                }
                if c.borders.iter().any(Option::is_some) {
                    o.push_str("<w:tcBorders>");
                    for (b, tag) in c.borders.iter().zip(["top", "left", "bottom", "right"]) {
                        if let Some(b) = b {
                            border(o, &self.colors, tag, b);
                        }
                    }
                    o.push_str("</w:tcBorders>");
                }
                if c.background != 0 {
                    fill(o, &self.colors, c.background);
                }
                if c.pads.iter().any(Option::is_some) {
                    o.push_str("<w:tcMar>");
                    for (p, tag) in c.pads.iter().zip(["top", "left", "bottom", "right"]) {
                        if let Some(p) = p {
                            let _ = write!(o, "<w:{tag} w:w=\"{}\" w:type=\"dxa\"/>", p.clamp(&0, &2000));
                        }
                    }
                    o.push_str("</w:tcMar>");
                }
                if !c.turned.is_empty() {
                    let _ = write!(o, "<w:textDirection w:val=\"{}\"/>", c.turned);
                }
                if c.vertical != "top" {
                    let _ = write!(o, "<w:vAlign w:val=\"{}\"/>", c.vertical);
                }
                o.push_str("</w:tcPr>");
                let from = o.len();
                for x in &r.cells[k..=last] {
                    if x != EMPTY_CELL || last == k {
                        o.push_str(x);
                    }
                }
                if o.len() == from || o.ends_with("</w:tbl>") {
                    o.push_str("<w:p/>");
                }
                o.push_str("</w:tc>");
                col = end;
                k = last + 1;
            }
            o.push_str("</w:tr>");
        }
        o.push_str("</w:tbl>");
    }

    pub(super) fn sect_pr(&self, s: &Section) -> String {
        let mut o = String::from("<w:sectPr>");
        for (id, (tag, kind)) in s.areas.iter().zip([("header", "default"), ("header", "even"), ("header", "first"), ("footer", "default"), ("footer", "even"), ("footer", "first")]) {
            if let Some(id) = id {
                let _ = write!(o, "<w:{tag}Reference w:type=\"{kind}\" r:id=\"{id}\"/>");
            }
        }
        // Word stops at 22 inches. The posters of LibreOffice, from A2 on, do not.
        let page = |v: i32| v.clamp(144, 100_000);
        let margin = |v: i32| v.clamp(-31_680, 31_680);
        let _ = write!(o, "<w:type w:val=\"{}\"/><w:pgSz w:w=\"{}\" w:h=\"{}\"{}/>", s.start, page(s.width), page(s.height), if s.landscape { " w:orient=\"landscape\"" } else { "" });
        let _ = write!(
            o,
            "<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"{}\"/>",
            margin(s.margins[0]), margin(s.margins[1]), margin(s.margins[2]), margin(s.margins[3]), margin(s.header), margin(s.footer), s.gutter.clamp(0, 31_680)
        );
        self.section_more(&mut o, s);
        if s.title {
            o.push_str("<w:titlePg/>");
        }
        if s.rtl {
            o.push_str("<w:bidi/>");
        }
        if s.on_grid && s.grid > 0 {
            let _ = write!(o, "<w:docGrid w:type=\"lines\" w:linePitch=\"{}\"/>", s.grid);
        }
        o.push_str("</w:sectPr>");
        o
    }

    fn styles(&self) -> String {
        let mut o = format!("{HEADER}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr>");
        o.push_str(&self.rpr(&self.plain, &Chars { font: u16::MAX, size: 0, ..Chars::default() }, true));
        o.push_str("</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>");
        // Word's own default is the opposite of RTF's.
        flag(&mut o, "widowControl", self.default_para.flags & WIDOWS != 0);
        o.push_str("</w:pPr></w:pPrDefault></w:docDefaults>");
        if !self.styles.contains_key(&0) {
            o.push_str("<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"S0\"><w:name w:val=\"Normal\"/></w:style>");
        }
        for (n, s) in &self.styles {
            let _ = write!(o, "<w:style w:type=\"paragraph\"{} w:styleId=\"S{n}\"><w:name w:val=\"", if *n == 0 { " w:default=\"1\"" } else { "" });
            xml_escape(&mut o, if *n == 0 { "Normal" } else { &s.name });
            o.push_str("\"/>");
            let base = s.base.and_then(|b| self.styles.get(&b).map(|x| (b, x)));
            if let Some((b, _)) = base {
                let _ = write!(o, "<w:basedOn w:val=\"S{b}\"/>");
            }
            let mut p = String::new();
            if let Some(l) = self.ls.get(&s.para.ls) {
                let _ = write!(p, "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{l}\"/></w:numPr>", s.para.level.min(8));
            }
            self.ppr(&mut p, &s.para, base.map_or(&self.default_para, |b| &b.1.para));
            let r = self.rpr(&s.chars, base.map_or(&self.plain, |b| &b.1.chars), false);
            let _ = write!(o, "<w:qFormat/><w:pPr>{p}</w:pPr><w:rPr>{r}</w:rPr></w:style>");
        }
        self.character_styles(&mut o);
        o.push_str("</w:styles>");
        o
    }

    fn numbering(&self) -> String {
        let mut o = format!("{HEADER}<w:numbering {NS}>");
        for (k, l) in self.lists.iter().enumerate() {
            let _ = write!(o, "<w:abstractNum w:abstractNumId=\"{k}\"><w:multiLevelType w:val=\"{}\"/>", if l.levels.len() == 1 { "singleLevel" } else { "multilevel" });
            for (i, n) in l.levels.iter().enumerate().take(9) {
                let format = odf::text::rtf_number(n.format);
                let _ = write!(o, "<w:lvl w:ilvl=\"{i}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{format}\"/>", n.start.clamp(0, 32_767));
                if n.goes_on {
                    o.push_str("<w:lvlRestart w:val=\"0\"/>");
                }
                if n.legal {
                    o.push_str("<w:isLgl/>");
                }
                match n.follow {
                    1 => o.push_str("<w:suff w:val=\"space\"/>"),
                    2 => o.push_str("<w:suff w:val=\"nothing\"/>"),
                    _ => {}
                }
                o.push_str("<w:lvlText w:val=\"");
                xml_escape(&mut o, &n.text);
                let _ = write!(o, "\"/><w:lvlJc w:val=\"{}\"/><w:pPr>{}<w:ind w:left=\"{}\"", ["left", "center", "right"][n.align as usize % 3], n.tab.map(|t| format!("<w:tabs><w:tab w:val=\"num\" w:pos=\"{t}\"/></w:tabs>")).unwrap_or_default(), n.left);
                let _ = if n.first < 0 { write!(o, " w:hanging=\"{}\"/>", n.first.unsigned_abs()) } else { write!(o, " w:firstLine=\"{}\"/>", n.first) };
                o.push_str("</w:pPr>");
                let font = n.font.and_then(|f| self.fonts.get(f as usize)).filter(|f| !f.name.is_empty());
                if font.is_some() || n.chars.is_some() {
                    o.push_str("<w:rPr>");
                    if let Some(f) = font {
                        fonts(&mut o, &f.name, None, None);
                    }
                    if let Some(c) = &n.chars {
                        o.push_str(&self.rpr(c, &Chars { font: 0, ..self.plain }, false));
                    }
                    o.push_str("</w:rPr>");
                }
                o.push_str("</w:lvl>");
            }
            o.push_str("</w:abstractNum>");
        }
        for (k, n) in self.nums.iter().enumerate() {
            let _ = write!(o, "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{}\"/>", k + 1, n.list);
            for (l, start) in &n.starts {
                let _ = write!(o, "<w:lvlOverride w:ilvl=\"{l}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride>");
            }
            o.push_str("</w:num>");
        }
        o.push_str("</w:numbering>");
        o
    }

    pub(super) fn package(mut self) -> Result<Vec<u8>, String> {
        let mut z = Zip::new();
        let mut kinds = String::from(HEADER);
        kinds.push_str(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="bmp" ContentType="image/bmp"/><Default Extension="emf" ContentType="image/x-emf"/><Default Extension="wmf" ContentType="image/x-wmf"/>"#);
        let mut rels = std::mem::take(&mut self.stories[0].rels);
        let mut part = |z: &mut Zip, name: &str, kind: &str, xml: &str, rel: Option<&str>| {
            let _ = write!(kinds, "<Override PartName=\"/word/{name}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml\"/>");
            if let Some(r) = rel {
                rels.push((format!("rId{}", rels.len() + 1), r.into(), name.into()));
            }
            z.set(&format!("word/{name}"), xml.as_bytes())
        };
        part(&mut z, "styles.xml", "styles", &self.styles(), Some("styles"))?;
        // LibreOffice puts the endnotes of an RTF on a page of their own.
        // And justified lines do not shrink their spaces in one.
        let apart = format!("<w:compatSetting w:name=\"shrinkJustifiedSpaces\" w:uri=\"urn:rustyoffice\" w:val=\"0\"/>{}", if self.endnotes_follow { "" } else { "<w:compatSetting w:name=\"endnotesApart\" w:uri=\"urn:rustyoffice\" w:val=\"1\"/>" });
        let [first, tabs, notes] = self.settings();
        let settings = format!("{HEADER}<w:settings {NS}>{first}<w:defaultTabStop w:val=\"{}\"/>{tabs}{}{notes}<w:compat>{}{}{apart}{}</w:compat></w:settings>", self.tab.clamp(1, 31_680), if self.facing { "<w:evenAndOddHeaders/>" } else { "" }, if !self.no_grid_in_tables && self.gridded { "<w:adjustLineHeightInTable/>" } else { "" }, if self.html_spacing { "" } else { "<w:doNotUseHTMLParagraphAutoSpacing/>" }, ooxml::WORD_NOW);
        part(&mut z, "settings.xml", "settings", &settings, Some("settings"))?;
        if !self.lists.is_empty() {
            part(&mut z, "numbering.xml", "numbering", &self.numbering(), Some("numbering"))?;
        }
        for (k, (name, tag)) in [("footnotes", "footnote"), ("endnotes", "endnote")].into_iter().enumerate() {
            let (notes, r) = &self.notes[k];
            if notes.is_empty() {
                continue;
            }
            let x = format!("{HEADER}<w:{name} {NS}><w:{tag} w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:{tag}><w:{tag} w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{tag}>{notes}</w:{name}>");
            part(&mut z, &format!("{name}.xml"), name, &x, Some(name))?;
            put_rels(&mut z, &format!("word/_rels/{name}.xml.rels"), r)?;
        }
        if !self.extra_data.comments.is_empty() {
            let x = format!("{HEADER}<w:comments {NS}>{}</w:comments>", self.extra_data.comments);
            part(&mut z, "comments.xml", "comments", &x, Some("comments"))?;
            put_rels(&mut z, "word/_rels/comments.xml.rels", &self.extra_data.comment_rels)?;
        }
        for (name, xml, r) in &self.areas {
            let tag = if name.starts_with('h') { "hdr" } else { "ftr" };
            // Their relationship is made when they are read, as the section names it.
            part(&mut z, name, if tag == "hdr" { "header" } else { "footer" }, &format!("{HEADER}<w:{tag} {NS}>{xml}</w:{tag}>"), None)?;
            put_rels(&mut z, &format!("word/_rels/{name}.rels"), r)?;
        }
        let end = self.sect_pr(&self.section);
        let background = self.extra_data.background.map(|c| format!("<w:background w:color=\"{c:06X}\"/>")).unwrap_or_default();
        let body = format!("{HEADER}<w:document {NS}>{background}<w:body>{}{end}</w:body></w:document>", self.stories[0].out);
        part(&mut z, "document.xml", "document.main", &body, None)?;
        put_rels(&mut z, "word/_rels/document.xml.rels", &rels)?;
        for (n, b) in &self.media {
            z.set(&format!("word/media/{n}"), b)?;
        }
        let (title, author) = (&self.extra_data.title, &self.extra_data.author);
        let mut core = String::new();
        let more = self.core();
        if !title.is_empty() || !author.is_empty() || !more.is_empty() {
            let mut x = format!("{HEADER}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>");
            xml_escape(&mut x, title);
            x.push_str("</dc:title><dc:creator>");
            xml_escape(&mut x, author);
            x.push_str("</dc:creator>");
            x += &more;
            x.push_str("</cp:coreProperties>");
            z.set("docProps/core.xml", x.as_bytes())?;
            kinds.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>");
            core.push_str("<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>");
        }
        kinds.push_str("</Types>");
        z.set("[Content_Types].xml", kinds.as_bytes())?;
        z.set("_rels/.rels", format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}officeDocument\" Target=\"word/document.xml\"/>{core}</Relationships>").as_bytes())?;
        z.end()
    }
}

fn put_rels(z: &mut Zip, name: &str, r: &Rels) -> Result<(), String> {
    if r.is_empty() {
        return Ok(());
    }
    let mut o = format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (id, kind, target) in r {
        let _ = write!(o, "<Relationship Id=\"{id}\" Type=\"{REL}{kind}\" Target=\"{target}\"/>");
    }
    o.push_str("</Relationships>");
    z.set(name, o.as_bytes())
}

/// A picture in the line, sized in EMU. `light` and `cut`: what goes in `a:blip` and after it.
pub(super) fn drawing(n: usize, id: &str, w: i64, h: i64, alt: &str, light: &str, cut: &str) -> String {
    format!("<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{w}\" cy=\"{h}\"/><wp:docPr id=\"{n}\" name=\"Picture {n}\" descr=\"{alt}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Picture {n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{id}\">{light}</a:blip>{cut}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>")
}

/// The languages, by their Windows number.
fn language(n: u16) -> Option<&'static str> {
    odf::text::language_of(n)
}
