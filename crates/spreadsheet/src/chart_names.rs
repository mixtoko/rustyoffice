//! The hidden names that Excel makes for the data of the charts of 2016: `_xlchart.v1.0` in the chart
//! and `Data!$B$2:$B$5` in the name. In memory a chart has the cells; its part keeps the names.
use crate::edit::{err, Editor, R};
use crate::{Content, Range, Workbook};
use ooxml::chart::{modern, Chart};
use ooxml::tree::{Child, Tree};
use ooxml::xml::Node;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The cells of a name, if it is only that.
fn cells(formula: &str) -> Option<&str> {
    let f = formula.trim().trim_start_matches('=');
    let (sheet, r) = f.rsplit_once('!')?;
    (!sheet.is_empty() && Range::read(r).is_some()).then_some(f)
}

/// One relationship less; the part it led to is still of others.
pub(crate) fn unlink(q: &mut ooxml::Package, from: &str, id: &str) -> R<()> {
    ooxml::parts::edit(q, &ooxml::parts::rels_path(from), |a| {
        a.root.children.retain(|x| !matches!(x, Child::E(e) if e.attr("Id").is_some_and(|i| i == id)));
        Ok(())
    })
    .map_err(err)
}

impl Workbook {
    /// What a reference of a chart stands for.
    pub(crate) fn chart_ref<'a>(&'a self, f: &'a str) -> &'a str {
        if f.contains('!') {
            return f;
        }
        self.names.called(f).find_map(|n| cells(&n.formula)).unwrap_or(f)
    }
    /// A part with its cells instead of the names, and which name each reference was.
    pub(crate) fn chart_cells<'a>(&self, part: &'a [u8]) -> (Cow<'a, [u8]>, HashMap<String, String>) {
        if self.names.is_empty() {
            return (part.into(), HashMap::new());
        }
        match modern::without_names(part, &|n| Some(self.chart_ref(n)).filter(|r| *r != n).map(String::from)) {
            Some((b, names)) => (b.into(), names),
            None => (part.into(), HashMap::new()),
        }
    }
    /// The charts that have just been read, with cells instead of names.
    pub(crate) fn resolve_charts(&mut self) {
        if self.names.is_empty() {
            return;
        }
        let named = |r: &Option<String>| r.as_ref().is_some_and(|r| !r.contains('!'));
        // Many frames may show the same one.
        let mut known: Vec<(Arc<Chart>, Arc<Chart>)> = vec![];
        for i in 0..self.sheets.len() {
            for k in 0..self.sheets[i].objects.len() {
                let Content::Chart(g) = &self.sheets[i].objects[k].content else { continue };
                if g.modern.is_none() || !(named(&g.title_ref) || g.series().any(|s| s.refs.iter().any(named))) {
                    continue;
                }
                let new = match known.iter().find(|x| Arc::ptr_eq(&x.0, g)) {
                    Some(x) => x.1.clone(),
                    None => {
                        let mut n = (**g).clone();
                        let (title, refs) = (&mut n.title_ref, n.groups.iter_mut().flat_map(|q| &mut q.series).flat_map(|s| &mut s.refs));
                        refs.chain([title]).flatten().for_each(|r| *r = self.chart_ref(r).to_string());
                        let n = Arc::new(n);
                        known.push((g.clone(), n.clone()));
                        n
                    }
                };
                Arc::make_mut(&mut self.sheets[i]).objects[k].content = Content::Chart(new);
            }
        }
    }
    /// The part of a chart as `g` says, and how it is read then: what still is where it was is written
    /// with the name it had.
    pub(crate) fn update_chart(&self, part: &[u8], g: &Chart) -> R<(Vec<u8>, Chart)> {
        let theme = &self.styles.theme;
        let (plain, names) = self.chart_cells(part);
        let b = ooxml::chart::edit::update(&plain, g, theme).map_err(err)?;
        let new = ooxml::chart::read(&Node::read(&b).map_err(err)?, theme);
        let b = if names.is_empty() { b } else if b == *plain { part.to_vec() } else { modern::with_names(b, &names).map_err(err)? };
        Ok((b, new))
    }
}

