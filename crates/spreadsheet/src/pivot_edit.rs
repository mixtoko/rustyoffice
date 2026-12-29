//! Pivot tables inside the workbook: create, refresh, change, collapse and remove.
//! They are saved like Excel's, with their cache marked to be recalculated on opening.
use crate::pivot::{compute, fields, Calc, Definition, Item, Mark, Shape};
#[cfg(test)]
use crate::pivot::{Data, Function};
use crate::edit::{err, Content, Editor, R};
use crate::structure::{remove_part, WORKBOOK};
use crate::dump::insert;
use crate::{Restyle, Workbook, Range, Kind, MAX_COLS, MAX_ROWS};
use crate::slicers_edit::Shared;
use ooxml::tree::{escape, Child, Tree};
use ooxml::parts::{add_part, edit};
use ooxml::xml::Node;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::Arc;

/// Most cells looked at to widen the columns of a pivot table.
const MAX_FITTED: usize = 50_000;
const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const KIND: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
/// Children of `pivotTableDefinition`.
pub(crate) const ORDER: &[&str] = &["location", "pivotFields", "rowFields", "rowItems", "colFields", "colItems", "pageFields", "dataFields", "formats", "conditionalFormats", "chartFormats", "pivotHierarchies", "pivotTableStyleInfo", "filters", "rowHierarchiesUsage", "colHierarchiesUsage", "extLst"];
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    NewSheet,
    /// Sheet, row and column of the corner.
    Cell(usize, u32, u32),
}

/// What is known about a table already saved.
struct Saved {
    part: String,
    cache: String,
    /// Rows of filters above the table.
    page_idx: u32,
    location: Range,
    /// It can be rebuilt here.
    def: Result<Definition, String>,
    /// The items of each field, by their keys, as its cache has them.
    items: Shared,
    /// The name of its source, if it goes by it.
    named: Option<String>,
    /// Some title of its source is another one now, and its cache does not know.
    renamed: bool,
    /// Its columns are not where they were: the numbers of the fields that its part has are not those of `def`.
    aligned: bool,
}

/// Value of a cache item.
pub(crate) fn item_cache(n: &Node) -> Item {
    item_of(&n.name, n.attr("v"))
}
pub(crate) fn item_of(name: &str, v: Option<&str>) -> Item {
    match (name, v) {
        ("n", v) => v.and_then(|v| v.trim().parse::<f64>().ok()).map_or(Item::Empty, Item::Num),
        ("s", v) => Item::Txt(v.unwrap_or("").into()),
        ("b", v) => Item::Log(matches!(v, Some("1" | "true"))),
        ("e", v) => Item::Error(crate::ERRORS.iter().position(|e| Some(e.0) == v).unwrap_or(2) as u8),
        // In the sheet a date is its number.
        ("d", Some(v)) => date(v).map_or_else(|| Item::Txt(v.into()), Item::Num),
        _ => Item::Empty,
    }
}

