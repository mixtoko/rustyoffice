//! Fields of a pivot table shown in groups: dates by years, quarters, months or days, numbers by
//! intervals, and the groups made by hand that a file brings.
use ooxml::light_sort::small_map;
use super::{Definition, Item, MAX_FIELDS};
use crate::Workbook;
use ooxml::groups::{Steps, Unit};
pub(crate) use ooxml::groups::MAX_IN_ALL;
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;

/// How a field is grouped.
#[derive(Clone, Debug, PartialEq)]
pub enum By {
    /// Dates by a unit, or numbers without one. A bound that is not given is where the data
    /// starts or ends. The step is of numbers, and of dates only by days.
    Steps { unit: Option<Unit>, start: Option<f64>, end: Option<f64>, step: f64 },
    /// By hand: the group of each item that is in one, by its key.
    Names(BTreeMap<String, String>),
    /// Not a group: a field computed from the sums of others, with the formula of the file.
    Formula(String),
}
/// Groups that are a field of their own, or a calculated field.
#[derive(Clone, Debug, PartialEq)]
pub struct Extra {
    pub name: String,
    /// The field they are over: a column, or another one of these before it. None (the biggest
    /// number) of a calculated one.
    pub base: usize,
    pub by: By,
}
/// Groups over other groups, as deep as this.
const MAX_LEVELS: usize = 16;
const TOO_MANY: &str = "Saldrían demasiados grupos: elige tramos más grandes";
/// Takes `n` groups from those that can still be made.
fn take(room: &mut usize, n: usize) -> Result<(), String> {
    *room = room.checked_sub(n).ok_or(TOO_MANY)?;
    Ok(())
}
/// Names of the fields of dates.
const UNIT_NAMES: [(Unit, &str); 7] = [
    (Unit::Seconds, "Segundos"),
    (Unit::Minutes, "Minutos"),
    (Unit::Hours, "Horas"),
    (Unit::Days, "Días"),
    (Unit::Months, "Meses"),
    (Unit::Quarters, "Trimestres"),
    (Unit::Years, "Años"),
];
pub fn unit_name(u: Unit) -> &'static str {
    UNIT_NAMES.iter().find(|x| x.0 == u).map_or("", |x| x.1)
}

