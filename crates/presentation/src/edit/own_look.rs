//! Shapes and letters that keep, where they are pasted, the look they had: the colours and the letters
//! of their theme by their value, and what their texts took from the master they were in.
use super::transfer::{chart_record, find, read_chart, record, records, MAGIC, MAX_TOTAL};
use super::*;
use crate::{family, inherited, with_map};
use ooxml::text_edit::RPR_ORDER;
use ooxml::theme::values::said;
use ooxml::theme::Theme;
use ooxml::xml::Node;

/// Levels of a list style.
const LEVELS: usize = 9;
const LEVEL_ORDER: [&str; 17] = ["lnSpc", "spcBef", "spcAft", "buClrTx", "buClr", "buSzTx", "buSzPct", "buSzPts", "buFontTx", "buFont", "buNone", "buAutoNum", "buChar", "buBlip", "tabLst", "defRPr", "extLst"];
/// A theme or a chart with more than this is left as it is.
const MAX_PART: usize = 16 << 20;

/// A list or a format says a few things: more than these are of no program.
const MOST: usize = 200;

/// Of these there is one of each group.
fn group(n: &str) -> &str {
    match n {
        "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill" => "fill",
        "buClrTx" | "buClr" => "buClr",
        "buSzTx" | "buSzPct" | "buSzPts" => "buSz",
        "buFontTx" | "buFont" => "buFont",
        "buNone" | "buAutoNum" | "buChar" | "buBlip" => "bullet",
        "noAutofit" | "normAutofit" | "spAutoFit" => "autofit",
        "prstGeom" | "custGeom" => "geometry",
        n => n,
    }
}
/// What `e` does not say and `from` does.
fn fill_in(e: &mut Elem, from: &Elem, order: &[&str]) {
    for (k, v) in from.attributes() {
        if !k.contains(':') && e.attr(&k).is_none() {
            e.set_attr(&k, &v);
        }
    }
    for x in from.elems().filter(|x| !x.is("extLst")).take(MOST) {
        if let Some(own) = e.child_mut(x.local()).filter(|_| x.is("defRPr")) {
            fill_in(own, x, RPR_ORDER);
        } else if !e.elems().any(|o| group(o.local()) == group(x.local())) {
            insert(e, x.clone(), order);
        }
    }
}
fn level_name(n: usize) -> String {
    format!("lvl{}pPr", n + 1)
}
/// All that some lists say of a level, the first ones first.
fn level_of(lists: &[&Elem], n: usize, pre: &str) -> Elem {
    let mut o = Elem::new(0, &format!("{pre}{}", level_name(n)));
    for l in lists {
        if let Some(x) = l.child(&level_name(n)).or_else(|| l.child("defPPr")) {
            fill_in(&mut o, x, &LEVEL_ORDER);
        }
    }
    o
}
fn used_levels<'a>(paragraphs: impl Iterator<Item = &'a Elem>) -> Vec<usize> {
    let mut v: Vec<usize> = paragraphs.filter(|p| p.is("p")).map(|p| p.child("pPr").and_then(|x| x.attr("lvl")?.parse().ok()).unwrap_or(0usize).min(LEVELS - 1)).chain([0]).collect();
    v.sort_unstable();
    v.dedup();
    v
}
/// The shapes with a text, in order, also those in groups.
fn with_text<'a>(e: &'a Elem, v: &mut Vec<&'a Elem>) {
    if e.child("txBody").is_some() {
        v.push(e);
    } else if e.is("grpSp") {
        e.elems().for_each(|x| with_text(x, v));
    }
}
fn with_text_mut(e: &mut Elem, f: &mut dyn FnMut(&mut Elem)) {
    if e.child("txBody").is_some() {
        f(e);
    } else if e.is("grpSp") {
        e.elems_mut().for_each(|x| with_text_mut(x, f));
    }
}
/// What the texts of a slide inherit.
#[derive(Default)]
pub(super) struct Above {
    layout: Option<(Tree, Node)>,
    master: Option<(Tree, Node)>,
    /// What the presentation says of all of them.
    usual: Option<Elem>,
}
impl Above {
    /// The lists of a text, the nearest ones first. As it is drawn (`Slide::shape`).
    fn lists<'a>(&'a self, shape: &'a Elem) -> Vec<&'a Elem> {
        fn list(e: &Elem) -> Option<&Elem> {
            e.child("txBody")?.child("lstStyle")
        }
        let kind = placeholder_of(shape);
        let mut v: Vec<&Elem> = list(shape).into_iter().collect();
        v.extend(self.models(shape).into_iter().filter_map(list));
        let which = match kind.as_ref().map(|k| family(&k.0)) {
            Some("title") => "titleStyle",
            Some("body") => "bodyStyle",
            _ => "otherStyle",
        };
        let of_master = self.master.as_ref().and_then(|t| t.0.root.child("txStyles")?.child(which));
        if kind.is_some() {
            v.extend(of_master);
        }
        v.extend(&self.usual);
        if kind.is_none() {
            v.extend(of_master);
        }
        v
    }
    /// The shapes that a placeholder takes what it does not say from, the nearest one first.
    pub(super) fn models(&self, shape: &Elem) -> Vec<&Elem> {
        let Some((k, idx)) = placeholder_of(shape) else { return vec![] };
        [(&self.layout, false), (&self.master, true)].into_iter().filter_map(|(t, master)| {
            let (t, n) = t.as_ref()?;
            t.root.find(inherited(n, &k, idx.as_deref(), master)?.id)
        }).collect()
    }
    /// The list that says it all, for the levels that its paragraphs have.
    fn list(&self, shape: &Elem, pre: &str) -> Elem {
        let mut lists = self.lists(shape);
        // What the style of the shape says of its colour goes before what it inherits.
        let coloured = shape.child("style").and_then(|s| s.child("fontRef")).is_some_and(|f| f.elems().next().is_some());
        let own = shape.child("txBody").and_then(|t| t.child("lstStyle"));
        let mut o = Elem::new(0, &format!("{pre}lstStyle"));
        let levels = used_levels(shape.child("txBody").into_iter().flat_map(|t| t.elems()));
        for n in levels {
            let mut x = level_of(&lists, n, pre);
            if coloured && !own.is_some_and(|l| fills(&level_of(&[l], n, pre))) {
                if let Some(d) = x.child_mut("defRPr") {
                    d.children.retain(|h| !matches!(h, Child::E(f) if group(f.local()) == "fill"));
                }
            }
            o.children.push(Child::E(x));
        }
        lists.clear();
        o
    }
}
fn fills(level: &Elem) -> bool {
    level.child("defRPr").is_some_and(|d| d.elems().any(|f| group(f.local()) == "fill"))
}

