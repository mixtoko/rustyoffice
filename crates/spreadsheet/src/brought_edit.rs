//! Putting in the cells what is brought from an HTML page or an XML file, and what is kept to read
//! it again: a web query of Excel (`xl/connections.xml` and a `queryTable` of the sheet), whose
//! place is a hidden name that follows the cells as any other.
use ooxml::light_sort::LightSort as _;
use crate::brought::{Brought, Which};
use crate::csv::{input, ColumnKind};
use crate::csv_values::decimal_clue;
use crate::edit::{err, Content, Editor, MAX_CELLS, R};
use crate::eval::Value;
use crate::stylize::Restyle;
use crate::{Range, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::parts::{add_part, edit, free_number};
use ooxml::tree::{escape, Child};
use ooxml::xml::Node;
use std::borrow::Cow;
use std::collections::HashMap;

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const CONNECTIONS: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.connections+xml";
const QUERY: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.queryTable+xml";
/// Queries that are looked at in a workbook.
const MAX_QUERIES: usize = 1000;
/// Of a target: longer ones lead nowhere.
const MAX_TARGET: usize = 4096;

/// Something brought from a file that can be read again.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub sheet: usize,
    pub range: Range,
    /// `file:///…` or `https://…`, as the workbook says it: it has not been checked.
    pub target: String,
    pub which: Which,
    /// The part of the query and the number of its connection.
    part: String,
    connection: i64,
    /// The name of its cells.
    name: String,
}

type Cells = Vec<(u32, u32, Option<Content>, Option<u16>)>;

/// The query as `connections.xml` has it, without its number.
fn connection_xml(pre: &str, id: i64, target: &str, which: &Which) -> String {
    let (xml, table) = match which {
        Which::Table(n) => ("", format!("<{pre}x v=\"{n}\"/>")),
        Which::Id(i) => ("", format!("<{pre}s v=\"{}\"/>", escape(i))),
        Which::Rows(p) => (" xml=\"1\"", format!("<{pre}s v=\"{}\"/>", escape(p))),
    };
    let name = target.rsplit('/').next().unwrap_or_default();
    format!(
        "<{pre}connection id=\"{id}\" name=\"{}\" type=\"4\" refreshedVersion=\"6\" saveData=\"1\"><{pre}webPr{xml} sourceData=\"1\" parsePre=\"1\" consecutive=\"1\" xl2000=\"1\" url=\"{}\" htmlTables=\"1\"><{pre}tables count=\"1\">{table}</{pre}tables></{pre}webPr></{pre}connection>",
        escape(&format!("{name} ({id})").chars().take(255).collect::<String>()),
        escape(target)
    )
}
/// What a connection brings, if it is of the ones that are read here.
fn query_of(c: &Node) -> Option<(String, Which)> {
    let w = c.child("webPr")?;
    let on = |n: &str| w.attr(n).is_some_and(|v| matches!(v, "1" | "true"));
    let target = w.attr("url").filter(|u| !u.is_empty() && u.len() <= MAX_TARGET)?.to_string();
    let mut tables = w.child("tables").into_iter().flat_map(|t| &t.children);
    let (one, more) = (tables.next(), tables.next());
    // Several tables at once are not read again here.
    if more.is_some() {
        return None;
    }
    let which = match one {
        Some(t) if t.is("x") => Which::Table(t.num("v")?),
        Some(t) if t.is("s") => {
            let v = t.attr("v").filter(|v| !v.is_empty())?.to_string();
            if !on("xml") { Which::Id(v) } else if v.starts_with('/') { Which::Rows(v) } else { return None }
        }
        _ => return None,
    };
    Some((target, which))
}

