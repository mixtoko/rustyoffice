//! The embedded fonts that slides brought from another file use. Those taken from a PDF have
//! only some letters, with codes of their own: two files may name different ones the same, so
//! they are told apart by what they are, and the one that comes gets another name.
//! They are part of what is undone: the list of the file is not touched until it is saved.
use super::designs::Carried;
use super::*;
use std::collections::HashMap;

/// As many families as are read (`embedded::Table`).
const MAX_FAMILIES: usize = 512;
/// Most bytes read to tell apart those there are.
const MAX_COMPARED: usize = 64 << 20;
const SLOTS: [&str; 4] = ["regular", "bold", "italic", "boldItalic"];

/// An embedded family: its name as written, and the part of each of `SLOTS`.
pub(super) struct Family {
    name: String,
    parts: [Option<String>; 4],
    font: Elem,
}
/// What the fonts of a family are, without keeping them.
type Print = [Option<(usize, u64)>; 4];

/// Those of the file, and those brought.
fn families(e: &Editor) -> Vec<Arc<Family>> {
    let rels = list_rels(&e.pres_rels, dir_of(&e.pres_part));
    let rp = e.pres.root.namespace(RNS).unwrap_or("r".into());
    let read = |x: &Elem| {
        let font = x.child("font")?;
        let part = |k: &str| {
            let id = x.child(k)?.attr(&format!("{rp}:id"))?;
            rels.get(&id).filter(|r| !r.external && e.q.exists(&r.target)).map(|r| r.target.clone())
        };
        Some(Arc::new(Family { name: font.attr("typeface")?, parts: SLOTS.map(part), font: font.clone() }))
    };
    let own = e.pres.root.child("embeddedFontLst").into_iter().flat_map(|l| l.elems()).filter(|x| x.is("embeddedFont"));
    own.take(MAX_FAMILIES).filter_map(read).chain(e.state.fonts.iter().cloned()).collect()
}

/// The size and the sum of a font, but for its name: the same one renamed is the same.
fn print_of(b: &[u8]) -> (usize, u64) {
    use std::hash::{BuildHasher, Hash, Hasher, RandomState};
    // One for the whole program: prints of two files are compared.
    static HASH: std::sync::OnceLock<RandomState> = std::sync::OnceLock::new();
    let mut h = HASH.get_or_init(RandomState::new).build_hasher();
    let Some(d) = fontfile::from_eot(b) else {
        b.hash(&mut h);
        return (b.len(), h.finish());
    };
    let count = d.get(4..6).map_or(0, |n| u16::from_be_bytes([n[0], n[1]])) as usize;
    let mut size = 0usize;
    // Tables may lie on each other in a damaged one: no more is summed than there is.
    for t in d.get(12..).unwrap_or_default().chunks_exact(16).take(count).filter(|t| !matches!(&t[..4], b"name" | b"head")) {
        let at = |k: usize| u32::from_be_bytes([t[k], t[k + 1], t[k + 2], t[k + 3]]) as usize;
        let table = d.get(at(8)..at(8).saturating_add(at(12))).unwrap_or_default();
        size += table.len();
        if size > d.len() {
            break;
        }
        (&t[..4], table).hash(&mut h);
    }
    (size, h.finish())
}

/// The prints of some families, each part read once; `None` for those past `left` bytes.
fn prints(q: &mut Package, v: &[&Family], left: &mut usize) -> Vec<Option<Print>> {
    let mut seen: HashMap<String, Option<(usize, u64)>> = HashMap::new();
    let mut one = |p: &str| {
        *seen.entry(p.to_string()).or_insert_with(|| {
            let b = q.part(p).ok().filter(|_| *left > 0)?;
            *left = left.saturating_sub(b.len());
            Some(print_of(&b))
        })
    };
    let mut all = |f: &Family| {
        let mut o = [None; 4];
        for (o, p) in o.iter_mut().zip(&f.parts) {
            if let Some(p) = p {
                *o = Some(one(p)?);
            }
        }
        Some(o)
    };
    v.iter().map(|f| all(f)).collect()
}

