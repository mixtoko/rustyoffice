//! The embedded fonts that slides brought from another file use. Those taken from a PDF have
//! only some letters, with codes of their own: two files may name different ones the same, so
//! they are told apart by what they are, and the one that comes gets another name.
use super::designs::Carried;
use super::*;
use std::collections::HashMap;

/// As many families as are read (`embedded::Table`).
const MAX_FAMILIES: usize = 512;
/// Most bytes read to tell apart those there are.
const MAX_COMPARED: usize = 64 << 20;
const SLOTS: [&str; 4] = ["regular", "bold", "italic", "boldItalic"];

/// An embedded family: its name as written, and the part of each of `SLOTS`.
struct Family {
    name: String,
    parts: [Option<String>; 4],
    font: Elem,
}
/// What the fonts of a family are, without keeping them.
type Print = [Option<(usize, u64)>; 4];

fn families(e: &Editor) -> Vec<Family> {
    let Some(list) = e.pres.root.child("embeddedFontLst") else { return vec![] };
    let rels = list_rels(&e.pres_rels, dir_of(&e.pres_part));
    let rp = e.pres.root.namespace(RNS).unwrap_or("r".into());
    let read = |x: &Elem| {
        let font = x.child("font")?;
        let part = |k: &str| {
            let id = x.child(k)?.attr(&format!("{rp}:id"))?;
            rels.get(&id).filter(|r| !r.external && e.q.exists(&r.target)).map(|r| r.target.clone())
        };
        Some(Family { name: font.attr("typeface")?, parts: SLOTS.map(part), font: font.clone() })
    };
    list.elems().filter(|x| x.is("embeddedFont")).take(MAX_FAMILIES).filter_map(read).collect()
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

impl Editor {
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
        let here: Vec<&Family> = ours.iter().filter(|f| marked(f)).collect();
        let mut same: HashMap<Print, String> = HashMap::new();
        for (f, p) in here.iter().zip(prints(&mut self.q, &here, &mut left)) {
            if let Some(p) = p {
                same.entry(p).or_insert_with(|| f.name.clone());
            }
        }
        let coming = prints(&mut from.q, &theirs.iter().collect::<Vec<_>>(), &mut { MAX_COMPARED });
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
            if ours.len() + new.len() >= MAX_FAMILIES {
                return Err("es demasiado para traerlo aquí".into());
            }
            taken.insert(name.to_lowercase());
            new.push((f, name));
        }
        if new.is_empty() {
            return Ok(names);
        }
        let pp = self.pres.root.prefix().to_string();
        let rp = self.pres.root.namespace(RNS).unwrap_or_else(|| prefix(&mut self.pres.root, RNS, "r"));
        let dir = dir_of(&self.pres_part).to_string();
        let mut made = vec![];
        let mut work = fontfile::MAX_WORK;
        for (f, name) in new {
            let mut e = self.pres.new(&format!("{pp}:embeddedFont"));
            let mut font = self.pres.new(&format!("{pp}:font"));
            font.set_attr("typeface", &name);
            for a in ["panose", "pitchFamily", "charset"] {
                if let Some(v) = f.font.attr(a) {
                    font.set_attr(a, &v);
                }
            }
            e.children.push(Child::E(font));
            for (k, p) in SLOTS.iter().zip(&f.parts) {
                let Some(p) = p else { continue };
                let p = if name == f.name { Some(self.carry(from, c, p, 0)?) } else { self.renamed_font(from, c, p, &name, *k, &mut work)? };
                let Some(p) = p else { continue };
                let id = add_rel(&mut self.pres_rels, &dir, "font", &p, false);
                let mut s = self.pres.new(&format!("{pp}:{k}"));
                s.set_attr(&format!("{rp}:id"), &id);
                e.children.push(Child::E(s));
            }
            made.push(Child::E(e));
        }
        match self.pres.root.child_mut("embeddedFontLst") {
            Some(l) => l.children.extend(made),
            None => {
                let mut l = self.pres.new(&format!("{pp}:embeddedFontLst"));
                l.children = made;
                insert(&mut self.pres.root, l, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst"]);
            }
        }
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
        let rels = list_rels(&self.pres_rels, dir_of(&self.pres_part));
        self.reader.cache.own_fonts = crate::embedded::Table::new(&self.pres.root.to_node(), &rels);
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
        families(e).into_iter().map(|f| f.name).collect()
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
