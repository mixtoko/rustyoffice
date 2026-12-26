//! Formulas that read other workbooks. ODF names them in each reference,
//! `['file:///x.ods'#$Hoja1.A1]`, and LibreOffice keeps the cells they read in hidden sheets with a
//! `table:table-source`; Excel numbers them, `[1]Hoja1!A1`, and keeps the cells in the parts of
//! `externalReferences`. Here one becomes the other: no other file is ever read.
use super::formulas::{self, Ref};
use super::{col_letters, escaped};
use ooxml::xml::{local, Ev, Reader};
use ooxml::{Error, Package};
use std::collections::HashMap;
use std::fmt::Write;

const MAX_COLS: u32 = 16_384;
const MAX_ROWS: u32 = 1_048_576;
const MAX_BOOKS: usize = 1_000;
const MAX_SHEETS: usize = 10_000;
/// Cells and text kept, for all of them.
const MAX_CELLS: usize = 2_000_000;
const MAX_TEXT: usize = 64 << 20;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// `'file:///x.ods'#$Hoja1.A1`: the address and what comes after.
fn split(s: &str) -> Option<(String, &str)> {
    let r = s.strip_prefix('\'')?;
    let mut url = String::new();
    let mut it = r.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c != '\'' {
            url.push(c);
        } else if it.peek().map(|x| x.1) == Some('\'') {
            it.next();
            url.push('\'');
        } else {
            return Some((url, r[i + 1..].strip_prefix('#')?));
        }
    }
    None
}

