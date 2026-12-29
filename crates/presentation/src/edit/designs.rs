//! Masters that come and go: copied, renamed or deleted, and the slides of another presentation
//! brought here with its design or with the one there is. New masters are parts of the package as
//! soon as they are made; the list of them is in the state, so it is undone with the rest, and
//! what no list names any more is left out when saving.
use ooxml::light_sort::LightSort as _;
use super::master::{Class, MasterInfo};
use super::*;

/// Parts, bytes and depth that one import may bring.
const MAX_PARTS: usize = 5000;
const MAX_BYTES: usize = 1 << 30;
const MAX_DEPTH: usize = 12;
/// First number for masters and layouts, which share them.
const FIRST_ID: u32 = 1 << 31;
/// Where a link to a slide that did not come leads: nowhere, and it goes away when saving
/// (`drop_dead_links` in the slides, `without_dead_links` in their masters).
const GONE: &str = "ppt/slides/gone.xml";
const PRES_ORDER: &[&str] = &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz"];

/// A master in the list of the presentation.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Entry {
    pub part: String,
    pub id: u32,
    pub rid: String,
}
/// Parts being brought from another presentation, by where they were.
#[derive(Default)]
pub(super) struct Carried {
    pub map: std::collections::HashMap<String, String>,
    pub bytes: usize,
    /// Slides that are not brought, because they are here already.
    pub known: std::collections::HashMap<String, String>,
}
/// Parts copied inside of the presentation: one copy of each for a slide, however many times it names it, and so many
/// in one operation.
#[derive(Default)]
pub(super) struct Copied {
    pub map: std::collections::HashMap<String, String>,
    pub parts: usize,
    pub bytes: usize,
}
/// How the shapes of a page of another size are put in this one: scale and shift, in EMU.
#[derive(Clone, Copy)]
struct Fit(f64, f64, f64);

fn named(part: &str) -> (&str, &str, &str) {
    let (dir, name) = part.rsplit_once('/').unwrap_or(("ppt", part));
    let (base, ext) = name.rsplit_once('.').unwrap_or((name, "xml"));
    (dir, base.trim_end_matches(|c: char| c.is_ascii_digit()), ext)
}
/// A measure, that many times and that much more.
fn by(e: &mut Elem, a: &str, k: f64, more: f64) {
    if let Some(v) = e.attr(a).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()) {
        e.set_attr(a, &((v * k + more).round().clamp(-2e12, 2e12) as i64).to_string());
    }
}
fn fit_tree(t: &mut Tree, Fit(k, dx, dy): Fit) {
    let Some(tree) = tree_mut(&mut t.root) else { return };
    for f in tree.elems_mut().filter(|f| !f.is("nvGrpSpPr") && !f.is("grpSpPr")) {
        for s in sites_mut(f) {
            let holder = match s.local() {
                "graphicFrame" => Some(s),
                "grpSp" => s.child_mut("grpSpPr"),
                _ => s.child_mut("spPr"),
            };
            let Some(holder) = holder else { continue };
            // The columns and the rows say the size of a table, and not its frame.
            if let Some(t) = holder.child_mut("graphic").and_then(|g| g.child_mut("graphicData")).and_then(|g| g.child_mut("tbl")) {
                let cols = t.elems_mut().filter(|e| e.is("tblGrid")).flat_map(|g| g.elems_mut());
                cols.for_each(|c| by(c, "w", k, 0.));
                t.elems_mut().filter(|e| e.is("tr")).for_each(|r| by(r, "h", k, 0.));
            }
            let Some(xf) = holder.child_mut("xfrm") else { continue };
            for (n, a, b, sx, sy) in [("off", "x", "y", dx, dy), ("ext", "cx", "cy", 0., 0.)] {
                let Some(e) = xf.child_mut(n) else { continue };
                for (at, s) in [(a, sx), (b, sy)] {
                    by(e, at, k, s);
                }
            }
        }
    }
}