impl Definition {
    /// Columns of the source.
    pub fn width(&self) -> usize {
        (self.origin.c1 - self.origin.c0 + 1).min(MAX_FIELDS) as usize
    }
    /// Fields there are: the columns, and the groups that are fields.
    pub(crate) fn len(&self) -> usize {
        self.width() + self.extra.len()
    }
    /// How a field is grouped, if it is.
    pub fn by(&self, field: usize) -> Option<&By> {
        match field.checked_sub(self.width()) {
            Some(k) => self.extra.get(k).map(|x| &x.by),
            None => self.grouped.get(&field),
        }
    }
    /// The column a field takes its items from; none of them if it is wrong, or too deep.
    pub fn column(&self, mut field: usize) -> usize {
        for _ in 0..=MAX_LEVELS {
            let Some(k) = field.checked_sub(self.width()) else { return field };
            match self.extra.get(k) {
                Some(x) if x.base < field => field = x.base,
                _ => return usize::MAX,
            }
        }
        usize::MAX
    }
    /// Its groups can be computed.
    pub(crate) fn sound(&self) -> bool {
        (self.extra.is_empty() || self.len() <= MAX_FIELDS as usize) && self.grouped.iter().all(|(c, by)| *c < self.width() && matches!(by, By::Steps { .. })) && (self.width()..self.len()).all(|f| self.calculated(f).is_some() || self.column(f) < self.width())
    }
    /// The units a column of dates is grouped by.
    pub fn units(&self, column: usize) -> BTreeSet<Unit> {
        let extra = self.extra.iter().filter(|x| x.base == column).map(|x| &x.by);
        self.grouped.get(&column).into_iter().chain(extra).filter_map(|by| if let By::Steps { unit, .. } = by { *unit } else { None }).collect()
    }
    /// The fields that go with a column of dates in groups, the biggest unit first: without its
    /// years, a month would be that of all of them.
    pub fn with_column(&self, column: usize) -> Vec<usize> {
        let v: BTreeMap<Unit, usize> = small_map(self.extra.iter().enumerate().filter(|x| x.1.base == column).filter_map(|(k, x)| if let By::Steps { unit: Some(u), .. } = &x.by { Some((*u, self.width() + k)) } else { None }));
        v.into_values().rev().collect()
    }
    /// Groups a column of dates by those units, all with the same bounds. The smallest one stays
    /// in the column, and each of the others is a field of its own, before it.
    pub fn group_dates(&mut self, l: &Workbook, column: usize, units: &BTreeSet<Unit>, start: Option<f64>, end: Option<f64>, step: f64) -> Result<(), String> {
        let smallest = *units.first().ok_or("Elige al menos una forma de agrupar")?;
        let by = |u: Unit| By::Steps { unit: Some(u), start, end, step: if u == Unit::Days && units.len() == 1 { step } else { 1. } };
        self.regroup(l, column, by(smallest), units.iter().skip(1).map(|u| (*u, by(*u))).collect())
    }
    /// Groups a column of numbers by intervals.
    pub fn group_numbers(&mut self, l: &Workbook, column: usize, start: Option<f64>, end: Option<f64>, step: f64) -> Result<(), String> {
        self.regroup(l, column, By::Steps { unit: None, start, end, step }, vec![])
    }
    fn regroup(&mut self, l: &Workbook, column: usize, own: By, more: Vec<(Unit, By)>) -> Result<(), String> {
        if column >= self.width() {
            return Err("Ese campo ya es un grupo: agrupa el de sus datos".into());
        }
        if self.extra.iter().any(|x| x.base == column && matches!(x.by, By::Names(_))) {
            return Err("Ese campo tiene grupos hechos a mano: quítalos antes".into());
        }
        // Tried first: nothing changes if it cannot be.
        let raw = super::raw_items(l, self, column, usize::MAX);
        for by in std::iter::once(&own).chain(more.iter().map(|x| &x.1)) {
            steps(by, &raw, l.f1904)?;
        }
        let same = self.grouped.get(&column) == Some(&own);
        if !same {
            self.collapsed.remove(&column);
            // A timeline goes on: its days are kept apart from the groups.
            let hidden = self.hidden.remove(&column).unwrap_or_default();
            if !self.grouped.contains_key(&column) && self.between.get(&column).is_none_or(|s| crate::timelines::outside(&raw, *s) != hidden) {
                self.between.remove(&column);
            }
        }
        self.grouped.insert(column, own);
        let w = self.width();
        // The ones there were keep their name, their place and what is hidden in them.
        let mut kept = vec![];
        for (u, by) in more {
            let at = self.extra.iter().position(|x| x.base == column && matches!(x.by, By::Steps { unit, .. } if unit == Some(u)));
            match at {
                Some(k) => {
                    if self.extra[k].by != by {
                        self.hidden.remove(&(w + k));
                        self.collapsed.remove(&(w + k));
                    }
                    self.extra[k].by = by;
                    kept.push(w + k);
                }
                None => {
                    let names: BTreeSet<String> = super::fields(l, self).iter().map(|n| n.to_lowercase()).collect();
                    let base = crate::labels::label(unit_name(u));
                    let long = format!("{base} ({})", super::fields(l, self)[column]);
                    let name = [base.to_string(), long.clone()].into_iter().chain((2..).map(|k| format!("{long} {k}"))).find(|n| !names.contains(&n.to_lowercase())).unwrap_or_default();
                    self.extra.push(Extra { name, base: column, by });
                    let f = self.len() - 1;
                    kept.push(f);
                    // Before the column, and before the smaller ones.
                    for axis in [&mut self.rows, &mut self.columns, &mut self.filters] {
                        let small = |x: &usize| *x == column || kept.contains(x);
                        if let Some(at) = axis.iter().position(small) {
                            axis.insert(at, f);
                            break;
                        }
                    }
                }
            }
        }
        let gone: Vec<usize> = (w..self.len()).filter(|f| self.extra[f - w].base == column && !kept.contains(f)).collect();
        self.drop_extra(&gone);
        Ok(())
    }
    /// Whether a field can go in groups: if it is of dates, and its smallest and biggest values.
    pub fn groupable(&self, l: &Workbook, field: usize) -> Option<(bool, f64, f64)> {
        let column = self.column(field);
        if column >= self.width() {
            return None;
        }
        let raw = super::raw_items(l, self, column, usize::MAX);
        if raw.iter().any(|x| !matches!(x, Item::Num(_) | Item::Empty)) {
            return None;
        }
        let nums = || raw.iter().filter_map(|x| if let Item::Num(v) = x { Some(*v) } else { None });
        let (min, max) = (nums().reduce(f64::min)?, nums().reduce(f64::max)?);
        let h = l.sheets.get(self.sheet)?;
        let first = (self.origin.f0 + 1..=self.origin.f1).filter_map(|f| h.cell(f, self.origin.c0 + column as u32)).find(|x| x.kind == crate::Kind::Num);
        let dates = match self.grouped.get(&column) {
            Some(By::Steps { unit, .. }) => unit.is_some(),
            _ => min >= 0. && max < 2_958_466. && first.is_some_and(|x| l.styles.format(x.style).is_date()),
        };
        Some((dates, min, max))
    }
    /// Whether [`Definition::ungroup`] would change something.
    pub fn in_groups(&self, field: usize) -> bool {
        if self.calculated(field).is_some() {
            return false;
        }
        let column = self.column(field);
        self.by(field).is_some() || self.grouped.contains_key(&column) || (self.width()..self.len()).any(|f| self.column(f) == column)
    }
    /// Shows a field without groups: all those of its column, or only the ones made by hand.
    pub fn ungroup(&mut self, l: &Workbook, field: usize) {
        let w = self.width();
        if let (true, Some(By::Names(_))) = (field >= w, self.by(field)) {
            let mut gone = vec![field];
            // Those over it go too.
            for f in field + 1..self.len() {
                if gone.contains(&self.extra[f - w].base) {
                    gone.push(f);
                }
            }
            return self.drop_extra(&gone);
        }
        let column = self.column(field);
        if self.grouped.remove(&column).is_none() {
            let gone: Vec<usize> = (w..self.len()).filter(|f| self.column(*f) == column).collect();
            self.drop_extra(&gone);
            return;
        }
        self.hidden.remove(&column);
        self.collapsed.remove(&column);
        if let Some(span) = self.between.get(&column) {
            let out = crate::timelines::outside(&super::raw_items(l, self, column, usize::MAX), *span);
            if !out.is_empty() {
                self.hidden.insert(column, out);
            }
        }
        let gone: Vec<usize> = (w..self.len()).filter(|f| self.extra[f - w].base == column).collect();
        self.drop_extra(&gone);
    }
    /// Takes away those fields; the ones after them move back.
    pub(super) fn drop_extra(&mut self, gone: &[usize]) {
        if gone.is_empty() {
            return;
        }
        let w = self.width();
        let to = |f: usize| (!gone.contains(&f)).then(|| f - gone.iter().filter(|g| **g < f).count());
        for v in [&mut self.rows, &mut self.columns, &mut self.filters] {
            *v = v.iter().filter_map(|f| to(*f)).collect();
        }
        for m in [&mut self.hidden, &mut self.collapsed] {
            *m = small_map(std::mem::take(m).into_iter().filter_map(|(f, s)| Some((to(f)?, s))));
        }
        self.order = small_map(std::mem::take(&mut self.order).into_iter().filter_map(|(f, s)| Some((to(f)?, s))));
        self.top = small_map(std::mem::take(&mut self.top).into_iter().filter_map(|(f, s)| Some((to(f)?, s))));
        self.values.retain_mut(|v| to(v.field).map(|f| v.field = f).is_some());
        let mut f = w;
        self.extra.retain(|_| {
            f += 1;
            !gone.contains(&(f - 1))
        });
        for x in &mut self.extra {
            if x.base != usize::MAX {
                x.base = to(x.base).unwrap_or(x.base);
            }
        }
    }
}

