//! Writes the document read from Word 97 as DOCX: body, styles, lists, notes,
//! headers and footers, and inline images. What floats around the text is in `drawing`.
use ooxml::light_sort::LightSort as _;
use super::{drawing, image};
use super::prop::{Border, CharProps, Toggle, Row, ParaProps, Sec, ITALIC, DOUBLE, CAPS, BOLD, HIDDEN, OUTLINE, SHADOW, EMBOSS, IMPRINT, STRIKE, SMALL_CAPS};
use super::Doc;
use crate::write::{xml_escape, Zip};
use crate::{Converted, ConvResult};
use std::collections::HashMap;
use std::fmt::Write as _;

pub(super) const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
pub(super) const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

/// The threads of the comments, whose type is not among the usual ones.
const EXTENDED: &str = "http://schemas.microsoft.com/office/2011/relationships/commentsExtended";

/// Relationships of a part: type and target.
pub(super) type Rels = Vec<(&'static str, String)>;

/// The phonetic guide of the field that begins at `k`, and where it ends.
fn ruby_field(text: &[u16], k: usize) -> Option<(ooxml::ruby::Eq, usize)> {
    let s = &text[k + 1..text.len().min(k + 1000)];
    let n = s.iter().position(|c| matches!(c, 0x13..=0x15))?;
    // With the separator, if it has one, the result is empty.
    let end = n + s[n..].iter().position(|c| *c == 0x15)?;
    if s[n] == 0x13 || s[n..end].len() > 1 {
        return None;
    }
    let i = String::from_utf16_lossy(&s[..n]);
    Some((ooxml::ruby::Eq::read(&i)?, k + end + 2))
}
pub(super) struct Writer<'d, 'a> {
    pub(super) d: &'d Doc<'a>,
    ids: Vec<String>,
    rpr: HashMap<(usize, usize, usize, usize, u16), (String, CharProps)>,
    pub(super) media: Vec<(String, Vec<u8>)>,
    /// Pictures of the store already kept, and boxes whose text has already been written.
    pub(super) stored: HashMap<u32, Option<String>>,
    pub(super) boxes: std::collections::HashSet<(bool, usize)>,
    /// First comment mark not yet written.
    mark: usize,
    calls: HashMap<u32, (bool, usize)>,
    pub(super) drawings: usize,
    pub(super) warnings: Vec<String>,
    /// State of the open fields: has the separator already been passed?
    pub(super) fields: Vec<bool>,
    /// Where the field with a phonetic guide that has already been written ends.
    guided: u32,
}

pub fn docx(d: &Doc) -> ConvResult {
    let mut e = Writer {
        d,
        ids: style_ids(d),
        rpr: HashMap::new(),
        media: vec![],
        stored: HashMap::new(),
        boxes: Default::default(),
        mark: 0,
        calls: HashMap::new(),
        drawings: 0,
        warnings: d.warnings.clone(),
        fields: vec![],
        guided: 0,
    };
    for (k, notes) in d.notes.iter().enumerate() {
        for (i, (cp, _)) in notes.iter().enumerate() {
            e.calls.insert(*cp, (k == 1, i + 1));
        }
    }
    let mut z = Zip::new();
    let mut kinds = String::from(HEADER);
    kinds.push_str(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="bmp" ContentType="image/bmp"/><Default Extension="emf" ContentType="image/x-emf"/><Default Extension="wmf" ContentType="image/x-wmf"/><Default Extension="tiff" ContentType="image/tiff"/>"#);
    let kind = |t: &mut String, p: &str, c: &str| {
        let _ = write!(t, "<Override PartName=\"/word/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{c}+xml\"/>");
    };
    kind(&mut kinds, "document.xml", "document.main");
    kind(&mut kinds, "styles.xml", "styles");
    kind(&mut kinds, "settings.xml", "settings");
    let mut rels: Rels = vec![("styles", "styles.xml".into()), ("settings", "settings.xml".into())];
    if !d.lists.is_empty() {
        kind(&mut kinds, "numbering.xml", "numbering");
        rels.push(("numbering", "numbering.xml".into()));
        z.set("word/numbering.xml", numbering(&e).as_bytes())?;
    }
    // Notes: each one is a slice of its story.
    for (k, (name, root, et)) in [("footnotes", "w:footnotes", "w:footnote"), ("endnotes", "w:endnotes", "w:endnote")].iter().enumerate() {
        if d.notes[k].is_empty() {
            continue;
        }
        let mut r: Rels = vec![];
        let mut o = format!("{HEADER}<{root} {W}><{et} w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></{et}><{et} w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></{et}>");
        for (i, (_, (a, b))) in d.notes[k].iter().enumerate() {
            let _ = write!(o, "<{et} w:id=\"{}\">", i + 1);
            let n = o.len();
            e.blocks(&mut o, &mut r, *a, *b, None, Some(k == 1));
            if o.len() == n {
                o.push_str("<w:p/>");
            }
            let _ = write!(o, "</{et}>");
        }
        let _ = write!(o, "</{root}>");
        let o = renumber(&o, 0);
        kind(&mut kinds, &format!("{name}.xml"), name);
        rels.push((if k == 0 { "footnotes" } else { "endnotes" }, format!("{name}.xml")));
        z.set(&format!("word/{name}.xml"), o.as_bytes())?;
        put_rels(&mut z, &format!("word/_rels/{name}.xml.rels"), &r)?;
    }
    if !d.around.comments.is_empty() {
        let mut r: Rels = vec![];
        let (o, more) = e.comments(&mut r);
        kind(&mut kinds, "comments.xml", "comments");
        rels.push(("comments", "comments.xml".into()));
        z.set("word/comments.xml", renumber(&o, 0).as_bytes())?;
        put_rels(&mut z, "word/_rels/comments.xml.rels", &r)?;
        if let Some(o) = more {
            kind(&mut kinds, "commentsExtended.xml", "commentsExtended");
            rels.push((EXTENDED, "commentsExtended.xml".into()));
            z.set("word/commentsExtended.xml", o.as_bytes())?;
        }
    }
    // Headers and footers: one part per story; empty ones inherit from the previous section.
    let mut parts: HashMap<usize, String> = HashMap::new();
    let mut inherited = [None; 6];
    let mut areas: Vec<[Option<String>; 6]> = vec![];
    let mut nh = 0;
    for s in 0..d.sections.len() {
        let mut z6: [Option<String>; 6] = Default::default();
        let first_line = d.sections[s].2.first_line;
        for j in 0..6 {
            let k = 6 + 6 * s + j;
            if let Some(&(a, b)) = d.stories.get(k) {
                if b > a {
                    inherited[j] = Some(k);
                }
            }
            // Only the ones in use are written: even ones if there are facing pages, first if it is asked for.
            let used = match j {
                0 | 2 => d.even_pages,
                4 | 5 => first_line,
                _ => true,
            };
            let Some(k) = inherited[j].filter(|_| used) else { continue };
            if let Some(id) = parts.get(&k) {
                z6[j] = Some(id.clone());
                continue;
            }
            let (a, b) = d.stories[k];
            let footer = j == 2 || j == 3 || j == 5;
            nh += 1;
            let name = format!("{}{nh}.xml", if footer { "footer" } else { "header" });
            let root = if footer { "w:ftr" } else { "w:hdr" };
            let mut r: Rels = vec![];
            let mut o = format!("{HEADER}<{root} {W}>");
            let n = o.len();
            // The last paragraph mark of each story is padding.
            let b = if b > a + 1 && d.text.get(b as usize - 1) == Some(&13) && d.text.get(b as usize - 2) == Some(&13) { b - 1 } else { b };
            e.fields.clear();
            e.blocks(&mut o, &mut r, a, b, None, None);
            if o.len() == n {
                o.push_str("<w:p/>");
            }
            let _ = write!(o, "</{root}>");
            let o = renumber(&o, 0);
            kind(&mut kinds, &name, if footer { "footer" } else { "header" });
            rels.push((if footer { "footer" } else { "header" }, name.clone()));
            let id = format!("rId{}", rels.len());
            z.set(&format!("word/{name}"), o.as_bytes())?;
            put_rels(&mut z, &format!("word/_rels/{name}.rels"), &r)?;
            parts.insert(k, id.clone());
            z6[j] = Some(id);
        }
        areas.push(z6);
    }
    // Body: each section carries its properties in its last paragraph, the last one at the end.
    let mut body = format!("{HEADER}<w:document {W}><w:body>");
    let total = d.fib.ccp[0].min(d.text.len() as u32);
    let n = d.sections.len();
    let mut drels: Rels = vec![];
    let mut previous = 0;
    for (k, (a, b, s)) in d.sections.iter().enumerate() {
        let a = (*a).max(previous).min(total);
        let b = if k + 1 == n { total } else { (*b).min(total) };
        if b < a {
            continue;
        }
        previous = b;
        e.fields.clear();
        let sp = sect_pr(s, &areas[k], d.even_pages);
        if k + 1 == n {
            e.blocks(&mut body, &mut drels, a, b, None, None);
            body.push_str(&sp);
        } else {
            e.blocks(&mut body, &mut drels, a, b, Some(&sp), None);
        }
    }
    body.push_str("</w:body></w:document>");
    // The body relationships go after styles, notes and headers.
    let base = rels.len();
    let body = if drels.is_empty() { body } else { renumber(&body, base) };
    rels.extend(drels);
    z.set("word/document.xml", body.as_bytes())?;
    put_rels(&mut z, "word/_rels/document.xml.rels", &rels)?;
    z.set("word/styles.xml", styles(&e).as_bytes())?;
    z.set("word/settings.xml", format!("{HEADER}<w:settings {W}><w:defaultTabStop w:val=\"{}\"/>{}<w:compat>{}{}<w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"{}\"/></w:compat></w:settings>", d.tab, if d.even_pages { "<w:evenAndOddHeaders/>" } else { "" }, if d.grid_in_tables { "<w:adjustLineHeightInTable/>" } else { "" }, if d.add_spacing { "<w:doNotUseHTMLParagraphAutoSpacing/>" } else { "" }, if d.fib.version >= 0x112 { 12 } else { 11 }).as_bytes())?;
    for (n, b) in &e.media {
        z.set(&format!("word/media/{n}"), b)?;
    }
    kinds.push_str("</Types>");
    z.set("[Content_Types].xml", kinds.as_bytes())?;
    z.set("_rels/.rels", format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}officeDocument\" Target=\"word/document.xml\"/></Relationships>").as_bytes())?;
    Ok(Converted { bytes: z.end()?, warnings: e.warnings })
}

