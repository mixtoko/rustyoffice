//! What a presentation can do without to be sent: designs that no slide uses, hidden slides and notes.
use super::*;

/// What to take out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strip {
    pub masters: bool,
    pub hidden: bool,
    pub notes: bool,
}
impl Strip {
    pub fn any(&self) -> bool {
        self.masters || self.hidden || self.notes
    }
}

impl Editor {
    /// Takes them out, and says how many designs (masters and layouts), hidden slides and slides with notes there were.
    pub fn strip(&mut self, what: Strip) -> R<[usize; 3]> {
        let mut n = [0; 3];
        if what.hidden {
            let hidden: Vec<usize> = (0..self.num()).filter(|i| self.hidden(*i)).collect();
            // Something has to stay.
            if !hidden.is_empty() && hidden.len() < self.num() {
                self.delete_slides(&hidden)?;
                n[1] = hidden.len();
            }
        }
        if what.notes {
            for i in 0..self.num() {
                if self.notes_part(i).is_none() && self.d(i).is_none_or(|d| d.notes.is_none()) {
                    continue;
                }
                n[2] += !self.notes(i).trim().is_empty() as usize;
                self.make(None, |e| {
                    e.touch(i)?.1.root.children.retain(|h| !matches!(h, Child::E(r) if r.attr("Type").is_some_and(|t| t.ends_with("/notesSlide"))));
                    let d = Arc::make_mut(&mut e.state.slides[i]);
                    (d.notes, d.notes_rels) = (None, None);
                    Ok(())
                })?;
            }
        }
        if what.masters {
            self.ensure_masters();
            // From the last one: the places of those before do not change. The first pass takes the
            // layouts, and the second the masters that are left without use.
            for class in [MasterKind::Layout, MasterKind::Master] {
                for k in (0..self.masters().len()).rev() {
                    // One that is used stays, and so does the last of each.
                    if self.masters().get(k).is_some_and(|x| x.class == class) && self.delete_master(MASTER + k).is_ok() {
                        n[0] += 1;
                    }
                }
            }
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_seen_goes() {
        let mut e = Editor::blank();
        for i in 0..3 {
            e.new_slide(Some(i), 1).unwrap();
        }
        e.set_notes(0, "for me").unwrap();
        e.set_notes(2, "hidden").unwrap();
        e.hide(2, true).unwrap();
        e.ensure_masters();
        e.new_master(false).unwrap();
        let b = e.bytes().unwrap();
        let all = Strip { masters: true, hidden: true, notes: true };
        let mut f = Editor::new(b.clone()).unwrap();
        f.ensure_masters();
        let designs = f.masters().len();
        let n = f.strip(all).unwrap();
        assert_eq!(n[1..], [1, 1]);
        let mut o = Editor::new(f.bytes().unwrap()).unwrap();
        o.ensure_masters();
        let of = |c| o.masters().iter().filter(|m| m.class == c).count();
        assert_eq!((of(MasterKind::Master), of(MasterKind::Layout)), (1, 2), "{} designs, {} out", designs, n[0]);
        assert_eq!((o.num(), o.notes(0).as_str()), (3, ""));
        assert!(!o.q.names().any(|x| x.contains("notesSlide")));
        // Nothing to take out, and all of them hidden.
        assert_eq!(o.strip(all).unwrap(), [0; 3]);
        (0..3).for_each(|i| o.hide(i, true).unwrap());
        assert_eq!(o.strip(all).unwrap()[1], 0);
        // Each thing alone.
        let mut f = Editor::new(b).unwrap();
        assert_eq!(f.strip(Strip { notes: true, ..Default::default() }).unwrap(), [0, 0, 2]);
        assert_eq!(f.num(), 4);
    }
}
