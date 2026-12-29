//! Cells brought from a page or an XML file that can be read again: a `table:cell-range-source` in the first
//! cell of an ODS, as LibreOffice has its links to external data; in an XLSX, a connection, a query
//! table of the sheet and a hidden name with the cells. Here one becomes the other: nothing is read.
use super::{col_letters, escaped};
use ooxml::xml::{Node, Reader};
use ooxml::Package;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

const MAX: usize = 1000;
const MAX_TARGET: usize = 4096;
const MAX_WHICH: usize = 4096;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
/// The filter of LibreOffice that reads the tables of a page.
const PAGE: &str = "calc_HTML_WebQuery";
pub(super) const UNKNOWN: &str = "Hay datos traídos de otros archivos de un modo que aquí no se sabe actualizar: se quedan sus valores.";

/// The table of the page, by its number or by its name, or the rows of the XML.
#[derive(Clone, PartialEq, Debug)]
enum Which {
    Table(u32),
    Id(String),
    Rows(String),
}
/// Where some cells come from.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Source {
    target: String,
    which: Which,
    /// Rows and columns.
    size: (u32, u32),
}
impl Source {
    /// From the element that the reader is at. `None`: it is not of the kinds that are read again.
    pub fn read(l: &Reader) -> Option<Source> {
        let target = l.attr("xlink:href").filter(|t| !t.is_empty() && t.len() <= MAX_TARGET)?.into_owned();
        let which = match l.attr("ro:rows") {
            Some(p) => Which::Rows(Some(p.into_owned()).filter(|p| p.starts_with('/') && p.len() <= MAX_WHICH)?),
            None => {
                if l.attr("table:filter-name").is_none_or(|f| f != PAGE) {
                    return None;
                }
                let n = l.attr("table:name")?;
                let n = n.strip_prefix("HTML_").filter(|n| n.len() <= MAX_WHICH && !n.contains(';'))?;
                match n.strip_prefix('_') {
                    Some(id) if !id.is_empty() => Which::Id(id.into()),
                    _ => Which::Table(n.parse().ok().filter(|n| *n > 0)?),
                }
            }
        };
        let size = |n: &str| l.attr_num::<u32>(n).unwrap_or(1).max(1);
        Some(Source { target, which, size: (size("table:last-row-spanned"), size("table:last-column-spanned")) })
    }
    fn odf(&self) -> String {
        let (tag, which) = match &self.which {
            Which::Table(n) => ("table:cell-range-source", format!("table:name=\"HTML_{n}\" table:filter-name=\"{PAGE}\"")),
            Which::Id(i) => ("table:cell-range-source", format!("table:name=\"HTML__{}\" table:filter-name=\"{PAGE}\"", escaped(i))),
            // Nobody else reads them: they do not see it either.
            Which::Rows(p) => ("ro:cell-range-source", format!("ro:rows=\"{}\"", escaped(p))),
        };
        format!("<{tag} {which} xlink:type=\"simple\" xlink:href=\"{}\" table:last-column-spanned=\"{}\" table:last-row-spanned=\"{}\"/>", escaped(&self.target), self.size.1, self.size.0)
    }
}

/// What is over a cell, in two: where it comes from, which goes first, and the rest.
pub(super) fn split(x: &str) -> (&str, &str) {
    let its = x.starts_with("<table:cell-range-source ") || x.starts_with("<ro:cell-range-source ");
    x.split_at(if its { x.find("/>").map_or(0, |i| i + 2) } else { 0 })
}

/// Those of an XLSX, on their way to an ODS.
#[derive(Default)]
pub(super) struct Out {
    /// By sheet and first cell.
    at: HashMap<usize, Vec<((u32, u32), Source)>>,
    /// Sheets with some that cannot be said.
    pub lost: bool,
}
/// The name of the cells cannot have some of the characters of that of the query.
fn plain(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect::<String>().to_lowercase()
}
fn of_connection(c: &Node) -> Option<(i64, String, Which)> {
    let w = c.child("webPr")?;
    let target = w.attr("url").filter(|u| !u.is_empty() && u.len() <= MAX_TARGET)?.to_string();
    let mut tables = w.child("tables")?.children.iter();
    let one = tables.next()?;
    if tables.next().is_some() {
        return None;
    }
    let which = if one.is("x") {
        Which::Table(one.num("v")?)
    } else {
        let v = one.attr("v").filter(|v| !v.is_empty() && v.len() <= MAX_WHICH)?.to_string();
        match matches!(w.attr("xml"), Some("1" | "true")) {
            true => Which::Rows(Some(v).filter(|v| v.starts_with('/'))?),
            // A list has them separated so.
            false => Which::Id(Some(v).filter(|v| !v.contains(';'))?),
        }
    };
    Some((c.num("id")?, target, which))
}
impl Out {
    /// `sheets`: the part of each one.
    pub fn read(q: &mut Package, w: &Node, rels: &ooxml::Relationships, sheets: &[Option<String>]) -> Out {
        let mut o = Out::default();
        let mut queries = vec![];
        for (i, p) in sheets.iter().enumerate() {
            let Some(p) = p else { continue };
            queries.extend(q.relationships(p).into_values().filter(|r| r.kind == "queryTable" && !r.external).map(|r| (i, r.target)));
        }
        let part = rels.values().find(|r| r.kind == "connections" && !r.external).map(|r| r.target.clone());
        let connections = part.and_then(|p| q.xml(&p).ok());
        // Those of a table, and the ones that no cells have, as the queries of Power Query, do not go.
        let mut alone: HashSet<i64> = connections.iter().flat_map(|x| x.all_items("connection").filter_map(|c| c.num("id"))).collect();
        if queries.is_empty() {
            o.lost = !alone.is_empty();
            return o;
        }
        o.lost = queries.len() > MAX;
        let known: HashMap<i64, (String, Which)> = connections.map_or_else(HashMap::new, |x| x.all_items("connection").take(MAX).filter_map(of_connection).map(|(id, t, w)| (id, (t, w))).collect());
        let mut names = HashMap::new();
        for d in w.child("definedNames").iter().flat_map(|d| d.all_items("definedName")) {
            if let (Some(n), Some(i)) = (d.attr("name"), d.num::<usize>("localSheetId")) {
                names.entry((i, plain(n))).or_insert(d.text.trim());
            }
        }
        for (i, p) in queries.into_iter().take(MAX) {
            let found = (|| {
                let x = q.xml(&p).ok()?;
                let id = x.num("connectionId")?;
                let (target, which) = known.get(&id)?.clone();
                alone.remove(&id);
                let cells = names.get(&(i, plain(x.attr("name")?)))?;
                let r = super::write_ods::range(cells)?;
                Some((r, target, which))
            })();
            let Some((r, target, which)) = found else {
                o.lost = true;
                continue;
            };
            o.at.entry(i).or_default().push(((r.0, r.1), Source { target, which, size: (r.2 - r.0 + 1, r.3 - r.1 + 1) }));
        }
        o.lost |= !alone.is_empty();
        o
    }
    /// The elements of a sheet, each with its cell. Two of the same cell cannot be: the last one.
    pub fn of(&mut self, sheet: usize) -> impl Iterator<Item = ((u32, u32), String)> {
        self.at.remove(&sheet).unwrap_or_default().into_iter().map(|(p, s)| (p, s.odf()))
    }
}

