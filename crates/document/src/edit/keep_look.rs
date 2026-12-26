//! What comes from another document as it was seen there: the colours and the letters of its theme by
//! their value, and what its styles give and those of here with the same name do not, written in the
//! paragraphs and in the letters. The styles that are not here come whole, with nothing under them.
use super::*;
use ooxml::theme::values::said;
use ooxml::theme::Theme;
use std::cell::Cell;
use std::rc::Rc;

/// Styles one is based on.
const DEEP: usize = 64;
/// Elements that may be gone over and written: what comes can have a style with thousands of things under
/// each of thousands of others, or of its words.
const MOST: usize = 4_000_000;
/// These add up: what one does not say is what was there.
const ADDED: [&str; 5] = ["rFonts", "spacing", "ind", "lang", "pBdr"];
/// What it is when nobody says it, for the letters and for the paragraph, as `PropC` and `PropP` have it.
const LETTERS: &[(&str, &[(&str, &str)])] = &[
    ("rFonts", &[("ascii", "Times New Roman"), ("hAnsi", "Times New Roman")]), ("b", OFF), ("bCs", OFF), ("i", OFF), ("iCs", OFF), ("caps", OFF), ("smallCaps", OFF), ("strike", OFF),
    ("dstrike", OFF), ("outline", OFF), ("shadow", OFF), ("emboss", OFF), ("imprint", OFF), ("vanish", OFF), ("color", &[("val", "auto")]), ("spacing", ZERO), ("w", &[("val", "100")]),
    ("kern", ZERO), ("position", ZERO), ("sz", &[("val", "20")]), ("szCs", &[("val", "20")]), ("highlight", NONE), ("u", NONE), ("bdr", NONE), ("em", NONE),
    ("shd", CLEAR), ("vertAlign", &[("val", "baseline")]),
];
const PARAGRAPH: &[(&str, &[(&str, &str)])] = &[
    ("keepNext", OFF), ("keepLines", OFF), ("pageBreakBefore", OFF), ("widowControl", &[("val", "1")]), ("shd", CLEAR), ("bidi", OFF), ("contextualSpacing", OFF), ("suppressAutoHyphens", OFF),
    ("suppressLineNumbers", OFF), ("snapToGrid", &[("val", "1")]), ("spacing", &[("before", "0"), ("after", "0"), ("line", "240"), ("lineRule", "auto")]),
    ("ind", &[("left", "0"), ("right", "0"), ("firstLine", "0")]), ("jc", &[("val", "left")]), ("outlineLvl", &[("val", "9")]),
];
const OFF: &[(&str, &str)] = &[("val", "0")];
const ZERO: &[(&str, &str)] = OFF;
const NONE: &[(&str, &str)] = &[("val", "none")];
const CLEAR: &[(&str, &str)] = &[("val", "clear"), ("color", "auto"), ("fill", "auto")];
const SIDES: [&str; 5] = ["top", "left", "bottom", "right", "between"];