/// The number of a date like `2024-03-01T00:00:00`.
pub(crate) fn date(s: &str) -> Option<f64> {
    let (day, time) = s.split_once('T').unwrap_or((s, "0:0:0"));
    let mut d = day.splitn(3, '-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (d.next()??, d.next()??, d.next()??);
    if !(1900..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let days = crate::timelines::day(y, m as u32, d as u32);
    let mut t = time.trim_end_matches('Z').split(':').map(|x| x.parse::<f64>().ok());
    let t = t.next()?? * 3600. + t.next().flatten().unwrap_or(0.) * 60. + t.next().flatten().unwrap_or(0.);
    Some(days as f64 + t / 86400.)
}

use crate::pivot::MOST_PAGES;

/// What came of computing all the pivot tables again.
#[derive(Default, Debug)]
pub struct PivotsAgain {
    pub done: usize,
    /// Why the first one that could not be done was not.
    pub failed: Option<String>,
    /// Some source has rows written under it, which are not counted.
    pub below: bool,
}
impl Editor {
    /// Pivot table that holds that cell, by its number in the sheet.
    pub fn pivot_at(l: &Workbook, sheet: usize, f: u32, c: u32) -> Option<usize> {
        l.sheets.get(sheet)?.pivots.iter().position(|r| r.contains(f, c))
    }
    fn saved(&mut self, l: &Workbook, sheet: usize, k: usize) -> R<Saved> {
        let h = &l.sheets[sheet];
        let part = h.pivot_parts.get(k).cloned().ok_or("No se encuentra la tabla dinámica")?;
        self.package.refresh();
        let t = self.package.xml(&part).map_err(err)?;
        let cache = self.package.relationships(&part).values().find(|r| r.kind == "pivotCacheDefinition").map(|r| r.target.clone()).ok_or("La tabla dinámica no tiene caché")?;
        let loc = t.child("location");
        let location = loc.and_then(|x| Range::read(x.attr("ref")?)).ok_or("La tabla dinámica no dice dónde está")?;
        let page_idx = loc.and_then(|x| x.num::<u32>("rowPageCount")).unwrap_or(0);
        let page_idx = if page_idx > 0 { page_idx + 1 } else { 0 };
        let c = self.package.xml(&cache).map_err(err)?;
        // By their titles, if the columns are no longer where they were.
        let first = definition(l, &t, &c);
        let again = if first.is_err() { aligned(l, &t, &c).and_then(|(t, c)| definition(l, &t, &c).ok()) } else { None };
        let aligned = again.is_some();
        let (def, items) = match again.map_or(first, Ok) {
            Ok((d, items)) => {
                let axes: Vec<usize> = d.on_axes().collect();
                let items = ooxml::light_sort::small_map(axes.into_iter().filter_map(|f| Some((f, items.get(f)?.iter().map(Item::key).collect()))));
                (Ok(d), items)
            }
            Err(m) => (Err(m), Shared::new()),
        };
        let ws = c.child("cacheSource").and_then(|s| s.child("worksheetSource"));
        let named = ws.filter(|w| w.attr("ref").is_none()).and_then(|w| w.attr("name")).map(String::from);
        let renamed = def.as_ref().is_ok_and(|d| {
            let cfs: Vec<&Node> = c.child("cacheFields").map(|x| x.all_items("cacheField").collect()).unwrap_or_default();
            let mut names = fields(l, d);
            names.truncate(d.width());
            !renamed(&cfs, &names).is_some_and(|v| v.is_empty())
        });
        Ok(Saved { part, cache, page_idx, location, def, items, named, renamed, aligned })
    }
    /// What a table already in place summarizes, to change it.
    pub fn read_pivot(&mut self, l: &Workbook, sheet: usize, k: usize) -> R<Definition> {
        self.saved(l, sheet, k)?.def
    }

    /// The code of a number format of the workbook.
    fn number_code(&mut self, id: u32) -> Option<String> {
        if id < 164 {
            return ooxml::format::builtin(id).map(String::from);
        }
        let book = self.workbook_part.clone();
        let part = self.package.relationships(&book).values().find(|r| r.kind == "styles")?.target.clone();
        let n = self.package.xml(&part).ok()?;
        let f = n.child("numFmts")?.all_items("numFmt").find(|f| f.num::<u32>("numFmtId") == Some(id))?.attr("formatCode").map(String::from);
        f
    }
    /// Writes the cells of the table at `anchor`, clearing whatever was in `before`. Returns its location without the filters.
    fn set_cells(&mut self, l: &mut Workbook, i: usize, anchor: (u32, u32), before: Option<(usize, Range)>, calc: &Calc, d: &Definition) -> R<Range> {
        let indent = before.map_or(1, |(k, _)| self.pivot_indent(&l.sheets[i].pivot_parts[k]));
        let (custom, before) = (before.map(|a| a.0), before.map(|a| a.1));
        let height = calc.page_idx + calc.height.max(1);
        let width = calc.width.max(1);
        if anchor.0 as u64 + height as u64 > MAX_ROWS as u64 || anchor.1 as u64 + width as u64 > MAX_COLS as u64 {
            return Err("La tabla dinámica no cabe ahí".into());
        }
        let all = Range { f0: anchor.0, c0: anchor.1, f1: anchor.0 + height - 1, c1: anchor.1 + width - 1 };
        let h = &l.sheets[i];
        let intersects = |a: &Range, b: &Range| a.f0 <= b.f1 && a.f1 >= b.f0 && a.c0 <= b.c1 && a.c1 >= b.c0;
        if i == d.sheet && intersects(&all, &d.origin) {
            return Err("La tabla dinámica no puede pisar sus datos de origen".into());
        }
        if h.pivots.iter().enumerate().any(|(j, r)| Some(j) != custom && intersects(r, &all)) {
            return Err("Ahí ya hay otra tabla dinámica".into());
        }
        if h.tables.iter().any(|t| intersects(&t.range, &all)) || h.merged.iter().any(|m| intersects(m, &all)) || h.arrays.iter().any(|a| intersects(&a.range, &all)) {
            return Err("Ahí hay una tabla o celdas combinadas: elige otro sitio".into());
        }
        let old = |f: u32, c: u32| before.is_some_and(|a| a.contains(f, c));
        if h.in_range(all).any(|(f, c)| c.kind != Kind::Blank && !old(f, c.col as u32)) {
            return Err("El sitio de la tabla dinámica no está vacío: elige otra celda".into());
        }
        // Styles: bold and the number format of each source field.
        let font = l.sheets[d.sheet].clone();
        let formats: HashMap<usize, String> = calc
            .cells
            .iter()
            .filter_map(|x| x.3.format)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|field| {
                let c = d.origin.c0 + field as u32;
                // The first one that has any: in a CSV «-12.5» has none and «1,354.57» has.
                (d.origin.f0 + 1..=d.origin.f1.min(d.origin.f0 + 200)).find_map(|f| {
                    let x = font.cell(f, c).filter(|x| x.kind == Kind::Num)?;
                    let k = l.styles.format(x.style).code();
                    (!k.eq_ignore_ascii_case("general") && !k.is_empty()).then(|| (field, k.to_string()))
                })
            })
            .collect();
        // Those that the values bring of their own.
        let numbers: BTreeSet<u32> = calc.cells.iter().filter_map(|x| x.3.number).collect();
        let numbers: HashMap<u32, String> = numbers.into_iter().filter_map(|n| Some((n, self.number_code(n)?))).collect();
        let mut styles: HashMap<Mark, u16> = HashMap::new();
        let mut v: BTreeMap<(u32, u32), (Content, u16)> = BTreeMap::new();
        if let Some(a) = before {
            for (f, c) in l.sheets[i].in_range(a).map(|(f, c)| (f, c.col as u32)).collect::<Vec<_>>() {
                v.insert((f, c), (Content::empty(), 0));
            }
        }
        for (f, c, x, m) in &calc.cells {
            let e = match styles.get(m) {
                Some(e) => *e,
                None => {
                    let mut e = 0;
                    if let Some(k) = m.format.and_then(|c| formats.get(&c)).or_else(|| numbers.get(&m.number?)) {
                        e = self.derive(l, e, &Restyle::Format(k.clone()))?;
                    }
                    if m.bold {
                        e = self.derive(l, e, &Restyle::Bold(true))?;
                    }
                    if let Some(n) = m.indent {
                        e = self.derive(l, e, &Restyle::HAlign(crate::HAlign::Left))?;
                        // As many as the table says for each level.
                        if n > 0 && indent > 0 {
                            e = self.derive(l, e, &Restyle::Indent((n as u32 * indent).min(250)))?;
                        }
                    }
                    styles.insert(*m, e);
                    e
                }
            };
            v.insert((anchor.0 + f, anchor.1 + c), (Content::from_value(x.clone()), e));
        }
        // The table's cells cannot be changed by hand: they are unlocked while being written.
        let h = Arc::make_mut(&mut l.sheets[i]);
        let saved_ones = std::mem::take(&mut h.pivots);
        // From now on its cells tell what they are of.
        h.pivot_layouts.retain(|p| !intersects(&p.range, &all) && !old(p.range.f1, p.range.c1));
        let r = self.untracked(|s| s.change_unrecorded(l, vec![(i, v.into_iter().map(|((f, c), (x, e))| (f, c, Some(x), Some(e))).collect())]));
        Arc::make_mut(&mut l.sheets[i]).pivots = saved_ones;
        r?;
        self.fit_pivot(l, i, all)?;
        Ok(Range { f0: all.f0 + calc.page_idx, ..all })
    }
    /// How far in each level of a compact table goes: the file says one less, and 127 for nothing.
    fn pivot_indent(&mut self, part: &str) -> u32 {
        match self.package.xml(part).ok().and_then(|t| t.num::<u32>("indent")) {
            Some(127) => 0,
            Some(n) => n.min(126) + 1,
            None => 1,
        }
    }
    /// Widens the columns of a pivot table to what they show, as Excel does: labels and totals too.
    pub(crate) fn fit_pivot(&mut self, l: &mut Workbook, i: usize, r: Range) -> R<()> {
        let mut widths: BTreeMap<u32, f32> = BTreeMap::new();
        let h = l.sheets[i].clone();
        for (f, x) in h.in_range(r).filter(|x| x.1.kind != Kind::Blank).take(MAX_FITTED) {
            let c = x.col as u32;
            let n = widths.entry(c).or_default();
            let t = l.visible(&h, f, c);
            *n = n.max(t.chars().count() as f32 * 7.).max(crate::reader::pixels(&t));
        }
        for (c, n) in widths {
            let w = (n + 14.).min(320.);
            // A hidden column stays so.
            if w > h.width.size(c) as f32 && h.width.size(c) > 0. {
                self.unrecorded(|s| s.width(l, i, c, c, w))?;
            }
        }
        Ok(())
    }

    /// Creates a pivot table. Returns the sheet and the cell where it ends up.
    pub fn create_pivot(&mut self, l: &mut Workbook, d: &Definition, target: Target) -> R<(usize, Range)> {
        if self.is_csv() {
            return Err("Guarda antes el CSV como Excel para hacer tablas dinámicas".into());
        }
        let mut d = d.clone();
        d.drop_lost_values();
        let d = &d;
        check(l, d)?;
        let calc = compute(l, d)?;
        let focus = match target {
            Target::NewSheet => (d.sheet + 1, Range::single(0, 0)),
            Target::Cell(h, f, c) => (h, Range::single(f, c)),
        };
        if let Target::Cell(h, ..) = target {
            crate::protection::allowed(l.sheets.get(h).ok_or("No existe esa hoja")?, crate::protection::Permission::PivotTables)?;
        }
        self.whole(l, focus, |s, l| {
            let (i, anchor) = match target {
                Target::NewSheet => (s.unrecorded(|s| s.add_sheet(l, d.sheet))?, (0, 0)),
                Target::Cell(h, f, c) => (h, (f, c)),
            };
            s.put_pivot(l, d, &calc, (i, anchor), &mut None)
        })
    }
    /// A table where there is none, with the cache of others of the same source if one is given.
    fn put_pivot(&mut self, l: &mut Workbook, d: &Definition, calc: &Calc, (i, anchor): (usize, (u32, u32)), cache: &mut Option<(String, u32)>) -> R<(usize, Range)> {
        let s = self;
        {
            let location = s.set_cells(l, i, anchor, None, calc, d)?;
            let base = crate::labels::label("TablaDinámica");
            let name = (1..).map(|n| format!("{base}{n}")).find(|n| !s.pivot_names().contains(n)).unwrap_or_default();
            let (cache, id) = match cache {
                Some(c) => c.clone(),
                None => cache.insert(s.new_cache(l, d, calc, d.table_name(l))?).clone(),
            };
            let part = free(&s.package, "xl/pivotTables/pivotTable");
            let x = table_xml(&name, id, d, &fields(l, d), &crate::pivot::titles(l, d), calc, location);
            let sheet = s.parts[i].clone();
            add_part(&mut s.package, &sheet, &part, x.into_bytes(), "pivotTable", &format!("{KIND}.pivotTable+xml")).map_err(err)?;
            relate(&mut s.package, &part, &cache, "pivotCacheDefinition")?;
            let style = s.pivot_style_made(l, &d.style)?;
            edit(&mut s.package, &part, |a| {
                crate::pivot_look::put(a, &style);
                table_root(&mut a.root, d);
                Ok(())
            })
            .map_err(err)?;
            s.tell_lines(&part, d, calc, None)?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.pivots.push(location);
            h.pivot_parts.push(part);
            h.pivot_looks.push(None);
            h.pivot_points.push(None);
            let k = h.pivots.len() - 1;
            s.paint_pivot(l, i, k);
            Ok((i, location))
        }
    }
    /// A sheet after the others with the same table for each value of one of its filters, up to
    /// [`MOST_PAGES`]. Returns the first one, how many there are and how many values were left out.
    pub fn filter_pages(&mut self, l: &mut Workbook, sheet: usize, k: usize, field: usize) -> R<(usize, usize, usize)> {
        let mut d = self.read_pivot(l, sheet, k)?;
        if !d.filters.contains(&field) {
            return Err("Ese campo no filtra la tabla dinámica".into());
        }
        d.drop_lost_values();
        check(l, &d)?;
        let all = crate::pivot::all_items(l, &d, field);
        // Groups without data have no page.
        let pages = crate::pivot::items(l, &d, field);
        let left = pages.len().saturating_sub(MOST_PAGES);
        let last = sheet.max(d.sheet);
        d.between.remove(&field);
        let made = self.whole(l, (last + 1, Range::single(0, 0)), |s, l| {
            let mut cache = None;
            let mut n = 0;
            for x in pages.iter().take(MOST_PAGES) {
                let key = x.key();
                d.hidden.insert(field, all.iter().map(Item::key).filter(|y| *y != key).collect());
                let calc = compute(l, &d)?;
                let name = s.free_name_of(l, page_names(&d.item_text(field, x)));
                let i = s.unrecorded(|s| s.add_named_sheet(l, last + n, name))?;
                s.put_pivot(l, &d, &calc, (i, (0, 0)), &mut cache)?;
                n += 1;
            }
            Ok(n)
        })?;
        Ok((last + 1, made, left))
    }
    /// Names of all the pivot tables of the workbook.
    fn pivot_names(&mut self) -> BTreeSet<String> {
        let parts: Vec<String> = self.package.names().filter(|n| n.starts_with("xl/pivottables/") && n.ends_with(".xml")).map(String::from).collect();
        parts.iter().filter_map(|p| self.package.xml(p).ok()?.attr("name").map(String::from)).collect()
    }
    /// New cache with its entry in the workbook. Returns its part and its number.
    fn new_cache(&mut self, l: &Workbook, d: &Definition, calc: &Calc, named: Option<&str>) -> R<(String, u32)> {
        let workbook = self.workbook_part.clone();
        let part = free(&self.package, "xl/pivotCache/pivotCacheDefinition");
        let records = free(&self.package, "xl/pivotCache/pivotCacheRecords");
        let w = self.package.xml(&workbook).map_err(err)?;
        let id = ooxml::parts::free_number(w.child("pivotCaches").iter().flat_map(|p| p.all_items("pivotCache")).filter_map(|c| c.num::<u32>("cacheId")).map(i64::from), 1, i32::MAX as i64) as u32;
        add_part(&mut self.package, &workbook, &part, Vec::new(), "pivotCacheDefinition", &format!("{KIND}.pivotCacheDefinition+xml")).map_err(err)?;
        let rid = self.package.relationships(&workbook).iter().find(|(_, r)| r.target.eq_ignore_ascii_case(&part)).map(|(k, _)| k.clone()).unwrap_or_default();
        let rr = add_part(&mut self.package, &part, &records, format!("{HEADER}<pivotCacheRecords xmlns=\"{M}\" xmlns:r=\"{RNS}\" count=\"0\"/>").into_bytes(), "pivotCacheRecords", &format!("{KIND}.pivotCacheRecords+xml")).map_err(err)?;
        self.package.set(&part, xml_cache(l, d, calc, &rr, named)?.into_bytes());
        edit(&mut self.package, &workbook, |a| {
            let pre = a.root.prefix().to_string();
            let n = |x: &str| if pre.is_empty() { x.to_string() } else { format!("{pre}:{x}") };
            if a.root.child("pivotCaches").is_none() {
                let e = a.new(&n("pivotCaches"));
                insert(&mut a.root, e, WORKBOOK);
            }
            let r = a.root.namespace(RNS);
            let mut e = a.new(&n("pivotCache"));
            e.set_attr("cacheId", &id.to_string());
            match r {
                Some(r) => e.set_attr(&format!("{r}:id"), &rid),
                None => {
                    e.set_attr("xmlns:r", RNS);
                    e.set_attr("r:id", &rid);
                }
            }
            if let Some(p) = a.root.child_mut("pivotCaches") {
                p.children.push(Child::E(e));
            }
            Ok(())
        })
        .map_err(err)?;
        Ok((part, id))
    }

    /// Computes all the tables of the workbook again, as Refresh All does. The ones that cannot be are left as they were.
    pub fn refresh_pivots(&mut self, l: &mut Workbook) -> PivotsAgain {
        let mut r = PivotsAgain::default();
        for i in 0..l.sheets.len() {
            for k in 0..l.sheets[i].pivots.len() {
                r.below |= self.read_pivot(l, i, k).is_ok_and(|d| d.rows_below(l) > 0);
                match self.refresh_pivot(l, i, k) {
                    Ok(()) => r.done += 1,
                    Err(e) => r.failed = r.failed.take().or(Some(e)),
                }
            }
        }
        r
    }
    /// Computes the table again from its source.
    pub fn refresh_pivot(&mut self, l: &mut Workbook, sheet: usize, k: usize) -> R<()> {
        crate::protection::allowed(l.sheets.get(sheet).ok_or("No existe esa hoja")?, crate::protection::Permission::PivotTables)?;
        let g = self.saved(l, sheet, k)?;
        let d = g.def.clone()?;
        if g.renamed || !self.sliced(l, &g.part, &d).is_empty() {
            return self.write_pivot(l, sheet, k, &d, &[]).map(|_| ());
        }
        check(l, &d)?;
        let calc = compute(l, &d)?;
        // What each row is of has to be in the file, which lacks the items that are new.
        let new = |f: &usize| g.items.get(f).zip(calc.items.get(f)).is_none_or(|(was, now)| {
            let was = places(was);
            now.iter().any(|x| !was.contains_key(x.key().as_str()))
        });
        if d.shaped() && d.rows.iter().chain(&d.columns).any(new) {
            return self.write_pivot(l, sheet, k, &d, &[]).map(|_| ());
        }
        let before = Range { f0: g.location.f0.saturating_sub(g.page_idx), ..g.location };
        self.whole(l, (sheet, g.location), |s, l| {
            let location = s.set_cells(l, sheet, (before.f0, before.c0), Some((k, before)), &calc, &d)?;
            edit(&mut s.package, &g.part, |a| {
                if let Some(x) = a.root.child_mut("location") {
                    locate(x, location, &calc);
                }
                Ok(())
            })
            .map_err(err)?;
            s.tell_lines(&g.part, &d, &calc, Some(&g.items))?;
            edit(&mut s.package, &g.cache, |a| {
                a.root.set_attr("refreshOnLoad", "1");
                Ok(())
            })
            .map_err(err)?;
            Arc::make_mut(&mut l.sheets[sheet]).pivots[k] = location;
            s.paint_pivot(l, sheet, k);
            s.follow_pivot(l, sheet, k)
        })
    }
    /// How a table is painted, when what it has changed.
    fn paint_pivot(&mut self, l: &mut Workbook, i: usize, k: usize) {
        let (part, at) = (l.sheets[i].pivot_parts[k].clone(), l.sheets[i].pivots[k]);
        let Ok(t) = self.package.xml(&part) else { return };
        let layout = crate::pivot_layout::read(&mut self.package, &part, &t, at, None);
        let h = Arc::make_mut(&mut l.sheets[i]);
        h.pivot_layouts.extend(layout.map(Arc::new));
        h.pivot_points[k] = crate::pivot_points::Points::read(&t, at).map(Arc::new);
        self.look_again(l, i, k);
    }
    /// The same with only its style.
    pub(crate) fn look_again(&mut self, l: &mut Workbook, i: usize, k: usize) {
        let (part, at) = (l.sheets[i].pivot_parts[k].clone(), l.sheets[i].pivots[k]);
        let Ok(t) = self.package.xml(&part) else { return };
        let look = crate::pivot_styles::PivotLook::read(&t, at, &l.styles);
        Arc::make_mut(&mut l.sheets[i]).pivot_looks[k] = look.map(Arc::new);
    }
    /// Leaves in the file what each row and column of a table is of. `items` are those of its
    /// cache, if they are not the ones computed.
    fn tell_lines(&mut self, part: &str, d: &Definition, calc: &Calc, items: Option<&Shared>) -> R<()> {
        let mut at: HashMap<usize, Vec<Option<usize>>> = HashMap::new();
        for f in d.rows.iter().chain(&d.columns) {
            if let Some((now, all)) = calc.items.get(f).zip(items.and_then(|c| c.get(f))) {
                let all = places(all);
                at.insert(*f, now.iter().map(|x| all.get(x.key().as_str()).copied()).collect());
            }
        }
        let place = |f: usize, k: u32| at.get(&f).map_or(Some(k as usize), |v| v.get(k as usize).copied().flatten());
        edit(&mut self.package, part, |a| {
            crate::pivot::put_lines(a, d, calc, &place, ORDER);
            Ok(())
        })
        .map_err(err)
    }
    /// Changes the fields of a table already in place.
    /// Returns what could not be kept, to be said.
    pub fn change_pivot(&mut self, l: &mut Workbook, sheet: usize, k: usize, d: &Definition) -> R<Vec<&'static str>> {
        self.write_pivot(l, sheet, k, d, &[])
    }
    /// The same, with the items of the fields that have a slicer, or are going to (`extra`), also
    /// when they are on no axis. Then the cache stays as it was, which other tables, slicers and
    /// formats of this one count its items by their place, and gets only the items it lacked.
    pub(crate) fn write_pivot(&mut self, l: &mut Workbook, sheet: usize, k: usize, d: &Definition, extra: &[usize]) -> R<Vec<&'static str>> {
        crate::protection::allowed(l.sheets.get(sheet).ok_or("No existe esa hoja")?, crate::protection::Permission::PivotTables)?;
        let g = self.saved(l, sheet, k)?;
        let mut d = d.clone();
        d.drop_lost_values();
        let d = &d;
        check(l, d)?;
        let mut calc = compute(l, d)?;
        let mut sliced = self.sliced(l, &g.part, d);
        sliced.extend(extra);
        // The slicers and their fields go by the name in the cache.
        if g.renamed && !sliced.is_empty() {
            return Err("Esta tabla dinámica no coincide con los títulos de su origen: no se puede rehacer aquí".into());
        }
        for c in &sliced {
            if !calc.raw.contains_key(c) {
                calc.items.entry(*c).or_insert_with(|| crate::pivot::items(l, d, *c));
            }
        }
        let before = Range { f0: g.location.f0.saturating_sub(g.page_idx), ..g.location };
        // Another table with the same cache needs it as it is.
        let others: Vec<String> = l.sheets.iter().flat_map(|h| h.pivot_parts.clone()).filter(|p| *p != g.part && self.package.relationships(p).values().any(|r| r.target.eq_ignore_ascii_case(&g.cache))).collect();
        let shared = !others.is_empty();
        // The groups are of the cache: with others the table needs one of its own.
        let none = (BTreeMap::new(), vec![]);
        let regrouped = (&d.grouped, &d.extra) != g.def.as_ref().map_or((&none.0, &none.1), |o| (&o.grouped, &o.extra));
        self.keep_slicers(l, &g, d, shared && regrouped)?;
        let named = if g.def.as_ref().is_ok_and(|o| (o.sheet, o.origin) == (d.sheet, d.origin)) { g.named.clone() } else { d.table_name(l).map(String::from) };
        self.whole(l, (sheet, g.location), |s, l| {
            let location = s.set_cells(l, sheet, (before.f0, before.c0), Some((k, before)), &calc, d)?;
            let (names, titles) = (fields(l, d), crate::pivot::titles(l, d));
            let (mut counted, mut lost) = (None, 0);
            if !sliced.is_empty() && !(shared && regrouped) {
                let was = s.group_lists(&g.cache, d);
                let now = s.extend_cache(l, &g.cache, d, &calc, &s.timed(l, &g.part, d))?;
                for p in &others {
                    s.move_groups(p, &was, &now)?;
                }
                counted = Some(now);
            } else if shared {
                let (c, id) = s.new_cache(l, d, &calc, named.as_deref())?;
                edit(&mut s.package, &g.part, |a| {
                    a.root.set_attr("cacheId", &id.to_string());
                    Ok(())
                })
                .map_err(err)?;
                edit(&mut s.package, &ooxml::parts::rels_path(&g.part), |a| {
                    for e in a.root.elems_mut() {
                        if e.attr("Type").is_some_and(|t| t.ends_with("/pivotCacheDefinition")) {
                            e.set_attr("Target", &format!("/{c}"));
                        }
                    }
                    Ok(())
                })
                .map_err(err)?;
                if !sliced.is_empty() {
                    counted = Some(s.extend_cache(l, &c, d, &calc, &s.timed(l, &g.part, d))?);
                }
            } else {
                // The previous one is rebuilt, and its records are left empty.
                let old = s.package.relationships(&g.cache).into_iter().find(|r| r.1.kind == "pivotCacheRecords");
                let rid = match old {
                    Some((id, r)) => {
                        s.package.set(&r.target, format!("{HEADER}<pivotCacheRecords xmlns=\"{M}\" xmlns:r=\"{RNS}\" count=\"0\"/>").into_bytes());
                        id
                    }
                    None => {
                        let p = free(&s.package, "xl/pivotCache/pivotCacheRecords");
                        add_part(&mut s.package, &g.cache, &p, format!("{HEADER}<pivotCacheRecords xmlns=\"{M}\" xmlns:r=\"{RNS}\" count=\"0\"/>").into_bytes(), "pivotCacheRecords", &format!("{KIND}.pivotCacheRecords+xml")).map_err(err)?
                    }
                };
                s.package.set(&g.cache, xml_cache(l, d, &calc, &rid, named.as_deref())?.into_bytes());
            }
            let style = s.pivot_style_made(l, &d.style)?;
            edit(&mut s.package, &g.part, |a| {
                crate::pivot_look::put(a, &style);
                let pre = a.root.prefix().to_string();
                let same = |o: &Definition| !regrouped && (&o.rows, &o.columns, &o.filters, &o.values, &o.collapsed, &o.order, &o.top) == (&d.rows, &d.columns, &d.filters, &d.values, &d.collapsed, &d.order, &d.top) && (&o.names, &o.item_names, (&o.by_hand, o.lists, &o.by_letters), &o.subtotals, o.on_rows, o.position, o.values_shape) == (&d.names, &d.item_names, (&d.by_hand, d.lists, &d.by_letters), &d.subtotals, d.on_rows, d.position, d.values_shape) && (o.total_rows, o.total_columns, &o.form, &o.forms, &o.captions) == (d.total_rows, d.total_columns, &d.form, &d.forms, &d.captions);
                if let Some(c) = counted.as_ref().filter(|_| g.def.as_ref().is_ok_and(same)) {
                    hide_items(a, d, &calc, c);
                    if let Some(x) = a.root.child_mut("location") {
                        locate(x, location, &calc);
                    }
                    return Ok(());
                }
                if g.aligned {
                    lost = usize::from(["formats", "conditionalFormats"].iter().any(|n| a.root.child(n).is_some()));
                }
                let kept = g.def.as_ref().ok().filter(|_| !g.aligned).map(|was| (was, crate::pivot_kept::before(a, &|f, k| g.items.get(&f)?.get(k).cloned())));
                for n in ["pivotFields", "rowFields", "rowItems", "colFields", "colItems", "pageFields", "dataFields", "formats", "conditionalFormats", "chartFormats", "filters"] {
                    while a.root.remove(n) {}
                }
                let x = xml_fields(d, &names, &titles, &calc, counted.as_ref()) + &crate::pivot::filters_xml(d);
                let x = if pre.is_empty() { x } else { with_prefix(&x, &pre) };
                let e = a.from_text(&format!("<r xmlns=\"{M}\">{x}</r>"));
                for h in e.children {
                    if let Child::E(h) = h {
                        insert(&mut a.root, h, ORDER);
                    }
                }
                table_root(&mut a.root, d);
                if let Some((was, kept)) = kept {
                    let key = |f: usize, k: usize| match counted.as_ref().and_then(|c| c.get(&f)) {
                        Some(c) => c.get(k).cloned(),
                        None => calc.items.get(&f)?.get(k).map(Item::key),
                    };
                    lost = kept.put(a, was, d, &key, ORDER);
                }
                if let Some(x) = a.root.child_mut("location") {
                    locate(x, location, &calc);
                }
                Ok(())
            })
            .map_err(err)?;
            s.tell_lines(&g.part, d, &calc, counted.as_ref())?;
            Arc::make_mut(&mut l.sheets[sheet]).pivots[k] = location;
            s.paint_pivot(l, sheet, k);
            s.sync_spans(l, &g.part, d)?;
            s.sync_slicers(l, sheet, k, d)?;
            s.follow_pivot(l, sheet, k)?;
            Ok(if lost > 0 { vec!["Algunos formatos de la tabla dinámica eran de campos que ya no están donde estaban, y se han quitado"] } else { vec![] })
        })
    }
    /// A slicer of a field that is going to stop being there, or that would have to filter tables
    /// that no longer share their fields, stops the change.
    fn keep_slicers(&self, l: &Workbook, g: &Saved, d: &Definition, apart: bool) -> R<()> {
        let Ok(old) = &g.def else { return Ok(()) };
        let names = fields(l, d);
        for o in l.sheets.iter().flat_map(|h| &h.objects) {
            let crate::Content::Slicer(s) = &o.content else { continue };
            let crate::slicers::Source::Pivot { parts, field, .. } = &s.source else { continue };
            if !parts.contains(&g.part) {
                continue;
            }
            if apart && parts.len() > 1 {
                return Err("Una segmentación filtra esta tabla dinámica y otras a la vez: quítala antes de cambiar los grupos".into());
            }
            let lower = field.trim().to_lowercase();
            if old.extra.iter().any(|x| x.name.to_lowercase() == lower) && !names.iter().any(|n| n.to_lowercase() == lower) {
                return Err("Una segmentación usa un campo de grupos que ya no estaría: quítala antes".into());
            }
        }
        Ok(())
    }
    /// The items, by their keys, of the fields in groups as a cache has them.
    fn group_lists(&mut self, cache: &str, d: &Definition) -> Shared {
        let Ok(c) = self.package.xml(cache) else { return Shared::new() };
        let all = c.child("cacheFields").into_iter().flat_map(|x| x.all_items("cacheField")).enumerate();
        all.filter(|(f, _)| d.by(*f).is_some()).filter_map(|(f, x)| Some((f, x.child("fieldGroup")?.child("groupItems")?.children.iter().map(|x| item_cache(x).key()).collect()))).collect()
    }
    /// The groups of a cache are no longer in the place they were: another table that uses it
    /// counts them again.
    fn move_groups(&mut self, part: &str, was: &Shared, now: &Shared) -> R<()> {
        let moved: Vec<(usize, &Vec<String>, &Vec<String>)> = was.iter().filter_map(|(f, a)| Some((*f, a, now.get(f)?))).filter(|x| x.1 != x.2).collect();
        if moved.is_empty() {
            return Ok(());
        }
        edit(&mut self.package, part, |a| {
            for (f, was, now) in &moved {
                let place = places(now);
                let Some(list) = a.root.child_mut("pivotFields").and_then(|x| x.elems_mut().filter(|e| e.is("pivotField")).nth(*f)).and_then(|e| e.child_mut("items")) else { continue };
                let mut left: BTreeSet<usize> = (0..now.len()).collect();
                let mut model = None;
                list.children.retain_mut(|x| {
                    let Child::E(e) = x else { return true };
                    let Some(k) = e.attr("x").and_then(|k| k.parse::<usize>().ok()) else { return true };
                    let to = was.get(k).and_then(|k| place.get(k.as_str())).copied().filter(|k| left.remove(k));
                    if let Some(k) = to {
                        e.set_attr("x", &k.to_string());
                        model.get_or_insert_with(|| e.clone());
                    }
                    to.is_some()
                });
                if let Some(mut e) = model {
                    e.remove_attr("h");
                    e.remove_attr("sd");
                    let end = list.children.iter().position(|x| matches!(x, Child::E(x) if x.attr("t").is_some_and(|t| t != "data"))).unwrap_or(list.children.len());
                    let fresh = left.iter().map(|k| {
                        let mut e = e.clone();
                        e.set_attr("x", &k.to_string());
                        Child::E(e)
                    });
                    list.children.splice(end..end, fresh.collect::<Vec<_>>());
                }
                let n = list.elems().count();
                list.set_attr("count", &n.to_string());
            }
            Ok(())
        })
        .map_err(err)
    }
    /// What a table summarizes, and where it starts with its filters.
    pub(crate) fn pivot_and_corner(&mut self, l: &Workbook, sheet: usize, k: usize) -> R<(Definition, (u32, u32))> {
        let g = self.saved(l, sheet, k)?;
        Ok((g.def?, (g.location.f0.saturating_sub(g.page_idx), g.location.c0)))
    }
    /// Collapses or expands the item in that cell.
    pub fn toggle_pivot_item(&mut self, l: &mut Workbook, sheet: usize, f: u32, c: u32) -> R<()> {
        crate::protection::allowed(l.sheets.get(sheet).ok_or("No existe esa hoja")?, crate::protection::Permission::PivotTables)?;
        let k = Self::pivot_at(l, sheet, f, c).ok_or("Ahí no hay ninguna tabla dinámica")?;
        let g = self.saved(l, sheet, k)?;
        let mut d = g.def.clone()?;
        let calc = compute(l, &d)?;
        let corner = (g.location.f0 - g.page_idx, g.location.c0);
        let (field, key) = calc.labels.get(&(f - corner.0, c - corner.1)).cloned().ok_or("Elige un elemento de las filas o de las columnas")?;
        let last = d.rows.last() == Some(&field) || d.columns.last() == Some(&field);
        if last && !d.collapsed.get(&field).is_some_and(|s| s.contains(&key)) {
            return Err("Ese elemento no tiene más detalle".into());
        }
        let s = d.collapsed.entry(field).or_default();
        if !s.remove(&key) {
            s.insert(key);
        }
        self.change_pivot(l, sheet, k, &d).map(|_| ())
    }
    /// Gives a name to what that cell of a table names: a field, an item, a value, or a title. Nothing
    /// if it is not one of those.
    pub(crate) fn rename_in_pivot(&mut self, l: &mut Workbook, sheet: usize, f: u32, c: u32, name: &str) -> Option<R<()>> {
        let h = l.sheets.get(sheet)?;
        // The filters are above.
        let k = h.pivots.iter().position(|r| r.contains(f, c) || c == r.c0 && f < r.f0 && r.f0 - f <= crate::pivot::MAX_FIELDS)?;
        let g = self.saved(l, sheet, k).ok()?;
        let mut d = g.def.ok()?;
        let at = (f.checked_sub(g.location.f0.saturating_sub(g.page_idx))?, c.checked_sub(g.location.c0)?);
        let calc = compute(l, &d).ok()?;
        let done = if let Some(what) = calc.texts.get(&at) {
            d.rename(&fields(l, &d), &crate::pivot::titles(l, &d), what, name)
        } else {
            let (field, key) = calc.labels.get(&at)?;
            d.rename_item(*field, &calc.items[field], key, name)
        };
        Some(done.and_then(|_| self.change_pivot(l, sheet, k, &d)).map(|_| ()))
    }
    /// The field that a cell of a table is of: one of its items, or its title.
    pub fn pivot_field_at(&mut self, l: &Workbook, sheet: usize, f: u32, c: u32) -> R<Option<usize>> {
        let k = Self::pivot_at(l, sheet, f, c).ok_or("Ahí no hay ninguna tabla dinámica")?;
        let g = self.saved(l, sheet, k)?;
        let d = g.def.clone()?;
        let calc = compute(l, &d)?;
        let corner = (g.location.f0.saturating_sub(g.page_idx), g.location.c0);
        if let Some(x) = f.checked_sub(corner.0).zip(c.checked_sub(corner.1)).and_then(|p| calc.labels.get(&p)) {
            return Ok(Some(x.0));
        }
        let text = l.visible(&l.sheets[sheet], f, c).to_string();
        let names = crate::pivot::shown_fields(l, &d);
        let field = d.on_axes().find(|x| names.get(*x).is_some_and(|n| !n.is_empty() && *n == text));
        Ok(field)
    }
    /// Removes the table and what it wrote.
    pub fn remove_pivot(&mut self, l: &mut Workbook, sheet: usize, k: usize) -> R<()> {
        crate::protection::allowed(l.sheets.get(sheet).ok_or("No existe esa hoja")?, crate::protection::Permission::PivotTables)?;
        let g = self.saved(l, sheet, k)?;
        let all = Range { f0: g.location.f0.saturating_sub(g.page_idx), ..g.location };
        let shared = l.sheets.iter().flat_map(|h| h.pivot_parts.clone()).filter(|p| *p != g.part).any(|p| self.package.relationships(&p).values().any(|r| r.target.eq_ignore_ascii_case(&g.cache)));
        self.whole(l, (sheet, Range::single(all.f0, all.c0)), |s, l| {
            let name = s.package.xml(&g.part).ok().and_then(|n| n.attr("name").map(String::from)).unwrap_or_default();
            s.leave_pivot(l, &g.part, &name)?;
            let h = Arc::make_mut(&mut l.sheets[sheet]);
            h.pivots.remove(k);
            h.pivot_parts.remove(k);
            h.pivot_looks.remove(k);
            h.pivot_points.remove(k);
            let v: Vec<(u32, u32, Option<Content>, Option<u16>)> = l.sheets[sheet].in_range(all).map(|(f, c)| (f, c.col as u32, Some(Content::empty()), Some(0))).collect();
            s.untracked(|s| s.change_unrecorded(l, vec![(sheet, v)]))?;
            let sheet_part = s.parts[sheet].clone();
            remove_part(&mut s.package, &sheet_part, &g.part).map_err(err)?;
            let rels = ooxml::parts::rels_path(&g.part);
            if s.package.exists(&rels) {
                s.package.delete(&rels);
            }
            if !shared {
                if let Some((_, r)) = s.package.relationships(&g.cache).into_iter().find(|r| r.1.kind == "pivotCacheRecords") {
                    remove_part(&mut s.package, &g.cache, &r.target).map_err(err)?;
                }
                let workbook = s.workbook_part.clone();
                let rid = s.package.relationships(&workbook).into_iter().find(|r| r.1.target.eq_ignore_ascii_case(&g.cache)).map(|r| r.0);
                remove_part(&mut s.package, &workbook, &g.cache).map_err(err)?;
                let rels = ooxml::parts::rels_path(&g.cache);
                if s.package.exists(&rels) {
                    s.package.delete(&rels);
                }
                edit(&mut s.package, &workbook, |a| {
                    if let Some(p) = a.root.child_mut("pivotCaches") {
                        p.children.retain(|h| !matches!(h, Child::E(e) if rid.is_some() && e.attr("id") == rid));
                    }
                    if a.root.child("pivotCaches").is_some_and(|p| p.elems().next().is_none()) {
                        a.root.remove("pivotCaches");
                    }
                    Ok(())
                })
                .map_err(err)?;
            }
            Ok(())
        })
    }
}

