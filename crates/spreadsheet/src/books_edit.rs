//! Changing the links to other workbooks, and writing them down.
use super::*;
use crate::edit::{err, Content, Editor};
use crate::recalc::Pos;
use crate::structure::{remove_part, WORKBOOK};
use ooxml::parts::{add_part, edit, rels_path};
use ooxml::tree::{escape, insert, Child, Tree};
use std::fmt::Write;

type R<T> = Result<T, String>;
const LINK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.externalLink+xml";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// What has been read of another workbook for the formulas of this one.
pub struct Taken {
    pub(super) sheets: Vec<Far>,
    /// Sheets that the formulas ask for and are no longer there.
    pub lost: Vec<String>,
    pub(super) names: Vec<String>,
    /// What was looked for, by sheet in lower case.
    pub(super) asked: HashMap<String, Index>,
}

impl Editor {
    /// Adds the workbooks that what was typed names, before it is read.
    pub(crate) fn name_books<'a>(&mut self, l: &mut Workbook, v: impl Iterator<Item = &'a str>) -> R<()> {
        if self.is_csv() {
            return Ok(());
        }
        for t in v.filter(|t| t.starts_with(['=', '{']) && (t.contains('[') || t.contains("'#"))) {
            let mut new: Vec<String> = vec![];
            l.books.typed(t, &mut |p| {
                new.push(p.into());
                Ok(0)
            })?;
            for p in new {
                // Another one with the same name may have been added just now.
                let known = l.books.known_or(&p, &mut |_| Err(String::new())).is_ok();
                if !known {
                    Arc::make_mut(&mut l.books).add(&p)?;
                    self.books_dirty = true;
                }
            }
        }
        Ok(())
    }

    /// Puts what has been read of workbook `k` in the place of what was kept, and computes what
    /// uses it; with `target`, the link leads there from now on.
    pub fn update_books(&mut self, l: &mut Workbook, v: Vec<(usize, Option<String>, Taken)>) -> R<()> {
        if v.is_empty() {
            return Ok(());
        }
        let focus = (l.active, Range::single(0, 0));
        self.whole(l, focus, |s, l| {
            let mut which = vec![];
            let mut moved = false;
            // Formulas may have been written since it was read.
            let now = l.far_places().done();
            for (k, path, t) in v {
                let mut taken: HashMap<String, Far> = t.sheets.into_iter().map(|h| (h.name.to_lowercase(), h)).collect();
                if now.iter().filter(|p| p.book == k).any(|p| t.asked.get(&p.sheet.to_lowercase()).is_none_or(|a| a.list != p.ranges.list)) {
                    let mut new: HashMap<String, Vec<Range>> = HashMap::new();
                    for (_, f) in l.far_formulas() {
                        places(&f, |i, sheet, r| {
                            let low = sheet.to_lowercase();
                            if i == k && t.asked.get(&low).is_none_or(|a| !a.covers(r)) {
                                new.entry(low).or_default().push(r);
                            }
                        });
                    }
                    for (sheet, v) in new {
                        if let Some(h) = taken.get_mut(&sheet) {
                            h.missing.more(v);
                        }
                    }
                }
                let folder = l.books.folder.clone();
                let b = Arc::make_mut(&mut l.books).list.get_mut(k).filter(|b| b.is_file).ok_or("Ese enlace ya no existe")?;
                if let Some(p) = path {
                    b.target = paths::to_target(&p, folder.as_deref())?;
                    b.moved = true;
                    moved = true;
                }
                // All the names, in their order: the ones that are missing are errors.
                b.set_sheets(t.names.iter().map(|n| taken.remove(&n.to_lowercase()).unwrap_or_else(|| Far::new(n, false))).collect());
                b.changed = true;
                which.push(k);
            }
            if moved {
                Arc::make_mut(&mut l.books).forget();
            }
            s.books_dirty = true;
            s.recompute_books(l, &which);
            Ok(())
        })
    }
    fn recompute_books(&mut self, l: &mut Workbook, which: &[usize]) {
        self.wait_graph(l);
        let mut start: Vec<Pos> = l.far_formulas().filter(|(_, f)| books_in(f).iter().any(|k| which.contains(k))).filter_map(|x| x.0).collect();
        if l.names.iter().any(|n| books_in(&n.formula).iter().any(|k| which.contains(k))) {
            // Whoever uses the name is not looked for: everything.
            start = l.sheets.iter().enumerate().flat_map(|(i, h)| h.formulas.iter().map(move |(f, c, _)| (i, *f, *c as u32))).collect();
        }
        let g = self.graph.take().unwrap_or_else(|| crate::recalc::Graph::new(l));
        let mut what = g.affected(l, &start);
        self.graph = Some(g);
        what.extend(start);
        what.sort_unstable();
        what.dedup();
        let asked = std::mem::replace(&mut self.computing, true);
        self.recompute(l, &what, &mut vec![]);
        self.computing = asked;
    }

    /// Replaces the formulas that read workbook `k` with what they show. Returns how many.
    pub fn break_book(&mut self, l: &mut Workbook, k: usize) -> R<usize> {
        if l.names.iter().any(|n| names_book(&n.formula, k)) {
            return Err("Hay nombres definidos que leen ese libro: cámbialos o quítalos antes".into());
        }
        let v: Vec<Pos> = l.far_formulas().filter(|(_, f)| names_book(f, k)).filter_map(|x| x.0).collect();
        if v.iter().any(|p| l.sheets[p.0].no_value.contains(&(p.1, p.2))) {
            return Err("Hay fórmulas de ese libro sin valor: actualízalas antes".into());
        }
        let mut by_sheet: Vec<Vec<_>> = vec![vec![]; l.sheets.len()];
        for (i, f, c) in &v {
            let h = &l.sheets[*i];
            let r = h.array(*f, *c).map_or(Range::single(*f, *c), |a| a.range);
            for (f, x) in h.in_range(r) {
                by_sheet[*i].push((f, x.col as u32, Some(Content::from_value(cell_value(l, h, f, x.col as u32))), None));
            }
        }
        let first = v.first().map_or((l.active, Range::single(0, 0)), |p| (p.0, Range::single(p.1, p.2)));
        self.whole(l, first, |s, l| {
            let all = by_sheet.into_iter().enumerate().filter(|x| !x.1.is_empty()).collect();
            s.change_unrecorded(l, all)?;
            let books = Arc::make_mut(&mut l.books);
            // The formulas go by number: only the last ones can be taken out. The others lose
            // what they kept.
            if let Some(b) = books.list.get_mut(k) {
                b.set_sheets(vec![]);
                (b.changed, b.added) = (true, true);
            }
            s.books_dirty = true;
            let used = l.far_uses();
            let books = Arc::make_mut(&mut l.books);
            while books.list.last().is_some_and(|b| b.added && used.get(books.list.len() - 1) == Some(&0)) {
                books.list.pop();
            }
            books.forget();
            Ok(())
        })?;
        Ok(v.len())
    }

    /// The file is going to be saved in that folder: what was next to it is still read there.
    pub fn place_books(&mut self, l: &mut Workbook, folder: &Path) {
        if !l.books.is_empty() || l.books.folder.is_none() {
            Arc::make_mut(&mut l.books).place(folder);
            self.books_dirty = true;
        }
    }

    /// The file was not saved there after all: the links go back to how they were.
    pub fn restore_books(&mut self, l: &mut Workbook, old: Arc<crate::books::Books>) {
        let written = std::mem::replace(&mut l.books, old);
        // What was written of them, for the other place, is written again: also where they are.
        for (i, b) in Arc::make_mut(&mut l.books).list.iter_mut().enumerate().filter(|x| x.1.is_file) {
            b.changed = true;
            b.moved |= written.list.get(i).is_none_or(|w| w.moved || w.target != b.target);
        }
        self.books_dirty = true;
    }

    /// Writes the links that are not as their parts have them.
    pub(crate) fn sync_books(&mut self, l: &Workbook) -> R<()> {
        // Undoing may have left one without use, or with it again.
        if !std::mem::take(&mut self.books_dirty) && !l.books.list.iter().any(|b| b.added) {
            return Ok(());
        }
        let q = &mut self.package;
        let own = self.workbook_part.clone();
        let rels = q.relationships(&own);
        let refs: Vec<String> = q.xml(&own).map_err(err)?.child("externalReferences").map(|e| e.all_items("externalReference").map(|r| r.rel("id").unwrap_or_default().to_string()).collect()).unwrap_or_default();
        // More than are read: they are left alone.
        if refs.len() > MAX_BOOKS {
            return Ok(());
        }
        let used = l.far_uses();
        let mut n = l.books.list.len();
        while n > 0 && l.books.list[n - 1].added && used[n - 1] == 0 {
            n -= 1;
        }
        let part_of = |id: &String| rels.get(id).filter(|r| !r.external).map(|r| r.target.clone());
        for (k, b) in l.books.list.iter().enumerate().take(n) {
            match refs.get(k) {
                Some(id) => {
                    let Some(part) = part_of(id).filter(|p| b.changed && b.is_file && q.exists(p)) else { continue };
                    rewrite(l, q, &part, b).map_err(err)?;
                }
                None => {
                    let part = (1..).map(|i| format!("xl/externalLinks/externalLink{i}.xml")).find(|p| !q.exists(p)).unwrap_or_default();
                    let (names, data) = inside(l, b, "");
                    let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<externalLink xmlns=\"{MAIN}\"><externalBook xmlns:r=\"{REL}\" r:id=\"rId1\">{names}{data}</externalBook></externalLink>");
                    let id = add_part(q, &own, &part, x.into_bytes(), "externalLink", LINK).map_err(err)?;
                    q.set(&rels_path(&part), link_rels(&b.target).into_bytes());
                    edit(q, &own, |a| {
                        let pre = a.root.prefix().to_string();
                        let named = |n: &str| if pre.is_empty() { n.to_string() } else { format!("{pre}:{n}") };
                        if a.root.child("externalReferences").is_none() {
                            let e = a.new(&named("externalReferences"));
                            insert(&mut a.root, e, WORKBOOK);
                        }
                        let mut e = a.new(&named("externalReference"));
                        e.set_attr("xmlns:r", REL);
                        e.set_attr("r:id", &id);
                        if let Some(l) = a.root.child_mut("externalReferences") {
                            l.children.push(Child::E(e));
                        }
                        Ok(())
                    })
                    .map_err(err)?;
                }
            }
        }
        // The last ones that are no longer there.
        let mut gone = refs.get(n..).unwrap_or_default().to_vec();
        gone.dedup();
        if !gone.is_empty() {
            edit(q, &own, |a| {
                if let Some(e) = a.root.child_mut("externalReferences") {
                    let mut i = 0;
                    e.children.retain(|c| match c {
                        Child::E(x) if x.is("externalReference") => {
                            i += 1;
                            i <= n
                        }
                        _ => true,
                    });
                }
                if n == 0 {
                    a.root.children.retain(|c| !matches!(c, Child::E(e) if e.is("externalReferences")));
                }
                Ok(())
            })
            .map_err(err)?;
            for id in gone {
                if let Some(p) = part_of(&id).filter(|p| !refs[..n].iter().any(|r| part_of(r).as_ref() == Some(p))) {
                    remove_part(q, &own, &p).map_err(err)?;
                }
            }
        }
        Ok(())
    }
}

