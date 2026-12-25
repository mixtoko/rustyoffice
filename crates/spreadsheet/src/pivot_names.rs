//! What somebody wrote in a pivot table in place of the names of the source, and the order they
//! put its items in.
use super::{Definition, Item};
use ooxml::xml::Node;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What a text of the table names, but for its items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Named {
    Field(usize),
    Value(usize),
    /// The labels that the compact form has instead of the names of the fields.
    Rows,
    Columns,
    Total,
}

impl Definition {
    /// The name of an item, if it is not its own text.
    pub fn item_name(&self, field: usize, i: &Item) -> Option<&str> {
        self.item_names.get(&field)?.get(&i.key()).map(String::as_str)
    }
    /// The text of an item as the table shows it.
    pub fn item_text(&self, field: usize, i: &Item) -> String {
        self.item_name(field, i).map_or_else(|| i.text(), String::from)
    }
    /// The items of a field, in the order somebody gave them, and which one each code is now.
    pub(super) fn sorted_by_hand(&self, field: usize, items: Vec<Item>, mut rank: Vec<u32>) -> (Vec<Item>, Vec<u32>) {
        let Some(list) = self.by_hand.get(&field).filter(|_| self.by(field).is_none()) else { return (items, rank) };
        let place: HashMap<&str, usize> = list.iter().enumerate().rev().map(|(i, k)| (k.as_str(), i)).collect();
        let at: Vec<usize> = items.iter().map(|x| place.get(x.key().as_str()).copied().unwrap_or(usize::MAX)).collect();
        let mut order: Vec<usize> = (0..items.len()).collect();
        ooxml::light_sort::sort_positions(&mut order, &mut |a, b| at[a].cmp(&at[b]).then(a.cmp(&b)));
        let mut new = vec![0u32; items.len()];
        order.iter().enumerate().for_each(|(to, was)| new[*was] = to as u32);
        rank.iter_mut().for_each(|r| *r = new[*r as usize]);
        let mut items: Vec<Option<Item>> = items.into_iter().map(Some).collect();
        (order.into_iter().filter_map(|i| items[i].take()).collect(), rank)
    }
    /// A field leaves the axis it was on: the values stay where they were.
    pub fn leave_axis(&mut self, field: usize) {
        let axis = if self.on_rows { &self.rows } else { &self.columns };
        if let Some((p, i)) = self.position.as_mut().zip(axis.iter().position(|x| *x == field)) {
            *p -= (i < *p) as usize;
        }
    }
    /// The fields of the rows or of the columns, and nothing where the names of the values are.
    pub fn axis(&self, rows: bool) -> Vec<Option<usize>> {
        let (a, b) = self.levels();
        if rows { a } else { b }
    }
    /// Puts the names of the values among those of an axis, before the field that is there.
    pub fn place_values(&mut self, on_rows: bool, at: usize) {
        let n = if on_rows { self.rows.len() } else { self.columns.len() };
        (self.on_rows, self.position) = (on_rows, (at < n).then_some(at));
    }
    /// Gives a name to a field, an item (by its key) or a value of the table; an empty one takes it away.
    pub(crate) fn rename(&mut self, fields: &[String], titles: &[String], what: &Named, name: &str) -> Result<(), String> {
        let name = name.trim();
        let own = (!name.is_empty()).then(|| name.to_string());
        let same = |a: &str| a.trim().to_lowercase() == name.to_lowercase();
        // What the fields and the values are called now, but for this one.
        let taken = |but: Option<usize>, value: Option<usize>| {
            own.is_some() && (fields.iter().enumerate().any(|(i, n)| Some(i) != but && same(self.names.get(&i).unwrap_or(n))) || titles.iter().enumerate().any(|(i, n)| Some(i) != value && same(n)))
        };
        const TAKEN: &str = "Otro campo de la tabla dinámica ya se llama así";
        match *what {
            Named::Field(f) => {
                if taken(Some(f), None) {
                    return Err(TAKEN.into());
                }
                match own.filter(|n| fields.get(f) != Some(n)) {
                    Some(n) => drop(self.names.insert(f, n)),
                    None => drop(self.names.remove(&f)),
                }
            }
            Named::Value(k) => {
                if taken(None, Some(k)) {
                    return Err(TAKEN.into());
                }
                if let Some(v) = self.values.get_mut(k) {
                    v.name = own;
                }
            }
            Named::Rows => self.captions.rows = own,
            Named::Columns => self.captions.columns = own,
            Named::Total => self.captions.total = own,
        }
        Ok(())
    }
    pub(crate) fn rename_item(&mut self, field: usize, items: &[Item], key: &str, name: &str) -> Result<(), String> {
        let name = name.trim();
        let Some(item) = items.iter().find(|x| x.key() == key) else { return Ok(()) };
        if name.is_empty() || name == item.text() {
            if let Some(l) = self.item_names.get_mut(&field) {
                l.remove(key);
            }
        } else {
            let lower = name.to_lowercase();
            if items.iter().any(|x| x.key() != key && self.item_text(field, x).to_lowercase() == lower) {
                return Err("Otro elemento del campo ya se llama así".into());
            }
            self.item_names.entry(field).or_default().insert(key.into(), name.into());
        }
        self.item_names.retain(|_, l| !l.is_empty());
        Ok(())
    }
}

/// Reads the names of the fields and of their items, and the order these have. `names` are those of
/// the source and `items` those of the cache.
pub(crate) fn read(d: &mut Definition, fields: &[&Node], names: &[String], items: &[Vec<Item>]) {
    for (i, p) in fields.iter().enumerate().take(names.len()) {
        if let Some(n) = p.attr("name").filter(|n| !n.trim().is_empty() && *n != names[i]) {
            d.names.insert(i, n.into());
        }
        let Some(all) = items.get(i) else { continue };
        let listed: Vec<(&Node, &Item)> = p.child("items").into_iter().flat_map(|l| l.all_items("item")).filter(|x| x.attr("t").is_none_or(|t| t == "data")).filter_map(|x| Some((x, all.get(x.num::<usize>("x")?)?))).collect();
        let own: BTreeMap<String, String> = ooxml::light_sort::small_map(listed.iter().filter_map(|(x, item)| Some((item.key(), x.attr("n").filter(|n| !n.is_empty())?.to_string()))));
        if !own.is_empty() {
            d.item_names.insert(i, own);
        }
        // By its values, what the file has is not an order somebody chose.
        if !d.rows.contains(&i) && !d.columns.contains(&i) || d.by(i).is_some() || p.child("autoSortScope").is_some() {
            continue;
        }
        let mut list: Vec<&Item> = listed.into_iter().map(|x| x.1).collect();
        let sorted = |list: &[&Item]| !list.windows(2).any(|w| w[0].compare(w[1]).is_gt());
        if p.attr("sortType") == Some("descending") {
            // Some programs list them up all the same.
            if sorted(&list) {
                continue;
            }
            list.reverse();
        }
        if !sorted(&list) {
            let mut seen = HashSet::new();
            d.by_hand.insert(i, list.iter().map(|x| x.key()).filter(|k| seen.insert(k.clone())).collect());
        }
    }
}

#[cfg(test)]
#[path = "pivot_names_tests.rs"]
mod tests;