/// That the source has headers and data.
fn check(l: &Workbook, d: &Definition) -> R<()> {
    if d.sheet >= l.sheets.len() {
        return Err("La hoja de origen ya no existe".into());
    }
    let o = d.origin;
    if o.f1 <= o.f0 {
        return Err("El origen necesita una fila de títulos y al menos una de datos".into());
    }
    if o.c1 - o.c0 + 1 > crate::pivot::MAX_FIELDS {
        return Err("El origen tiene demasiadas columnas".into());
    }
    let n = fields(l, d);
    let mut seen = BTreeSet::new();
    for t in &n {
        if t.is_empty() || !seen.insert(t.to_lowercase()) {
            return Err("Cada columna del origen necesita un título distinto en su primera fila".into());
        }
    }
    if !d.sound() {
        return Err("Los grupos de un campo no se entienden".into());
    }
    if d.rows.is_empty() && d.columns.is_empty() && d.values.is_empty() {
        return Err("Pon al menos un campo en filas, columnas o valores".into());
    }
    Ok(())
}

/// First free part with that prefix.
fn free(q: &ooxml::Package, base: &str) -> String {
    (1..).map(|i| format!("{base}{i}.xml")).find(|p| !q.exists(p)).unwrap_or_default()
}
/// Relationship from one part to another that already exists.
fn relate(q: &mut ooxml::Package, from: &str, a: &str, kind: &str) -> R<String> {
    let r = ooxml::parts::rels_path(from);
    if !q.exists(&r) {
        q.set(&r, format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>").into_bytes());
    }
    edit(q, &r, |x| {
        let used = ooxml::parts::used_ids(&x.root);
        let id = (1..).map(|i| format!("rId{i}")).find(|i| !used.contains(i)).unwrap_or_default();
        let pre = x.root.prefix().to_string();
        let mut e = x.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
        e.set_attr("Id", &id);
        e.set_attr("Type", &format!("{RNS}/{kind}"));
        e.set_attr("Target", &format!("/{a}"));
        x.root.children.push(Child::E(e));
        Ok(id)
    })
    .map_err(err)
}

fn locate(x: &mut ooxml::tree::Elem, u: Range, calc: &Calc) {
    x.set_attr("ref", &u.a1());
    x.set_attr("firstHeaderRow", &calc.header.0.to_string());
    x.set_attr("firstDataRow", &calc.header.1.to_string());
    x.set_attr("firstDataCol", &calc.header.2.to_string());
    x.remove_attr("rowPageCount");
    x.remove_attr("colPageCount");
    if calc.page_idx > 0 {
        x.set_attr("rowPageCount", &(calc.page_idx - 1).to_string());
        x.set_attr("colPageCount", "1");
    }
}
/// Table attributes that depend on the definition.
fn table_root(e: &mut ooxml::tree::Elem, d: &Definition) {
    for (k, on) in [("rowGrandTotals", d.total_rows), ("colGrandTotals", d.total_columns)] {
        if on {
            e.remove_attr(k);
        } else {
            e.set_attr(k, "0");
        }
    }
    crate::pivot::root_attrs(e, d);
    e.set_attr("dataCaption", &e.attr("dataCaption").unwrap_or_else(|| crate::labels::label("Valores").into()));
}
/// Puts a prefix on the tags of a piece of XML made here.
fn with_prefix(x: &str, pre: &str) -> String {
    // But not on those that have their own.
    x.replace("</x14:", "\u{2}").replace("<x14:", "\u{3}").replace("</", "\u{1}").replace('<', &format!("<{pre}:")).replace('\u{1}', &format!("</{pre}:")).replace('\u{2}', "</x14:").replace('\u{3}', "<x14:")
}

/// The same with its namespace, to read it by itself.
pub(crate) fn in_main(x: &str, pre: &str) -> String {
    let p = pre.trim_end_matches(':');
    if p.is_empty() {
        return x.replacen("<fieldGroup", &format!("<fieldGroup xmlns=\"{M}\""), 1);
    }
    with_prefix(x, p).replacen(":fieldGroup", &format!(":fieldGroup xmlns:{p}=\"{M}\""), 1)
}

/// Where each item is in the cache.
fn places(keys: &[String]) -> HashMap<&str, usize> {
    keys.iter().enumerate().rev().map(|(k, x)| (x.as_str(), k)).collect()
}
/// Hides and shows the items of a table whose fields stay where they were.
fn hide_items(a: &mut Tree, d: &Definition, calc: &Calc, counted: &Shared) {
    let pre = match a.root.prefix() {
        "" => String::new(),
        p => format!("{p}:"),
    };
    let blank = a.new(&format!("{pre}item"));
    let list = a.new(&format!("{pre}items"));
    let Some(all) = a.root.child_mut("pivotFields") else { return };
    for (i, e) in all.elems_mut().filter(|e| e.is("pivotField")).enumerate() {
        let (Some(items), Some(keys)) = (calc.items.get(&i), counted.get(&i)) else { continue };
        let hidden = |k: &str| d.hidden.get(&i).is_some_and(|h| h.contains(k));
        if e.child("items").is_none() {
            let mut list = list.clone();
            if !matches!(e.attr("defaultSubtotal").as_deref(), Some("0" | "false")) {
                let mut x = blank.clone();
                x.set_attr("t", "default");
                list.children.push(Child::E(x));
            }
            e.children.insert(0, Child::E(list));
        }
        if e.attr("axis").as_deref() == Some("axisPage") {
            e.set_attr("multipleItemSelectionAllowed", "1");
        }
        let e_descending = e.attr("sortType").as_deref() == Some("descending");
        let Some(list) = e.child_mut("items") else { continue };
        if d.by(i).is_some() {
            // The groups may be others: all of them are written again, in their order.
            let folded = |k: &str| d.collapsed.get(&i).is_some_and(|h| h.contains(k));
            list.children.retain(|x| matches!(x, Child::E(x) if x.attr("t").is_some_and(|t| t != "data")));
            let all = keys.iter().enumerate().map(|(k, key)| {
                let mut e = blank.clone();
                e.set_attr("x", &k.to_string());
                if hidden(key) {
                    e.set_attr("h", "1");
                }
                if folded(key) {
                    e.set_attr("sd", "0");
                }
                Child::E(e)
            });
            list.children.splice(0..0, all.collect::<Vec<_>>());
            let n = list.elems().count();
            list.set_attr("count", &n.to_string());
            continue;
        }
        let mut seen = BTreeSet::new();
        for x in list.elems_mut() {
            let Some(k) = x.attr("x").and_then(|k| k.parse::<usize>().ok()) else { continue };
            seen.insert(k);
            match keys.get(k) {
                Some(k) if hidden(k) => x.set_attr("h", "1"),
                _ => x.remove_attr("h"),
            }
        }
        let place = places(keys);
        let end = list.children.iter().position(|x| matches!(x, Child::E(x) if x.attr("t").is_some_and(|t| t != "data"))).unwrap_or(list.children.len());
        let own: Vec<String> = items.iter().map(Item::key).collect();
        let fresh: Vec<(usize, Child)> = items
            .iter()
            .enumerate()
            .filter_map(|(n, x)| {
                let key = x.key();
                let k = *place.get(key.as_str())?;
                seen.insert(k).then(|| {
                    let mut e = blank.clone();
                    e.set_attr("x", &k.to_string());
                    if hidden(&key) {
                        e.set_attr("h", "1");
                    }
                    (n, Child::E(e))
                })
            })
            .collect();
        if d.by_hand.contains_key(&i) {
            list.children.splice(end..end, fresh.into_iter().map(|x| x.1));
        } else {
            // Without an order of their own, each one goes where it would.
            let at: HashMap<&str, usize> = own.iter().enumerate().map(|(n, k)| (k.as_str(), n)).collect();
            let back = e_descending;
            for (n, x) in fresh {
                let after = |x: &Child| matches!(x, Child::E(x) if x.attr("t").is_some_and(|t| t != "data") || x.attr("x").and_then(|k| at.get(keys.get(k.parse::<usize>().ok()?)?.as_str())).is_some_and(|m| (*m > n) != back));
                let to = list.children.iter().position(after).unwrap_or(list.children.len());
                list.children.insert(to, x);
            }
        }
        let n = list.elems().count();
        list.set_attr("count", &n.to_string());
    }
    // Several can be chosen now: none of them is the one of the filter.
    if let Some(p) = a.root.child_mut("pageFields") {
        for e in p.elems_mut() {
            if e.attr("fld").and_then(|f| f.parse::<usize>().ok()).is_some_and(|f| counted.contains_key(&f)) {
                e.remove_attr("item");
            }
        }
    }
}

/// Fields, axes and values of the table, in XML.
fn xml_fields(d: &Definition, names: &[String], titles: &[String], calc: &Calc, counted: Option<&Shared>) -> String {
    let mut o = String::new();
    let _ = write!(o, "<pivotFields count=\"{}\">", names.len());
    for (i, _) in names.iter().enumerate() {
        let axis = if d.rows.contains(&i) {
            Some("axisRow")
        } else if d.columns.contains(&i) {
            Some("axisCol")
        } else if d.filters.contains(&i) {
            Some("axisPage")
        } else {
            None
        };
        o.push_str("<pivotField");
        if let Some(n) = d.names.get(&i) {
            let _ = write!(o, " name=\"{}\"", escape(n));
        }
        if let Some(e) = axis {
            let _ = write!(o, " axis=\"{e}\"");
        }
        if d.values.iter().any(|v| v.field == i) {
            o.push_str(" dataField=\"1\"");
        }
        let form = d.form_of(i);
        o.push_str(&crate::pivot::field_attrs(form));
        o.push_str(" showAll=\"0\"");
        if d.calculated(i).is_some() {
            o.push_str(" dragToRow=\"0\" dragToCol=\"0\" dragToPage=\"0\" defaultSubtotal=\"0\"/>");
            continue;
        }
        if axis == Some("axisPage") {
            o.push_str(" multipleItemSelectionAllowed=\"1\"");
        }
        let sorted = matches!(axis, Some("axisRow" | "axisCol"));
        if sorted {
            o.push_str(crate::pivot::sort_attrs(d, i));
        }
        let items = calc.items.get(&i).filter(|_| axis.is_some() || counted.is_some() || d.hidden.get(&i).is_some_and(|h| !h.is_empty()) || d.item_names.contains_key(&i));
        let sub = form.subtotal && axis != Some("axisPage");
        let own = d.subtotals.get(&i).filter(|_| sub && sorted).map_or(&[][..], |v| v);
        if (items.is_some() || axis.is_none()) && (!sub || !own.is_empty()) {
            o.push_str(" defaultSubtotal=\"0\"");
        }
        own.iter().for_each(|f| {
            let _ = write!(o, " {}=\"1\"", f.subtotal().0);
        });
        match items {
            Some(v) => {
                let _ = write!(o, "><items count=\"{}\">", v.len() + if sub { own.len().max(1) } else { 0 });
                let place = counted.and_then(|c| c.get(&i)).map(|c| places(c));
                let back = sorted && d.order.get(&i).is_some_and(|o| o.descending && o.by.is_none());
                for n in 0..v.len() {
                    let k = if back { v.len() - 1 - n } else { n };
                    let it = &v[k];
                    let k = place.as_ref().and_then(|p| p.get(it.key().as_str()).copied()).unwrap_or(k);
                    let _ = write!(o, "<item x=\"{k}\"");
                    let c = it.key();
                    if let Some(n) = d.item_name(i, it) {
                        let _ = write!(o, " n=\"{}\"", escape(n));
                    }
                    if d.hidden.get(&i).is_some_and(|s| s.contains(&c)) {
                        o.push_str(" h=\"1\"");
                    }
                    if d.collapsed.get(&i).is_some_and(|s| s.contains(&c)) {
                        o.push_str(" sd=\"0\"");
                    }
                    o.push_str("/>");
                }
                own.iter().for_each(|f| {
                    let _ = write!(o, "<item t=\"{}\"/>", f.subtotal().1);
                });
                if sub && own.is_empty() {
                    o.push_str("<item t=\"default\"/>");
                }
                o.push_str("</items>");
                if sorted {
                    o.push_str(&crate::pivot::sort_scope(d, i));
                    o.push_str(&crate::pivot::field_ext(form));
                }
                o.push_str("</pivotField>");
            }
            None => o.push_str("/>"),
        }
    }
    o.push_str("</pivotFields>");
    let list = |o: &mut String, n: &str, v: &[i64]| {
        if !v.is_empty() {
            let _ = write!(o, "<{n} count=\"{}\">", v.len());
            v.iter().for_each(|x| {
                let _ = write!(o, "<field x=\"{x}\"/>");
            });
            let _ = write!(o, "</{n}>");
        }
    };
    let (rows, cols) = d.levels();
    for (n, v) in [("rowFields", rows), ("colFields", cols)] {
        list(&mut o, n, &v.iter().map(|x| x.map_or(-2, |x| x as i64)).collect::<Vec<_>>());
    }
    if !d.filters.is_empty() {
        let _ = write!(o, "<pageFields count=\"{}\">", d.filters.len());
        for f in &d.filters {
            let _ = write!(o, "<pageField fld=\"{f}\" hier=\"-1\"/>");
        }
        o.push_str("</pageFields>");
    }
    if !d.values.is_empty() {
        o.push_str(&crate::pivot::data_xml(d, titles));
    }
    o
}

fn table_xml(name: &str, cache: u32, d: &Definition, names: &[String], titles: &[String], calc: &Calc, u: Range) -> String {
    let mut o = String::from(HEADER);
    let _ = write!(
        o,
        "<pivotTableDefinition xmlns=\"{M}\" name=\"{}\" cacheId=\"{cache}\" applyNumberFormats=\"0\" applyBorderFormats=\"0\" applyFontFormats=\"0\" applyPatternFormats=\"0\" applyAlignmentFormats=\"0\" applyWidthHeightFormats=\"1\" dataCaption=\"{}\" updatedVersion=\"6\" minRefreshableVersion=\"3\" useAutoFormatting=\"1\" itemPrintTitles=\"1\" createdVersion=\"6\" indent=\"0\"{} outline=\"1\" outlineData=\"1\" multipleFieldFilters=\"0\"",
        escape(name),
        crate::labels::label("Valores"),
        if d.form.shape == Shape::Compact { "" } else { " compact=\"0\" compactData=\"0\"" }
    );
    if !d.total_rows {
        o.push_str(" rowGrandTotals=\"0\"");
    }
    if !d.total_columns {
        o.push_str(" colGrandTotals=\"0\"");
    }
    if !d.lists {
        o.push_str(" customListSort=\"0\"");
    }
    let _ = write!(o, "><location ref=\"{}\" firstHeaderRow=\"{}\" firstDataRow=\"{}\" firstDataCol=\"{}\"", u.a1(), calc.header.0, calc.header.1, calc.header.2);
    if calc.page_idx > 0 {
        let _ = write!(o, " rowPageCount=\"{}\" colPageCount=\"1\"", calc.page_idx - 1);
    }
    o.push_str("/>");
    o.push_str(&xml_fields(d, names, titles, calc, None));
    o.push_str(&crate::pivot::filters_xml(d));
    if !d.values_row {
        o.push_str(crate::pivot::NO_VALUES_ROW);
    }
    o.push_str("</pivotTableDefinition>");
    o
}

/// What the cache says of the items of a field.
pub(crate) fn shared_attrs(v: &[Item]) -> Vec<(&'static str, String)> {
    let nums: Vec<f64> = v.iter().filter_map(|x| if let Item::Num(n) = x { Some(*n) } else { None }).collect();
    let texts = v.iter().any(|x| matches!(x, Item::Txt(_) | Item::Log(_) | Item::Error(_)));
    let empty = v.iter().any(|x| matches!(x, Item::Empty));
    let mut o = vec![];
    if !nums.is_empty() {
        if !texts {
            if !empty {
                o.push(("containsSemiMixedTypes", "0".to_string()));
            }
            o.push(("containsString", "0".into()));
        } else {
            o.push(("containsMixedTypes", "1".into()));
        }
        o.push(("containsNumber", "1".into()));
        if nums.iter().all(|x| x.fract() == 0.) {
            o.push(("containsInteger", "1".into()));
        }
        let (a, b) = nums.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, x| (m.0.min(*x), m.1.max(*x)));
        o.push(("minValue", a.to_string()));
        o.push(("maxValue", b.to_string()));
    }
    if empty {
        o.push(("containsBlank", "1".into()));
    }
    o
}

