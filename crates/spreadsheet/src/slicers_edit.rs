//! Clicking, creating and removing slicers. They are saved like Excel's: the box in the drawing,
//! its look in `xl/slicers` and what it filters in `xl/slicerCaches`.
use crate::edit::{err, Editor, R};
use crate::filter::{Criterion, Filter};
use crate::objects::{anchor, bbox, point};
use crate::pivot::{fields, Definition, Item};
use crate::slicers::{shared_items, Cross, Entry, Settings, Slicer, Source, MAX_COLUMNS, MAX_ITEMS, MAX_SLICERS, ROW, ROW_LIMITS, X14, X15};
use crate::structure::remove_part;
use crate::{Anchor, Content, Name, Object, Point, Workbook};
use ooxml::parts::{add_part, edit};
use ooxml::tree::{escape, Child, Tree};
use ooxml::Package;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write;
use std::sync::Arc;

pub(crate) const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const RELS: &str = "http://schemas.microsoft.com/office/2007/relationships";
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const EMU: f64 = 9525.;
/// Size of a new slicer in pixels.
const SIZE: (f64, f64) = (192., 265.);
/// Where the sheet and the workbook list the slicers, and their caches, of pivot tables and of
/// tables, and where a pivot cache keeps its number for them.
const SHEET_PIVOT: &str = "{A8765BA9-456A-4dab-B4F3-ACF838C121DE}";
const SHEET_TABLE: &str = "{3A4CF648-6AED-40f4-86FF-DC5316D8AED3}";
const BOOK_PIVOT: &str = "{BBE1A952-AA13-448e-AADC-164F8A28A991}";
const BOOK_TABLE: &str = "{46BE6895-7355-4a93-B00E-2C351335B9C9}";
const CACHE_ID: &str = "{725AE2AE-9491-48be-B2B4-4EB974FC3084}";
const TABLE_CACHE: &str = "{2F2917AC-EB37-4324-AD4E-5DD8C200BD13}";

/// The same for timelines, which only are of pivot tables.
const SHEET_TIME: &str = "{7E03D99C-DC04-49d9-9315-930204A7B6E9}";
const BOOK_TIME: &str = "{D0CA8CA8-9F24-4464-BF8E-62219DCF47F9}";
const RELS_TIME: &str = "http://schemas.microsoft.com/office/2011/relationships";
/// Size of a new timeline in pixels.
const SIZE_TIME: (f64, f64) = (350., 143.);

/// What new slicers filter: a table or a pivot table, by its sheet and place, and which of its
/// columns or fields.
#[derive(Clone, Debug, PartialEq)]
pub enum Of {
    Table { sheet: usize, table: usize, columns: Vec<usize> },
    Pivot { sheet: usize, pivot: usize, fields: Vec<usize> },
}

/// Adds `inner` to the `list` of the extension `uri` of the part, making what is missing.
pub(crate) fn add_extension(a: &mut Tree, uri: &str, ns: (&str, &str), list: &str, inner: &str) {
    let pre = match a.root.prefix() {
        "" => String::new(),
        p => format!("{p}:"),
    };
    let e = a.from_text(inner);
    if a.root.child("extLst").is_none() {
        let x = a.new(&format!("{pre}extLst"));
        a.root.children.push(Child::E(x));
    }
    let whole = {
        let mut x = a.new(&format!("{pre}ext"));
        x.set_attr("uri", uri);
        x.set_attr(&format!("xmlns:{}", ns.0), ns.1);
        x.children.push(Child::E(a.new(&format!("{}:{list}", ns.0))));
        x
    };
    let Some(all) = a.root.child_mut("extLst") else { return };
    let here = |x: &ooxml::tree::Elem| x.attr("uri").is_some_and(|u| u.eq_ignore_ascii_case(uri));
    if !all.elems().any(here) {
        all.children.push(Child::E(whole));
    }
    if let Some(l) = all.elems_mut().find(|x| here(x)).and_then(|x| x.child_mut(list)) {
        l.children.push(Child::E(e));
    }
}
/// Takes the entries with that relationship out of the lists of slicers, and what is left empty.
fn remove_extension(a: &mut Tree, list: &str, rel: &str) {
    // Wherever they are: what they lead to is not going to be there.
    a.root.walk_mut(&mut |l| {
        if l.is(list) {
            l.children.retain(|s| !matches!(s, Child::E(s) if s.attr("r:id").or_else(|| s.attr("id")).as_deref() == Some(rel)));
        }
    });
    let Some(all) = a.root.child_mut("extLst") else { return };
    all.children.retain_mut(|x| {
        let Child::E(x) = x else { return true };
        x.child(list).is_none_or(|l| l.elems().next().is_some())
    });
    if all.elems().next().is_none() {
        a.root.remove("extLst");
    }
}
fn free(q: &Package, base: &str) -> String {
    (1..).map(|i| format!("{base}{i}.xml")).find(|p| !q.exists(p)).unwrap_or_default()
}
fn rel_of(q: &mut Package, from: &str, part: &str) -> Option<String> {
    q.relationships(from).into_iter().find(|r| r.1.target.eq_ignore_ascii_case(part)).map(|r| r.0)
}
fn unique(base: &str, taken: &HashSet<String>, sep: &str) -> String {
    std::iter::once(base.to_string()).chain((1..).map(|n| format!("{base}{sep}{n}"))).find(|n| !taken.contains(&n.to_lowercase())).unwrap_or_default()
}

/// The items of each field in the cache of a pivot table, in the order that table counts them.
pub(crate) type Shared = BTreeMap<usize, Vec<String>>;

