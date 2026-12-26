//! The ribbon with what was hidden taken out and with the tabs and groups of the user. Its tables
//! are the ones of the program until something is changed.
use super::*;
use ribbon::{Entry, Group, Item, Tab, When};

/// The context of the names that the user gives: they are not translated.
const OWN: &str = "propio::";
/// This many go big; with more, all are small.
const BIG: usize = 4;

pub(in crate::ui) fn tabs(k: Kind) -> &'static [Tab] {
    let changed = mine().filter(|m| m.all.of.get(k as usize).is_some_and(|b| !b.without.is_empty() || !b.tabs.is_empty() || !b.groups.is_empty()));
    match changed {
        Some(m) => m.tabs[k as usize].get_or_init(|| made(k, &m.all.of[k as usize])),
        None => places::tabs(k),
    }
}
/// How a tab of the user is written where its groups say which tab they are in.
pub(super) fn tab_key(name: &str) -> String {
    format!("{OWN}{name}")
}
pub(super) fn group_key(tab: &str, group: &str) -> String {
    format!("{tab}/{group}")
}
/// The tables live as long as the program, as those that it has: a few kilobytes for each change.
fn keep(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}
fn made(k: Kind, b: &file::Bars) -> &'static [Tab] {
    let out = |key: &str| b.without.iter().any(|x| x == key);
    let own = |tab: &str| b.groups.iter().filter(|g| g.tab == tab).filter_map(|g| group(k, g)).collect::<Vec<Group>>();
    let mut mine: Vec<Tab> = vec![];
    for name in &b.tabs {
        let key = tab_key(name);
        let groups = own(&key);
        if !groups.is_empty() && !out(&key) {
            mine.push(Tab { name: keep(key), when: When::Always, groups: Vec::leak(groups) });
        }
    }
    let mut v: Vec<Tab> = vec![];
    for t in places::tabs(k) {
        // Before those that come and go.
        if t.when != When::Always {
            v.append(&mut mine);
        }
        if out(t.name) {
            continue;
        }
        let mut groups: Vec<Group> = t.groups.iter().filter(|g| !out(&group_key(t.name, g.name))).copied().collect();
        groups.extend(own(t.name));
        if !groups.is_empty() {
            v.push(Tab { groups: Vec::leak(groups), ..*t });
        }
    }
    v.append(&mut mine);
    if v.first().is_none_or(|t| t.when != When::Always) {
        // Whatever the file says, there is one.
        v.insert(0, places::tabs(k)[0]);
    }
    Vec::leak(v)
}
fn group(k: Kind, g: &file::Group) -> Option<Group> {
    let v: Vec<&'static Known> = g.orders.iter().filter_map(|x| by_key(k, x)).map(|i| &catalog(k)[i]).collect();
    let big = v.len() <= BIG;
    let items: Vec<Item> = v.iter().map(|x| match (x.key.strip_prefix('>'), big) {
        (Some(path), true) => Item::BigList(x.icon, x.name, Vec::leak(vec![Entry::Inside(path)])),
        (Some(path), false) => Item::SmallList(x.icon, x.name, Vec::leak(vec![Entry::Inside(path)])),
        (None, true) => Item::Big(x.icon, x.name, x.order),
        (None, false) => Item::Small(x.icon, x.name, x.order),
    }).collect();
    let icon = v.first()?.icon;
    Some(Group { name: keep(format!("{OWN}{}", g.name)), icon: if icon.is_empty() { ribbon::icons::MY_BARS } else { icon }, keep: 2, corner: None, items: Vec::leak(items) })
}
/// Whether some tab that is always there would be left.
pub(super) fn some_left(k: Kind, b: &file::Bars) -> bool {
    places::tabs(k).iter().any(|t| {
        t.when == When::Always && !b.without.iter().any(|x| x == t.name) && t.groups.iter().any(|g| !b.without.contains(&group_key(t.name, g.name)))
    }) || b.tabs.iter().any(|n| {
        let key = tab_key(n);
        !b.without.contains(&key) && b.groups.iter().any(|g| g.tab == key && group_has_orders(k, g))
    })
}
fn group_has_orders(k: Kind, g: &file::Group) -> bool {
    g.orders.iter().any(|x| by_key(k, x).is_some())
}