/// Cache without records: Excel rebuilds it on opening, and LibreOffice reads the source.
fn xml_cache(l: &Workbook, d: &Definition, calc: &Calc, records: &str, named: Option<&str>) -> R<String> {
    let names = fields(l, d);
    let sheet = &l.sheets[d.sheet].name;
    let mut o = String::from(HEADER);
    let _ = write!(o, "<pivotCacheDefinition xmlns=\"{M}\" xmlns:r=\"{RNS}\" r:id=\"{records}\" refreshOnLoad=\"1\" createdVersion=\"6\" refreshedVersion=\"6\" minRefreshableVersion=\"3\" recordCount=\"0\">");
    // One called by its name goes on so: it grows with its table.
    let _ = match named {
        Some(n) => write!(o, "<cacheSource type=\"worksheet\"><worksheetSource name=\"{}\"/></cacheSource>", escape(n)),
        None => write!(o, "<cacheSource type=\"worksheet\"><worksheetSource ref=\"{}\" sheet=\"{}\"/></cacheSource>", d.origin.a1(), escape(sheet)),
    };
    let _ = write!(o, "<cacheFields count=\"{}\">", names.len());
    for (i, n) in names.iter().enumerate() {
        let dates = !d.units(i).is_empty();
        let _ = write!(o, "<cacheField name=\"{}\" numFmtId=\"{}\"{}>", escape(n), if dates { 14 } else { 0 }, if i >= d.width() { " databaseField=\"0\"" } else { "" });
        if let Some(f) = d.calculated(i) {
            o.truncate(o.len() - 1);
            let _ = write!(o, " formula=\"{}\"/>", escape(f));
            continue;
        }
        match calc.raw.get(&i).or_else(|| calc.items.get(&i).filter(|_| d.by(i).is_none())) {
            Some(v) => {
                o.push_str("<sharedItems");
                for (k, v) in if dates { crate::timelines::date_attrs(v, l.f1904) } else { shared_attrs(v) } {
                    let _ = write!(o, " {k}=\"{v}\"");
                }
                let _ = write!(o, " count=\"{}\">", v.len());
                for x in v {
                    let _ = match x {
                        Item::Num(n) if dates && *n >= 1. => write!(o, "<d v=\"{}\"/>", crate::timelines::iso_time(if l.f1904 { n + 1462. } else { *n })),
                        Item::Num(n) => write!(o, "<n v=\"{n}\"/>"),
                        Item::Txt(t) | Item::Group(_, t) => write!(o, "<s v=\"{}\"/>", escape(t)),
                        Item::Log(b) => write!(o, "<s v=\"{}\"/>", if *b { "VERDADERO" } else { "FALSO" }),
                        Item::Error(e) => write!(o, "<s v=\"{}\"/>", crate::ERRORS.get(*e as usize).map_or("#N/A", |x| x.0)),
                        Item::Empty => write!(o, "<m/>"),
                    };
                }
                o.push_str("</sharedItems>");
            }
            None if i < d.width() => o.push_str("<sharedItems/>"),
            None => {}
        }
        o.push_str(&crate::pivot::group_xml(d, i, calc.raw.get(&d.column(i)).map_or(&[][..], |v| v), calc, l.f1904)?);
        o.push_str("</cacheField>");
    }
    o.push_str("</cacheFields></pivotCacheDefinition>");
    Ok(o)
}

