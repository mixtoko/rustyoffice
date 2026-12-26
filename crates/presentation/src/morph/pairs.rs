//! Which object of a slide is each one of the next.
use ooxml::light_sort::LightSort as _;
use super::Object;
use std::collections::HashMap;

/// Most objects of a slide, and most pairs looked at to choose the nearest ones.
const MAX_OBJECTS: usize = 3000;
const MAX_LOOKS: usize = 400_000;

/// What two objects have in common if they are the same one, by how sure it is.
const RULES: [fn(&Object) -> Option<String>; 5] = [
    // The names that ask for it.
    |o| o.name.starts_with("!!").then(|| o.name.clone()),
    // The same thing with the same text or picture.
    |o| (!o.text.is_empty() || o.picture.is_some()).then(|| format!("{}|{:?}|{}", o.kind, o.picture, o.text)),
    // Titles and the like, whatever they say.
    |o| o.placeholder.as_ref().filter(|_| o.picture.is_none()).map(|p| if p == "ctrTitle" { "title".into() } else { p.clone() }),
    // The same one of a copy of the slide.
    |o| (!o.name.is_empty() && o.picture.is_none()).then(|| format!("{}|{}", o.kind, o.name)),
    // Any other of its kind with nothing written.
    |o| (!o.kind.is_empty() && o.text.is_empty() && o.picture.is_none() && !o.kind.starts_with("graphicFrame")).then(|| o.kind.clone()),
];

fn distance(a: &Object, b: &Object) -> f32 {
    let c = |o: &Object| (o.bbox[0] + o.bbox[2] / 2., o.bbox[1] + o.bbox[3] / 2.);
    let (p, q) = (c(a), c(b));
    let d = (p.0 - q.0).hypot(p.1 - q.1);
    if d.is_finite() { d } else { f32::MAX }
}
/// For each object of `b`, the one of `a` it was, if any. Each one is used once.
pub(super) fn pairs(a: &[Object], b: &[Object]) -> Option<Vec<Option<usize>>> {
    if a.len().max(b.len()) > MAX_OBJECTS {
        return None;
    }
    let mut mate: Vec<Option<usize>> = vec![None; b.len()];
    let mut used = vec![false; a.len()];
    let mut left = MAX_LOOKS;
    for rule in RULES {
        let mut keys: HashMap<String, (Vec<usize>, Vec<usize>)> = HashMap::new();
        for (i, o) in a.iter().enumerate().filter(|(i, _)| !used[*i]) {
            if let Some(k) = rule(o) {
                keys.entry(k).or_default().0.push(i);
            }
        }
        for (j, o) in b.iter().enumerate().filter(|(j, _)| mate[*j].is_none()) {
            if let Some(v) = rule(o).and_then(|k| keys.get_mut(&k)) {
                v.1.push(j);
            }
        }
        // Always in the same order, whatever the table is.
        let mut groups: Vec<_> = keys.into_values().filter(|v| !v.1.is_empty()).collect();
        groups.light_sort_by_key(|v| v.0[0]);
        for (from, to) in groups {
            let n = from.len() * to.len();
            if n > left {
                for (i, j) in from.into_iter().zip(to) {
                    (mate[j], used[i]) = (Some(i), true);
                }
                continue;
            }
            left -= n;
            // Those with the same name first, and then the nearest ones.
            let mut all: Vec<(bool, f32, usize, usize)> = from.iter().flat_map(|i| to.iter().map(move |j| (*i, *j))).map(|(i, j)| (a[i].name != b[j].name, distance(&a[i], &b[j]), i, j)).collect();
            all.light_sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)).then((p.2, p.3).cmp(&(q.2, q.3))));
            for (_, _, i, j) in all {
                if !used[i] && mate[j].is_none() {
                    (mate[j], used[i]) = (Some(i), true);
                }
            }
        }
    }
    Some(mate)
}
