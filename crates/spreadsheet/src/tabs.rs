//! What is done with a whole sheet: hide it, move it, copy it, its tab color,
//! its print area and its protection.
use crate::edit::{err, Editor, R};
use crate::functions::quote_sheet;
use crate::dump::{around, insert, ORDER};
use crate::{Workbook, Name, Range};
use ooxml::tree::{Tree, Elem, Child};
use ooxml::parts::{add_part, edit};
use ooxml::theme::picked::{plain, sml};
use std::sync::Arc;

pub(crate) const WORKBOOK: &[&str] = &[
    "fileVersion", "fileSharing", "workbookPr", "workbookProtection", "bookViews", "sheets", "functionGroups", "externalReferences", "definedNames", "calcPr",
    "oleSize", "customWorkbookViews", "pivotCaches",
];
/// What a sheet copy does not take along: it points to parts that cannot be shared.
const NOT_COPIED: &[&str] = &["controls", "tableParts", "webPublishItems", "customSheetViews"];
const AREA: &str = "_xlnm.Print_Area";

/// The attributes of the first `sheetView`, from the end of its name.
fn view_tag(head: &[u8]) -> Option<std::ops::Range<usize>> {
    let at = head.windows(10).position(|w| w.starts_with(b"sheetView") && matches!(w[9], b' ' | b'>' | b'/' | b'\t' | b'\r' | b'\n'))? + 9;
    Some(at..at + head[at..].iter().position(|c| *c == b'>')?)
}
/// Where the attribute is, whatever its value (LibreOffice also writes `"false"`), and whether it is on.
/// Once, but in the files that versions 0.5.0 and 0.5.1 damaged.
fn tab_selected(attrs: &[u8]) -> Vec<(std::ops::Range<usize>, bool)> {
    const NAME: &[u8] = b"tabSelected";
    let (mut v, mut from) = (vec![], 0);
    while let Some(at) = attrs[from..].windows(NAME.len()).position(|w| w == NAME).map(|x| x + from) {
        let start = attrs[..at].iter().rposition(|c| !c.is_ascii_whitespace()).map_or(0, |x| x + 1);
        let Some(open) = attrs[at..].iter().position(|c| matches!(c, b'"' | b'\'')).map(|x| x + at) else { break };
        let Some(len) = attrs[open + 1..].iter().position(|c| *c == attrs[open]) else { break };
        from = open + len + 2;
        v.push((start..from, matches!(&attrs[open + 1..open + 1 + len], b"1" | b"true")));
    }
    v
}

/// Takes out of the shell of a sheet what points to parts that are not `there`, and what a copy does
/// not have. Says whether there was something.
pub(crate) fn without_what_stays(root: &mut Elem, rels: &ooxml::Relationships, there: &dyn Fn(&str) -> bool) -> bool {
    let mut lost = false;
    let gone = |e: &Elem| e.attr("r:id").or_else(|| e.attr("id")).is_some_and(|id| !there(&id));
    for k in ["drawing", "legacyDrawing", "legacyDrawingHF", "picture"] {
        if root.child(k).is_some_and(&gone) {
            lost |= root.remove(k);
        }
    }
    // The embedded objects, that may be inside of a choice.
    root.children.retain(|c| {
        let Child::E(e) = c else { return true };
        let mut bad = false;
        if e.is("oleObjects") || e.is("AlternateContent") {
            e.walk(&mut |x| bad |= x.attr("r:id").is_some_and(|id| !there(&id)));
        }
        lost |= bad;
        !bad
    });
    if let Some(p) = root.child_mut("pageSetup").filter(|p| gone(p)) {
        p.remove_attr("r:id");
    }
    for k in NOT_COPIED {
        lost |= root.remove(k);
    }
    // The extLst entries that point to other parts (slicers, timelines).
    if let Some(ext) = root.child_mut("extLst") {
        let before = ext.children.len();
        ext.children.retain(|h| {
            let mut r = false;
            if let Child::E(e) = h {
                e.walk(&mut |x| r |= x.attr("r:id").is_some());
            }
            !r
        });
        lost |= before != ext.children.len();
    }
    if let Some(hl) = root.child_mut("hyperlinks") {
        for e in hl.elems_mut() {
            if let Some(id) = e.attr("r:id").or_else(|| e.attr("id")) {
                if !rels.get(&id).is_some_and(|r| r.external) {
                    e.remove_attr("r:id");
                    lost = true;
                }
            }
        }
    }
    lost
}

