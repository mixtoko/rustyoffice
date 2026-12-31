//! Saving a big document without making whoever types wait: what there is to write is taken in a
//! moment and another thread makes the file. The document stays unsaved until it is in the disk, and
//! what is typed meanwhile is still unsaved then.
use super::later::For;
use super::*;
use encryption::modify::Modify;
use encryption::Password;
use std::sync::mpsc::{channel, Receiver};

type Wanted = Option<(Modify, Option<Password>)>;

/// The document as it was when it was taken.
pub(super) struct Moment {
    version: Option<u64>,
    props: Option<ooxml::properties::Properties>,
    /// The file as it was left, seen where it was written.
    pub written: Option<Stamp>,
}
impl Moment {
    fn of(p: &Tab) -> Moment {
        Moment { version: recover::version(p), props: p.props.as_ref().map(|x| x.0.clone()), written: None }
    }
    pub fn mark_saved(self, p: &mut Tab) {
        if let Some(x) = &mut p.props {
            x.1 &= self.props.as_ref() != Some(&x.0);
        }
        let Some(n) = self.version else { return };
        match (&mut p.view, &mut p.editor) {
            (View::Word(v), _) => v.mark_saved_at(n),
            (View::Slides(v), _) => _ = v.editor.as_mut().map(|e| e.mark_saved_at(n)),
            (_, Some(e)) => e.mark_saved_at(n),
            _ => {}
        }
    }
}
struct Written {
    stamp: Option<Stamp>,
    wanted: Wanted,
    lost: Vec<String>,
}
pub(super) struct Saving {
    result: Receiver<Result<Written, String>>,
    path: PathBuf,
    key: Option<crate::encrypted::Protection>,
    at: Moment,
    /// Nobody asked for it: if it fails, the bar says so and nothing is asked.
    alone: bool,
}

/// Puts it in the disk, if the file is still the one it `was`.
fn written(to: &Path, b: &[u8], was: Option<Stamp>, keep: super::file::Keep, wanted: Wanted, lost: Vec<String>) -> Result<Written, String> {
    if stamp(to) != was {
        return Err("Otro programa ha cambiado el archivo".into());
    }
    super::file::write_over(to, b, keep)?;
    Ok(Written { stamp: stamp(to), wanted, lost })
}

