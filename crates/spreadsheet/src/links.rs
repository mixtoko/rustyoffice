//! Cell hyperlinks: to a web page, to an email address, to a file or to another place in the workbook.
use ooxml::light_sort::LightSort as _;
use crate::edit::{err, Editor, R};
use crate::areas::{intersect, subtract};
use crate::dump::{around, insert, ORDER};
use crate::edit::Clipboard;
use crate::{Link, Range, Restyle, Sheet, Workbook};
use ooxml::tree::{Elem, Child};
use ooxml::parts::{edit, rels_path};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

const KIND: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// What is stored for a typed target: web, email or a file outside, `#Sheet!A1` inside. That a file is stored does
/// not mean that it can be opened: whoever opens it looks at where it leads, and asks.
pub fn is_valid_target(d: &str) -> Result<String, String> {
    let d = d.trim();
    if d.is_empty() {
        return Err("Escribe a dónde lleva el enlace".into());
    }
    if let Some(x) = d.strip_prefix('#') {
        return if x.trim().is_empty() { Err("Escribe la celda o el nombre al que lleva".into()) } else { Ok(d.to_string()) };
    }
    let l = d.to_ascii_lowercase();
    let d = if l.starts_with("www.") { format!("https://{d}") } else if !l.contains(':') && d.contains('@') && !d.contains(' ') { format!("mailto:{d}") } else { d.to_string() };
    if ooxml::is_safe_link(&d) && d.len() < 2000 {
        Ok(d)
    } else if is_file(&d) {
        Ok(d)
    } else {
        Err("Solo se admiten enlaces web (http, https), de correo (mailto), a un archivo o a un sitio del libro (#Hoja!A1)".into())
    }
}

impl Workbook {
    /// The target for a place of this workbook typed without its `#`: `Enero`, `Enero!B2`, `'Mi hoja'!A1:C3`.
    pub fn place_named(&self, t: &str) -> Option<String> {
        let t = t.trim();
        let (sheet, cells) = match t.rsplit_once('!') {
            Some((h, c)) => (h, crate::Range::read(&c.replace('$', "")).map(|r| r.a1())?),
            None => (t, "A1".to_string()),
        };
        let name = sheet.strip_prefix('\'').and_then(|h| h.strip_suffix('\'')).map_or_else(|| sheet.to_string(), |h| h.replace("''", "'"));
        let h = &self.sheets.get(self.sheet_index(&name)?)?.name;
        Some(format!("#{}!{cells}", crate::functions::quote_sheet(h)))
    }
}

/// Whether it names a file: with an extension or in some folder, so that a word alone is not one.
pub fn is_file(d: &str) -> bool {
    !ooxml::is_safe_link(d) && ooxml::is_file_link(d) && d.contains(['.', '/', '\\'])
}

/// The letters of a link, underlined.
const LINK_COLOR: u32 = 0x0563C1;
/// Whether a formula of the file is a link and nothing else.
fn is_link_call(t: &str) -> bool {
    t.trim_start_matches('=').get(..10).is_some_and(|s| s.eq_ignore_ascii_case("HYPERLINK(")) && matches!(crate::parse::parse(t.trim_start_matches('=')), Some(crate::parse::Expr::F(..)))
}

/// A text of several lines for an attribute.
fn attribute(t: &str) -> String {
    ooxml::escape_x(t).replace('\n', "_x000a_")
}
/// Cells that links are taken out of, to look among them at once.
struct Holes {
    /// By their first row, and the last row that each one and those before it reach.
    cells: Vec<Range>,
    reach: Vec<u32>,
}
impl Holes {
    fn new(cells: &[Range]) -> Holes {
        let mut cells = cells.to_vec();
        cells.light_sort_by_key(|g| (g.f0, g.c0));
        let mut last = 0;
        let reach = cells.iter().map(|g| {
            last = g.f1.max(last);
            last
        }).collect();
        Holes { cells, reach }
    }
    /// What is left of a range, if something is taken from it.
    fn left(&self, r: Range) -> Option<Vec<Range>> {
        let near = self.cells.get(self.reach.partition_point(|f| *f < r.f0)..self.cells.partition_point(|g| g.f0 <= r.f1))?;
        let mut hits = near.iter().filter(|g| intersect(**g, r).is_some()).peekable();
        hits.peek()?;
        // What is over a hole is over the ones that follow too.
        let (mut done, mut rest) = (vec![], vec![r]);
        for g in hits {
            let (over, below): (Vec<Range>, Vec<Range>) = rest.into_iter().partition(|p| p.f1 < g.f0);
            done.extend(over);
            rest = below.into_iter().flat_map(|p| subtract(p, *g)).collect();
        }
        done.extend(rest);
        Some(done)
    }
}
const TOO_MANY: &str = "Son demasiados enlaces de una vez: pega solo las fórmulas o los valores";

