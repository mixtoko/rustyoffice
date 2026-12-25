//! Slicers of Excel: a box over the sheet with a button for each value of a column of a table, or
//! of a field of a pivot table, that filters it when clicked. What is chosen is not kept here: it
//! is the filter of the table, or the hidden items of the pivot table.
use ooxml::light_sort::LightSort as _;
use crate::filter::{Filter, Memo, Sieve};
use crate::pivot::Item;
use crate::{Content, Table, Workbook};
use ooxml::xml::Node;
use ooxml::Package;
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
pub(crate) const X15: &str = "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main";
/// Most slicers read of a workbook.
pub const MAX_SLICERS: usize = 1000;
/// Most buttons of a slicer.
pub const MAX_ITEMS: usize = 10_000;
const EMU: f64 = 9525.;
/// Height of a button that says none, as Excel makes them.
pub(crate) const ROW: u32 = 241_300;

/// How the values without data, because of other filters, are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cross {
    /// Like the others.
    None,
    /// Dimmed, after the others.
    #[default]
    AtBottom,
    /// Dimmed, in their place.
    InPlace,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Source {
    /// Not known, or gone.
    #[default]
    Unknown,
    /// Ids of a table and of one of its columns.
    Table { table: u32, column: u32 },
    /// Parts of the pivot tables it filters, the field and its items as last computed.
    Pivot { parts: Vec<String>, field: String, items: Arc<Vec<Entry>> },
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slicer {
    pub name: String,
    pub caption: String,
    pub show_caption: bool,
    pub columns: u32,
    /// Height of its buttons in pixels.
    pub row: f64,
    pub style: Option<String>,
    /// First button in view when opened.
    pub first: usize,
    pub source: Source,
    pub descending: bool,
    pub cross: Cross,
    /// The file says that its texts go by their letters, also those of a list.
    pub by_letters: bool,
    /// It is a timeline.
    pub time: Option<crate::timelines::Time>,
    /// Name of its cache, and parts of the slicer and of the cache.
    pub(crate) cache: String,
    pub(crate) part: String,
    pub(crate) cache_part: String,
}
/// What can be changed of a slicer once it is made.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub caption: String,
    pub show_caption: bool,
    pub columns: u32,
    /// Height of its buttons in pixels.
    pub row: f64,
    pub style: Option<String>,
    pub descending: bool,
    pub cross: Cross,
}
impl Settings {
    pub fn of(s: &Slicer) -> Settings {
        Settings { caption: s.caption.clone(), show_caption: s.show_caption, columns: s.columns, row: s.row, style: s.style.clone(), descending: s.descending, cross: s.cross }
    }
}
/// Most columns of buttons, and the smallest and largest height of one in pixels.
pub const MAX_COLUMNS: u32 = 100;
pub const ROW_LIMITS: (f64, f64) = (8., 400.);
/// The style of a slicer that names none.
pub const DEFAULT_STYLE: &str = "SlicerStyleLight1";
/// How many built-in styles there are of each kind.
const STYLES: [(&str, usize); 3] = [("Light", 6), ("Dark", 6), ("Other", 2)];
/// The names of the built-in styles, with the place of their kind (light, dark, other) and their number.
pub fn styles() -> impl Iterator<Item = (String, usize, usize)> {
    STYLES.iter().enumerate().flat_map(|(k, (n, count))| (1..=*count).map(move |i| (format!("SlicerStyle{n}{i}"), k, i)))
}

/// A button.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Empty for the blank cells.
    pub text: String,
    /// What tells it apart: the text of the filter, or the key of the item.
    pub(crate) key: String,
    pub selected: bool,
    /// Something is left of it after the other filters.
    pub data: bool,
}

impl Slicer {
    /// One that is only known by its name yet.
    pub(crate) fn named(name: &str) -> Slicer {
        Slicer { name: name.into(), caption: name.into(), show_caption: true, columns: 1, row: ROW as f64 / EMU, ..Default::default() }
    }
    fn order(&self, v: &mut [Entry]) {
        if self.descending {
            v.reverse();
        }
        match self.cross {
            Cross::AtBottom => v.light_sort_by_key(|x| !x.data),
            Cross::InPlace => {}
            Cross::None => v.iter_mut().for_each(|x| x.data = true),
        }
    }
    /// The entries of a field of a pivot table, in the order they are shown.
    pub(crate) fn of_items(&self, items: &[(Item, bool)], hidden: Option<&std::collections::BTreeSet<String>>) -> Vec<Entry> {
        let mut own = vec![];
        let items = if self.by_letters {
            own.extend_from_slice(items);
            own.light_sort_by(|a, b| a.0.compare(&b.0));
            &own[..]
        } else {
            items
        };
        let mut v: Vec<Entry> = items
            .iter()
            .take(MAX_ITEMS)
            .map(|(x, data)| {
                let key = x.key();
                Entry { text: x.text(), selected: !hidden.is_some_and(|h| h.contains(&key)), key, data: *data }
            })
            .collect();
        self.order(&mut v);
        v
    }
}