impl Editor {
    /// What was brought from other files, and how many connections there are of kinds that are not
    /// read here. It only looks at the workbook.
    pub fn brought(&mut self, l: &Workbook) -> (Vec<Link>, usize) {
        let own = self.workbook_part.clone();
        let Some(part) = self.package.relationships(&own).into_values().find(|r| r.kind == "connections" && !r.external).map(|r| r.target) else { return (vec![], 0) };
        let Ok(x) = self.package.xml(&part) else { return (vec![], 0) };
        let known: HashMap<i64, (String, Which)> = x.all_items("connection").take(MAX_QUERIES).filter_map(|c| Some((c.num("id")?, query_of(c)?))).collect();
        let all = x.all_items("connection").count();
        // The name of the cells cannot have some of the characters of that of the query.
        let plain = |s: &str| s.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect::<String>().to_lowercase();
        let mut names = HashMap::new();
        for n in l.names.iter() {
            if let Some(i) = n.sheet {
                names.entry((i, plain(&n.name))).or_insert(n);
            }
        }
        let mut v: Vec<Link> = vec![];
        for (i, sheet) in self.parts.clone().iter().enumerate().take(l.sheets.len()) {
            for r in self.package.relationships(sheet).into_values().filter(|r| r.kind == "queryTable" && !r.external) {
                if v.len() >= MAX_QUERIES {
                    break;
                }
                let Ok(q) = self.package.xml(&r.target) else { continue };
                let (Some(name), Some(connection)) = (q.attr("name"), q.num("connectionId")) else { continue };
                let Some((target, which)) = known.get(&connection).cloned() else { continue };
                let Some(n) = names.get(&(i, plain(name))) else { continue };
                let Some((_, range)) = crate::names::range_of_ref(l, &n.formula, i).filter(|(s, r)| *s == i && size(*r) <= MAX_CELLS) else { continue };
                v.push(Link { sheet: i, range, target, which, part: r.target, connection, name: n.name.clone() });
            }
        }
        v.light_sort_by_key(|k| (k.sheet, k.range.f0, k.range.c0));
        let read: std::collections::HashSet<i64> = v.iter().map(|k| k.connection).collect();
        (v, all.saturating_sub(read.len()))
    }

    /// Whether it would write over something that is not in `own`, the cells it had.
    pub fn brought_over(l: &Workbook, i: usize, at: (u32, u32), b: &Brought, own: Option<Range>) -> bool {
        let (Some(h), Some(r)) = (l.sheets.get(i), place(at, b)) else { return false };
        let there = h.in_range(r).any(|(f, x)| (x.formula || x.kind != crate::Kind::Blank) && !own.is_some_and(|o| o.contains(f, x.col as u32)));
        there
    }