/// The workbooks of an ODS, with the cells it keeps of them.
#[derive(Default)]
pub struct Books {
    list: Vec<Book>,
    at: HashMap<String, usize>,
    cells: usize,
    text: usize,
}
struct Book {
    url: String,
    /// Name, and its cells if they are known.
    sheets: Vec<(String, Option<String>)>,
    /// Where each one is.
    index: HashMap<String, usize>,
}
impl Books {
    fn number(&mut self, url: &str) -> Option<usize> {
        if let Some(k) = self.at.get(url) {
            return Some(*k);
        }
        if self.list.len() >= MAX_BOOKS || url.is_empty() || url.len() > 4096 {
            return None;
        }
        self.at.insert(url.into(), self.list.len());
        self.list.push(Book { url: url.into(), sheets: vec![], index: HashMap::new() });
        Some(self.list.len() - 1)
    }
    fn sheet(&mut self, k: usize, name: &str) -> Option<usize> {
        let b = &mut self.list[k];
        if let Some(i) = b.index.get(name) {
            return Some(*i);
        }
        if b.sheets.len() >= MAX_SHEETS {
            return None;
        }
        b.index.insert(name.into(), b.sheets.len());
        b.sheets.push((name.into(), None));
        Some(b.sheets.len() - 1)
    }
    /// A reference to another workbook, without its brackets, as Excel writes it.
    pub fn reference(&mut self, s: &str) -> Option<Result<Ref, String>> {
        let (url, rest) = split(s)?;
        if rest.contains("#REF!") {
            return Some(Err("#REF!".into()));
        }
        let bad = || Err("referencias a otros archivos".to_string());
        let r = match formulas::read_ref_odf(rest) {
            Ok(r) => r,
            Err(e) => return Some(Err(e)),
        };
        let Some(h) = r.sheet.clone().filter(|h| r.sheet2.is_none() && !h.is_empty() && !h.contains(['[', ']', ':', '*', '?', '/', '\\'])) else { return Some(bad()) };
        let Some(k) = self.number(&url) else { return Some(bad()) };
        if self.sheet(k, &h).is_none() {
            return Some(bad());
        }
        Some(Ok(Ref { sheet: Some(format!("[{}]{h}", k + 1)), ..r }))
    }
    /// Whether a sheet with that name is not one of the document but what is kept of another.
    pub fn is_kept(name: &str) -> bool {
        name.starts_with('\'') && split(name).is_some_and(|x| !x.1.is_empty())
    }
    /// Reads one of those, whose element has just been opened.
    pub fn keep(&mut self, name: &str, l: &mut Reader) -> Result<(), Error> {
        let to = split(name).and_then(|(url, h)| {
            let k = self.number(&url)?;
            // The name of the sheet may come in quotes too.
            let h = h.trim_start_matches('$');
            let h = h.strip_prefix('\'').and_then(|h| h.strip_suffix('\'')).map_or(h.to_string(), |h| h.replace("''", "'"));
            Some((k, self.sheet(k, &h)?))
        });
        let mut o = String::new();
        let (mut depth, mut row, mut next) = (1usize, 0u32, 0u32);
        // Rows open, how many times the one being read is repeated, and what it has.
        let (mut line, mut times) = (vec![], 1u32);
        let mut whole = true;
        while depth > 0 {
            match l.next()? {
                Ev::End => return Err(Error::Corrupt("XML incompleto".into())),
                Ev::Close => {
                    depth -= 1;
                    if local(l.name()) == b"table-row" {
                        whole &= self.write_rows(&mut o, &std::mem::take(&mut line), row, times);
                        row = row.saturating_add(times);
                    }
                }
                Ev::Open => match local(l.name()) {
                    b"table-row" => {
                        depth += 1;
                        times = l.attr_num("table:number-rows-repeated").unwrap_or(1).clamp(1, MAX_ROWS);
                        next = 0;
                    }
                    b"table-cell" | b"covered-table-cell" => {
                        let n: u32 = l.attr_num("table:number-columns-repeated").unwrap_or(1).clamp(1, MAX_COLS);
                        let kind = l.attr("office:value-type").map(|k| k.into_owned()).unwrap_or_default();
                        let value = l.attr("office:value").or_else(|| l.attr("office:string-value")).or_else(|| l.attr("office:boolean-value")).map(|v| v.into_owned());
                        let is_error = l.attr("calcext:value-type").as_deref() == Some("error");
                        let (date, time) = (l.attr("office:date-value").map(|v| v.into_owned()), l.attr("office:time-value").map(|v| v.into_owned()));
                        let mut text = String::new();
                        let mut p = 1;
                        while p > 0 {
                            match l.next()? {
                                Ev::Open => {
                                    p += 1;
                                    match local(l.name()) {
                                        b"p" if !text.is_empty() => text.push('\n'),
                                        b"s" => text.extend(std::iter::repeat_n(' ', l.attr_num("text:c").unwrap_or(1).min(1000))),
                                        _ => {}
                                    }
                                }
                                Ev::Close => p -= 1,
                                Ev::Text => text.push_str(&l.text()),
                                Ev::End => return Err(Error::Corrupt("XML incompleto".into())),
                            }
                        }
                        let v = match kind.as_str() {
                            _ if is_error => Some((" t=\"e\"", super::read_ods::error_code(&text).unwrap_or("#N/A").to_string())),
                            "float" | "percentage" | "currency" => value.filter(|v| v.trim().parse::<f64>().is_ok_and(f64::is_finite)).map(|v| ("", v.trim().to_string())),
                            "boolean" => Some((" t=\"b\"", u8::from(value.as_deref() == Some("true")).to_string())),
                            "date" => date.and_then(|d| super::read_ods::date_serial(&d, false)).map(|v| ("", v.to_string())),
                            "time" => time.and_then(|d| super::read_ods::time_serial(&d)).map(|v| ("", v.to_string())),
                            "string" => Some((" t=\"str\"", value.unwrap_or(text))),
                            _ => None,
                        };
                        if let Some((t, v)) = v.filter(|_| next < MAX_COLS) {
                            line.push((next, n.min(MAX_COLS - next), t, escaped(&v)));
                        }
                        next = next.saturating_add(n);
                    }
                    _ => depth += 1,
                },
                Ev::Text => {}
            }
        }
        if let Some((k, h)) = to {
            // Cut short, it would look as if the rest were empty.
            self.list[k].sheets[h].1 = whole.then_some(o);
        }
        Ok(())
    }
    /// Writes a row as many times as it is repeated. False if it does not fit.
    fn write_rows(&mut self, o: &mut String, line: &[(u32, u32, &str, String)], row: u32, times: u32) -> bool {
        if line.is_empty() {
            return true;
        }
        let n: usize = line.iter().map(|x| x.1 as usize).sum();
        let bytes: usize = line.iter().map(|x| x.1 as usize * x.3.len()).sum();
        for f in row..row.saturating_add(times).min(MAX_ROWS) {
            if self.cells + n > MAX_CELLS || self.text + bytes > MAX_TEXT {
                return false;
            }
            self.cells += n;
            self.text += bytes;
            let _ = write!(o, "<row r=\"{}\">", f + 1);
            for (c0, n, t, v) in line {
                for c in *c0..c0 + n {
                    let _ = write!(o, "<cell r=\"{}{}\"{t}><v>{v}</v></cell>", col_letters(c), f + 1);
                }
            }
            o.push_str("</row>");
        }
        true
    }
    /// The parts of the XLSX: name and content of each file, what goes in the content types, in
    /// the relationships of the workbook and in the workbook.
    pub fn parts(&self) -> (Vec<(String, String)>, String, String, String) {
        const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
        let (mut files, mut kinds, mut rels, mut refs) = (vec![], String::new(), String::new(), String::new());
        for (i, b) in self.list.iter().enumerate() {
            let k = i + 1;
            let mut o = format!("{X}<externalLink xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><externalBook xmlns:r=\"{REL}\" r:id=\"rId1\">");
            if !b.sheets.is_empty() {
                o.push_str("<sheetNames>");
                b.sheets.iter().for_each(|h| o.push_str(&format!("<sheetName val=\"{}\"/>", escaped(&h.0))));
                o.push_str("</sheetNames>");
            }
            if b.sheets.iter().any(|h| h.1.is_some()) {
                o.push_str("<sheetDataSet>");
                for (n, h) in b.sheets.iter().enumerate() {
                    if let Some(c) = &h.1 {
                        let _ = write!(o, "<sheetData sheetId=\"{n}\">{c}</sheetData>");
                    }
                }
                o.push_str("</sheetDataSet>");
            }
            o.push_str("</externalBook></externalLink>");
            files.push((format!("xl/externalLinks/externalLink{k}.xml"), o));
            files.push((format!("xl/externalLinks/_rels/externalLink{k}.xml.rels"), format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/externalLinkPath\" Target=\"{}\" TargetMode=\"External\"/></Relationships>", escaped(&b.url))));
            let _ = write!(kinds, "<Override PartName=\"/xl/externalLinks/externalLink{k}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.externalLink+xml\"/>");
            let _ = write!(rels, "<Relationship Id=\"rId{}\" Type=\"{REL}/externalLink\" Target=\"externalLinks/externalLink{k}.xml\"/>", 300_000 + k);
            let _ = write!(refs, "<externalReference r:id=\"rId{}\"/>", 300_000 + k);
        }
        if !refs.is_empty() {
            refs = format!("<externalReferences>{refs}</externalReferences>");
        }
        (files, kinds, rels, refs)
    }
}