fn named(pre: &str, n: &str) -> String {
    if pre.is_empty() { n.into() } else { format!("{pre}:{n}") }
}
/// What is left of [`MOST`].
struct Budget(Cell<usize>);
impl Default for Budget {
    fn default() -> Budget {
        Budget(Cell::new(MOST))
    }
}
impl Budget {
    /// Whether there is enough left to put the children of `x` in `e`.
    fn takes(&self, x: &Elem, e: &Elem) -> bool {
        let mut n = 0;
        x.walk(&mut |_| n += 1);
        let left = self.0.get().saturating_sub(n + x.children.len().saturating_mul(e.children.len()) / 32);
        self.0.set(left);
        left > 0
    }
    fn is_spent(&self) -> bool {
        self.0.get() == 0
    }
}
fn local(k: &str) -> &str {
    k.rsplit(':').next().unwrap_or(k)
}
/// The colours and the letters of the theme by their value, in the elements of Word too.
fn without_theme(e: &mut Elem, t: &Theme) {
    said(e, t);
    e.walk_mut(&mut |x| {
        if !x.attributes().iter().any(|a| a.0.contains("heme")) {
            return;
        }
        let pre = x.prefix().to_string();
        if x.is("rFonts") {
            for (own, by) in [("ascii", "asciiTheme"), ("hAnsi", "hAnsiTheme"), ("eastAsia", "eastAsiaTheme"), ("cs", "cstheme")] {
                let Some(v) = x.attr(by) else { continue };
                x.remove_attr(by);
                // Of the others the theme does not say anything here.
                if matches!(own, "ascii" | "hAnsi") {
                    x.set_attr(&named(&pre, own), if v.starts_with("major") { &t.major } else { &t.minor });
                }
            }
            return;
        }
        for (c, tint, shade, own) in [("themeColor", "themeTint", "themeShade", if x.is("color") { "val" } else { "color" }), ("themeFill", "themeFillTint", "themeFillShade", "fill")] {
            let Some(k) = x.attr(c).and_then(|n| t.by_name(&n)) else { continue };
            let v = crate::styles::vary(k, x.attr(tint).as_deref(), x.attr(shade).as_deref());
            x.set_attr(&named(&pre, own), &format!("{v:06X}"));
            [c, tint, shade].iter().for_each(|k| x.remove_attr(k));
        }
    });
}

