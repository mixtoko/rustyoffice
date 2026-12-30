//! Drop caps, hyphenation, line numbering and columns of their own width, between DOCX and ODT.
//!
//! In the neutral model a drop cap belongs to its paragraph (as in ODF); Word keeps the letters
//! in a frame paragraph of their own before it, so the DOCX side splits and joins them.
use super::dom::E;
use super::kept::{BREAKS, CAP};
use super::model::*;
use std::fmt::Write;

/// The first letters of a paragraph, big, spanning some lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropCap {
    pub lines: u8,
    /// Letters; 0 while the Word frame has not been joined to its paragraph yet.
    pub letters: u8,
    /// Gap to the text, in points.
    pub distance: f32,
    /// Size of its letters and height of its line, in points, if they are not those that come from its lines.
    pub own: Option<(f32, f32)>,
}
/// Size of the letters of a drop cap that spans some lines, and height of them all, for a text of a size.
fn natural(lines: u8, body: f32) -> (f32, f32) {
    let line = body * 1.17;
    // Like Word: a size that spans the lines.
    (((lines.max(2) - 1) as f32 * line / 0.7 + body).clamp(4., 800.), lines as f32 * line)
}

/// Line numbers in the margin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineNumbering {
    pub count_by: u32,
    /// The first number.
    pub start: u32,
    /// From the text, in points; 0 is automatic.
    pub distance: f32,
    pub restart_on_page: bool,
}

fn tw(v: f32) -> i64 {
    (v * 20.).round() as i64
}
pub(super) fn twips(s: &str) -> Option<f32> {
    ooxml::lengths::points(s, 20.)
}
fn on(x: &E) -> bool {
    !matches!(x.attr("w:val"), Some("0" | "false" | "off"))
}

// ---------- DOCX ----------

/// `w:pPr` children this module knows: framePr, suppressAutoHyphens, suppressLineNumbers.
pub fn docx_paragraph(x: &E, r: &mut PropP) {
    match x.n.as_str() {
        "w:framePr" if matches!(x.attr("w:dropCap"), Some("drop" | "margin")) => {
            let lines = x.attr("w:lines").and_then(|v| v.parse::<u8>().ok()).unwrap_or(3).clamp(1, 10);
            let distance = x.attr("w:hSpace").and_then(twips).unwrap_or(0.).clamp(0., 200.);
            r.drop_cap = Some(DropCap { lines, letters: 0, distance, own: None });
        }
        "w:framePr" => r.frame = super::frames::read(x).map(Box::new),
        "w:suppressAutoHyphens" => r.hyphenate = Some(!on(x)),
        "w:suppressLineNumbers" => r.line_numbers = Some(!on(x)),
        _ => {}
    }
}