impl Editor {
    /// The look of what was typed: the format that suits it and, in a formula that has become a link,
    /// that of the links, as in Excel. A cell with a look of its own keeps it.
    pub(crate) fn typed_look(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), x: &str, format: Option<std::borrow::Cow<'static, str>>) -> R<Option<u16>> {
        let was = l.sheets[i].style(f, c);
        let mut style = format.map(|k| self.derive(l, was, &Restyle::Format(k.into()))).transpose()?;
        if is_link_call(x) && !self.is_csv() && !l.sheets[i].forbids(crate::protection::Permission::FormatCells) {
            let (s, usual) = (l.styles.style(was), l.styles.font(l.styles.style(0)));
            let letters = l.styles.font(s);
            let plain = letters.color == usual.color && !letters.underline && s.fill.is_none() && s.fancy.is_none();
            if plain && !l.sheets[i].formula(f, c).is_some_and(|t| is_link_call(&t)) {
                let blue = self.derive(l, style.unwrap_or(was), &Restyle::Color(Some(LINK_COLOR)))?;
                style = Some(self.derive(l, blue, &Restyle::Underline(true))?);
            }
        }
        Ok(style)
    }
    /// Takes the links out of `cells` and puts others.
    /// The links that cover more than those cells keep the rest.
    pub(crate) fn put_links(&mut self, l: &mut Workbook, i: usize, cells: &[Range], new: Vec<Link>) -> R<()> {
        let holes = Holes::new(cells);
        let left = |r: Range| holes.left(r);
        let (mut touched, mut pieces) = (false, 0);
        for v in l.sheets[i].links.iter().filter_map(|x| left(x.range)) {
            touched = true;
            pieces += v.len();
            // A file may have thousands over the same cells.
            if pieces > l.sheets[i].links.len() + MOST {
                return Err(TOO_MANY.into());
            }
        }
        if new.is_empty() && !touched {
            return Ok(());
        }
        let part = self.parts[i].clone();
        self.package.refresh();
        // The relationships of the external targets: the same one for all that go to the same place.
        let mut ids: HashMap<&str, String> = HashMap::new();
        if new.iter().any(|x| !x.target.starts_with('#')) {
            let r = rels_path(&part);
            if !self.package.exists(&r) {
                self.package.set(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
            }
            edit(&mut self.package, &r, |a| {
                let mut used: BTreeSet<String> = ooxml::parts::used_ids(&a.root).into_iter().collect();
                let pre = a.root.prefix().to_string();
                let mut n = 0;
                for x in new.iter().filter(|x| !x.target.starts_with('#')) {
                    if ids.contains_key(&x.target[..]) {
                        continue;
                    }
                    let id = loop {
                        n += 1;
                        let id = format!("rId{n}");
                        if used.insert(id.clone()) {
                            break id;
                        }
                    };
                    let mut e = a.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
                    e.set_attr("Id", &id);
                    e.set_attr("Type", KIND);
                    e.set_attr("Target", &x.target);
                    e.set_attr("TargetMode", "External");
                    a.root.children.push(Child::E(e));
                    ids.insert(&x.target, id);
                }
                Ok(())
            })
            .map_err(err)?;
        }
        let x = crate::chunks::text(&self.package.part(&part).map_err(err)?).map_err(err)?;
        let mut removed: BTreeSet<String> = BTreeSet::new();
        let (n, ()) = around(
            &x,
            |a, pre| {
                let old: Vec<Elem> = a.root.child("hyperlinks").map(|b| b.elems().filter(|e| e.is("hyperlink")).cloned().collect()).unwrap_or_default();
                let block = a.root.child("hyperlinks").map(|b| b.childless());
                a.root.remove("hyperlinks");
                let mut remaining = vec![];
                for e in old {
                    let Some(rest) = e.attr("ref").and_then(|r| Range::read(&r)).and_then(left) else {
                        remaining.push(e);
                        continue;
                    };
                    if rest.is_empty() {
                        removed.extend(e.attr("r:id").or_else(|| e.attr("id")));
                    }
                    for g in rest {
                        let mut x = a.copy(&e);
                        x.set_attr("ref", &g.a1());
                        remaining.push(x);
                    }
                }
                for x in &new {
                    let mut e = a.new(&format!("{pre}hyperlink"));
                    e.set_attr("ref", &x.range.a1());
                    match (ids.get(&x.target[..]), x.target.strip_prefix('#')) {
                        (Some(id), _) => e.set_attr("r:id", id),
                        (None, Some(position)) => e.set_attr("location", position),
                        _ => {}
                    }
                    if !x.tip.is_empty() {
                        e.set_attr("tooltip", &attribute(&x.tip));
                    }
                    if !x.display.is_empty() {
                        e.set_attr("display", &attribute(&x.display));
                    }
                    remaining.push(e);
                }
                for id in remaining.iter().filter_map(|e| e.attr("r:id").or_else(|| e.attr("id"))) {
                    removed.remove(&id);
                }
                if remaining.is_empty() {
                    return Ok(());
                }
                let mut b = match block {
                    Some(b) => a.copy(&b),
                    None => a.new(&format!("{pre}hyperlinks")),
                };
                // The r: prefix has to be declared in the sheet.
                if !a.root.attr("xmlns:r").is_some_and(|v| v == REL) && !ids.is_empty() {
                    b.set_attr("xmlns:r", REL);
                }
                b.children.extend(remaining.into_iter().map(Child::E));
                insert(&mut a.root, b, ORDER);
                Ok(())
            },
            |f, _, o| {
                o.push_str(f);
                Ok(())
            },
        )
        .map_err(err)?;
        // The relationships nobody uses any more.
        self.package.set(&part, n.into_bytes());
        let r = rels_path(&part);
        if !removed.is_empty() && self.package.exists(&r) {
            edit(&mut self.package, &r, |a| {
                a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Type").as_deref() == Some(KIND) && e.attr("Id").is_some_and(|id| removed.contains(&id))));
                Ok(())
            })
            .map_err(err)?;
        }
        let h = Arc::make_mut(&mut l.sheets[i]);
        let old = std::mem::take(&mut h.links);
        h.links = old
            .into_iter()
            .flat_map(|x| match left(x.range) {
                Some(v) => v.into_iter().map(|range| Link { range, target: x.target.clone(), tip: x.tip.clone(), display: x.display.clone() }).collect(),
                None => vec![x],
            })
            .chain(new)
            .collect();
        Ok(())
    }
    /// Sets (`Some`) or removes (`None`) the link of a cell; with text, writes it into the cell.
    /// What is read with the pointer over it stays.
    pub fn link(&mut self, l: &mut Workbook, i: usize, cell: (u32, u32), target: Option<String>, text: Option<String>) -> R<()> {
        let tip = l.sheets.get(i).and_then(|h| h.link_at(cell.0, cell.1)).map(|x| x.tip.clone()).unwrap_or_default();
        self.link_with_tip(l, i, cell, target, text, tip)
    }
    /// The same, with what is read with the pointer over it.
    pub fn link_with_tip(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), target: Option<String>, text: Option<String>, tip: String) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda enlaces: guárdalo como Excel".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        crate::protection::allowed(h, crate::protection::Permission::InsertHyperlinks)?;
        if !l.is_open(h, f, c) {
            return Err("La hoja está protegida: estas celdas no se pueden cambiar".into());
        }
        // The one it has can stay, whatever it is.
        let target = target.map(|d| if h.link_at(f, c).is_some_and(|k| k.target == d) { Ok(d) } else { is_valid_target(&d) }).transpose()?;
        let existing = h.link(f, c).is_some();
        let cell = Range::single(f, c);
        let display = text.clone().unwrap_or_else(|| h.link_at(f, c).map(|k| k.display.clone()).unwrap_or_default());
        self.whole(l, (i, cell), |s, l| {
            let new = target.iter().map(|t| Link { range: cell, target: t.clone(), tip: tip.clone(), display: display.clone() }).collect();
            s.put_links(l, i, &[cell], new)?;
            if let Some(t) = text.filter(|t| !t.is_empty()) {
                s.unrecorded(|s| s.write(l, i, vec![(f, c, t)]))?;
            }
            // With the look of a link, as Excel and Calc leave it.
            if target.is_some() && !existing && !l.sheets[i].forbids(crate::protection::Permission::FormatCells) {
                s.unrecorded(|s| s.style(l, i, cell, &|_, _| vec![Restyle::Color(Some(LINK_COLOR)), Restyle::Underline(true)]))?;
            }
            Ok(())
        })
    }
}

