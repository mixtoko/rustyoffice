//! Slide sorter changes on several slides at once, each undone in one step.
use ooxml::light_sort::LightSort as _;
use super::*;

impl Editor {
    /// Moves the slides in `picked` together to the gap before slide `gap` (`num()` is the
    /// end), keeping their order. Returns where the first of them ends up.
    pub fn move_slides(&mut self, picked: &[usize], gap: usize) -> R<usize> {
        let mut p: Vec<usize> = picked.iter().copied().filter(|i| *i < self.num()).collect();
        p.light_sort();
        p.dedup();
        if p.is_empty() {
            return Ok(gap.min(self.num()));
        }
        let before = p.iter().filter(|i| **i < gap).count();
        let at = gap.min(self.num()) - before;
        // Already there: nothing to undo.
        if p.iter().enumerate().all(|(k, i)| *i == at + k) {
            return Ok(at);
        }
        self.make(None, |e| {
            let moved: Vec<_> = p.iter().rev().map(|i| e.state.slides.remove(*i)).collect();
            for (k, d) in moved.into_iter().rev().enumerate() {
                e.state.slides.insert(at + k, d);
            }
            e.settle(at..at + p.len(), at < p[0]);
            Ok(at)
        })
    }
    /// Copies of the slides in `picked`, each after its slide. Returns where the copies are.
    pub fn duplicate_slides(&mut self, picked: &[usize]) -> R<Vec<usize>> {
        let mut p: Vec<usize> = picked.iter().copied().filter(|i| *i < self.num()).collect();
        p.light_sort();
        p.dedup();
        let mut c = Default::default();
        self.at_once(|e| {
            // From the end, so the earlier positions stay put.
            for i in p.iter().rev() {
                e.duplicate_within(*i, &mut c)?;
            }
            Ok(p.iter().enumerate().map(|(k, i)| i + k + 1).collect())
        })
    }
    /// Deletes the slides in `picked`; at least one slide always stays.
    pub fn delete_slides(&mut self, picked: &[usize]) -> R<()> {
        let mut p: Vec<usize> = picked.iter().copied().filter(|i| *i < self.num()).collect();
        p.light_sort();
        p.dedup();
        if p.len() >= self.num() {
            return Err("una presentación necesita al menos una diapositiva".into());
        }
        self.make(None, |e| {
            for i in p.iter().rev() {
                e.state.slides.remove(*i);
            }
            Ok(())
        })
    }
    /// Hides or shows the slides in `picked`.
    pub fn hide_slides(&mut self, picked: &[usize], hidden: bool) -> R<()> {
        let p: Vec<usize> = picked.iter().copied().filter(|i| *i < self.num()).collect();
        self.at_once(|e| p.iter().try_for_each(|i| e.hide(*i, hidden)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titled(n: usize) -> Editor {
        let mut e = Editor::blank();
        for k in 1..n {
            e.new_slide(Some(k - 1), 0).unwrap();
        }
        for k in 0..n {
            e.set_notes(k, &format!("s{k}")).unwrap();
        }
        e
    }
    fn order(e: &mut Editor) -> Vec<String> {
        (0..e.num()).map(|i| e.notes(i)).collect()
    }

    #[test]
    fn several_slides_move_duplicate_hide_and_delete_together() {
        let mut e = titled(6);
        assert_eq!(e.move_slides(&[1, 3], 5).unwrap(), 3);
        assert_eq!(order(&mut e), ["s0", "s2", "s4", "s1", "s3", "s5"]);
        e.undo(false);
        assert_eq!(order(&mut e), ["s0", "s1", "s2", "s3", "s4", "s5"]);
        assert_eq!(e.move_slides(&[4, 2], 0).unwrap(), 0);
        assert_eq!(order(&mut e), ["s2", "s4", "s0", "s1", "s3", "s5"]);
        assert_eq!(e.move_slides(&[0, 1], 2).unwrap(), 0);
        e.undo(false);
        assert_eq!(order(&mut e), ["s0", "s1", "s2", "s3", "s4", "s5"]);
        assert_eq!(e.duplicate_slides(&[1, 4]).unwrap(), vec![2, 6]);
        assert_eq!(order(&mut e), ["s0", "s1", "s1", "s2", "s3", "s4", "s4", "s5"]);
        e.undo(false);
        assert_eq!(e.num(), 6);
        e.hide_slides(&[0, 5], true).unwrap();
        assert!(e.hidden(0) && e.hidden(5) && !e.hidden(1));
        // Hidden slides are written as PowerPoint does and read back.
        let mut f = Editor::new(e.bytes().unwrap()).unwrap();
        assert!(f.hidden(0) && f.hidden(5) && !f.hidden(1));
        e.undo(false);
        assert!(!e.hidden(0) && !e.hidden(5));
        assert!(e.delete_slides(&[0, 1, 2, 3, 4, 5]).is_err());
        e.delete_slides(&[0, 2]).unwrap();
        assert_eq!(order(&mut e), ["s1", "s3", "s4", "s5"]);
    }
}
