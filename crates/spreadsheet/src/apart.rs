//! A long change made in another thread, which whoever asked for it can stop. It is made whole or, once
//! stopped, not at all: also what there was to redo is still there.
use crate::edit::{Editor, MAX_WEIGHT, R};
use crate::Workbook;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

thread_local!(static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) });

/// An error if what this thread is doing has to stop. Only where nothing is half done, or inside `whole`.
pub(crate) fn go_on() -> R<()> {
    let stop = STOP.with_borrow(|s| s.as_ref().is_some_and(|s| s.load(Relaxed)));
    if stop { Err("se ha cancelado".into()) } else { Ok(()) }
}
/// The same for the row `f` of many: not each one asks.
pub(crate) fn go_on_at(f: u32) -> R<()> {
    if f.is_multiple_of(4096) { go_on() } else { Ok(()) }
}

/// Another change may be asked for in the same thread, whatever happens to this one.
struct Asking(Option<Arc<AtomicBool>>);
impl Drop for Asking {
    fn drop(&mut self) {
        STOP.set(self.0.take());
    }
}

impl Editor {
    /// Makes a change, all of it one step, until `stop` says so. `None`: it was stopped, and the workbook
    /// is as it was.
    pub fn unless_stopped<T>(&mut self, l: &mut Workbook, stop: &Arc<AtomicBool>, f: impl FnOnce(&mut Editor, &mut Workbook) -> R<T>) -> Option<R<T>> {
        let asking = Asking(STOP.replace(Some(stop.clone())));
        let (before, undone) = (self.version(), std::mem::take(&mut self.undone));
        // Until it is known whether this stays, none of the steps before it is forgotten.
        let nested = std::mem::replace(&mut self.gathering, true);
        let r = f(self, l);
        self.gathering = nested;
        drop(asking);
        self.join_since(before);
        let stopped = stop.load(Relaxed);
        while stopped && self.version() != before && self.undo(l, false).is_some() {}
        if self.version() == before {
            self.undone = undone;
        }
        if !self.gathering {
            self.forget_old_steps(MAX_WEIGHT);
        }
        if stopped {
            return None;
        }
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Series;
    use crate::Range;

    fn seen(l: &Workbook) -> Vec<String> {
        let h = &l.sheets[0];
        h.in_range(Range { f0: 0, c0: 0, f1: 500, c1: 9 }).map(|(f, c)| format!("{f} {} {} {:?} {}", c.col, l.visible(h, f, c.col as u32), h.formula(f, c.col as u32), c.style)).collect()
    }

    /// Whatever it is, wherever it is stopped, the workbook, its steps and the file are as they were.
    #[test]
    fn stopped_leaves_everything_as_it_was() {
        type Change = fn(&mut Editor, &mut Workbook) -> R<()>;
        let changes: [(&str, Change); 10] = [
            ("sort", |e, l| e.sort_by(l, 0, Range::read("A1:C200").unwrap(), &[(0, true)], false)),
            ("split", |e, l| e.text_to_columns(l, 0, Range::read("C1:C200").unwrap(), &crate::data::Split::By(vec![';'], false).into()).map(drop)),
            ("duplicates", |e, l| e.remove_duplicates(l, 0, Range::read("A1:C200").unwrap(), &[1], false).map(drop)),
            ("series", |e, l| e.fill_series(l, 0, Range::read("A1:A200").unwrap(), false, Series::Linear, 2., None).map(drop)),
            ("fill", |e, l| e.fill_side(l, 0, Range::read("A1:E200").unwrap(), crate::cells::Side::Down)),
            ("cut", |e, l| {
                let c = Editor::copy_later(&Arc::new(l.clone()), 0, Range::read("A1:B200").unwrap(), String::new(), true);
                e.paste(l, 0, Range::read("G1").unwrap(), &c, false).map(drop)
            }),
            ("repeat", |e, l| e.repeat(l, 0, (0, 3), &[Range::read("F1:F200").unwrap()])),
            ("delete", |e, l| e.delete_many(l, 0, &[Range::read("A1:A200").unwrap(), Range::read("C1:C200").unwrap()])),
            ("insert", |e, l| e.insert_cells(l, 0, Range::read("B5:B6").unwrap(), crate::edit::Axis2::Rows)),
            ("two", |e, l| {
                e.write(l, 0, vec![(0, 0, "7".into())])?;
                e.write(l, 0, vec![(1, 0, "8".into())])
            }),
        ];
        for (name, change) in changes {
            // Stopped before it begins, and once it is done: nobody asked again until then.
            for late in [false, true] {
                let mut q = crate::blank::template("H");
                let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
                let mut e = Editor::from_package(q).unwrap();
                let cells = (0..200).flat_map(|f| [(f, 0, (f * 7 % 201).to_string()), (f, 1, format!("t{}", f % 9)), (f, 2, format!("a;{f}")), (f, 3, format!("=A{}*2", f + 1))]);
                e.write(&mut l, 0, cells.collect()).unwrap();
                e.write(&mut l, 0, vec![(300, 0, "undone".into())]).unwrap();
                e.undo(&mut l, false).unwrap();
                let (was, version, can) = (seen(&l), e.version(), e.can());
                let stop = Arc::new(AtomicBool::new(!late));
                let done = e.unless_stopped(&mut l, &stop, |e, l| {
                    let r = change(e, l);
                    assert_eq!(r.is_ok(), late, "{name}: {r:?}");
                    stop.store(true, Relaxed);
                    r
                });
                assert!(done.is_none());
                assert_eq!((seen(&l), e.version(), e.can()), (was.clone(), version, can), "{name}");
                let (mut q, saved) = (ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), was.clone());
                assert_eq!(seen(&Workbook::from_package(&mut q, &mut |_| {}).unwrap()).len(), saved.len(), "{name}");
                // What was undone can still be done again; and the same change, now to the end, is one step.
                e.undo(&mut l, true).unwrap();
                assert_eq!(l.visible(&l.sheets[0], 300, 0), "undone", "{name}");
                e.undo(&mut l, false).unwrap();
                e.unless_stopped(&mut l, &Default::default(), |e, l| change(e, l)).unwrap().unwrap();
                assert_ne!(seen(&l), was, "{name}");
                e.undo(&mut l, false).unwrap();
                assert_eq!((seen(&l), e.version()), (was, version), "{name}");
            }
        }
        assert!(go_on().is_ok());
    }
}