    /// Writes it at that place; with a target, it can be read again from there.
    pub fn put_brought(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), b: &Brought, from: Option<(&str, &Which)>) -> R<Range> {
        let r = place(at, b).ok_or("No cabe en la hoja")?;
        if l.sheets.get(i).is_none() {
            return Err("No existe esa hoja".into());
        }
        if from.is_some_and(|f| f.0.len() > MAX_TARGET) {
            return Err("La ruta del archivo es demasiado larga".into());
        }
        let kept = |w: &Which| match w {
            Which::Table(_) => true,
            Which::Id(s) | Which::Rows(s) => can_be_kept(s),
        };
        let link = from.filter(|(t, w)| !self.is_csv() && can_be_kept(t) && kept(w));
        self.whole(l, (i, r), |s, l| {
            let v = s.brought_cells(l, i, at, b)?;
            s.change_unrecorded(l, vec![(i, v)])?;
            s.grow_rows(l, i, (r.f0..=r.f1).collect());
            if let Some((target, which)) = link {
                s.keep_query(l, i, r, target, which)?;
            }
            Ok(r)
        })
    }
    /// The same in a new sheet after `i`, with that name if it can have it.
    pub fn put_brought_apart(&mut self, l: &mut Workbook, i: usize, name: &str, b: &Brought, from: Option<(&str, &Which)>) -> R<(usize, Range)> {
        let name: String = name.chars().filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') && !c.is_control()).take(31).collect();
        let name = name.trim().trim_matches('\'').to_string();
        self.joined(l, |s, l| {
            let n = s.add_named_sheet(l, i, Some(name))?;
            let r = s.put_brought(l, n, (0, 0), b, from)?;
            // As wide as its first rows need, within reason: nobody has chosen the widths yet.
            for c in 0..=r.c1.min(200) {
                let most = b.rows.iter().take(200).filter_map(|r| r.get(c as usize)?.as_ref()).map(|x| x.text.lines().map(|t| t.chars().count()).max().unwrap_or(0)).max().unwrap_or(0);
                if most > 8 {
                    s.width(l, n, c, c, (most as f32 * 7.5 + 12.).min(320.))?;
                }
            }
            Ok((n, r))
        })
    }
    /// Puts what has been read again in the place of what there was, all as one step.
    pub fn refresh_brought(&mut self, l: &mut Workbook, v: &[(Link, Brought)]) -> R<()> {
        let Some((first, _)) = v.first() else { return Ok(()) };
        // Undone or changed while it was being read.
        let now = self.brought(l).0;
        if v.iter().any(|(k, _)| !now.contains(k)) {
            return Err("El libro ha cambiado mientras se leía".into());
        }
        self.whole(l, (first.sheet, first.range), |s, l| {
            for (k, b) in v {
                let (i, at) = (k.sheet, (k.range.f0, k.range.c0));
                let r = place(at, b).ok_or("No cabe en la hoja")?;
                let mut cells = s.brought_cells(l, i, at, b)?;
                // What the table no longer reaches.
                cells.extend(l.sheets[i].in_range(k.range).map(|(f, x)| (f, x.col as u32)).filter(|p| !r.contains(p.0, p.1)).map(|(f, c)| (f, c, Some(Content::empty()), None)));
                s.change_unrecorded(l, vec![(i, cells)])?;
                s.grow_rows(l, i, (r.f0..=r.f1).collect());
                if r != k.range {
                    let to = crate::names::absolute_ref(l, i, r);
                    s.own_name(l, i, &k.name, Some(to), true)?;
                }
            }
            Ok(())
        })
    }

    /// The cells it gives, read as those of a CSV: codes keep their zeros and nothing is a formula.
    fn brought_cells(&mut self, l: &mut Workbook, i: usize, (f0, c0): (u32, u32), b: &Brought) -> R<Cells> {
        let columns = b.size().1;
        let csv = self.is_csv();
        if !csv {
            self.table_styles()?;
        }
        let point = decimal_point(b);
        let mut memo: HashMap<(u16, Cow<'static, str>), u16> = HashMap::new();
        let mut v = Vec::with_capacity(b.rows.len() * columns);
        for (df, row) in b.rows.iter().enumerate() {
            for dc in 0..columns {
                let (f, c) = (f0 + df as u32, c0 + dc as u32);
                let Some(x) = row.get(dc).and_then(Option::as_ref) else {
                    v.push((f, c, Some(Content::empty()), None));
                    continue;
                };
                let plain = || Content::from_value(Value::Txt(x.text.clone()));
                let told = if b.xml { of_xml(&x.text) } else { None };
                let (mut content, mut format) = if csv || x.text.starts_with(['=', '\'']) {
                    (if x.text.is_empty() { Content::empty() } else { plain() }, None)
                } else if let Some(Told::Logical(on)) = told {
                    (Content::from_value(Value::Log(on)), None)
                } else {
                    let t = match told {
                        Some(Told::Text(t)) => t,
                        _ => input(&x.text, ColumnKind::Standard, point),
                    };
                    // The mark of a text is for who types it.
                    match t.strip_prefix('\'') {
                        Some(_) => (plain(), None),
                        None => self.read(l, i, f, c, &t)?,
                    }
                };
                if let Some(n) = x.number.filter(|_| !csv) {
                    let same = matches!(content.value, Value::Num(m) if (m - n).abs() <= 1e-9 * n.abs().max(1.));
                    if !same {
                        (content, format) = (Content::from_value(Value::Num(n)), None);
                    }
                }
                let style = match format {
                    None => None,
                    Some(k) => {
                        let base = l.sheets[i].style(f, c);
                        let key = (base, k);
                        match memo.get(&key) {
                            Some(s) => Some(*s),
                            None => {
                                let s = self.derive(l, base, &Restyle::Format(key.1.clone().into()))?;
                                memo.insert(key, s);
                                Some(s)
                            }
                        }
                    }
                };
                v.push((f, c, Some(content), style));
            }
        }
        Ok(v)
    }

    /// Writes down where the cells of `r` come from.
    fn keep_query(&mut self, l: &mut Workbook, i: usize, r: Range, target: &str, which: &Which) -> R<()> {
        // Another one that was there is no longer read again: its cells are of this one.
        for k in self.brought(l).0.into_iter().filter(|k| k.sheet == i && k.range == r) {
            self.drop_query(l, &k)?;
        }
        let own = self.workbook_part.clone();
        let there = self.package.relationships(&own).into_values().find(|r| r.kind == "connections" && !r.external).map(|r| r.target);
        let id = match there {
            Some(part) => {
                let x = self.package.xml(&part).map_err(err)?;
                let id = free_number(x.all_items("connection").filter_map(|c| c.num("id")), 1, i32::MAX as i64);
                edit(&mut self.package, &part, |a| {
                    let pre = match a.root.prefix() {
                        "" => String::new(),
                        p => format!("{p}:"),
                    };
                    let e = a.from_text(&connection_xml(&pre, id, target, which));
                    a.root.children.push(Child::E(e));
                    Ok(())
                })
                .map_err(err)?;
                id
            }
            None => {
                let part = (1..).map(|n| if n == 1 { "xl/connections.xml".to_string() } else { format!("xl/connections{n}.xml") }).find(|p| !self.package.exists(p)).unwrap_or_default();
                let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<connections xmlns=\"{MAIN}\">{}</connections>", connection_xml("", 1, target, which));
                add_part(&mut self.package, &own, &part, x.into_bytes(), "connections", CONNECTIONS).map_err(err)?;
                1
            }
        };
        let used: std::collections::HashSet<String> = l.names.iter().map(|x| x.name.to_ascii_lowercase()).collect();
        let name = (1..).map(|n| format!("ExternalData_{n}")).find(|n| !used.contains(&n.to_ascii_lowercase())).unwrap_or_default();
        let part = (1..).map(|n| format!("xl/queryTables/queryTable{n}.xml")).find(|p| !self.package.exists(p)).unwrap_or_default();
        let x = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<queryTable xmlns=\"{MAIN}\" name=\"{name}\" growShrinkType=\"overwriteClear\" adjustColumnWidth=\"0\" connectionId=\"{id}\" autoFormatId=\"16\" applyNumberFormats=\"0\" applyBorderFormats=\"0\" applyFontFormats=\"0\" applyPatternFormats=\"0\" applyAlignmentFormats=\"0\" applyWidthHeightFormats=\"0\"/>"
        );
        let sheet = self.parts.get(i).cloned().ok_or("No existe esa hoja")?;
        add_part(&mut self.package, &sheet, &part, x.into_bytes(), "queryTable", QUERY).map_err(err)?;
        let to = crate::names::absolute_ref(l, i, r);
        self.own_name(l, i, &name, Some(to), true)
    }
    fn drop_query(&mut self, l: &mut Workbook, k: &Link) -> R<()> {
        let sheet = self.parts.get(k.sheet).cloned().ok_or("No existe esa hoja")?;
        crate::structure::remove_part(&mut self.package, &sheet, &k.part).map_err(err)?;
        self.own_name(l, k.sheet, &k.name, None, true)?;
        // Its connection, if no other cells use it.
        if self.brought(l).0.iter().any(|x| x.connection == k.connection) {
            return Ok(());
        }
        let own = self.workbook_part.clone();
        let Some(part) = self.package.relationships(&own).into_values().find(|r| r.kind == "connections" && !r.external).map(|r| r.target) else { return Ok(()) };
        let mut left = 0;
        edit(&mut self.package, &part, |a| {
            a.root.children.retain(|c| !matches!(c, Child::E(e) if e.is("connection") && e.attr("id").is_some_and(|i| i.trim().parse() == Ok(k.connection))));
            left = a.root.elems().count();
            Ok(())
        })
        .map_err(err)?;
        // Excel does not open a list with nothing in it.
        if left == 0 {
            crate::structure::remove_part(&mut self.package, &own, &part).map_err(err)?;
        }
        Ok(())
    }
}