/// In the body, relationships are numbered from 1 while writing (marked `rIdD`): at
/// the end they are shifted to come after those of styles and headers.
fn renumber(x: &str, base: usize) -> String {
    let mut o = String::with_capacity(x.len() + 64);
    let mut rest = x;
    while let Some(i) = rest.find("\"rIdD") {
        o.push_str(&rest[..i + 1]);
        let r = &rest[i + 5..];
        let end = r.find('"').unwrap_or(0);
        let n: usize = r[..end].parse().unwrap_or(0);
        let _ = write!(o, "rId{}", base + n);
        rest = &r[end..];
    }
    o.push_str(rest);
    o
}

fn put_rels(z: &mut Zip, n: &str, r: &Rels) -> Result<(), String> {
    if r.is_empty() {
        return Ok(());
    }
    let mut o = format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (k, (t, d)) in r.iter().enumerate() {
        let _ = write!(o, "<Relationship Id=\"rId{}\" Type=\"{}{t}\" Target=\"", k + 1, if *t == EXTENDED { "" } else { REL });
        xml_escape(&mut o, d);
        o.push_str("\"/>");
    }
    o.push_str("</Relationships>");
    z.set(n, o.as_bytes())
}

pub(super) fn warning(v: &mut Vec<String>, a: &str) {
    if !v.iter().any(|x| x == a) {
        v.push(a.into());
    }
}

/// Style identifiers derived from the name, without repeats.
fn style_ids(d: &Doc) -> Vec<String> {
    let mut used = std::collections::HashSet::new();
    d.styles
        .iter()
        .enumerate()
        .map(|(k, e)| {
            let Some(e) = e else { return String::new() };
            let base: String = match e.sti {
                0 => "Normal".into(),
                1..=9 => format!("Heading{}", e.sti),
                65 => "DefaultParagraphFont".into(),
                105 => "TableNormal".into(),
                107 => "NoList".into(),
                _ => e.name.split(',').next().unwrap_or("").chars().filter(|c| c.is_alphanumeric()).collect(),
            };
            let base = if base.is_empty() { format!("{}{k}", ooxml::word("Estilo")) } else { base };
            let mut id = base.clone();
            let mut n = 1;
            while !used.insert(id.clone()) {
                n += 1;
                id = format!("{base}{n}");
            }
            id
        })
        .collect()
}

fn hex(o: &mut String, c: Option<u32>) {
    match c {
        Some(c) => {
            let _ = write!(o, "{c:06X}");
        }
        None => o.push_str("auto"),
    }
}