impl Editor {
    /// What a click on a button does: only it or, with `toggle`, it as well or no longer.
    pub fn choose_slicer(&mut self, l: &mut Workbook, i: usize, o: usize, n: usize, toggle: bool) -> R<()> {
        let s = l.slicer(i, o).cloned().ok_or("Esa segmentación ya no existe")?;
        let (v, missing) = l.slicer_entries(&s);
        let this = v.get(n).ok_or("Ese valor ya no está")?;
        let mut chosen: BTreeSet<String> = if toggle { v.iter().filter(|x| x.selected).map(|x| x.key.clone()).collect() } else { BTreeSet::new() };
        if toggle && missing {
            return Err("Hay demasiados valores distintos para elegir varios".into());
        }
        if !chosen.remove(&this.key) {
            chosen.insert(this.key.clone());
        }
        let all = chosen.is_empty() || (!missing && v.iter().all(|x| chosen.contains(&x.key)));
        let same = !toggle && v.iter().filter(|x| x.selected).map(|x| &x.key).eq([&this.key]);
        if same {
            return Ok(());
        }
        self.set_slicer(l, i, &s, (!all).then_some(chosen))
    }
    /// Shows everything again.
    pub fn clear_slicer(&mut self, l: &mut Workbook, i: usize, o: usize) -> R<()> {
        if l.slicer(i, o).is_some_and(|s| s.time.is_some()) {
            return self.choose_span(l, i, o, None, false);
        }
        let s = l.slicer(i, o).cloned().ok_or("Esa segmentación ya no existe")?;
        self.set_slicer(l, i, &s, None)
    }
    /// Changes how a slicer looks and orders its buttons.
    pub fn change_slicer(&mut self, l: &mut Workbook, i: usize, o: usize, new: &Settings) -> R<()> {
        let s = l.slicer(i, o).cloned().ok_or("Esa segmentación ya no existe")?;
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        if new.columns == 0 || new.columns > MAX_COLUMNS {
            return Err("El número de columnas va de 1 a 100".into());
        }
        if !(new.row >= ROW_LIMITS.0 && new.row <= ROW_LIMITS.1) {
            return Err("Ese alto no vale para los botones".into());
        }
        let was = Settings::of(&s);
        if was == *new {
            return Ok(());
        }
        if s.time.is_some() {
            return self.change_timeline(l, i, o, &s, new);
        }
        let focus = crate::Range::single(0, 0);
        self.whole(l, (i, focus), |e, l| {
            edit(&mut e.package, &s.part, |a| {
                let Some(x) = a.root.elems_mut().find(|x| x.is("slicer") && x.attr("name").is_some_and(|n| n.to_lowercase() == s.name.to_lowercase())) else { return Ok(()) };
                x.set_attr("caption", &new.caption);
                if new.show_caption { x.remove_attr("showCaption") } else { x.set_attr("showCaption", "0") };
                if new.columns == 1 { x.remove_attr("columnCount") } else { x.set_attr("columnCount", &new.columns.to_string()) };
                if new.row != was.row {
                    x.set_attr("rowHeight", &((new.row * EMU).round() as i64).to_string());
                }
                match &new.style {
                    Some(n) => x.set_attr("style", n),
                    None => x.remove_attr("style"),
                }
                Ok(())
            })
            .map_err(err)?;
            let ordered = (new.descending, new.cross) != (was.descending, was.cross);
            if ordered && e.package.exists(&s.cache_part) {
                edit(&mut e.package, &s.cache_part, |a| {
                    a.root.walk_mut(&mut |x| {
                        if x.is("tableSlicerCache") || x.is("tabular") {
                            if new.descending { x.set_attr("sortOrder", "descending") } else { x.remove_attr("sortOrder") };
                            match new.cross {
                                Cross::None => x.set_attr("crossFilter", "none"),
                                Cross::InPlace => x.set_attr("crossFilter", "showItemsWithNoData"),
                                Cross::AtBottom => x.remove_attr("crossFilter"),
                            }
                        }
                    });
                    Ok(())
                })
                .map_err(err)?;
            }
            // The order is of the cache: every slicer that uses it has it.
            for h in &mut l.sheets {
                let same: Vec<usize> = h.objects.iter().enumerate().filter(|(_, x)| matches!(&x.content, Content::Slicer(x) if x.cache.eq_ignore_ascii_case(&s.cache))).map(|x| x.0).collect();
                if same.is_empty() {
                    continue;
                }
                let h = Arc::make_mut(h);
                for k in same {
                    let Content::Slicer(x) = &mut h.objects[k].content else { continue };
                    let x = Arc::make_mut(x);
                    (x.descending, x.cross) = (new.descending, new.cross);
                }
            }
            if let Content::Slicer(x) = &mut Arc::make_mut(&mut l.sheets[i]).objects[o].content {
                let x = Arc::make_mut(x);
                (x.caption, x.show_caption, x.columns, x.row, x.style) = (new.caption.clone(), new.show_caption, new.columns, new.row, new.style.clone());
            }
            if let Source::Pivot { parts, .. } = &s.source {
                // Its buttons are kept in their order.
                let found = parts.first().and_then(|p| l.sheets.iter().enumerate().find_map(|(j, h)| Some((j, h.pivot_parts.iter().position(|x| x == p)?))));
                if let Some((j, k)) = found.filter(|_| ordered) {
                    let d = e.read_pivot(l, j, k)?;
                    e.sync_slicers(l, j, k, &d)?;
                }
            }
            Ok(())
        })
    }
    fn set_slicer(&mut self, l: &mut Workbook, i: usize, s: &Slicer, chosen: Option<BTreeSet<String>>) -> R<()> {
        match &s.source {
            Source::Unknown => Err("Esa segmentación filtra algo que aquí no se conoce".into()),
            Source::Table { table, column } => {
                let (j, k, col) = l.slicer_table(*table, *column).ok_or("La tabla de esa segmentación ya no existe")?;
                let t = &l.sheets[j].tables[k];
                if !t.header {
                    return Err("La tabla necesita su fila de encabezado para filtrarse".into());
                }
                let r = t.range;
                self.whole(l, (i, crate::Range::single(r.f0, col)), |s, l| {
                    if l.sheets[j].tables[k].filter.is_none() {
                        let mut v = l.sheets[j].tables.clone();
                        v[k].filter = Some(Filter { range: r, criteria: Default::default() });
                        s.swap_tables(l, j, v);
                    }
                    s.free_slicers(l, j)?;
                    s.unrecorded(|s| s.filter_table(l, j, k, col, chosen.map(|v| Criterion::Values(v.into_iter().collect()))))
                })
            }
            Source::Pivot { parts, field, .. } => {
                let focus = l.sheets.iter().enumerate().find_map(|(j, h)| Some((j, h.pivots[h.pivot_parts.iter().position(|p| parts.contains(p))?]))).ok_or("La tabla dinámica de esa segmentación ya no existe")?;
                self.whole(l, focus, |s, l| {
                    for part in parts {
                        let Some((j, k)) = l.sheets.iter().enumerate().find_map(|(j, h)| Some((j, h.pivot_parts.iter().position(|p| p == part)?))) else { continue };
                        let mut d = s.read_pivot(l, j, k)?;
                        let c = place(l, &d, field).ok_or("La tabla dinámica ya no tiene ese campo")?;
                        d.hidden.remove(&c);
                        if let Some(v) = &chosen {
                            d.hidden.insert(c, crate::pivot::all_items(l, &d, c).iter().map(Item::key).filter(|x| !v.contains(x)).collect());
                        }
                        s.unrecorded(|s| s.change_pivot(l, j, k, &d))?;
                    }
                    Ok(())
                })
            }
        }
    }
    /// The slicers of the sheet keep their size when rows are hidden: their anchor no longer
    /// follows the cell where they ended.
    pub(crate) fn free_slicers(&mut self, l: &Workbook, i: usize) -> R<()> {
        let h = &l.sheets[i];
        let v: Vec<(usize, [f64; 4])> = h.objects.iter().filter(|o| matches!(o.content, Content::Slicer(_))).map(|o| (o.n, bbox(h, &o.anchor))).collect();
        let Some(d) = self.drawing(i).filter(|_| !v.is_empty()) else { return Ok(()) };
        let mut a = Tree::read(&self.package.part(&d).map_err(err)?).map_err(err)?;
        let mut changed = false;
        for (n, c) in v {
            let Some(e) = anchor(&mut a, n).filter(|e| e.is("twoCellAnchor")) else { continue };
            let pre = match e.prefix() {
                "" => String::new(),
                p => format!("{p}:"),
            };
            let id = e.id;
            let mut x = a.new(&format!("{pre}ext"));
            x.set_attr("cx", &((c[2] * EMU) as i64).to_string());
            x.set_attr("cy", &((c[3] * EMU) as i64).to_string());
            let Some(e) = a.root.elems_mut().find(|e| e.id == id) else { continue };
            e.remove_attr("editAs");
            e.name = format!("{pre}oneCellAnchor").into();
            if let Some(to) = e.children.iter_mut().find(|x| matches!(x, Child::E(x) if x.is("to"))) {
                *to = Child::E(x);
            }
            changed = true;
        }
        if changed {
            self.package.set(&d, a.write());
        }
        Ok(())
    }