/// The groups by steps of the items of a column.
fn steps(by: &By, raw: &[Item], f1904: bool) -> Result<Steps, String> {
    let By::Steps { unit, start, end, step } = by else { return Err("Esos grupos no se entienden".into()) };
    if raw.iter().any(|x| !matches!(x, Item::Num(_) | Item::Empty)) {
        return Err("Un campo agrupado tiene textos o errores entre sus fechas o números: corrígelos o desagrúpalo".into());
    }
    let (min, max) = raw.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, x| if let Item::Num(v) = x { (m.0.min(*v), m.1.max(*v)) } else { m });
    if min > max {
        return Err("Un campo agrupado no tiene ninguna fecha ni número".into());
    }
    let day = |v: f64| if unit.is_some() { v.floor() } else { v };
    let a = start.unwrap_or(day(min));
    let b = end.unwrap_or(if unit.is_some() { max.floor() + 1. } else { max }.max(a));
    let whole = raw.iter().all(|x| !matches!(x, Item::Num(v) if v.fract() != 0.));
    if b < a {
        return Err("El final de los grupos va antes que el principio".into());
    }
    if step.is_nan() || *step <= 0. {
        return Err("Cada tramo tiene que ser mayor que cero".into());
    }
    if unit.is_some() && (min < 0. || max >= 2_958_466.) {
        return Err("Un campo agrupado por fechas tiene números que no son fechas".into());
    }
    Steps::new(*unit, a, b, end.is_none(), *step, whole, f1904).ok_or_else(|| TOO_MANY.into())
}