const BORDER_TYPES: [&str; 28] = [
    "nil", "single", "thick", "double", "single", "single", "dotted", "dashed", "dotDash", "dotDotDash", "triple",
    "thinThickSmallGap", "thickThinSmallGap", "thinThickThinSmallGap", "thinThickMediumGap", "thickThinMediumGap",
    "thinThickThinMediumGap", "thinThickLargeGap", "thickThinLargeGap", "thinThickThinLargeGap", "wave", "doubleWave",
    "dashSmallGap", "dashDotStroked", "threeDEmboss", "threeDEngrave", "outset", "inset",
];

fn border(o: &mut String, et: &str, b: &Border) {
    let t = BORDER_TYPES.get(b.kind as usize).copied().unwrap_or("single");
    if b.kind == 0 || b.kind == 0xFF {
        let _ = write!(o, "<w:{et} w:val=\"nil\"/>");
        return;
    }
    let _ = write!(o, "<w:{et} w:val=\"{t}\" w:sz=\"{}\" w:space=\"{}\" w:color=\"", b.thickness.max(2), b.space);
    hex(o, b.color);
    o.push_str("\"/>");
}

/// Character properties. `base` is the style, for the relative toggle properties.
fn rpr(e: &Writer, c: &CharProps, base: &CharProps) -> String {
    let d = e.d;
    let mut o = String::new();
    if let Some(i) = c.style.filter(|&i| i != 10) {
        if let Some(id) = e.ids.get(i as usize).filter(|s| !s.is_empty()) {
            let _ = write!(o, "<w:rStyle w:val=\"{id}\"/>");
        }
    }
    if let Some(f) = c.font.and_then(|f| d.fonts.get(f as usize)).filter(|f| !f.is_empty()) {
        o.push_str("<w:rFonts w:ascii=\"");
        xml_escape(&mut o, f);
        o.push_str("\" w:hAnsi=\"");
        xml_escape(&mut o, f);
        o.push_str("\" w:cs=\"");
        xml_escape(&mut o, f);
        o.push_str("\"/>");
    }
    let toggles = |o: &mut String, k: usize, et: &str| {
        let v = c.toggles[k];
        if v == Toggle::Nothing {
            return;
        }
        let r = v.overlay(base.toggles[k].overlay(false));
        let _ = write!(o, "<w:{et}{}/>", if r { "" } else { " w:val=\"0\"" });
    };
    toggles(&mut o, BOLD, "b");
    toggles(&mut o, ITALIC, "i");
    toggles(&mut o, CAPS, "caps");
    toggles(&mut o, SMALL_CAPS, "smallCaps");
    toggles(&mut o, STRIKE, "strike");
    toggles(&mut o, DOUBLE, "dstrike");
    toggles(&mut o, OUTLINE, "outline");
    toggles(&mut o, SHADOW, "shadow");
    toggles(&mut o, EMBOSS, "emboss");
    toggles(&mut o, IMPRINT, "imprint");
    toggles(&mut o, HIDDEN, "vanish");
    if let Some(col) = c.color {
        o.push_str("<w:color w:val=\"");
        hex(&mut o, col);
        o.push_str("\"/>");
    }
    if let Some(s) = c.char_spacing.filter(|s| *s != 0) {
        let _ = write!(o, "<w:spacing w:val=\"{s}\"/>");
    }
    if let Some(s) = c.scale.filter(|s| (1..=600).contains(s)) {
        let _ = write!(o, "<w:w w:val=\"{s}\"/>");
    }
    if let Some(k) = c.kern.filter(|k| *k <= 3276) {
        let _ = write!(o, "<w:kern w:val=\"{k}\"/>");
    }
    if let Some(r) = c.raised.filter(|r| (-3276..=3276).contains(r)) {
        let _ = write!(o, "<w:position w:val=\"{r}\"/>");
    }
    if let Some(t) = c.size.filter(|t| (2..=3276).contains(t)) {
        let _ = write!(o, "<w:sz w:val=\"{t}\"/><w:szCs w:val=\"{t}\"/>");
    }
    const HIGHLIGHTS: [&str; 17] = [
        "none", "black", "blue", "cyan", "green", "magenta", "red", "yellow", "white", "darkBlue", "darkCyan",
        "darkGreen", "darkMagenta", "darkRed", "darkYellow", "darkGray", "lightGray",
    ];
    if let Some(r) = c.highlight.and_then(|r| HIGHLIGHTS.get(r as usize)) {
        let _ = write!(o, "<w:highlight w:val=\"{r}\"/>");
    }
    if let Some(u) = c.underline {
        let v = match u {
            0 => "none",
            2 => "words",
            3 => "double",
            4 => "dotted",
            6 => "thick",
            7 => "dash",
            9 => "dotDash",
            10 => "dotDotDash",
            11 => "wave",
            20 => "dottedHeavy",
            23 => "dashedHeavy",
            25 => "dashDotHeavy",
            26 => "dashDotDotHeavy",
            27 => "wavyHeavy",
            39 => "dashLong",
            43 => "wavyDouble",
            55 => "dashLongHeavy",
            _ => "single",
        };
        let _ = write!(o, "<w:u w:val=\"{v}\"/>");
    }
    if let Some(Some(f)) = c.background {
        let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f:06X}\"/>");
    }
    match c.pos {
        Some(1) => o.push_str("<w:vertAlign w:val=\"superscript\"/>"),
        Some(2) => o.push_str("<w:vertAlign w:val=\"subscript\"/>"),
        _ => {}
    }
    o
}