/// The purposes of a layout that a design usually has.
const KINDS: [&str; 10] = ["title", "obj", "secHead", "twoObj", "twoTxTwoObj", "titleOnly", "blank", "objTx", "picTx", "fourObj"];
impl Editor {
    /// The masters of the presentation, in order.
    pub(super) fn entries(&self) -> Vec<Entry> {
        if let Some(d) = &self.state.designs {
            return d.to_vec();
        }
        let rels = list_rels(&self.pres_rels, dir_of(&self.pres_part));
        let l = self.pres.root.child("sldMasterIdLst");
        l.into_iter().flat_map(|l| l.elems()).filter_map(|m| Some(Entry { rid: m.attr("r:id")?, part: rels.get(&m.attr("r:id")?)?.target.clone(), id: m.list().into_iter().find(|a| a.0 == "id").and_then(|a| a.1.parse().ok()).unwrap_or(FIRST_ID) })).collect()
    }
    /// Highest number used by masters and layouts.
    fn last_design_id(&mut self) -> u32 {
        let mut m = FIRST_ID;
        for d in self.entries() {
            m = m.max(d.id);
            if let Ok(x) = self.q.xml(&d.part) {
                m = x.child("sldLayoutIdLst").into_iter().flat_map(|l| l.all_items("sldLayoutId")).filter_map(|l| l.num::<u32>("id")).fold(m, u32::max);
            }
        }
        m.min(u32::MAX - ID_ROOM)
    }
    /// After the list of masters changed, or was undone.
    pub(super) fn designs_changed(&mut self) {
        self.synchronize();
        self.layouts = self.read_layouts();
    }
    /// Copies a part of another presentation with everything it needs. Returns its place here.
    pub(super) fn carry(&mut self, from: &mut Editor, c: &mut Carried, part: &str, depth: usize) -> R<String> {
        if let Some(p) = c.map.get(&key(part)) {
            return Ok(p.clone());
        }
        let b = from.q.part(part).map_err(err)?;
        c.bytes += b.len();
        if c.map.len() >= MAX_PARTS || c.bytes > MAX_BYTES || depth > MAX_DEPTH {
            return Err("es demasiado para traerlo aquí".into());
        }
        let (dir, base, ext) = named(part);
        let n = self.free_part(if dir.starts_with("ppt/") { dir } else { "ppt/media" }, base, ext);
        c.map.insert(key(part), n.clone());
        self.q.set(&n, b);
        let kind = from.kind_of(part).unwrap_or_else(|| "application/xml".into());
        // When it is on no slide any more, or this is undone, it goes out of the file.
        if kind.ends_with("drawingml.chart+xml") {
            self.charts.push(n.clone());
        }
        self.added.push((n.clone(), kind));
        if let Some(mut r) = from.q.part(&rels_path(part)).ok().and_then(|b| Tree::read(&b).ok()) {
            self.carry_rels(from, c, &mut r, dir_of(part), dir_of(&n), depth)?;
            self.q.set(&rels_path(&n), r.write());
        }
        Ok(n)
    }
    /// Points the relationships of a part brought here to what comes with it.
    fn carry_rels(&mut self, from: &mut Editor, c: &mut Carried, r: &mut Tree, dir: &str, new_dir: &str, depth: usize) -> R<()> {
        let mut targets = vec![];
        // The notes are of a slide, which brings its own: anything else that says to have them is damaged.
        r.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Type").is_some_and(|t| t.ends_with("/notesSlide"))));
        for (id, x) in list_rels(r, dir) {
            if x.external {
                continue;
            }
            let to = match c.map.get(&key(&x.target)).or_else(|| c.known.get(&key(&x.target))) {
                Some(p) => p.clone(),
                None if x.kind == "slide" => {
                    self.leads_nowhere = true;
                    self.links_left = true;
                    GONE.into()
                }
                None if !from.q.exists(&x.target) => continue,
                None => self.carry(from, c, &x.target, depth + 1)?,
            };
            targets.push((id, relative(new_dir, &to)));
        }
        for e in r.root.elems_mut() {
            if let Some(t) = e.attr("Id").and_then(|i| targets.iter().find(|t| t.0 == i)) {
                e.set_attr("Target", &t.1);
            }
        }
        Ok(())
    }
    /// The copy of a part for the slide that `c` is of.
    pub(super) fn copy_once(&mut self, p: &str, c: &mut Copied) -> R<String> {
        if let Some(n) = c.map.get(&key(p)) {
            return Ok(n.clone());
        }
        let n = self.copy_part(p)?;
        c.map.insert(key(p), n.clone());
        c.parts += 1;
        c.bytes = [n.clone(), rels_path(&n)].iter().filter_map(|n| self.q.changed(n)).fold(c.bytes, |t, b| t.saturating_add(b.len()));
        if c.parts > MAX_PARTS || c.bytes > MAX_BYTES {
            return Err("es demasiado para traerlo aquí".into());
        }
        Ok(n)
    }
    /// Forgets the parts of a copy that failed.
    pub(super) fn drop_copied(&mut self, c: &Copied) {
        self.drop_parts(&c.map);
    }
    /// Forgets the parts of an import that failed.
    fn drop_carried(&mut self, c: &Carried) {
        self.drop_parts(&c.map);
    }
    fn drop_parts(&mut self, map: &std::collections::HashMap<String, String>) {
        let gone: HashSet<&String> = map.values().collect();
        self.added.retain(|a| !gone.contains(&a.0));
        self.font_parts.retain(|p| !gone.contains(p));
        for p in gone {
            self.q.changes.remove(&key(p));
            self.q.changes.remove(&key(&rels_path(p)));
        }
    }
    /// Puts masters already in the package in the list, with their layouts and themes.
    fn add_masters(&mut self, parts: &[String]) -> R<()> {
        let mut list = self.entries();
        let mut id = self.last_design_id();
        let mut infos = self.state.infos.to_vec();
        for p in parts {
            let mut t = Tree::read(&self.q.part(p).map_err(err)?).map_err(err)?;
            id += 1;
            let own = id;
            let (pp, rp) = (t.root.prefix().to_string(), prefix(&mut t.root, RNS, "r"));
            let rids: Vec<String> = t.root.child("sldLayoutIdLst").into_iter().flat_map(|l| l.elems()).filter_map(|l| l.attr(&format!("{rp}:id"))).collect();
            let new: Vec<Child> = rids
                .iter()
                .map(|r| {
                    id += 1;
                    Child::E(t.from_text(&format!("<{pp}:sldLayoutId id=\"{id}\" {rp}:id=\"{}\"/>", ooxml::tree::escape(r))))
                })
                .collect();
            if let Some(l) = t.root.child_mut("sldLayoutIdLst") {
                l.children = new;
            }
            self.q.set(p, t.write());
            list.push(Entry { part: p.clone(), id: own, rid: self.new_rid() });
        }
        self.state.designs = Some(Arc::new(list));
        self.layouts = self.read_layouts();
        for p in parts {
            let (v, themes) = self.describe_master(p, infos.len(), &infos);
            infos.extend(v);
            infos.extend(themes);
        }
        for i in &infos[self.state.infos.len()..] {
            self.design_parts.insert(i.part.clone());
            let k = self.next_master;
            self.next_master += 1;
            self.state.masters.push(Arc::new(Slide { part: i.part.clone(), sid: u32::MAX - k, rid: String::new(), x: None, notes: None, notes_rels: None, comments: None, equations: None, section: None, size: None, fresh: false, changed: false, show: self.next_version }));
            self.next_version += 1;
        }
        self.state.infos = Arc::new(infos);
        Ok(())
    }
    /// The master of a layout, by their places in the package.
    pub(super) fn master_of_layout(q: &mut Package, layout: &str) -> Option<String> {
        q.relationships(layout).into_values().find(|r| r.kind == "slideMaster" && !r.external).map(|r| r.target)
    }
    /// What tells a master from another: its theme, shapes and text styles.
    pub(super) fn look_of_master(q: &mut Package, part: &str) -> Option<(Vec<u8>, String)> {
        let theme = q.relationships(part).into_values().find(|r| r.kind == "theme" && !r.external)?.target;
        let t = Tree::read(&q.part(part).ok()?).ok()?;
        let mut s = String::new();
        t.root.elems().filter(|e| !e.is("sldLayoutIdLst")).for_each(|e| e.write(&mut s));
        Some((q.part(&theme).ok()?, s))
    }
    /// The layout here that takes the place of one of another presentation.
    pub(super) fn similar_layout(&self, of: Option<&Layout>, valid: &dyn Fn(&Layout) -> bool) -> Option<usize> {
        let kinds = |l: &Layout| {
            let mut v: Vec<&str> = l.bookmarks.iter().map(|x| x.0.as_str()).collect();
            v.light_sort();
            v.iter().map(|s| s.to_string()).collect::<Vec<_>>()
        };
        // A title with text has the same places as the heading of a section, and is not that.
        let purpose = |l: &Layout| match l.kind.as_str() {
            "tx" => "obj",
            "" | "cust" if kinds(l) == ["body", "title"] => "obj",
            "cust" => "",
            k => KINDS.iter().find(|x| **x == k).copied().unwrap_or(""),
        };
        let (name, k, what) = of.map_or((String::new(), vec![], ""), |l| (l.name.clone(), kinds(l), purpose(l)));
        let like = |i: &usize| {
            let l = &self.layouts[*i];
            let same = kinds(l) == k;
            let to = purpose(l);
            if !valid(l) {
                0
            } else if same && l.name == name {
                4
            } else if !what.is_empty() && what == to {
                if same { 3 } else { 2 }
            } else {
                usize::from(same && (what.is_empty() || to.is_empty()))
            }
        };
        if let Some(i) = (0..self.layouts.len()).filter(|i| like(i) > 0).max_by_key(|i| (like(i), std::cmp::Reverse(*i))) {
            return Some(i);
        }
        // The one with most placeholders in common and fewest of its own.
        (0..self.layouts.len()).filter(|i| valid(&self.layouts[*i])).max_by_key(|i| {
            let mut left = k.clone();
            let mut score = 0i32;
            for m in kinds(&self.layouts[*i]) {
                match left.iter().position(|x| *x == m) {
                    Some(j) => {
                        left.swap_remove(j);
                        score += 2;
                    }
                    None => score -= 1,
                }
            }
            (score, std::cmp::Reverse(*i))
        })
    }
    /// Brings slides of another presentation, from position `at` on: with its design, or with the
    /// one here. Returns where they are.
    pub fn import_slides(&mut self, from: &mut Editor, picked: &[usize], at: usize, design: bool) -> R<Vec<usize>> {
        self.import_known(from, picked, at, design, Default::default())
    }
    /// The same, with the slides of the other one that are here already, for the links to them.
    pub(super) fn import_known(&mut self, from: &mut Editor, picked: &[usize], at: usize, design: bool, known: std::collections::HashMap<String, String>) -> R<Vec<usize>> {
        let picked: Vec<usize> = picked.iter().copied().filter(|i| *i < from.num()).collect();
        if picked.is_empty() {
            return Err("no hay diapositivas que traer".into());
        }
        if self.num() + picked.len() > MAX_SLIDES {
            return Err("tendría demasiadas diapositivas para editarla".into());
        }
        self.ensure_masters();
        self.designs_changed();
        from.ensure_masters();
        from.designs_changed();
        self.q.refresh();
        from.q.refresh();
        let fit = self.fit_from(from.sizes());
        let mut c = Carried { known, ..Default::default() };
        let at = at.min(self.num());
        let new = at..at + picked.len();
        let done = self.all_or_nothing(|e| {
            e.make(None, |e| e.import(from, &picked, at, design, fit, &mut c))?;
            // The places of its texts, by the numbers they have in the layouts here.
            for i in new.clone().filter(|_| !design) {
                if let Some(k) = e.layout_of(i) {
                    e.put_layout(i, k, false)?;
                }
            }
            Ok(())
        });
        if done.is_err() {
            self.drop_carried(&c);
            self.reread_fonts();
        }
        self.designs_changed();
        done.map(|_| new.collect())
    }
    /// How what is on a page of another size is put in this presentation, if it has to be changed.
    fn fit_from(&self, b: (f32, f32)) -> Option<Fit> {
        let a = self.sizes();
        let k = (a.0 / b.0).min(a.1 / b.1) as f64;
        let same = (a.0 - b.0).abs() < 1. && (a.1 - b.1).abs() < 1.;
        (!same && !self.own_sizes).then(|| Fit(k, (a.0 as f64 - b.0 as f64 * k) / 2. * EMU as f64, (a.1 as f64 - b.1 as f64 * k) / 2. * EMU as f64))
    }
    /// Brings a master with its layouts and theme, made to the size of this presentation.
    fn carry_master(&mut self, from: &mut Editor, c: &mut Carried, master: &str, fit: Option<Fit>) -> R<String> {
        let before: HashSet<String> = c.map.values().cloned().collect();
        let new = self.carry(from, c, master, 0)?;
        for p in c.map.values().filter(|p| fit.is_some() && !before.contains(*p)) {
            let page = self.q.part(p).ok().and_then(|b| Tree::read(&b).ok()).filter(|t| t.root.is("sldMaster") || t.root.is("sldLayout"));
            if let (Some(mut t), Some(f)) = (page, fit) {
                fit_tree(&mut t, f);
                self.q.set(p, t.write());
            }
        }
        Ok(new)
    }
    /// Gives some slides, or all, the design of another presentation: the master of its first
    /// slide, each one with the layout most like its own. The masters nobody uses then go.
    pub fn apply_design(&mut self, from: &mut Editor, slides: Option<&[usize]>) -> R<()> {
        self.ensure_masters();
        self.designs_changed();
        from.ensure_masters();
        from.designs_changed();
        self.q.refresh();
        from.q.refresh();
        let layout = from.layout_of(0).and_then(|k| from.layouts.get(k)).map(|l| l.part.clone());
        let master = layout.and_then(|l| Self::master_of_layout(&mut from.q, &l)).or_else(|| from.entries().first().map(|d| d.part.clone())).ok_or("la presentación no tiene patrón")?;
        let fit = self.fit_from(from.sizes());
        let picked: Vec<usize> = slides.map_or_else(|| (0..self.num()).collect(), |v| v.iter().copied().filter(|i| *i < self.num()).collect());
        let mut c = Carried::default();
        let mut r = Ok(());
        self.drawings_left = false;
        let done = self.all_or_nothing(|e| {
            let own: Vec<Option<Layout>> = picked.iter().map(|i| e.layout_of(*i).and_then(|k| e.layouts.get(k)).cloned()).collect();
            let old: Vec<String> = e.state.infos.iter().filter(|x| x.class == Class::Master).map(|x| x.part.clone()).collect();
            r = e.make(None, |e| {
                let new = e.carry_master(from, &mut c, &master, fit)?;
                e.add_masters(&[new])
            });
            r.clone()?;
            e.designs_changed();
            let new: HashSet<String> = c.map.values().map(|p| key(p)).collect();
            for (i, l) in picked.iter().zip(own) {
                let k = e.similar_layout(l.as_ref(), &|l| new.contains(&key(&l.part))).ok_or("la presentación no tiene diseños")?;
                e.put_layout(*i, k, false)?;
            }
            let there = e.drawings_of(&|x| new.contains(&key(&x.part)));
            // From the last one: the others keep their places. All of them if all the slides changed.
            for p in old.iter().rev() {
                let Some(k) = e.state.infos.iter().position(|x| x.part == *p) else { continue };
                let layouts: Vec<String> = e.state.infos.iter().filter(|x| x.class == Class::Layout && x.master == k).map(|x| x.part.clone()).collect();
                if slides.is_none() && !e.in_use(&layouts) {
                    let here = e.drawings_of(&|x| x.part == *p || layouts.contains(&x.part));
                    e.drawings_left |= !here.is_subset(&there);
                    e.delete_master(MASTER + k)?;
                }
            }
            Ok(())
        });
        if r.is_err() {
            self.drop_carried(&c);
        }
        self.designs_changed();
        done
    }
    /// Whether the last design put took away a logo, a text or a drawing that the master there was had,
    /// and the new one does not.
    pub fn take_drawings_left(&mut self) -> bool {
        std::mem::take(&mut self.drawings_left)
    }
    /// What there is drawn in some masters and layouts besides the places for the content.
    fn drawings_of(&mut self, of: &dyn Fn(&MasterInfo) -> bool) -> HashSet<(String, String, u64)> {
        let mut v = HashSet::new();
        for k in (0..self.state.infos.len()).filter(|k| self.state.infos[*k].class != Class::Theme && of(&self.state.infos[*k])).collect::<Vec<_>>() {
            let Some(part) = self.d(MASTER + k).map(|d| d.part.clone()) else { continue };
            let Ok((xml, rels)) = self.xml(MASTER + k).cloned() else { continue };
            let rels = list_rels(&rels, dir_of(&part));
            for e in tree_of(&xml.root).into_iter().flat_map(|t| t.elems()).filter(|e| matches!(e.local(), "sp" | "pic" | "graphicFrame" | "grpSp" | "cxnSp" | "contentPart" | "AlternateContent") && placeholder_of(e).is_none()) {
                let mut text = String::new();
                text_of(e, &mut text);
                // The pieces of the designs of this program go with them.
                if text.trim().is_empty() && e.child("style").is_none() && e.child("nvSpPr").and_then(|n| n.child("nvPr")).is_some_and(|n| n.attr("userDrawn").as_deref() == Some("1")) {
                    continue;
                }
                let mut pictures = 0u64;
                e.walk(&mut |b| {
                    let image = b.is("blip").then(|| b.attr("r:embed")).flatten().and_then(|i| self.q.part(&rels.get(&i)?.target).ok());
                    pictures = image.map_or(pictures, |b| pictures.rotate_left(1) ^ versions::hash(&b));
                });
                v.insert((e.local().to_string(), text, pictures));
            }
        }
        v
    }
    fn import(&mut self, from: &mut Editor, picked: &[usize], at: usize, design: bool, fit: Option<Fit>, c: &mut Carried) -> R<()> {
        // The slides get their names first: they may link to each other, and their masters to them.
        let mut new = vec![];
        for i in picked {
            let (notes, notes_rels) = from.notes_copy(*i).unzip();
            let comments = from.comments_copy(*i);
            let part = from.d(*i).ok_or("no existe esa diapositiva")?.part.clone();
            let (xml, rels) = from.xml(*i)?.clone();
            let mut s = self.new_slide_xml(xml, rels, notes);
            s.comments = comments;
            c.map.insert(key(&part), s.part.clone());
            let size = from.size_of(*i);
            if self.own_sizes {
                s.size = self.own_size(size);
            }
            new.push((s, part, self.fit_from(size), notes_rels));
        }
        // Layouts of the slides: brought, or their equal here.
        let mut masters = vec![];
        let mut layouts = vec![];
        // The design here is that of the slide they go after: there may be others.
        let before = self.layout_of(at.saturating_sub(1)).and_then(|k| self.layouts.get(k)).map(|l| l.part.clone());
        let master = before.and_then(|l| Self::master_of_layout(&mut self.q, &l));
        let own: HashSet<String> = master.map_or_else(HashSet::new, |m| self.q.relationships(&m).into_values().filter(|r| r.kind == "slideLayout").map(|r| key(&r.target)).collect());
        for i in picked {
            let layout = from.layout_of(*i).and_then(|k| from.layouts.get(k)).cloned();
            let here = || self.similar_layout(layout.as_ref(), &|l| own.contains(&key(&l.part))).or_else(|| self.similar_layout(layout.as_ref(), &|_| true)).and_then(|k| self.layouts.get(k)).map(|l| l.part.clone()).ok_or("la presentación no tiene diseños");
            let Some(l) = layout.as_ref().filter(|_| design) else {
                layouts.push(here()?);
                continue;
            };
            let m = Self::master_of_layout(&mut from.q, &l.part).ok_or("la presentación no tiene patrón")?;
            if !c.map.contains_key(&key(&l.part)) {
                // The same master is not repeated.
                let look = Self::look_of_master(&mut from.q, &m);
                let equal = self.entries().into_iter().find(|d| look.is_some() && Self::look_of_master(&mut self.q, &d.part) == look);
                let twin = equal.and_then(|d| {
                    let own = self.q.relationships(&d.part);
                    self.layouts.iter().find(|x| x.name == l.name && x.bookmarks == l.bookmarks && own.values().any(|r| key(&r.target) == key(&x.part))).map(|x| x.part.clone())
                });
                if let Some(t) = twin {
                    layouts.push(t);
                    continue;
                }
                let new = self.carry_master(from, c, &m, fit)?;
                masters.push(new);
            }
            layouts.push(c.map.get(&key(&l.part)).cloned().ok_or("la presentación no tiene diseños")?);
        }
        if !masters.is_empty() {
            self.add_masters(&masters)?;
        }
        let fonts = self.carry_fonts(from, picked, c)?;
        if !fonts.is_empty() {
            for (xml, _) in new.iter_mut().filter_map(|n| n.0.x.as_deref_mut()) {
                carry_fonts::rename(&mut xml.root, &fonts);
            }
        }
        // The custom shows of the same name and number: those of another version of this one.
        let shows = (!self.in_between).then(|| self.shows_shared(from));
        for (k, ((mut s, part, fit, notes_rels), layout)) in new.into_iter().zip(layouts).enumerate() {
            let new_dir = dir_of(&s.part).to_string();
            let Some((xml, r)) = s.x.as_deref_mut() else { continue };
            // Notes and classic comments are written again when saving.
            let mut old = None;
            r.root.children.retain(|h| match h {
                Child::E(e) => {
                    let t = e.attr("Type").unwrap_or_default();
                    let is_layout = t.ends_with("/slideLayout");
                    if is_layout {
                        old = e.attr("Id");
                    }
                    !is_layout && !t.ends_with("/notesSlide") && !comments::is_classic(&t)
                }
                _ => true,
            });
            self.carry_rels(from, c, r, dir_of(&part), &new_dir, 0)?;
            let id = add_rel(r, &new_dir, "slideLayout", &layout, false);
            if let (Some(old), Some(e)) = (old, r.root.elems_mut().find(|e| e.attr("Id").as_deref() == Some(&id))) {
                e.set_attr("Id", &old);
            }
            if let Some(f) = fit {
                fit_tree(xml, f);
            }
            self.links_left |= shows.as_ref().is_some_and(|v| links::drop_show_links(&mut xml.root, v));
            if let Some((mut r, dir)) = notes_rels {
                self.carry_rels(from, c, &mut r, &dir, NOTES_DIR, 0)?;
                s.notes_rels = Some(Arc::new(r));
            }
            self.state.slides.insert(at + k, Arc::new(s));
        }
        self.receive_zooms(at..at + picked.len());
        self.settle(at..at + picked.len(), false);
        Ok(())
    }
    /// A small presentation with some slides and their design, to take them to another window.
    pub fn slides_bytes(&mut self, picked: &[usize]) -> R<Vec<u8>> {
        self.slides_apart(picked, false)
    }
    pub(super) fn slides_apart(&mut self, picked: &[usize], says_gone: bool) -> R<Vec<u8>> {
        let mut e = Editor::blank();
        e.says_gone = says_gone;
        e.own_sizes = true;
        e.in_between = true;
        let (w, h) = self.sizes();
        e.poner_tamano(w, h)?;
        e.import_slides(self, picked, 1, true)?;
        e.delete_slide(0)?;
        // The design of the empty presentation is not needed, unless some slide has that same one.
        if e.entries().len() > 1 {
            let _ = e.delete_master(MASTER);
        }
        e.bytes()
    }