/// Links pasted at once: those that a sheet can have in Excel.
const MOST: usize = 65_530;

/// The links of `r`, counted from its corner.
pub(crate) fn copied(h: &Sheet, r: Range) -> Vec<Link> {
    copied_rows(h, r, &|a, b| Some((a - r.f0, b - r.f0)))
}
/// The same when only some of the rows are copied, one after another: `rows` says where those
/// between two arrive, if any does.
pub(crate) fn copied_rows(h: &Sheet, r: Range, rows: &dyn Fn(u32, u32) -> Option<(u32, u32)>) -> Vec<Link> {
    let own = |x: &Link| {
        let p = intersect(x.range, r)?;
        let (f0, f1) = rows(p.f0, p.f1)?;
        Some(Link { range: Range { f0, f1, c0: p.c0 - r.c0, c1: p.c1 - r.c0 }, target: x.target.clone(), tip: x.tip.clone(), display: x.display.clone() })
    };
    h.links.iter().filter_map(own).collect()
}
/// The links of `v` in a copy of some of its columns, in the order of `cols`, counted from the first.
pub(crate) fn of_columns(v: Vec<Link>, cols: &[u32]) -> R<Vec<Link>> {
    let mut o: Vec<Link> = vec![];
    for x in v {
        let mut last = None;
        for (m, _) in (0..).zip(cols).filter(|c| (x.range.c0..=x.range.c1).contains(c.1)) {
            if o.len() >= MOST {
                return Err(TOO_MANY.into());
            }
            match o.last_mut().filter(|_| last.is_some_and(|n: u32| n + 1 == m)) {
                Some(y) => y.range.c1 = m,
                None => o.push(Link { range: Range { c0: m, c1: m, ..x.range }, target: x.target.clone(), tip: x.tip.clone(), display: x.display.clone() }),
            }
            last = Some(m);
        }
    }
    Ok(o)
}
/// The same link seen from another sheet: a cell without its sheet is of the one it was in.
fn from_away(t: &str, sheet: &str) -> String {
    match t.strip_prefix('#') {
        Some(x) if !x.contains('!') && Range::read(x).is_some() => format!("#{}!{x}", crate::functions::quote_sheet(sheet)),
        _ => t.to_string(),
    }
}