fn typefaces(e: &Elem, o: &mut HashSet<String>) {
    if let Some(n) = e.attr("typeface") {
        o.insert(n.to_lowercase());
    }
    e.elems().for_each(|h| typefaces(h, o));
}

/// Gives the texts the names their fonts have here.
pub(super) fn rename(e: &mut Elem, names: &HashMap<String, String>) {
    if let Some(n) = e.attr("typeface").and_then(|n| names.get(&n.to_lowercase())) {
        e.set_attr("typeface", n);
    }
    e.elems_mut().for_each(|h| rename(h, names));
}

/// Whether the owner of the font in that part lets it go. A damaged one is of no use anyway.
fn may_come(e: &mut Editor, part: &str) -> bool {
    e.q.part(part).ok().and_then(|b| fontfile::from_eot(&b)).is_none_or(|d| fontfile::may_be_carried(&d))
}

impl Editor {
    /// Whether some font was left out of the slides brought since the last time it was asked.
    pub fn take_fonts_left(&mut self) -> bool {
        std::mem::take(&mut self.fonts_left)
    }
    /// Whether some link of the slides brought since the last time it was asked led to a slide that did
    /// not come with them.
    pub fn take_links_left(&mut self) -> bool {
        std::mem::take(&mut self.links_left)
    }
    /// Brings the embedded fonts some slides use. Returns the ones that change their name, by
    /// the one they had, in lower case.
    pub(super) fn carry_fonts(&mut self, from: &mut Editor, picked: &[usize], c: &mut Carried) -> R<HashMap<String, String>> {
        let mut names = HashMap::new();
        let mut theirs = families(from);
        if theirs.is_empty() {
            return Ok(names);
        }
        let mut used = HashSet::new();
        for i in picked {
            typefaces(&from.xml(*i)?.0.root, &mut used);
        }
        theirs.retain(|f| used.contains(&f.name.to_lowercase()) && f.parts.iter().any(|p| p.is_some()));
        if theirs.is_empty() {
            return Ok(names);
        }
        let ours = families(self);
        let mut taken: HashSet<String> = ours.iter().map(|f| f.name.to_lowercase()).collect();
        // Only those with the mark of a PDF are compared: another name always is the same font.
        let marked = |f: &Family| render::fonts::without_mark(&f.name) != f.name;
        let mut left = MAX_COMPARED;
        let here: Vec<&Family> = ours.iter().map(|f| &**f).filter(|f| marked(f)).collect();
        let mut same: HashMap<Print, String> = HashMap::new();
        for (f, p) in here.iter().zip(prints(&mut self.q, &here, &mut left)) {
            if let Some(p) = p {
                same.entry(p).or_insert_with(|| f.name.clone());
            }
        }
        let coming = prints(&mut from.q, &theirs.iter().map(|f| &**f).collect::<Vec<_>>(), &mut { MAX_COMPARED });
        let mut new = vec![];
        for (f, print) in theirs.iter().zip(coming) {
            let low = f.name.to_lowercase();
            let mut name = f.name.clone();
            if marked(f) {
                if let Some(n) = print.and_then(|p| same.get(&p)) {
                    names.insert(low, n.clone());
                    continue;
                }
                let base = render::fonts::without_mark(&f.name);
                let mut k = 1;
                while taken.contains(&name.to_lowercase()) {
                    k += 1;
                    name = format!("{base} (PDF {k})");
                }
                names.insert(low, name.clone());
            } else if taken.contains(&low) {
                continue;
            }
            // As LibreOffice when it saves: one that may not go inside documents does not go into another.
            if !self.in_between && !f.parts.iter().flatten().all(|p| may_come(from, p)) {
                names.remove(&f.name.to_lowercase());
                self.fonts_left = true;
                continue;
            }
            if ours.len() + new.len() >= MAX_FAMILIES {
                return Err("es demasiado para traerlo aquí".into());
            }
            taken.insert(name.to_lowercase());
            new.push((f, name));
        }
        if new.is_empty() {
            return Ok(names);
        }
        let mut fonts = self.state.fonts.to_vec();
        let mut work = fontfile::MAX_WORK;
        for (f, name) in new {
            let mut parts = [const { None }; 4];
            for ((k, p), to) in SLOTS.iter().zip(&f.parts).zip(&mut parts) {
                let Some(p) = p else { continue };
                *to = if name == f.name { Some(self.carry(from, c, p, 0)?) } else { self.renamed_font(from, c, p, &name, k, &mut work)? };
            }
            self.font_parts.extend(parts.iter().flatten().cloned());
            fonts.push(Arc::new(Family { name, parts, font: f.font.clone() }));
        }
        self.state.fonts = Arc::new(fonts);
        self.reread_fonts();
        Ok(names)
    }
    /// A font brought with another name, inside too: other programs go by that one. `None` if it
    /// is damaged, and then it was of no use there either.
    fn renamed_font(&mut self, from: &mut Editor, c: &mut Carried, part: &str, name: &str, slot: &str, work: &mut usize) -> R<Option<String>> {
        let b = from.q.part(part).map_err(err)?;
        c.bytes += b.len();
        if c.map.len() >= MAX_FAMILIES * SLOTS.len() || c.bytes > MAX_COMPARED {
            return Err("es demasiado para traerlo aquí".into());
        }
        let (bold, italic) = (slot.starts_with("bold"), slot.to_ascii_lowercase().ends_with("italic"));
        let made = fontfile::from_eot(&b).and_then(|d| fontfile::rebuild(d, name, bold, italic, work));
        let Some(d) = made else {
            return if *work == 0 { Err("es demasiado para traerlo aquí".into()) } else { Ok(None) };
        };
        let n = self.free_part("ppt/fonts", "font", "fntdata");
        c.map.insert(format!("{} {slot}", key(part)), n.clone());
        self.q.set(&n, fontfile::to_eot(&d, name, bold, italic));
        self.added.push((n.clone(), "application/x-fontdata".into()));
        Ok(Some(n))
    }
    /// The table of embedded fonts, after the list changed.
    pub(super) fn reread_fonts(&mut self) {
        let (mut pres, mut rels) = (self.pres.clone(), self.pres_rels.clone());
        self.write_fonts(&mut pres, &mut rels);
        self.reader.cache.own_fonts = crate::embedded::Table::new(&pres.root.to_node(), &list_rels(&rels, dir_of(&self.pres_part)));
    }
    /// Puts the fonts brought in the list, in copies of `presentation.xml` and its relationships.
    pub(super) fn write_fonts(&self, pres: &mut Tree, pres_rels: &mut Tree) {
        if self.state.fonts.is_empty() {
            return;
        }
        let pp = pres.root.prefix().to_string();
        let rp = prefix(&mut pres.root, RNS, "r");
        let dir = dir_of(&self.pres_part);
        let mut made = vec![];
        for f in self.state.fonts.iter() {
            let mut e = pres.new(&format!("{pp}:embeddedFont"));
            let mut font = pres.new(&format!("{pp}:font"));
            font.set_attr("typeface", &f.name);
            for a in ["panose", "pitchFamily", "charset"] {
                if let Some(v) = f.font.attr(a) {
                    font.set_attr(a, &v);
                }
            }
            e.children.push(Child::E(font));
            for (k, p) in SLOTS.iter().zip(&f.parts) {
                let Some(p) = p else { continue };
                let id = add_rel(pres_rels, dir, "font", p, false);
                let mut s = pres.new(&format!("{pp}:{k}"));
                s.set_attr(&format!("{rp}:id"), &id);
                e.children.push(Child::E(s));
            }
            made.push(Child::E(e));
        }
        match pres.root.child_mut("embeddedFontLst") {
            Some(l) => l.children.extend(made),
            None => {
                let mut l = pres.new(&format!("{pp}:embeddedFontLst"));
                l.children = made;
                insert(&mut pres.root, l, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst"]);
            }
        }
    }
    /// The fonts brought that are no longer in the list: undoing may ask for them.
    pub(super) fn orphan_fonts(&self) -> Vec<String> {
        let alive: HashSet<&String> = self.state.fonts.iter().flat_map(|f| f.parts.iter().flatten()).collect();
        self.font_parts.iter().filter(|p| !alive.contains(p)).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font(name: &str, width: f32) -> Vec<u8> {
        let square = fontfile::Outline { contours: vec![[(0., 0.), (500., 0.), (500., 500.), (0., 500.)].map(|(x, y)| fontfile::Point { x, y, on: true }).to_vec()] };
        let n = fontfile::NewFont { family: name.into(), bold: false, italic: false, units: 1000, ascent: 0.8, descent: 0.2, gap: 0., glyphs: vec![(Default::default(), 0.5), (square, width)], chars: [(0x41, 1)].into(), ligatures: vec![] };
        fontfile::to_eot(&n.build().unwrap(), name, false, false)
    }
    /// A presentation whose only slide uses these embedded fonts.
    fn using(fonts: &[(&str, f32)]) -> Editor {
        let mut e = Editor::blank();
        let mut list = e.pres.new("p:embeddedFontLst");
        for (i, (name, width)) in fonts.iter().enumerate() {
            let part = format!("ppt/fonts/font{}.fntdata", i + 1);
            e.q.set(&part, font(name, *width));
            e.used.insert(key(&part));
            e.added.push((part.clone(), "application/x-fontdata".into()));
            let id = add_rel(&mut e.pres_rels, "ppt", "font", &part, false);
            let (mut f, mut n, mut s) = (e.pres.new("p:embeddedFont"), e.pres.new("p:font"), e.pres.new("p:regular"));
            n.set_attr("typeface", name);
            s.set_attr("r:id", &id);
            f.children = vec![Child::E(n), Child::E(s)];
            list.children.push(Child::E(f));
            let x = e.touch(0).unwrap();
            let mut l = x.0.new("a:latin");
            l.set_attr("typeface", name);
            x.0.root.children.push(Child::E(l));
        }
        e.pres.root.children.push(Child::E(list));
        e.reread_fonts();
        e
    }
    fn names(e: &Editor) -> Vec<String> {
        families(e).iter().map(|f| f.name.clone()).collect()
    }
    fn used(e: &mut Editor, i: usize) -> HashSet<String> {
        let mut o = HashSet::new();
        typefaces(&e.xml(i).unwrap().0.root, &mut o);
        o
    }

    #[test]
    fn fonts_of_a_pdf_come_with_a_name_of_their_own() {
        let mut e = using(&[("Garamond (PDF)", 0.5), ("Own", 0.5)]);
        let mut o = using(&[("Garamond (PDF)", 0.7), ("Arial (PDF)", 0.6), ("Own", 0.9), ("New", 0.4)]);
        e.import_slides(&mut o, &[0], 1, true).unwrap();
        assert_eq!(names(&e), ["Garamond (PDF)", "Own", "Garamond (PDF 2)", "Arial (PDF)", "New"]);
        assert!(used(&mut e, 1).is_superset(&["garamond (pdf 2)", "arial (pdf)", "own", "new"].map(String::from).into()));
        assert!(used(&mut e, 0).contains("garamond (pdf)"));
        // The same again, renamed or not, is not brought twice; nor when it comes back.
        e.import_slides(&mut o, &[0], 2, true).unwrap();
        assert_eq!(names(&e).len(), 5);
        assert!(used(&mut e, 2).contains("garamond (pdf 2)"));
        let mut r = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(names(&r), names(&e));
        assert!(families(&r).iter().all(|f| f.parts[0].is_some()));
        o.import_slides(&mut r, &[1], 1, true).unwrap();
        assert_eq!(names(&o).len(), 4);
        assert!(used(&mut o, 1).contains("garamond (pdf)"));
    }

    #[test]
    fn undoing_takes_the_fonts_away_and_redoing_brings_them_back() {
        let mut e = using(&[("Garamond (PDF)", 0.5)]);
        e.mark_saved();
        let clean = e.bytes().unwrap();
        let mut o = using(&[("Garamond (PDF)", 0.7), ("Arial (PDF)", 0.6)]);
        e.import_slides(&mut o, &[0], 1, true).unwrap();
        let all = ["Garamond (PDF)", "Garamond (PDF 2)", "Arial (PDF)"];
        assert_eq!(names(&e), all);
        let with = e.bytes().unwrap();
        let parts = |b: &[u8]| {
            let mut e = Editor::new(b.to_vec()).unwrap();
            let there: Vec<bool> = (1..5).map(|i| e.q.exists(&format!("ppt/fonts/font{i}.fntdata"))).collect();
            let kinds = String::from_utf8(e.q.part("[Content_Types].xml").unwrap()).unwrap().matches("/ppt/fonts/").count();
            (names(&e), there, kinds)
        };
        for _ in 0..2 {
            assert!(e.undo(false));
            assert_eq!(names(&e), all[..1]);
            assert!(!e.is_modified());
            let b = e.bytes().unwrap();
            assert_eq!(parts(&b), parts(&clean));
            // Saved without them in between, they still come back.
            assert!(e.undo(true));
            assert_eq!(names(&e), all);
            assert!(families(&e).iter().all(|f| f.parts[0].is_some()));
            assert_eq!(parts(&e.bytes().unwrap()), parts(&with));
        }
        // Undone and brought again, or others in their place: no name is spent.
        e.undo(false);
        let mut other = using(&[("Garamond (PDF)", 0.9)]);
        e.import_slides(&mut other, &[0], 1, true).unwrap();
        assert_eq!(names(&e), all[..2]);
        let r = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(names(&r), all[..2]);
        // One that fails leaves none.
        let mut e = using(&[("Garamond (PDF)", 0.5)]);
        let mut o = using(&[("Garamond (PDF)", 0.7)]);
        let r = e.make(None, |e| {
            e.carry_fonts(&mut o, &[0], &mut Carried::default())?;
            assert_eq!(names(e).len(), 2);
            Err::<(), _>("no".into())
        });
        assert!(r.is_err());
        assert_eq!(names(&e), all[..1]);
    }

    /// The owner of a font may not let it go inside documents (`fsType` 2).
    #[test]
    fn a_restricted_font_stays_where_it_was() {
        let mut o = using(&[("Closed", 0.5), ("Open", 0.5)]);
        let mut d = fontfile::from_eot(&font("Closed", 0.5)).unwrap();
        let e = (0..).map(|i| 12 + 16 * i).find(|i| d[*i..].starts_with(b"OS/2")).unwrap();
        let at = u32::from_be_bytes(d[e + 8..e + 12].try_into().unwrap()) as usize;
        d[at + 9] = 2;
        o.q.set("ppt/fonts/font1.fntdata", fontfile::to_eot(&d, "Closed", false, false));
        let mut e = Editor::blank();
        e.import_slides(&mut o, &[0], 1, true).unwrap();
        assert_eq!((names(&e), e.take_fonts_left(), e.take_fonts_left()), (vec!["Open".into()], true, false));
        // The slide still asks for it, as it may be in the system.
        assert!(used(&mut e, 1).contains("closed"));
        // Copied and pasted where it was, there is nothing to say.
        let mut c = Editor::new(o.slides_bytes(&[0]).unwrap()).unwrap();
        assert_eq!(names(&c).len(), 2);
        o.import_slides(&mut c, &[0], 1, true).unwrap();
        assert!(!o.take_fonts_left() && names(&o).len() == 2);
        // And elsewhere it is left out too.
        let mut e = Editor::blank();
        e.import_slides(&mut c, &[0], 1, true).unwrap();
        assert!(e.take_fonts_left() && names(&e) == ["Open"]);
    }

    #[test]
    fn only_the_fonts_in_use_come_and_damaged_ones_do_no_harm() {
        let mut o = using(&[("A (PDF)", 0.5)]);
        o.new_slide(Some(0), 1).unwrap();
        let mut e = Editor::blank();
        e.import_slides(&mut o, &[1], 1, true).unwrap();
        assert!(names(&e).is_empty());
        o.q.set("ppt/fonts/font1.fntdata", b"nothing".to_vec());
        let mut e = using(&[("A (PDF)", 0.5)]);
        e.import_slides(&mut o, &[0], 1, true).unwrap();
        assert_eq!(names(&e), ["A (PDF)", "A (PDF 2)"]);
        assert!(families(&e)[1].parts[0].is_none());
        Editor::new(e.bytes().unwrap()).unwrap();
    }
}