/// Those of an ODS, on their way to an XLSX.
#[derive(Default)]
pub(super) struct In {
    connections: String,
    n: usize,
    /// The names there are, in small letters, and those of some cells of a sheet, by the cells.
    used: HashSet<String>,
    of_cells: HashMap<(usize, String), String>,
}
/// What a sheet says of one of them: its part, and the name of its cells.
pub(super) struct Query {
    pub part: String,
    pub xml: String,
    /// The name of its cells and what they are, if it has to be made.
    pub name: Option<(String, String)>,
}
impl In {
    /// A name that the workbook has, with its sheet and its cells.
    pub fn name(&mut self, n: &str, sheet: Option<usize>, f: &str) {
        self.used.insert(n.to_lowercase());
        if let Some(i) = sheet {
            self.of_cells.entry((i, f.rsplit('!').next().unwrap_or_default().into())).or_insert_with(|| n.into());
        }
    }
    pub fn add(&mut self, sheet: usize, (f, c): (u32, u32), s: &Source) -> Option<Query> {
        let (f1, c1) = (f.checked_add(s.size.0 - 1)?, c.checked_add(s.size.1 - 1)?);
        if self.n >= MAX || f1 >= 1_048_576 || c1 >= 16_384 {
            return None;
        }
        self.n += 1;
        let n = self.n;
        let absolute = |f: u32, c: u32| format!("${}${}", col_letters(c), f + 1);
        let cells = if (f, c) == (f1, c1) { absolute(f, c) } else { format!("{}:{}", absolute(f, c), absolute(f1, c1)) };
        let there = self.of_cells.remove(&(sheet, cells.clone()));
        let is_new = there.is_none();
        let name = there.or_else(|| std::iter::once(format!("ExternalData_{n}")).chain((1..).map(|k| format!("ExternalData_{n}_{k}"))).find(|x| !self.used.contains(&x.to_lowercase())))?;
        self.used.insert(name.to_lowercase());
        let (xml, table) = match &s.which {
            Which::Table(n) => ("", format!("<x v=\"{n}\"/>")),
            Which::Id(i) => ("", format!("<s v=\"{}\"/>", escaped(i))),
            Which::Rows(p) => (" xml=\"1\"", format!("<s v=\"{}\"/>", escaped(p))),
        };
        let end: String = s.target.rsplit('/').next().unwrap_or_default().chars().take(200).collect();
        let _ = write!(
            self.connections,
            "<connection id=\"{n}\" name=\"{}\" type=\"4\" refreshedVersion=\"6\" saveData=\"1\"><webPr{xml} sourceData=\"1\" parsePre=\"1\" consecutive=\"1\" xl2000=\"1\" url=\"{}\" htmlTables=\"1\"><tables count=\"1\">{table}</tables></webPr></connection>",
            escaped(&format!("{end} ({n})")),
            escaped(&s.target)
        );
        Some(Query {
            part: format!("queryTable{n}.xml"),
            xml: format!("{X}<queryTable xmlns=\"{MAIN}\" name=\"{}\" growShrinkType=\"overwriteClear\" adjustColumnWidth=\"0\" connectionId=\"{n}\" autoFormatId=\"16\" applyNumberFormats=\"0\" applyBorderFormats=\"0\" applyFontFormats=\"0\" applyPatternFormats=\"0\" applyAlignmentFormats=\"0\" applyWidthHeightFormats=\"0\"/>", escaped(&name)),
            name: is_new.then_some((name, cells)),
        })
    }
    /// The part with all of them, its kind and its relationship.
    pub fn part(self) -> Option<(String, String, String)> {
        if self.n == 0 {
            return None;
        }
        Some((
            format!("{X}<connections xmlns=\"{MAIN}\">{}</connections>", self.connections),
            "<Override PartName=\"/xl/connections.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.connections+xml\"/>".into(),
            format!("<Relationship Id=\"rId400001\" Type=\"{REL}/connections\" Target=\"connections.xml\"/>"),
        ))
    }
}