/// The same, whatever the order of what they say.
fn same(a: &Elem, b: &Elem) -> bool {
    let list = |e: &Elem| {
        let mut v: Vec<(String, String)> = e.attributes().into_iter().filter(|(k, _)| !k.starts_with("xmlns") && !local(k).starts_with("rsid")).map(|(k, v)| (local(&k).to_string(), v)).collect();
        v.sort_unstable();
        v
    };
    let kids = |e: &Elem| e.elems().filter(|x| !matches!(x.local(), "rsid" | "nsid" | "tmpl")).count();
    a.local() == b.local() && list(a) == list(b) && kids(a) == kids(b) && a.elems().zip(b.elems()).all(|(a, b)| same(a, b))
}
/// `x` over what there was.
fn over(e: &mut Elem, x: &Elem, left: &Budget) {
    if !left.takes(x, e) {
        return;
    }
    for c in x.elems() {
        let n = c.local();
        if matches!(n, "rPrChange" | "pPrChange" | "sectPr" | "rPr" | "pStyle" | "rStyle") {
            continue;
        }
        match e.child_mut(n) {
            Some(was) if ADDED.contains(&n) => {
                for (k, v) in c.attributes() {
                    // One goes instead of the other.
                    match local(&k) {
                        "hanging" => was.remove_attr("firstLine"),
                        "firstLine" => was.remove_attr("hanging"),
                        _ => {}
                    }
                    was.set_attr(&k, &v);
                }
                for s in c.elems() {
                    was.remove(s.local());
                    was.children.push(Child::E(s.clone()));
                }
            }
            Some(was) if n == "tabs" => was.children.extend(c.children.iter().cloned()),
            Some(was) => *was = c.clone(),
            None => e.children.push(Child::E(c.clone())),
        }
    }
}
/// What there has to be written over `there` for it to be seen as `src`: what is different, and how it is
/// when nobody says it for what only `there` says.
fn needed(src: &Elem, there: &[&Elem], usual: &[(&str, &[(&str, &str)])], order: &[&str], pre: &str, left: &Budget) -> Elem {
    let mut o = src.childless();
    if !there.iter().chain([&src]).all(|t| left.takes(t, t)) {
        return o;
    }
    let made = |n: &str, a: &[(&str, &str)]| {
        let mut x = Elem::new(0, &named(pre, n));
        a.iter().for_each(|(k, v)| x.set_attr(&named(pre, k), v));
        x
    };
    // Whole, with what it is without saying it.
    let whole = |x: Option<&Elem>, n: &str| -> Option<Elem> {
        let base = usual.iter().find(|u| u.0 == n).map(|u| made(n, u.1));
        let Some(x) = x else { return base };
        let mut x = x.clone();
        if let Some(b) = base.filter(|_| matches!(n, "spacing" | "ind" | "rFonts")) {
            for (k, v) in b.attributes() {
                let k = local(&k);
                if x.attr(k).is_none() && !(k == "firstLine" && x.attr("hanging").is_some()) && !(k == "left" && x.attr("start").is_some()) && !(k == "right" && x.attr("end").is_some()) {
                    x.set_attr(&named(pre, k), &v);
                }
            }
        }
        // `<w:b/>` says yes.
        if usual.iter().any(|u| u.0 == n && u.1 == OFF) && x.attr("val").is_none_or(|v| matches!(v.as_str(), "true" | "on")) {
            x.set_attr(&named(pre, "val"), "1");
        }
        Some(x)
    };
    let mut names: Vec<&str> = src.elems().chain(there.iter().flat_map(|t| t.elems())).map(|x| x.local()).collect();
    names.sort_unstable();
    names.dedup();
    for n in names {
        let own = src.child(n);
        if n == "numPr" {
            // The numbers of the lists are of each document.
            match own {
                Some(x) => insert(&mut o, x.clone(), order),
                None => {
                    let mut x = made(n, &[]);
                    x.children.push(Child::E(made("numId", OFF)));
                    insert(&mut o, x, order);
                }
            }
            continue;
        }
        if n == "tabs" {
            if there.iter().any(|t| !t.child(n).map_or(own.is_none(), |x| own.is_some_and(|o| same(o, x)))) {
                let mut x = made(n, &[]);
                let all: HashSet<String> = own.iter().flat_map(|o| o.elems()).filter_map(|t| t.attr("pos")).collect();
                let has = |p: &str| all.contains(p);
                let gone: std::collections::BTreeSet<String> = there.iter().filter_map(|t| t.child(n)).flat_map(|t| t.elems()).filter_map(|t| t.attr("pos")).filter(|p| !has(p)).collect();
                x.children.extend(gone.iter().map(|p| Child::E(made("tab", &[("val", "clear"), ("pos", p)]))));
                x.children.extend(own.into_iter().flat_map(|o| o.children.iter().cloned()));
                if !x.children.is_empty() {
                    insert(&mut o, x, order);
                }
            }
            continue;
        }
        if n == "pBdr" {
            if there.iter().any(|t| !t.child(n).map_or(own.is_none(), |x| own.is_some_and(|o| same(o, x)))) {
                let mut x = own.cloned().unwrap_or_else(|| made(n, &[]));
                for s in SIDES {
                    if x.child(s).is_none() && there.iter().any(|t| t.child(n).is_some_and(|b| b.child(s).is_some())) {
                        insert(&mut x, made(s, NONE), &SIDES);
                    }
                }
                insert(&mut o, x, order);
            }
            continue;
        }
        let Some(mine) = whole(own, n) else { continue };
        if there.iter().any(|t| whole(t.child(n), n).is_none_or(|x| !same(&x, &mine))) {
            insert(&mut o, mine, order);
        }
    }
    o
}
/// Puts `more` under what `e` says itself.
fn under(e: &mut Elem, more: &Elem, order: &[&str], left: &Budget) {
    if !left.takes(more, e) {
        return;
    }
    for x in more.elems() {
        let n = x.local();
        match e.child_mut(n) {
            Some(own) if matches!(n, "rFonts" | "spacing" | "ind") => {
                for (k, v) in x.attributes() {
                    let clash = match local(&k) {
                        "firstLine" => own.attr("hanging").is_some(),
                        "hanging" => own.attr("firstLine").is_some(),
                        "left" => own.attr("start").is_some(),
                        "right" => own.attr("end").is_some(),
                        _ => false,
                    };
                    if !clash && own.attr(local(&k)).is_none() {
                        own.set_attr(&k, &v);
                    }
                }
            }
            Some(own) if n == "tabs" => {
                let mut all = x.children.clone();
                all.append(&mut own.children);
                own.children = all;
            }
            Some(_) => {}
            None => insert(e, x.clone(), order),
        }
    }
}

