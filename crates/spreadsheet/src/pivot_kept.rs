//! What a pivot table keeps when it is changed: the attributes of its fields that say nothing of
//! what changes, and the formats of the parts of it that are still there.
use crate::pivot::Definition;
use ooxml::tree::{insert, Child, Elem, Tree};
use std::collections::HashMap;

/// Of a `pivotField`: they do not depend on where it is.
const OF_FIELD: &[&str] = &["numFmtId", "subtotalCaption", "includeNewItemsInFilter", "insertPageBreak", "nonAutoSortDefault", "dragToRow", "dragToCol", "dragToPage", "dragToData", "dragOff", "showDropDowns", "hideNewItems", "showAll"];
/// The lists whose elements are of a part of the table (`pivotArea`).
const PARTS: [&str; 3] = ["formats", "conditionalFormats", "chartFormats"];
/// The field that a `pivotArea` calls the values.
const VALUES: u32 = 4_294_967_294;

/// Some keys of the items of a field, in the order the table lists them.
type Listed = HashMap<usize, Vec<Option<String>>>;
/// The table as it was before changing it.
pub(crate) struct Before {
    parts: Vec<Elem>,
    attrs: Vec<Vec<(String, String)>>,
    items: Listed,
}

/// The items of the fields of a table, with `key` for each field and place in its cache.
fn listed(root: &Elem, key: &dyn Fn(usize, usize) -> Option<String>) -> Listed {
    let fields = root.child("pivotFields").into_iter().flat_map(|x| x.elems()).filter(|e| e.is("pivotField")).enumerate();
    fields.filter_map(|(i, f)| Some((i, f.child("items")?.elems().filter(|e| e.is("item")).map(|e| key(i, e.attr("x")?.parse().ok()?)).collect()))).collect()
}

/// Remembers what may be kept.
pub(crate) fn before(a: &Tree, key: &dyn Fn(usize, usize) -> Option<String>) -> Before {
    let parts: Vec<Elem> = PARTS.iter().filter_map(|n| a.root.child(n).cloned()).collect();
    let attrs = a.root.child("pivotFields").into_iter().flat_map(|x| x.elems()).filter(|e| e.is("pivotField"));
    let attrs = attrs.map(|e| OF_FIELD.iter().filter_map(|k| Some((k.to_string(), e.plain_attr(k)?))).chain(e.plain_attr("sortType").map(|t| ("sortType".to_string(), t))).collect()).collect();
    // Without parts nobody asks for the items.
    let items = if parts.is_empty() { Listed::new() } else { listed(&a.root, key) };
    Before { parts, attrs, items }
}

impl Before {
    /// Puts it back in the table already changed. Returns how many parts were of something that is no
    /// longer where it was.
    pub(crate) fn put(self, a: &mut Tree, was: &Definition, d: &Definition, key: &dyn Fn(usize, usize) -> Option<String>, order: &[&str]) -> usize {
        for (i, e) in a.root.child_mut("pivotFields").into_iter().flat_map(|x| x.elems_mut()).filter(|e| e.is("pivotField")).enumerate() {
            for (k, v) in self.attrs.get(i).into_iter().flatten() {
                match k.as_str() {
                    // Up is how those without anything said come, but then new items go in their place.
                    "sortType" => {
                        let on = |d: &Definition| (d.rows.contains(&i) || d.columns.contains(&i), d.order.get(&i).copied(), (d.by_hand.get(&i).cloned(), d.by_lists(i)));
                        if v == "ascending" && e.attr(k).is_none() && on(d).0 && on(was) == on(d) {
                            e.set_attr(k, v);
                        }
                    }
                    "showAll" if !matches!(v.as_str(), "1" | "true") => {}
                    _ => e.set_attr(k, v),
                }
            }
        }
        if self.parts.is_empty() {
            return 0;
        }
        let now = listed(&a.root, key);
        let mut places: HashMap<usize, HashMap<&str, usize>> = HashMap::new();
        for (f, v) in &now {
            places.insert(*f, v.iter().enumerate().filter_map(|(k, x)| Some((x.as_deref()?, k))).collect());
        }
        // Which axis a field is on, and its place there.
        let on = |d: &Definition, f: i64| -> Option<(u8, usize)> {
            let (rows, cols) = d.levels();
            let level = usize::try_from(f).ok();
            let find = |v: &[Option<usize>]| v.iter().position(|x| *x == level);
            find(&rows).map(|p| (0, p)).or_else(|| find(&cols).map(|p| (1, p))).or_else(|| Some((2, d.filters.iter().position(|x| Some(*x) == level)?)))
        };
        // The values go by what they are.
        let value = |k: usize| -> Option<usize> {
            let v = was.values.get(k)?;
            let nth = was.values[..k].iter().filter(|x| (x.field, x.function) == (v.field, v.function)).count();
            d.values.iter().enumerate().filter(|(_, x)| (x.field, x.function) == (v.field, v.function)).nth(nth).map(|x| x.0)
        };
        let area = |e: &mut Elem| -> bool {
            if let Some(f) = e.attr("field").and_then(|f| f.parse::<i64>().ok()) {
                match (on(was, f), on(d, f)) {
                    (Some(a), Some(b)) if a.0 == b.0 => {
                        if e.attr("fieldPosition").is_some() {
                            e.set_attr("fieldPosition", &b.1.to_string());
                        }
                    }
                    (None, None) => {}
                    _ => return false,
                }
            }
            let Some(list) = e.child_mut("references") else { return true };
            for r in list.elems_mut().filter(|e| e.is("reference")) {
                let Some(f) = r.attr("field").and_then(|f| f.parse::<u32>().ok()) else { continue };
                if f != VALUES && on(was, f as i64).map(|x| x.0) != on(d, f as i64).map(|x| x.0) {
                    return false;
                }
                let had = r.elems().any(|x| x.is("x"));
                r.children.retain_mut(|x| {
                    let Child::E(x) = x else { return true };
                    if !x.is("x") {
                        return true;
                    }
                    let k = x.attr("v").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                    let to = if f == VALUES { value(k) } else { self.items.get(&(f as usize)).and_then(|v| v.get(k)?.as_deref()).and_then(|k| places.get(&(f as usize))?.get(k).copied()) };
                    to.is_some_and(|k| {
                        x.set_attr("v", &k.to_string());
                        true
                    })
                });
                let n = r.elems().filter(|x| x.is("x")).count();
                if had && n == 0 {
                    return false;
                }
                if r.attr("count").is_some() {
                    r.set_attr("count", &n.to_string());
                }
            }
            true
        };
        let mut lost = 0;
        for mut list in self.parts.iter().cloned() {
            list.children.retain_mut(|x| {
                let Child::E(e) = x else { return true };
                // One, or several for a conditional format.
                let kept = match e.child_mut("pivotAreas") {
                    Some(all) => {
                        all.children.retain_mut(|x| if let Child::E(x) = x { !x.is("pivotArea") || area(x) } else { true });
                        let n = all.elems().count();
                        all.set_attr("count", &n.to_string());
                        n > 0
                    }
                    None => e.child_mut("pivotArea").is_none_or(&area),
                };
                lost += !kept as usize;
                kept
            });
            let n = list.elems().count();
            if n > 0 {
                list.set_attr("count", &n.to_string());
                insert(&mut a.root, list, order);
            }
        }
        lost
    }
}