/// Paragraph properties (without style or list, which are set separately).
fn ppr(o: &mut String, p: &ParaProps) {
    if p.keep_next {
        o.push_str("<w:keepNext/>");
    }
    if p.keep_lines {
        o.push_str("<w:keepLines/>");
    }
    if p.page_break_before {
        o.push_str("<w:pageBreakBefore/>");
    }
    if let Some(v) = p.widow_control {
        o.push_str(if v { "<w:widowControl/>" } else { "<w:widowControl w:val=\"0\"/>" });
    }
}
fn ppr2(o: &mut String, p: &ParaProps) {
    if p.no_line_numbers {
        o.push_str("<w:suppressLineNumbers/>");
    }
    if p.borders.iter().any(|b| b.is_some()) {
        o.push_str("<w:pBdr>");
        for (k, et) in [(0, "top"), (3, "left"), (2, "bottom"), (1, "right"), (4, "between")] {
            if let Some(b) = &p.borders[k] {
                border(o, et, b);
            }
        }
        o.push_str("</w:pBdr>");
    }
    if let Some(Some(f)) = p.background {
        let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f:06X}\"/>");
    }
    if !p.tabs.is_empty() || !p.tabs_removed.is_empty() {
        o.push_str("<w:tabs>");
        for t in &p.tabs_removed {
            let _ = write!(o, "<w:tab w:val=\"clear\" w:pos=\"{t}\"/>");
        }
        for t in &p.tabs {
            let v = ["left", "center", "right", "decimal", "bar", "left", "left", "left"][t.kind as usize & 7];
            let r = ["none", "dot", "hyphen", "underscore", "heavy", "middleDot", "none", "none"][t.fill as usize & 7];
            let _ = write!(o, "<w:tab w:val=\"{v}\" w:leader=\"{r}\" w:pos=\"{}\"/>", t.pos);
        }
        o.push_str("</w:tabs>");
    }
    if p.grid == Some(false) {
        o.push_str("<w:snapToGrid w:val=\"0\"/>");
    }
    if p.before.is_some() || p.after.is_some() || p.line.is_some() {
        o.push_str("<w:spacing");
        if let Some(a) = p.before {
            let _ = write!(o, " w:before=\"{a}\"");
        }
        if let Some(a) = p.after {
            let _ = write!(o, " w:after=\"{a}\"");
        }
        if let Some((l, mult)) = p.line {
            let (v, r) = if mult { (l.unsigned_abs(), "auto") } else if l < 0 { (l.unsigned_abs(), "exact") } else { (l as u16, "atLeast") };
            if v > 0 {
                let _ = write!(o, " w:line=\"{v}\" w:lineRule=\"{r}\"");
            }
        }
        o.push_str("/>");
    }
    if p.left.is_some() || p.right_side.is_some() || p.first_line.is_some() {
        o.push_str("<w:ind");
        if let Some(v) = p.left {
            let _ = write!(o, " w:left=\"{v}\"");
        }
        if let Some(v) = p.right_side {
            let _ = write!(o, " w:right=\"{v}\"");
        }
        match p.first_line {
            Some(v) if v < 0 => {
                let _ = write!(o, " w:hanging=\"{}\"", -(v as i32));
            }
            Some(v) => {
                let _ = write!(o, " w:firstLine=\"{v}\"");
            }
            None => {}
        }
        o.push_str("/>");
    }
    if let Some(v) = p.contextual {
        o.push_str(if v { "<w:contextualSpacing/>" } else { "<w:contextualSpacing w:val=\"0\"/>" });
    }
    if let Some(j) = p.alignment {
        let j = match j {
            1 => "center",
            2 => "right",
            3 => "both",
            4 => "distribute",
            9 => "thaiDistribute",
            5 => "mediumKashida",
            7 => "highKashida",
            8 => "lowKashida",
            _ => "left",
        };
        let _ = write!(o, "<w:jc w:val=\"{j}\"/>");
    }
    if let Some(n) = p.outline_level.filter(|n| *n < 9) {
        let _ = write!(o, "<w:outlineLvl w:val=\"{n}\"/>");
    }
}

pub(super) fn sect_pr(s: &Sec, areas: &[Option<String>; 6], even_pages: bool) -> String {
    let mut o = String::from("<w:sectPr>");
    // Even header, odd header, even footer, odd footer, first page (header and footer).
    for (j, et, t) in [(1, "headerReference", "default"), (0, "headerReference", "even"), (4, "headerReference", "first"), (3, "footerReference", "default"), (2, "footerReference", "even"), (5, "footerReference", "first")] {
        if (t == "even" && !even_pages) || (t == "first" && !s.first_line) {
            continue;
        }
        if let Some(id) = &areas[j] {
            let _ = write!(o, "<w:{et} w:type=\"{t}\" r:id=\"{id}\"/>");
        }
    }
    let kind = ["continuous", "nextColumn", "nextPage", "evenPage", "oddPage"].get(s.brk as usize).copied().unwrap_or("nextPage");
    let _ = write!(o, "<w:type w:val=\"{kind}\"/>");
    let _ = write!(o, "<w:pgSz w:w=\"{}\" w:h=\"{}\"{}/>", s.width, s.height, if s.horizontal { " w:orient=\"landscape\"" } else { "" });
    let _ = write!(o, "<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"0\"/>", s.margin[0], s.margin[1], s.margin[2], s.margin[3], s.header, s.footer);
    if s.borders.iter().any(|b| b.kind != 0 && b.kind != 0xFF) {
        let _ = write!(o, "<w:pgBorders w:offsetFrom=\"{}\">", if s.from_page { "page" } else { "text" });
        ["top", "left", "bottom", "right"].iter().zip(&s.borders).for_each(|(t, b)| border(&mut o, t, b));
        o.push_str("</w:pgBorders>");
    }
    let (by, start, distance, restart) = s.line_numbers;
    if by > 0 {
        let restart = ["newPage", "newSection", "continuous"].get(restart as usize).unwrap_or(&"newPage");
        let _ = write!(o, "<w:lnNumType w:countBy=\"{by}\" w:start=\"{start}\" w:distance=\"{distance}\" w:restart=\"{restart}\"/>");
    }
    const FORMATS: [&str; 5] = ["decimal", "upperRoman", "lowerRoman", "upperLetter", "lowerLetter"];
    let fmt = FORMATS.get(s.page_num_format as usize).copied().unwrap_or("decimal");
    if s.page_num_start.is_some() || fmt != "decimal" {
        o.push_str("<w:pgNumType");
        if fmt != "decimal" {
            let _ = write!(o, " w:fmt=\"{fmt}\"");
        }
        if let Some(n) = s.page_num_start {
            let _ = write!(o, " w:start=\"{n}\"");
        }
        o.push_str("/>");
    }
    if s.columns > 1 {
        let _ = write!(o, "<w:cols w:num=\"{}\" w:space=\"{}\"{}", s.columns.min(45), s.between, if s.line { " w:sep=\"1\"" } else { "" });
        // Only if the width of every one is known.
        if let Some(v) = s.uneven.get(..s.columns as usize).filter(|v| !s.same_columns && v.iter().all(|c| c.0 > 0)) {
            o.push_str(" w:equalWidth=\"0\">");
            for (width, after) in v {
                let _ = write!(o, "<w:col w:w=\"{width}\"");
                if *after > 0 {
                    let _ = write!(o, " w:space=\"{after}\"");
                }
                o.push_str("/>");
            }
            o.push_str("</w:cols>");
        } else {
            o.push_str("/>");
        }
    }
    if s.first_line {
        o.push_str("<w:titlePg/>");
    }
    if let Some(v) = ["top", "center", "both", "bottom"].get(s.vertical as usize).filter(|_| s.vertical > 0) {
        let _ = write!(o, "<w:vAlign w:val=\"{v}\"/>");
    }
    if s.on_grid && s.grid > 0 {
        let _ = write!(o, "<w:docGrid w:type=\"lines\" w:linePitch=\"{}\"/>", s.grid);
    }
    o.push_str("</w:sectPr>");
    o
}