/// The styles of a document, with nothing of its theme.
#[derive(Default)]
pub(super) struct Sheet {
    root: Option<Elem>,
    /// Position of each style in the root by its identifier.
    by_id: HashMap<String, usize>,
    by_name: HashMap<String, String>,
    /// The style of the paragraphs that do not say one.
    usual: Option<String>,
    left: Budget,
}
impl Sheet {
    pub fn new(mut root: Option<Elem>, theme: &Theme) -> Sheet {
        if let Some(r) = &mut root {
            without_theme(r, theme);
        }
        let mut s = Sheet { root, ..Default::default() };
        s.index();
        s
    }
    fn index(&mut self) {
        let Some(r) = &self.root else { return };
        for (i, h) in r.children.iter().enumerate() {
            let Child::E(x) = h else { continue };
            let Some(id) = x.attr("styleId").filter(|_| x.is("style")) else { continue };
            if x.attr("type").as_deref() == Some("paragraph") && matches!(x.attr("default").as_deref(), Some("1" | "true")) {
                self.usual = Some(id.clone());
            }
            if let Some(n) = x.child("name").and_then(|n| n.attr("val")) {
                self.by_name.entry(n.to_lowercase()).or_insert_with(|| id.clone());
            }
            self.by_id.insert(id, i);
        }
    }
    fn style(&self, id: &str) -> Option<&Elem> {
        match self.root.as_ref()?.children.get(*self.by_id.get(id)?)? {
            Child::E(x) => Some(x),
            _ => None,
        }
    }
    fn name(&self, id: &str) -> Option<String> {
        Some(self.style(id)?.child("name")?.attr("val")?.to_lowercase())
    }
    /// The one here with the name that style `id` has in `other`.
    fn like<'a>(&'a self, other: &Sheet, id: &str) -> Option<&'a str> {
        self.by_name.get(&other.name(id)?).map(String::as_str)
    }
    fn chain(&self, id: &str) -> Vec<&Elem> {
        let mut v: Vec<&Elem> = vec![];
        let mut a = self.style(id);
        while let Some(x) = a.filter(|x| v.len() < DEEP && !v.iter().any(|y| std::ptr::eq(*x, *y))) {
            v.push(x);
            a = x.child("basedOn").and_then(|b| b.attr("val")).and_then(|b| self.style(&b));
        }
        v.reverse();
        v
    }
    fn defaults(&self, of: &str) -> Elem {
        let mut o = Elem::new(0, of);
        let d = self.root.as_ref().and_then(|r| r.child("docDefaults")?.child(&format!("{of}Default"))?.child(of));
        if let Some(d) = d {
            over(&mut o, d, &self.left);
        }
        o
    }
    /// What a paragraph style gives, `pPr` or `rPr`, with all that is under it.
    fn paragraph(&self, id: Option<&str>, of: &str) -> Elem {
        let mut o = self.defaults(of);
        for x in id.map_or(vec![], |id| self.chain(id)) {
            if let Some(p) = x.child(of) {
                over(&mut o, p, &self.left);
            }
        }
        o
    }
    fn with_letters(&self, mut o: Elem, id: Option<&str>) -> Elem {
        for x in id.map_or(vec![], |id| self.chain(id)) {
            if let Some(p) = x.child("rPr") {
                over(&mut o, p, &self.left);
            }
        }
        o
    }
    /// What the letters of a paragraph with that style are, for one that joins it.
    pub fn letters(&self, id: Option<&str>) -> Elem {
        self.paragraph(id.filter(|i| self.by_id.contains_key(*i)).or(self.usual.as_deref()), "rPr")
    }
}

