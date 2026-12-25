//! Which of the pictures put in here somebody still needs: the slides, a step that can be undone or
//! done again, or what was last copied. The others go, and they count for how much can be undone.
use super::*;
use ooxml::recent::{each_named, steps_to_forget, Need};
use std::collections::HashMap;

impl Editor {
    /// The pictures of what is copied stay until something else is, to be pasted from here.
    pub(super) fn keep_for(&mut self, c: &Clip) {
        let mut used = HashSet::new();
        c.shapes.iter().for_each(|e| ooxml::embedded::used_relationships(e, &mut used));
        self.copied_parts = used.iter().filter_map(|i| c.rels.get(i)).filter(|r| !r.external).map(|r| key(&r.target)).collect();
    }
    /// The slide stops leading to the pictures put in here that it no longer names: each step has
    /// a list of its own, and after a day it would be long. Those of the file stay until it is written.
    pub(super) fn forget_picture_links(&mut self, i: usize) -> R<()> {
        let dir = dir_of(&self.d(i).ok_or("no existe esa diapositiva")?.part).to_string();
        let pictures: Vec<_> = list_rels(&self.touch(i)?.1, &dir).into_iter().filter(|(_, r)| !r.external && r.kind == "image").collect();
        let mut unnamed: HashSet<String> = pictures.into_iter().filter(|(_, r)| self.q.came_in(&r.target)).map(|x| x.0).collect();
        if unnamed.is_empty() {
            return Ok(());
        }
        let (xml, rels) = self.touch(i)?;
        xml.root.walk(&mut |e| e.list().iter().for_each(|(_, v)| {
            unnamed.remove(*v);
        }));
        rels.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| unnamed.contains(&i))));
        Ok(())
    }
    /// Lets go of the pictures that nobody needs, and of the oldest steps if with theirs they take
    /// more than `most`. It only looks when enough new ones have come in.
    pub(super) fn forget_old_pictures(&mut self, most: usize) {
        if self.gathering > 0 || self.whole {
            return;
        }
        let media = self.q.media_to_look_at();
        if media.is_empty() {
            return;
        }
        let index: HashMap<&str, usize> = media.iter().enumerate().map(|(i, m)| (&*m.0, i)).collect();
        let mut need = vec![Need::Nobody; media.len()];
        // Those of the slides are not in the package while they are edited: what is there is of others,
        // or of the masters as they are now.
        let written: Vec<String> = self.q.relationships_written().into_iter().flat_map(|x| x.1).map(|x| x.1).collect();
        for k in written.iter().chain(&self.copied_parts).filter_map(|t| index.get(&**t)) {
            need[*k] = Need::Now;
        }
        // The steps share the slides that do not change.
        let mut seen: HashMap<*const Slide, Vec<usize>> = HashMap::new();
        let steps = self.done.iter().enumerate().map(|(i, s)| (Need::Step(i), &s.before));
        let states = [(Need::Now, &self.state)].into_iter().chain(self.undone.iter().map(|s| (Need::Now, &s.before))).chain(steps);
        for (n, state) in states {
            for d in state.slides.iter().chain(&state.masters) {
                let named = seen.entry(Arc::as_ptr(d)).or_insert_with(|| pictures_of(d, &index));
                named.iter().for_each(|k| need[*k] = need[*k].max(n));
            }
        }
        let weights: Vec<usize> = self.done.iter().map(|s| s.weight).collect();
        let sizes: Vec<_> = media.iter().map(|m| m.1).zip(need.iter().copied()).collect();
        let n = steps_to_forget(&weights, &sizes, most);
        if let Some(p) = self.done.drain(..n).last() {
            self.base = p.id;
        }
        let gone: HashSet<String> = media.into_iter().zip(&need).filter(|(_, w)| **w < Need::Step(n)).map(|(m, _)| m.0).collect();
        if gone.is_empty() {
            return;
        }
        self.added.retain(|x| !gone.contains(&key(&x.0)));
        self.reader.forget_pictures(&gone);
        self.q.let_go(&gone);
    }
}
/// Which of them the slide names.
fn pictures_of(d: &Slide, index: &HashMap<&str, usize>) -> Vec<usize> {
    let Some((xml, rels)) = d.x.as_deref() else { return vec![] };
    let mut ids: HashMap<String, Vec<usize>> = HashMap::new();
    for (id, r) in list_rels(rels, dir_of(&d.part)) {
        if let Some(k) = index.get(&*key(&r.target)).filter(|_| !r.external) {
            ids.entry(id).or_default().push(*k);
        }
    }
    let mut v = vec![];
    if !ids.is_empty() {
        each_named(&xml.root, &ids, &mut |k| v.push(k));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIG: usize = 5 << 20;

    fn media(e: &Editor) -> usize {
        e.q.changes.iter().filter(|(k, c)| k.contains("/media/") && c.1.is_some()).count()
    }
    fn picture(k: usize) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.resize(BIG, k as u8);
        b
    }
    fn put(e: &mut Editor, k: usize) -> u32 {
        e.insert_image(0, picture(k), "png", 20, 10).unwrap()
    }
    /// The pictures on the slide, whether they are there or not.
    fn shown(e: &mut Editor) -> Vec<bool> {
        let mut ids = vec![];
        e.xml(0).unwrap().0.root.walk(&mut |x| ids.extend(Some(x.id).filter(|_| x.is("pic"))));
        ids.into_iter().map(|i| e.image_data(0, i).is_some()).collect()
    }
    /// A day of pasting big pictures and deleting them does not keep them all, and what is left can
    /// be undone, with its pictures.
    #[test]
    fn deleted_pictures_are_let_go() {
        let mut e = Editor::blank();
        put(&mut e, 200);
        for k in 0..60 {
            let id = put(&mut e, k);
            e.delete_shapes(0, &[id]).unwrap();
            assert!(e.rels(0).unwrap().len() <= 3, "a list that grows");
        }
        let most = MAX_WEIGHT / BIG + ooxml::recent::LOOK / BIG + 2;
        assert!(media(&e) <= most && media(&e) > 10, "{}", media(&e));
        let mut n = 0;
        while e.undo(false) {
            assert!(shown(&mut e).into_iter().all(|x| x), "a picture is missing after undoing {n}");
            n += 1;
        }
        assert!(n > 20 && n < 60, "{n}");
        while e.undo(true) {}
        assert_eq!(shown(&mut e), [true]);
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        assert_eq!(q.names().filter(|n| n.contains("/media/")).count(), 1);
        let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
        assert!(types.matches("/media/").count() <= 1, "{types}");
    }
    /// Cut, and pasted when its step can no longer be undone.
    #[test]
    fn what_was_copied_stays() {
        let mut e = Editor::blank();
        let id = put(&mut e, 1);
        let clip = e.copy(0, &[(id, [0., 0., 20., 10.])]).unwrap();
        e.delete_shapes(0, &[id]).unwrap();
        for k in 0..60 {
            let id = put(&mut e, k);
            e.delete_shapes(0, &[id]).unwrap();
        }
        let new = e.paste(0, &clip).unwrap()[0];
        assert!(e.image_data(0, new).unwrap().0 == picture(1));
    }
}