/// The columns of the source whose title somebody has changed since the table was made. `None` if the
/// columns themselves are not the same ones: then a title is that of another field.
fn renamed(cfs: &[&Node], names: &[String]) -> Option<Vec<usize>> {
    let is = |f: &Node, n: &str| f.attr("name").unwrap_or("").trim().eq_ignore_ascii_case(n);
    let v: Vec<usize> = cfs.iter().zip(names).enumerate().filter(|(_, (f, n))| !is(f, n)).map(|x| x.0).collect();
    let database = cfs.iter().filter(|f| !matches!(f.attr("databaseField"), Some("0" | "false"))).count();
    let sound = v.is_empty() || database == names.len() && v.iter().all(|i| !names[*i].is_empty() && !cfs.iter().any(|f| is(f, &names[*i])));
    sound.then_some(v)
}

/// Where the data of a table are, as its cache says.
fn source(l: &Workbook, c: &Node) -> Result<(usize, Range), String> {
    let no = |m: &str| Err(format!("Esta tabla dinámica {m}: no se puede rehacer aquí"));
    let font = c.child("cacheSource").ok_or("La tabla dinámica no dice de dónde salen sus datos")?;
    if font.attr("type").is_some_and(|x| x != "worksheet") {
        return no("toma sus datos de fuera del libro");
    }
    let ws = font.child("worksheetSource").ok_or("La tabla dinámica no dice de dónde salen sus datos")?;
    Ok(match (ws.attr("ref").and_then(Range::read), ws.attr("name")) {
        (Some(r), _) => (ws.attr("sheet").and_then(|s| l.sheet_index(s)).ok_or("La hoja de origen ya no existe")?, r),
        (None, Some(n)) => {
            if let Some((i, t)) = l.sheets.iter().enumerate().find_map(|(i, h)| h.tables.iter().find(|t| t.name.eq_ignore_ascii_case(n)).map(|t| (i, t))) {
                (i, crate::pivot::rows_of(t))
            } else {
                let nm = l.names.iter().find(|x| x.name.eq_ignore_ascii_case(n)).ok_or("El origen de la tabla dinámica ya no existe")?;
                let (h, r) = nm.formula.rsplit_once('!').ok_or("El origen de la tabla dinámica no es un rango")?;
                let h = crate::parse::sheet_name(&format!("{h}!"));
                (l.sheet_index(&h).ok_or("La hoja de origen ya no existe")?, Range::read(r).ok_or("El origen de la tabla dinámica no es un rango")?)
            }
        }
        _ => return Err("La tabla dinámica no dice de dónde salen sus datos".into()),
    })
}