    // ---------- Masters ----------

    /// Another master like `i` (or like that of the layout `i`), with its layouts; or another
    /// layout like `i`. Returns the new one.
    pub fn copy_master(&mut self, i: usize) -> R<usize> {
        self.ensure_masters();
        let info = i.checked_sub(MASTER).and_then(|k| self.state.infos.get(k)).cloned().ok_or("no existe ese patrón")?;
        self.synchronize();
        self.q.refresh();
        let n = self.state.infos.len();
        let r = match info.class {
            Class::Theme => Err("no existe ese patrón".to_string()),
            Class::Master => self.make(None, |e| {
                // Its layouts name it, so all are copied before they are put together.
                let layouts: Vec<String> = e.state.infos.iter().filter(|x| x.class == Class::Layout && x.master + MASTER == i).map(|x| x.part.clone()).collect();
                let new = e.copy_part(&info.part)?;
                let theme = e.q.relationships(&info.part).into_values().find(|r| r.kind == "theme" && !r.external).map(|r| r.target);
                let mut pairs = vec![(info.part.clone(), new.clone())];
                for p in layouts.into_iter().chain(theme) {
                    let c = e.copy_part(&p)?;
                    pairs.push((p, c));
                }
                for (_, p) in &pairs {
                    let Some(mut r) = e.q.part(&rels_path(p)).ok().and_then(|b| Tree::read(&b).ok()) else { continue };
                    for (id, x) in list_rels(&r, dir_of(p)) {
                        if let (false, Some(c)) = (x.external, pairs.iter().find(|c| key(&c.0) == key(&x.target))) {
                            if let Some(e) = r.root.elems_mut().find(|e| e.attr("Id").as_deref() == Some(&id)) {
                                e.set_attr("Target", &relative(dir_of(p), &c.1));
                            }
                        }
                    }
                    e.q.set(&rels_path(p), r.write());
                }
                e.name_part(&new, &format!("{} ({})", info.name, tr("copia")))?;
                e.add_masters(&[new])
            }),
            Class::Layout => self.make(None, |e| {
                let new = e.copy_part(&info.part)?;
                e.name_part(&new, &format!("{} ({})", info.name, tr("copia")))?;
                let name = format!("{} ({})", info.name, tr("copia"));
                e.add_layout(MasterInfo { part: new, name, ..info })
            }),
        };
        self.designs_changed();
        r.map(|_| MASTER + n)
    }
    /// Puts a layout that is in the package already in the list of its master.
    pub(super) fn add_layout(&mut self, info: MasterInfo) -> R<()> {
        let id = self.last_design_id() + 1;
        let dir = dir_of(&self.state.infos[info.master].part).to_string();
        let x = self.touch(info.master + MASTER)?;
        let rid = add_rel(&mut x.1, &dir, "slideLayout", &info.part, false);
        let pp = x.0.root.prefix().to_string();
        let rp = prefix(&mut x.0.root, RNS, "r");
        let l = x.0.from_text(&format!("<{pp}:sldLayoutId id=\"{id}\" {rp}:id=\"{rid}\"/>"));
        if x.0.root.child("sldLayoutIdLst").is_none() {
            let list = x.0.new(&if pp.is_empty() { "sldLayoutIdLst".to_string() } else { format!("{pp}:sldLayoutIdLst") });
            insert(&mut x.0.root, list, &["cSld", "clrMap", "sldLayoutIdLst", "transition", "timing", "hf", "txStyles", "extLst"]);
        }
        x.0.root.child_mut("sldLayoutIdLst").ok_or("el patrón está dañado")?.children.push(Child::E(l));
        self.design_parts.insert(info.part.clone());
        let (k, show, part) = (self.next_master, self.next_version, info.part.clone());
        Arc::make_mut(&mut self.state.infos).push(info);
        (self.next_master, self.next_version) = (k + 1, show + 1);
        self.state.masters.push(Arc::new(Slide { part, sid: u32::MAX - k, rid: String::new(), x: None, notes: None, notes_rels: None, comments: None, equations: None, section: None, size: None, fresh: false, changed: false, show }));
        Ok(())
    }
    /// A new master with nothing of its own but the usual layouts. Returns it.
    pub fn new_master(&mut self, drawing: bool) -> R<usize> {
        self.ensure_masters();
        let mut from = if drawing { Editor::blank_drawing() } else { Editor::blank() };
        let (w, h) = self.sizes();
        from.poner_tamano(w, h)?;
        let part = from.entries().first().map(|d| d.part.clone()).ok_or("la presentación no tiene patrón")?;
        let n = self.state.infos.len();
        let mut c = Carried::default();
        let r = self.make(None, |e| {
            let new = e.carry(&mut from, &mut c, &part, 0)?;
            let name = format!("{} {}", tr("Patrón"), e.entries().len() + 1);
            e.name_part(&new, &name)?;
            e.add_masters(&[new])
        });
        if r.is_err() {
            self.drop_carried(&c);
        }
        self.designs_changed();
        r.map(|_| MASTER + n)
    }
    /// The name of a master or layout, in its own part of the package.
    fn name_part(&mut self, part: &str, name: &str) -> R<()> {
        let mut t = Tree::read(&self.q.part(part).map_err(err)?).map_err(err)?;
        t.root.child_mut("cSld").ok_or("el patrón está dañado")?.set_attr("name", name);
        self.q.set(part, t.write());
        Ok(())
    }
    pub fn rename_master(&mut self, i: usize, name: &str) -> R<()> {
        self.ensure_masters();
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(100).collect();
        if name.is_empty() {
            return Err("hace falta un nombre".into());
        }
        let k = i.checked_sub(MASTER).filter(|k| self.state.infos.get(*k).is_some_and(|x| x.class != Class::Theme)).ok_or("no existe ese patrón")?;
        self.make(None, |e| {
            e.touch(i)?.0.root.child_mut("cSld").ok_or("el patrón está dañado")?.set_attr("name", &name);
            Arc::make_mut(&mut e.state.infos)[k].name = name;
            Ok(())
        })?;
        self.designs_changed();
        Ok(())
    }
    /// Whether a slide uses one of these layouts.
    fn in_use(&mut self, layouts: &[String]) -> bool {
        (0..self.num()).any(|i| {
            let d = self.state.slides[i].clone();
            let r = match d.x.as_deref() {
                Some(x) => list_rels(&x.1, dir_of(&d.part)),
                None => self.q.relationships(&d.part),
            };
            r.values().any(|r| r.kind == "slideLayout" && layouts.iter().any(|l| key(l) == key(&r.target)))
        })
    }
    /// Deletes a master with its layouts, or a layout, if no slide uses it.
    pub fn delete_master(&mut self, i: usize) -> R<()> {
        self.ensure_masters();
        let k = i.checked_sub(MASTER).ok_or("no existe ese patrón")?;
        let info = self.state.infos.get(k).cloned().ok_or("no existe ese patrón")?;
        let infos = self.state.infos.clone();
        let layouts: Vec<String> = infos.iter().enumerate().filter(|(j, x)| x.class == Class::Layout && (*j == k || x.master == k)).map(|x| x.1.part.clone()).collect();
        let siblings = infos.iter().filter(|x| x.class == info.class && (info.class == Class::Master || x.master == info.master)).count();
        if info.class == Class::Theme || siblings < 2 {
            return Err("tiene que quedar al menos uno".into());
        }
        self.q.refresh();
        if self.in_use(&layouts) {
            return Err("hay diapositivas que lo usan: dales antes otro diseño".into());
        }
        self.make(None, |e| {
            if info.class == Class::Layout {
                let dir = dir_of(&infos[info.master].part).to_string();
                let x = e.touch(MASTER + info.master)?;
                let rid = list_rels(&x.1, &dir).into_iter().find(|r| r.1.kind == "slideLayout" && key(&r.1.target) == key(&info.part)).map(|r| r.0).ok_or("el patrón está dañado")?;
                x.1.root.children.retain(|h| !matches!(h, Child::E(r) if r.attr("Id").as_deref() == Some(&rid)));
                let rp = x.0.root.namespace(RNS).unwrap_or("r".into());
                let l = x.0.root.child_mut("sldLayoutIdLst").ok_or("el patrón está dañado")?;
                l.children.retain(|h| !matches!(h, Child::E(l) if l.attr(&format!("{rp}:id")).as_deref() == Some(&rid)));
            } else {
                let list = e.entries().into_iter().filter(|d| key(&d.part) != key(&info.part)).collect();
                e.state.designs = Some(Arc::new(list));
            }
            // What stays, with the positions its masters have now.
            let stays = |j: usize| j != k && (info.class == Class::Layout || infos[j].master != k);
            let places: Vec<usize> = (0..infos.len()).scan(0, |n, j| {
                let at = *n;
                *n += stays(j) as usize;
                Some(at)
            }).collect();
            let old = std::mem::take(&mut e.state.masters);
            e.state.masters = old.into_iter().enumerate().filter(|(j, _)| stays(*j)).map(|x| x.1).collect();
            e.state.infos = Arc::new(infos.iter().enumerate().filter(|(j, _)| stays(*j)).map(|(_, x)| MasterInfo { master: places[x.master.min(places.len() - 1)], ..x.clone() }).collect());
            Ok(())
        })?;
        self.designs_changed();
        Ok(())
    }