impl Editor {
    /// Whether pasting there would bring links or take away those there are.
    pub(crate) fn links_change(&self, l: &Workbook, i: usize, dest: Range, new: bool) -> bool {
        let h = &l.sheets[i];
        !self.is_csv() && crate::protection::allowed(h, crate::protection::Permission::InsertHyperlinks).is_ok() && (new || h.links.iter().any(|x| intersect(x.range, dest).is_some()))
    }
    /// Puts in `dest`, instead of its links, those of what was copied, in each repetition of
    /// `rows` by `cols` cells. With `keep`, those there are stay where nothing arrives.
    pub(crate) fn bring_links(&mut self, l: &mut Workbook, i: usize, dest: Range, what: &Clipboard, transpose: bool, keep: bool) -> R<()> {
        if !self.links_change(l, i, dest, !what.links.is_empty()) {
            return Ok(());
        }
        let (rows, cols) = Self::one_target(dest, what, transpose);
        let name = l.sheets.get(what.sheet).filter(|_| what.sheet != i).map(|h| h.name.clone());
        let unseen = Self::unseen(&l.sheets[i], dest, what, rows);
        let mut v = vec![];
        for x in &what.links {
            let mut g = if transpose { Range { f0: x.range.c0, f1: x.range.c1, c0: x.range.f0, c1: x.range.f1 } } else { x.range };
            let target = name.as_ref().map_or_else(|| x.target.clone(), |n| from_away(&x.target, n));
            // One that goes from side to side of what is repeated is a single one in all of them.
            let (mut down, mut right) = (rows, cols);
            if unseen.is_empty() && g.f0 == 0 && g.f1 >= rows - 1 {
                (g.f1, down) = (dest.f1 - dest.f0, dest.f1 - dest.f0 + 1);
            }
            if g.c0 == 0 && g.c1 >= cols - 1 {
                (g.c1, right) = (dest.c1 - dest.c0, dest.c1 - dest.c0 + 1);
            }
            for f in (dest.f0..=dest.f1).step_by(down as usize).filter(|f| !unseen.contains(f)) {
                for c in (dest.c0..=dest.c1).step_by(right as usize) {
                    if v.len() >= MOST {
                        return Err(TOO_MANY.into());
                    }
                    let r = Range { f0: g.f0 + f, f1: g.f1.saturating_add(f), c0: g.c0 + c, c1: g.c1.saturating_add(c) };
                    v.extend(intersect(r, dest).map(|range| Link { range, target: target.clone(), tip: x.tip.clone(), display: x.display.clone() }));
                }
            }
        }
        let cells: Vec<Range> = if keep {
            v.iter().map(|x| x.range).collect()
        } else if unseen.is_empty() {
            vec![dest]
        } else {
            (dest.f0..=dest.f1).filter(|f| !unseen.contains(f)).map(|f| Range { f0: f, f1: f, ..dest }).collect()
        };
        self.put_links(l, i, &cells, v)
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

    /// A sheet is where a link leads also without its `#`; what is not a sheet of the workbook is not made up.
    #[test]
    fn places_typed_without_their_mark() {
        let l = {
            let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(crate::blank::template("Enero").write().unwrap()).unwrap(), &mut |_| {}).unwrap();
            let mut x = (*l.sheets[0]).clone();
            x.name = "Mi hoja".into();
            l.sheets.push(x.into());
            l
        };
        let p = |t: &str| l.place_named(t);
        assert_eq!([p("enero"), p("Enero!$B$2"), p("Mi hoja!a1:c3")], ["#Enero!A1", "#Enero!B2", "#'Mi hoja'!A1:C3"].map(|x| Some(x.to_string())));
        assert_eq!([p("'Mi hoja'!A1"), p("Marzo!A1"), p("Enero!x"), p("A1")], [Some("#'Mi hoja'!A1".to_string()), None, None, None]);
    }