/// A table and its cache with their fields in the order that the columns of the source have now, by their
/// titles, when some were put in, taken away or moved. `None` if one that is used is no longer there, if
/// they are not the same ones by their titles.
fn aligned(l: &Workbook, t: &Node, c: &Node) -> Option<(Node, Node)> {
    let (sheet, origin) = source(l, c).ok()?;
    let names = fields(l, &Definition::fresh(sheet, origin));
    let was: Vec<&Node> = c.child("cacheFields")?.all_items("cacheField").collect();
    let lower = |n: &str| n.trim().to_lowercase();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (i, n) in names.iter().enumerate() {
        // Two with the same title, or one without it, are not told apart.
        if n.is_empty() || at.insert(lower(n), i).is_some() {
            return None;
        }
    }
    // Those that are not of a column, of groups or calculated, go after the ones that are.
    let mut more = names.len()..;
    let mut to: Vec<Option<usize>> = vec![];
    for f in &was {
        let own = at.get(&lower(f.attr("name").unwrap_or(""))).copied();
        let apart = matches!(f.attr("databaseField"), Some("0" | "false"));
        if apart && own.is_some() {
            return None;
        }
        to.push(if apart { more.next() } else { own });
    }
    let mut from = vec![None; more.start];
    for (i, k) in to.iter().enumerate() {
        if let Some(k) = k {
            if from[*k].replace(i).is_some() {
                return None;
            }
        }
    }
    let element = |name: &str, attrs: &[(&str, &str)], children| Node::from_parts(name.as_bytes(), attrs.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(), children, String::new(), 0);
    let mut c2 = c.clone();
    c2.children.iter_mut().find(|x| x.is("cacheFields"))?.children = from.iter().enumerate().map(|(k, f)| f.map_or_else(|| element("cacheField", &[("name", names.get(k).map_or("", |n| n))], vec![element("sharedItems", &[], vec![])]), |f| was[f].clone())).collect();
    // Each number of a field; -2, and its like in a reference, are the values.
    let moved = |x: &mut Node, k: &str| -> Option<()> {
        let Some(f) = x.num::<i64>(k).filter(|f| (0..4_294_967_294).contains(f)) else { return Some(()) };
        let f = to.get(usize::try_from(f).ok()?).copied().flatten()?;
        x.set_attr(k, &f.to_string());
        Some(())
    };
    for g in c2.children.iter_mut().filter(|x| x.is("cacheFields")).flat_map(|x| &mut x.children).flat_map(|f| &mut f.children).filter(|g| g.is("fieldGroup")) {
        moved(g, "base")?;
        moved(g, "par")?;
    }
    let mut t2 = t.clone();
    // They count the fields too, and are only looks.
    t2.children.retain(|x| !matches!(&*x.name, "formats" | "conditionalFormats" | "chartFormats"));
    for x in &mut t2.children {
        match &*x.name {
            "pivotFields" => {
                let old: Vec<Node> = x.all_items("pivotField").cloned().collect();
                x.children = from.iter().map(|f| f.and_then(|f| old.get(f).cloned()).unwrap_or_else(|| element("pivotField", &[("showAll", "0")], vec![]))).collect();
            }
            "rowFields" | "colFields" => x.children.iter_mut().try_for_each(|f| moved(f, "x"))?,
            "pageFields" | "filters" => x.children.iter_mut().try_for_each(|f| moved(f, "fld"))?,
            "dataFields" => {
                for f in &mut x.children {
                    moved(f, "fld")?;
                    if f.attr("showDataAs").is_none_or(|a| a == "normal") && f.children.is_empty() {
                        f.set_attr("baseField", "0");
                    } else {
                        moved(f, "baseField")?;
                    }
                }
            }
            _ => {}
        }
    }
    Some((t2, c2))
}