/// What the letters of a style are, with those it comes from over `usual`.
fn letters_of(styles: &[Style], id: Option<&str>, usual: &PropC) -> PropC {
    let mut chain: Vec<&Style> = vec![];
    let mut at = id;
    while let Some(s) = at.and_then(|i| styles.iter().find(|s| s.id == i)).filter(|s| chain.len() < 40 && !chain.iter().any(|x| x.id == s.id)) {
        chain.push(s);
        at = s.parent.as_deref();
    }
    let mut o = usual.clone();
    chain.iter().rev().for_each(|s| o.over(&s.pc));
    o
}
/// The letters of a frame of another style than the paragraph they go into say what its style
/// gives them and that of the paragraph does not.
fn keep_looks(f: &mut Paragraph, p: &Paragraph, styles: &[Style], usual: &PropC) {
    if f.style == p.style {
        return;
    }
    let (was, will) = (letters_of(styles, f.style.as_deref(), usual), letters_of(styles, p.style.as_deref(), usual));
    let plain = PropC {
        color: Some("auto".into()),
        bold: Some(false),
        italic: Some(false),
        underline: Some(Sub::No),
        strike: Some(0),
        small_caps: Some(false),
        caps: Some(false),
        char_spacing: Some(0.),
        shadow: Some(false),
        shape_outline: Some(false),
        ..Default::default()
    };
    for i in &mut f.ins {
        let Ins::Text { style, pc, .. } = i else { continue };
        let of_letters = letters_of(styles, style.as_deref(), &PropC::default());
        if pc.color.is_none() && of_letters.color.is_none() && was.color != will.color {
            pc.color_theme = was.color_theme;
        }
        macro_rules! m { ($($c:ident),*) => { $( if pc.$c.is_none() && of_letters.$c.is_none() && was.$c != will.$c { pc.$c = was.$c.clone().or(plain.$c.clone()); } )* } }
        m!(font, bold, italic, underline, underline_color, strike, color, small_caps, caps, char_spacing, shape_outline, shadow);
    }
}
/// Word's frame paragraphs go into the paragraph after them, as its drop cap.
pub fn join_drop_caps(v: &mut Vec<Block>, styles: &[Style], usual: &PropC) {
    let mut i = 0;
    while i + 1 < v.len() {
        let frame = matches!(&v[i], Block::P(p) if p.pp.drop_cap.is_some_and(|d| d.letters == 0));
        // Followed by the letters of another, this one has no text to go with: together, one
        // paragraph would be read where there were two.
        let another = matches!((&v[i], &v[i + 1]), (Block::P(f), Block::P(p)) if p.pp.drop_cap.is_some_and(|d| d.letters == 0) && !f.text().is_empty());
        if !frame || another || !matches!(&v[i + 1], Block::P(_)) {
            if let Block::P(p) = &mut v[i] {
                p.pp.drop_cap = p.pp.drop_cap.filter(|d| d.letters > 0);
            }
            i += 1;
            continue;
        }
        let Block::P(mut f) = v.remove(i) else { continue };
        let Block::P(p) = &mut v[i] else { continue };
        keep_looks(&mut f, p, styles, usual);
        let size = f.ins.iter().find_map(|x| if let Ins::Text { pc, .. } = x { pc.size } else { None });
        let height = if let Some(LineRule::Exact(h)) = f.pp.line_spacing { Some(h) } else { None };
        // What was deleted takes no room in it.
        let (mut letters, mut deleted) = (0usize, false);
        let mut ins: Vec<Ins> = f
            .ins
            .into_iter()
            .map(|x| match x {
                Ins::Text { t, style, mut pc } => {
                    if !deleted {
                        letters += t.chars().count();
                    }
                    // The size is the drop cap's, not the text's.
                    (pc.size, pc.size_complex) = (None, None);
                    Ins::Text { t, style, pc }
                }
                x => {
                    match &x {
                        Ins::ChangeStart { kind, .. } => deleted = *kind == ChangeKind::Deleted,
                        Ins::ChangeEnd(_) => deleted = false,
                        _ => {}
                    }
                    x
                }
            })
            .collect();
        let d = f.pp.drop_cap.unwrap();
        ins.append(&mut p.ins);
        p.ins = ins;
        if letters > 0 {
            let of_lines = natural(d.lines, p.pc.size.unwrap_or(11.));
            // Sizes go in half points.
            let own = size.zip(height).filter(|o| (o.0 - of_lines.0).abs() > 0.5 || (o.1 - of_lines.1).abs() > 0.5);
            p.pp.drop_cap = Some(DropCap { letters: letters.min(255) as u8, own, ..d });
        }
    }
    if let Some(Block::P(p)) = v.last_mut() {
        p.pp.drop_cap = p.pp.drop_cap.filter(|d| d.letters > 0);
    }
    for b in v {
        if let Block::Index(x) = b {
            // The field of the index begins in its first entry, after the letter of it.
            if x.title.last().is_some_and(|b| matches!(b, Block::P(p) if p.pp.drop_cap.is_some_and(|d| d.letters == 0))) {
                x.blocks.splice(0..0, x.title.pop());
            }
            join_drop_caps(&mut x.title, styles, usual);
            join_drop_caps(&mut x.blocks, styles, usual);
        }
    }
}

