//! Sections: names for stretches of slides that follow one another (`p14:sectionLst`).
use super::*;
use ooxml::light_sort::LightSort as _;
use ooxml::tree::escape;
use std::collections::HashMap;
use std::fmt::Write as _;

const URI: &str = "{521415D9-36F7-43E2-AB2F-B90AF26B5E84}";
const P14: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";
/// Longest name kept.
const MAX_NAME: usize = 200;

/// A section, shared by its slides.
#[derive(Debug, PartialEq)]
pub(super) struct Section {
    /// The identifier it has in the file.
    id: String,
    name: String,
}
impl Section {
    pub(super) fn called(&self) -> &str {
        &self.id
    }
    pub(super) fn name(&self) -> &str {
        &self.name
    }
    pub(super) fn is_called(&self, id: &str) -> bool {
        self.id.eq_ignore_ascii_case(id)
    }
}
type Held = Option<Arc<Section>>;
/// Identifier, name and slides of each one, as in the file.
type Listed = Vec<(String, String, Vec<u32>)>;

fn cut(s: &str) -> String {
    s.trim().chars().take(MAX_NAME).collect()
}
fn listed(pres: &Tree) -> Listed {
    let Some(l) = pres.root.child("extLst").and_then(|l| l.elems().find_map(|e| e.child("sectionLst"))) else { return vec![] };
    let id = |e: &Elem| e.attr("id").unwrap_or_default();
    l.elems().filter(|s| s.is("section")).take(MAX_SLIDES).map(|s| (id(s), s.attr("name").unwrap_or_default(), s.child("sldIdLst").into_iter().flat_map(|l| l.elems()).filter_map(|i| id(i).parse().ok()).collect())).collect()
}
/// The section each slide is in when the file is opened: one that is in none follows the one before.
pub(super) fn read(pres: &Tree, slides: &mut [Arc<Slide>]) {
    let mut of: HashMap<u32, Arc<Section>> = HashMap::new();
    for (id, name, v) in listed(pres) {
        let s = Arc::new(Section { id, name: cut(&name) });
        for sid in v {
            of.entry(sid).or_insert_with(|| s.clone());
        }
    }
    if of.is_empty() {
        return;
    }
    let mut last: Held = None;
    for d in slides {
        last = of.get(&d.sid).cloned().or(last);
        Arc::make_mut(d).section = last.clone();
    }
}
/// Where each section begins, of a file that is only read.
pub(crate) fn starts(pres: &ooxml::xml::Node, sids: &[Option<&str>]) -> Vec<(usize, String)> {
    let Some(l) = pres.child("extLst").and_then(|l| l.all_items("ext").find_map(|e| e.child("sectionLst"))) else { return vec![] };
    let mut of: HashMap<&str, usize> = HashMap::new();
    let all: Vec<_> = l.all_items("section").take(MAX_SLIDES).collect();
    for (k, s) in all.iter().enumerate() {
        for i in s.child("sldIdLst").into_iter().flat_map(|l| l.all_items("sldId")).filter_map(|i| i.attr("id")) {
            of.entry(i).or_insert(k);
        }
    }
    let mut last = None;
    let mut v = vec![];
    for (i, sid) in sids.iter().enumerate() {
        let now = sid.and_then(|s| of.get(s).copied()).or(last);
        if now != last {
            v.extend(now.map(|k| (i, cut(all[k].attr("name").unwrap_or("")))));
            last = now;
        }
    }
    v
}
pub(super) fn same(a: &Held, b: &Held) -> bool {
    a.as_ref().map(Arc::as_ptr) == b.as_ref().map(Arc::as_ptr)
}