    /// New slicers, side by side at the right of what they filter. Returns their sheet and which
    /// objects they are.
    pub fn insert_slicers(&mut self, l: &mut Workbook, of: &Of) -> R<(usize, Vec<usize>)> {
        self.insert_filters(l, of, false)
    }
    /// The same with timelines, of fields of dates of a pivot table.
    pub fn insert_timelines(&mut self, l: &mut Workbook, sheet: usize, pivot: usize, fields: &[usize]) -> R<(usize, Vec<usize>)> {
        if l.f1904 {
            return Err("Las escalas de tiempo necesitan un libro que cuente las fechas desde 1900".into());
        }
        self.insert_filters(l, &Of::Pivot { sheet, pivot, fields: fields.to_vec() }, true)
    }
    fn insert_filters(&mut self, l: &mut Workbook, of: &Of, time: bool) -> R<(usize, Vec<usize>)> {
        if self.is_csv() {
            return Err("Un CSV no guarda segmentaciones: guárdalo como Excel".into());
        }
        let (i, range, which) = match of {
            Of::Table { sheet, table, columns } => {
                let t = l.sheets.get(*sheet).and_then(|h| h.tables.get(*table)).ok_or("Esa tabla ya no existe")?;
                if !t.header {
                    return Err("La tabla necesita su fila de encabezado para filtrarse".into());
                }
                (*sheet, t.range, columns)
            }
            Of::Pivot { sheet, pivot, fields } => (*sheet, *l.sheets.get(*sheet).and_then(|h| h.pivots.get(*pivot)).ok_or("Esa tabla dinámica ya no existe")?, fields),
        };
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        if which.is_empty() {
            return Err("Elige al menos una columna".into());
        }
        if l.sheets.iter().flat_map(|h| &h.objects).filter(|o| matches!(o.content, Content::Slicer(_))).count() + which.len() > MAX_SLICERS {
            return Err("El libro ya tiene demasiadas segmentaciones".into());
        }
        self.whole(l, (i, range), |s, l| {
            let mut out = vec![];
            match of {
                Of::Table { table, columns, .. } => {
                    for c in columns {
                        let t = &l.sheets[i].tables[*table];
                        let (caption, column) = t.columns.get(*c).cloned().zip(t.column_ids.get(*c).copied()).ok_or("Esa columna no es de la tabla")?;
                        out.push(s.insert_slicer(l, i, range, &caption, Source::Table { table: t.id, column }, false)?);
                    }
                }
                Of::Pivot { pivot, fields: which, .. } => {
                    let d = s.read_pivot(l, i, *pivot)?;
                    if which.iter().any(|c| d.calculated(*c).is_some()) {
                        return Err("Un campo calculado solo puede ir en los valores".into());
                    }
                    if time && which.iter().any(|c| !l.date_fields(&d).contains(c)) {
                        return Err("Una escala de tiempo necesita un campo que solo tenga fechas".into());
                    }
                    s.unrecorded(|s| s.write_pivot(l, i, *pivot, &d, which))?;
                    // Where it is after computing it again.
                    let (range, part, names) = (l.sheets[i].pivots[*pivot], l.sheets[i].pivot_parts[*pivot].clone(), fields(l, &d));
                    for c in which {
                        let field = names.get(*c).cloned().ok_or("La tabla dinámica ya no tiene ese campo")?;
                        out.push(s.insert_slicer(l, i, range, &field, Source::Pivot { parts: vec![part.clone()], field: field.clone(), items: Default::default() }, time)?);
                    }
                    if time {
                        // Its dates are written as dates, now that a timeline needs them.
                        s.unrecorded(|s| s.change_pivot(l, i, *pivot, &d))?;
                    }
                    s.sync_slicers(l, i, *pivot, &d)?;
                }
            }
            Ok((i, out))
        })
    }
    fn insert_slicer(&mut self, l: &mut Workbook, i: usize, r: crate::Range, caption: &str, source: Source, time: bool) -> R<usize> {
        let size = if time { SIZE_TIME } else { SIZE };
        self.package.refresh();
        let h = l.sheets[i].clone();
        let (x0, y) = (h.width.pos(r.c1 + 1) + 20., h.height.pos(r.f0));
        let mut x = x0;
        while let Some(c) = h.objects.iter().map(|o| bbox(&h, &o.anchor)).find(|c| c[0] < x + size.0 && c[0] + c[2] > x && c[1] < y + size.1 && c[1] + c[3] > y) {
            x = c[0] + c[2] + 12.;
        }
        let p = point(&h, x, y);
        let (sheet, book) = (self.parts[i].clone(), self.workbook_part.clone());
        // Names that no other slicer, cache or defined name has.
        let (mut names, mut caches) = (HashSet::new(), HashSet::new());
        for q in self.package.names().filter(|n| n.starts_with("xl/slicer") || n.starts_with("xl/timeline")).map(String::from).collect::<Vec<_>>() {
            let Ok(n) = self.package.xml(&q) else { continue };
            if n.is("slicerCacheDefinition") || n.is("timelineCacheDefinition") {
                caches.extend(n.attr("name").map(str::to_lowercase));
            }
            names.extend(n.children.iter().filter(|s| s.is("slicer") || s.is("timeline")).filter_map(|s| s.attr("name").map(str::to_lowercase)));
        }
        caches.extend(l.names.iter().map(|n| n.name.to_lowercase()));
        let name = unique(caption, &names, " ");
        let clean: String = caption.chars().map(|c| if c.is_alphanumeric() || c == '.' { c } else { '_' }).collect();
        let cache = unique(&format!("{}_{clean}", if time { "NativeTimeline" } else { "Slicer" }), &caches, "");
        let of_table = matches!(source, Source::Table { .. });

        // What it filters.
        let (root, own) = if time { ("timelineCacheDefinition", X15) } else { ("slicerCacheDefinition", X14) };
        let mut o = format!("{HEADER}<{root} xmlns=\"{own}\" xmlns:mc=\"{MC}\" mc:Ignorable=\"x\" xmlns:x=\"{M}\" name=\"{}\" sourceName=\"{}\">", escape(&cache), escape(caption));
        match &source {
            Source::Table { table, column } => {
                let _ = write!(o, "<extLst><x:ext uri=\"{TABLE_CACHE}\" xmlns:x15=\"{X15}\"><x15:tableSlicerCache tableId=\"{table}\" column=\"{column}\"/></x:ext></extLst>");
            }
            Source::Pivot { parts, .. } => {
                let ids = self.package.xml(&book).map_err(err)?;
                let id = ids.child("sheets").and_then(|s| s.all_items("sheet").nth(i)?.num::<u32>("sheetId")).unwrap_or(i as u32 + 1);
                o.push_str("<pivotTables>");
                for p in parts {
                    let n = self.package.xml(p).map_err(err)?;
                    let _ = write!(o, "<pivotTable tabId=\"{id}\" name=\"{}\"/>", escape(n.attr("name").unwrap_or_default()));
                }
                // The items are written when it is filled in.
                o.push_str("</pivotTables>");
                o.push_str(if time { "<state minimalRefreshVersion=\"6\" lastRefreshVersion=\"6\" pivotCacheId=\"1\" filterType=\"unknown\"><bounds startDate=\"2000-01-01T00:00:00\" endDate=\"2001-01-01T00:00:00\"/></state>" } else { "<data><tabular pivotCacheId=\"1\"/></data>" });
            }
            Source::Unknown => {}
        }
        let _ = write!(o, "</{root}>");
        let (kind, rels) = if time { ("timeline", RELS_TIME) } else { ("slicer", RELS) };
        let cache_part = free(&self.package, &format!("xl/{kind}Caches/{kind}Cache"));
        let rel = add_part(&mut self.package, &book, &cache_part, o.into_bytes(), &format!("{rels}/{kind}Cache"), &format!("application/vnd.ms-excel.{kind}Cache+xml")).map_err(err)?;
        self.workbook_xml(|a| {
            if time {
                let inner = format!("<x15:timelineCacheRef xmlns:x15=\"{X15}\" xmlns:r=\"{RNS}\" r:id=\"{rel}\"/>");
                return add_extension(a, BOOK_TIME, ("x15", X15), "timelineCacheRefs", &inner);
            }
            let inner = format!("<x14:slicerCache xmlns:x14=\"{X14}\" xmlns:r=\"{RNS}\" r:id=\"{rel}\"/>");
            let (uri, ns) = if of_table { (BOOK_TABLE, ("x15", X15)) } else { (BOOK_PIVOT, ("x14", X14)) };
            add_extension(a, uri, ns, "slicerCaches", &inner);
        })?;
        // Excel wants a name for each cache.
        let entry = Name { name: cache.clone(), sheet: None, formula: "#N/A".into() };
        self.write_names(l, None, Some(&entry))?;

        // Its look, in the part of the sheet for slicers of its kind.
        let uri = if time { SHEET_TIME } else if of_table { SHEET_TABLE } else { SHEET_PIVOT };
        let more = if time { "level=\"2\" selectionLevel=\"2\"".to_string() } else { format!("rowHeight=\"{ROW}\"") };
        let look = format!("<{kind} xmlns=\"{own}\" name=\"{}\" cache=\"{}\" caption=\"{}\" {more}/>", escape(&name), escape(&cache), escape(caption));
        let known = h.objects.iter().find_map(|o| match &o.content {
            Content::Slicer(s) if !s.part.is_empty() && s.time.is_some() == time && matches!(s.source, Source::Table { .. }) == of_table => Some(s.part.clone()),
            _ => None,
        });
        let part = match known {
            Some(part) => {
                edit(&mut self.package, &part, |a| {
                    let mut e = a.from_text(&look);
                    // In the namespace of the part, that says it already.
                    e.remove_attr("xmlns");
                    let pre = a.root.prefix().to_string();
                    if !pre.is_empty() {
                        e.name = format!("{pre}:{kind}").into();
                    }
                    // All of them have an identifier, or none does.
                    if let Some(k) = a.root.elems().find_map(|s| s.list().into_iter().find(|x| x.0.ends_with(":uid")).map(|x| x.0.to_string())) {
                        let n = a.root.elems().count() as u32 + 1;
                        e.set_attr(&k, &format!("{{{:08X}-0000-4000-8000-{:012X}}}", crate::slicers::hash(&name), n));
                    }
                    a.root.children.push(Child::E(e));
                    Ok(())
                })
                .map_err(err)?;
                part
            }
            None => {
                let part = free(&self.package, &format!("xl/{kind}s/{kind}"));
                let x = format!("{HEADER}<{kind}s xmlns=\"{own}\" xmlns:mc=\"{MC}\" mc:Ignorable=\"x\" xmlns:x=\"{M}\">{}</{kind}s>", look.replacen(&format!(" xmlns=\"{own}\""), "", 1));
                let rel = add_part(&mut self.package, &sheet, &part, x.into_bytes(), &format!("{rels}/{kind}"), &format!("application/vnd.ms-excel.{kind}+xml")).map_err(err)?;
                self.tail(l, i, |a, _| {
                    if time {
                        add_extension(a, uri, ("x15", X15), "timelineRefs", &format!("<x15:timelineRef xmlns:x15=\"{X15}\" xmlns:r=\"{RNS}\" r:id=\"{rel}\"/>"));
                        return Ok(());
                    }
                    add_extension(a, uri, ("x14", X14), "slicerList", &format!("<x14:slicer xmlns:x14=\"{X14}\" xmlns:r=\"{RNS}\" r:id=\"{rel}\"/>"));
                    Ok(())
                })?;
                part
            }
        };
        let n = self.draw_slicer(i, &name, p, of_table, time)?;
        let mut s = Slicer { source, caption: caption.into(), time: time.then(Default::default), ..Slicer::named(&name) };
        (s.cache, s.part, s.cache_part) = (cache, part, cache_part);
        let h = Arc::make_mut(&mut l.sheets[i]);
        h.objects.push(Object { anchor: Anchor::OneCell(p, size.0, size.1), content: Content::Slicer(Arc::new(s)), n });
        Ok(h.objects.len() - 1)
    }
    /// Its place in the drawing. Programs that do not know slicers show a box with its name.
    fn draw_slicer(&mut self, i: usize, name: &str, p: Point, of_table: bool, time: bool) -> R<usize> {
        let size = if time { SIZE_TIME } else { SIZE };
        let drawing = self.drawing_part(i)?;
        edit(&mut self.package, &drawing, |a| {
            let mut id = 1;
            a.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
            let (cx, cy) = ((size.0 * EMU) as i64, (size.1 * EMU) as i64);
            let tsle = "http://schemas.microsoft.com/office/drawing/2012/timeslicer";
            let (need, ns) = if time { ("tsle", tsle) } else if of_table { ("sle15", "http://schemas.microsoft.com/office/drawing/2012/slicer") } else { ("a14", "http://schemas.microsoft.com/office/drawing/2010/main") };
            let (sle, tag) = if time { (tsle, "timeslicer") } else { ("http://schemas.microsoft.com/office/drawing/2010/slicer", "slicer") };
            let text = escape(name);
            let e = a.from_text(&format!(
                "<xdr:oneCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:ext cx=\"{cx}\" cy=\"{cy}\"/>\
                 <mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:{need}=\"{ns}\" Requires=\"{need}\"><xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{id}\" name=\"{text}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"{sle}\"><sle:{tag} xmlns:sle=\"{sle}\" name=\"{text}\"/></a:graphicData></a:graphic></xdr:graphicFrame></mc:Choice>\
                 <mc:Fallback><xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"0\" name=\"\"/><xdr:cNvSpPr><a:spLocks noTextEdit=\"1\"/></xdr:cNvSpPr></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:ln w=\"1\"><a:solidFill><a:srgbClr val=\"808080\"/></a:solidFill></a:ln></xdr:spPr><xdr:txBody><a:bodyPr vertOverflow=\"clip\" horzOverflow=\"clip\"/><a:lstStyle/><a:p><a:r><a:rPr sz=\"1100\"/><a:t>{text}</a:t></a:r></a:p></xdr:txBody></xdr:sp></mc:Fallback></mc:AlternateContent><xdr:clientData/></xdr:oneCellAnchor>",
                p.col,
                (p.dx * EMU) as i64,
                p.row,
                (p.dy * EMU) as i64,
            ));
            a.root.children.push(Child::E(e));
            Ok(a.root.elems().count() - 1)
        })
        .map_err(err)
    }