/// `w:settings` and `w:sectPr` into the document.
pub fn docx_settings(s: &E, d: &mut Doc) {
    d.hyphenation = s.child("w:autoHyphenation").is_some_and(on);
    d.hyphen = HyphenSettings {
        zone: s.child("w:hyphenationZone").and_then(|z| z.attr("w:val")).and_then(twips).map(|z| z.clamp(0., 200.)),
        limit: s.child("w:consecutiveHyphenLimit").and_then(|z| z.attr("w:val")).and_then(|v| v.trim().parse::<u32>().ok()).map_or(0, |n| n.min(99) as u8),
        no_caps: s.child("w:doNotHyphenateCaps").is_some_and(on),
    };
}
/// The hyphenation options in `w:settings`, after `w:autoHyphenation`. A document from ODF
/// writes its zone, which is 0 there by default.
pub fn docx_hyphen_settings(d: &Doc) -> String {
    let h = d.hyphen;
    let mut o = String::new();
    if h.limit > 0 {
        let _ = write!(o, "<w:consecutiveHyphenLimit w:val=\"{}\"/>", h.limit);
    }
    let _ = write!(o, "<w:hyphenationZone w:val=\"{}\"/>", (h.zone.unwrap_or(0.) * 20.).round() as i32);
    if h.no_caps {
        o.push_str("<w:doNotHyphenateCaps/>");
    }
    o
}
/// ODF's options of the default paragraph style: ladder count and zone are paragraph
/// properties, "no caps" is a text property.
pub fn odt_hyphen_settings(p: Option<&E>, t: Option<&E>) -> HyphenSettings {
    HyphenSettings {
        zone: p.and_then(|p| p.attr("loext:hyphenation-zone")).and_then(length).map(|z| z.clamp(0., 200.)),
        limit: p.and_then(|p| p.attr("fo:hyphenation-ladder-count")).and_then(|v| v.trim().parse::<u32>().ok()).map_or(0, |n| n.min(99) as u8),
        no_caps: t.and_then(|t| t.attr("loext:hyphenation-no-caps")) == Some("true"),
    }
}
/// Paragraph and text attributes of the default style for the options.
pub fn odt_hyphen_attrs(d: &Doc) -> (String, String) {
    let h = d.hyphen;
    let mut p = format!(" fo:hyphenation-ladder-count=\"{}\"", if h.limit > 0 { h.limit.to_string() } else { "no-limit".into() });
    if let Some(z) = h.zone {
        let _ = write!(p, " loext:hyphenation-zone=\"{}\"", pt(z));
    }
    let t = if h.no_caps { " loext:hyphenation-no-caps=\"true\"".to_string() } else { String::new() };
    (p, t)
}
pub fn docx_section(s: &E, p: &mut Page, d: &mut Doc) {
    if let Some(c) = s.child("w:cols").filter(|c| matches!(c.attr("w:equalWidth"), Some("0" | "false" | "off"))) {
        let v: Vec<(f32, f32)> = c.children("w:col").take(16).map(|x| (x.attr("w:w").and_then(twips).unwrap_or(0.).max(0.), x.attr("w:space").and_then(twips).unwrap_or(0.).max(0.))).collect();
        if v.len() >= 2 && v.iter().any(|x| x.0 > 0.) {
            p.columns = v.len() as u32;
            p.col_widths = v;
        }
    }
    d.line_numbering = d.line_numbering.or(docx_numbering(s).map(|n| n.0));
}
/// How a section numbers its lines, and whether it begins again in it.
pub fn docx_numbering(s: &E) -> Option<(LineNumbering, bool)> {
    let l = s.child("w:lnNumType").filter(|l| l.attr("w:countBy").is_some())?;
    let how = LineNumbering {
        count_by: l.attr("w:countBy").and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 100),
        start: l.attr("w:start").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).min(100_000) + 1,
        distance: l.attr("w:distance").and_then(twips).unwrap_or(0.).clamp(0., 200.),
        restart_on_page: matches!(l.attr("w:restart"), None | Some("newPage")),
    };
    Some((how, l.attr("w:restart") == Some("newSection")))
}
/// ODF has one way for the whole document: where a section has no numbers, its paragraphs say so.
pub fn one_numbering(d: &mut Doc, sections: &[Option<(LineNumbering, bool)>]) {
    let mut with = sections.iter().flatten();
    let Some(first) = with.next() else { return };
    // Beginning again in the only one there is, is going on.
    if with.any(|n| n.1 || n.0 != first.0) {
        d.warn("En ODT la numeración de líneas es la misma en todo el documento: la de cada sección se guarda como la de la primera.");
    }
    for (s, _) in d.sections.iter_mut().zip(sections).filter(|x| x.1.is_none()) {
        super::model::each_block(&mut s.blocks, true, &mut |b, _| {
            if let Block::P(p) = b {
                p.pp.line_numbers = Some(false);
            }
        }, &|_| false);
    }
}