impl App {
    /// Saves the current tab in its own file in another thread, if it is big and nothing waits for
    /// it, over the file that `was` there: if it is another one by then, it is left alone. `false`: it
    /// has to be done here.
    pub(super) fn save_behind(&mut self, alone: bool, was: Option<Stamp>) -> bool {
        self.finish_saving();
        let files = &self.shared.files;
        let busy = files.copying || files.unasked || files.version.is_some() || files.lighter.is_some() || self.following != After::Nothing;
        // Without a store there is no window, and whoever is there waits for the file.
        if busy || self.common.recovery.storage.is_none() {
            return false;
        }
        let Some(p) = self.tabs.get(self.current) else { return false };
        let ext = p.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let csv = matches!(ext.as_str(), "csv" | "tsv" | "tab");
        let plain = ext == "rtf" || crate::formats::plain(&p.path).is_some();
        if plain || !p.is_big() || !p.is_modified() || p.path.as_os_str().is_empty() || crate::embedded::is_child(&p.path) || self.has_pending_password(p.id) {
            return false;
        }
        let path = p.path.clone();
        if self.signing_holds(&path) {
            return true;
        }
        if self.lock_refuses(&path) || !self.load_editing() {
            return true;
        }
        let (em, p) = (self.sender.clone(), &mut self.tabs[self.current]);
        // An error here is told by the usual way.
        let Ok(key) = crate::encrypted::for_save(None, p.password.as_ref(), &path) else { return false };
        let to = if crate::formats::translated(&path) || crate::formats::target_kind(&path, &path).is_some() { For::Copy } else { For::Others };
        let lost = match (&p.view, &p.editor) {
            // One that was recovered has to look at the file first.
            (_, Some(e)) if csv && !e.was_csv() => return false,
            (View::Sheet(v), Some(e)) if csv => e.csv_losses(&v.workbook).iter().filter(|x| !p.told.has(&path, x)).map(|t| crate::lang::tr(t).to_string()).collect(),
            _ => vec![],
        };
        let Some(work) = (if csv { p.csv_later() } else { p.later_in(to, path.parent(), alone).ok() }) else { return false };
        // What comes next is another step to undo, as after any saving.
        match (&mut p.view, &mut p.editor) {
            (View::Word(v), _) => v.close_group(),
            (View::Slides(v), _) => _ = v.editor.as_mut().map(|e| e.close_group()),
            _ => {}
        }
        let (at, mut wanted, props) = (Moment::of(p), p.modify.for_save(None), p.props.as_ref().map(|x| x.0.clone()));
        let (to, seal) = (path.clone(), key.clone());
        let behind = p.editor.as_ref().map(|e| e.cameras_behind());
        let keep = super::file::Keep::now(!(key.is_some() && p.password.is_none()), alone);
        let styled = matches!(&p.view, View::Slides(v) if v.editor.as_ref().is_some_and(|e| e.has_object_styles() && e.changed_object_styles()));
        let write = move || -> Result<Written, String> {
            let (ooxml, without) = work()?;
            if csv {
                return written(&to, &ooxml, was, keep, wanted, lost);
            }
            let (b, mut lost) = super::tools::properties::for_saving(&to, &to, props.as_ref(), ooxml)?;
            if without {
                lost.push(::spreadsheet::changes::LEFT_OUT.into());
            }
            if behind.is_some_and(|b| b()) {
                lost.push(::spreadsheet::cameras::BEHIND.into());
            }
            if styled && odf::kind(&b).is_none() {
                lost.push(::presentation::edit::STYLES_UNSEEN.into());
            }
            let b = super::modify::write(b, &mut wanted, &mut lost)?;
            let b = super::signing::strip(b)?;
            let b = crate::encrypted::seal(seal.as_ref(), b)?;
            written(&to, &b, was, keep, wanted, lost)
        };
        let (tx, result) = channel();
        let h = std::thread::Builder::new().name("guardar".into()).stack_size(16 << 20).spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(write)).unwrap_or_else(|_| Err("hay algo en el documento que no se puede guardar".into()));
            let _ = tx.send(r);
            em(Event::Saved);
            crate::platform::release_memory();
        });
        if h.is_err() {
            return false;
        }
        p.note = Some("Guardando…".into());
        p.saving = Some(Box::new(Saving { result, path, key, at, alone }));
        true
    }
    /// Waits for the files being written: before closing, before saving again and before anything
    /// that may look at them.
    pub(super) fn finish_saving(&mut self) {
        for i in 0..self.tabs.len() {
            // The workbook that has to know it is in another thread, and nothing is saved until it is back.
            if self.is_apart(self.tabs[i].id) {
                continue;
            }
            let Some(s) = self.tabs[i].saving.take() else { continue };
            let r = s.result.recv();
            self.saved_behind(i, *s, r.unwrap_or_else(|e| Err(e.to_string())));
        }
    }
    pub(super) fn receive_saved(&mut self) {
        for i in 0..self.tabs.len() {
            if self.is_apart(self.tabs[i].id) {
                continue;
            }
            let Some(r) = self.tabs[i].saving.as_ref().and_then(|s| s.result.try_recv().ok()) else { continue };
            if let Some(s) = self.tabs[i].saving.take() {
                self.saved_behind(i, *s, r);
            }
        }
    }
    fn saved_behind(&mut self, i: usize, mut s: Saving, r: Result<Written, String>) {
        match r {
            Ok(mut w) => {
                w.lost.retain(|t| !self.tabs[i].told.has(&s.path, t));
                self.shared.files.lost.clone_from(&w.lost);
                s.at.written = w.stamp;
                self.is_written(i, &s.path, "Guardado", &w.lost, s.key, w.wanted, Some(s.at));
            }
            Err(e) => {
                let prompt = self.prompt.take();
                let was = std::mem::replace(&mut self.shared.files.alone, s.alone);
                self.is_not_written(i, &s.path, &e, false);
                self.shared.files.alone = was;
                // What was being asked stays.
                if s.alone || prompt.is_some() {
                    self.prompt = prompt;
                }
                // Nobody has been asked: until it can be saved, there is a copy.
                if s.alone {
                    let told = self.tabs[i].note.clone();
                    self.copy_only(i);
                    self.tabs[i].note = told;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "save_behind_tests.rs"]
mod tests;