    /// Takes away the slicer that object `o` is, with everything of it in the file. What it
    /// filtered stays filtered, like in Excel.
    pub(crate) fn remove_slicer(&mut self, l: &mut Workbook, i: usize, o: usize) -> R<()> {
        let s = l.slicer(i, o).cloned().ok_or("Esa segmentación ya no existe")?;
        self.unrecorded(|e| e.remove_anchor(l, i, o))?;
        let sheet = self.parts[i].clone();
        if self.package.exists(&s.part) {
            let left = edit(&mut self.package, &s.part, |a| {
                a.root.children.retain(|x| !matches!(x, Child::E(e) if e.attr("name").is_some_and(|n| n.to_lowercase() == s.name.to_lowercase())));
                Ok(a.root.elems().next().is_some())
            })
            .map_err(err)?;
            if !left {
                if let Some(rel) = rel_of(&mut self.package, &sheet, &s.part) {
                    self.tail(l, i, |a, _| {
                        remove_extension(a, if s.time.is_some() { "timelineRefs" } else { "slicerList" }, &rel);
                        Ok(())
                    })?;
                }
                remove_part(&mut self.package, &sheet, &s.part).map_err(err)?;
            }
        }
        self.drop_caches(l, &[(s.cache.clone(), s.cache_part.clone())])
    }
    /// Removes those caches, by name and part, if no slicer uses them any more.
    pub(crate) fn drop_caches(&mut self, l: &mut Workbook, v: &[(String, String)]) -> R<()> {
        let mut used = HashSet::new();
        for p in self.package.names().filter(|n| n.starts_with("xl/slicers/") || n.starts_with("xl/timelines/")).map(String::from).collect::<Vec<_>>() {
            if let Ok(n) = self.package.xml(&p) {
                used.extend(n.children.iter().filter_map(|s| s.attr("cache").map(str::to_lowercase)));
            }
        }
        let book = self.workbook_part.clone();
        for (name, part) in v {
            if part.is_empty() || !self.package.exists(part) || used.contains(&name.to_lowercase()) {
                continue;
            }
            if let Some(rel) = rel_of(&mut self.package, &book, part) {
                self.workbook_xml(|a| {
                    remove_extension(a, "slicerCaches", &rel);
                    remove_extension(a, "timelineCacheRefs", &rel);
                })?;
            }
            remove_part(&mut self.package, &book, part).map_err(err)?;
            if l.names.iter().any(|n| n.sheet.is_none() && n.name.eq_ignore_ascii_case(name)) {
                self.write_names(l, Some(&(name.clone(), None)), None)?;
            }
        }
        Ok(())
    }
    /// The slicers whose table or column is gone go with it.
    pub(crate) fn tidy_slicers(&mut self, l: &mut Workbook) -> R<()> {
        while let Some((i, o)) = l.sheets.iter().enumerate().find_map(|(i, h)| {
            let o = h.objects.iter().position(|o| matches!(&o.content, Content::Slicer(s) if matches!(s.source, Source::Table { table, column } if l.slicer_table(table, column).is_none())))?;
            Some((i, o))
        }) {
            self.remove_slicer(l, i, o)?;
        }
        Ok(())
    }
    /// The slicers of a pivot table that has been removed: those without any other go too.
    pub(crate) fn leave_pivot(&mut self, l: &mut Workbook, part: &str, name: &str) -> R<()> {
        for i in 0..l.sheets.len() {
            let mut o = 0;
            while o < l.sheets[i].objects.len() {
                let Some(s) = l.slicer(i, o).cloned() else {
                    o += 1;
                    continue;
                };
                let Source::Pivot { parts, field, items } = &s.source else {
                    o += 1;
                    continue;
                };
                if !parts.iter().any(|p| p == part) {
                    o += 1;
                    continue;
                }
                let left: Vec<String> = parts.iter().filter(|p| *p != part).cloned().collect();
                if left.is_empty() {
                    self.remove_slicer(l, i, o)?;
                    continue;
                }
                edit(&mut self.package, &s.cache_part, |a| {
                    if let Some(p) = a.root.child_mut("pivotTables") {
                        p.children.retain(|x| !matches!(x, Child::E(e) if e.attr("name").is_some_and(|n| n == name)));
                    }
                    Ok(())
                })
                .map_err(err)?;
                let source = Source::Pivot { parts: left, field: field.clone(), items: items.clone() };
                if let Content::Slicer(x) = &mut Arc::make_mut(&mut l.sheets[i]).objects[o].content {
                    Arc::make_mut(x).source = source;
                }
                o += 1;
            }
        }
        Ok(())
    }

