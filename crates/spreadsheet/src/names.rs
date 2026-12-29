//! Defined names: create, change and delete them, with workbook or sheet scope.
use ooxml::light_sort::LightSort as _;
use crate::edit::{Editor, R};
use crate::functions::{quote_sheet, tokens, Token};
use crate::recalc::{Graph, Pos};
use crate::{letters, Workbook, Name, Range};
use ooxml::tree::{Elem, Child};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

/// The names of a workbook, in the order of the file, and where each one is. Every formula with a
/// name asks for it, so with thousands of both the list cannot be gone through each time.
#[derive(Clone, Default)]
pub struct Names {
    list: Vec<Name>,
    /// Places of each name in small letters; made when somebody asks and forgotten with any change.
    places: OnceLock<HashMap<String, Vec<u32>>>,
}
/// As the list: whether somebody has already asked is no difference between two workbooks.
impl std::fmt::Debug for Names {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.list.fmt(f)
    }
}
impl From<Vec<Name>> for Names {
    fn from(list: Vec<Name>) -> Names {
        Names { list, places: OnceLock::new() }
    }
}
impl std::ops::Deref for Names {
    type Target = Vec<Name>;
    fn deref(&self) -> &Vec<Name> {
        &self.list
    }
}
impl std::ops::DerefMut for Names {
    fn deref_mut(&mut self) -> &mut Vec<Name> {
        self.places.take();
        &mut self.list
    }
}
impl Names {
    /// The ones called so, whatever their sheet and capitals.
    pub(crate) fn called(&self, n: &str) -> impl Iterator<Item = &Name> {
        let v = (!self.list.is_empty()).then(|| {
            let places = self.places.get_or_init(|| {
                let mut m = HashMap::<String, Vec<u32>>::with_capacity(self.list.len());
                for (i, x) in self.list.iter().enumerate() {
                    m.entry(x.name.to_lowercase()).or_default().push(i as u32);
                }
                m
            });
            places.get(&n.to_lowercase())
        });
        v.flatten().into_iter().flatten().map(|i| {
            #[cfg(test)]
            LOOKED.set(LOOKED.get() + 1);
            &self.list[*i as usize]
        })
    }
}
#[cfg(test)]
thread_local! {
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Excel's own names (print area, titles…) start like this; they are not shown in the manager.
const OWN: &str = "_xlnm.";

/// Whether `n` can be a defined name: a letter, `_` or `\` first, then letters, digits, `_`, `.`
/// and `\`; never something that reads as a cell (`A1`, `R1C1`) nor a logical value.
pub fn valid(n: &str) -> R<()> {
    let mut c = n.chars();
    let Some(p) = c.next() else { return Err("Escribe un nombre".into()) };
    if n.chars().count() > 255 {
        return Err("Un nombre admite como mucho 255 caracteres".into());
    }
    if !(p.is_alphabetic() || p == '_' || p == '\\') || !c.all(|x| x.is_alphanumeric() || matches!(x, '_' | '.' | '\\')) {
        return Err("Un nombre empieza por una letra o «_» y solo lleva letras, números, «_» y puntos".into());
    }
    let m = n.to_uppercase();
    let r1c1 = |s: &str| {
        let s = s.strip_prefix('R').map_or(s, |r| r.trim_start_matches(|x: char| x.is_ascii_digit()));
        let s = s.strip_prefix('C').map_or(s, |r| r.trim_start_matches(|x: char| x.is_ascii_digit()));
        s.is_empty()
    };
    if crate::cell_ref(&m).is_some() || r1c1(&m) || ["TRUE", "FALSE", "VERDADERO", "FALSO"].contains(&m.as_str()) {
        return Err("Ese nombre se confunde con una celda o un valor".into());
    }
    if m.starts_with(&OWN.to_uppercase()) {
        return Err("Ese nombre está reservado".into());
    }
    Ok(())
}

/// Names a person defined, for the manager: not Excel's own nor hidden ones.
pub fn visible(l: &Workbook) -> Vec<&Name> {
    // Each slicer has a name of its own that says nothing.
    let slicers: Vec<&str> = l.sheets.iter().flat_map(|h| &h.objects).filter_map(|o| if let crate::Content::Slicer(s) = &o.content { Some(&*s.cache) } else { None }).collect();
    let mut v: Vec<&Name> = l.names.iter().filter(|n| !(n.formula == "#N/A" && slicers.iter().any(|s| s.eq_ignore_ascii_case(&n.name)))).filter(|n| !n.name.starts_with(OWN) && !crate::views::is_own_name(&n.name) && !ooxml::chart::modern::is_own_name(&n.name) && !n.name.starts_with("_xlfn.")).collect();
    v.light_sort_by_cached_key(|n| (n.name.to_lowercase(), n.sheet));
    v
}

/// `Sheet1!$A$1:$B$3`: an absolute reference to the range, for a new name.
pub fn absolute_ref(l: &Workbook, sheet: usize, r: Range) -> String {
    let a = |f: u32, c: u32| format!("${}${}", letters(c), f + 1);
    let h = l.sheets.get(sheet).map(|h| quote_sheet(&h.name)).unwrap_or_default();
    if (r.f0, r.c0) == (r.f1, r.c1) { format!("{h}!{}", a(r.f0, r.c0)) } else { format!("{h}!{}:{}", a(r.f0, r.c0), a(r.f1, r.c1)) }
}

/// The sheet and range a name or reference stands for, seen from sheet `spreadsheet`.
pub fn range_of(l: &Workbook, text: &str, sheet: usize) -> Option<(usize, Range)> {
    let t = text.trim().trim_start_matches('=');
    match l.name(t, sheet) {
        Some(n) => range_of_ref(l, &n.formula, sheet),
        None => table_range(l, t).or_else(|| range_of_ref(l, t, sheet)),
    }
}
/// The data of a table, by its name.
fn table_range(l: &Workbook, t: &str) -> Option<(usize, Range)> {
    let (i, k) = l.table_named(t)?;
    let x = &l.sheets[i].tables[k];
    let (f0, f1) = x.data()?;
    Some((i, Range { f0, f1, ..x.range }))
}

/// Like [`range_of`], for a reference only: names are not looked up.
pub fn range_of_ref(l: &Workbook, text: &str, sheet: usize) -> Option<(usize, Range)> {
    let t = text.trim().trim_start_matches('=');
    let h = match t.rsplit_once('!') {
        Some((n, _)) => {
            let n = n.trim_matches('\'').replace("''", "'");
            l.sheet_index(&n)?
        }
        None => sheet,
    };
    let r = t.rsplit('!').next()?;
    // Whole columns and rows too.
    let col = |s: &str| s.replace('$', "").chars().all(|c| c.is_ascii_alphabetic()) && !s.is_empty();
    let row = |s: &str| s.replace('$', "").chars().all(|c| c.is_ascii_digit()) && !s.is_empty();
    if let Some((a, b)) = r.split_once(':') {
        if col(a) && col(b) {
            let (x, y) = (crate::cell_ref(&format!("{}1", a.replace('$', "")))?.1, crate::cell_ref(&format!("{}1", b.replace('$', "")))?.1);
            return Some((h, Range { f0: 0, c0: x.min(y), f1: crate::MAX_ROWS - 1, c1: x.max(y) }));
        }
        if row(a) && row(b) {
            let (x, y) = (crate::cell_ref(&format!("A{}", a.replace('$', "")))?.0, crate::cell_ref(&format!("A{}", b.replace('$', "")))?.0);
            return Some((h, Range { f0: x.min(y), c0: 0, f1: x.max(y), c1: crate::MAX_COLS - 1 }));
        }
    }
    Some((h, Range::read(r)?))
}

/// Whether a formula says one of those names, in small letters.
fn says(t: &str, names: &HashSet<String>) -> bool {
    // Cheap test first: most formulas do not even contain the text.
    if names.len() < 8 {
        let m = t.to_lowercase();
        if !names.iter().any(|b| m.contains(b.as_str())) {
            return false;
        }
    }
    tokens(t).iter().any(|x| matches!(x, Token::Ident(s) if names.contains(&s.to_lowercase())))
}
/// The formulas that say one of them.
fn users(l: &Workbook, names: &HashSet<String>) -> Vec<Pos> {
    if names.is_empty() {
        return vec![];
    }
    l.sheets.iter().enumerate().flat_map(|(i, h)| h.formulas.iter().filter(|(f, c, _)| h.formula(*f, *c as u32).is_some_and(|t| says(&t, names))).map(move |(f, c, _)| (i, *f, *c as u32))).collect()
}
/// Formulas that use a name that does not say what it did, also through other names.
pub(crate) fn users_of_changed(l: &Workbook, before: &Names) -> Vec<Pos> {
    let was: HashSet<(&str, Option<usize>, &str)> = before.iter().map(|n| (&*n.name, n.sheet, &*n.formula)).collect();
    let mut all: HashSet<String> = l.names.iter().filter(|n| !was.contains(&(&*n.name, n.sheet, &*n.formula))).map(|n| n.name.to_lowercase()).collect();
    let mut last = all.clone();
    while !last.is_empty() {
        last = l.names.iter().filter(|n| !all.contains(&n.name.to_lowercase()) && says(&n.formula, &last)).map(|n| n.name.to_lowercase()).collect();
        all.extend(last.iter().cloned());
    }
    users(l, &all)
}

/// The cells of a name are of a sheet, as Excel writes them: without it they do not move with what is
/// inserted, and each sheet reads its own.
fn with_sheet(formula: &str, sheet: &str) -> String {
    let v = tokens(formula);
    let (mut i, mut o, mut said) = (0, String::with_capacity(formula.len() + 16), false);
    while i < v.len() {
        // Several sheets, that may be called as a cell: `Q1:Q3!A1`.
        if let Some((_, _, n)) = crate::sheet_span::span(&v, i) {
            v[i..i + n].iter().for_each(|t| o.push_str(t.text()));
            (i, said) = (i + n, true);
            continue;
        }
        let n = crate::parse::read_ref(&v, i).filter(|_| v.get(i + 1) != Some(&Token::Op("("))).map_or(0, |r| r.2);
        if n > 0 && !said {
            o.push_str(sheet);
            o.push('!');
        }
        said = matches!(&v[i], Token::Ident(t) if t.ends_with('!'));
        v[i..i + n.max(1)].iter().for_each(|t| o.push_str(t.text()));
        i += n.max(1);
    }
    o
}

impl Editor {
    /// Defines a name, or changes `before` (name and scope) into it. `cell_ref` is what the
    /// user wrote, in Spanish, with or without `=`.
    pub fn define_name(&mut self, l: &mut Workbook, before: Option<(&str, Option<usize>)>, name: &str, sheet: Option<usize>, cell_ref: &str) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda nombres: guárdalo como Excel".into());
        }
        let name = name.trim();
        valid(name)?;
        if sheet.is_some_and(|h| h >= l.sheets.len()) {
            return Err("No existe esa hoja".into());
        }
        self.name_books(l, std::iter::once(cell_ref.trim()))?;
        let near = l.typed(cell_ref, &mut |_| Err("Escribe el enlace en una celda".into()))?;
        let r = near.as_deref().unwrap_or(cell_ref).trim().trim_start_matches('=').trim();
        if r.is_empty() {
            return Err("Escribe a qué se refiere el nombre".into());
        }
        // Its own name too: a LAMBDA may call itself.
        let formula = crate::functions::from_local_with(r, &|n| n.to_lowercase() == name.to_lowercase() || l.defined(n))?;
        let formula = with_sheet(&formula, &quote_sheet(&l.sheets[sheet.unwrap_or(l.active).min(l.sheets.len() - 1)].name));
        let same = |n: &Name, (x, h): (&str, Option<usize>)| n.sheet == h && n.name.to_lowercase() == x.to_lowercase();
        if l.names.iter().any(|n| same(n, (name, sheet)) && before.is_none_or(|a| !same(n, a))) {
            return Err("Ya hay un nombre así en ese ámbito".into());
        }
        if before.is_some_and(|a| !l.names.iter().any(|n| same(n, a))) {
            return Err("Ese nombre ya no existe".into());
        }
        let old = before.map(|a| a.0.to_string());
        let seen = before.filter(|a| a.0 != name).map(|a| crate::cameras::by_name(l, a)).unwrap_or_default();
        let new = Name { name: name.into(), sheet, formula };
        let before = before.map(|(n, h)| (n.to_string(), h));
        self.whole(l, (l.active, Range::single(0, 0)), |s, l| {
            let far = l.uncovered(std::iter::once(&*new.formula));
            s.books_dirty |= !far.is_empty();
            l.miss(far);
            s.write_names(l, before.as_ref(), Some(&new))?;
            if let Some((was, _)) = before.as_ref().filter(|_| !seen.is_empty()) {
                s.name_in_cameras(l, &seen, was, &new)?;
            }
            s.recompute_names(l, &[Some(name), old.as_deref()]);
            Ok(())
        })
    }

    pub fn remove_name(&mut self, l: &mut Workbook, name: &str, sheet: Option<usize>) -> R<()> {
        if !l.names.iter().any(|n| n.sheet == sheet && n.name.eq_ignore_ascii_case(name)) {
            return Err("Ese nombre ya no existe".into());
        }
        let before = (name.to_string(), sheet);
        self.whole(l, (l.active, Range::single(0, 0)), |s, l| {
            s.write_names(l, Some(&before), None)?;
            s.recompute_names(l, &[Some(name)]);
            Ok(())
        })
    }

    /// Takes `before` out of the workbook and puts `new` in, in the XML and in the model.
    pub(crate) fn write_names(&mut self, l: &mut Workbook, before: Option<&(String, Option<usize>)>, new: Option<&Name>) -> R<()> {
        let es = |e: &Elem, (n, h): &(String, Option<usize>)| e.attr("name").is_some_and(|x| x.to_lowercase() == n.to_lowercase()) && e.attr("localSheetId").and_then(|x| x.trim().parse::<usize>().ok()) == *h;
        self.workbook_xml(|a| {
            let pre = match a.root.prefix() {
                "" => String::new(),
                p => format!("{p}:"),
            };
            let e = new.map(|n| {
                let mut e = a.new(&format!("{pre}definedName"));
                e.set_attr("name", &n.name);
                if let Some(h) = n.sheet {
                    e.set_attr("localSheetId", &h.to_string());
                }
                e.set_text(&n.formula);
                e
            });
            if a.root.child("definedNames").is_none() {
                if e.is_none() {
                    return;
                }
                let d = a.new(&format!("{pre}definedNames"));
                crate::dump::insert(&mut a.root, d, crate::tabs::WORKBOOK);
            }
            let Some(d) = a.root.child_mut("definedNames") else { return };
            // In place, so the order and other attributes (comment, hidden) stay.
            let k = before.and_then(|x| d.children.iter().position(|h| matches!(h, Child::E(y) if es(y, x))));
            match (k, e) {
                (Some(k), Some(e)) => {
                    if let Child::E(y) = &mut d.children[k] {
                        let n = new.map(|n| n.name.clone()).unwrap_or_default();
                        y.set_attr("name", &n);
                        match e.attr("localSheetId") {
                            Some(h) => y.set_attr("localSheetId", &h),
                            None => y.remove_attr("localSheetId"),
                        }
                        y.set_text(&e.text());
                    }
                }
                (Some(k), None) => {
                    d.children.remove(k);
                }
                (None, Some(e)) => d.children.push(Child::E(e)),
                (None, None) => {}
            }
            if d.elems().next().is_none() {
                a.root.remove("definedNames");
            }
        })?;
        let v = Arc::make_mut(&mut l.names);
        if let Some((n, h)) = before {
            v.retain(|x| !(x.sheet == *h && x.name.to_lowercase() == n.to_lowercase()));
        }
        v.extend(new.cloned());
        Ok(())
    }

    /// The same with those that say the table `name`, which has another size: also in a name.
    pub(crate) fn recompute_naming(&mut self, l: &mut Workbook, name: &str) {
        let says = |t: &str| crate::tables::mentions(t, name);
        let through: Vec<String> = l.names.iter().filter(|n| says(&n.formula)).map(|n| n.name.clone()).collect();
        if !through.is_empty() {
            self.recompute_names(l, &through.iter().map(|n| Some(&**n)).collect::<Vec<_>>());
        }
        let users: Vec<Pos> = l.sheets.iter().enumerate().flat_map(|(i, h)| h.formulas.iter().filter(|(f, c, _)| h.formula(*f, *c as u32).is_some_and(|t| says(&t))).map(move |(f, c, _)| (i, *f, *c as u32))).collect();
        if users.is_empty() {
            return;
        }
        let g = self.take_graph(l);
        let mut what = g.affected(l, &users);
        what.extend(users);
        what.light_sort();
        what.dedup();
        self.graph = Some(g);
        self.recompute(l, &what, &mut vec![]);
    }
    /// Formulas that use these names get their result again, and so does whatever uses them.
    pub(crate) fn recompute_names(&mut self, l: &mut Workbook, names: &[Option<&str>]) {
        let searched: HashSet<String> = names.iter().flatten().map(|n| n.to_lowercase()).collect();
        let users = users(l, &searched);
        // Names feed the graph: it is built again for the new definitions.
        self.forget_graph();
        if users.is_empty() {
            return;
        }
        let g = Graph::new(l);
        let mut what = g.affected(l, &users);
        what.extend(users);
        what.light_sort();
        what.dedup();
        self.graph = Some(g);
        self.recompute(l, &what, &mut vec![]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    /// Without its sheet, `$B$1` was another cell as soon as a row was inserted above, and in each sheet.
    #[test]
    fn the_cells_of_a_name_are_of_the_sheet_where_it_is_defined() {
        let (mut l, mut e) = crate::pivot::tests::workbook(&["E;200", "10;0"]);
        for (n, is) in [("Bend", "=LAMBDA(f;f*$B$1/2)"), ("Top", "=SUMA($A$1:$B$2;\"B1\";0)"), ("Whole", "=SUMA($B:$B)"), ("Twice", "=2*Bend(1)")] {
            e.define_name(&mut l, None, n, None, is).unwrap();
        }
        let s = quote_sheet(&l.sheets[0].name);
        let said = |l: &Workbook, n: &str| l.name(n, 0).unwrap().formula.clone();
        assert_eq!(said(&l, "Top"), format!("SUM({s}!$A$1:$B$2,\"B1\",0)"));
        assert_eq!(said(&l, "Whole"), format!("SUM({s}!$B:$B)"));
        assert_eq!(with_sheet("SUM(Q1:Q3!A1,LOG10(B2),Z!C3:D4,E5:F6)", "S"), "SUM(Q1:Q3!A1,LOG10(S!B2),Z!C3:D4,S!E5:F6)");
        e.write(&mut l, 0, vec![(1, 2, "=Bend(3)".into()), (1, 3, "=Twice".into())]).unwrap();
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 1).unwrap();
        e.insert(&mut l, 0, crate::edit::Axis2::Columns, 0, 1).unwrap();
        e.recalculate_all(&mut l).unwrap();
        assert_eq!([3, 4].map(|c| l.visible(&l.sheets[0], 2, c)), ["300", "200"]);
        // From another sheet it is the same cell.
        e.add_sheet(&mut l, 0).unwrap();
        e.write(&mut l, 1, vec![(0, 0, "=Bend(1)".into())]).unwrap();
        assert_eq!(l.visible(&l.sheets[1], 0, 0), "100");
    }
    /// The formula was there before the sheet that it looks for, which goes at the end or between others.
    #[test]
    fn a_sheet_that_a_formula_was_waiting_for() {
        for at_the_end in [true, false] {
            let mut q = crate::blank::template("Uno");
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let mut e = Editor::from_package(q).unwrap();
            let mut own = 0;
            if !at_the_end {
                e.add_sheet(&mut l, 0).unwrap();
                e.rename(&mut l, 1, "Tres").unwrap();
                own = 1;
            }
            let base = crate::labels::label("Hoja");
            e.write(&mut l, own, vec![(0, 0, format!("={base}1!B2+1")), (1, 0, "=A1*2".into()), (2, 0, "7".into())]).unwrap();
            let see = |l: &Workbook, i: usize| (0..3).map(|f| l.visible(&l.sheets[i], f, 0)).collect::<Vec<_>>();
            let before = see(&l, own);
            assert!(before[0].starts_with('#'), "{before:?}");
            assert_eq!(e.add_sheet(&mut l, 0).unwrap(), 1);
            let own_now = own + own;
            assert_eq!(see(&l, own_now), ["1", "2", "7"]);
            e.write(&mut l, 1, vec![(1, 1, "4".into())]).unwrap();
            assert_eq!(see(&l, own_now), ["5", "10", "7"]);
            e.undo(&mut l, false).unwrap();
            e.undo(&mut l, false).unwrap();
            assert_eq!(see(&l, own), before);
        }
    }
    fn workbook() -> (Workbook, Editor) {
        let mut q = crate::blank::template("Hoja1");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.add_sheet(&mut l, 0).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "2".into()), (1, 0, "3".into()), (0, 1, "=Tasa*10".into()), (1, 1, "=B1+1".into())]).unwrap();
        (l, e)
    }
    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        Workbook::from_package(&mut q, &mut |_| {}).unwrap()
    }
    fn show(l: &Workbook, a1: &str) -> String {
        let (f, c) = crate::cell_ref(a1).unwrap();
        l.visible(&l.sheets[0], f, c)
    }

    #[test]
    fn a_name_is_found_without_looking_at_the_others() {
        let (mut l, _) = workbook();
        let name = |n: String, sheet, f: &str| Name { name: n, sheet, formula: f.into() };
        let mut v: Vec<Name> = (0..3000).map(|i| name(format!("Name_{i}"), None, "1")).collect();
        v.push(name("ÑU".into(), None, "2"));
        v.push(name("ñu".into(), Some(1), "3"));
        l.names = Arc::new(v.into());
        LOOKED.set(0);
        for i in 0..3000 {
            assert!(l.defined(&format!("NAME_{i}")) && l.name(&format!("name_{i}"), 0).is_some());
        }
        assert!(LOOKED.get() <= 3 * 3000, "{}", LOOKED.get());
        let says = |l: &Workbook, n: &str, h| l.name(n, h).map(|x| x.formula.clone());
        assert_eq!((says(&l, "Ñu", 0).as_deref(), says(&l, "Ñu", 1).as_deref(), says(&l, "other", 0)), (Some("2"), Some("3"), None));
        // Any change is seen at once.
        Arc::make_mut(&mut l.names).retain(|x| x.sheet.is_none());
        Arc::make_mut(&mut l.names).push(name("Other".into(), None, "4"));
        assert_eq!((says(&l, "Ñu", 1).as_deref(), says(&l, "other", 0).as_deref()), (Some("2"), Some("4")));
    }
    #[test]
    fn valid_names() {
        for n in ["Tasa", "_x", "Ventas.2024", "Año", "\\raro"] {
            assert!(valid(n).is_ok(), "{n}");
        }
        for n in ["", "A1", "xfd3", "R1C1", "R", "c", "1a", "a b", "Verdadero", "_xlnm.Print_Area", "a-b"] {
            assert!(valid(n).is_err(), "{n}");
        }
    }

    #[test]
    fn define_change_and_remove() {
        let (mut l, mut e) = workbook();
        assert_eq!(show(&l, "B1"), "#¿NOMBRE?");
        e.define_name(&mut l, None, "Tasa", None, "=Hoja1!$A$1").unwrap();
        assert_eq!((show(&l, "B1"), show(&l, "B2")), ("20".into(), "21".into()));
        // A cell of the new range now feeds the formula.
        e.write(&mut l, 0, vec![(0, 0, "5".into())]).unwrap();
        assert_eq!(show(&l, "B1"), "50");
        assert!(e.define_name(&mut l, None, "tasa", None, "1").is_err(), "same name, same scope");
        // Change what it refers to, and its name.
        e.define_name(&mut l, Some(("Tasa", None)), "Tasa", None, "Hoja1!$A$2").unwrap();
        assert_eq!(show(&l, "B1"), "30");
        let r = reread(&mut e, &l);
        assert_eq!(visible(&r).iter().map(|n| (n.name.as_str(), n.formula.as_str())).collect::<Vec<_>>(), [("Tasa", "Hoja1!$A$2")]);
        // A sheet-scoped one hides the workbook one on its sheet.
        e.define_name(&mut l, None, "Tasa", Some(0), "SUMA(1;2)").unwrap();
        assert_eq!(show(&l, "B1"), "30");
        assert_eq!(reread(&mut e, &l).name("Tasa", 0).map(|n| n.formula.clone()), Some("SUM(1,2)".into()));
        e.remove_name(&mut l, "Tasa", Some(0)).unwrap();
        e.remove_name(&mut l, "Tasa", None).unwrap();
        assert_eq!(show(&l, "B1"), "#¿NOMBRE?");
        assert!(visible(&reread(&mut e, &l)).is_empty());
        // Undo brings it back with its values.
        e.undo(&mut l, false).unwrap();
        assert_eq!(show(&l, "B1"), "30");
    }

    #[test]
    fn ranges_of_names_and_references() {
        let (mut l, mut e) = workbook();
        e.define_name(&mut l, None, "Zona", None, "'Hoja2'!$B$2:$C$4").unwrap();
        assert_eq!(range_of(&l, "Zona", 0), Some((1, Range::read("B2:C4").unwrap())));
        assert_eq!(range_of(&l, "b3", 0), Some((0, Range::read("B3").unwrap())));
        assert_eq!(range_of(&l, "Hoja2!A1:A2", 0), Some((1, Range::read("A1:A2").unwrap())));
        assert_eq!(range_of(&l, "C:D", 0).map(|x| x.1.f1), Some(crate::MAX_ROWS - 1));
        assert_eq!(range_of(&l, "nada", 0), None);
        assert_eq!(absolute_ref(&l, 1, Range::read("B2:C4").unwrap()), "Hoja2!$B$2:$C$4");
    }
}