/// The items of a field, sorted, and which one of them each item of its column is. `room` are the
/// groups that can still be made.
pub(super) fn arrange(d: &Definition, field: usize, raw: &[Item], f1904: bool, room: &mut usize) -> Result<(Vec<Item>, Vec<u32>), String> {
    let sorted = |v: &[Item]| {
        let mut idx: Vec<usize> = (0..v.len()).collect();
        ooxml::light_sort::sort_positions(&mut idx, &mut |a, b| v[a].compare(&v[b]));
        let mut rank = vec![0; v.len()];
        idx.iter().enumerate().for_each(|(p, i)| rank[*i] = p as u32);
        (idx.iter().map(|i| v[*i].clone()).collect::<Vec<_>>(), rank)
    };
    match d.by(field) {
        None => Ok(sorted(raw)),
        Some(by @ By::Steps { start, .. }) => {
            let s = steps(by, raw, f1904)?;
            take(room, s.len())?;
            let mut items: Vec<Item> = s.names().into_iter().enumerate().map(|(i, t)| Item::Group(i as u32, t)).collect();
            // Nothing is before a start that is where the data starts: the place is of the blanks.
            if start.is_none() && raw.contains(&Item::Empty) {
                items[0] = Item::Empty;
            }
            Ok((items, raw.iter().map(|x| if let Item::Num(v) = x { s.place(*v) as u32 } else { 0 }).collect()))
        }
        Some(By::Names(of)) => {
            let base = d.extra.get(field - d.width()).map_or(usize::MAX, |x| x.base);
            take(room, raw.len())?;
            let (list, first) = arrange(d, base, raw, f1904, room)?;
            // The different ones, as they come.
            let mut seen: HashMap<String, u32> = HashMap::new();
            let mut names = vec![];
            let to: Vec<u32> = list
                .iter()
                .map(|x| {
                    let x = of.get(&x.key()).map_or_else(|| x.clone(), |n| Item::Txt(n.clone()));
                    *seen.entry(x.key()).or_insert_with(|| {
                        names.push(x);
                        names.len() as u32 - 1
                    })
                })
                .collect();
            let (items, rank) = sorted(&names);
            Ok((items, first.iter().map(|k| rank[to[*k as usize] as usize]).collect()))
        }
        Some(By::Formula(_)) => Err(super::GONE.into()),
    }
}