/// Pictures are of the part that has them, and are not brought from it.
fn has_picture(h: &Child) -> bool {
    matches!(h, Child::E(e) if e.is("blipFill") || e.is("buBlip"))
}

impl Editor {
    /// Copies of placeholders that are about to stop being one, as there is another like them on the
    /// slide: they say themselves what they took from the layout and from the master.
    pub(super) fn on_their_own(&mut self, i: usize, shapes: &mut [Elem]) {
        if shapes.is_empty() {
            return;
        }
        let Some(above) = self.around_texts(i) else { return };
        for s in shapes.iter_mut().filter(|s| s.namespace(A).is_none_or(|p| p == "a")) {
            let mut o = Elem::new(0, "a:lstStyle");
            let lists = above.lists(s);
            o.children = (0..LEVELS).map(|n| level_of(&lists, n, "a:")).filter(|l| !l.attributes().is_empty() || l.elems().next().is_some()).map(Child::E).collect();
            o.elems_mut().for_each(|l| l.children.retain(|h| !has_picture(h)));
            let models = above.models(s);
            let mut parts = |of: &[&str], order: &[&str]| {
                for m in &models {
                    let from = of.iter().try_fold(*m, |e, k| e.child(k));
                    let to = of.iter().try_fold(&mut *s, |e, k| e.child_mut(k));
                    if let (Some(from), Some(to)) = (from, to) {
                        let mut from = from.clone();
                        from.children.retain(|h| !has_picture(h));
                        fill_in(to, &from, order);
                    }
                }
            };
            parts(&["spPr"], SPPR_ORDER);
            parts(&["txBody", "bodyPr"], &["prstTxWarp", "noAutofit", "normAutofit", "spAutoFit", "scene3d", "sp3d", "flatTx", "extLst"]);
            if let Some(tx) = s.child_mut("txBody") {
                tx.remove("lstStyle");
                insert(tx, o, &["bodyPr", "lstStyle", "p"]);
            }
        }
    }
    pub(super) fn around_texts(&mut self, i: usize) -> Option<Above> {
        self.synchronize();
        let layout = self.layout_of(i).and_then(|k| self.layouts.get(k))?.part.clone();
        let master = Self::master_of_layout(&mut self.q, &layout)?;
        let main = self.q.primary().ok()?;
        // With another prefix what is taken from it would not be understood.
        let mut tree = |p: &str| Tree::read(&self.q.part(p).ok()?).ok().filter(|t| t.root.namespace(A).as_deref() == Some("a"));
        let read = |t: Tree| { let n = t.root.to_node(); (t, n) };
        Some(Above { layout: tree(&layout).map(read), master: tree(&master).map(read), usual: tree(&main).and_then(|t| t.root.child("defaultTextStyle").cloned()) })
    }
    /// What the texts of these shapes of a slide have from around them, for [`with_its_look`].
    pub(super) fn looks_of(&mut self, i: usize, shapes: &[Elem], pa: &str) -> Option<String> {
        let mut v = vec![];
        shapes.iter().for_each(|s| with_text(s, &mut v));
        if v.is_empty() || pa != "a" {
            return None;
        }
        let above = self.around_texts(i)?;
        let mut o = format!("<looks xmlns:{pa}=\"{A}\">");
        for s in v {
            above.list(s, &format!("{pa}:")).write(&mut o);
            // They are only a help: without room they do not go.
            if o.len() > MAX_PART {
                return None;
            }
        }
        Some(o + "</looks>")
    }
    /// The theme of a slide as it is seen in it.
    fn theme_seen(&mut self, i: usize) -> Option<Theme> {
        let (theme, map) = self.theme_and_map(i)?;
        Some(theme_with(&theme, &map))
    }
    /// What some letters copied from a slide have from around them.
    pub(super) fn look_of_text(&mut self, i: usize, body: u32, paragraphs: &[Elem], pre: &str) -> Option<(Vec<Elem>, Theme)> {
        if pre != "a" {
            return None;
        }
        let theme = self.theme_seen(i)?;
        let above = self.around_texts(i)?;
        let root = &self.xml(i).ok()?.0.root;
        let path = root.path(body)?;
        let shape = root.at_path(path.split_last()?.1)?;
        let lists = above.lists(shape);
        let pre = "a:";
        let used = used_levels(paragraphs.iter());
        let mut v: Vec<Elem> = used.into_iter().map(|n| level_of(&lists, n, pre)).collect();
        if let Some(c) = shape.child("style").and_then(|s| s.child("fontRef")).and_then(|f| f.elems().next()) {
            for l in &mut v {
                if let Some(d) = l.child_mut("defRPr") {
                    d.children.retain(|h| !matches!(h, Child::E(f) if group(f.local()) == "fill"));
                    let mut f = Elem::new(0, &format!("{pre}solidFill"));
                    f.children.push(Child::E(c.clone()));
                    insert(d, f, RPR_ORDER);
                }
            }
        }
        Some((v, theme))
    }
}
/// Paragraphs that say themselves what they had from around them.
pub(super) fn with_look(paragraphs: &mut [Elem], (levels, theme): &(Vec<Elem>, Theme)) {
    for p in paragraphs {
        let n = p.child("pPr").and_then(|x| x.attr("lvl")).and_then(|l| l.parse().ok()).unwrap_or(0usize).min(LEVELS - 1);
        let small = |d: &&Elem| {
            let mut n = 0;
            d.walk(&mut |_| n += 1);
            n <= MOST
        };
        if let Some(d) = levels.iter().find(|l| l.is(&level_name(n))).and_then(|l| l.child("defRPr")).filter(small) {
            let pre = p.prefix().to_string();
            let name = |l: &str| if pre.is_empty() { l.to_string() } else { format!("{pre}:{l}") };
            for r in p.elems_mut().filter(|r| matches!(r.local(), "r" | "br" | "fld")) {
                if r.child("rPr").is_none() {
                    r.children.insert(0, Child::E(Elem::new(0, &name("rPr"))));
                }
                if let Some(q) = r.child_mut("rPr") {
                    // A link has the colour of the links.
                    let link = q.child("hlinkClick").is_some();
                    let mut d = d.clone();
                    if link {
                        d.children.retain(|h| !matches!(h, Child::E(f) if group(f.local()) == "fill"));
                    }
                    fill_in(q, &d, RPR_ORDER);
                }
            }
        }
        said(p, theme);
    }
}
/// `map`: the attributes of a `clrMap`, as they are in the copied shapes.
fn theme_with(theme: &[u8], map: &str) -> Theme {
    let t = Node::read(theme).map(|n| Theme::read(&n)).unwrap_or_default();
    let known = map.split(' ').filter_map(|p| p.split_once('=')).filter(|(k, v)| !k.is_empty() && [k, v].iter().all(|s| s.len() < 12 && s.bytes().all(|b| b.is_ascii_alphanumeric())));
    let map: String = known.map(|(k, v)| format!(" {k}=\"{v}\"")).collect();
    with_map(&t, Node::read(format!("<clrMap{map}/>").as_bytes()).ok().as_ref())
}