impl Editor {
    /// Where each section begins, and its name.
    pub fn sections(&self) -> Vec<(usize, &str)> {
        let s = &self.state.slides;
        (0..s.len()).filter(|&i| i == 0 || !same(&s[i].section, &s[i - 1].section)).filter_map(|i| Some((i, &*s[i].section.as_ref()?.name))).collect()
    }
    /// The identifier of each one of `sections`, which stays when it moves or changes its name.
    pub fn section_ids(&self) -> Vec<&str> {
        self.sections().into_iter().filter_map(|(i, _)| Some(&*self.state.slides[i].section.as_ref()?.id)).collect()
    }
    /// The slides of the section slide `i` is in, or those before the first section.
    pub fn section_of(&self, i: usize) -> std::ops::Range<usize> {
        let s = &self.state.slides;
        let Some(own) = s.get(i).map(|d| &d.section) else { return 0..0 };
        let from = (0..i).rev().find(|&k| !same(&s[k].section, own)).map_or(0, |k| k + 1);
        let to = (i..s.len()).find(|&k| !same(&s[k].section, own)).unwrap_or(s.len());
        from..to
    }
    pub fn section_name(&self, i: usize) -> Option<&str> {
        self.state.slides.get(i)?.section.as_ref().map(|s| &*s.name)
    }
    /// Slides just put at `v` go with the one before them; when they were taken `back` past
    /// another, with the one after.
    pub(super) fn settle(&mut self, v: std::ops::Range<usize>, back: bool) {
        let at = |i: Option<usize>| i.and_then(|i| self.state.slides.get(i)).map(|d| d.section.clone());
        let (before, after) = (at(v.start.checked_sub(1)), at(Some(v.end)));
        let s = if back { after.or(before) } else { before.or(after) }.flatten();
        for d in &mut self.state.slides[v] {
            if !same(&d.section, &s) {
                Arc::make_mut(d).section = s.clone();
            }
        }
    }
    fn fresh_section(&mut self, name: &str) -> Held {
        // Also those of the file with no slides, which are still in it.
        let empty: Vec<String> = listed(&self.pres).into_iter().map(|s| s.0).collect();
        let used: HashSet<&str> = self.state.slides.iter().filter_map(|d| d.section.as_ref()).map(|s| &*s.id).chain(empty.iter().map(String::as_str)).collect();
        let id = (1u32..).map(|k| format!("{{5EC71011-0000-4000-8000-{k:012X}}}")).find(|i| !used.contains(&**i)).unwrap_or_default();
        Some(Arc::new(Section { id, name: cut(name) }))
    }
    fn hold(&mut self, v: std::ops::Range<usize>, s: &Held) {
        self.state.slides[v].iter_mut().for_each(|d| Arc::make_mut(d).section = s.clone());
    }
    /// A section that begins at slide `i` and takes the rest of the one it was in. The slides before
    /// the first one go in another, named `rest`: PowerPoint wants every slide in one.
    pub fn add_section(&mut self, i: usize, name: &str, rest: &str) -> R<()> {
        let all = self.section_of(i);
        if all.is_empty() {
            return Err("no hay ninguna diapositiva".into());
        }
        if all.start == i && self.section_name(i).is_some() {
            return Err("ahí ya empieza una sección".into());
        }
        self.make(None, |e| {
            if i > 0 && e.section_name(i).is_none() {
                let s = e.fresh_section(rest);
                e.hold(all.start..i, &s);
            }
            let s = e.fresh_section(name);
            e.hold(i..all.end, &s);
            Ok(())
        })
    }
    /// Slide `i` in a section of its own, between those around it.
    pub(super) fn section_apart(&mut self, i: usize, name: &str) -> R<()> {
        self.make(None, |e| {
            let s = e.fresh_section(name);
            e.hold(i..i + 1, &s);
            Ok(())
        })
    }
    pub fn rename_section(&mut self, i: usize, name: &str) -> R<()> {
        let v = self.section_of(i);
        let Some(old) = self.state.slides.get(i).and_then(|d| d.section.clone()) else { return Err("aquí no hay ninguna sección".into()) };
        if old.name == cut(name) {
            return Ok(());
        }
        self.make(None, |e| {
            e.hold(v, &Some(Arc::new(Section { id: old.id.clone(), name: cut(name) })));
            Ok(())
        })
    }
    /// Its slides stay, in the section before; those of the first one, in the next.
    pub fn remove_section(&mut self, i: usize) -> R<()> {
        if self.section_name(i).is_none() {
            return Err("aquí no hay ninguna sección".into());
        }
        let v = self.section_of(i);
        self.make(None, |e| {
            e.hold(v.clone(), &None);
            e.settle(v, false);
            Ok(())
        })
    }
    /// The section of slide `i`, with its slides, past the one before (`up`) or the next. Returns where
    /// it begins now.
    pub fn move_section(&mut self, i: usize, up: bool) -> R<usize> {
        let v = self.section_of(i);
        let gap = if up { self.section_of(v.start.saturating_sub(1)).start } else { self.section_of(v.end).end.max(v.end) };
        self.move_section_to(i, gap)
    }
    /// The section of slide `i`, with its slides, to where the one of slide `gap` begins, or to the end.
    /// Returns where it begins now.
    pub fn move_section_to(&mut self, i: usize, gap: usize) -> R<usize> {
        let v = self.section_of(i);
        if self.section_name(i).is_none() {
            return Ok(v.start);
        }
        let other = self.section_of(gap);
        // Slides in no section are always the first ones.
        let gap = if gap >= self.num() { self.num() } else if self.section_name(gap).is_none() { other.end } else { other.start };
        if (v.start..=v.end).contains(&gap) {
            return Ok(v.start);
        }
        self.make(None, |e| {
            if gap < v.start {
                e.state.slides[gap..v.end].rotate_right(v.len());
                return Ok(gap);
            }
            e.state.slides[v.start..gap].rotate_left(v.len());
            Ok(gap - v.len())
        })
    }
    /// The list of the file, if it no longer says what there is.
    pub(super) fn write_sections(&self, pres: &mut Tree) {
        let mut now: Listed = vec![];
        for (i, d) in self.state.slides.iter().enumerate() {
            let Some(s) = &d.section else { continue };
            if i == 0 || !same(&self.state.slides[i - 1].section, &d.section) {
                // The same one in two places: the second is another.
                let id = if now.iter().any(|x| x.0 == s.id) { format!("{{5EC71011-0000-4000-8001-{:012X}}}", now.len()) } else { s.id.clone() };
                now.push((id, s.name.clone(), vec![]));
            }
            if let Some(x) = now.last_mut() {
                x.2.push(d.sid);
            }
        }
        let was = listed(pres);
        if was.iter().filter(|s| !s.2.is_empty()).eq(now.iter()) {
            return;
        }
        // One that had no slides stays, behind the one it was after. Without any other, there are none.
        if !now.is_empty() {
            let mut places: HashMap<String, usize> = now.iter().enumerate().map(|(k, s)| (s.0.clone(), k + 1)).collect();
            let mut at = 0;
            // By place, and in the order they were in.
            let mut empty: Vec<(usize, (String, String, Vec<u32>))> = vec![];
            for s in was {
                match places.get(&s.0) {
                    Some(k) => at = *k,
                    None if s.2.is_empty() => {
                        places.insert(s.0.clone(), at);
                        empty.push((at, s));
                    }
                    None => {}
                }
            }
            empty.light_sort_by_key(|e| e.0);
            let mut empty = empty.into_iter().peekable();
            let mut all = vec![];
            for (k, s) in now.into_iter().map(Some).chain([None]).enumerate() {
                while let Some((_, e)) = empty.next_if(|e| e.0 <= k) {
                    all.push(e);
                }
                all.extend(s);
            }
            now = all;
        }
        let pp = pres.root.prefix().to_string();
        let mut list = pres.root.child("extLst").cloned();
        if let Some(l) = &mut list {
            l.children.retain(|c| !matches!(c, Child::E(e) if e.child("sectionLst").is_some()));
        }
        pres.root.remove("extLst");
        if !now.is_empty() {
            let mut x = format!("<{pp}:ext uri=\"{URI}\"><p14:sectionLst xmlns:p14=\"{P14}\">");
            for (id, name, v) in &now {
                let _ = write!(x, "<p14:section name=\"{}\" id=\"{}\"><p14:sldIdLst>", escape(name), escape(id));
                for sid in v {
                    let _ = write!(x, "<p14:sldId id=\"{sid}\"/>");
                }
                x += "</p14:sldIdLst></p14:section>";
            }
            x += &format!("</p14:sectionLst></{pp}:ext>");
            let e = pres.from_text(&x);
            let mut l = list.take().unwrap_or_else(|| pres.new(&format!("{pp}:extLst")));
            l.children.push(Child::E(e));
            list = Some(l);
        }
        if let Some(l) = list.filter(|l| l.elems().next().is_some()) {
            // The last of all.
            pres.root.children.push(Child::E(l));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(n: usize) -> Editor {
        let mut e = Editor::blank();
        for k in 1..n {
            e.new_slide(Some(k - 1), 0).unwrap();
        }
        e
    }
    fn named(e: &Editor) -> Vec<(usize, String)> {
        e.sections().into_iter().map(|(i, n)| (i, n.to_string())).collect()
    }
    fn are(e: &Editor, v: &[(usize, &str)]) {
        assert_eq!(named(e), v.iter().map(|x| (x.0, x.1.to_string())).collect::<Vec<_>>());
    }
    /// The identifiers of the slides in the lists of the file, which have to be those there are.
    fn in_file(e: &mut Editor) -> (Vec<u32>, Editor) {
        let b = e.bytes().unwrap();
        let back = Editor::new(b).unwrap();
        let v = listed(&back.pres);
        assert!(v.iter().all(|s| !s.0.is_empty()) && v.iter().map(|s| &s.0).collect::<HashSet<_>>().len() == v.len(), "{v:?}");
        (v.into_iter().flat_map(|s| s.2).collect(), back)
    }

    #[test]
    fn slides_go_with_the_section_they_are_put_in() {
        let mut e = deck(6);
        e.add_section(2, "A & b", "First").unwrap();
        e.add_section(4, "C", "First").unwrap();
        are(&e, &[(0, "First"), (2, "A & b"), (4, "C")]);
        assert!(e.add_section(4, "Again", "First").is_err());
        // The first of a section goes and the section stays with the others.
        e.move_slides(&[2], 6).unwrap();
        are(&e, &[(0, "First"), (2, "A & b"), (3, "C")]);
        e.undo(false);
        // One place on, past the first of the next one: it is in that one.
        e.move_slides(&[3], 5).unwrap();
        are(&e, &[(0, "First"), (2, "A & b"), (3, "C")]);
        e.undo(false);
        // And one back.
        e.move_slides(&[2], 1).unwrap();
        are(&e, &[(0, "First"), (3, "A & b"), (4, "C")]);
        e.undo(false);
        e.delete_slide(4).unwrap();
        e.duplicate(3).unwrap();
        e.new_slide(Some(1), 0).unwrap();
        are(&e, &[(0, "First"), (3, "A & b"), (6, "C")]);
        let (sids, back) = in_file(&mut e);
        assert_eq!(sids, e.state.slides.iter().map(|d| d.sid).collect::<Vec<_>>());
        are(&back, &[(0, "First"), (3, "A & b"), (6, "C")]);
        // The last slide of a section takes it along.
        e.delete_slide(6).unwrap();
        are(&e, &[(0, "First"), (3, "A & b")]);
    }
    /// PowerPoint keeps the sections that have no slides: they are not seen here, and stay.
    #[test]
    fn sections_without_slides_stay_in_their_place() {
        let mut e = deck(4);
        e.add_section(2, "B", "A").unwrap();
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        let p = e.pres_part.clone();
        let x = String::from_utf8(q.part(&p).unwrap()).unwrap();
        let empty = |n: u32| format!("<p14:section name=\"Empty {n}\" id=\"{{5EC71011-0000-4000-8000-{n:012X}}}\"><p14:sldIdLst/></p14:section>");
        let (a, z) = x.split_at(x.find("<p14:section ").unwrap());
        let (y, z) = z.split_at(z.find("</p14:section>").unwrap() + 14);
        q.set(&p, format!("{a}{}{y}{}{}{}", empty(7), empty(3), empty(4), z.replace("</p14:sectionLst>", &(empty(5) + "</p14:sectionLst>"))).into_bytes());
        let b = q.write_linked().unwrap();
        let names = |e: &mut Editor| listed(&in_file(e).1.pres).into_iter().map(|s| s.1).collect::<Vec<_>>().join(", ");
        type Change = fn(&mut Editor);
        let all: [(Change, &str); 6] = [
            (|e| { e.duplicate(0).unwrap(); }, "Empty 7, A, Empty 3, Empty 4, B, Empty 5"),
            (|e| e.move_slide(3, 0).unwrap(), "Empty 7, A, Empty 3, Empty 4, B, Empty 5"),
            (|e| e.rename_section(0, "C").unwrap(), "Empty 7, C, Empty 3, Empty 4, B, Empty 5"),
            (|e| e.remove_section(2).unwrap(), "Empty 7, A, Empty 3, Empty 4, Empty 5"),
            // The new one does not take the identifier of one that is not seen.
            (|e| (0..2).for_each(|_| e.add_section(1 + 2 * (e.sections().len() - 2), "N", "").unwrap()), "Empty 7, A, Empty 3, Empty 4, N, B, Empty 5, N"),
            (|e| (0..2).for_each(|_| e.remove_section(0).unwrap()), ""),
        ];
        for (k, (change, want)) in all.iter().enumerate() {
            let mut e = Editor::new(b.clone()).unwrap();
            assert_eq!(e.sections().len(), 2);
            change(&mut e);
            assert_eq!(names(&mut e), *want, "{k}");
        }
    }
    /// PowerPoint offers to repair a file whose sections name a slide that is not there, or lack one.
    #[test]
    fn the_list_of_a_file_follows_every_change() {
        let mut e = deck(5);
        e.add_section(1, "A", "First").unwrap();
        e.add_section(3, "B", "First").unwrap();
        let mut e = in_file(&mut e).1;
        let right = |e: &mut Editor| {
            let now: Vec<u32> = e.state.slides.iter().map(|d| d.sid).collect();
            assert_eq!(in_file(e).0, now);
        };
        type Change = fn(&mut Editor);
        let all: [Change; 9] = [
            |e| e.delete_slide(3).unwrap(),
            |e| { e.duplicate(2).unwrap(); },
            |e| { e.new_slide(Some(0), 0).unwrap(); },
            |e| { e.move_slides(&[0, 2], 5).unwrap(); },
            |e| e.move_slide(4, 0).unwrap(),
            |e| { e.move_section(1, false).unwrap(); },
            |e| e.remove_section(0).unwrap(),
            |e| {
                let b = e.slides_bytes(&[0, 1]).unwrap();
                let mut from = Editor::new(b).unwrap();
                assert!(from.sections().is_empty());
                e.import_slides(&mut from, &[0, 1], 2, true).unwrap();
            },
            |e| (0..2).for_each(|_| e.delete_slide(0).unwrap()),
        ];
        for f in all {
            let n = e.undo_steps();
            f(&mut e);
            right(&mut e);
            let done = e.undo_steps() - n;
            (0..done).for_each(|_| assert!(e.undo(false)));
            right(&mut e);
            (0..done).for_each(|_| assert!(e.undo(true)));
            right(&mut e);
        }
    }
    #[test]
    fn sections_are_renamed_moved_and_removed() {
        let mut e = deck(6);
        e.add_section(1, "A", "First").unwrap();
        e.add_section(3, "B", "First").unwrap();
        e.rename_section(2, "Aa").unwrap();
        let order = |e: &Editor| e.state.slides.iter().map(|d| d.sid).collect::<Vec<_>>();
        let was = order(&e);
        assert_eq!(e.move_section(4, true).unwrap(), 1);
        are(&e, &[(0, "First"), (1, "B"), (4, "Aa")]);
        assert_eq!(order(&e), [was[0], was[3], was[4], was[5], was[1], was[2]]);
        assert_eq!(e.move_section(1, false).unwrap(), 3);
        are(&e, &[(0, "First"), (1, "Aa"), (3, "B")]);
        assert_eq!(order(&e), was);
        assert_eq!(e.move_section(5, false).unwrap(), 3);
        assert_eq!(e.move_section(0, true).unwrap(), 0);
        // Anywhere, by the slides of the section it goes before.
        let steps = e.undo_steps();
        assert_eq!(e.move_section_to(4, 0).unwrap(), 0);
        are(&e, &[(0, "B"), (3, "First"), (4, "Aa")]);
        assert_eq!(e.move_section_to(1, 6).unwrap(), 3);
        are(&e, &[(0, "First"), (1, "Aa"), (3, "B")]);
        assert_eq!((order(&e), e.move_section_to(0, 1).unwrap(), e.undo_steps()), (was.clone(), 0, steps + 2));
        e.remove_section(3).unwrap();
        are(&e, &[(0, "First"), (1, "Aa")]);
        e.remove_section(0).unwrap();
        are(&e, &[(0, "Aa")]);
        in_file(&mut e);
        e.remove_section(0).unwrap();
        are(&e, &[]);
        assert!(e.pres.root.child("extLst").is_none() && e.remove_section(0).is_err());
        assert_eq!(in_file(&mut e).0, []);
        e.undo(false);
        are(&e, &[(0, "Aa")]);
    }
    #[test]
    fn lists_that_are_not_right_are_put_right() {
        let mut e = deck(4);
        e.add_section(2, "B", "A").unwrap();
        let mut b = in_file(&mut e).1;
        // One that is not there, one twice, and one in none.
        let (s0, s3) = (b.state.slides[0].sid, b.state.slides[3].sid);
        let mut p = b.pres.clone();
        p.root.remove("extLst");
        let x = format!("<p:extLst><p:ext uri=\"{URI}\"><p14:sectionLst xmlns:p14=\"{P14}\"><p14:section name=\"A\" id=\"x\"><p14:sldIdLst><p14:sldId id=\"{s0}\"/><p14:sldId id=\"9999\"/></p14:sldIdLst></p14:section><p14:section name=\"B\" id=\"y\"><p14:sldIdLst><p14:sldId id=\"{s3}\"/><p14:sldId id=\"{s0}\"/></p14:sldIdLst></p14:section></p14:sectionLst></p:ext></p:extLst>");
        let l = p.from_text(&x);
        p.root.children.push(Child::E(l));
        read(&p, &mut b.state.slides);
        b.pres = p;
        are(&b, &[(0, "A"), (3, "B")]);
        assert_eq!(in_file(&mut b).0.len(), 4);
    }
}