    /// The fields of a pivot table that have a slicer.
    pub(crate) fn sliced(&self, l: &Workbook, part: &str, d: &Definition) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        for o in l.sheets.iter().flat_map(|h| &h.objects) {
            if let Content::Slicer(s) = &o.content {
                if let Source::Pivot { parts, field, .. } = &s.source {
                    if parts.iter().any(|p| p == part) {
                        out.extend(place(l, d, field));
                    }
                }
            }
        }
        out
    }
    /// Those that have a timeline: their dates are written as such.
    pub(crate) fn timed(&self, l: &Workbook, part: &str, d: &Definition) -> BTreeSet<usize> {
        let of = |s: &Slicer| match &s.source {
            Source::Pivot { parts, field, .. } if s.time.is_some() && parts.iter().any(|p| p == part) => place(l, d, field),
            _ => None,
        };
        l.sheets.iter().flat_map(|h| &h.objects).filter_map(|o| if let Content::Slicer(s) = &o.content { of(s) } else { None }).collect()
    }
    /// Brings the slicers of a pivot table up to date with it, in the model and in the file.
    pub(crate) fn sync_slicers(&mut self, l: &mut Workbook, sheet: usize, k: usize, d: &Definition) -> R<()> {
        let part = l.sheets[sheet].pivot_parts[k].clone();
        let mut found = vec![];
        for (i, h) in l.sheets.iter().enumerate() {
            for (o, x) in h.objects.iter().enumerate() {
                if let Content::Slicer(s) = &x.content {
                    if matches!(&s.source, Source::Pivot { parts, .. } if parts.first() == Some(&part)) {
                        found.push((i, o, s.clone()));
                    }
                }
            }
        }
        if found.is_empty() {
            return Ok(());
        }
        let Some(cache) = self.package.relationships(&part).into_values().find(|r| r.kind == "pivotCacheDefinition").map(|r| r.target) else { return Ok(()) };
        let id = self.cache_number(&cache)?;
        for (i, o, s) in found {
            let Source::Pivot { parts, field, .. } = &s.source else { continue };
            let Some(c) = place(l, d, field) else { continue };
            let (list, out) = if s.time.is_some() {
                d.days(l, c)
            } else {
                (crate::pivot::items_with_data(l, d, c).into_iter().map(|x| (x.0, x.1 == Some(true))).collect(), d.hidden.get(&c).cloned().unwrap_or_default())
            };
            let mut entries = s.of_items(&list, Some(&out));
            l.name_items(d, c, &list, &mut entries);
            if s.time.is_some() {
                let source = Source::Pivot { parts: parts.clone(), field: field.clone(), items: Arc::new(entries) };
                let s = Slicer { source: source.clone(), ..(*s).clone() };
                self.write_state(&s, id, sheet, c)?;
                if let Content::Slicer(x) = &mut Arc::make_mut(&mut l.sheets[i]).objects[o].content {
                    Arc::make_mut(x).source = source;
                }
                continue;
            }
            let shared: Vec<String> = shared_items(&mut self.package, &cache, field, true).iter().map(Item::key).collect();
            // The first group is that of the blanks if there are no dates or numbers before it.
            let shared: Vec<String> = shared.into_iter().enumerate().map(|(i, k)| if i == 0 && k == "(blank)" { String::new() } else { k }).collect();
            let index: std::collections::HashMap<&str, usize> = shared.iter().enumerate().rev().map(|(x, k)| (k.as_str(), x)).collect();
            let mut x = String::new();
            // At least one has to be selected.
            let (mut n, none) = (0, !entries.iter().any(|e| e.selected));
            for e in entries.iter().take(MAX_ITEMS) {
                let Some(k) = index.get(e.key.as_str()) else { continue };
                n += 1;
                let _ = write!(x, "<i x=\"{k}\"{}{}/>", if e.selected || none { " s=\"1\"" } else { "" }, if e.data { "" } else { " nd=\"1\"" });
            }
            if self.package.exists(&s.cache_part) {
                edit(&mut self.package, &s.cache_part, |a| {
                    let mut list = a.from_text(&format!("<items xmlns=\"{X14}\" count=\"{n}\">{x}</items>"));
                    let Some(t) = a.root.child_mut("data").and_then(|d| d.child_mut("tabular")) else { return Ok(()) };
                    t.set_attr("pivotCacheId", &id.to_string());
                    let pre = t.prefix().to_string();
                    list.remove_attr("xmlns");
                    if !pre.is_empty() {
                        list.walk_mut(&mut |e| e.name = format!("{pre}:{}", e.local()).into());
                    }
                    t.remove("items");
                    if n > 0 {
                        t.children.insert(0, Child::E(list));
                    }
                    Ok(())
                })
                .map_err(err)?;
            }
            let source = Source::Pivot { parts: parts.clone(), field: field.clone(), items: Arc::new(entries) };
            if let Content::Slicer(x) = &mut Arc::make_mut(&mut l.sheets[i]).objects[o].content {
                Arc::make_mut(x).source = source;
            }
        }
        Ok(())
    }
    /// The number by which slicers know a pivot cache, given now if it has none.
    fn cache_number(&mut self, cache: &str) -> R<u32> {
        let mut top = 0;
        for p in self.package.names().filter(|n| n.starts_with("xl/pivotcache/") && n.contains("definition")).map(String::from).collect::<Vec<_>>() {
            let Ok(n) = self.package.xml(&p) else { continue };
            let Some(x) = n.child("extLst").and_then(|x| x.find("pivotCacheDefinition")).and_then(|x| x.num::<u32>("pivotCacheId")).filter(|x| *x > 0) else { continue };
            if p.eq_ignore_ascii_case(cache) {
                return Ok(x);
            }
            top = top.max(x);
        }
        let id = top.saturating_add(1);
        edit(&mut self.package, cache, |a| {
            let pre = match a.root.prefix() {
                "" => String::new(),
                p => format!("{p}:"),
            };
            if a.root.child("extLst").is_none() {
                let x = a.new(&format!("{pre}extLst"));
                a.root.children.push(Child::E(x));
            }
            let mut x = a.new(&format!("{pre}ext"));
            x.set_attr("uri", CACHE_ID);
            x.set_attr("xmlns:x14", X14);
            let mut e = a.new("x14:pivotCacheDefinition");
            e.set_attr("pivotCacheId", &id.to_string());
            x.children.push(Child::E(e));
            if let Some(all) = a.root.child_mut("extLst") {
                all.children.retain(|x| !matches!(x, Child::E(e) if e.attr("uri").is_some_and(|u| u.eq_ignore_ascii_case(CACHE_ID))));
                all.children.push(Child::E(x));
            }
            Ok(())
        })
        .map_err(err)?;
        Ok(id)
    }
    /// Makes sure that a pivot cache has those items of its fields, without moving the ones it
    /// had, and the groups of `d`. Returns the keys of all the items of those fields.
    pub(crate) fn extend_cache(&mut self, l: &Workbook, cache: &str, d: &Definition, calc: &crate::pivot::Calc, timed: &BTreeSet<usize>) -> R<Shared> {
        let names = fields(l, d);
        let moved = if l.f1904 { 1462. } else { 0. };
        let dates_of: BTreeSet<usize> = timed.iter().copied().chain((0..d.width()).filter(|c| !d.units(*c).is_empty())).collect();
        let timed = &dates_of;
        let items: BTreeMap<usize, &Vec<Item>> = ooxml::light_sort::small_map(calc.items.iter().filter(|x| d.by(*x.0).is_none()).chain(&calc.raw).map(|x| (*x.0, x.1)));
        let (out, grown) = edit(&mut self.package, cache, |a| {
            a.root.set_attr("refreshOnLoad", "1");
            let (mut out, mut grown) = (Shared::new(), false);
            let mut lists: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
            for (c, wanted) in &items {
                let mut fresh = vec![];
                let field = |a: &mut Tree| -> Option<u32> { a.root.child_mut("cacheFields")?.elems_mut().filter(|e| e.is("cacheField")).nth(*c).map(|e| e.id) };
                let Some(id) = field(a) else { continue };
                let find = |a: &Tree| a.root.child("cacheFields").and_then(|f| f.elems().find(|e| e.id == id)).and_then(|f| f.child("sharedItems")).cloned();
                let mut shared = match find(a) {
                    Some(s) => s,
                    None => {
                        let pre = a.root.prefix().to_string();
                        a.new(&if pre.is_empty() { "sharedItems".to_string() } else { format!("{pre}:sharedItems") })
                    }
                };
                let as_dates = timed.contains(c) && !shared.elems().any(|e| e.is("d"));
                let mut all: Vec<Item> = shared.elems().map(|e| match crate::pivot_edit::item_of(e.local(), e.attr("v").as_deref()) {
                    Item::Num(n) if e.is("d") => Item::Num(n - moved),
                    x => x,
                }).collect();
                let dates = as_dates || shared.elems().any(|e| e.is("d"));
                let mut keys: Vec<String> = all.iter().map(Item::key).collect();
                let known: HashSet<String> = keys.iter().cloned().collect();
                for x in wanted.iter() {
                    if !known.contains(&x.key()) {
                        fresh.push(x.clone());
                    }
                }
                if !fresh.is_empty() || as_dates {
                    grown = true;
                    let pre = match shared.prefix() {
                        "" => String::new(),
                        p => format!("{p}:"),
                    };
                    for x in &fresh {
                        let (n, v) = match x {
                            Item::Num(n) if dates && *n >= 1. => ("d", Some(crate::timelines::iso_time(*n + moved))),
                            Item::Num(n) => ("n", Some(n.to_string())),
                            Item::Txt(t) | Item::Group(_, t) => ("s", Some(t.clone())),
                            Item::Log(b) => ("b", Some((*b as u8).to_string())),
                            Item::Error(e) => ("e", Some(crate::ERRORS.get(*e as usize).map_or("#N/A", |x| x.0).to_string())),
                            Item::Empty => ("m", None),
                        };
                        let mut e = a.new(&format!("{pre}{n}"));
                        if let Some(v) = v {
                            e.set_attr("v", &v);
                        }
                        shared.children.push(Child::E(e));
                        keys.push(x.key());
                    }
                    all.extend(fresh);
                    if timed.contains(c) {
                        crate::timelines::date_items(&mut shared, &all, l.f1904);
                    }
                    shared.set_attr("count", &all.len().to_string());
                    if !dates {
                        for k in ["containsSemiMixedTypes", "containsNonDate", "containsString", "containsMixedTypes", "containsNumber", "containsInteger", "minValue", "maxValue", "containsBlank", "longText"] {
                            shared.remove_attr(k);
                        }
                        for (k, v) in crate::pivot_edit::shared_attrs(&all) {
                            shared.set_attr(k, &v);
                        }
                    }
                    if let Some(f) = a.root.child_mut("cacheFields").and_then(|f| f.elems_mut().find(|e| e.id == id)) {
                        if timed.contains(c) {
                            f.set_attr("numFmtId", "14");
                        }
                        f.remove("sharedItems");
                        f.children.insert(0, Child::E(shared));
                    }
                }
                out.insert(*c, keys);
                if calc.raw.contains_key(c) {
                    lists.insert(*c, all);
                }
            }
            // Its groups, and the fields that are only groups.
            let pre = match a.root.prefix() {
                "" => String::new(),
                p => format!("{p}:"),
            };
            for f in 0..names.len() {
                let column = d.column(f);
                let shared = lists.get(&column).map_or(&[][..], |v| v);
                let x = crate::pivot::group_xml(d, f, shared, calc, l.f1904).map_err(ooxml::Error::Corrupt)?;
                let own = (f >= d.width()).then(|| {
                    let mut e = a.new(&format!("{pre}cacheField"));
                    e.set_attr("name", &names[f]);
                    e.set_attr("numFmtId", "0");
                    e.set_attr("databaseField", "0");
                    e
                });
                let group = (!x.is_empty()).then(|| {
                    let mut e = a.from_text(&crate::pivot_edit::in_main(&x, &pre));
                    e.remove_attr(&if pre.is_empty() { "xmlns".to_string() } else { format!("xmlns:{}", pre.trim_end_matches(':')) });
                    e
                });
                let Some(list) = a.root.child_mut("cacheFields") else { break };
                let here = list.elems().filter(|e| e.is("cacheField")).count();
                if let Some(own) = own.filter(|_| f >= here) {
                    list.children.push(Child::E(own));
                }
                let Some(e) = list.elems_mut().filter(|e| e.is("cacheField")).nth(f) else { continue };
                if f >= d.width() {
                    e.set_attr("name", &names[f]);
                    match d.calculated(f) {
                        Some(x) => {
                            e.set_attr("formula", x);
                            e.remove("sharedItems");
                        }
                        None => e.remove_attr("formula"),
                    }
                }
                e.remove("fieldGroup");
                if let Some(g) = group {
                    let at = e.children.iter().position(|x| matches!(x, Child::E(x) if x.is("sharedItems"))).map_or(0, |k| k + 1);
                    e.children.insert(at, Child::E(g));
                }
                if d.by(f).is_some() {
                    out.insert(f, calc.items.get(&f).into_iter().flatten().map(Item::key).collect());
                }
            }
            if let Some(list) = a.root.child_mut("cacheFields") {
                let mut k = 0;
                list.children.retain(|x| {
                    k += matches!(x, Child::E(e) if e.is("cacheField")) as usize;
                    k <= names.len()
                });
                list.set_attr("count", &names.len().to_string());
            }
            if grown {
                a.root.set_attr("recordCount", "0");
            }
            Ok((out, grown))
        })
        .map_err(err)?;
        if grown {
            // Its copy of the data counts those items in another way: it is made again on opening.
            if let Some(r) = self.package.relationships(cache).into_values().find(|r| r.kind == "pivotCacheRecords") {
                self.package.set(&r.target, format!("{HEADER}<pivotCacheRecords xmlns=\"{M}\" xmlns:r=\"{RNS}\" count=\"0\"/>").into_bytes());
            }
        }
        Ok(out)
    }
}