/// Understands a saved table, if it is one of those that can be rebuilt. With the items of each
/// field, in the order of its cache.
pub(crate) fn definition(l: &Workbook, t: &Node, c: &Node) -> Result<(Definition, Vec<Vec<Item>>), String> {
    let no = |m: &str| Err(format!("Esta tabla dinámica {m}: no se puede rehacer aquí"));
    let (sheet, origin) = source(l, c)?;
    let cfs: Vec<&Node> = c.child("cacheFields").map(|x| x.all_items("cacheField").collect()).unwrap_or_default();
    if c.child("calculatedItems").is_some() {
        return no("tiene elementos calculados");
    }
    let mut d = Definition::fresh(sheet, origin);
    // The fields of the cache have to be the columns of the source, by their header.
    let names = fields(l, &d);
    let Some(changed) = renamed(&cfs, &names).filter(|_| cfs.len() >= names.len()) else {
        return no("no coincide con los títulos de su origen");
    };
    let moved = if l.f1904 { 1462. } else { 0. };
    let item = |n: &Node| match item_cache(n) {
        Item::Num(v) if &*n.name == "d" => Item::Num(v - moved),
        x => x,
    };
    let items: Vec<Vec<Item>> = cfs.iter().take(names.len()).map(|f| f.child("sharedItems").map(|s| s.children.iter().map(item).collect()).unwrap_or_default()).collect();
    let items = match crate::pivot::read_groups(&mut d, &cfs, items, l.f1904) {
        Ok(x) => x,
        Err(m) => return no(m),
    };
    let columns = names.len();
    let names = fields(l, &d);
    let table_fields: Vec<&Node> = t.child("pivotFields").map(|x| x.all_items("pivotField").collect()).unwrap_or_default();
    let axis = |n: &str| -> Vec<usize> { t.child(n).map(|x| x.all_items("field").filter_map(|f| f.num::<i64>("x")).filter(|x| *x >= 0).map(|x| x as usize).filter(|x| *x < names.len()).collect()).unwrap_or_default() };
    d.rows = axis("rowFields");
    d.columns = axis("colFields");
    let pages: Vec<(usize, Option<usize>)> = t.child("pageFields").map(|x| x.all_items("pageField").filter_map(|p| Some((p.num::<usize>("fld").filter(|f| *f < names.len())?, p.num::<usize>("item")))).collect()).unwrap_or_default();
    d.filters = pages.iter().map(|p| p.0).collect();
    if let Err(m) = crate::pivot::read_values(l, &mut d, t, columns) {
        return no(m);
    }
    // The usual title of a value follows that of its column.
    for i in changed {
        let was = cfs[i].attr("name").unwrap_or("").trim();
        for v in d.values.iter_mut().filter(|v| v.field == i && v.name.is_some()) {
            v.name = v.name.take().filter(|n| *n != crate::labels::label_for(v.function.name(), was));
        }
    }
    d.total_rows = !matches!(t.attr("rowGrandTotals"), Some("0" | "false"));
    d.total_columns = !matches!(t.attr("colGrandTotals"), Some("0" | "false"));
    crate::pivot::read_forms(&mut d, t, &table_fields);
    d.lists = !matches!(t.attr("customListSort"), Some("0" | "false"));
    crate::pivot::read_names(&mut d, &table_fields, &names, &items);
    d.style = crate::pivot_look::PivotStyle::read(t);
    for (i, p) in table_fields.iter().enumerate() {
        let on_axis = d.rows.contains(&i) || d.columns.contains(&i);
        let Some(list) = p.child("items") else { continue };
        for it in list.all_items("item") {
            if it.attr("t").is_some_and(|t| t != "data") {
                continue;
            }
            let Some(x) = it.num::<usize>("x").and_then(|x| items.get(i)?.get(x)) else { continue };
            if matches!(it.attr("h"), Some("1" | "true")) {
                d.hidden.entry(i).or_default().insert(x.key());
            }
            if matches!(it.attr("sd"), Some("0" | "false")) && on_axis {
                d.collapsed.entry(i).or_default().insert(x.key());
            }
        }
    }
    // A filter with one item chosen leaves the others out.
    for (f, it) in pages {
        let (Some(it), Some(field)) = (it, table_fields.get(f)) else { continue };
        let list: Vec<usize> = field.child("items").map(|x| x.all_items("item").filter_map(|i| i.num::<usize>("x")).collect()).unwrap_or_default();
        let Some(selected) = list.get(it).and_then(|x| items.get(f)?.get(*x)).map(|x| x.key()) else { continue };
        let s = d.hidden.entry(f).or_default();
        for x in &items[f] {
            if x.key() != selected {
                s.insert(x.key());
            }
        }
    }
    // A filter between dates leaves out what is not in it, also the rows that came after it.
    for (c, span) in crate::timelines::filters(t) {
        if c < columns {
            d.between.insert(c, span);
            if !d.grouped.contains_key(&c) {
                let hidden = crate::timelines::outside(&crate::pivot::raw_items(l, &d, c, usize::MAX), span);
                d.hidden.entry(c).or_default().extend(hidden);
            }
        }
    }
    d.hidden.retain(|_, s| !s.is_empty());
    if d.rows.is_empty() && d.columns.is_empty() && d.values.is_empty() {
        return no("está vacía");
    }
    Ok((d, items))
}