/// Everything needed to change what comes.
struct Keeper<'a> {
    here: &'a Sheet,
    there: Sheet,
    /// The letters of the paragraph it goes to: what is pasted may join it.
    target: &'a Elem,
    pre: String,
    paragraphs: HashMap<(Option<String>, bool), Rc<Elem>>,
    letters: HashMap<(Option<String>, Option<String>, bool), Rc<Elem>>,
    /// What each style of a table says.
    tables: HashMap<String, Rc<HashSet<String>>>,
}
impl Keeper<'_> {
    fn paragraph(&mut self, id: Option<&str>) -> Rc<Elem> {
        let key = (id.map(String::from), false);
        if let Some(x) = self.paragraphs.get(&key) {
            return x.clone();
        }
        let src = self.there.paragraph(id, "pPr");
        // One that is not here comes with it.
        let there = match id {
            Some(i) if self.here.like(&self.there, i).is_none() => src.clone(),
            _ => self.here.paragraph(id.and_then(|i| self.here.like(&self.there, i)).or(self.here.usual.as_deref()), "pPr"),
        };
        let x = Rc::new(needed(&src, &[&there], PARAGRAPH, PPR_ORDER, &self.pre, &self.there.left));
        self.paragraphs.insert(key, x.clone());
        x
    }
    /// `joins`: it may end up in the paragraph it is pasted in.
    fn run(&mut self, p: Option<&str>, c: Option<&str>, joins: bool) -> Rc<Elem> {
        let key = (p.map(String::from), c.map(String::from), joins);
        if let Some(x) = self.letters.get(&key) {
            return x.clone();
        }
        let src = self.there.with_letters(self.there.paragraph(p, "rPr"), c);
        let base = match p {
            Some(i) if self.here.like(&self.there, i).is_none() => self.there.paragraph(p, "rPr"),
            _ => self.here.paragraph(p.and_then(|i| self.here.like(&self.there, i)).or(self.here.usual.as_deref()), "rPr"),
        };
        let with = |base: Elem| match c {
            Some(i) => match self.here.like(&self.there, i) {
                Some(k) => self.here.with_letters(base, Some(k)),
                None => self.there.with_letters(base, c),
            },
            None => base,
        };
        let mut there = vec![with(base)];
        if joins {
            there.push(with(self.target.clone()));
        }
        let x = Rc::new(needed(&src, &there.iter().collect::<Vec<_>>(), LETTERS, R_ORDER, &self.pre, &self.there.left));
        self.letters.insert(key, x.clone());
        x
    }
    /// The paragraphs in there; `table`: what the style of the table they are in says.
    fn visit(&mut self, e: &mut Elem, table: Option<&Rc<HashSet<String>>>, joins: bool) {
        // Nothing of this is going to be used.
        if self.there.left.is_spent() {
            return;
        }
        if e.is("p") {
            return self.one(e, table, joins);
        }
        if e.is("tbl") {
            let id = e.child("tblPr").and_then(|p| p.child("tblStyle")).and_then(|s| s.attr("val"));
            let id = id.unwrap_or_default();
            let there = &self.there;
            let says = self.tables.entry(id.clone()).or_insert_with(|| {
                let mut says = HashSet::new();
                for x in there.chain(&id) {
                    x.walk(&mut |y| if y.is("rPr") || y.is("pPr") { says.extend(y.elems().map(|z| z.local().to_string())) });
                }
                Rc::new(says)
            }).clone();
            return e.elems_mut().for_each(|x| self.visit(x, Some(&says), false));
        }
        e.elems_mut().for_each(|x| self.visit(x, table, joins));
    }
    fn one(&mut self, e: &mut Elem, table: Option<&Rc<HashSet<String>>>, joins: bool) {
        let said = e.child("pPr").and_then(|p| p.child("pStyle")).and_then(|s| s.attr("val")).filter(|i| self.there.by_id.contains_key(i));
        let id = said.or_else(|| self.there.usual.clone());
        // The style of a table goes before the usual one of the text.
        let skip = table.filter(|_| id == self.there.usual).cloned();
        let but = |x: Rc<Elem>| match &skip {
            Some(s) if x.elems().any(|c| s.contains(c.local())) => {
                let mut y = (*x).clone();
                y.children.retain(|h| !matches!(h, Child::E(c) if s.contains(c.local())));
                Rc::new(y)
            }
            _ => x,
        };
        let p = but(self.paragraph(id.as_deref()));
        let mark = but(self.run(id.as_deref(), None, false));
        if p.elems().next().is_some() || mark.elems().next().is_some() {
            if e.child("pPr").is_none() {
                e.children.insert(0, Child::E(Elem::new(0, &named(&self.pre, "pPr"))));
            }
            if let Some(q) = e.child_mut("pPr") {
                under(q, &p, PPR_ORDER, &self.there.left);
                if mark.elems().next().is_some() {
                    if q.child("rPr").is_none() {
                        insert(q, Elem::new(0, &named(&self.pre, "rPr")), PPR_ORDER);
                    }
                    if let Some(r) = q.child_mut("rPr") {
                        under(r, &mark, R_ORDER, &self.there.left);
                    }
                }
            }
        }
        for x in e.elems_mut().filter(|x| !x.is("pPr")) {
            self.runs(x, id.as_deref(), skip.as_ref(), joins);
        }
    }
    fn runs(&mut self, e: &mut Elem, id: Option<&str>, skip: Option<&Rc<HashSet<String>>>, joins: bool) {
        if self.there.left.is_spent() {
            return;
        }
        // A text box has its own paragraphs.
        if e.is("txbxContent") {
            return self.visit(e, None, false);
        }
        if e.is("r") {
            let c = e.child("rPr").and_then(|r| r.child("rStyle")).and_then(|s| s.attr("val")).filter(|i| self.there.by_id.contains_key(i));
            let more = self.run(id, c.as_deref(), joins);
            if more.elems().next().is_some() {
                if e.child("rPr").is_none() {
                    e.children.insert(0, Child::E(Elem::new(0, &named(&self.pre, "rPr"))));
                }
                if let Some(r) = e.child_mut("rPr") {
                    match skip {
                        Some(s) => {
                            let mut m = (*more).clone();
                            m.children.retain(|h| !matches!(h, Child::E(c) if s.contains(c.local())));
                            under(r, &m, R_ORDER, &self.there.left);
                        }
                        None => under(r, &more, R_ORDER, &self.there.left),
                    }
                }
            }
        }
        for x in e.elems_mut().filter(|x| !matches!(x.local(), "rPr" | "t")) {
            self.runs(x, id, skip, joins);
        }
    }
    /// The styles that are not here, whole; those of the tables that are another one here, with another name.
    fn styles(&mut self) {
        let Some(mut root) = self.there.root.take() else { return };
        let bare = |s: &Elem| {
            let mut s = s.clone();
            s.children.retain(|h| !matches!(h, Child::E(x) if matches!(x.local(), "name" | "aliases" | "uiPriority" | "semiHidden" | "unhideWhenUsed" | "qFormat" | "basedOn" | "link" | "next" | "locked")));
            s.children.retain(|h| matches!(h, Child::E(_)));
            for k in ["styleId", "default", "customStyle"] {
                s.remove_attr(k);
            }
            s
        };
        self.there.root = Some(root.clone());
        let bases = [("pPr", PARAGRAPH, PPR_ORDER), ("rPr", LETTERS, R_ORDER)];
        for h in &mut root.children {
            let Child::E(x) = h else { continue };
            let Some(id) = x.attr("styleId").filter(|_| x.is("style")) else { continue };
            let name = self.there.name(&id).unwrap_or_default();
            let usual = matches!(x.attr("default").as_deref(), Some("1" | "true"));
            match x.attr("type").as_deref() {
                Some("table") if !usual => {
                    let is_same = |n: &str| self.here.by_name.get(n).and_then(|i| self.here.style(i)).map(|y| same(&bare(x), &bare(y)));
                    if is_same(&name) != Some(false) {
                        continue;
                    }
                    let shown = x.child("name").and_then(|n| n.attr("val")).unwrap_or_default();
                    // The one it had if it was already brought.
                    let new = (2..1000).map(|k| format!("{shown} ({k})")).find(|n| is_same(&n.to_lowercase()) != Some(false));
                    if let (Some(n), Some(e)) = (new, x.child_mut("name")) {
                        e.set_attr("val", &n);
                    }
                }
                Some("paragraph") if !self.here.by_name.contains_key(&name) => {
                    for (of, usual, order) in bases {
                        let new = needed(&self.there.paragraph(Some(&id), of), &[&self.here.defaults(of)], usual, order, &self.pre, &self.there.left);
                        put(x, of, new, &self.pre);
                    }
                    x.remove("basedOn");
                }
                Some("character") if !self.here.by_name.contains_key(&name) => {
                    let new = self.there.with_letters(Elem::new(0, "rPr"), Some(&id));
                    put(x, "rPr", new, &self.pre);
                    x.remove("basedOn");
                }
                _ => {}
            }
        }
        self.there.root = Some(root);
    }
}
fn put(x: &mut Elem, of: &str, mut new: Elem, pre: &str) {
    x.remove(of);
    if new.children.is_empty() {
        return;
    }
    new.name = named(pre, of).into();
    let order = if of == "pPr" { PPR_ORDER } else { R_ORDER };
    let all = std::mem::take(&mut new.children);
    for h in all {
        if let Child::E(c) = h {
            insert(&mut new, c, order);
        }
    }
    insert(x, new, doc_styles::STYLE_ORDER);
}