impl Editor {
    pub(crate) fn workbook_xml<T>(&mut self, f: impl FnOnce(&mut Tree) -> T) -> R<T> {
        let p = self.workbook_part.clone();
        edit(&mut self.package, &p, |a| Ok(f(a))).map_err(err)
    }
    /// The file opens on the sheet that was in front when it was saved, as in other programs. With
    /// `mend`, the sheets are looked at although it is the same one. Whether they have been.
    pub(crate) fn open_on(&mut self, active: usize, mend: bool) -> R<bool> {
        let part = self.workbook_part.clone();
        let old = self.package.xml(&part).map_err(err)?.path(&["bookViews", "workbookView"]).and_then(|v| v.num::<usize>("activeTab")).unwrap_or(0);
        if old == active && !mend || active >= self.parts.len() {
            return Ok(false);
        }
        self.workbook_xml(|a| {
            // A damaged one may have the list without any.
            if a.root.child("bookViews").is_none_or(|v| v.child("workbookView").is_none()) {
                a.root.children.retain(|c| !matches!(c, Child::E(e) if e.is("bookViews")));
                let pre = a.root.name.strip_suffix("workbook").unwrap_or_default().to_string();
                let (mut views, view) = (a.new(&format!("{pre}bookViews")), a.new(&format!("{pre}workbookView")));
                views.children.push(Child::E(view));
                let at = a.root.children.iter().position(|c| matches!(c, Child::E(e) if e.name.ends_with("sheets"))).unwrap_or(0);
                a.root.children.insert(at, Child::E(views));
            }
            if let Some(e) = a.root.child_mut("bookViews").and_then(|v| v.child_mut("workbookView")) {
                e.set_attr("activeTab", &active.to_string());
            }
        })?;
        // Two sheets selected would be a group, and what is typed in one would go to both.
        for (i, p) in self.parts.clone().iter().enumerate() {
            let head = self.package.head(p, 1 << 16).map_err(err)?;
            let end = head.windows(10).position(|w| w == b"<sheetData").unwrap_or(head.len());
            let Some(tag) = view_tag(&head[..end]) else { continue };
            let old = tab_selected(&head[tag.clone()]);
            // Its part, that may be large, is only touched if it says another thing.
            if old.len() < 2 && old.first().is_some_and(|x| x.1) == (i == active) {
                continue;
            }
            let mut b = self.package.part(p).map_err(err)?;
            for (r, _) in old.into_iter().rev() {
                b.drain(tag.start + r.start..tag.start + r.end);
            }
            if i == active {
                b.splice(tag.start..tag.start, b" tabSelected=\"1\"".iter().copied());
            }
            self.package.set(p, b);
        }
        Ok(true)
    }
    /// The sheet positions stored by the workbook, with a different order.
    fn permute(&mut self, fresh: &dyn Fn(usize) -> usize) -> R<()> {
        self.workbook_xml(|a| {
            let move_to = |e: &mut Elem, k: &str| {
                // A file may say any number: they are of 32 bits.
                if let Some(i) = e.attr(k).and_then(|i| i.parse::<u32>().ok()) {
                    e.set_attr(k, &fresh(i as usize).to_string());
                }
            };
            if let Some(n) = a.root.child_mut("definedNames") {
                n.elems_mut().for_each(|e| move_to(e, "localSheetId"));
            }
            if let Some(v) = a.root.child_mut("bookViews") {
                for e in v.elems_mut() {
                    move_to(e, "activeTab");
                    move_to(e, "firstSheet");
                }
            }
        })
    }

