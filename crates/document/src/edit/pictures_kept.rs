//! Which of the pictures put in here somebody still needs: the text, a step that can be undone or
//! done again, or what was last copied. The others go, and they count for how much can be undone.
use super::*;
use ooxml::recent::{each_named, steps_to_forget, Need};

impl Editor {
    /// Its pictures stay until something else is copied, to be pasted from here.
    pub fn keep_for(&mut self, c: &Clip) {
        self.copied_ids.clear();
        c.0.iter().for_each(|e| ooxml::embedded::used_relationships(e, &mut self.copied_ids));
    }
    /// Lets go of the pictures that nobody needs, and of the oldest steps if with theirs they take
    /// more than `most`. It only looks when enough new ones have come in.
    pub(super) fn forget_old_pictures(&mut self, most: usize) {
        let media = self.q.media_to_look_at();
        if media.is_empty() {
            return;
        }
        let index: HashMap<&str, usize> = media.iter().enumerate().map(|(i, m)| (&*m.0, i)).collect();
        let mut need = vec![Need::Nobody; media.len()];
        // By their identifier, wherever it is: another part may use the same for something else, and
        // then the picture stays.
        let mut ids: HashMap<String, Vec<usize>> = HashMap::new();
        for (part, v) in self.q.relationships_written() {
            let ours = std::iter::once(&self.part).chain(self.others.iter().map(|p| &p.name)).any(|n| n.eq_ignore_ascii_case(&part));
            for (id, target) in v {
                match index.get(&*target) {
                    Some(k) if ours => ids.entry(id).or_default().push(*k),
                    // What names it is not at hand.
                    Some(k) => need[*k] = Need::Now,
                    None => {}
                }
            }
        }
        let mut note = |e: &Elem, n: Need| each_named(e, &ids, &mut |k| need[k] = need[k].max(n));
        note(&self.tree.root, Need::Now);
        self.others.iter().for_each(|p| note(&p.tree.root, Need::Now));
        for (i, step) in self.done.iter().enumerate().map(|(i, s)| (Need::Step(i), s)).chain(self.undone.iter().map(|s| (Need::Now, s))) {
            for h in step.changes.iter().flat_map(|c| &c.new_ones) {
                if let Child::E(e) = h {
                    note(e, i);
                }
            }
        }
        self.old_copies.values().for_each(|e| note(e, Need::Now));
        for id in &self.copied_ids {
            ids.get(id).into_iter().flatten().for_each(|k| need[*k] = Need::Now);
        }
        let weights: Vec<usize> = self.done.iter().map(|s| s.weight).collect();
        let sizes: Vec<_> = media.iter().map(|m| m.1).zip(need.iter().copied()).collect();
        let n = steps_to_forget(&weights, &sizes, most);
        if let Some(p) = self.done.drain(..n).last() {
            self.base = p.id;
        }
        let gone: HashSet<String> = media.into_iter().zip(&need).filter(|(_, w)| **w < Need::Step(n)).map(|(m, _)| m.0).collect();
        self.images.retain(|k, _| !gone.contains(&k.trim_start_matches('/').to_ascii_lowercase()));
        self.q.let_go(&gone);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIG: usize = 5 << 20;

    fn media(e: &Editor) -> usize {
        e.q.changes.iter().filter(|(k, c)| k.contains("/media/") && c.1.is_some()).count()
    }
    /// What there is of each picture that the text names.
    fn shown(e: &mut Editor) -> Vec<Option<Arc<Vec<u8>>>> {
        let mut ids = vec![];
        e.tree.root.walk(&mut |x| ids.extend(x.attr("embed").filter(|_| x.is("blip"))));
        let rels = e.q.relationships(&e.part.clone());
        ids.iter().map(|i| e.q.shared(&rels.get(i)?.target).ok()).collect()
    }
    fn picture(k: usize) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
        b.resize(BIG, k as u8);
        b
    }
    /// A day of pasting big pictures and deleting them does not keep them all, and what is left can
    /// be undone, with its pictures.
    #[test]
    fn deleted_pictures_are_let_go() {
        let mut e = Editor::blank();
        let s = e.start();
        let mut s = e.write((s, s), "Uno", &[]).unwrap();
        s = e.insert_image(s, picture(200), "png", 20, 10).unwrap();
        for k in 0..60 {
            let at = s;
            s = e.insert_image(at, picture(k), "png", 20, 10).unwrap();
            s = e.write((at.1, s.1), "", &[]).unwrap();
        }
        let most = MAX_WEIGHT / BIG + ooxml::recent::LOOK / BIG + 2;
        assert!(media(&e) <= most && media(&e) > 10, "{}", media(&e));
        assert!(e.done.len() < 60, "the steps went with them");
        let mut n = 0;
        while e.can().0 {
            e.undo(false).unwrap();
            assert!(shown(&mut e).iter().all(Option::is_some), "a picture is missing after undoing {n}");
            n += 1;
        }
        assert!(n > 20);
        while e.can().1 {
            e.undo(true).unwrap();
        }
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        assert_eq!(q.names().filter(|n| n.contains("/media/")).count(), 1);
        let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
        assert_eq!(types.matches("/media/").count(), 1, "{types}");
    }
    /// Cut, and pasted when its step can no longer be undone.
    #[test]
    fn what_was_copied_stays() {
        let mut e = Editor::blank();
        let s = e.start();
        let s2 = e.insert_image((s, s), picture(1), "png", 20, 10).unwrap();
        let clip = e.copy((s, s2.1)).unwrap();
        e.keep_for(&clip);
        let mut s = e.write((s, s2.1), "", &[]).unwrap();
        for k in 0..60 {
            let at = s;
            s = e.insert_image(at, picture(k), "png", 20, 10).unwrap();
            s = e.write((at.1, s.1), "", &[]).unwrap();
        }
        e.paste(s, &clip).unwrap();
        let shown = shown(&mut e);
        assert!(shown.len() == 1 && shown[0].as_ref().is_some_and(|b| b[..] == picture(1)[..]));
    }
}