/// The field of the source with that name.
pub(crate) fn place(l: &Workbook, d: &Definition, field: &str) -> Option<usize> {
    let field = field.trim().to_lowercase();
    fields(l, d).iter().position(|n| n.to_lowercase() == field)
}

impl Workbook {
    /// Numbers of a field are shown as its column shows them.
    pub(crate) fn name_items(&self, d: &Definition, c: usize, list: &[(Item, bool)], entries: &mut [Entry]) {
        if d.by(c).is_some() {
            return;
        }
        let h = &self.sheets[d.sheet];
        let col = d.origin.c0 + c as u32;
        let Some(style) = (d.origin.f0 + 1..=d.origin.f1.min(d.origin.f0 + 200)).find_map(|f| h.cell(f, col).filter(|x| x.kind == crate::Kind::Num)).map(|x| x.style) else { return };
        let format = self.styles.format(style);
        let numbers: std::collections::HashMap<String, f64> = list.iter().filter_map(|(x, _)| if let Item::Num(v) = x { Some((x.key(), *v)) } else { None }).collect();
        for e in entries {
            if let Some(v) = numbers.get(&e.key) {
                e.text = format.number(*v, self.f1904).text.replace('\u{2007}', " ").trim().to_string();
            }
        }
    }
}

#[cfg(test)]
#[path = "slicers_tests.rs"]
mod tests;