/// `fieldGroup` of a field of the cache, or nothing. `shared` are the items its column has in the
/// file, in their order: perhaps some that the source no longer has.
pub(crate) fn group_xml(d: &Definition, field: usize, shared: &[Item], calc: &super::Calc, f1904: bool) -> Result<String, String> {
    let w = d.width();
    let items = &calc.items;
    let parent = (0..d.extra.len()).rev().find(|k| d.extra[*k].base == field).map(|k| w + k);
    let par = parent.map(|p| format!(" par=\"{p}\"")).unwrap_or_default();
    let Some(by) = d.by(field).filter(|_| d.calculated(field).is_none()) else { return Ok(if par.is_empty() { par } else { format!("<fieldGroup{par}/>") }) };
    let base = field.checked_sub(w).map_or(field, |k| d.extra[k].base);
    let mut o = format!("<fieldGroup{par} base=\"{base}\">");
    let own = items.get(&field).map_or(&[][..], |v| v);
    match by {
        By::Steps { unit, start, end, .. } => {
            let s = steps(by, calc.raw.get(&base).map_or(&[][..], |v| v), f1904)?;
            o.push_str("<rangePr");
            if start.is_some() {
                o.push_str(" autoStart=\"0\"");
            }
            if end.is_some() {
                o.push_str(" autoEnd=\"0\"");
            }
            let _ = match unit {
                Some(u) => {
                    let day = |v: f64| crate::timelines::iso_time(if f1904 { v + 1462. } else { v });
                    let interval = if *u == Unit::Days && s.step > 1. { format!(" groupInterval=\"{}\"", s.step) } else { String::new() };
                    write!(o, " groupBy=\"{}\" startDate=\"{}\" endDate=\"{}\"{interval}/>", u.xml(), day(s.start), day(s.end))
                }
                None => write!(o, " startNum=\"{}\" endNum=\"{}\" groupInterval=\"{}\"/>", s.start, s.end, s.step),
            };
        }
        By::Names(of) => {
            let list = if d.by(base).is_some() { items.get(&base).map_or(&[][..], |v| v) } else { shared };
            let place: HashMap<String, usize> = own.iter().enumerate().map(|(i, x)| (x.key(), i)).collect();
            let _ = write!(o, "<discretePr count=\"{}\">", list.len());
            for x in list {
                let key = x.key();
                let k = of.get(&key).map_or(key, |n| n.to_lowercase());
                let _ = write!(o, "<x v=\"{}\"/>", place.get(&k).copied().unwrap_or(0));
            }
            o.push_str("</discretePr>");
        }
        By::Formula(_) => {}
    }
    let _ = write!(o, "<groupItems count=\"{}\">", own.len());
    for x in own {
        let _ = match x {
            Item::Num(n) => write!(o, "<n v=\"{n}\"/>"),
            Item::Empty => write!(o, "<s v=\"(blank)\"/>"),
            x => write!(o, "<s v=\"{}\"/>", escape(&x.text())),
        };
    }
    o.push_str("</groupItems></fieldGroup>");
    Ok(o)
}