/// The workbooks of an XLSX, on their way to an ODS.
#[derive(Default)]
pub struct Targets {
    /// Addresses; empty for what is not a workbook.
    urls: Vec<String>,
    /// The hidden sheets with what is kept of them.
    pub tables: String,
}
/// `C:\x.xlsx` and `/x.xlsx` are not addresses.
fn address(t: &str) -> String {
    let u = t.trim().replace('\\', "/");
    let drive = u.as_bytes().get(1) == Some(&b':') && u.as_bytes()[0].is_ascii_alphabetic();
    if drive {
        format!("file:///{u}")
    } else if u.starts_with('/') && !u.starts_with("//") {
        format!("file://{u}")
    } else {
        u
    }
}
impl Targets {
    /// `[2]Hoja1` as ODF names it.
    pub fn reference(&self, r: &Ref) -> Option<String> {
        let (n, h) = r.sheet.as_deref()?.strip_prefix('[')?.split_once(']')?;
        let url = self.urls.get(n.parse::<usize>().ok()?.checked_sub(1)?).filter(|u| !u.is_empty())?;
        if r.sheet2.is_some() || h.is_empty() {
            return None;
        }
        Some(format!("'{}'#{}", url.replace('\'', "''"), Ref { sheet: Some(h.into()), ..r.clone() }.odf()))
    }
    pub fn read(q: &mut Package, workbook: &ooxml::xml::Node, rels: &ooxml::Relationships) -> Targets {
        let mut t = Targets::default();
        let Some(refs) = workbook.child("externalReferences") else { return t };
        let (mut cells, mut text) = (0, 0);
        let mut seen = std::collections::HashSet::new();
        for r in refs.all_items("externalReference").take(MAX_BOOKS) {
            let part = r.rel("id").and_then(|i| rels.get(i)).filter(|r| !r.external).map(|r| r.target.clone()).filter(|p| seen.insert(p.to_lowercase()));
            let mut url = String::new();
            if let Some(part) = part {
                let own = q.relationships(&part);
                let mut o = String::new();
                let read = q.with_part(&part, |r| read_link(&mut Reader::new(r)?, &own, &mut url, &mut o, &mut cells, &mut text));
                if read.is_ok() {
                    t.tables.push_str(&o);
                }
            }
            t.urls.push(url);
        }
        t
    }
}
/// Ends the sheet being written, if there is one.
fn close(at: &mut Option<(u32, u32)>, o: &mut String) {
    if let Some((_, c)) = at.take() {
        o.push_str(if c > 0 { "</table:table-row></table:table>" } else { "</table:table>" });
    }
}
/// The cells of a link as the hidden sheets of LibreOffice. The addresses come before the cells.
fn read_link(l: &mut Reader, rels: &ooxml::Relationships, url: &mut String, o: &mut String, cells: &mut usize, text: &mut usize) -> Result<(), Error> {
    let mut names: Vec<String> = vec![];
    // Of the sheet being read: row and column that come next.
    let mut at: Option<(u32, u32)> = None;
    loop {
        match l.next()? {
            // In a broken part the sheet may not end.
            Ev::End => {
                close(&mut at, o);
                return Ok(());
            }
            Ev::Close if l.name() == b"sheetData" => close(&mut at, o),
            Ev::Open => match l.name() {
                b"externalBook" => {
                    let id = l.attributes().find(|(k, _)| k.contains(&b':') && local(k) == b"id").map(|(_, v)| String::from_utf8_lossy(v).into_owned());
                    if let Some(r) = id.and_then(|i| rels.get(&i)).filter(|r| r.external) {
                        *url = address(&r.target);
                    }
                }
                b"sheetName" if names.len() < MAX_SHEETS => names.push(l.attr("val").map(|v| v.into_owned()).unwrap_or_default()),
                b"sheetData" if !url.is_empty() => {
                    let fails = matches!(l.attr_bool(b"refreshError"), Some(b"1" | b"true"));
                    let name = l.attr_num::<usize>("sheetId").and_then(|i| names.get_mut(i)).map(std::mem::take).filter(|n| !n.is_empty() && !fails);
                    if let Some(n) = name {
                        close(&mut at, o);
                        let _ = write!(o, "<table:table table:name=\"{}\" table:print=\"false\" table:style-name=\"ta_extref\"><table:table-source xlink:type=\"simple\" xlink:href=\"{}\" table:table-name=\"{}\" table:mode=\"copy-results-only\"/><table:table-column/>", escaped(&format!("'{}'#{n}", url.replace('\'', "''"))), escaped(url), escaped(&n));
                        at = Some((0, 0));
                    }
                }
                b"cell" => {
                    let p = l.attr("r").and_then(|r| formulas::Point::read(&r)).and_then(|p| Some((p.row?.0, p.col?.0)));
                    let kind = l.attr("t").map(|t| t.into_owned()).unwrap_or_default();
                    let v = l.text_until_end()?;
                    let (Some((f, c)), Some((row, col))) = (p, at) else { continue };
                    // In order, as the rows of a sheet have to be.
                    if f + 1 < row || f + 1 == row && c < col || f >= MAX_ROWS || c >= MAX_COLS {
                        continue;
                    }
                    *cells += 1;
                    *text += v.len();
                    if *cells > MAX_CELLS || *text > MAX_TEXT {
                        return Err(Error::Large);
                    }
                    let mut from = col;
                    if f + 1 > row {
                        if row > 0 {
                            o.push_str("</table:table-row>");
                        }
                        if f > row {
                            let _ = write!(o, "<table:table-row table:number-rows-repeated=\"{}\"><table:table-cell/></table:table-row>", f - row);
                        }
                        o.push_str("<table:table-row>");
                        from = 0;
                    }
                    if c > from {
                        let _ = write!(o, "<table:table-cell table:number-columns-repeated=\"{}\"/>", c - from);
                    }
                    let v = v.as_str();
                    match &*kind {
                        "" | "n" if v.trim().parse::<f64>().is_ok_and(f64::is_finite) => drop(write!(o, "<table:table-cell office:value-type=\"float\" office:value=\"{}\"/>", v.trim())),
                        "b" => drop(write!(o, "<table:table-cell office:value-type=\"boolean\" office:boolean-value=\"{}\"/>", matches!(v.trim(), "1" | "true"))),
                        "e" => drop(write!(o, "<table:table-cell office:value-type=\"string\" office:string-value=\"\" calcext:value-type=\"error\"><text:p>{}</text:p></table:table-cell>", escaped(v))),
                        _ => {
                            o.push_str("<table:table-cell office:value-type=\"string\">");
                            v.split('\n').for_each(|p| o.push_str(&format!("<text:p>{}</text:p>", escaped(p))));
                            o.push_str("</table:table-cell>");
                        }
                    }
                    at = Some((f + 1, c + 1));
                }
                _ => {}
            },
            _ => {}
        }
    }
}