/// Tables inside tables that are kept as such.
const MAX_DEPTH: u32 = 8;
/// A table row under construction: cells (XML of their paragraphs) and properties.
#[derive(Default)]
struct Table {
    rows: Vec<(Vec<String>, Row)>,
    cells: Vec<String>,
    cell: String,
}

impl Writer<'_, '_> {
    /// Character properties of a span, with a cache: the same grpprls repeat a lot.
    fn car(&mut self, g: &[u8], prm: &[u8], style: u16) -> &(String, CharProps) {
        let k = (g.as_ptr() as usize, g.len(), prm.as_ptr() as usize, prm.len(), style);
        if !self.rpr.contains_key(&k) {
            let mut c = CharProps::default();
            c.apply(g);
            c.apply(prm);
            let mut base = self.d.char_style(style);
            if let Some(i) = c.style {
                let cs = self.d.char_style(i);
                for (k, v) in cs.toggles.iter().enumerate() {
                    if *v != Toggle::Nothing {
                        base.toggles[k] = *v;
                    }
                }
            }
            let s = rpr(self, &c, &base);
            self.rpr.insert(k, (s, c));
        }
        &self.rpr[&k]
    }

    /// Writes the paragraphs and tables of `[a, b)`. `end` goes in the last paragraph (section
    /// properties). `note` says whether this is the text of a note (and which one) for its mark.
    pub(super) fn blocks(&mut self, o: &mut String, rels: &mut Rels, a: u32, b: u32, end: Option<&str>, note: Option<bool>) {
        let d = self.d;
        let b = b.min(d.text.len() as u32);
        let runs = d.runs(a, b);
        let mut ti = 0;
        // The open tables, each one inside the last cell of the one before.
        let mut tables: Vec<Table> = vec![];
        let mut cp = a;
        let mut first_mark = note.is_some();
        while cp < b {
            let mut m = cp;
            while m < b {
                let c = d.text[m as usize];
                if c == 13 || c == 7 || (c == 12 && m + 1 == b && end.is_some()) {
                    break;
                }
                m += 1;
            }
            let has_mark = m < b;
            let para = if has_mark { d.paragraph(m) } else { ParaProps::default() };
            let last = m + 1 >= b;
            let depth = if para.in_table { para.depth.unwrap_or(1).clamp(1, MAX_DEPTH) as usize } else { 0 };
            self.close_tables(o, &mut tables, depth);
            while tables.len() < depth {
                tables.push(Table::default());
            }
            // End of a row: its properties close it.
            if let Some(t) = tables.last_mut().filter(|_| if depth == 1 { para.row_end } else { para.inner_row }) {
                let cells = std::mem::take(&mut t.cells);
                t.rows.push((cells, para.row.clone().unwrap_or_default()));
                cp = m + 1;
                if last {
                    break;
                }
                continue;
            }
            let mut x = String::new();
            x.push_str("<w:p>");
            let mut pp = String::new();
            if let Some(id) = self.ids.get(para.style as usize).filter(|s| !s.is_empty() && para.style != 0) {
                let _ = write!(pp, "<w:pStyle w:val=\"{id}\"/>");
            }
            ppr(&mut pp, &para);
            if let Some(l) = para.list.filter(|&l| l > 0 && (l as usize) <= d.lfo.len()) {
                let _ = write!(pp, "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{l}\"/></w:numPr>", para.list_level.unwrap_or(0).min(8));
            }
            ppr2(&mut pp, &para);
            // Formatting of the paragraph mark: gives empty paragraphs their height.
            if has_mark {
                while ti < runs.len() && runs[ti].1 <= m {
                    ti += 1;
                }
                if let Some(t) = runs.get(ti).filter(|t| t.0 <= m) {
                    let r = self.car(t.2, t.3, para.style).0.clone();
                    if !r.is_empty() {
                        let _ = write!(pp, "<w:rPr>{r}</w:rPr>");
                    }
                }
                // Goes back to walk the text from the start of the paragraph.
                ti = runs.partition_point(|t| t.1 <= cp);
            }
            if last {
                if let Some(f) = end {
                    pp.push_str(f);
                }
            }
            if !pp.is_empty() {
                let _ = write!(x, "<w:pPr>{pp}</w:pPr>");
            }
            self.text(&mut x, rels, &runs, &mut ti, cp, m, para.style, &mut first_mark);
            x.push_str("</w:p>");
            match tables.last_mut() {
                None => o.push_str(&x),
                Some(t) => {
                    t.cell.push_str(&x);
                    if has_mark && if depth == 1 { d.text[m as usize] == 7 } else { para.inner_cell } {
                        let c = std::mem::take(&mut t.cell);
                        t.cells.push(c);
                    }
                }
            }
            cp = m + 1;
        }
        if !tables.is_empty() {
            self.close_tables(o, &mut tables, 0);
            // A section cannot end in a table: a paragraph is needed for its properties.
            if let Some(f) = end {
                let _ = write!(o, "<w:p><w:pPr>{f}</w:pPr></w:p>");
            }
        }
    }