/// Reads the groups of the fields of a cache into `d`, whose source is known. Gives the items of
/// each field in the order of the file; `shared` are those of the columns.
pub(crate) fn read_groups(d: &mut Definition, fields: &[&Node], mut shared: Vec<Vec<Item>>, f1904: bool) -> Result<Vec<Vec<Item>>, &'static str> {
    const ODD: &str = "tiene unos grupos que no se entienden";
    let w = d.width();
    if fields.len() > w && fields.len() > MAX_FIELDS as usize {
        return Err(ODD);
    }
    for (f, node) in fields.iter().enumerate() {
        if let Some(t) = node.attr("formula") {
            if f < w {
                return Err("tiene un campo calculado en el sitio de una columna");
            }
            let by = By::Formula(t.trim().trim_start_matches('=').trim().to_string());
            d.extra.push(Extra { name: node.attr("name").unwrap_or("").trim().to_string(), base: usize::MAX, by });
            shared.push(vec![]);
            continue;
        }
        let of = node.child("fieldGroup").filter(|g| g.child("groupItems").is_some());
        let Some(g) = of else {
            if f >= w {
                return Err(ODD);
            }
            continue;
        };
        let base = g.num::<usize>("base").unwrap_or(f);
        let nodes = &g.child("groupItems").ok_or(ODD)?.children;
        let texts = || nodes.iter().map(crate::pivot_edit::item_cache);
        let (by, items) = if let Some(r) = g.child("rangePr") {
            if base >= w || (f < w && base != f) {
                return Err(ODD);
            }
            let unit = match r.attr("groupBy").unwrap_or("range") {
                "range" => None,
                u => Some(Unit::from_xml(u).ok_or(ODD)?),
            };
            let day = |s: &str| crate::pivot_edit::date(s).map(|v| if f1904 { v - 1462. } else { v });
            let bound = |number: &str, date: &str| if unit.is_some() { r.attr(date).and_then(day) } else { r.num::<f64>(number).filter(|v| v.is_finite()) };
            let auto = |k: &str| !matches!(r.attr(k), Some("0" | "false"));
            let (start, end) = (bound("startNum", "startDate"), bound("endNum", "endDate"));
            let step = r.num::<f64>("groupInterval").unwrap_or(1.);
            if !(step.is_finite() && step > 0.) || (!auto("autoStart") && start.is_none()) || (!auto("autoEnd") && end.is_none()) {
                return Err(ODD);
            }
            let raw = shared.get(base).ok_or(ODD)?;
            let whole = !raw.iter().any(|x| matches!(x, Item::Num(v) if v.fract() != 0.));
            // Their names here, by their place there: the file may be in another language.
            let known = start.zip(end).and_then(|(a, b)| Steps::new(unit, a, b, auto("autoEnd"), step, whole, f1904)).filter(|s| s.len() == nodes.len() && unit != Some(Unit::Years)).map(|s| s.names());
            let named = |(i, x): (usize, Item)| {
                let text = known.as_ref().map_or_else(|| x.text(), |k| k[i].clone());
                let blank = i == 0 && auto("autoStart") && !x.text().starts_with('<');
                if blank { Item::Empty } else { Item::Group(i as u32, text) }
            };
            let items: Vec<Item> = texts().enumerate().map(named).collect();
            (By::Steps { unit, start: start.filter(|_| !auto("autoStart")), end: end.filter(|_| !auto("autoEnd")), step }, items)
        } else {
            let x = g.child("discretePr").ok_or(ODD)?;
            // Only over a field before it.
            if f < w || base >= f || base >= w && d.column(base) >= w {
                return Err(ODD);
            }
            let items: Vec<Item> = texts().collect();
            let list = shared.get(base).ok_or(ODD)?;
            let to: Vec<usize> = x.children.iter().filter_map(|x| x.num::<usize>("v")).collect();
            if to.len() != list.len() || to.iter().any(|k| *k >= items.len()) {
                return Err(ODD);
            }
            let mut of = BTreeMap::new();
            for (x, k) in list.iter().zip(&to) {
                // One alone with its own name is not in any group.
                if items[*k].key() != x.key() {
                    of.insert(x.key(), items[*k].text());
                }
            }
            (By::Names(of), items)
        };
        if f < w {
            d.grouped.insert(f, by);
            shared[f] = items;
        } else {
            d.extra.push(Extra { name: node.attr("name").unwrap_or("").trim().to_string(), base, by });
            if d.column(f) >= w {
                return Err(ODD);
            }
            shared.push(items);
        }
    }
    if !d.sound() {
        return Err(ODD);
    }
    Ok(shared)
}

#[cfg(test)]
#[path = "pivot_groups_tests.rs"]
mod tests;