    // ---------- Saving ----------

    /// The list of masters, in what is being saved.
    pub(super) fn write_designs(&self, pres: &mut Tree, pres_rels: &mut Tree) {
        let Some(list) = &self.state.designs else { return };
        let pdir = dir_of(&self.pres_part);
        let keep: HashSet<&String> = list.iter().map(|d| &d.rid).collect();
        pres_rels.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Type").is_some_and(|t| t.ends_with("/slideMaster")) && e.attr("Id").is_some_and(|i| !keep.contains(&i))));
        let there = ooxml::parts::used_ids(&pres_rels.root);
        let pre = pres_rels.root.prefix().to_string();
        for d in list.iter().filter(|d| !there.contains(&d.rid)) {
            let mut e = pres_rels.new(&if pre.is_empty() { "Relationship".to_string() } else { format!("{pre}:Relationship") });
            e.set_attr("Id", &d.rid);
            e.set_attr("Type", &format!("{REL}/slideMaster"));
            e.set_attr("Target", &relative(pdir, &d.part));
            pres_rels.root.children.push(Child::E(e));
        }
        let pp = pres.root.prefix().to_string();
        let rp = prefix(&mut pres.root, RNS, "r");
        let mut l = pres.new(&format!("{pp}:sldMasterIdLst"));
        for d in list.iter() {
            let m = pres.from_text(&format!("<{pp}:sldMasterId id=\"{}\" {rp}:id=\"{}\"/>", d.id, d.rid));
            l.children.push(Child::E(m));
        }
        pres.root.remove("sldMasterIdLst");
        insert(&mut pres.root, l, PRES_ORDER);
    }
    /// Masters, layouts and themes in the package that no list names now.
    pub(super) fn orphan_designs(&mut self) -> Vec<String> {
        // Undone to before they were listed: there are those it was opened with.
        let infos = if self.state.infos.is_empty() { &self.master_info } else { &*self.state.infos };
        if infos.is_empty() || self.design_parts.is_empty() {
            return vec![];
        }
        let alive: HashSet<String> = infos.iter().map(|i| key(&i.part)).collect();
        let mut gone: Vec<String> = self.design_parts.iter().filter(|p| !alive.contains(&key(p))).cloned().collect();
        if !gone.is_empty() {
            // The notes may use a theme too.
            let others: Vec<String> = list_rels(&self.pres_rels, dir_of(&self.pres_part)).into_values().filter(|r| !r.external && matches!(r.kind.as_str(), "notesMaster" | "handoutMaster" | "theme")).map(|r| r.target).collect();
            let used: HashSet<String> = others.iter().flat_map(|p| self.q.relationships(p).into_values().map(|r| key(&r.target)).chain([key(p)]).collect::<Vec<_>>()).collect();
            gone.retain(|p| !used.contains(&key(p)));
        }
        gone.light_sort();
        gone
    }
}
fn tr(s: &'static str) -> &'static str {
    crate::TRANSLATE.get().map_or(s, |t| t(s))
}

#[cfg(test)]
#[path = "designs_tests.rs"]
mod tests;