/// Whether an XML file can say it.
pub(crate) fn can_be_kept(s: &str) -> bool {
    !s.chars().any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
}
fn size(r: Range) -> u64 {
    (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64
}
/// The cells it takes from there, if they fit.
fn place((f, c): (u32, u32), b: &Brought) -> Option<Range> {
    let (rows, columns) = b.size();
    if rows == 0 || columns == 0 || rows as u64 * columns as u64 > MAX_CELLS || f as u64 + rows as u64 > MAX_ROWS as u64 || c as u64 + columns as u64 > MAX_COLS as u64 {
        return None;
    }
    Some(Range { f0: f, c0: c, f1: f + rows as u32 - 1, c1: c + columns as u32 - 1 })
}
/// Whether its decimals go after a point: what its figures say; if they say nothing, XML has it so
/// and a page is of the language of the user.
fn decimal_point(b: &Brought) -> bool {
    let mut s = String::new();
    for x in b.rows.iter().flatten().flatten().filter(|x| x.text.len() < 30 && x.text.contains([',', '.'])) {
        s += &x.text;
        s.push('\n');
        if s.len() > 60_000 {
            break;
        }
    }
    decimal_clue(&s, b'\n').map_or(b.xml || ooxml::regional::current().decimal == '.', |m| m == b'.')
}
enum Told {
    Logical(bool),
    /// The same as it would be typed.
    Text(String),
}
/// The logical values of XML, and its dates with an hour.
fn of_xml(t: &str) -> Option<Told> {
    match t {
        "true" => return Some(Told::Logical(true)),
        "false" => return Some(Told::Logical(false)),
        _ => {}
    }
    let b = t.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    // With a time zone it is another thing: it stays as it is.
    let stamp = b.len() == 19 && digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-' && digits(8..10) && b[10] == b'T' && digits(11..13) && b[13] == b':' && digits(14..16) && b[16] == b':' && digits(17..19);
    stamp.then(|| Told::Text(t.replacen('T', " ", 1)))
}