/// The frame paragraph that carries a drop cap in Word, and what is left for the paragraph.
pub fn split_drop_cap(p: &Paragraph) -> Option<(Paragraph, Paragraph)> {
    let d = p.pp.drop_cap.filter(|d| d.letters > 0)?;
    let mut rest = p.clone();
    rest.pp.drop_cap = None;
    let mut left = d.letters as usize;
    let mut cap = vec![];
    let mut size = None;
    while left > 0 {
        let Some(Ins::Text { t, style, pc }) = rest.ins.first_mut() else { break };
        let n = t.chars().count();
        let k = t.char_indices().nth(left).map_or(t.len(), |x| x.0);
        let head: String = t[..k].to_string();
        size = size.or(pc.size);
        cap.push(Ins::Text { t: head, style: style.clone(), pc: pc.clone() });
        if n <= left {
            rest.ins.remove(0);
            left -= n;
        } else {
            t.drain(..k);
            left = 0;
        }
    }
    if cap.is_empty() {
        return None;
    }
    let (big, tall) = d.own.unwrap_or_else(|| natural(d.lines, size.or(p.pc.size).unwrap_or(11.)));
    for i in &mut cap {
        if let Ins::Text { pc, .. } = i {
            pc.size = Some(big);
        }
    }
    let frame = Paragraph {
        only_page: false,
        style: p.style.clone(),
        pp: PropP { drop_cap: Some(DropCap { letters: 0, own: None, ..d }), before: Some(0.), after: Some(0.), line_spacing: Some(LineRule::Exact(tall)), ..Default::default() },
        pc: PropC::default(),
        // The number that its style gives is of the text: with one here too it would count twice.
        list: p.style.as_ref().map(|_| ListRef { list: NO_LIST, instance: 0, level: 0, restart: None, unnumbered: true }),
        counted: None,
        ins: cap,
        before: None,
        mark: None,
    };
    Some((frame, rest))
}
/// `w:framePr` of a frame paragraph (goes after `pageBreakBefore`).
pub fn docx_frame(p: &PropP) -> String {
    match p.drop_cap {
        Some(d) => format!("<w:framePr w:dropCap=\"drop\" w:lines=\"{}\" w:hSpace=\"{}\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/>", d.lines.clamp(1, 10), tw(d.distance)),
        None => String::new(),
    }
}
/// `w:suppressLineNumbers` (after `w:numPr`).
pub fn docx_line_numbers(p: &PropP) -> &'static str {
    match p.line_numbers {
        Some(false) => "<w:suppressLineNumbers/>",
        Some(true) => "<w:suppressLineNumbers w:val=\"0\"/>",
        None => "",
    }
}
/// `w:suppressAutoHyphens` (after `w:tabs`).
pub fn docx_hyphens(p: &PropP) -> &'static str {
    match p.hyphenate {
        Some(false) => "<w:suppressAutoHyphens/>",
        Some(true) => "<w:suppressAutoHyphens w:val=\"0\"/>",
        None => "",
    }
}
/// `w:lnNumType` of every section (after `w:pgBorders`).
pub fn docx_ln_num_type(d: &Doc) -> String {
    let Some(l) = d.line_numbering else { return String::new() };
    let mut o = format!("<w:lnNumType w:countBy=\"{}\"", l.count_by.max(1));
    if l.start > 1 {
        let _ = write!(o, " w:start=\"{}\"", l.start - 1);
    }
    if l.distance > 0. {
        let _ = write!(o, " w:distance=\"{}\"", tw(l.distance));
    }
    let _ = write!(o, " w:restart=\"{}\"/>", if l.restart_on_page { "newPage" } else { "continuous" });
    o
}
/// `w:cols` with the width of each column.
pub fn docx_cols(p: &Page) -> Option<String> {
    if p.col_widths.len() < 2 {
        return None;
    }
    let mut o = format!("<w:cols w:num=\"{}\" w:equalWidth=\"0\"{}>", p.col_widths.len(), if p.col_separator { " w:sep=\"1\"" } else { "" });
    for (i, (w, s)) in p.col_widths.iter().enumerate() {
        let _ = write!(o, "<w:col w:w=\"{}\"", tw(*w));
        if i + 1 < p.col_widths.len() {
            let _ = write!(o, " w:space=\"{}\"", tw(*s));
        }
        o.push_str("/>");
    }
    Some(o + "</w:cols>")
}

