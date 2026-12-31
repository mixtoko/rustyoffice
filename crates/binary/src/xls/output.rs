//! Writes the workbook read from BIFF as a minimal XLSX that `spreadsheet` understands.
use ooxml::light_sort::LightSort as _;
use super::formula::error;
use super::objects::{drawing, Media};
use super::{Cell, Str, Formula, Sheet, Workbook, Value, Xf};
use crate::write::{col, xml_escape, xml_escape_text, num, Zip};
use crate::{Converted, ConvResult};
use std::collections::HashMap;
use std::fmt::Write as _;

const NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

pub(super) const PATTERNS: [&str; 19] = [
    "none", "solid", "mediumGray", "darkGray", "lightGray", "darkHorizontal", "darkVertical", "darkDown", "darkUp",
    "darkGrid", "darkTrellis", "lightHorizontal", "lightVertical", "lightDown", "lightUp", "lightGrid",
    "lightTrellis", "gray125", "gray0625",
];

pub(super) const STROKES: [&str; 14] = [
    "", "thin", "medium", "dashed", "dotted", "thick", "double", "hair", "mediumDashed", "dashDot", "mediumDashDot",
    "dashDotDot", "mediumDashDotDot", "slantDashDot",
];

/// The area or the titles to print, that LibreOffice writes in an XLS as `(A1:B2,D1:E9)`: with the
/// parentheses they are not a list of ranges, and nothing would be said of what is printed.
pub(crate) fn printed_name<'a>(name: &str, formula: &'a str) -> &'a str {
    let of_printing = ["_xlnm.Print_Area", "_xlnm.Print_Titles"].contains(&name);
    formula.strip_prefix('(').and_then(|f| f.strip_suffix(')')).filter(|f| of_printing && !f.contains(['(', ')'])).unwrap_or(formula)
}