    pub fn hide_sheet(&mut self, l: &mut Workbook, i: usize, hide: bool) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV solo tiene una hoja".into());
        }
        self.structure_unlocked(l)?;
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if h.hidden == hide {
            return Ok(());
        }
        if hide && l.sheets.iter().enumerate().filter(|(j, h)| *j != i && !h.hidden).count() == 0 {
            return Err("El libro necesita al menos una hoja a la vista".into());
        }
        let visible = l.sheets.iter().enumerate().find(|(j, h)| *j != i && !h.hidden).map_or(0, |x| x.0);
        self.whole(l, (if hide { visible } else { i }, Range::single(0, 0)), |s, l| {
            s.sheet_xml(|v, _| {
                if let Some(e) = v.get_mut(i) {
                    if hide {
                        e.set_attr("state", "hidden");
                    } else {
                        e.remove_attr("state");
                    }
                }
            })?;
            // The tab active on opening cannot be a hidden one.
            s.workbook_xml(|a| {
                if let Some(v) = a.root.child_mut("bookViews") {
                    for e in v.elems_mut() {
                        if hide && e.attr("activeTab").and_then(|x| x.parse::<usize>().ok()).unwrap_or(0) == i {
                            e.set_attr("activeTab", &visible.to_string());
                        }
                        if e.attr("firstSheet").and_then(|x| x.parse::<usize>().ok()).is_some_and(|x| x >= i) {
                            e.remove_attr("firstSheet");
                        }
                    }
                }
            })?;
            Arc::make_mut(&mut l.sheets[i]).hidden = hide;
            if hide && l.active == i {
                l.active = visible;
            }
            Ok(())
        })
    }

    /// Moves sheet `i` to position `a`.
    pub fn move_sheet(&mut self, l: &mut Workbook, i: usize, a: usize) -> R<()> {
        let n = l.sheets.len();
        if i >= n || a >= n {
            return Err("No existe esa hoja".into());
        }
        if i == a {
            return Ok(());
        }
        self.structure_unlocked(l)?;
        let fresh = move |k: usize| match k {
            k if k == i => a,
            k if i < a && k > i && k <= a => k - 1,
            k if a < i && k >= a && k < i => k + 1,
            k => k,
        };
        self.whole(l, (a, Range::single(0, 0)), |s, l| {
            s.dump(l)?;
            s.sheet_xml(|v, _| {
                let e = v.remove(i);
                v.insert(a, e);
            })?;
            s.permute(&fresh)?;
            let active = fresh(l.active);
            s.reread(l)?;
            l.active = active;
            s.recompute_spans(l);
            Ok(())
        })
    }

    /// Copies sheet `i` right after it, with another name. Returns its position.
    /// Tables, slicers, controls and embedded objects do not go into the copy: a warning is given.
    pub fn copy_sheet(&mut self, l: &mut Workbook, i: usize) -> R<(usize, bool)> {
        if self.is_csv() {
            return Err("Un CSV solo tiene una hoja: guárdalo como Excel para añadir más".into());
        }
        self.structure_unlocked(l)?;
        l.room(l.sheets.get(i).map_or(0, |h| h.num_cells()))?;
        if l.sheets.get(i).is_some_and(|h| !h.pivots.is_empty()) {
            return Err("La hoja tiene una tabla dinámica: no se puede duplicar".into());
        }
        let base = l.sheets.get(i).ok_or("No existe esa hoja")?.name.clone();
        // The name in a file may be one that cannot be given here: no number would make it good.
        let allowed: String = base.chars().filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') && !c.is_control()).collect();
        let short: String = allowed.trim_start_matches('\'').chars().take(24).collect();
        let name = self.free_name_of(l, (2..).map(|k| format!("{short} ({k})"))).unwrap_or_default();
        let following = i + 1;
        self.whole(l, (following, Range::single(0, 0)), |s, l| {
            let circles: Vec<(u32, u32)> = l.sheets[i].no_value.iter().copied().filter(|p| l.sheets[i].is_in_circle(p.0, p.1)).collect();
            s.dump(l)?;
            let origin = s.parts[i].clone();
            let x = crate::chunks::text(&s.package.part(&origin).map_err(err)?).map_err(err)?;
            // External links need their relationship in the copy.
            let rels = s.package.relationships(&origin);
            // What names a part that is not there would leave the copy pointing at nothing.
            let there: std::collections::HashSet<&str> = rels.iter().filter(|r| r.1.external || crate::sheet_copy::OF_SHEET.contains(&r.1.kind.as_str()) && s.package.exists(&r.1.target)).map(|r| r.0.as_str()).collect();
            let mut lost = false;
            let (copy, ()) = around(
                &x,
                |a, _| {
                    lost |= without_what_stays(&mut a.root, &rels, &|id| there.contains(id));
                    // The macros call the sheet by it: there is one with that name.
                    if let Some(e) = a.root.child_mut("sheetPr") {
                        e.remove_attr("codeName");
                    }
                    // The sparklines of the copy show the data of the copy, as its charts do.
                    let rename = crate::structure::Op::Rename(name.clone());
                    a.root.child_mut("extLst").into_iter().flat_map(|x| x.elems_mut()).filter(|x| x.child("sparklineGroups").is_some()).for_each(|x| {
                        let _ = crate::structure::fix_tree(x, false, &base, &rename);
                    });
                    // A single selected sheet in the workbook: not the copy.
                    if let Some(v) = a.root.child_mut("sheetViews") {
                        v.elems_mut().for_each(|e| e.remove_attr("tabSelected"));
                    }
                    Ok(())
                },
                |f, _, o| {
                    o.push_str(f);
                    Ok(())
                },
            )
            .map_err(err)?;
            let part = crate::structure::free_sheet(&s.package);
            let workbook = s.workbook_part.clone();
            let id = add_part(&mut s.package, &workbook, &part, copy.into_bytes(), "worksheet", "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml").map_err(err)?;
            let mut c = crate::sheet_copy::Copier { from: None, q: &mut s.package, names: (&base, &name), own: l.names.iter().filter(|n| ooxml::chart::modern::is_own_name(&n.name)).map(|n| (n.name.to_lowercase(), l.chart_ref(&n.name).to_string())).collect(), done: Default::default(), room: &mut Default::default(), known: Default::default(), lost };
            c.of_sheet(&origin, &part).map_err(err)?;
            let lost = c.lost;
            // If it reads nothing of itself by name, its cells are those of the other.
            let new = s.package.shared(&part).map_err(err)?;
            let rows = |t: &str| crate::chunks::split(t).ok().map(|p| p.before.len()..t.len() - p.after.len());
            if let (Some(a), Some(b)) = (rows(&x), std::str::from_utf8(&new).ok().and_then(rows)) {
                if x.as_bytes()[a] == new[b] {
                    s.copied = Some((origin.clone(), part.clone()));
                }
            }
            s.sheet_xml(|v, a| {
                let num = crate::structure::free_sheet_id(v);
                let mut e = a.copy(&v[i]);
                e.set_attr("name", &name);
                e.set_attr("sheetId", &num.to_string());
                e.remove_attr("state");
                match a.root.namespace("http://schemas.openxmlformats.org/officeDocument/2006/relationships") {
                    Some(r) => e.set_attr(&format!("{r}:id"), &id),
                    None => {
                        e.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
                        e.set_attr("r:id", &id);
                    }
                }
                v.insert(following, e);
            })?;
            s.permute(&|k| if k >= following { k + 1 } else { k })?;
            // Print area and titles, with the new name.
            s.workbook_xml(|a| {
                let Some(n) = a.root.child("definedNames") else { return };
                let is_local = |e: &Elem| e.attr("localSheetId").as_deref() == Some(&i.to_string());
                let own: Vec<Elem> = n.elems().filter(|e| is_local(e) && e.attr("name").is_some_and(|x| x.starts_with("_xlnm."))).cloned().collect();
                // The names of its cells are of the copy too, as in Excel: its totals would go on adding up the
                // other sheet.
                let hidden = |x: &str| x.starts_with("_xl") || crate::views::is_own_name(x) || ooxml::chart::modern::is_own_name(x);
                let local: std::collections::HashSet<String> = n.elems().filter(|e| is_local(e)).filter_map(|e| Some(e.attr("name")?.to_lowercase())).collect();
                let rename = crate::structure::Op::Rename(name.clone());
                let mut named: Vec<(Elem, Option<String>)> = vec![];
                for e in n.elems() {
                    let Some(x) = e.attr("name").filter(|x| !hidden(x)) else { continue };
                    let t = crate::structure::fix(&e.text(), false, &base, &rename).filter(|t| !t.contains("#REF!"));
                    if is_local(e) || t.is_some() && e.attr("localSheetId").is_none() && !local.contains(&x.to_lowercase()) {
                        named.push((e.clone(), t));
                    }
                }
                let new_items: Vec<Elem> = own
                    .iter()
                    .map(|e| {
                        let mut c = a.copy(e);
                        c.set_attr("localSheetId", &following.to_string());
                        // Excel writes the name of the sheet with quotes or without them.
                        if let Some(t) = crate::structure::fix(&e.text(), false, &base, &rename) {
                            c.set_text(&t);
                        }
                        c
                    })
                    .collect();
                let named: Vec<Elem> = named
                    .iter()
                    .map(|(e, t)| {
                        let mut c = a.copy(e);
                        c.set_attr("localSheetId", &following.to_string());
                        if let Some(t) = t {
                            c.set_text(t);
                        }
                        c
                    })
                    .collect();
                if let Some(n) = a.root.child_mut("definedNames") {
                    n.children.extend(new_items.into_iter().chain(named).map(Child::E));
                }
            })?;
            let active = following;
            s.reread(l)?;
            l.active = active;
            s.recompute_spans(l);
            // One that read its own cell by the name of the sheet reads the other one now: it has a value, and
            // whoever reads it had taken the 0.
            let open: Vec<(usize, u32, u32)> = circles.into_iter().filter(|p| !l.sheets[following].no_value.contains(p)).map(|p| (following, p.0, p.1)).collect();
            if !open.is_empty() {
                let what = crate::recalc::Graph::new(l).affected(l, &open);
                s.recompute(l, &what, &mut vec![]);
            }
            Ok((following, lost))
        })
    }

    /// Tab color; `None` removes it.
    pub fn tab_color(&mut self, l: &mut Workbook, i: usize, color: Option<u32>) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda colores".into());
        }
        self.structure_unlocked(l)?;
        self.theme_for(color.into_iter())?;
        if l.sheets.get(i).ok_or("No existe esa hoja")?.tab_color == color {
            return Ok(());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.dump(l)?;
            let part = s.parts[i].clone();
            let x = crate::chunks::text(&s.package.part(&part).map_err(err)?).map_err(err)?;
            let (n, ()) = around(
                &x,
                |a, pre| {
                    let tab = color.map(|c| {
                        let mut t = a.new(&format!("{pre}tabColor"));
                        sml(c).iter().for_each(|(k, v)| t.set_attr(k, v));
                        t
                    });
                    if a.root.child("sheetPr").is_none() {
                        if tab.is_none() {
                            return Ok(());
                        }
                        let p = a.new(&format!("{pre}sheetPr"));
                        insert(&mut a.root, p, ORDER);
                    }
                    let Some(p) = a.root.child_mut("sheetPr") else { return Ok(()) };
                    p.remove("tabColor");
                    if let Some(t) = tab {
                        p.children.insert(0, Child::E(t));
                    }
                    Ok(())
                },
                |f, _, o| {
                    o.push_str(f);
                    Ok(())
                },
            )
            .map_err(err)?;
            s.package.set(&part, n.into_bytes());
            Arc::make_mut(&mut l.sheets[i]).tab_color = color.map(plain);
            Ok(())
        })
    }

    /// Protects the sheet without a password, or unprotects it if it has none.
    pub fn protect(&mut self, l: &mut Workbook, i: usize, on: bool) -> R<()> {
        if l.sheets.get(i).ok_or("No existe esa hoja")?.protected == on {
            return Ok(());
        }
        if on {
            self.protect_sheet(l, i, "", crate::protection::Permissions::default())
        } else if l.sheets[i].keys.any() {
            Err("Esta hoja tiene contraseña".into())
        } else {
            self.unprotect_sheet(l, i, "")
        }
    }

    /// Print area of the sheet; `None` removes it.
    pub fn set_print_area(&mut self, l: &mut Workbook, i: usize, r: Option<Range>) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda el área de impresión".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        let formula = r.map(|r| {
            let a = |f: u32, c: u32| format!("${}${}", crate::letters(c), f + 1);
            format!("{}!{}:{}", quote_sheet(&h.name), a(r.f0, r.c0), a(r.f1, r.c1))
        });
        self.whole(l, (i, r.unwrap_or(Range::single(0, 0))), |s, l| s.own_name(l, i, AREA, formula, false))
    }
    /// Gives a sheet one of the names that are Excel's own, or takes it from it.
    pub(crate) fn own_name(&mut self, l: &mut Workbook, i: usize, name: &str, formula: Option<String>, hidden: bool) -> R<()> {
        self.workbook_xml(|a| {
            let es = |e: &Elem| e.attr("name").is_some_and(|n| n.eq_ignore_ascii_case(name)) && e.attr("localSheetId").as_deref() == Some(&i.to_string());
            let pre = match a.root.prefix() {
                "" => String::new(),
                p => format!("{p}:"),
            };
            let new = formula.as_ref().map(|t| {
                let mut e = a.new(&format!("{pre}definedName"));
                e.set_attr("name", name);
                e.set_attr("localSheetId", &i.to_string());
                if hidden {
                    e.set_attr("hidden", "1");
                }
                e.set_text(t);
                e
            });
            if a.root.child("definedNames").is_none() {
                if new.is_none() {
                    return;
                }
                let d = a.new(&format!("{pre}definedNames"));
                insert(&mut a.root, d, WORKBOOK);
            }
            let Some(n) = a.root.child_mut("definedNames") else { return };
            n.children.retain(|h| !matches!(h, Child::E(e) if es(e)));
            if let Some(e) = new {
                n.children.push(Child::E(e));
            }
            if n.elems().next().is_none() {
                a.root.remove("definedNames");
            }
        })?;
        let v = Arc::make_mut(&mut l.names);
        v.retain(|x| !(x.sheet == Some(i) && x.name.eq_ignore_ascii_case(name)));
        if let Some(t) = formula {
            v.push(Name { name: name.into(), sheet: Some(i), formula: t });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        Workbook::from_package(&mut q, &mut |_| {}).unwrap()
    }
    fn three() -> (Workbook, Editor) {
        let mut q = crate::blank::template("A");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.add_sheet(&mut l, 0).unwrap();
        e.add_sheet(&mut l, 1).unwrap();
        for (i, n) in ["A", "B", "C"].iter().enumerate() {
            e.rename(&mut l, i, n).unwrap();
            e.write(&mut l, i, vec![(0, 0, format!("soy {n}"))]).unwrap();
        }
        (l, e)
    }
    fn names(l: &Workbook) -> Vec<String> {
        l.sheets.iter().map(|h| h.name.clone()).collect()
    }

    /// LibreOffice writes `tabSelected="false"`: adding another one left a file that nothing could read.
    #[test]
    fn the_sheet_in_front_is_said_once() {
        let twice = "tabSelected=\"1\" a=\"1\" tabSelected=\"false\"";
        for old in [twice, "tabSelected=\"false\" a=\"1\"", "a=\"1\" tabSelected='0'", "a=\"1\"\n tabSelected = \"true\"", "a=\"1\""] {
            let (_, mut e) = three();
            for p in e.parts.clone() {
                let xml = String::from_utf8(e.package.part(&p).unwrap()).unwrap();
                let at = xml.find("<sheetViews>").unwrap();
                let end = xml.find("</sheetViews>").unwrap();
                e.package.set(&p, format!("{}<sheetViews><sheetView {old} workbookViewId=\"0\"/>{}", &xml[..at], &xml[end..]).into_bytes());
            }
            for active in [2, 1] {
                e.open_on(active, false).unwrap();
                for (i, p) in e.parts.clone().iter().enumerate() {
                    let xml = String::from_utf8(e.package.part(p).unwrap()).unwrap();
                    let view = &xml[xml.find("<sheetView ").unwrap()..xml.find("</sheetViews>").unwrap()];
                    let (n, chosen) = (view.matches("tabSelected").count(), view.contains("tabSelected=\"1\"") || view.contains("\"true\""));
                    assert!(n <= 1 && chosen == (i == active) && view.contains("a=\"1\"") && view.contains("workbookViewId=\"0\"/>"), "{old} {i}: {view}");
                }
            }
        }
    }
    /// A damaged workbook with nowhere to say which sheet it opens on.
    #[test]
    fn a_workbook_without_windows() {
        for with in ["", "<bookViews></bookViews>", "<bookViews/>"] {
            let (mut l, mut e) = three();
            let xml = String::from_utf8(e.package.part("xl/workbook.xml").unwrap()).unwrap();
            let (at, end) = (xml.find("<sheets>").unwrap(), xml.find("<bookViews>").zip(xml.find("</bookViews>")));
            let xml = match end {
                Some((i, j)) => format!("{}{with}{}", &xml[..i], &xml[j + "</bookViews>".len()..]),
                None => format!("{}{with}{}", &xml[..at], &xml[at..]),
            };
            e.package.set("xl/workbook.xml", xml.into_bytes());
            l.active = 2;
            assert_eq!(reread(&mut e, &l).active, 2, "{with}");
        }
    }
    #[test]
    fn hide_move_and_copy() {
        let (mut l, mut e) = three();
        e.set_print_area(&mut l, 0, Range::read("A1:C9")).unwrap();
        e.hide_sheet(&mut l, 1, true).unwrap();
        assert!(reread(&mut e, &l).sheets[1].hidden);
        e.hide_sheet(&mut l, 0, true).unwrap();
        assert!(e.hide_sheet(&mut l, 2, true).is_err());
        e.hide_sheet(&mut l, 0, false).unwrap();
        e.hide_sheet(&mut l, 1, false).unwrap();
        // Move A to the end: its print area follows it.
        e.move_sheet(&mut l, 0, 2).unwrap();
        assert_eq!(names(&l), ["B", "C", "A"]);
        let r = reread(&mut e, &l);
        assert_eq!(names(&r), ["B", "C", "A"]);
        assert_eq!(r.print_area(2).0, vec![Range::read("A1:C9").unwrap()]);
        assert!(r.print_area(0).0.is_empty());
        assert_eq!(r.visible(&r.sheets[2], 0, 0), "soy A");
        // Copy A, with its area.
        let (k, _) = e.copy_sheet(&mut l, 2).unwrap();
        assert_eq!(names(&l), ["B", "C", "A", "A (2)"]);
        let r = reread(&mut e, &l);
        assert_eq!(r.visible(&r.sheets[k], 0, 0), "soy A");
        assert_eq!(r.print_area(k).0, vec![Range::read("A1:C9").unwrap()]);
        let n = r.names.iter().find(|x| x.sheet == Some(k)).unwrap();
        assert!(n.formula.starts_with("'A (2)'!"));
        // Each step is undone.
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!(names(&l), ["A", "B", "C"]);
    }

    /// A file may say that the sheet in front is any other.
    #[test]
    fn an_active_sheet_past_all_of_them() {
        for n in [u32::MAX as u64, i64::MAX as u64, u64::MAX] {
            let (mut l, mut e) = three();
            e.workbook_xml(|a| {
                let v = a.root.child_mut("bookViews").and_then(|v| v.elems_mut().next()).unwrap();
                ["activeTab", "firstSheet"].iter().for_each(|k| v.set_attr(k, &n.to_string()));
            })
            .unwrap();
            e.copy_sheet(&mut l, 0).unwrap();
            e.add_sheet(&mut l, 0).unwrap();
            e.move_sheet(&mut l, 0, 3).unwrap();
            e.remove_sheet(&mut l, 1).unwrap();
            assert_eq!((l.sheets.len(), names(&reread(&mut e, &l))), (4, names(&l)));
        }
    }

    #[test]
    fn color_protection_and_area() {
        let (mut l, mut e) = three();
        e.tab_color(&mut l, 1, Some(0xFF0000)).unwrap();
        e.protect(&mut l, 2, true).unwrap();
        assert!(e.write(&mut l, 2, vec![(1, 1, "x".into())]).is_err());
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[1].tab_color, Some(0xFF0000));
        assert!(r.sheets[2].protected);
        e.protect(&mut l, 2, false).unwrap();
        e.tab_color(&mut l, 1, None).unwrap();
        e.set_print_area(&mut l, 1, Range::read("B2:D4")).unwrap();
        let r = reread(&mut e, &l);
        assert_eq!((r.sheets[1].tab_color, r.sheets[2].protected), (None, false));
        assert_eq!(r.print_area(1).0, vec![Range::read("B2:D4").unwrap()]);
        e.set_print_area(&mut l, 1, None).unwrap();
        assert!(reread(&mut e, &l).print_area(1).0.is_empty());
    }

    #[test]
    fn password_blocks_unprotect() {
        let mut q = crate::blank::template("H");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", "<sheetData/><sheetProtection password=\"CC3D\" sheet=\"1\"/>").into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        assert!(l.sheets[0].protected);
        assert!(e.protect(&mut l, 0, false).unwrap_err().contains("contraseña"));
        e.unprotect_sheet(&mut l, 0, "abc").unwrap_err();
        assert!(l.sheets[0].protected);
    }
}