    /// A cell with `HYPERLINK` leads where its formula says, and nowhere else than a written link could.
    #[test]
    fn links_of_formulas() {
        let mut q = crate::blank::template("Enero");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let v = ["Enero", "=HIPERVINCULO(\"#\"&A1&\"!B3\";\"Ir\")", "=HIPERVINCULO(\"https://a.example\")", "=HIPERVINCULO(\"javascript:x\")", "=1+1"];
        e.write(&mut l, 0, v.iter().enumerate().map(|(k, t)| (k as u32, 0, t.to_string())).collect()).unwrap();
        let to = |f: u32| crate::eval::formula_link(&l, &l.sheets[0], f, 0, crate::eval::LINK_OVER).map(|k| k.target);
        assert_eq!([to(0), to(1), to(2), to(3), to(4)], [None, Some("#Enero!B3".into()), Some("https://a.example".into()), None, None]);
    }

    /// Knowing where one leads does not go through what a file says, however it says it.
    #[test]
    fn a_link_that_costs_too_much_is_none() {
        use crate::eval::{formula_link, LINK_FOLLOWED, LINK_OVER};
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..30_000).map(|f| (f, 0, "1".to_string())).collect()).unwrap();
        e.define_name(&mut l, None, "todo", None, "=H!$A$1:$A$30000").unwrap();
        let mut to = |t: String, most: u64| {
            e.write(&mut l, 0, vec![(0, 3, format!("=HIPERVINCULO({t})"))]).unwrap();
            formula_link(&l, &l.sheets[0], 0, 3, most).map(|k| k.target)
        };
        for x in ["SUMAPRODUCTO(A1:A30000*1)", "SUMA(A:A)", "SUMA(todo)", "CONTAR.SI(A1:A30000;1)", "CONTAR.BLANCO(A1:A30000)", "COINCIDIR(2;A1:A30000)", "SUMA(INDIRECTO(\"A1:A30000\"))", "SUMA(DESREF(A1;0;0;30000;1))", "FILAS(SECUENCIA(30000))"] {
            let t = format!("\"#A\"&{x}*0+1");
            assert_eq!(to(t.clone(), LINK_OVER), None, "{x}");
            assert_eq!(to(t, LINK_FOLLOWED).as_deref(), Some("#A1"), "{x}");
        }
        // Many times a little is a lot too.
        let many = vec!["SUMA(A1:A3000)"; 9].join("+");
        assert_eq!(to(format!("\"#A\"&({many})*0+1"), LINK_OVER), None);
        assert_eq!(to("\"#A\"&SUMA(A1:A3000)*0+1".into(), LINK_OVER).as_deref(), Some("#A1"));
    }

    /// Emptying a cell takes its link too: another text written there is not that link.
    #[test]
    fn an_empty_cell_keeps_no_link() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        for f in 0..3 {
            e.link(&mut l, 0, (f, 0), Some("https://example.org/".into()), Some("web".into())).unwrap();
        }
        e.delete(&mut l, 0, Range::single(1, 0)).unwrap();
        assert_eq!([0, 1, 2].map(|f| l.sheets[0].link(f, 0).is_some()), [true, false, true]);
        e.undo(&mut l, false).unwrap();
        assert_eq!((l.sheets[0].link(1, 0).is_some(), l.visible(&l.sheets[0], 1, 0)), (true, "web".into()));
        e.delete_many(&mut l, 0, &[Range::single(0, 0), Range::single(2, 0)]).unwrap();
        assert_eq!([0, 1, 2].map(|f| l.sheets[0].link(f, 0).is_some()), [false, true, false]);
    }
    /// What is read over a link is the same once it is saved, with its line breaks.
    #[test]
    fn a_tip_of_several_lines() {
        let mut q = crate::blank::template("Hoja1");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let tip = "one\ntwo \"_x000a_\" & three";
        e.link_with_tip(&mut l, 0, (0, 0), Some("https://example.org/".into()), None, tip.into()).unwrap();
        assert_eq!(reread(&mut e, &l).sheets[0].link_at(0, 0).unwrap().tip, tip);
    }
    #[test]
    fn targets() {
        assert_eq!(is_valid_target("www.ejemplo.es").unwrap(), "https://www.ejemplo.es");
        assert_eq!(is_valid_target("ana@ejemplo.es").unwrap(), "mailto:ana@ejemplo.es");
        assert_eq!(is_valid_target("#Hoja2!A1").unwrap(), "#Hoja2!A1");
        for f in ["file:///casa/a%20b.pdf", "informes/enero.xlsx", "..\\foto.png", "C:\\casa\\a.pdf"] {
            assert_eq!(is_valid_target(f).as_deref(), Ok(f));
        }
        for x in ["una palabra", "smb://otro/a.pdf", "ms-word:a.docx", "file:"] {
            assert!(is_valid_target(x).is_err(), "{x}");
        }
        assert!(is_valid_target("javascript:alert(1)").is_err());
        assert!(is_valid_target("").is_err());
    }

    #[test]
    fn set_change_and_remove() {
        let mut q = crate::blank::template("Hoja1");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.link(&mut l, 0, (0, 0), Some("https://ejemplo.es/a?b=1&c=2".into()), Some("Web".into())).unwrap();
        e.link(&mut l, 0, (1, 0), Some("#Hoja1!C5".into()), None).unwrap();
        assert_eq!(l.sheets[0].link(0, 0), Some("https://ejemplo.es/a?b=1&c=2"));
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].link(0, 0), Some("https://ejemplo.es/a?b=1&c=2"));
        assert_eq!(r.sheets[0].link(1, 0), Some("#Hoja1!C5"));
        assert_eq!(r.visible(&r.sheets[0], 0, 0), "Web");
        // Changing leaves a single relationship; removing deletes it.
        e.link(&mut l, 0, (0, 0), Some("mailto:ana@ejemplo.es".into()), None).unwrap();
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].link(0, 0), Some("mailto:ana@ejemplo.es"));
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let rels = String::from_utf8(q.part("xl/worksheets/_rels/sheet1.xml.rels").unwrap().to_vec()).unwrap();
        assert_eq!(rels.matches("hyperlink").count(), 1);
        e.link(&mut l, 0, (0, 0), None, None).unwrap();
        e.link(&mut l, 0, (1, 0), None, None).unwrap();
        let r = reread(&mut e, &l);
        assert!(r.sheets[0].links.is_empty());
        // Undo in one step, together with the text.
        for _ in 0..5 {
            e.undo(&mut l, false).unwrap();
        }
        assert_eq!(l.visible(&l.sheets[0], 0, 0), "");
        assert!(l.sheets[0].links.is_empty());
    }
    /// `=HYPERLINK(…)` looks like a link when it is typed, and one step takes it all back.
    #[test]
    fn a_formula_that_is_a_link() {
        let mut q = crate::blank::template("Uno");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let look = |l: &Workbook, f: u32| {
            let s = l.styles.font(l.styles.style(l.sheets[0].style(f, 0)));
            (s.color == Some(LINK_COLOR), s.underline)
        };
        let put = |e: &mut Editor, l: &mut Workbook, f: u32, t: &str| e.write_typed(l, 0, (f, 0), t.into()).unwrap();
        put(&mut e, &mut l, 0, "=HIPERVINCULO(\"https://ejemplo.com\";\"Web\")");
        assert_eq!((look(&l, 0), l.visible(&l.sheets[0], 0, 0)), ((true, true), "Web".into()));
        e.undo(&mut l, false).unwrap();
        assert_eq!((look(&l, 0), l.sheets[0].cell(0, 0).is_none()), ((false, false), true));
        e.undo(&mut l, true).unwrap();
        assert_eq!(look(&l, 0), (true, true));
        // Made plain by hand, correcting the formula leaves it plain.
        e.style(&mut l, 0, Range::single(0, 0), &|_, _| vec![Restyle::Color(None), Restyle::Underline(false)]).unwrap();
        put(&mut e, &mut l, 0, "=HIPERVINCULO(\"https://ejemplo.com\";\"Otra\")");
        assert_eq!(look(&l, 0), (false, false));
        // One with its own look keeps it, and what only has a link inside is not one.
        e.style(&mut l, 0, Range::single(1, 0), &|_, _| vec![Restyle::Color(Some(0xFF0000))]).unwrap();
        e.style(&mut l, 0, Range::single(2, 0), &|_, _| vec![Restyle::Fill(Some(0xFFFF00))]).unwrap();
        for f in [1, 2] {
            put(&mut e, &mut l, f, "=HIPERVINCULO(\"#A1\")");
        }
        put(&mut e, &mut l, 3, "=HIPERVINCULO(\"#A1\")&\"x\"");
        assert_eq!([1, 2, 3].map(|f| look(&l, f)), [(false, false); 3]);
        assert_eq!(l.styles.font(l.styles.style(l.sheets[0].style(1, 0))).color, Some(0xFF0000));
    }
}