pub fn xlsx(l: &Workbook) -> ConvResult {
    let sheets: Vec<usize> = (0..l.sheets.len()).filter(|&i| l.sheets[i].kind == 0 || !l.sheets[i].drawing.objects.is_empty()).collect();
    if sheets.is_empty() {
        return Err("El libro de Excel no tiene hojas de cálculo que se puedan abrir.".into());
    }
    let mut z = Zip::new();
    let mut kinds = String::from(HEADER);
    kinds.push_str(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#);
    let mut wrels = format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    let mut workbook = format!("{HEADER}<workbook {NS}>");
    if l.f1904 {
        workbook.push_str("<workbookPr date1904=\"1\"/>");
    }
    // Position of each BIFF sheet in the XLSX (macro sheets do not get through).
    let mut position: HashMap<usize, usize> = HashMap::new();
    for (k, &i) in sheets.iter().enumerate() {
        position.insert(i, k);
    }
    let active = position.get(&(l.active as usize)).copied().unwrap_or(0);
    let _ = write!(workbook, "<bookViews><workbookView activeTab=\"{active}\"/></bookViews><sheets>");
    for (k, &i) in sheets.iter().enumerate() {
        let h = &l.sheets[i];
        let n = k + 1;
        workbook.push_str("<sheet name=\"");
        xml_escape(&mut workbook, &sheet_name(&h.name, k));
        let _ = write!(workbook, "\" sheetId=\"{n}\"");
        match h.state {
            1 => workbook.push_str(" state=\"hidden\""),
            2 => workbook.push_str(" state=\"veryHidden\""),
            _ => {}
        }
        let _ = write!(workbook, " r:id=\"rId{n}\"/>");
        let _ = write!(wrels, "<Relationship Id=\"rId{n}\" Type=\"{REL}worksheet\" Target=\"worksheets/sheet{n}.xml\"/>");
        let _ = write!(kinds, "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>");
    }
    workbook.push_str("</sheets>");
    let mut names = String::new();
    let mut warnings = l.warnings.clone();
    for n in &l.names {
        if n.function {
            continue;
        }
        let Some(f) = &n.formula else {
            if !n.name.starts_with("_xlnm.") {
                warning(&mut warnings, "algunos nombres definidos no se pudieron traducir");
            }
            continue;
        };
        let local = match n.sheet {
            Some(h) => match position.get(&(h as usize)) {
                Some(&k) => Some(k),
                None => continue,
            },
            None => None,
        };
        names.push_str("<definedName name=\"");
        xml_escape(&mut names, &n.name);
        names.push('"');
        if let Some(k) = local {
            let _ = write!(names, " localSheetId=\"{k}\"");
        }
        if n.hidden {
            names.push_str(" hidden=\"1\"");
        }
        names.push('>');
        xml_escape(&mut names, printed_name(&n.name, f));
        names.push_str("</definedName>");
    }
    if !names.is_empty() {
        let _ = write!(workbook, "<definedNames>{names}</definedNames>");
    }
    workbook.push_str("</workbook>");
    let k = sheets.len();
    let _ = write!(wrels, "<Relationship Id=\"rId{}\" Type=\"{REL}styles\" Target=\"styles.xml\"/>", k + 1);
    let _ = write!(wrels, "<Relationship Id=\"rId{}\" Type=\"{REL}sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>", k + 2);

    let mut media = Media::new(&l.art);
    for (k, &i) in sheets.iter().enumerate() {
        let n = k + 1;
        let h = &l.sheets[i];
        let art = drawing(l, h, &mut media);
        let (x, rels, extra) = sheet(l, h, n, k == active, art.is_some());
        if let Some((x, rels)) = art {
            z.set(&format!("xl/drawings/drawing{n}.xml"), x.as_bytes())?;
            z.set(&format!("xl/drawings/_rels/drawing{n}.xml.rels"), format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>").as_bytes())?;
            let _ = write!(kinds, "<Override PartName=\"/xl/drawings/drawing{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/>");
        }
        z.set(&format!("xl/worksheets/sheet{n}.xml"), x.as_bytes())?;
        if let Some(r) = rels {
            z.set(&format!("xl/worksheets/_rels/sheet{n}.xml.rels"), r.as_bytes())?;
        }
        for (name, b) in extra {
            if name.ends_with(".xml") {
                let _ = write!(kinds, "<Override PartName=\"/{name}\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml\"/>");
            }
            z.set(&name, b.as_bytes())?;
        }
    }
    for (n, x) in &media.charts {
        z.set(&format!("xl/charts/{n}"), x.as_bytes())?;
        let _ = write!(kinds, "<Override PartName=\"/xl/charts/{n}\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>");
    }
    for ext in ["png", "jpeg", "bmp", "tiff", "emf", "wmf"] {
        if media.parts.iter().any(|p| p.0.ends_with(ext)) {
            let kind = if matches!(ext, "emf" | "wmf") { format!("x-{ext}") } else { ext.into() };
            kinds = kinds.replacen("<Override ", &format!("<Default Extension=\"{ext}\" ContentType=\"image/{kind}\"/><Override "), 1);
        }
    }
    for (n, b) in &media.parts {
        z.set(&format!("xl/media/{n}"), b)?;
    }
    for w in &media.warnings {
        warning(&mut warnings, w);
    }
    kinds.push_str("</Types>");
    z.set("[Content_Types].xml", kinds.as_bytes())?;
    z.set("_rels/.rels", format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>").as_bytes())?;
    z.set("xl/workbook.xml", workbook.as_bytes())?;
    z.set("xl/_rels/workbook.xml.rels", wrels.as_bytes())?;
    z.set("xl/styles.xml", styles(l).as_bytes())?;
    z.set("xl/sharedStrings.xml", strings(l).as_bytes())?;
    Ok(Converted { bytes: z.end()?, warnings })
}

fn warning(v: &mut Vec<String>, a: &str) {
    if !v.iter().any(|x| x == a) {
        v.push(a.into());
    }
}

/// Excel does not allow empty sheet names or names containing `[]:*?/\`.
fn sheet_name(n: &str, k: usize) -> String {
    let s: String = n.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
    if s.trim().is_empty() {
        format!("{}{}", ooxml::word("Hoja"), k + 1)
    } else {
        s
    }
}

fn color(o: &mut String, l: &Workbook, tag: &str, i: u16) {
    if let Some(c) = l.color(i) {
        let _ = write!(o, "<{tag} rgb=\"FF{c:06X}\"/>");
    }
}

fn font(o: &mut String, l: &Workbook, f: &super::Font, rpr: bool) {
    if f.bold {
        o.push_str("<b/>");
    }
    if f.italic {
        o.push_str("<i/>");
    }
    if f.strike {
        o.push_str("<strike/>");
    }
    match f.underline {
        1 => o.push_str("<u/>"),
        2 => o.push_str("<u val=\"double\"/>"),
        0x21 => o.push_str("<u val=\"singleAccounting\"/>"),
        0x22 => o.push_str("<u val=\"doubleAccounting\"/>"),
        _ => {}
    }
    match f.position {
        1 => o.push_str("<vertAlign val=\"superscript\"/>"),
        2 => o.push_str("<vertAlign val=\"subscript\"/>"),
        _ => {}
    }
    let _ = write!(o, "<sz val=\"{}\"/>", if f.height >= 20 { f.height as f64 / 20. } else { 10. });
    color(o, l, "color", f.color);
    o.push_str(if rpr { "<rFont val=\"" } else { "<name val=\"" });
    xml_escape(o, if f.name.is_empty() { "Arial" } else { &f.name });
    o.push_str("\"/>");
}

fn styles(l: &Workbook) -> String {
    let mut o = format!("{HEADER}<styleSheet {NS}>");
    let fmts: Vec<&(u16, String)> = l.formats.iter().filter(|f| f.0 > 0).collect();
    if !fmts.is_empty() {
        let _ = write!(o, "<numFmts count=\"{}\">", fmts.len());
        for (id, c) in fmts {
            let _ = write!(o, "<numFmt numFmtId=\"{id}\" formatCode=\"");
            xml_escape(&mut o, c);
            o.push_str("\"/>");
        }
        o.push_str("</numFmts>");
    }
    let default = [super::Font { height: 200, name: "Arial".into(), color: 0x7FFF, ..Default::default() }];
    let fonts: &[super::Font] = if l.fonts.is_empty() { &default } else { &l.fonts };
    let _ = write!(o, "<fonts count=\"{}\">", fonts.len());
    for f in fonts {
        o.push_str("<font>");
        font(&mut o, l, f, false);
        o.push_str("</font>");
    }
    o.push_str("</fonts>");
    // Fills and borders are shared between XFs: each one is written once.
    let default_xf = [Xf { format: 0, v: 2, locked: true, ..Default::default() }];
    let xfs: &[Xf] = if l.xfs.is_empty() { &default_xf } else { &l.xfs };
    let mut fills: Vec<(u8, Option<u32>, Option<u32>)> = vec![(0, None, None), (17, None, None)];
    let mut borders: Vec<super::Borders> = vec![Default::default()];
    let mut ids = Vec::with_capacity(xfs.len());
    for x in xfs {
        let r = if x.pattern == 0 { (0, None, None) } else { (x.pattern.min(18), l.color(x.in_front), l.color(x.behind)) };
        let go_to = fills.iter().position(|y| *y == r).unwrap_or_else(|| {
            fills.push(r);
            fills.len() - 1
        });
        let ib = borders.iter().position(|y| *y == x.borders).unwrap_or_else(|| {
            borders.push(x.borders.clone());
            borders.len() - 1
        });
        ids.push((go_to, ib));
    }
    let _ = write!(o, "<fills count=\"{}\">", fills.len());
    for (p, a, b) in &fills {
        let _ = write!(o, "<fill><patternFill patternType=\"{}\">", PATTERNS[*p as usize]);
        if let Some(a) = a {
            let _ = write!(o, "<fgColor rgb=\"FF{a:06X}\"/>");
        }
        if let Some(b) = b {
            let _ = write!(o, "<bgColor rgb=\"FF{b:06X}\"/>");
        }
        o.push_str("</patternFill></fill>");
    }
    o.push_str("</fills>");
    let _ = write!(o, "<borders count=\"{}\">", borders.len());
    for b in &borders {
        o.push_str("<border");
        if b.diagonal & 1 != 0 {
            o.push_str(" diagonalDown=\"1\"");
        }
        if b.diagonal & 2 != 0 {
            o.push_str(" diagonalUp=\"1\"");
        }
        o.push('>');
        for (k, e) in ["left", "right", "top", "bottom", "diagonal"].iter().enumerate() {
            let (t, c) = b.sides[k];
            match STROKES.get(t as usize).filter(|t| !t.is_empty()) {
                Some(t) => {
                    let _ = write!(o, "<{e} style=\"{t}\">");
                    color(&mut o, l, "color", c);
                    let _ = write!(o, "</{e}>");
                }
                None => {
                    let _ = write!(o, "<{e}/>");
                }
            }
        }
        o.push_str("</border>");
    }
    o.push_str("</borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>");
    const H: [&str; 8] = ["general", "left", "center", "right", "fill", "justify", "centerContinuous", "distributed"];
    const V: [&str; 5] = ["top", "center", "bottom", "justify", "distributed"];
    let _ = write!(o, "<cellXfs count=\"{}\">", xfs.len());
    for (x, (go_to, ib)) in xfs.iter().zip(ids) {
        let f = if (x.font as usize) < fonts.len() { x.font } else { 0 };
        let _ = write!(o, "<xf numFmtId=\"{}\" fontId=\"{f}\" fillId=\"{go_to}\" borderId=\"{ib}\" xfId=\"0\"", x.format);
        if x.format != 0 {
            o.push_str(" applyNumberFormat=\"1\"");
        }
        let mut a = String::new();
        if x.h > 0 && (x.h as usize) < H.len() {
            let _ = write!(a, " horizontal=\"{}\"", H[x.h as usize]);
        }
        if x.v != 2 && (x.v as usize) < V.len() {
            let _ = write!(a, " vertical=\"{}\"", V[x.v as usize]);
        }
        if x.fitting {
            a.push_str(" wrapText=\"1\"");
        }
        if x.indent > 0 {
            let _ = write!(a, " indent=\"{}\"", x.indent);
        }
        if x.rotation > 0 && (x.rotation <= 180 || x.rotation == 255) {
            let _ = write!(a, " textRotation=\"{}\"", x.rotation);
        }
        if x.shrink {
            a.push_str(" shrinkToFit=\"1\"");
        }
        let protec = !x.locked || x.hidden;
        if a.is_empty() && !protec {
            o.push_str("/>");
            continue;
        }
        o.push('>');
        if !a.is_empty() {
            let _ = write!(o, "<alignment{a}/>");
        }
        if protec {
            let _ = write!(o, "<protection locked=\"{}\" hidden=\"{}\"/>", x.locked as u8, x.hidden as u8);
        }
        o.push_str("</xf>");
    }
    o.push_str("</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>");
    if !l.dxfs.is_empty() {
        let _ = write!(o, "<dxfs count=\"{}\">{}</dxfs>", l.dxfs.len(), l.dxfs.concat());
    }
    o.push_str("</styleSheet>");
    o
}

fn t(o: &mut String, s: &str) {
    if s.starts_with(char::is_whitespace) || s.ends_with(char::is_whitespace) {
        o.push_str("<t xml:space=\"preserve\">");
    } else {
        o.push_str("<t>");
    }
    xml_escape_text(o, s);
    o.push_str("</t>");
}

fn rich(o: &mut String, l: &Workbook, c: &Str) {
    if c.runs.is_empty() {
        t(o, &c.text);
        return;
    }
    let u: Vec<u16> = c.text.encode_utf16().collect();
    let mut cuts: Vec<(usize, Option<u16>)> = vec![(0, None)];
    for &(i, f) in &c.runs {
        let i = (i as usize).min(u.len());
        if cuts.last().is_some_and(|c| c.0 == i) {
            cuts.pop();
        }
        if cuts.last().is_none_or(|c| c.0 < i) || cuts.is_empty() {
            cuts.push((i, Some(f)));
        }
    }
    for (k, &(i, f)) in cuts.iter().enumerate() {
        let end = cuts.get(k + 1).map_or(u.len(), |c| c.0);
        if end <= i {
            continue;
        }
        o.push_str("<r>");
        if let Some(f) = f.and_then(|f| l.fonts.get(f as usize)) {
            o.push_str("<rPr>");
            font(o, l, f, true);
            o.push_str("</rPr>");
        }
        t(o, &String::from_utf16_lossy(&u[i..end]));
        o.push_str("</r>");
    }
}

fn strings(l: &Workbook) -> String {
    let mut o = String::with_capacity(64 + l.sst.iter().map(|c| c.text.len() + 16).sum::<usize>());
    o.push_str(HEADER);
    let _ = write!(o, "<sst {NS} count=\"{0}\" uniqueCount=\"{0}\">", l.sst.len());
    for c in &l.sst {
        o.push_str("<si>");
        rich(&mut o, l, c);
        o.push_str("</si>");
    }
    o.push_str("</sst>");
    o
}

fn cell(o: &mut String, f: u16, c: u16) {
    col(o, c as u32);
    let _ = write!(o, "{}", f as u32 + 1);
}

pub(super) fn range(o: &mut String, r: [u16; 4]) {
    cell(o, r[0], r[2]);
    if r[0] != r[1] || r[2] != r[3] {
        o.push(':');
        cell(o, r[1], r[3]);
    }
}

fn value(o: &mut String, l: &Workbook, v: &Value, s: &str, f: Option<&Formula>) {
    let kind = match v {
        Value::Sst(_) => " t=\"s\"",
        Value::Text(_) if f.is_some() => " t=\"str\"",
        Value::Text(_) => " t=\"inlineStr\"",
        Value::Bool(_) => " t=\"b\"",
        Value::Error(_) => " t=\"e\"",
        _ => "",
    };
    o.push_str(s);
    o.push_str(kind);
    o.push('>');
    if let Some(f) = f {
        if let Some(x) = &f.text {
            match f.matrix {
                Some(r) => {
                    o.push_str("<f t=\"array\" ref=\"");
                    range(o, r);
                    o.push_str("\">");
                }
                None => o.push_str("<f>"),
            }
            xml_escape(o, x);
            o.push_str("</f>");
        }
    }
    match v {
        Value::Num(n) => {
            o.push_str("<v>");
            num(o, *n);
            o.push_str("</v>");
        }
        Value::Sst(i) => {
            let i = if (*i as usize) < l.sst.len() { *i } else { 0 };
            let _ = write!(o, "<v>{i}</v>");
        }
        Value::Text(x) if f.is_some() => {
            o.push_str("<v>");
            xml_escape_text(o, x);
            o.push_str("</v>");
        }
        Value::Text(x) => {
            o.push_str("<is>");
            t(o, x);
            o.push_str("</is>");
        }
        Value::Bool(b) => {
            let _ = write!(o, "<v>{}</v>", *b as u8);
        }
        Value::Error(e) => {
            let _ = write!(o, "<v>{}</v>", error(*e));
        }
        Value::Empty | Value::Formula(_) => {}
    }
    o.push_str("</c>");
}

/// XML of the sheet, its relationships and attached parts (comments).
fn sheet(l: &Workbook, h: &Sheet, n: usize, active: bool, art: bool) -> (String, Option<String>, Vec<(String, String)>) {
    let nxf = l.xfs.len().max(1) as u16;
    let mut o = String::with_capacity(1024 + h.cells.len() * 34);
    o.push_str(HEADER);
    let _ = write!(o, "<worksheet {NS}>");
    if h.page.fit || h.tab.is_some() {
        o.push_str("<sheetPr>");
        if let Some(c) = h.tab {
            let _ = write!(o, "<tabColor rgb=\"FF{c:06X}\"/>");
        }
        o.push_str(if h.page.fit { "<pageSetUpPr fitToPage=\"1\"/></sheetPr>" } else { "</sheetPr>" });
    }
    if let (Some(a), Some(b)) = (h.cells.first(), h.cells.last()) {
        let maxc = h.cells.iter().map(|c| c.c).max().unwrap_or(0);
        o.push_str("<dimension ref=\"");
        range(&mut o, [a.f, b.f, 0, maxc]);
        o.push_str("\"/>");
    }
    o.push_str("<sheetViews><sheetView workbookViewId=\"0\"");
    if h.no_gridlines {
        o.push_str(" showGridLines=\"0\"");
    }
    if h.right_to_left {
        o.push_str(" rightToLeft=\"1\"");
    }
    if active {
        o.push_str(" tabSelected=\"1\"");
    }
    if let Some(z) = h.zoom.filter(|z| (10..=400).contains(z)) {
        let _ = write!(o, " zoomScale=\"{z}\"");
    }
    match h.panel {
        Some((c, f)) if c > 0 || f > 0 => {
            o.push_str("><pane");
            if c > 0 {
                let _ = write!(o, " xSplit=\"{c}\"");
            }
            if f > 0 {
                let _ = write!(o, " ySplit=\"{f}\"");
            }
            o.push_str(" topLeftCell=\"");
            cell(&mut o, f, c);
            let p = match (c > 0, f > 0) {
                (true, true) => "bottomRight",
                (false, true) => "bottomLeft",
                _ => "topRight",
            };
            let _ = write!(o, "\" activePane=\"{p}\" state=\"frozen\"/></sheetView></sheetViews>");
        }
        _ => o.push_str("/></sheetViews>"),
    }
    let height = h.default_height.filter(|a| *a > 0.).unwrap_or(12.75);
    o.push_str("<sheetFormatPr");
    if let Some(b) = h.base_width.filter(|b| *b > 0 && *b < 256) {
        let _ = write!(o, " baseColWidth=\"{b}\"");
    }
    if let Some(a) = h.default_width.filter(|a| *a > 0.) {
        let _ = write!(o, " defaultColWidth=\"{a}\"");
    }
    let _ = write!(o, " defaultRowHeight=\"{height}\"/>");
    if !h.columns.is_empty() {
        o.push_str("<cols>");
        let mut cs = h.columns.clone();
        cs.light_sort_by_key(|c| c.de);
        let mut until = 0u32;
        for c in cs {
            // Overlapping or reversed ranges are not valid in XLSX.
            let de = (c.de as u32).max(until);
            if c.a as u32 + 1 <= de {
                continue;
            }
            let _ = write!(o, "<col min=\"{}\" max=\"{}\" width=\"{}\" customWidth=\"1\"", de + 1, c.a as u32 + 1, c.width);
            if c.fitted {
                o.push_str(" bestFit=\"1\"");
            }
            if c.xf != 15 && c.xf < nxf {
                let _ = write!(o, " style=\"{}\"", c.xf);
            }
            if c.hidden {
                o.push_str(" hidden=\"1\"");
            }
            if c.level > 0 {
                let _ = write!(o, " outlineLevel=\"{}\"", c.level);
            }
            o.push_str("/>");
            until = c.a as u32 + 1;
        }
        o.push_str("</cols>");
    }
    o.push_str("<sheetData>");
    let mut rows: Vec<u16> = h
        .rows
        .iter()
        .filter(|(_, x)| x.hidden || x.xf.is_some() || x.level > 0 || x.own || (x.height - height).abs() > 0.05)
        .map(|(f, _)| *f)
        .collect();
    rows.light_sort();
    let mut fs = rows.iter().peekable();
    let mut cs = h.cells.iter().peekable();
    let mut buf = String::new();
    loop {
        let f = match (fs.peek(), cs.peek()) {
            (Some(&&a), Some(b)) => a.min(b.f),
            (Some(&&a), None) => a,
            (None, Some(b)) => b.f,
            (None, None) => break,
        };
        if fs.peek() == Some(&&f) {
            fs.next();
        }
        let _ = write!(o, "<row r=\"{}\"", f as u32 + 1);
        if let Some(x) = h.rows.get(&f) {
            if x.own || (x.height - height).abs() > 0.05 {
                let _ = write!(o, " ht=\"{}\"", x.height);
                if x.own {
                    o.push_str(" customHeight=\"1\"");
                }
            }
            if x.hidden {
                o.push_str(" hidden=\"1\"");
            }
            if let Some(s) = x.xf.filter(|&s| s < nxf) {
                let _ = write!(o, " s=\"{s}\" customFormat=\"1\"");
            }
            if x.level > 0 {
                let _ = write!(o, " outlineLevel=\"{}\"", x.level);
            }
        }
        o.push('>');
        while let Some(c) = cs.peek().filter(|c| c.f == f) {
            write_cell(&mut o, &mut buf, l, c, nxf);
            cs.next();
        }
        o.push_str("</row>");
    }
    o.push_str("</sheetData>");
    if let Some(r) = h.filter {
        o.push_str("<autoFilter ref=\"");
        range(&mut o, r);
        if h.criteria.is_empty() {
            o.push_str("\"/>");
        } else {
            let _ = write!(o, "\">{}</autoFilter>", h.criteria);
        }
    }
    if !h.merged.is_empty() {
        let _ = write!(o, "<mergeCells count=\"{}\">", h.merged.len());
        for r in &h.merged {
            o.push_str("<mergeCell ref=\"");
            range(&mut o, *r);
            o.push_str("\"/>");
        }
        o.push_str("</mergeCells>");
    }
    h.conditional.iter().for_each(|x| o.push_str(x));
    if !h.validations.is_empty() {
        let _ = write!(o, "<dataValidations count=\"{}\">{}</dataValidations>", h.validations.len(), h.validations.concat());
    }
    let mut rels = String::new();
    let mut nrel = 0;
    if !h.links.is_empty() {
        o.push_str("<hyperlinks>");
        for e in &h.links {
            o.push_str("<hyperlink ref=\"");
            range(&mut o, e.range);
            o.push('"');
            if let Some(u) = &e.url {
                nrel += 1;
                let _ = write!(o, " r:id=\"rId{nrel}\"");
                let _ = write!(rels, "<Relationship Id=\"rId{nrel}\" Type=\"{REL}hyperlink\" Target=\"");
                xml_escape(&mut rels, u);
                rels.push_str("\" TargetMode=\"External\"/>");
            }
            if let Some(x) = &e.location {
                o.push_str(" location=\"");
                xml_escape(&mut o, x.trim_start_matches('#'));
                o.push('"');
            }
            if let Some(x) = &e.note {
                o.push_str(" tooltip=\"");
                xml_escape(&mut o, x);
                o.push('"');
            }
            o.push_str("/>");
        }
        o.push_str("</hyperlinks>");
    }
    let p = &h.page;
    if p.gridlines || p.headings || p.centered.0 || p.centered.1 {
        o.push_str("<printOptions");
        for (k, v) in [("horizontalCentered", p.centered.0), ("verticalCentered", p.centered.1), ("headings", p.headings), ("gridLines", p.gridlines)] {
            if v {
                let _ = write!(o, " {k}=\"1\"");
            }
        }
        o.push_str("/>");
    }
    if p.margins.iter().any(|m| m.is_some()) || p.area_margins.is_some() {
        let (above, below) = p.area_margins.unwrap_or((0.5, 0.5));
        let m = |i: usize, d: f64| p.margins[i].unwrap_or(d);
        let _ = write!(o, "<pageMargins left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\" header=\"{above}\" footer=\"{below}\"/>", m(0, 0.75), m(1, 0.75), m(2, 1.), m(3, 1.));
    }
    if p.paper.is_some() || p.scale.is_some() || p.horizontal || p.fit || p.first_number.is_some() || p.over_then_down || p.notes.is_some() {
        // Not known here, it is that of the country: in a sheet of XLSX, not saying it is Letter.
        let paper = p.paper.map_or(ooxml::paper::PAPERS[ooxml::paper::usual() as usize].3, u32::from);
        let _ = write!(o, "<pageSetup paperSize=\"{paper}\"");
        if let Some(x) = p.scale {
            let _ = write!(o, " scale=\"{x}\"");
        }
        if let Some(n) = p.first_number {
            let _ = write!(o, " firstPageNumber=\"{n}\"");
        }
        if p.fit {
            let _ = write!(o, " fitToWidth=\"{}\" fitToHeight=\"{}\"", p.fitting.0, p.fitting.1);
        }
        if p.over_then_down {
            o.push_str(" pageOrder=\"overThenDown\"");
        }
        if let Some(k) = p.notes {
            let _ = write!(o, " cellComments=\"{k}\"");
        }
        if p.horizontal {
            o.push_str(" orientation=\"landscape\"");
        }
        if p.first_number.is_some() {
            o.push_str(" useFirstPageNumber=\"1\"");
        }
        o.push_str("/>");
    }
    if !p.header.is_empty() || !p.footer.is_empty() || p.even.is_some() || p.first.is_some() {
        o.push_str("<headerFooter");
        for (k, v) in [("differentOddEven", &p.even), ("differentFirst", &p.first)] {
            if v.is_some() {
                let _ = write!(o, " {k}=\"1\"");
            }
        }
        o.push('>');
        let texts = |v: &Option<(String, String)>| v.clone().unwrap_or_default();
        let (even, first) = (texts(&p.even), texts(&p.first));
        for (e, x) in [("oddHeader", &p.header), ("oddFooter", &p.footer), ("evenHeader", &even.0), ("evenFooter", &even.1), ("firstHeader", &first.0), ("firstFooter", &first.1)] {
            if !x.is_empty() {
                let _ = write!(o, "<{e}>");
                xml_escape(&mut o, x);
                let _ = write!(o, "</{e}>");
            }
        }
        o.push_str("</headerFooter>");
    }
    for (k, v, max) in [("rowBreaks", &p.breaks[0], 16383), ("colBreaks", &p.breaks[1], 1048575)] {
        if !v.is_empty() {
            let _ = write!(o, "<{k} count=\"{0}\" manualBreakCount=\"{0}\">", v.len());
            for b in v {
                let _ = write!(o, "<brk id=\"{b}\" max=\"{max}\" man=\"1\"/>");
            }
            let _ = write!(o, "</{k}>");
        }
    }
    if art {
        nrel += 1;
        let _ = write!(rels, "<Relationship Id=\"rId{nrel}\" Type=\"{REL}drawing\" Target=\"../drawings/drawing{n}.xml\"/>");
        let _ = write!(o, "<drawing r:id=\"rId{nrel}\"/>");
    }
    let mut extra = vec![];
    if !h.notes.is_empty() {
        let (c, v) = notes(l, h, n);
        let _ = write!(rels, "<Relationship Id=\"rId{}\" Type=\"{REL}comments\" Target=\"../comments{n}.xml\"/>", nrel + 1);
        let _ = write!(rels, "<Relationship Id=\"rId{}\" Type=\"{REL}vmlDrawing\" Target=\"../drawings/vmlDrawing{n}.vml\"/>", nrel + 2);
        let _ = write!(o, "<legacyDrawing r:id=\"rId{}\"/>", nrel + 2);
        extra.push((format!("xl/comments{n}.xml"), c));
        extra.push((format!("xl/drawings/vmlDrawing{n}.vml"), v));
    }
    o.push_str("</worksheet>");
    let rels = (!rels.is_empty()).then(|| {
        format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>")
    });
    (o, rels, extra)
}

fn write_cell(o: &mut String, buf: &mut String, l: &Workbook, c: &Cell, nxf: u16) {
    buf.clear();
    buf.push_str("<c r=\"");
    cell(buf, c.f, c.c);
    buf.push('"');
    if c.xf != 0 && c.xf < nxf {
        let _ = write!(buf, " s=\"{}\"", c.xf);
    }
    match &c.v {
        Value::Empty => {
            o.push_str(buf);
            o.push_str("/>");
        }
        Value::Formula(f) => value(o, l, &f.result, buf, Some(f)),
        v => value(o, l, v, buf, None),
    }
}

/// Comments and their VML drawing (Excel does not show them without it).
fn notes(l: &Workbook, h: &Sheet, n: usize) -> (String, String) {
    let mut authors: Vec<&str> = vec![];
    for (_, _, a, _) in &h.notes {
        if !authors.contains(&a.as_str()) {
            authors.push(a);
        }
    }
    let mut c = format!("{HEADER}<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors>");
    for a in &authors {
        c.push_str("<author>");
        xml_escape(&mut c, a);
        c.push_str("</author>");
    }
    c.push_str("</authors><commentList>");
    let mut v = format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{n}\"/></o:shapelayout><v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>");
    for (k, (f, col_, a, t_)) in h.notes.iter().enumerate() {
        let id = authors.iter().position(|x| x == a).unwrap_or(0);
        c.push_str("<comment ref=\"");
        cell(&mut c, *f, *col_);
        let _ = write!(c, "\" authorId=\"{id}\"><text>");
        rich(&mut c, l, t_);
        c.push_str("</text></comment>");
        let (seen, mark) = if h.shown_notes.contains(&(*f, *col_)) { ("visible", "<x:Visible/>") } else { ("hidden", "") };
        let _ = write!(v, "<v:shape id=\"_x0000_s{}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:108pt;height:59.25pt;z-index:{};visibility:{seen}\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{}, 15, {}, 2, {}, 15, {}, 16</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{f}</x:Row><x:Column>{col_}</x:Column>{mark}</x:ClientData></v:shape>",
            n * 1024 + k + 1, k + 1, *col_ as u32 + 1, f, *col_ as u32 + 3, *f as u32 + 4);
    }
    c.push_str("</commentList></comments>");
    v.push_str("</xml>");
    (c, v)
}