/// Copied shapes that say themselves the colours and the letters of the theme they had. Those that do
/// not say which theme it was are as they were.
pub fn with_its_look(b: &[u8]) -> Vec<u8> {
    changed(b).unwrap_or_else(|| b.to_vec())
}
fn changed(b: &[u8]) -> Option<Vec<u8>> {
    if b.len() > MAX_TOTAL {
        return None;
    }
    let theme = theme_with(find(b, 4)?, &String::from_utf8_lossy(find(b, 5).unwrap_or_default()));
    let mut t = Tree::read(find(b, 1)?).ok()?;
    let mut looks = find(b, 7).and_then(|b| Tree::read(b).ok()).map(|t| t.root.elems().cloned().collect::<Vec<_>>()).unwrap_or_default().into_iter();
    let pa = t.root.namespace(A)?;
    for s in t.root.elems_mut() {
        with_text_mut(s, &mut |s| {
            let major = s.child("style").and_then(|s| s.child("fontRef")).and_then(|f| f.attr("idx")).as_deref() == Some("major");
            let Some(tx) = s.child_mut("txBody") else { return };
            let list = looks.next().filter(|l| l.is("lstStyle") && l.prefix() == pa).unwrap_or_else(|| {
                // Not from a slide: its letters are those of the theme.
                let own = tx.child("lstStyle").cloned();
                let mut usual = Elem::new(0, "defPPr");
                let mut d = Elem::new(0, &format!("{pa}:defRPr"));
                let mut f = Elem::new(0, &format!("{pa}:latin"));
                f.set_attr("typeface", if major { "+mj-lt" } else { "+mn-lt" });
                d.children.push(Child::E(f));
                usual.children.push(Child::E(d));
                let mut last = Elem::new(0, "l");
                last.children.push(Child::E(usual));
                let lists: Vec<&Elem> = own.iter().chain([&last]).collect();
                let mut o = Elem::new(0, &format!("{pa}:lstStyle"));
                o.children = used_levels(tx.elems()).into_iter().map(|n| Child::E(level_of(&lists, n, &format!("{pa}:")))).collect();
                o
            });
            tx.remove("lstStyle");
            insert(tx, list, &["bodyPr", "lstStyle", "p"]);
        });
    }
    said(&mut t.root, &theme);
    let mut o = MAGIC.to_vec();
    record(&mut o, 1, &t.write());
    for kind in 2..6 {
        records(b, kind).for_each(|r| record(&mut o, kind, r));
    }
    for r in records(b, 6) {
        let Some((id, xml, book)) = read_chart(r) else { continue };
        let own = Some(xml).filter(|x| x.len() <= MAX_PART).and_then(|x| Tree::read(x).ok()).filter(Tree::is_well_formed).map(|mut t| {
            said(&mut t.root, &theme);
            t.write()
        });
        chart_record(&mut o, &String::from_utf8_lossy(id), own.as_deref().unwrap_or(xml), book);
    }
    Some(o).filter(|o| o.len() <= MAX_TOTAL)
}