    /// Runs of the text `[a, m)` of a paragraph.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, x: &mut String, rels: &mut Rels, runs: &[(u32, u32, &[u8], &[u8])], ti: &mut usize, a: u32, m: u32, style: u16, first_mark: &mut bool) {
        let d = self.d;
        let mut cp = a;
        // The marks are of the body, which is written once and in order.
        let marks = if a < d.fib.ccp[0] { &d.around.marks[..] } else { &[] };
        while cp < m {
            while let Some(k) = marks.get(self.mark).filter(|k| k.0 <= cp) {
                drawing::mark(x, *k);
                self.mark += 1;
            }
            while *ti < runs.len() && runs[*ti].1 <= cp {
                *ti += 1;
            }
            let (end, g, prm) = match runs.get(*ti).filter(|t| t.0 <= cp) {
                Some(t) => (t.1.min(m), t.2, t.3),
                None => (m, &[][..], &[][..]),
            };
            let end = marks.get(self.mark).map_or(end, |k| end.min(k.0));
            let (r, c) = self.car(g, prm, style).clone();
            if c.deleted {
                cp = end;
                continue;
            }
            let rpr = if r.is_empty() { String::new() } else { format!("<w:rPr>{r}</w:rPr>") };
            let mut t = String::new();
            // The text of field instructions goes separately, in `instrText`.
            let mut ins = String::new();
            let opener = |x: &mut String, t: &mut String| {
                if !t.is_empty() {
                    let _ = write!(x, "<w:r>{rpr}<w:t xml:space=\"preserve\">{t}</w:t></w:r>");
                    t.clear();
                }
            };
            let open_ins = |x: &mut String, t: &mut String| {
                if !t.is_empty() {
                    let _ = write!(x, "<w:r>{rpr}<w:instrText xml:space=\"preserve\">{t}</w:instrText></w:r>");
                    t.clear();
                }
            };
            let instr = |s: &Writer| s.fields.last() == Some(&false);
            for k in cp..end {
                let ch = d.text[k as usize];
                if k < self.guided {
                    continue;
                }
                match ch {
                    0x13 if !instr(self) && ruby_field(&d.text, k as usize).is_some() => {
                        opener(x, &mut t);
                        if let Some((q, n)) = ruby_field(&d.text, k as usize) {
                            let _ = write!(x, "<w:r>{rpr}{}</w:r>", q.word(&rpr));
                            self.guided = n as u32;
                        }
                    }
                    0x13 => {
                        opener(x, &mut t);
                        open_ins(x, &mut ins);
                        let _ = write!(x, "<w:r>{rpr}<w:fldChar w:fldCharType=\"begin\"/></w:r>");
                        if self.fields.len() < 64 {
                            self.fields.push(false);
                        }
                    }
                    0x14 if !self.fields.is_empty() => {
                        opener(x, &mut t);
                        open_ins(x, &mut ins);
                        if let Some(c) = self.fields.last_mut() {
                            *c = true;
                        }
                        let _ = write!(x, "<w:r>{rpr}<w:fldChar w:fldCharType=\"separate\"/></w:r>");
                    }
                    0x15 if !self.fields.is_empty() => {
                        opener(x, &mut t);
                        open_ins(x, &mut ins);
                        self.fields.pop();
                        let _ = write!(x, "<w:r>{rpr}<w:fldChar w:fldCharType=\"end\"/></w:r>");
                    }
                    _ if instr(self) => {
                        // Text of the field instruction.
                        if let Some(ch) = char::from_u32(ch as u32).filter(|c| *c >= ' ') {
                            xml_escape(&mut ins, ch.encode_utf8(&mut [0; 4]));
                        }
                    }
                    9 => {
                        opener(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:tab/></w:r>");
                    }
                    11 => {
                        opener(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:br/></w:r>");
                    }
                    12 | 14 => {
                        opener(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:br w:type=\"{}\"/></w:r>", if ch == 12 { "page" } else { "column" });
                    }
                    0x1E => {
                        opener(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:noBreakHyphen/></w:r>");
                    }
                    0x1F => {
                        opener(x, &mut t);
                        let _ = write!(x, "<w:r>{rpr}<w:softHyphen/></w:r>");
                    }
                    2 if c.special => {
                        opener(x, &mut t);
                        if let Some(n) = note_at(self, k, first_mark) {
                            let _ = write!(x, "<w:r>{rpr}{n}</w:r>");
                        }
                    }
                    1 if c.special || c.image.is_some() => {
                        opener(x, &mut t);
                        // After a shape in line it only keeps its place.
                        let spare = k > 0 && d.text.get(k as usize - 1) == Some(&8) && drawing::in_line(&d.text, k as usize - 1);
                        if let Some(p) = c.image.filter(|_| !spare) {
                            self.image(x, rels, &rpr, p);
                        }
                    }
                    8 if c.special => {
                        opener(x, &mut t);
                        self.floating(x, rels, &rpr, k);
                    }
                    0x28 if c.symbol.is_some() => {
                        opener(x, &mut t);
                        let (f, s) = c.symbol.unwrap_or_default();
                        let font = d.fonts.get(f as usize).cloned().unwrap_or_default();
                        let _ = write!(x, "<w:r>{rpr}<w:sym w:font=\"");
                        xml_escape(x, &font);
                        let _ = write!(x, "\" w:char=\"{s:04X}\"/></w:r>");
                    }
                    c if c < 0x20 => {}
                    c => {
                        // Surrogate pairs: joined with the next one.
                        if (0xD800..0xDC00).contains(&c) {
                            if let Some(&b) = d.text.get(k as usize + 1) {
                                if let Some(ch) = char::decode_utf16([c, b]).next().and_then(|r| r.ok()) {
                                    xml_escape(&mut t, &ch.to_string());
                                }
                            }
                        } else if let Some(ch) = char::from_u32(c as u32).filter(|_| !(0xDC00..0xE000).contains(&c)) {
                            match ch {
                                '&' => t.push_str("&amp;"),
                                '<' => t.push_str("&lt;"),
                                '>' => t.push_str("&gt;"),
                                '\u{FFFE}' | '\u{FFFF}' => {}
                                ch => t.push(ch),
                            }
                        }
                    }
                }
            }
            opener(x, &mut t);
            open_ins(x, &mut ins);
            cp = end;
        }
        while let Some(k) = marks.get(self.mark).filter(|k| k.0 <= m) {
            drawing::mark(x, *k);
            self.mark += 1;
        }
    }

    fn image(&mut self, x: &mut String, rels: &mut Rels, rpr: &str, p: u32) {
        match image::read(self.d.data, p) {
            Ok(i) => {
                self.drawings += 1;
                let n = self.drawings;
                let name = format!("imagen{n}.{}", i.ext);
                rels.push(("image", format!("media/{name}")));
                // In the body it is marked for renumbering; in the other parts it is already valid.
                let id = format!("rIdD{}", rels.len());
                let called = ooxml::word("Imagen");
                let _ = write!(x, "<w:r>{rpr}<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{0}\" cy=\"{1}\"/><wp:docPr id=\"{n}\" name=\"{called} {n}\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"{name}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{id}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{0}\" cy=\"{1}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>", i.width, i.height);
                self.media.push((name, i.bytes));
            }
            Err(a) => warning(&mut self.warnings, a),
        }
    }

    /// Ends the tables deeper than `depth`, with the row left half done if there is one.
    fn close_tables(&mut self, o: &mut String, tables: &mut Vec<Table>, depth: usize) {
        while tables.len() > depth {
            let Some(mut t) = tables.pop() else { return };
            if !t.cell.is_empty() {
                t.cells.push(std::mem::take(&mut t.cell));
            }
            if !t.cells.is_empty() {
                let row = t.rows.last().map(|r| r.1.clone()).unwrap_or_default();
                t.rows.push((std::mem::take(&mut t.cells), row));
            }
            match tables.last_mut() {
                Some(outside) => self.table(&mut outside.cell, t, true),
                None => self.table(o, t, false),
            }
        }
    }

    fn table(&mut self, o: &mut String, t: Table, nested: bool) {
        // Rows with another place are of another table.
        let mut now = Table::default();
        for r in t.rows {
            if let Some(last) = now.rows.last().filter(|l| !l.1.placed.same_table(&r.1.placed)) {
                // Two with a place of their own are never one.
                let apart = !(last.1.placed.is_placed() && r.1.placed.is_placed());
                self.one_table(o, std::mem::take(&mut now), nested);
                if apart {
                    o.push_str("<w:p/>");
                }
            }
            now.rows.push(r);
        }
        self.one_table(o, now, nested);
    }
    fn one_table(&mut self, o: &mut String, t: Table, nested: bool) {
        if t.rows.is_empty() {
            return;
        }
        // Grid: all the cell borders of all the rows.
        let mut grid: Vec<i32> = t.rows.iter().flat_map(|f| f.1.cell_borders.iter().map(|&x| x as i32)).collect();
        grid.light_sort();
        grid.dedup();
        let first_line = &t.rows[0].1;
        let pad = |k: usize| first_line.pads[k].map(|v| v.min(2000) as i32);
        let margin = pad(1).unwrap_or(first_line.margin.unwrap_or(108).clamp(0, 2000) as i32);
        o.push_str("<w:tbl><w:tblPr>");
        // It is that of the edge, and in the document that is made, that of the letters.
        first_line.placed.write(o, margin);
        o.push_str("<w:tblW w:w=\"0\" w:type=\"auto\"/>");
        if let Some(j) = first_line.alignment.filter(|j| *j == 1 || *j == 2) {
            let _ = write!(o, "<w:jc w:val=\"{}\"/>", if j == 1 { "center" } else { "right" });
        }
        let right = pad(3).unwrap_or(margin);
        let (above, below) = (pad(0).unwrap_or(0), pad(2).unwrap_or(0));
        if let Some(&x) = first_line.cell_borders.first() {
            // That of the text, except inside another table.
            let _ = write!(o, "<w:tblInd w:w=\"{}\" w:type=\"dxa\"/>", x as i32 + if nested { 0 } else { margin });
        }
        if first_line.borders.iter().any(|b| b.is_some()) {
            o.push_str("<w:tblBorders>");
            for (k, et) in [(0, "top"), (1, "left"), (2, "bottom"), (3, "right"), (4, "insideH"), (5, "insideV")] {
                if let Some(b) = &first_line.borders[k] {
                    border(o, et, b);
                }
            }
            o.push_str("</w:tblBorders>");
        }
        let _ = write!(o, "<w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:top w:w=\"{above}\" w:type=\"dxa\"/><w:left w:w=\"{margin}\" w:type=\"dxa\"/><w:bottom w:w=\"{below}\" w:type=\"dxa\"/><w:right w:w=\"{right}\" w:type=\"dxa\"/></w:tblCellMar><w:tblLook w:val=\"0000\"/></w:tblPr><w:tblGrid>");
        for w in grid.windows(2) {
            let _ = write!(o, "<w:gridCol w:w=\"{}\"/>", w[1] - w[0]);
        }
        if grid.len() < 2 {
            let n = t.rows.iter().map(|f| f.0.len()).max().unwrap_or(1);
            for _ in 0..n {
                let _ = write!(o, "<w:gridCol w:w=\"{}\"/>", 9000 / n.max(1));
            }
        }
        o.push_str("</w:tblGrid>");
        for (cells, f) in &t.rows {
            o.push_str("<w:tr>");
            let mut tr = String::new();
            if f.cant_split {
                tr.push_str("<w:cantSplit/>");
            }
            if let Some(h) = f.height.filter(|h| *h != 0) {
                let _ = write!(tr, "<w:trHeight w:val=\"{}\" w:hRule=\"{}\"/>", h.unsigned_abs(), if h < 0 { "exact" } else { "atLeast" });
            }
            if f.header {
                tr.push_str("<w:tblHeader/>");
            }
            if !tr.is_empty() {
                let _ = write!(o, "<w:trPr>{tr}</w:trPr>");
            }
            let mut k = 0;
            while k < cells.len() {
                let p = f.cells.get(k).cloned().unwrap_or_default();
                // Old-style horizontal merge: the first cell takes over the ones that follow it.
                let mut end = k + 1;
                if p.fusion_h & 1 != 0 {
                    while end < cells.len() && f.cells.get(end).is_some_and(|c| c.fusion_h & 2 != 0 && c.fusion_h & 1 == 0) {
                        end += 1;
                    }
                }
                let (x0, x1) = (f.cell_borders.get(k).copied(), f.cell_borders.get(end).copied());
                let (span, width) = match (x0, x1) {
                    (Some(a), Some(b)) => {
                        let (a, b) = (a as i32, b as i32);
                        (grid.iter().filter(|&&g| g > a && g <= b).count().max(1), (b - a).max(0))
                    }
                    _ => (1, 0),
                };
                o.push_str("<w:tc><w:tcPr>");
                if width > 0 {
                    let _ = write!(o, "<w:tcW w:w=\"{width}\" w:type=\"dxa\"/>");
                }
                if span > 1 {
                    let _ = write!(o, "<w:gridSpan w:val=\"{span}\"/>");
                }
                if p.fusion_v & 1 != 0 {
                    o.push_str(if p.fusion_v & 2 != 0 { "<w:vMerge w:val=\"restart\"/>" } else { "<w:vMerge/>" });
                }
                if p.borders.iter().any(|b| b.is_some_and(|b| b.kind != 0)) {
                    o.push_str("<w:tcBorders>");
                    for (i, et) in [(0, "top"), (1, "left"), (2, "bottom"), (3, "right")] {
                        if let Some(b) = p.borders[i].filter(|b| b.kind != 0) {
                            border(o, et, &b);
                        }
                    }
                    o.push_str("</w:tcBorders>");
                }
                if let Some(c) = p.background {
                    let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{c:06X}\"/>");
                }
                if p.pads.iter().any(Option::is_some) {
                    o.push_str("<w:tcMar>");
                    for (v, et) in p.pads.iter().zip(["top", "left", "bottom", "right"]) {
                        if let Some(v) = v {
                            let _ = write!(o, "<w:{et} w:w=\"{}\" w:type=\"dxa\"/>", (*v).min(2000));
                        }
                    }
                    o.push_str("</w:tcMar>");
                }
                if let 1 | 3 | 5 = p.turned {
                    let _ = write!(o, "<w:textDirection w:val=\"{}\"/>", if p.turned == 3 { "btLr" } else { "tbRl" });
                }
                if p.vertical > 0 {
                    let _ = write!(o, "<w:vAlign w:val=\"{}\"/>", if p.vertical == 1 { "center" } else { "bottom" });
                }
                o.push_str("</w:tcPr>");
                let x = &cells[k];
                if x.is_empty() {
                    o.push_str("<w:p/>");
                } else {
                    o.push_str(x);
                }
                o.push_str("</w:tc>");
                k = end;
            }
            if cells.is_empty() {
                o.push_str("<w:tc><w:p/></w:tc>");
            }
            o.push_str("</w:tr>");
        }
        o.push_str("</w:tbl>");
    }
}

/// Note reference in the text, or the mark at the start of the note text.
fn note_at(e: &Writer, cp: u32, first_mark: &mut bool) -> Option<String> {
    if let Some(&(end, id)) = e.calls.get(&cp) {
        return Some(format!("<w:{}Reference w:id=\"{id}\"/>", if end { "endnote" } else { "footnote" }));
    }
    if *first_mark {
        *first_mark = false;
        // Inside the endnote text there are no footnote references: this is known from the range.
        let final_ = e.d.notes[1].iter().any(|(_, (a, b))| (*a..*b).contains(&cp));
        return Some(if final_ { "<w:endnoteRef/>".into() } else { "<w:footnoteRef/>".into() });
    }
    None
}

fn styles(e: &Writer) -> String {
    let d = e.d;
    let mut o = format!("{HEADER}<w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr>");
    if let Some(f) = d.fonts.get(d.default_font as usize).filter(|f| !f.is_empty()) {
        o.push_str("<w:rFonts w:ascii=\"");
        xml_escape(&mut o, f);
        o.push_str("\" w:hAnsi=\"");
        xml_escape(&mut o, f);
        o.push_str("\" w:cs=\"");
        xml_escape(&mut o, f);
        o.push_str("\"/>");
    }
    o.push_str("<w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults>");
    for (k, s) in d.styles.iter().enumerate() {
        let Some(s) = s else { continue };
        let kind = match s.kind {
            1 => "paragraph",
            2 => "character",
            3 => "table",
            4 => "numbering",
            _ => continue,
        };
        let default = matches!((s.kind, s.sti), (1, 0) | (2, 65) | (3, 105) | (4, 107));
        let _ = write!(o, "<w:style w:type=\"{kind}\" w:styleId=\"{}\"{}><w:name w:val=\"", e.ids[k], if default { " w:default=\"1\"" } else { "" });
        let name = match s.sti {
            0 => "Normal".to_string(),
            1..=9 => format!("heading {}", s.sti),
            _ => s.name.split(',').next().unwrap_or("").to_string(),
        };
        xml_escape(&mut o, &name);
        o.push_str("\"/>");
        for (x, et) in [(s.base, "basedOn"), (s.next.filter(|_| s.kind == 1), "next")] {
            if let Some(id) = x.and_then(|b| e.ids.get(b as usize)).filter(|id| !id.is_empty()) {
                let _ = write!(o, "<w:{et} w:val=\"{id}\"/>");
            }
        }
        if s.kind == 1 || s.kind == 4 || s.kind == 3 {
            let mut p = ParaProps::default();
            p.apply(&s.papx);
            let mut pp = String::new();
            ppr(&mut pp, &p);
            if let Some(l) = p.list.filter(|&l| l > 0 && (l as usize) <= d.lfo.len()) {
                let _ = write!(pp, "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{l}\"/></w:numPr>", p.list_level.unwrap_or(0).min(8));
            }
            ppr2(&mut pp, &p);
            if s.sti >= 1 && s.sti <= 9 && p.outline_level.is_none() {
                let _ = write!(pp, "<w:outlineLvl w:val=\"{}\"/>", s.sti - 1);
            }
            if !pp.is_empty() {
                let _ = write!(o, "<w:pPr>{pp}</w:pPr>");
            }
        }
        let mut c = CharProps::default();
        c.apply(&s.chpx);
        c.style = None;
        let base = s.base.map(|b| d.char_style(b)).unwrap_or_default();
        let r = rpr(e, &c, &base);
        if !r.is_empty() {
            let _ = write!(o, "<w:rPr>{r}</w:rPr>");
        }
        o.push_str("</w:style>");
    }
    o.push_str("</w:styles>");
    o
}

fn numbering(e: &Writer) -> String {
    let d = e.d;
    let mut o = format!("{HEADER}<w:numbering {W}>");
    for (k, l) in d.lists.iter().enumerate() {
        let _ = write!(o, "<w:abstractNum w:abstractNumId=\"{k}\"><w:multiLevelType w:val=\"{}\"/>", if l.levels.len() == 1 { "singleLevel" } else { "hybridMultilevel" });
        for (i, n) in l.levels.iter().enumerate() {
            let fmt = match n.format {
                1 => "upperRoman",
                2 => "lowerRoman",
                3 => "upperLetter",
                4 => "lowerLetter",
                5 => "ordinal",
                6 => "cardinalText",
                7 => "ordinalText",
                22 => "decimalZero",
                23 => "bullet",
                255 => "none",
                _ => "decimal",
            };
            let mut text = String::new();
            for c in n.text.encode_utf16() {
                if c < 9 {
                    let _ = write!(text, "%{}", c + 1);
                } else if let Some(ch) = char::from_u32(c as u32) {
                    text.push(ch);
                }
            }
            let _ = write!(o, "<w:lvl w:ilvl=\"{i}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{fmt}\"/>", n.start.clamp(0, 32767));
            if n.continues == 1 {
                o.push_str("<w:suff w:val=\"space\"/>");
            } else if n.continues == 2 {
                o.push_str("<w:suff w:val=\"nothing\"/>");
            }
            o.push_str("<w:lvlText w:val=\"");
            xml_escape(&mut o, &text);
            let _ = write!(o, "\"/><w:lvlJc w:val=\"{}\"/>", ["left", "center", "right", "left"][n.alignment as usize & 3]);
            let mut p = ParaProps::default();
            p.apply(&n.papx);
            let mut pp = String::new();
            ppr2(&mut pp, &p);
            if !pp.is_empty() {
                let _ = write!(o, "<w:pPr>{pp}</w:pPr>");
            }
            let mut c = CharProps::default();
            c.apply(&n.chpx);
            let r = rpr(e, &c, &CharProps::default());
            if !r.is_empty() {
                let _ = write!(o, "<w:rPr>{r}</w:rPr>");
            }
            o.push_str("</w:lvl>");
        }
        o.push_str("</w:abstractNum>");
    }
    for (k, id) in d.lfo.iter().enumerate() {
        if let Some(a) = d.lists.iter().position(|l| l.id == *id) {
            let _ = write!(o, "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{a}\"/></w:num>", k + 1);
        }
    }
    o.push_str("</w:numbering>");
    o
}