impl Workbook {
    /// The table of a slicer: its sheet, its place and the column of the sheet.
    pub(crate) fn slicer_table(&self, table: u32, column: u32) -> Option<(usize, usize, u32)> {
        self.sheets.iter().enumerate().find_map(|(i, h)| {
            let k = h.tables.iter().position(|t| t.id == table)?;
            let t = &h.tables[k];
            let j = t.column_ids.iter().position(|x| *x == column)?;
            Some((i, k, t.range.c0 + j as u32))
        })
    }
    /// The slicer that object `o` of sheet `i` is.
    pub fn slicer(&self, i: usize, o: usize) -> Option<&Arc<Slicer>> {
        match &self.sheets.get(i)?.objects.get(o)?.content {
            Content::Slicer(s) => Some(s),
            _ => None,
        }
    }
    /// The buttons of a slicer, in order, and whether some are missing for being too many.
    pub fn slicer_entries(&self, s: &Slicer) -> (Arc<Vec<Entry>>, bool) {
        match &s.source {
            Source::Unknown => Default::default(),
            Source::Pivot { items, .. } => (items.clone(), items.len() >= MAX_ITEMS),
            Source::Table { table, column } => match self.slicer_table(*table, *column) {
                Some((i, k, col)) => {
                    let h = &self.sheets[i];
                    let (mut v, missing) = self.table_entries(h, &h.tables[k], col, s.by_letters);
                    s.order(&mut v);
                    (Arc::new(v), missing)
                }
                None => Default::default(),
            },
        }
    }
    fn table_entries(&self, h: &crate::Sheet, t: &Table, col: u32, by_letters: bool) -> (Vec<Entry>, bool) {
        let Some((a, b)) = t.data() else { return Default::default() };
        let none = Filter::new(t.range);
        let g = t.filter.as_ref().unwrap_or(&none);
        let (own, others) = self.split_tests(h, g, col);
        let (mut own, mut others) = (Sieve::new(self, h, own), Sieve::new(self, h, others));
        // Equal cells are looked at once.
        let mut cells: Memo<Option<usize>> = Memo::default();
        let mut keys: HashMap<String, usize> = HashMap::new();
        let mut v: Vec<((u8, i128), Entry)> = vec![];
        let mut missing = false;
        for f in a..=b.min(h.used.0.max(a)) {
            let c = h.cell(f, col);
            let k = cells.get(self, h, c, true, || {
                let text = self.visible(h, f, col).trim().to_string();
                let key = text.to_lowercase();
                if let Some(k) = keys.get(&key) {
                    return Some(*k);
                }
                if v.len() >= MAX_ITEMS {
                    missing = true;
                    return None;
                }
                let n = c.and_then(|c| self.number(c));
                let order = if key.is_empty() { 2 } else { n.is_none() as u8 };
                let selected = own.passes(f);
                keys.insert(key.clone(), v.len());
                v.push(((order, n.map_or(0, |n| (n * 1e6) as i128)), Entry { text, key, selected, data: false }));
                Some(v.len() - 1)
            });
            if let Some(k) = k.filter(|k| !v[*k].1.data) {
                v[k].1.data = others.passes(f);
            }
        }
        let texts: Vec<Option<&str>> = v.iter().map(|x| (x.0 .0 == 1).then_some(x.1.key.as_str())).collect();
        if let Some(p) = crate::fill::places(&texts).filter(|_| !by_letters) {
            // The place in its list is as a number for the texts, that have none.
            v.iter_mut().zip(p).filter(|x| x.0 .0 .0 == 1).for_each(|(x, p)| x.0 .1 = p.map_or(i128::MAX, i128::from));
        }
        v.light_sort_by(|x, y| x.0.cmp(&y.0).then_with(|| x.1.key.cmp(&y.1.key)));
        (v.into_iter().map(|x| x.1).collect(), missing)
    }
    /// Columns of a table, to choose the slicers from.
    pub fn table_columns(&self, i: usize, k: usize) -> Vec<String> {
        self.sheets.get(i).and_then(|h| h.tables.get(k)).map(|t| t.columns.clone()).unwrap_or_default()
    }
}