/// Changes the parts of what comes so that it is seen here as it was there. `here`: the styles there are
/// here; `target`: the letters of the paragraph it is pasted in.
pub(super) fn keep(q: &mut Package, here: &Sheet, target: &Elem) -> R<()> {
    let main = q.primary().map_err(err)?;
    let rels = q.relationships(&main);
    let theme = q.theme(&rels);
    let mut tree = |n: &str| q.part(n).ok().and_then(|b| Tree::read(&b).ok());
    let mut doc = tree(&main).ok_or("lo copiado no se puede leer")?;
    let of = |k: &str| rels.values().find(|r| r.kind == k && !r.external).map(|r| r.target.clone());
    let styles = of("styles");
    let sheet = styles.as_deref().and_then(&mut tree);
    let mut k = Keeper { here, there: Sheet::new(sheet.as_ref().map(|t| t.root.clone()), &theme), target, pre: doc.root.prefix().to_string(), paragraphs: HashMap::new(), letters: HashMap::new(), tables: HashMap::new() };
    without_theme(&mut doc.root, &theme);
    if let Some(b) = doc.root.child_mut("body") {
        let last = b.children.iter().rposition(|h| matches!(h, Child::E(x) if x.is("p") || x.is("tbl")));
        let first = b.children.iter().position(|h| matches!(h, Child::E(x) if x.is("p") || x.is("tbl")));
        for (i, h) in b.children.iter_mut().enumerate() {
            if let Child::E(x) = h {
                k.visit(x, None, Some(i) == first || Some(i) == last);
            }
        }
    }
    let mut out = vec![(main, doc)];
    let mut others: Vec<(String, String)> = rels.values().filter(|r| !r.external).map(|r| (r.kind.clone(), r.target.clone())).collect();
    others.sort_unstable();
    others.dedup();
    for (kind, n) in others {
        let notes = matches!(kind.as_str(), "footnotes" | "endnotes");
        if !notes && !matches!(kind.as_str(), "numbering" | "chart" | "chartEx" | "diagramData" | "diagramColors" | "diagramDrawing") {
            continue;
        }
        let Some(mut t) = tree(&n) else { continue };
        without_theme(&mut t.root, &theme);
        if notes {
            t.root.elems_mut().for_each(|x| k.visit(x, None, false));
        }
        out.push((n, t));
    }
    if let (Some(n), Some(mut t)) = (styles, sheet) {
        k.styles();
        if let Some(r) = k.there.root.take() {
            t.root = r;
            out.push((n, t));
        }
    }
    if k.there.left.is_spent() || here.left.is_spent() {
        return Err("lo copiado es demasiado grande para conservar su formato".into());
    }
    for (n, t) in out {
        q.set(&n, t.write());
    }
    Ok(())
}
impl Editor {
    /// What [`keep`] needs to know of this document, with the cursor at `at`.
    pub(super) fn looks_here(&mut self, at: u32) -> (Sheet, Elem) {
        let theme = self.theme();
        self.write_parts();
        let root = self.part_of("styles").and_then(|p| Tree::read(&self.q.part(&p).ok()?).ok()).map(|t| t.root);
        let s = Sheet::new(root, &theme);
        let id = self.root(at).find(at).and_then(|p| p.child("pPr")?.child("pStyle")?.attr("val"));
        let t = s.letters(id.as_deref());
        (s, t)
    }
}