/// Names for the sheet of a value, from the best one.
fn page_names(text: &str) -> impl Iterator<Item = String> {
    let clean: String = text.chars().map(|c| if c.is_control() || "[]:*?/\\".contains(c) { ' ' } else { c }).collect();
    let clean = clean.trim_matches(|c: char| c == '\'' || c.is_whitespace()).to_string();
    let base = if clean.is_empty() { crate::labels::label("Hoja").to_string() } else { clean };
    (1..=1000).map(move |n| {
        let end = if n == 1 { String::new() } else { format!(" ({n})") };
        let head: String = base.chars().take(31 - end.len()).collect();
        format!("{}{end}", head.trim_end_matches(|c: char| c == '\'' || c.is_whitespace()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::{workbook, SALES};
    use ooxml::Package;

    fn reread(e: &mut Editor, l: &Workbook) -> (Workbook, Editor) {
        let b = e.bytes(l).unwrap();
        let l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        (l, Editor::new(b, false).unwrap())
    }
    fn ve(l: &Workbook, i: usize, c: &str) -> String {
        let p = crate::cell_ref(c).unwrap();
        l.visible(&l.sheets[i], p.0, p.1)
    }
    fn def() -> Definition {
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        d.rows = vec![0];
        d.values = vec![Data::new(2, Function::Sum)];
        d
    }
    /// What is written under the source counts if it is asked for; a line of totals is not data.
    #[test]
    fn rows_added_under_the_source() {
        let (mut l, mut e) = workbook(SALES);
        e.create_pivot(&mut l, &def(), Target::NewSheet).unwrap();
        let (r, d) = (def().origin, def());
        assert_eq!(d.rows_below(&l), 0);
        let below = |k: u32, v: [&str; 3]| v.iter().enumerate().map(|(c, t)| (r.f1 + k, r.c0 + c as u32, t.to_string())).collect::<Vec<_>>();
        e.write(&mut l, 0, below(1, ["Total", "", "=SUM(C2:C5)"])).unwrap();
        assert_eq!(d.rows_below(&l), 0);
        e.write(&mut l, 0, below(1, ["Oeste", "Kiwis", "1000"])).unwrap();
        e.write(&mut l, 0, below(2, ["Oeste", "Peras", "1"])).unwrap();
        e.write(&mut l, 0, below(4, ["Nota", "", ""])).unwrap();
        assert_eq!(d.rows_below(&l), 2);
        let mut more = e.read_pivot(&l, 1, 0).unwrap();
        more.origin.f1 += 2;
        e.change_pivot(&mut l, 1, 0, &more).unwrap();
        assert_eq!((ve(&l, 1, "A4"), ve(&l, 1, "B4")), ("Oeste".into(), "1001".into()));
        let (l2, mut e2) = reread(&mut e, &l);
        assert_eq!(e2.read_pivot(&l2, 1, 0).unwrap().origin, more.origin);
    }
    #[test]
    fn create_save_and_refresh() {
        let (mut l, mut e) = workbook(SALES);
        let (i, r) = e.create_pivot(&mut l, &def(), Target::NewSheet).unwrap();
        assert_eq!((i, r.a1()), (1, "A1:B5".to_string()));
        assert_eq!((ve(&l, 1, "A2"), ve(&l, 1, "B3"), ve(&l, 1, "B5")), ("Este".into(), "16".into(), "46".into()));
        assert!(e.write(&mut l, 1, vec![(1, 1, "3".into())]).is_err());
        let (mut l, mut e) = reread(&mut e, &l);
        assert_eq!(l.sheets[1].pivots, vec![r]);
        assert_eq!(e.read_pivot(&l, 1, 0).unwrap(), def());
        // Changes the source and refreshes.
        e.write(&mut l, 0, vec![(1, 2, "100".into())]).unwrap();
        e.refresh_pivot(&mut l, 1, 0).unwrap();
        assert_eq!(ve(&l, 1, "B3"), "106");
        // With another field in columns it grows; undo goes back.
        let mut d = def();
        d.columns = vec![1];
        e.change_pivot(&mut l, 1, 0, &d).unwrap();
        assert_eq!((ve(&l, 1, "A2"), ve(&l, 1, "B2"), ve(&l, 1, "E2")), ("Región".into(), "Kiwis".into(), "Total general".into()));
        let (l2, mut e2) = reread(&mut e, &l);
        assert_eq!(e2.read_pivot(&l2, 1, 0).unwrap(), d);
        e.undo(&mut l, false).unwrap();
        assert_eq!(ve(&l, 1, "B3"), "106");
        assert_eq!(l.sheets[1].pivots, vec![r]);
        // Collapsing without detail is not possible; removing it cleans up.
        assert!(e.toggle_pivot_item(&mut l, 1, 1, 0).is_err());
        e.remove_pivot(&mut l, 1, 0).unwrap();
        assert_eq!(ve(&l, 1, "A2"), "");
        let (l3, _) = reread(&mut e, &l);
        assert!(l3.sheets[1].pivots.is_empty());
    }
    #[test]
    fn a_sheet_for_each_value_of_a_filter() {
        let (mut l, mut e) = workbook(SALES);
        let mut d = def();
        d.filters = vec![1];
        // What is chosen now does not count.
        let first = crate::pivot::items(&l, &d, 1)[0].key();
        d.hidden.insert(1, [first].into());
        let (i, _) = e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
        assert!(e.filter_pages(&mut l, i, 0, 0).is_err(), "not a filter");
        let values: Vec<String> = crate::pivot::items(&l, &d, 1).iter().map(|x| x.text()).collect();
        let sheets = l.sheets.len();
        assert_eq!(e.filter_pages(&mut l, i, 0, 1).unwrap(), (i + 1, values.len(), 0));
        assert_eq!(l.sheets[i + 1..].iter().map(|h| h.name.clone()).collect::<Vec<_>>(), values);
        let look = |l: &Workbook, e: &mut Editor| {
            for (n, v) in values.iter().enumerate() {
                let h = &l.sheets[i + 1 + n];
                assert_eq!(h.pivots.len(), 1);
                let own = e.read_pivot(l, i + 1 + n, 0).unwrap();
                let shown: Vec<String> = crate::pivot::items(l, &own, 1).iter().filter(|x| !own.hidden[&1].contains(&x.key())).map(|x| x.text()).collect();
                assert_eq!(shown, [v.clone()]);
                // Its total is that of the rows of the source with that value.
                let source = &l.sheets[0];
                let sum: f64 = (1..7).filter(|f| l.visible(source, *f, 1) == *v).map(|f| l.visible(source, f, 2).parse::<f64>().unwrap()).sum();
                assert_eq!(l.visible(h, h.pivots[0].f1, 1), sum.to_string(), "{v}");
            }
        };
        look(&l, &mut e);
        let (mut l2, mut e2) = reread(&mut e, &l);
        look(&l2, &mut e2);
        // They share what they read, and one of them can still change on its own.
        assert_eq!(e2.package.names().filter(|n| n.contains("pivotcachedefinition") && n.ends_with(".xml")).count(), 2);
        e2.write(&mut l2, 0, vec![(1, 2, "100".into())]).unwrap();
        e2.refresh_pivot(&mut l2, i + 1, 0).unwrap();
        e2.change_pivot(&mut l2, i + 2, 0, &def()).unwrap();
        assert!(e2.read_pivot(&l2, i + 1, 0).is_ok());
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets.len(), sheets);
        assert!(e.bytes(&l).is_ok());
    }
    #[test]
    fn names_for_the_pages() {
        let first = |s: &str| page_names(s).next().unwrap();
        assert_eq!(first("a/b: [c]?"), "a b   c");
        assert_eq!(page_names(&"x".repeat(40)).nth(1).unwrap(), format!("{} (2)", "x".repeat(27)));
        assert!(!first(" ' ").is_empty());
    }
    /// A title of the source written again is that field with another name; two that change places
    /// are not known to be the same.
    #[test]
    fn a_title_of_the_source_is_renamed() {
        let (mut l, mut e) = workbook(SALES);
        e.create_pivot(&mut l, &def(), Target::NewSheet).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "Zona".into()), (0, 2, "Importe".into()), (1, 2, "100".into())]).unwrap();
        assert_eq!(e.read_pivot(&l, 1, 0).unwrap(), def());
        e.refresh_pivot(&mut l, 1, 0).unwrap();
        assert_eq!((ve(&l, 1, "B1"), ve(&l, 1, "B3")), ("Suma de Importe".into(), "106".into()));
        let (mut l, mut e) = reread(&mut e, &l);
        let cache = String::from_utf8(e.package.part("xl/pivotCache/pivotCacheDefinition1.xml").unwrap()).unwrap();
        assert!(cache.contains("name=\"Zona\"") && !cache.contains("Región"), "{cache}");
        assert_eq!(e.read_pivot(&l, 1, 0).unwrap(), def());
        e.write(&mut l, 0, vec![(0, 0, "Producto".into()), (0, 1, "Zona".into())]).unwrap();
        // The other way round: each one goes on being the one of its title.
        assert_eq!(e.read_pivot(&l, 1, 0).unwrap().rows, [1]);
        // With one of them gone there is nothing to look for.
        e.write(&mut l, 0, vec![(0, 1, "Lugar".into())]).unwrap();
        assert!(e.read_pivot(&l, 1, 0).is_err());
    }
    /// It could not be computed again, and went on with the old numbers.
    #[test]
    fn columns_come_and_go_in_the_source() {
        let made = || {
            let (mut l, mut e) = workbook(SALES);
            let mut d = def();
            d.columns = vec![1];
            d.filters = vec![3];
            d.hidden.insert(0, ["norte".to_string()].into());
            e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
            let hidden = e.read_pivot(&l, 1, 0).unwrap().hidden;
            (l, e, hidden)
        };
        let total = |l: &Workbook| { let r = l.sheets[1].pivots[0]; l.visible(&l.sheets[1], r.f1, r.c1).to_string() };
        let (mut l, mut e, hidden) = made();
        let before = total(&l);
        e.insert(&mut l, 0, crate::edit::Axis2::Columns, 2, 1).unwrap();
        e.write(&mut l, 0, vec![(0, 2, "Tipo".into()), (1, 2, "a".into()), (4, 3, "1007".into())]).unwrap();
        let d = e.read_pivot(&l, 1, 0).unwrap();
        assert_eq!((d.rows, d.columns, d.filters, d.values[0].field, &d.hidden), (vec![0], vec![1], vec![4], 3, &hidden));
        e.refresh_pivot(&mut l, 1, 0).unwrap();
        assert_eq!(total(&l).parse::<f64>().unwrap(), before.parse::<f64>().unwrap() + 1000.);
        let (l2, mut e2) = reread(&mut e, &l);
        assert_eq!(e2.read_pivot(&l2, 1, 0).unwrap(), e.read_pivot(&l, 1, 0).unwrap());
        assert_eq!(total(&l2), total(&l));
        e.undo(&mut l, false).unwrap();
        assert_eq!(total(&l), before);
        // One that is not used goes; one that is, cannot.
        e.refresh_pivot(&mut l, 1, 0).unwrap();
        e.insert(&mut l, 0, crate::edit::Axis2::Columns, 2, -1).unwrap();
        e.refresh_pivot(&mut l, 1, 0).unwrap();
        assert_eq!(total(&l).parse::<f64>().unwrap(), before.parse::<f64>().unwrap() + 1000.);
        let (mut l, mut e, _) = made();
        e.insert(&mut l, 0, crate::edit::Axis2::Columns, 1, -1).unwrap();
        assert!(e.refresh_pivot(&mut l, 1, 0).is_err() && total(&l) == before);
    }
    #[test]
    fn sheets_move_and_copy_around_a_pivot() {
        let (mut l, mut e) = workbook(SALES);
        let (_, r) = e.create_pivot(&mut l, &def(), Target::NewSheet).unwrap();
        e.move_sheet(&mut l, 1, 0).unwrap();
        assert_eq!(l.sheets[0].pivots, vec![r]);
        assert!(e.copy_sheet(&mut l, 0).is_err());
        assert_eq!(e.copy_sheet(&mut l, 1).unwrap().0, 2);
        let (mut l, mut e) = reread(&mut e, &l);
        assert_eq!((l.sheets.len(), l.sheets[0].pivots.len(), l.sheets[2].pivots.len()), (3, 1, 0));
        assert_eq!(e.read_pivot(&l, 0, 0).unwrap().values, def().values);
        // It keeps reading the original, not the copy.
        e.write(&mut l, 2, vec![(1, 2, "900".into())]).unwrap();
        e.write(&mut l, 1, vec![(1, 2, "100".into())]).unwrap();
        e.refresh_pivot(&mut l, 0, 0).unwrap();
        assert_eq!(ve(&l, 0, "B3"), "106");
    }
    #[test]
    fn in_one_cell_and_collapse() {
        let (mut l, mut e) = workbook(SALES);
        let mut d = def();
        d.rows = vec![0, 1];
        d.filters = vec![3];
        assert!(e.create_pivot(&mut l, &d, Target::Cell(0, 3, 2)).is_err());
        let (_, r) = e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
        assert_eq!(r.a1(), "G3:I12");
        assert_eq!((ve(&l, 0, "G1"), ve(&l, 0, "H1")), ("Unidades".into(), "(Todo)".into()));
        e.toggle_pivot_item(&mut l, 0, 5, 6).unwrap();
        assert_eq!((ve(&l, 0, "G6"), ve(&l, 0, "H6"), ve(&l, 0, "I6")), ("Norte".into(), "".into(), "16".into()));
        let (l2, mut e2) = reread(&mut e, &l);
        assert_eq!(e2.read_pivot(&l2, 0, 0).unwrap().collapsed.get(&0).unwrap().len(), 1);
    }
}

/// Leaves a workbook with pivot tables to open it with other programs:
/// `DINAMICA=ruta.xlsx cargo test -p spreadsheet for_other_apps -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn for_other_apps() {
    use crate::pivot::tests::{workbook, SALES};
    let (mut l, mut e) = workbook(SALES);
    let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
    d.rows = vec![0, 1];
    d.values = vec![Data::new(2, Function::Sum), Data::new(3, Function::Count)];
    d.filters = vec![3];
    d.hidden.insert(3, ["4".to_string()].into());
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
    d.rows = vec![1];
    d.columns = vec![0];
    d.values = vec![Data::new(2, Function::Average)];
    e.create_pivot(&mut l, &d, Target::Cell(0, 9, 0)).unwrap();
    std::fs::write(std::env::var("DINAMICA").unwrap(), e.bytes(&l).unwrap()).unwrap();
}

/// A thousand rows by the days of a year, as parts of the total, the row and the column.
/// `cargo test --release -p spreadsheet time_percentages -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore]
fn time_percentages() {
    use crate::pivot::Show;
    let rows: Vec<String> = std::iter::once("a;b;v".to_string()).chain((0..100_000u64).map(|i| {
        let x = i.wrapping_mul(2654435761) % 1_000_003;
        format!("c{};{};{}", x % 1000, x / 1000 % 365, x % 990 + 10)
    })).collect();
    let (l, _) = crate::pivot::tests::workbook(&rows.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let mut d = Definition::fresh(0, Range { f0: 0, c0: 0, f1: 100_000, c1: 2 });
    (d.rows, d.columns) = (vec![0], vec![1]);
    d.values = [Show::OfTotal, Show::OfRow, Show::OfColumn].map(|show| Data { show, ..Data::new(2, Function::Sum) }).into();
    // Without the percentages, to know what they add.
    if std::env::var("PLAIN").is_ok() {
        d.values.iter_mut().for_each(|v| v.show = Show::Plain);
    }
    let t = std::time::Instant::now();
    let c = compute(&l, &d).unwrap();
    println!("{:?} ({} cells)", t.elapsed(), c.cells.len());
}

/// `cargo test --release -p spreadsheet time_pivot -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore]
fn time_pivot() {
    let reg = ["Norte", "Sur", "Este", "Oeste"];
    let prod = ["Peras", "Manzanas", "Uvas", "Kiwis", "Higos"];
    let mut rows = vec!["Región;Producto;Mes;Ventas;Unidades".to_string()];
    for i in 0..100_000u64 {
        let x = i.wrapping_mul(2654435761) % 1_000_003;
        rows.push(format!("{};{};{};{};{}", reg[(x % 4) as usize], prod[(x / 4 % 5) as usize], x % 12 + 1, x % 990 + 10, x % 50 + 1));
    }
    let v: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
    let (l, mut e) = crate::pivot::tests::workbook(&v);
    // As when opening it from disk: no pending changes.
    let b = e.bytes(&l).unwrap();
    let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let mut d = Definition::fresh(0, Range { f0: 0, c0: 0, f1: 100_000, c1: 4 });
    d.rows = vec![0, 1];
    d.columns = vec![2];
    d.values = vec![Data::new(3, Function::Sum), Data::new(4, Function::Average)];
    let t = std::time::Instant::now();
    let c = compute(&l, &d).unwrap();
    println!("calcular: {:?} ({} celdas)", t.elapsed(), c.cells.len());
    if std::env::var("GRUPOS").is_ok() {
        d.group_numbers(&l, 3, None, None, 100.).unwrap();
        d.rows = vec![0, 3];
        let t = std::time::Instant::now();
        compute(&l, &d).unwrap();
        return println!("calcular por tramos: {:?}", t.elapsed());
    }
    let t = std::time::Instant::now();
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    println!("crear en hoja nueva: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    e.refresh_pivot(&mut l, 1, 0).unwrap();
    println!("actualizar: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 8)).unwrap();
    println!("crear en la misma hoja: {:?}", t.elapsed());
}

impl crate::Sheet {
    /// Where each pivot table of the sheet sits, without its filters.
    pub fn pivots(&self) -> &[Range] {
        &self.pivots
    }
}