/// Whether an XLSX has slicers or timelines, without reading it.
pub fn any(b: &[u8]) -> bool {
    Package::from_bytes(b.to_vec()).is_ok_and(|q| q.names().any(|n| n.starts_with("xl/slicers/") || n.starts_with("xl/timelines/")))
}

fn yes(s: Option<&str>, by_default: bool) -> bool {
    s.map_or(by_default, |s| matches!(s, "1" | "true"))
}

/// What the parts say of the slicers the drawings name.
pub(crate) fn resolve(q: &mut Package, workbook: &str, l: &mut Workbook, parts: &[String]) {
    if !l.sheets.iter().any(|h| h.objects.iter().any(|o| matches!(o.content, Content::Slicer(_)))) {
        return;
    }
    q.refresh();
    let targets = |q: &mut Package, from: &str, kind: &str| -> Vec<String> {
        let mut v: Vec<String> = q.relationships(from).into_values().filter(|r| r.kind == kind && !r.external).map(|r| r.target).collect();
        v.light_sort();
        v.truncate(MAX_SLICERS);
        v
    };
    let mut caches: HashMap<String, (String, Node)> = HashMap::new();
    let mut parts_of = targets(q, workbook, "slicerCache");
    parts_of.extend(targets(q, workbook, "timelineCache"));
    for p in parts_of {
        if let Ok(n) = q.xml(&p) {
            caches.insert(n.attr("name").unwrap_or_default().to_lowercase(), (p, n));
        }
    }
    // Sheet of each `sheetId`, and the pivot tables by sheet and name, only if some cache asks.
    let mut pivots: HashMap<(u32, String), String> = HashMap::new();
    if caches.values().any(|c| c.1.child("pivotTables").is_some()) {
        let ids: Vec<u32> = q.xml(workbook).ok().and_then(|n| Some(n.child("sheets")?.all_items("sheet").map(|s| s.num("sheetId").unwrap_or(0)).collect())).unwrap_or_default();
        for (h, id) in l.sheets.iter().zip(ids) {
            for p in &h.pivot_parts {
                if let Some(n) = q.xml(p).ok().and_then(|n| n.attr("name").map(str::to_lowercase)) {
                    pivots.insert((id, n), p.clone());
                }
            }
        }
    }
    let mut left = MAX_SLICERS;
    for (i, part) in parts.iter().enumerate().take(l.sheets.len()) {
        if !l.sheets[i].objects.iter().any(|o| matches!(o.content, Content::Slicer(_))) {
            continue;
        }
        let mut found: HashMap<(bool, String), (String, Node)> = HashMap::new();
        for (time, kind) in [(false, "slicer"), (true, "timeline")] {
            for p in targets(q, part, kind) {
                let Ok(n) = q.xml(&p) else { continue };
                for s in n.children.into_iter().filter(|s| s.is(kind)).take(MAX_SLICERS) {
                    found.insert((time, s.attr("name").unwrap_or_default().to_lowercase()), (p.clone(), s));
                }
            }
        }
        let h = Arc::make_mut(&mut l.sheets[i]);
        let mut lost = false;
        for o in &mut h.objects {
            let Content::Slicer(s) = &mut o.content else { continue };
            let Some((p, n)) = found.get(&(s.time.is_some(), s.name.to_lowercase())).filter(|_| left > 0) else {
                o.content = Content::Other("Objeto no compatible".into());
                lost = true;
                continue;
            };
            left -= 1;
            let s = Arc::make_mut(s);
            s.caption = n.attr("caption").unwrap_or(&s.name).to_string();
            s.show_caption = yes(n.attr("showCaption"), true);
            s.columns = n.num::<u32>("columnCount").unwrap_or(1).clamp(1, MAX_COLUMNS);
            s.row = (n.num::<u32>("rowHeight").unwrap_or(ROW) as f64 / EMU).clamp(ROW_LIMITS.0, ROW_LIMITS.1);
            s.style = n.attr("style").map(String::from);
            s.first = n.num("startItem").unwrap_or(0);
            s.cache = n.attr("cache").unwrap_or_default().to_string();
            s.part = p.clone();
            let cache = caches.get(&s.cache.to_lowercase());
            if s.time.is_some() {
                crate::timelines::read(s, n, cache.map(|c| &c.1));
            }
            if let Some((p, c)) = cache {
                s.cache_part = p.clone();
                source(q, s, c, &pivots);
            }
        }
        if lost {
            h.warnings.push("objeto no compatible no visible".into());
        }
    }
    // Numbers of the fields of pivot tables, as their column shows them.
    // Each slicer of a field in groups has all of them: not without end.
    let mut room = crate::pivot::MAX_IN_ALL;
    let mut known: HashMap<String, Option<(crate::pivot::Definition, String)>> = HashMap::new();
    for i in 0..l.sheets.len() {
        for o in 0..l.sheets[i].objects.len() {
            let Some(s) = l.slicer(i, o).cloned() else { continue };
            let Source::Pivot { parts, field, items } = &s.source else { continue };
            let d = known.entry(parts[0].clone()).or_insert_with(|| {
                let t = q.xml(&parts[0]).ok()?;
                let cache = q.relationships(&parts[0]).into_values().find(|r| r.kind == "pivotCacheDefinition")?.target;
                let c = q.xml(&cache).ok()?;
                Some((crate::pivot_edit::definition(l, &t, &c).ok()?.0, cache))
            });
            let Some((d, cache)) = d else { continue };
            let Some(c) = crate::pivot::fields(l, d).iter().position(|n| n.eq_ignore_ascii_case(field.trim())) else { continue };
            let list: Vec<(Item, bool)> = shared_items(q, cache, field, false).into_iter().map(|x| (x, true)).collect();
            let mut items = (**items).clone();
            if let Some(t) = &s.time {
                // What the pivot table shows is what counts, whatever the cache of the timeline says.
                let (days, out) = d.days(l, c);
                items = s.of_items(&days, Some(&out));
                if !d.spans(l, c, t.span) {
                    if let Content::Slicer(x) = &mut Arc::make_mut(&mut l.sheets[i]).objects[o].content {
                        Arc::make_mut(x).time = Some(crate::timelines::Time { span: None, ..t.clone() });
                    }
                }
            }
            if s.time.is_none() && d.by(c).is_some() && room > 0 {
                // In the order of the groups and by their names here.
                items = s.of_items(&crate::pivot::items_with_data(l, d, c).into_iter().map(|x| (x.0, x.1 == Some(true))).collect::<Vec<_>>(), d.hidden.get(&c));
                room = room.saturating_sub(items.len());
            }
            l.name_items(d, c, &list, &mut items);
            if let Content::Slicer(x) = &mut Arc::make_mut(&mut l.sheets[i]).objects[o].content {
                Arc::make_mut(x).source = Source::Pivot { parts: parts.clone(), field: field.clone(), items: Arc::new(items) };
            }
        }
    }
}
/// Where the values of a slicer come from.
fn source(q: &mut Package, s: &mut Slicer, c: &Node, pivots: &HashMap<(u32, String), String>) {
    let view = |s: &mut Slicer, n: &Node| {
        s.descending = n.attr("sortOrder") == Some("descending");
        s.by_letters = !yes(n.attr("customListSort"), true);
        s.cross = match n.attr("crossFilter") {
            Some("none") => Cross::None,
            Some("showItemsWithNoData") => Cross::InPlace,
            _ => Cross::AtBottom,
        };
    };
    if let Some(t) = c.find("tableSlicerCache") {
        view(s, t);
        if let (Some(table), Some(column)) = (t.num("tableId"), t.num("column")) {
            s.source = Source::Table { table, column };
        }
        return;
    }
    let tabular = c.path(&["data", "tabular"]);
    if s.time.is_none() {
        let Some(t) = tabular else { return };
        view(s, t);
    }
    // Each table once, however many times it is named.
    let mut seen = std::collections::HashSet::new();
    let parts: Vec<String> = c.child("pivotTables").into_iter().flat_map(|p| p.all_items("pivotTable")).filter_map(|p| pivots.get(&(p.num("tabId")?, p.attr("name")?.to_lowercase())).cloned()).filter(|p| seen.insert(p.clone())).take(MAX_SLICERS).collect();
    let Some(first) = parts.first() else { return };
    let field = c.attr("sourceName").unwrap_or_default().to_string();
    let shared = q.relationships(first).into_values().find(|r| r.kind == "pivotCacheDefinition").map(|r| shared_items(q, &r.target, &field, s.time.is_none())).unwrap_or_default();
    let v: Vec<(Item, bool, bool)> = tabular
        .and_then(|t| t.child("items"))
        .into_iter()
        .flat_map(|x| x.all_items("i"))
        .take(MAX_ITEMS)
        .filter_map(|i| Some((shared.get(i.num::<usize>("x")?)?.clone(), yes(i.attr("s"), false), !yes(i.attr("nd"), false))))
        .collect();
    // One that has them by their letters stays so, whatever the lists say.
    let mut seen: Vec<Item> = v.iter().filter(|x| x.2).map(|x| x.0.clone()).collect();
    if s.descending {
        seen.reverse();
    }
    let order = crate::pivot::in_order(&v.iter().map(|x| x.0.clone()).collect::<Vec<_>>(), !s.by_letters && !crate::pivot::is_sorted(&seen, false));
    let v: Vec<(Item, bool, bool)> = order.into_iter().map(|i| v[i].clone()).collect();
    let mut v: Vec<Entry> = v.into_iter().map(|(x, selected, data)| Entry { text: x.text(), key: x.key(), selected, data }).collect();
    if let Some(t) = &s.time {
        // Its cache only says from when to when: the dates are those of the pivot table.
        let mut dates: Vec<&Item> = shared.iter().filter(|x| matches!(x, Item::Num(_))).take(MAX_ITEMS).collect();
        dates.light_sort_by(|a, b| a.compare(b));
        let out = t.span.map(|x| crate::timelines::outside(&shared, x)).unwrap_or_default();
        v = dates.into_iter().map(|x| Entry { text: x.text(), key: x.key(), selected: !out.contains(&x.key()), data: true }).collect();
    } else {
        s.order(&mut v);
    }
    s.source = Source::Pivot { parts, field, items: Arc::new(v) };
}
/// The items a pivot cache has of a field: with `groups`, those of its groups if it has them.
pub(crate) fn shared_items(q: &mut Package, cache: &str, field: &str, groups: bool) -> Vec<Item> {
    let Ok(n) = q.xml(cache) else { return vec![] };
    n.child("cacheFields")
        .and_then(|f| f.all_items("cacheField").find(|f| f.attr("name").is_some_and(|n| n.trim().eq_ignore_ascii_case(field.trim()))))
        .and_then(|f| f.child("fieldGroup").filter(|_| groups).and_then(|g| g.child("groupItems")).or_else(|| f.child("sharedItems")))
        .map(|s| s.children.iter().take(MAX_ITEMS * 10).map(crate::pivot_edit::item_cache).collect())
        .unwrap_or_default()
}