impl Editor {
    /// What shows a chart part, or any other, in the drawings: the drawing and the relationship, once
    /// for each place.
    pub(crate) fn users(&mut self, part: &str) -> R<Vec<(String, String)>> {
        let mut v = vec![];
        self.shown(&|p| p.eq_ignore_ascii_case(part), &mut |d, id, _| v.push((d.to_string(), id.to_string())))?;
        Ok(v)
    }
    /// Each place of a drawing that shows one of the parts asked for: `of` gets the drawing, the
    /// relationship and the part. Every drawing is read once, at most.
    fn shown(&mut self, asked: &dyn Fn(&str) -> bool, of: &mut dyn FnMut(&str, &str, &str)) -> R<()> {
        let q = &mut self.package;
        let drawings: Vec<String> = q.names().filter(|n| n.starts_with("xl/drawings/") && n.ends_with(".xml")).map(String::from).collect();
        for d in drawings {
            let ids: HashMap<String, String> = q.relationships(&d).into_iter().filter(|(_, r)| !r.external && asked(&r.target)).map(|(id, r)| (id, r.target)).collect();
            if ids.is_empty() {
                continue;
            }
            Tree::read(&q.part(&d).map_err(err)?).map_err(err)?.root.walk(&mut |e| {
                if let Some((id, part)) = e.is("chart").then(|| e.attr("r:id").or_else(|| e.attr("id"))).flatten().and_then(|i| ids.get_key_value(&*i)) {
                    of(&d, id, part);
                }
            });
        }
        Ok(())
    }
    /// The part of a chart that only this object shows: a copy, if others show it too.
    pub(crate) fn own_chart(&mut self, l: &Workbook, i: usize, k: usize) -> R<String> {
        let part = self.chart_part(l, i, k)?;
        if self.users(&part)?.len() < 2 {
            return Ok(part);
        }
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        let q = &mut self.package;
        let b = q.part(&part).map_err(err)?;
        let new = crate::sheet_copy::free_name(q, &part);
        let (kind, content) = if part.to_ascii_lowercase().contains("/chartex") { (modern::RELATIONSHIP, modern::CONTENT_TYPE) } else { ("chart", ooxml::chart::write::CONTENT_TYPE) };
        let id = ooxml::parts::add_part(q, &d, &new, b, kind, content).map_err(err)?;
        crate::sheet_copy::Copier { q, names: ("", ""), own: HashMap::new(), charts: HashMap::new(), lost: false }.relationships(&part, &new, &|_| true, 1).map_err(err)?;
        let n = l.sheets[i].objects[k].n;
        ooxml::parts::edit(q, &d, |a| {
            if let Some(e) = crate::objects::anchor(a, n) {
                let mut done = false;
                e.walk_mut(&mut |x| {
                    if x.is("chart") && !std::mem::replace(&mut done, true) {
                        x.set_attr(if x.attr("r:id").is_some() { "r:id" } else { "id" }, &id);
                    }
                });
            }
            Ok(())
        })
        .map_err(err)?;
        Ok(new)
    }
    /// The names of the charts that are no longer there go too, but only from the file: undoing may
    /// bring back who had them.
    pub(crate) fn without_chart_names(&mut self, l: &Workbook) -> R<()> {
        if !l.names.iter().any(|n| modern::is_own_name(&n.name)) || !self.package.changes.keys().any(|k| k.starts_with("xl/charts/") || k.starts_with("xl/drawings/")) {
            return Ok(());
        }
        let parts: Vec<String> = self.package.names().filter(|n| n.starts_with("xl/charts/chart") && n.ends_with(".xml")).map(String::from).collect();
        // The names of each part that has some.
        let mut named: HashMap<String, Vec<String>> = HashMap::new();
        for p in parts {
            let b = self.package.part(&p).map_err(err)?;
            let Ok(s) = std::str::from_utf8(&b) else { return Ok(()) };
            let own: Vec<String> = modern::names_in(s).filter(|n| modern::is_own_name(n)).map(str::to_lowercase).collect();
            if !own.is_empty() {
                named.insert(p.to_ascii_lowercase(), own);
            }
        }
        let mut used = HashSet::new();
        self.shown(&|p| named.contains_key(&p.to_ascii_lowercase()), &mut |_, _, p| used.extend(named.get(&p.to_ascii_lowercase()).into_iter().flatten().cloned()))?;
        if l.names.iter().all(|n| !modern::is_own_name(&n.name) || used.contains(&n.name.to_lowercase())) {
            return Ok(());
        }
        let workbook = self.workbook_part.clone();
        ooxml::parts::edit(&mut self.package, &workbook, |a| {
            if let Some(d) = a.root.child_mut("definedNames") {
                d.children.retain(|x| !matches!(x, Child::E(e) if e.attr("name").is_some_and(|n| modern::is_own_name(&n) && !used.contains(&n.to_lowercase()))));
            }
            if a.root.child("definedNames").is_some_and(|n| n.elems().next().is_none()) {
                a.root.remove("definedNames");
            }
            Ok(())
        })
        .map_err(err)
    }
}
