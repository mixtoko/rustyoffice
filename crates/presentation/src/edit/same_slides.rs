//! Slides that are cut or copied and pasted in the presentation they are from. The file they
//! travel in knows nothing of the other slides, so the links to them would be lost: here the
//! slides themselves go back.
use super::*;
use std::hash::{Hash as _, Hasher as _};

/// What was last copied: the slides behind some bytes, and the page they were made for.
pub(super) struct Copy {
    mark: u64,
    sizes: (f32, f32),
    slides: Vec<Arc<Slide>>,
}
fn mark(b: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}

impl Editor {
    /// `slides_bytes`, remembering the slides in case they are pasted here, and saying which links lose theirs.
    pub fn copy_slides(&mut self, picked: &[usize]) -> R<Vec<u8>> {
        let b = self.slides_apart(picked, true)?;
        let slides = picked.iter().filter_map(|i| self.state.slides.get(*i)).cloned().collect();
        self.copy = Some(Copy { mark: mark(&b), sizes: self.sizes(), slides });
        Ok(b)
    }
    /// Pastes what `copy_slides` gave, from position `at` on. Returns where they are.
    pub fn paste_slides(&mut self, b: &[u8], at: usize, design: bool) -> R<Vec<usize>> {
        self.ensure_masters();
        self.designs_changed();
        if let Some(v) = self.own_copy(b) {
            return self.put_back(v, at.min(self.num()), design);
        }
        let mut from = Editor::new(b.to_vec())?;
        let all: Vec<usize> = (0..from.num()).collect();
        self.import_slides(&mut from, &all, at, design)
    }
    /// The slides those bytes are of, if everything they need is still here.
    fn own_copy(&mut self, b: &[u8]) -> Option<Vec<Arc<Slide>>> {
        let c = self.copy.as_ref()?;
        if c.sizes != self.sizes() || c.slides.is_empty() || self.num() + c.slides.len() > MAX_SLIDES || c.mark != mark(b) {
            return None;
        }
        let v = c.slides.clone();
        let whole = v.iter().all(|d| {
            let Some(x) = d.x.as_deref() else { return false };
            list_rels(&x.1, dir_of(&d.part)).values().all(|r| match r.kind.as_str() {
                _ if r.external => true,
                "slide" => true,
                "slideLayout" => self.layouts.iter().any(|l| key(&l.part) == key(&r.target)),
                _ => self.q.exists(&r.target),
            })
        });
        whole.then_some(v)
    }
    fn put_back(&mut self, v: Vec<Arc<Slide>>, at: usize, design: bool) -> R<Vec<usize>> {
        let new = at..at + v.len();
        let before = self.layout_of(at.saturating_sub(1)).and_then(|k| self.layouts.get(k)).map(|l| l.part.clone());
        let mut c = Default::default();
        self.at_once(|e| {
            let mut names = std::collections::HashMap::new();
            for (k, d) in v.into_iter().enumerate() {
                let (i, part) = (at + k, d.part.clone());
                // One that was cut goes back as it was, with the links to it; of one that is still
                // there, a copy.
                let there = e.state.slides.iter().any(|s| s.part == part);
                let mut d = (*d).clone();
                (d.changed, d.show) = (true, e.next_version);
                e.next_version += 1;
                e.state.slides.insert(i, Arc::new(d));
                if there {
                    e.duplicate_within(i, &mut c)?;
                    e.state.slides.remove(i);
                    names.insert(key(&part), e.state.slides[i].part.clone());
                }
            }
            // The links among them lead to the copies.
            for i in new.clone() {
                let d = Arc::make_mut(&mut e.state.slides[i]);
                let dir = dir_of(&d.part).to_string();
                let Some(x) = d.x.as_deref_mut() else { continue };
                let to: Vec<(String, String)> = list_rels(&x.1, &dir).into_iter().filter(|(_, r)| r.kind == "slide" && !r.external).filter_map(|(id, r)| Some((id, relative(&dir, names.get(&key(&r.target))?)))).collect();
                for r in x.1.root.elems_mut() {
                    if let Some(t) = r.attr("Id").and_then(|i| to.iter().find(|t| t.0 == i)) {
                        r.set_attr("Target", &t.1);
                    }
                }
            }
            e.settle(new.clone(), false);
            if !design {
                e.with_the_design_of(before, new.clone())?;
            }
            Ok(new.collect())
        })
    }
    /// Gives some slides the design that has a layout, each one with the layout most like its own.
    fn with_the_design_of(&mut self, layout: Option<String>, v: std::ops::Range<usize>) -> R<()> {
        let Some(m) = layout.and_then(|l| Self::master_of_layout(&mut self.q, &l)) else { return Ok(()) };
        let own: HashSet<String> = self.q.relationships(&m).into_values().filter(|r| r.kind == "slideLayout").map(|r| key(&r.target)).collect();
        for i in v {
            let l = self.layout_of(i).and_then(|k| self.layouts.get(k)).cloned();
            if l.as_ref().is_some_and(|l| own.contains(&key(&l.part))) {
                continue;
            }
            if let Some(k) = self.similar_layout(l.as_ref(), &|l| own.contains(&key(&l.part))) {
                self.put_layout(i, k, false)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "same_slides_tests.rs"]
mod tests;