/// A number for a name, always the same.
pub(crate) fn hash(s: &str) -> u32 {
    s.bytes().fold(0x811C_9DC5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Sizes of the pieces of a slicer of `w` × `h` pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// Height of the title, 0 without it.
    pub header: f64,
    pub columns: usize,
    pub button: (f64, f64),
    pub gap: f64,
    /// Rows of buttons that fit, and that there are.
    pub rows: usize,
    pub total: usize,
}
pub const PAD: f64 = 6.;
impl Slicer {
    pub fn layout(&self, w: f64, h: f64, n: usize) -> Layout {
        let header = if self.show_caption { 28. } else { 0. };
        let (gap, columns) = (2., self.columns.max(1) as usize);
        let total = n.div_ceil(columns);
        let space = (h - header - 2. * PAD).max(0.);
        let rows = (((space + gap) / (self.row + gap)).floor() as usize).max(1);
        // The scroll bar takes some of the width.
        let bar = if total > rows { 12. } else { 0. };
        let bw = ((w - 2. * PAD - bar - gap * (columns - 1) as f64) / columns as f64).max(1.);
        Layout { header, columns, button: (bw, self.row), gap, rows, total }
    }
}
impl Layout {
    /// Place of button `k` with `first` as the first row in view, from the corner of the slicer.
    pub fn place(&self, k: usize, first: usize) -> Option<[f64; 4]> {
        let row = (k / self.columns).checked_sub(first).filter(|r| *r < self.rows)?;
        let col = k % self.columns;
        Some([PAD + col as f64 * (self.button.0 + self.gap), self.header + PAD + row as f64 * (self.button.1 + self.gap), self.button.0, self.button.1])
    }
    /// The last row that can be the first in view.
    pub fn last(&self) -> usize {
        self.total.saturating_sub(self.rows)
    }
    /// Button at that point.
    pub fn at(&self, x: f64, y: f64, first: usize, n: usize) -> Option<usize> {
        let first = first.min(self.last());
        (first * self.columns..n.min((first + self.rows) * self.columns)).find(|k| self.place(*k, first).is_some_and(|c| x >= c[0] && x < c[0] + c[2] && y >= c[1] && y < c[1] + c[3]))
    }
}