// ---------- ODT ----------

/// `style:paragraph-properties`: `text:number-lines` and `style:drop-cap`.
pub fn odt_paragraph(p: &E, r: &mut PropP) {
    r.line_numbers = p.attr("text:number-lines").map(|v| v == "true");
    if let Some(c) = p.child("style:drop-cap") {
        let lines = c.attr("style:lines").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1);
        // "word" is the first word; it is counted when the paragraph is read.
        let letters = match c.attr("style:length") {
            Some("word") => u8::MAX,
            v => v.and_then(|v| v.parse::<u8>().ok()).unwrap_or(1),
        };
        if lines >= 2 && letters > 0 {
            // What only this program writes: ODF takes the size from the lines.
            let own = c.attr("ro:size").and_then(|v| v.split_once(' ')).and_then(|(a, b)| Some((length(a)?.clamp(1., 1638.), length(b)?.clamp(1., 1584.))));
            let distance = c.attr("style:distance").and_then(length).unwrap_or(0.).clamp(0., 200.);
            r.drop_cap = Some(DropCap { lines: lines.min(10), letters, distance, own });
            r.cap = Kept::new(CAP, c, &[], || format!(" style:length=\"{letters}\""));
        }
    }
}
/// A background with padding but no border: in Word only a border keeps it away from the text, so
/// it has one that is not seen.
pub fn odt_padding(p: &E, background: Option<&str>, borders: Option<Borders>) -> Option<Borders> {
    let Some(color) = background else { return borders };
    let mut all = borders.unwrap_or_default();
    for (b, k) in all.iter_mut().zip(["fo:padding-top", "fo:padding-bottom", "fo:padding-left", "fo:padding-right"]) {
        let space = p.attr(k).or(p.attr("fo:padding")).and_then(length).unwrap_or(0.).clamp(0., 31.);
        if space > 0. && !matches!(b, Some(Some(_))) {
            *b = Some(Some(Border { width: UNSEEN, style: BorderStyle::Simple, color: color.into(), space }));
        }
    }
    all.iter().any(Option::is_some).then_some(all)
}
const UNSEEN: f32 = 0.25;
/// Whether a border is one of those.
pub fn unseen(b: &Border, background: Option<&str>) -> bool {
    b.width == UNSEEN && b.style == BorderStyle::Simple && background.is_some_and(|c| c.eq_ignore_ascii_case(&b.color))
}
/// `fo:hyphenate` is a text property in ODF.
pub fn odt_hyphenate(t: Option<&E>) -> Option<bool> {
    t?.attr("fo:hyphenate").map(|v| v == "true")
}
/// "The first word" as a count of letters.
pub fn odt_word_letters(p: &mut Paragraph) {
    if p.pp.drop_cap.is_none_or(|d| d.letters != u8::MAX) {
        return;
    }
    let n = p.text().chars().take_while(|c| !c.is_whitespace()).count().clamp(1, 254) as u8;
    if let Some(d) = &mut p.pp.drop_cap {
        d.letters = n;
    }
    p.pp.cap.now("style:length", &n.to_string());
}
/// Between the numbers of the lines and the text, where Word says nothing.
const USUAL_DISTANCE: f32 = 18.;
/// `text:linenumbering-configuration` from `office:styles`.
pub fn odt_line_numbering(styles: &E) -> Option<LineNumbering> {
    let l = styles.child("text:linenumbering-configuration")?;
    // Without saying it they are numbered, and so LibreOffice does not say it.
    if l.attr("text:number-lines") == Some("false") {
        return None;
    }
    Some(LineNumbering {
        count_by: l.attr("text:increment").and_then(|v| v.parse().ok()).unwrap_or(5).clamp(1, 100),
        start: 1,
        // With no distance of its own in Word, unless another program has given it one.
        distance: l.attr("text:offset").and_then(length).filter(|v| l.attr("ro:distance") != Some("auto") || (v - USUAL_DISTANCE).abs() > 0.1).unwrap_or(0.).clamp(0., 200.),
        restart_on_page: l.attr("text:restart-on-page") == Some("true"),
    })
}
/// `style:column` children: width of each, and the gap after it.
pub fn odt_columns(c: &E, width: f32) -> Vec<(f32, f32)> {
    let cols: Vec<(f32, f32, f32)> = c
        .children("style:column")
        .take(16)
        .map(|x| {
            let rel = x.attr("style:rel-width").and_then(|v| v.trim_end_matches('*').parse::<f32>().ok()).unwrap_or(0.).max(0.);
            let ind = |k: &str| x.attr(k).and_then(length).unwrap_or(0.).max(0.);
            (rel, ind("fo:start-indent"), ind("fo:end-indent"))
        })
        .collect();
    let total: f32 = cols.iter().map(|c| c.0).sum();
    // With a gap of their own, columns of the same share are all as wide.
    let even = c.attr("fo:column-gap").is_some() && cols.iter().all(|x| (x.0 - cols[0].0).abs() < total * 1e-4);
    if cols.len() < 2 || total <= 0. || even {
        return vec![];
    }
    let v: Vec<(f32, f32)> = cols
        .iter()
        .enumerate()
        .map(|(i, (rel, a, b))| {
            let w = (rel / total * width - a - b).max(1.);
            let next = cols.get(i + 1).map_or(0., |n| n.1);
            (w, if i + 1 < cols.len() { b + next } else { 0. })
        })
        .collect();
    // Equal widths need nothing of their own.
    if v.iter().all(|x| (x.0 - v[0].0).abs() < 0.5) {
        return vec![];
    }
    v
}
/// `text:number-lines` and `style:drop-cap` of a paragraph style.
pub fn odt_paragraph_props(p: &PropP) -> (String, String) {
    let a = match p.line_numbers {
        Some(v) => format!(" text:number-lines=\"{v}\""),
        None => String::new(),
    };
    let h = match p.drop_cap.filter(|d| d.letters > 0) {
        Some(d) => {
            let mut a = format!(" style:lines=\"{}\" style:length=\"{}\" style:distance=\"{}\"", d.lines, d.letters, pt(d.distance));
            p.cap.put(CAP, &mut a);
            if let Some((size, height)) = d.own {
                let _ = write!(a, " ro:size=\"{} {}\"", pt(size), pt(height));
            }
            format!("<style:drop-cap{a}/>")
        }
        None => String::new(),
    };
    (a, h)
}
/// `fo:hyphenate` for a paragraph's text properties.
pub fn odt_hyphens(p: &PropP) -> String {
    let mut o = String::new();
    if let Some(v) = p.hyphenate {
        let _ = write!(o, " fo:hyphenate=\"{v}\"");
    }
    p.breaks.put(BREAKS, &mut o);
    o
}
/// The whole document hyphenated: on the default paragraph style.
pub fn odt_default_hyphens(d: &Doc) -> &'static str {
    if d.hyphenation && d.default_pp.hyphenate == Some(false) {
        " fo:hyphenate=\"false\" fo:hyphenation-remain-char-count=\"2\" fo:hyphenation-push-char-count=\"2\""
    } else if d.hyphenation {
        " fo:hyphenate=\"true\" fo:hyphenation-remain-char-count=\"2\" fo:hyphenation-push-char-count=\"2\""
    } else {
        ""
    }
}
pub fn odt_line_numbering_xml(d: &Doc) -> String {
    let Some(l) = d.line_numbering else { return String::new() };
    let (offset, auto) = if l.distance > 0. { (l.distance, "") } else { (USUAL_DISTANCE, " ro:distance=\"auto\"") };
    format!(
        "<text:linenumbering-configuration text:number-lines=\"true\" text:offset=\"{}\" style:num-format=\"1\" text:number-position=\"left\" text:increment=\"{}\" text:restart-on-page=\"{}\" text:count-empty-lines=\"true\"{auto}/>",
        pt(offset),
        l.count_by.max(1),
        l.restart_on_page
    )
}
/// `style:column` children for columns of their own width.
pub fn odt_columns_xml(p: &Page) -> String {
    let total: f32 = p.col_widths.iter().map(|c| c.0 + c.1).sum();
    if p.col_widths.len() < 2 || total <= 0. {
        return String::new();
    }
    let mut o = String::new();
    let n = p.col_widths.len();
    // LibreOffice keeps the sum in 16 bits and divides by it: rounded up to 65536 it is zero, and
    // it does not survive.
    let mut left = 65535;
    for (i, (w, s)) in p.col_widths.iter().enumerate() {
        let start = if i == 0 { 0. } else { p.col_widths[i - 1].1 / 2. };
        let end = if i + 1 == n { 0. } else { s / 2. };
        let rel = if i + 1 == n { left } else { (((w + start + end) / total * 65535.) as i64).clamp(0, left) };
        left -= rel;
        let _ = write!(o, "<style:column style:rel-width=\"{rel}*\" fo:start-indent=\"{}\" fo:end-indent=\"{}\"/>", pt(start), pt(end));
    }
    o
}
/// Word hyphenates only when the document says so: a style that asks for it turns it on, and
/// the default paragraph keeps it off where ODF left it off.
pub fn settle_hyphenation(d: &mut Doc) {
    let asked = |b: &Block| matches!(b, Block::P(p) if p.pp.hyphenate == Some(true));
    let wanted = d.styles.iter().any(|e| e.pp.hyphenate == Some(true)) || d.sections.iter().any(|s| s.blocks.iter().any(asked));
    if d.hyphenation || !wanted {
        return;
    }
    d.hyphenation = true;
    if d.default_pp.hyphenate.is_none() {
        d.default_pp.hyphenate = Some(false);
    }
}

