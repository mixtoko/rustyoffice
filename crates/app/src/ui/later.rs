//! What a tab has to write, taken in a moment to be made into a file by another thread: whoever is
//! typing goes on, and what changes meanwhile is not in it.
use super::in_place::OverSheet;
use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Makes the file, in any thread; `true` if it had to go without the tracked changes of its workbook.
pub(super) type Work = Box<dyn FnOnce() -> Result<(Vec<u8>, bool), String> + Send>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum For {
    /// To be opened here again, and perhaps saved in the format it was.
    Copy,
    /// A DOCX for any program.
    Others,
}

fn guarded(make: impl FnOnce() -> Result<(Vec<u8>, bool), String> + Send + 'static) -> Work {
    Box::new(move || catch_unwind(AssertUnwindSafe(make)).unwrap_or_else(|_| Err("hay algo en el documento que no se puede guardar".into())))
}

impl Tab {
    /// Making its file takes long enough to be noticed.
    pub(super) fn is_big(&self) -> bool {
        self.stamp.is_some_and(|s| s.1 > 1 << 20)
            || match &self.view {
                View::Sheet(v) => v.workbook.sheets.iter().map(|h| h.num_cells()).sum::<usize>() > 5_000,
                View::Word(v) => v.pages.len() > 40,
                View::Slides(v) => v.num() > 40,
                _ => false,
            }
    }
    /// The document as it is now, to be recovered. What is being typed goes in it and stays open, with what is
    /// written `over` its sheet. If it cannot be taken, it is made here.
    pub(super) fn later(&mut self, over: Option<OverSheet>) -> Result<Work, String> {
        self.make_later(For::Copy, None, true, Some(over))
    }
    /// The same to be written in a folder: the links to other workbooks start from it. If the tracked
    /// changes could not be read again, it is made `without` them or it says so.
    pub(super) fn later_in(&mut self, to: For, folder: Option<&Path>, without: bool) -> Result<Work, String> {
        self.make_later(to, folder, without, None)
    }
    /// The CSV it came from with what there is now in its sheet.
    pub(super) fn csv_later(&mut self) -> Option<Work> {
        let (View::Sheet(v), Some(e)) = (&self.view, &self.editor) else { return None };
        let (e, l) = (e.fork()?, v.workbook.clone());
        Some(guarded(move || e.csv_bytes(&l).map(|b| (b, false)).ok_or("no hay nada que guardar".into())))
    }
    /// `copy`: it is to be recovered, with what is written over its sheet.
    fn make_later(&mut self, to: For, folder: Option<&Path>, without: bool, copy: Option<Option<OverSheet>>) -> Result<Work, String> {
        let folder = folder.and_then(|d| std::path::absolute(d).ok());
        match (&mut self.view, &mut self.editor) {
            (View::Sheet(v), Some(e)) => {
                if let Some(mut e) = e.fork() {
                    let mut l = v.workbook.clone();
                    l.active = v.idx;
                    // A copy takes what is being written in a shape too.
                    let open = v.writing.as_ref().filter(|w| w.changed()).map(|w| (w.sheet, w.object, w.member, w.body().clone(), w.links.clone(), w.plain()));
                    return Ok(guarded(move || {
                        // What cannot be put in it goes by its side, to be seen when it is recovered.
                        let mut left = None;
                        if let Some((i, k, member, body, links, said)) = open {
                            if e.put_text(&mut l, i, k, member, &body, &links).is_err() {
                                left = Some(said);
                            }
                        }
                        let over = copy.as_ref().and_then(|c| c.as_ref());
                        if let Some(o) = over.filter(|o| o.put(&mut e, &mut l).is_err()) {
                            left = Some(super::unaccepted::join(left, &o.text));
                        }
                        if let Some(d) = folder {
                            e.place_books(&mut l, &d);
                        }
                        let made = if copy.is_some() { e.into_copy(&mut l) } else if without { e.into_bytes_or_without(&mut l) } else { e.into_bytes(&l).map(|b| (b, false)) };
                        match left.filter(|_| copy.is_some()) {
                            Some(t) => made.map(|(b, without)| (super::unaccepted::put(b, &t), without)),
                            None => made,
                        }
                    }));
                }
            }
            (View::Word(v), _) => {
                if let Some(h) = v.held() {
                    return Ok(guarded(move || (if copy.is_some() { h.copy_bytes() } else if to == For::Copy { h.held_bytes() } else { h.bytes() }).map(|b| (b, false))));
                }
            }
            (View::Slides(v), _) => {
                v.sync_notes();
                if let Some(mut e) = v.editor.as_ref().and_then(|e| e.fork()) {
                    return Ok(guarded(move || (if copy.is_some() { e.copy_bytes() } else { e.bytes() }).map(|b| (b, false))));
                }
            }
            _ => {}
        }
        let b = match &mut self.view {
            View::Sheet(_) => self.bytes_or_without(without),
            View::Slides(v) if copy.is_some() => v.copy_bytes().map(|b| (b, false)),
            View::Word(v) if copy.is_some() => v.copy_bytes(false).map(|b| (b, false)),
            View::Slides(v) => v.bytes_while_typing().map(|b| (b, false)),
            View::Word(v) if to == For::Copy => v.held_bytes().map(|b| (b, false)),
            _ => self.bytes().map(|b| (b, false)),
        }?;
        Ok(Box::new(move || Ok(b)))
    }
}