fn link_rels(target: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/externalLinkPath\" Target=\"{}\" TargetMode=\"External\"/></Relationships>", escape(target))
}
/// The sheets and the cells of an `externalBook`.
fn inside(l: &Workbook, b: &Book, pre: &str) -> (String, String) {
    if b.sheets.is_empty() {
        return Default::default();
    }
    let mut o = format!("<{pre}sheetNames>");
    for h in &b.sheets {
        let _ = write!(o, "<{pre}sheetName val=\"{}\"/>", escape(&h.name));
    }
    let _ = write!(o, "</{pre}sheetNames>");
    let mut data = String::new();
    for (i, h) in b.sheets.iter().enumerate() {
        if !h.known && h.cells.cells.is_empty() {
            continue;
        }
        let fails = !h.known || !h.missing.is_empty();
        let _ = write!(data, "<{pre}sheetData sheetId=\"{i}\"{}>", if fails { " refreshError=\"1\"" } else { "" });
        let all = Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 };
        let mut row = None;
        for (f, c) in h.cells.in_range(all) {
            if row != Some(f) {
                if row.is_some() {
                    let _ = write!(data, "</{pre}row>");
                }
                let _ = write!(data, "<{pre}row r=\"{}\">", f + 1);
                row = Some(f);
            }
            let (kind, v) = match c.kind {
                Kind::Num => ("", f64::from_bits(c.datum).to_string()),
                Kind::Bool => (" t=\"b\"", c.datum.to_string()),
                Kind::Error => (" t=\"e\"", crate::ERRORS.get(c.datum as usize).map_or("#N/A", |e| e.0).to_string()),
                Kind::Blank => continue,
                _ => (" t=\"str\"", l.raw(&h.cells, c).to_string()),
            };
            let space = if v.trim() != v { " xml:space=\"preserve\"" } else { "" };
            let _ = write!(data, "<{pre}cell r=\"{}{}\"{kind}><{pre}v{space}>{}</{pre}v></{pre}cell>", crate::letters(c.col as u32), f + 1, escape(&v));
        }
        if row.is_some() {
            let _ = write!(data, "</{pre}row>");
        }
        let _ = write!(data, "</{pre}sheetData>");
    }
    if !data.is_empty() {
        data = format!("<{pre}sheetDataSet>{data}</{pre}sheetDataSet>");
    }
    (o, data)
}
/// Changes a link that is already there. The rest of its part stays.
fn rewrite(l: &Workbook, q: &mut Package, part: &str, b: &Book) -> Result<(), Error> {
    const NAMES: &str = "x-names";
    const DATA: &str = "x-data";
    let mut a = Tree::read(&q.part(part)?)?;
    let Some(e) = a.root.child_mut("externalBook") else { return Ok(()) };
    let id = e.list().iter().find(|x| x.0.contains(':') && ooxml::xml::local(x.0.as_bytes()) == b"id").map(|x| x.1.to_string());
    let pre = e.prefix().to_string();
    let pre = if pre.is_empty() { pre } else { format!("{pre}:") };
    e.children.retain(|c| !matches!(c, Child::E(x) if matches!(x.local(), "sheetNames" | "sheetDataSet")));
    // The cells may be many: they are written as text and never become a tree.
    let (names, data) = inside(l, b, &pre);
    let (first, last) = (a.new(&format!("{pre}{NAMES}")), a.new(&format!("{pre}{DATA}")));
    if let Some(e) = a.root.child_mut("externalBook") {
        e.children.insert(0, Child::E(first));
        e.children.push(Child::E(last));
    }
    let s = String::from_utf8(a.write()).map_err(|_| Error::Corrupt("externalLink".into()))?;
    let s = s.replacen(&format!("<{pre}{NAMES}/>"), &names, 1).replacen(&format!("<{pre}{DATA}/>"), &data, 1);
    q.set(part, s.into_bytes());
    let r = rels_path(part);
    if let Some(id) = id.filter(|_| b.moved && q.exists(&r)) {
        edit(q, &r, |a| {
            // Other addresses of the same file (`alternateUrls`) are left: they are not read here.
            for e in a.root.elems_mut().filter(|e| e.attr("Id").as_deref() == Some(&id)) {
                e.set_attr("Target", &b.target);
                e.set_attr("Type", &format!("{REL}/externalLinkPath"));
            }
            Ok(())
        })?;
    }
    Ok(())
}