// ---------- Picture watermark ----------

/// Word's washout in DrawingML.
pub const DML_WASHOUT: &str = "<a:lum bright=\"70000\" contrast=\"-70000\"/>";
/// Brightness, colours and transparency of an `a:blip`.
pub fn dml_look(blip: &E) -> ooxml::picture::Look {
    ooxml::picture::Look::said(|e, k| e.split('/').try_fold(blip, |n, e| n.child(&format!("a:{e}"))).map(|e| e.attr(k).unwrap_or("").to_string()))
}
/// A VML picture: Word's picture watermark sits behind the text, centred on the page.
pub fn vml_picture(shape: &E, style: &str, mut im: Image) -> Image {
    let data = shape.find("v:imagedata");
    im.washout = data.is_some_and(|d| d.attr("gain").is_some() && d.attr("blacklevel").is_some());
    let get = |k: &str| style.split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == k)).map(|x| x.1.trim());
    let watermark = shape.attr("id").is_some_and(|i| i.starts_with("WordPictureWatermark"));
    let centred = get("mso-position-horizontal") == Some("center") && get("mso-position-vertical") == Some("center");
    if get("position") == Some("absolute") && (watermark || centred) {
        let rel = |k: &str| get(k) == Some("page");
        im.anchor = Some(Anchor {
            x: 0.,
            y: 0.,
            rel_h: if rel("mso-position-horizontal-relative") { RelH::Page } else { RelH::Margin },
            rel_v: if rel("mso-position-vertical-relative") { RelV::Page } else { RelV::Margin },
            h_align: Some(HAlign::Center),
            v_align: Some(VAlign::Center),
            fitting: if get("z-index").is_some_and(|z| z.starts_with('-')) { Wrap::Behind } else { Wrap::InFront },
            side: WrapSide::Both,
            margin: [0.; 4],
            depth: None, contour: None,
        });
    }
    im
}
