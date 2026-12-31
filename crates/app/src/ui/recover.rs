//! Automatic recovery: every few minutes it copies what has not been saved and, on start-up
//! after an unexpected shutdown, offers to recover it.
//!
//! The timer is only armed when there are uncopied changes: at rest it does not wake the CPU. The copy
//! (turning the document into bytes) is made in the interface, but only when the user has not
//! touched anything for a while; writing it to disk happens in another thread.
use super::common::{Dialog, Op};
use super::dialog::{Content, Control, Dialog as Form};
use super::password::FIELD;
use super::*;
use crate::recovery::{Store, Orphan, Info};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// With nothing touched for this long, a copy can be made without getting in the way.
const IDLE: Duration = Duration::from_secs(2);
/// Someone may be in the middle of a sentence: while a text is being typed, a copy that takes
/// long waits for a pause this many times longer, up to a limit.
const PAUSE: u32 = 20;
const MAX_PAUSE: Duration = Duration::from_secs(20);
/// Marks the version of a tab copied while something was being typed in it, when what is due is
/// saving its file: that is done once it is finished.
const TYPING: u64 = 1 << 63;
/// Past this size a workbook is not read again to add the cell being typed to its copy: that
/// takes hundreds of MB for a single cell.
const MOST_READ_AGAIN: usize = 4 << 20;

/// The most that whoever could not save waits for the copy that is made then.
const AT_ONCE: Duration = Duration::from_secs(2);

/// How long the program waits for the last copies when it is told to end. Less than what
/// `platform::told_to_end` gives it.
const LAST_COPY: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(crate) struct Recovery {
    /// Without a store nothing is copied (tests, `--screenshot`, `--pdf`).
    /// All the windows of the program share it.
    pub storage: Option<Rc<RefCell<Store>>>,
    /// Copies of what a tab had before going back to what was saved: its new number and the old one.
    before: Vec<(u64, u64)>,
    /// Copied version of each tab.
    copied: HashMap<u64, u64>,
    armed: bool,
    /// The timer went off when it was not the time: as soon as it is, without the whole wait again.
    due: bool,
    /// The next drawing is because of the timer: nobody is using the application.
    woke: bool,
    /// Tabs whose key has been worked out for automatic saving.
    derived: HashSet<u64>,
    /// Copies with a password, waiting for it.
    locked: Vec<Orphan>,
    /// One was recovered to be saved elsewhere: Save As comes next.
    save_as: bool,
    /// It was told that the copies cannot be written.
    cannot: bool,
    /// Tabs of which it was told that their copy goes without the tracked changes.
    without_log: std::collections::HashSet<u64>,
    /// What was being written in a dialog when those recovered ended badly.
    pub(super) unaccepted: Option<String>,
    #[cfg(test)]
    pub autosave: Option<bool>,
    /// Last drawing: someone is using the application.
    pub activity: Option<Instant>,
    /// The same of each tab: when the program is told to end, the last ones go first.
    seen: HashMap<u64, Instant>,
    /// How long the last copy took to turn into bytes.
    pub last: Option<Duration>,
}

/// What is known here of the copy of a tab that goes to another window. The copy stays where it is.
pub(super) struct Carried {
    copied: Option<u64>,
    derived: bool,
    before: Vec<(u64, u64)>,
}
impl Recovery {
    pub(super) fn take(&mut self, id: u64) -> Carried {
        let (before, rest) = std::mem::take(&mut self.before).into_iter().partition(|x| x.0 == id);
        self.before = rest;
        Carried { copied: self.copied.remove(&id), derived: self.derived.remove(&id), before }
    }
    pub(super) fn put(&mut self, id: u64, c: Carried) {
        self.copied.extend(c.copied.map(|v| (id, v)));
        self.derived.extend(c.derived.then_some(id));
        self.before.extend(c.before);
    }
}

pub(super) fn version(p: &Tab) -> Option<u64> {
    match &p.view {
        View::Word(v) => v.version(),
        View::Sheet(_) => p.editor.as_ref().map(|e| e.version()),
        View::Slides(v) => v.editor.as_ref().map(|e| e.current_version()),
        _ => None,
    }
}
/// The cell being typed, if what it says is not what it had.
fn typed_cell(p: &Tab) -> Option<&super::sheet::CellEdit> {
    let (View::Sheet(v), Some(c)) = (&p.view, &p.cell) else { return None };
    let h = v.workbook.sheets.get(c.sheet)?;
    (super::arrays::edited(&v.workbook, h, c.pos.0, c.pos.1) != c.text(&v.workbook)).then_some(c)
}
/// The text being written in a shape of a sheet, if it is another.
fn written_shape(p: &Tab) -> Option<&crate::sheet_view::writing::Writing> {
    if let View::Sheet(v) = &p.view { v.writing.as_deref().filter(|w| w.changed()) } else { None }
}
/// A text of the document is open: a cell, a text box or the notes of a slide.
fn is_typing(p: &Tab) -> bool {
    p.is_open() || matches!(&p.view, View::Slides(v) if v.text.is_some() || v.notes_field.is_some())
}
/// The workbook of a copy with the cell that was being typed: what is not valid as a formula yet
/// goes as text. It is read again, away from the interface; as it was, and the text back, if it is
/// very large or anything fails.
fn with_cell(b: Vec<u8>, csv: bool, sheet: usize, pos: (u32, u32), text: String) -> (Vec<u8>, Option<String>) {
    if b.len() > MOST_READ_AGAIN {
        return (b, Some(text));
    }
    let typed = text.clone();
    let whole = Arc::new(b);
    let b = whole.clone();
    let put = move || -> Option<Vec<u8>> {
        use ::spreadsheet::edit::Editor;
        let (mut l, mut e) = if csv {
            (::spreadsheet::csv::read(::spreadsheet::csv::decode(b.to_vec()), String::new()), Editor::new(b.to_vec(), true).ok()?)
        } else {
            let mut q = ooxml::Package::from_shared(b.clone()).ok()?;
            (Workbook::from_package(&mut q, &mut |_| {}).ok()?, Editor::new(b.to_vec(), false).ok()?)
        };
        let h = l.sheets.get(sheet).filter(|h| !h.truncated)?;
        // What a formula of another cell gives is not written over.
        if super::arrays::filled(h, pos.0, pos.1) {
            return None;
        }
        if e.write(&mut l, sheet, vec![(pos.0, pos.1, text.clone())]).is_err() {
            e.write(&mut l, sheet, vec![(pos.0, pos.1, format!("'{text}"))]).ok()?;
        }
        e.bytes(&l).ok()
    };
    // Reading a workbook takes more stack than the thread of the copies has.
    let made = std::thread::Builder::new().name("celda".into()).stack_size(8 << 20).spawn(put).ok().and_then(|h| h.join().ok()).flatten();
    match made {
        Some(b) => (b, None),
        None => (Arc::try_unwrap(whole).unwrap_or_else(|b| b.to_vec()), Some(typed)),
    }
}
/// Extension of the copy: it says how to read it back.
pub(super) fn copy_ext(p: &Tab) -> String {
    if p.editor.as_ref().is_some_and(|e| e.is_csv()) && matches!(p.view, View::Sheet(_)) {
        return "csv".into();
    }
    let e = p.path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let e = match &p.view {
        View::Word(_) if matches!(e.as_str(), "docm" | "dotx" | "dotm") => &e,
        View::Word(_) => "docx",
        View::Sheet(_) if matches!(e.as_str(), "xlsm" | "xltx" | "xltm") => &e,
        View::Slides(v) if v.is_drawing() => "odg",
        View::Slides(_) if matches!(e.as_str(), "pptm" | "potx" | "potm" | "ppsx" | "ppsm") => &e,
        View::Slides(_) => "pptx",
        _ => "xlsx",
    };
    e.to_string()
}
/// «hoy a las 10:32», «ayer a las…» or «el 17-12-2026 a las…».
fn when_text(s: u64) -> String {
    let local = |s: u64| s as i64 + ooxml::local_utc_offset(s as i64);
    let (l, today) = (local(s), local(crate::recovery::now()));
    let time = format!("{:02}:{:02}", l.rem_euclid(86_400) / 3600, l.rem_euclid(3600) / 60);
    match today.div_euclid(86_400) - l.div_euclid(86_400) {
        0 => trf!("de hoy a las {}", time),
        1 => trf!("de ayer a las {}", time),
        _ => {
            let (a, m, d) = crate::templates::civil(l.div_euclid(86_400));
            trf!("del {}-{}-{} a las {}", d, m, a, time)
        }
    }
}

impl App {
    /// What would be lost now.
    fn would_be_lost(&self, p: &Tab) -> bool {
        p.is_modified() || typed_cell(p).is_some() || written_shape(p).is_some() || self.unaccepted(p.id).is_some() || self.written_in_place(p.id).is_some()
    }
    /// Turns on recovery copies and looks for those of a session that ended badly.
    pub fn start_recovery(&mut self) {
        if let Some(a) = Store::default_value() {
            self.start_recovery_with(a);
        }
    }
    pub(crate) fn start_recovery_with(&mut self, a: Store) {
        // Each component offers its own documents; a window without one, all of them.
        let own = match self.suite.component {
            crate::component::Component::Writer => Some(crate::templates::Kind::Writer),
            crate::component::Component::Calc => Some(crate::templates::Kind::Calc),
            crate::component::Component::Impress => Some(crate::templates::Kind::Impress),
            crate::component::Component::Office | crate::component::Component::Draw => None,
        };
        // A drawing's copy is its PPTX tagged `odg`: only RustyDraw and the launcher offer it.
        let drawing = self.suite.component == crate::component::Component::Draw;
        let kind = |e: &str| if e == "csv" { Some(crate::templates::Kind::Calc) } else { crate::templates::Kind::from_ext(e) };
        let h: Vec<Orphan> = a.orphans().into_iter().filter(|h| if drawing { h.info.ext == "odg" } else { own.is_none() || kind(&h.info.ext) == own }).collect();
        self.common.recovery.storage = Some(Rc::new(RefCell::new(a)));
        if !h.is_empty() {
            self.common.dialog = Some(Dialog::Recover(h));
        }
    }
    /// Needs a new copy, or removing the one it has.
    fn pending(&self, p: &Tab) -> bool {
        let r = &self.common.recovery;
        let Some(a) = &r.storage else { return false };
        if p.is_loading {
            return false;
        }
        if self.would_be_lost(p) {
            self.copy_version(p) != r.copied.get(&p.id).copied()
        } else {
            a.borrow().has(p.id)
        }
    }
    /// What would be lost if the program ended now, and when it was last in view.
    pub(crate) fn uncopied(&self) -> Vec<(Option<Instant>, u64)> {
        let seen = &self.common.recovery.seen;
        self.tabs.iter().filter(|p| self.pending(p) && self.would_be_lost(p)).map(|p| (seen.get(&p.id).copied(), p.id)).collect()
    }
    pub(crate) fn copy_now(&mut self, tab: u64) {
        if let Some(i) = self.tabs.iter().position(|p| p.id == tab) {
            self.copy_only(i);
        }
    }
    /// Which copy a tab needs: that of its version, or that of what is being typed over it.
    fn copy_version(&self, p: &Tab) -> Option<u64> {
        let v = version(p)?;
        let (cell, dialog, shape, over) = (typed_cell(p), self.unaccepted(p.id), written_shape(p), self.written_in_place(p.id));
        if cell.is_some() || dialog.is_some() || shape.is_some() || over.is_some() {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let h = &mut DefaultHasher::new();
            (v, cell.map(|c| (c.sheet, c.pos, &c.field.text)), dialog, shape.map(|w| (w.sheet, w.object, w.said())), over).hash(h);
            return Some(h.finish() | TYPING);
        }
        let waits = is_typing(p) && !p.path.as_os_str().is_empty() && self.autosaves();
        Some(if waits { v ^ TYPING } else { v })
    }
    /// After each drawing: whoever opens a file that is being edited here is to know.
    pub(super) fn watch_edited(&self) {
        if crate::IN_DESKTOP_SESSION.load(std::sync::atomic::Ordering::Relaxed) {
            self.say_edited();
        }
    }
    pub(super) fn say_edited(&self) {
        let written = |p: &&Tab| p.is_modified() && !p.path.as_os_str().is_empty() && !p.modify.locked && !crate::embedded::is_child(&p.path);
        for p in self.tabs.iter().filter(written) {
            crate::file_lock::edited(&p.path);
        }
    }
    /// After each drawing: if there are uncopied changes, arms the timer.
    pub(super) fn watch_recovery(&mut self) {
        self.tell_failed_copies();
        let r = &mut self.common.recovery;
        if r.storage.is_none() {
            return;
        }
        if !std::mem::take(&mut r.woke) {
            let now = Instant::now();
            r.activity = Some(now);
            if let Some(p) = self.tabs.get(self.current) {
                r.seen.insert(p.id, now);
            }
        }
        if r.armed {
            return;
        }
        if !self.tabs.iter().any(|p| self.pending(p)) {
            self.common.recovery.due = false;
            return;
        }
        if self.common.recovery.due {
            if !self.in_the_middle() {
                self.arm(IDLE);
            }
            return;
        }
        let a = crate::settings::current();
        let m = match a.minutes() {
            0 if !a.autosave() => return,
            0 => crate::settings::DEFAULT_MINUTES,
            m => m,
        };
        self.arm(Duration::from_secs(u64::from(m) * 60));
    }
    /// Whoever trusts the copies has to know that there are none. They are tried again.
    fn tell_failed_copies(&mut self) {
        let r = &mut self.common.recovery;
        let Some(a) = &r.storage else { return };
        let failed = a.borrow().failures();
        for crate::recovery::Failure { id, why, again } in failed {
            // There is one, but not with everything.
            if why == ::spreadsheet::changes::LEFT_OUT {
                if let Some(p) = self.tabs.iter_mut().find(|p| p.id == id).filter(|_| r.without_log.insert(id)) {
                    p.note = Some(trf!("Copia de recuperación: {}", crate::lang::message(&why)));
                }
                continue;
            }
            // What cannot be copied waits for the next change: never in a loop.
            if again {
                r.copied.remove(&id);
            }
            if let Some(p) = self.tabs.iter_mut().find(|p| p.id == id).filter(|_| !std::mem::replace(&mut r.cannot, true)) {
                p.note = Some(trf!("No se ha podido hacer la copia de recuperación: {}", crate::lang::message(&why)));
            }
        }
    }
    /// Whether the timer is running.
    #[cfg(test)]
    pub(super) fn is_copy_due(&self) -> bool {
        self.common.recovery.armed
    }
    fn arm(&mut self, wait: Duration) {
        // In the fuzzer the timer goes off when it is told to.
        if cfg!(all(feature = "typing", not(test))) {
            self.common.recovery.armed = true;
            return;
        }
        let em = self.sender.clone();
        let h = std::thread::Builder::new().name("reloj".into()).stack_size(64 << 10).spawn(move || {
            std::thread::sleep(wait);
            em(Event::Recover);
        });
        self.common.recovery.armed = h.is_ok();
    }
    /// The timer went off: copies (or saves) one document, and moves on to the next if there are more.
    pub(super) fn recovery_tick(&mut self) {
        self.common.recovery.armed = false;
        if self.common.recovery.storage.is_none() {
            return;
        }
        // The window draws after every event.
        (self.common.recovery.woke, self.common.recovery.due) = (true, true);
        // With the user in the middle of something, it waits for them to stop: that is drawn.
        if self.in_the_middle() {
            return;
        }
        let typing = self.tabs.get(self.current).is_some_and(|p| is_typing(p) || self.in_place.is_some() || self.unaccepted(p.id).is_some());
        let idle = self.common.recovery.last.filter(|_| typing).map_or(IDLE, |t| (t * PAUSE).clamp(IDLE, MAX_PAUSE));
        let still = self.common.recovery.activity.and_then(|t| idle.checked_sub(t.elapsed())).filter(|d| !d.is_zero());
        if let Some(d) = still {
            return self.arm(d);
        }
        self.common.recovery.due = false;
        let Some(i) = self.tabs.iter().position(|p| self.pending(p)) else { return };
        // It is being saved: what there is to copy is seen afterwards.
        if self.tabs[i].saving.is_some() || self.derive_first(i) {
            return;
        }
        self.copy_tab(i);
        if self.tabs.iter().any(|p| self.pending(p)) {
            // Whatever the user did in the meantime goes first in the queue.
            self.arm(Duration::ZERO);
        }
    }
    /// Automatic saving encrypts in this thread: the key of the password is worked out before,
    /// in another one, which comes back here. `true`: on its way.
    fn derive_first(&mut self, i: usize) -> bool {
        let p = &self.tabs[i];
        let Some(k) = p.password.as_ref().filter(|_| self.saves_itself(p)) else { return false };
        let ext = p.path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let odf = matches!(ext.as_str(), "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg");
        // Only once: if it did not work, saving says why.
        if k.is_ready(odf) || self.common.recovery.derived.contains(&p.id) {
            return false;
        }
        let (k, em) = (k.clone(), self.sender.clone());
        self.common.recovery.derived.insert(p.id);
        let h = std::thread::Builder::new().name("clave".into()).stack_size(1 << 20).spawn(move || {
            k.prepare(odf);
            em(Event::Recover);
        });
        self.common.recovery.armed = h.is_ok();
        h.is_ok()
    }
    #[cfg(feature = "typing")]
    pub(super) fn timer_set(&self) -> bool {
        self.common.recovery.armed
    }
    /// Something is half done with the mouse, or waits for an answer.
    fn in_the_middle(&self) -> bool {
        self.prompt.is_some() || self.menu.is_some() || self.dnd != Drag::No
    }
    fn autosaves(&self) -> bool {
        #[cfg(test)]
        if let Some(x) = self.common.recovery.autosave {
            return x;
        }
        crate::settings::autosave_enabled()
    }
    /// Its file is saved on its own, instead of making a copy.
    fn saves_itself(&self, p: &Tab) -> bool {
        // Saving closes what is being typed: meanwhile there is a copy.
        let named = !p.path.as_os_str().is_empty() && !is_typing(p) && matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_));
        // What would lose formulas, formats or pictures is saved when the user says so: a CSV, a text or a page.
        // An RTF, once it has been written from here; whether it loses anything is seen in `copy_tab`.
        let whole = || match (&p.view, &p.editor) {
            (View::Sheet(v), Some(e)) if matches!(crate::ui::class_when_opened(&p.path), crate::ui::Class::Csv) => e.csv_losses(&v.workbook).is_empty(),
            (View::Word(v), _) => match (crate::formats::plain(&p.path), v.document()) {
                (Some(f), Some(d)) => crate::formats::plain_losses(d, f, &p.path).is_empty(),
                _ => true,
            },
            _ => true,
        };
        let agreed = || !crate::formats::own_rtf(&p.path) || self.shared.files.own_rtf.contains(&p.id);
        named && p.is_modified() && self.unaccepted(p.id).is_none() && self.written_in_place(p.id).is_none() && self.autosaves() && stamp(&p.path) == p.stamp && !p.is_cut() && !crate::formats::read_only(&p.path) && agreed() && whole()
    }
    /// The RTF of a tab would lose something nobody has been told of.
    fn new_rtf_losses(&mut self, i: usize) -> bool {
        let path = self.tabs[i].path.clone();
        if !crate::formats::own_rtf(&path) {
            return false;
        }
        let before = std::mem::replace(&mut self.current, i);
        let lost = self.losses(&path);
        self.current = before;
        let new = lost.iter().any(|t| !self.tabs[i].told.has(&path, t));
        if new {
            self.shared.files.rtf = None;
        }
        new
    }
    fn copy_tab(&mut self, i: usize) {
        let p = &self.tabs[i];
        let id = p.id;
        if !self.would_be_lost(p) {
            return self.forget_copy(id);
        }
        let own = self.saves_itself(p) && !self.new_rtf_losses(i);
        let p = &self.tabs[i];
        if let Some(who) = own.then(|| crate::file_lock::holder(&p.path)).flatten() {
            // It may be a lock that nobody took away: known, it can be saved by hand.
            if !self.shared.files.waiting_told.contains(&id) {
                self.shared.files.waiting_told.push(id);
                self.tabs[i].note = Some(who.waiting());
            }
        } else if own {
            let (before, path) = (self.current, p.path.clone());
            self.current = i;
            // Nobody asked for it: if it fails, the bar says so and there is a copy. What was being asked stays.
            let prompt = self.prompt.take();
            if !self.save_behind(true, self.tabs[i].stamp) {
                self.shared.files.alone = true;
                self.write_to(path);
                self.shared.files.alone = false;
            }
            self.prompt = prompt;
            self.current = before;
            if self.tabs.get(i).is_some_and(|p| p.id == id && (p.saving.is_some() || !p.is_modified())) {
                return;
            }
        }
        self.copy_only(i);
    }
    /// The recovery copy, whether or not it could have been saved.
    pub(super) fn copy_only(&mut self, i: usize) {
        let id = self.tabs[i].id;
        let p = &mut self.tabs[i];
        // What was typed after the last drawing counts too.
        if let View::Slides(v) = &mut p.view {
            v.sync_notes();
        }
        let (v, dialog) = (self.copy_version(&self.tabs[i]), self.unaccepted(id));
        let over = self.written_over_sheet(id);
        // In a text or in a slide it is shown when it is recovered.
        let dialog = match self.written_in_place(id).filter(|_| over.is_none()) {
            Some(s) => Some(super::unaccepted::join(dialog, s)),
            None => dialog,
        };
        let p = &mut self.tabs[i];
        let t = Instant::now();
        let b = p.later(over);
        let cell = typed_cell(p).map(|c| (c.sheet, c.pos, if let View::Sheet(v) = &p.view { c.text(&v.workbook) } else { c.field.text.clone() }));
        let csv = p.editor.as_ref().is_some_and(|e| e.is_csv());
        self.common.recovery.last = Some(t.elapsed());
        let info = Info { path: p.path.clone(), title: p.title.clone(), ext: copy_ext(p), date: crate::recovery::now(), stamp: p.stamp, protected: p.password.as_ref().map(|k| k.whole) };
        let (restrict, password) = (p.modify.for_copy(), p.password.clone());
        // If it cannot, it waits for the next change: never in a loop.
        self.common.recovery.copied.insert(id, v.unwrap_or(0));
        match (b, &self.common.recovery.storage) {
            // Encrypted where it is written, like its document: never in the clear on disk.
            (Ok(b), Some(a)) => a.borrow_mut().save_with(id, info, Box::new(move || {
                let (b, without) = b()?;
                let (b, left) = match cell {
                    Some((sheet, pos, text)) => with_cell(b, csv, sheet, pos, text),
                    None => (b, None),
                };
                let b = match left.map(|t| super::unaccepted::join(dialog.clone(), &t)).or(dialog) {
                    Some(t) => super::unaccepted::put(b, &t),
                    None => b,
                };
                crate::encrypted::seal(password.as_ref(), restrict(b)).map(|b| Some((b, without)))
            })),
            (Err(e), _) => self.tabs[i].note = Some(trf!("No se ha podido hacer la copia de recuperación: {}", e)),
            _ => {}
        }
    }
    /// A copy that whoever could not save is told of. Whether it is in the disk, without waiting much for it.
    pub(super) fn copy_at_once(&mut self, i: usize) -> bool {
        let (id, ext) = (self.tabs[i].id, copy_ext(&self.tabs[i]));
        let Some(a) = self.common.recovery.storage.clone() else { return false };
        let copy = a.borrow().name(id, &ext);
        // One of before is not of what there is now, but it stays if there cannot be another.
        let was = stamp(&copy);
        self.copy_only(i);
        a.borrow_mut().wait(AT_ONCE);
        stamp(&copy).is_some_and(|s| Some(s) != was)
    }
    /// The document has been saved or closed: its copy is no longer needed.
    pub(super) fn forget_copy(&mut self, id: u64) {
        let r = &mut self.common.recovery;
        r.copied.remove(&id);
        r.derived.remove(&id);
        r.seen.remove(&id);
        let (gone, rest) = std::mem::take(&mut r.before).into_iter().partition(|x| x.0 == id);
        r.before = rest;
        let gone: Vec<(u64, u64)> = gone;
        if let Some(a) = &r.storage {
            let mut a = a.borrow_mut();
            a.delete(id);
            gone.iter().for_each(|x| a.delete(x.1));
        }
    }
    /// The tab is read again with another number: the copy of what it had goes away with its own.
    pub(super) fn inherit_copy(&mut self, old: u64, new: u64) {
        let r = &mut self.common.recovery;
        r.before.iter_mut().filter(|x| x.0 == old).for_each(|x| x.0 = new);
        r.before.push((new, old));
    }
    /// The program ends. With nothing unsaved in any window (`all`) no copy is left; otherwise
    /// only those of this one go, if it has nothing unsaved itself: the rest will be offered.
    pub(crate) fn finish_recovery(&mut self, all: bool) {
        // What was being recorded has not been asked about: there is a copy of it.
        let recorded = self.show.as_ref().map(|s| s.tab_id()).filter(|_| self.has_recorded());
        self.keep_recorded();
        if let Some(i) = recorded.and_then(|id| self.tabs.iter().position(|p| p.id == id)).filter(|_| self.common.recovery.storage.is_some()) {
            self.copy_only(i);
        }
        // What is being written gets to the disk, or leaves a copy.
        self.finish_saving();
        let Some(a) = self.common.recovery.storage.clone() else { return };
        if !all {
            // The others have theirs: see `window::end`.
            self.leave_apart_soon(LAST_COPY / 2);
            self.uncopied().into_iter().for_each(|(_, id)| self.copy_now(id));
            // What has just been saved is not to be offered.
            let saved: Vec<u64> = self.tabs.iter().filter(|p| !p.is_loading && !self.would_be_lost(p)).map(|p| p.id).collect();
            saved.into_iter().for_each(|id| self.forget_copy(id));
        }
        if all {
            a.borrow_mut().finalize();
            self.common.recovery.copied.clear();
        } else if !self.unsaved() {
            let ids: Vec<u64> = self.tabs.iter().map(|p| p.id).collect();
            ids.into_iter().for_each(|id| self.forget_copy(id));
        }
        if !all {
            a.borrow_mut().wait(LAST_COPY);
        }
    }

    pub(super) fn answer_recovery(&mut self, o: Op) -> Option<WindowCommand> {
        let Some(Dialog::Recover(v)) = &self.common.dialog else { return None };
        let every = v.clone();
        let (remove, order): (Vec<usize>, Option<WindowCommand>) = match o {
            Op::Recover(i) | Op::SaveIn(i) => {
                let h = every.get(i as usize)?;
                let another = matches!(o, Op::SaveIn(_));
                if h.info.protected.is_some() {
                    return self.recover_protected(vec![h.clone()], another);
                }
                match self.recover(h, another, None) {
                    Ok(()) => (vec![i as usize], if another { self.save_as() } else { None }),
                    Err(e) => {
                        self.notify(trf!("No se ha recuperado «{}»: {}", h.info.title, e));
                        // One that another window took is not here to be asked for again.
                        (if h.copy.exists() { vec![] } else { vec![i as usize] }, None)
                    }
                }
            }
            Op::Discard(i) => {
                let h = every.get(i as usize)?;
                if let Some(a) = &self.common.recovery.storage {
                    a.borrow().discard(h);
                }
                (vec![i as usize], None)
            }
            Op::RecoverAll => {
                let mut bad = vec![];
                let (locked, plain): (Vec<_>, Vec<_>) = every.iter().cloned().partition(|h| h.info.protected.is_some());
                for h in &plain {
                    if let Err(e) = self.recover(h, false, None) {
                        bad.push(format!("«{}»: {e}", h.info.title));
                    }
                }
                if !bad.is_empty() {
                    self.notify(trf!("No se ha recuperado {}", bad.join(", ")));
                }
                if !locked.is_empty() {
                    self.common.dialog = Some(Dialog::Recover(locked.clone()));
                    return self.recover_protected(locked, false);
                }
                ((0..every.len()).collect(), None)
            }
            Op::DiscardAll => {
                if let Some(a) = &self.common.recovery.storage {
                    every.iter().for_each(|h| a.borrow().discard(h));
                }
                ((0..every.len()).collect(), None)
            }
            _ => ((0..every.len()).collect(), None),
        };
        if let Some(Dialog::Recover(v)) = &mut self.common.dialog {
            let mut k = 0;
            v.retain(|_| {
                k += 1;
                !remove.contains(&(k - 1))
            });
            if v.is_empty() {
                self.common.dialog = None;
            }
        }
        self.show_unaccepted();
        order
    }
    /// Asks for the passwords of these copies, one after another. The list of copies steps
    /// aside meanwhile, and comes back with those left.
    fn recover_protected(&mut self, mut v: Vec<Orphan>, elsewhere: bool) -> Option<WindowCommand> {
        let Some(Dialog::Recover(rest)) = self.common.dialog.take() else { return None };
        let h = v.remove(0);
        self.common.recovery.locked = v;
        let left = rest.into_iter().filter(|x| *x != h).collect();
        self.ask_copy_password(h, elsewhere, left);
        None
    }
    fn ask_copy_password(&mut self, h: Orphan, elsewhere: bool, left: Vec<Orphan>) {
        self.open_free_dialog(Box::new(AskCopy { copy: Some(h), elsewhere, left }), vec![(FIELD, String::new())], FIELD);
        if let Some(d) = self.dialog.as_mut() {
            super::password::reserve(d);
        }
    }
    /// After recovering a copy with a password: Save As, or the next one that has one.
    pub(super) fn recover_next(&mut self) -> Option<WindowCommand> {
        if std::mem::take(&mut self.common.recovery.save_as) {
            return self.save_as();
        }
        if self.dialog.is_none() && !self.common.recovery.locked.is_empty() {
            let v = std::mem::take(&mut self.common.recovery.locked);
            return self.recover_protected(v, false);
        }
        self.show_unaccepted();
        None
    }
    /// Opens the copy as a document with unsaved changes, pointing at its original file
    /// (or untitled, to save it elsewhere).
    fn recover(&mut self, h: &Orphan, elsewhere: bool, opened: Option<(crate::encrypted::Protection, Vec<u8>)>) -> Result<(), String> {
        // Never twice the same file: open in another window, what is recovered is a new document.
        let elsewhere = elsewhere || self.in_another_window(&h.info.path);
        let (protection, b) = match opened {
            Some((k, b)) => (Some(k), b),
            None => (None, Store::read(h)?),
        };
        let modify = super::modify::State::recovered(&b);
        let (b, unaccepted) = super::unaccepted::take(b);
        // One that never had a file keeps its name, or takes the next number.
        let numbered = |t: &str| t.rsplit_once(' ').filter(|x| !x.1.is_empty() && x.1.bytes().all(|b| b.is_ascii_digit())).map(|x| x.0.to_string());
        let title = if h.info.path.as_os_str().is_empty() && !self.tabs.iter().any(|p| p.title == h.info.title) {
            h.info.title.clone()
        } else if let Some(base) = numbered(&h.info.title).filter(|_| h.info.path.as_os_str().is_empty()) {
            self.free_title(&base)
        } else if elsewhere || h.info.path.as_os_str().is_empty() {
            self.free_title(h.info.title.rsplit_once('.').map_or(h.info.title.as_str(), |x| x.0))
        } else {
            h.info.title.clone()
        };
        let id = self.tab_from_bytes(title, &h.info.ext, b)?;
        let i = self.tabs.iter().position(|p| p.id == id).ok_or("no se ha abierto")?;
        // From now on it belongs to this session: nobody else will offer it, and it stays protected until it is saved.
        let r = self.common.recovery.storage.as_ref().ok_or("sin carpeta de recuperación").and_then(|a| a.borrow_mut().adopt(h, id).map_err(|_| "otra ventana ya la ha recuperado"));
        if let Err(e) = r {
            self.close(i);
            return Err(e.into());
        }
        if let Some(t) = unaccepted {
            let r = &mut self.common.recovery;
            r.unaccepted = Some(super::unaccepted::join(r.unaccepted.take(), &t));
        }
        let p = &mut self.tabs[i];
        (p.modify, p.password) = (modify, protection);
        if !elsewhere && !h.info.path.as_os_str().is_empty() {
            p.path = h.info.path.clone();
            // It may be called what it is not, and then it is not written over.
            crate::misnamed::look(&p.path);
            if let View::Sheet(v) = &mut p.view {
                v.saved_as(crate::formats::measures_columns(&p.path));
            }
            // If the original changed after the copy, saving will ask before overwriting it.
            p.stamp = h.info.stamp;
            if let Some(k) = p.password.clone() {
                crate::encrypted::remember(&p.path, k.clone());
                // The copy has no room for all the properties of an OpenDocument file.
                if crate::formats::odf(&h.info.path).is_some() && crate::formats::read(&h.info.path).is_ok() {
                    self.password_read(i);
                }
                self.tabs[i].password.get_or_insert(k);
            }
        }
        let p = &mut self.tabs[i];
        match &mut p.view {
            View::Word(v) => v.unsaved(),
            View::Slides(v) => {
                if let Some(e) = &mut v.editor {
                    e.unsaved()
                }
            }
            _ => {
                if let Some(e) = &mut p.editor {
                    e.unsaved()
                }
            }
        }
        p.note = Some(trf!("Recuperado de la copia {}: revísalo y guárdalo", when_text(h.info.date)));
        let v = version(p).unwrap_or(0);
        self.common.recovery.copied.insert(id, v);
        Ok(())
    }

    pub(super) fn paint_recovery(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(Dialog::Recover(v)) = &self.common.dialog else { return };
        const ROW_H: f32 = 58.;
        let n = v.len();
        let fit = (((ah - 190.) / ROW_H).floor().max(1.) as usize).min(6);
        let rows: Vec<(String, String, String)> = v
            .iter()
            .take(fit)
            .map(|h| {
                let place = if h.info.path.as_os_str().is_empty() { "Documento nuevo, nunca guardado".to_string() } else { h.info.path.display().to_string() };
                (h.info.title.clone(), place, trf!("copia {}", when_text(h.info.date)))
            })
            .collect();
        let w = 700f32.min(aw - 16.);
        let height = 150. + rows.len() as f32 * ROW_H + if n > fit { 22. } else { 0. };
        let (x, y) = self.dialog_frame(o, aw, ah, w, height, "Recuperar documentos", t);
        let warning = trf!("{} no se cerró bien. Tenías estos cambios sin guardar:", self.suite.component.name());
        self.label(o, &warning, x + 20., y + 56., SIZE, t.muted, false);
        let bold = self.fonts.find("Carlito", true, false);
        for (i, (title, place, date)) in rows.iter().enumerate() {
            let y0 = y + 72. + i as f32 * ROW_H;
            o.push(Command::Rect { x: x + 12., y: y0 + ROW_H - 1., w: w - 24., h: 1. / self.e, color: t.line });
            let mut bx = x + w - 20.;
            for (s, a) in [("Descartar", Op::Discard(i as u16)), ("Guardar en…", Op::SaveIn(i as u16)), ("Recuperar", Op::Recover(i as u16))] {
                let bw = self.width(s, SIZE, false) + 28.;
                bx -= bw;
                access::named_of([bx, y0 + 14., bw, 30.], s, title);
                self.dialog_button(o, s, bx, y0 + 14., false, Action::Common(a), t);
                bx -= 6.;
            }
            let width = (bx - x - 30.).max(20.);
            let shape = self.fonts.shape_text(&bold, title);
            o.push(Command::Clip { x: x + 20., y: y0, w: width, h: ROW_H });
            o.push(Command::Text { x: x + 20., y: y0 + 20., size: SIZE, color: t.text, shape, rotation: 0. });
            o.push(Command::EndClip);
            self.clipped(o, place, x + 20., y0 + 34., width, 12.5, t.muted);
            self.clipped(o, date, x + 20., y0 + 49., width, 12.5, t.muted);
        }
        if n > fit {
            self.label(o, &trf!("y {} más: aparecerán al recuperar o descartar estos", n - fit), x + 20., y + 72. + fit as f32 * ROW_H + 10., 13., t.muted, false);
        }
        let yb = y + height - 46.;
        let mut bx = x + w - 20.;
        for (s, a, p) in [("Más tarde", Op::Later, false), ("Descartar todos", Op::DiscardAll, false), ("Recuperar todos", Op::RecoverAll, true)] {
            bx -= self.width(s, SIZE, false) + 28.;
            self.dialog_button(o, s, bx, yb, p, Action::Common(a), t);
            bx -= 8.;
        }
    }
}

/// The password of a recovery copy.
struct AskCopy {
    copy: Option<Orphan>,
    elsewhere: bool,
    /// The other copies, to go back to their list.
    left: Vec<Orphan>,
}
impl AskCopy {
    fn back(&mut self, app: &mut App) {
        if !self.left.is_empty() {
            app.common.dialog = Some(Dialog::Recover(std::mem::take(&mut self.left)));
        }
    }
}
impl Content for AskCopy {
    fn title(&self) -> String {
        trf!("Contraseña de «{}»", self.copy.as_ref().map_or("", |h| h.info.title.as_str()))
    }
    fn width(&self) -> f32 {
        440.
    }
    fn rows(&self, _: &Form) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Muted("La copia de recuperación está cifrada con la contraseña del documento.".into())],
            vec![Control::Label("Contraseña".into()), Control::Key { id: FIELD, width: 300. }],
        ]
    }
    fn button(&self) -> Option<&'static str> {
        Some("Recuperar")
    }
    fn accept(&mut self, app: &mut App, d: &mut Form) -> Result<(), String> {
        let pw = super::password::take(d, FIELD);
        if pw.as_str().is_empty() {
            return Err("Escribe la contraseña".into());
        }
        let Some(h) = &self.copy else { return Ok(()) };
        let k = crate::encrypted::Protection::new(pw, h.info.protected == Some(true));
        let b = crate::encrypted::open_copy(&Store::read(h)?, &k)?.ok_or(crate::encrypted::WRONG_TEXT)?;
        app.recover(h, self.elsewhere, Some((k, b)))?;
        self.back(app);
        app.common.recovery.save_as = self.elsewhere;
        (app.sender)(Event::RecoverNext);
        Ok(())
    }
    fn cancel(&mut self, app: &mut App, d: &mut Form) {
        super::password::wipe(d);
        self.left.extend(self.copy.take());
        app.common.recovery.locked.clear();
        self.back(app);
        (app.sender)(Event::RecoverNext);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn folder(n: &str) -> PathBuf {
        let d = testdir::shared_file(&format!("ui-recovery-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    fn tic(b: &mut Bench) {
        b.app.common.recovery.activity = None;
        b.app.handle_event(Event::Recover);
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(5));
    }
    fn copies(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn copies_only_changes_and_deletes_on_close() {
        let d = folder("cerrar");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.new_document();
        b.paint();
        // Without changes there is nothing to copy and no timer.
        assert!(!b.app.common.recovery.armed);
        tic(&mut b);
        // As the window does it: it draws after the timer.
        b.paint();
        assert!(copies(&d).is_empty());
        b.app.key(Key::Char('h'), Mods::default(), Some("hola"));
        b.paint();
        assert!(b.app.common.recovery.armed, "un cambio arma el reloj");
        // While the user is typing, it waits.
        b.app.handle_event(Event::Recover);
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(5));
        assert!(copies(&d).is_empty());
        tic(&mut b);
        let pid = b.app.common.recovery.storage.as_ref().unwrap().borrow().key;
        let id = b.app.tabs[0].id;
        assert_eq!(copies(&d), [format!("{pid}-{id}.docx"), format!("{pid}-{id}.info"), format!("sesion-{pid}")]);
        let before = std::fs::metadata(d.join(format!("{pid}-{id}.docx"))).unwrap().modified().unwrap();
        // With no more changes it is neither copied again nor armed.
        b.paint();
        assert!(!b.app.common.recovery.armed);
        assert!(b.app.common.recovery.last.is_some());
        // Closing without saving deletes it.
        b.app.request_close(0);
        b.app.make(Action::DontSave(After::Close));
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(5));
        assert!(copies(&d).is_empty(), "{:?}", copies(&d));
        let _ = before;
        std::fs::remove_dir_all(&d).ok();
    }

    /// As the window does it, drawing after every event: that is nobody using it, so the copy is
    /// made as soon as whoever was typing stops. With a question open nothing wakes up.
    #[test]
    fn copied_as_soon_as_typing_stops() {
        let d = folder("parar");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.new_document();
        b.app.key(Key::Char('h'), Mods::default(), Some("hola"));
        b.paint();
        let made = |b: &mut Bench| {
            b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(60));
            !copies(&d).is_empty()
        };
        b.app.request_close(0);
        assert!(b.app.prompt.is_some());
        b.app.handle_event(Event::Recover);
        b.paint();
        assert!(!b.app.common.recovery.armed && !made(&mut b));
        // Answered: now it is only a matter of a moment, though the timer goes off before it.
        b.app.make(Action::Cancelled);
        b.app.prompt = None;
        b.paint();
        assert!(b.app.common.recovery.armed);
        std::thread::sleep(IDLE / 2);
        b.app.handle_event(Event::Recover);
        b.paint();
        let times = (0..3).position(|_| {
            b.wait_for(|e| matches!(e, Event::Recover));
            b.paint();
            made(&mut b)
        });
        assert!(times.is_some() && !b.app.common.recovery.armed, "{times:?}");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn going_back_keeps_the_copy_until_it_is_saved() {
        let d = folder("volver");
        let t = testdir::TempDir::new("volver");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.new_document();
        b.app.save_to(b.app.tabs[0].id, t.join("a.docx"));
        b.paint();
        b.app.key(Key::Char('h'), Mods::default(), Some("hola"));
        b.paint();
        tic(&mut b);
        let copy = format!("{}-{}.docx", b.app.common.recovery.storage.as_ref().unwrap().borrow().key, b.app.tabs[0].id);
        assert!(copies(&d).contains(&copy));
        use crate::ui::shared::{files, Cmd};
        b.app.make(Action::Shared(Cmd::File(files::Op::Revert)));
        b.wait();
        tic(&mut b);
        assert!(!b.app.tabs[0].is_modified() && copies(&d).contains(&copy), "{:?}", copies(&d));
        b.app.save_to(b.app.tabs[0].id, t.join("a.docx"));
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(5));
        assert!(copies(&d).is_empty(), "{:?}", copies(&d));
        std::fs::remove_dir_all(&d).ok();
    }

    /// What a copy says once it is recovered, in another window.
    fn recovered(d: &Path) -> Bench {
        let mut c = Bench::new();
        let v = std::fs::read_dir(d).unwrap().flatten().find(|e| e.path().extension().is_some_and(|x| x == "info")).unwrap().path();
        let info = std::fs::read_to_string(&v).unwrap();
        let ext = info.lines().find_map(|l| l.strip_prefix("ext=")).unwrap().trim().to_string();
        let b = std::fs::read(v.with_extension(&ext)).unwrap();
        c.app.tab_from_bytes("copia".into(), &ext, b).unwrap();
        c.wait();
        c
    }
    fn notes(b: &mut Bench) -> String {
        b.app.slides().unwrap().notes_of(0)
    }

    #[test]
    fn slides_are_copied_while_they_are_typed() {
        for in_notes in [false, true] {
            let d = folder(if in_notes { "notas" } else { "cuadro" });
            let mut b = Bench::new();
            b.app.start_recovery_with(Store::new(d.clone()));
            b.app.new_presentation();
            b.app.prepare_slides().unwrap();
            b.paint();
            let v = b.app.slides().unwrap();
            let f = v.shapes().iter().find(|f| f.text.is_some()).unwrap().clone();
            let at = if in_notes {
                let n = v.position.notes;
                (n[0] + 30., n[1] + 20.)
            } else {
                v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.))
            };
            b.click(at.0, at.1);
            let text = |b: &mut Bench| if in_notes { notes(b) } else { b.app.slides().unwrap().editor.as_mut().unwrap().outline(0).title.unwrap_or_default() };
            let write = |b: &mut Bench, s: &str| {
                for c in s.chars() {
                    b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
                    b.paint();
                }
            };
            write(&mut b, "una");
            tic(&mut b);
            write(&mut b, " frase");
            // All that was typed is still undone at once.
            b.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
            b.paint();
            assert_eq!(text(&mut b), "");
            write(&mut b, "una frase");
            b.app.key(Key::Left, Mods { shift: true, ..Default::default() }, None);
            b.app.compose("ñ".into(), None);
            let seen = |b: &mut Bench| {
                let v = b.app.slides().unwrap();
                (v.text.as_ref().map(|t| (t.shape, t.cur, t.anchor)), v.notes_field.as_ref().map(|c| (c.cur, c.anchor, c.text.clone())), v.editor.as_ref().unwrap().undo_steps())
            };
            let before = seen(&mut b);
            assert!(before.0.is_some() != in_notes && before.1.is_some() == in_notes);
            tic(&mut b);
            assert_eq!(seen(&mut b), before, "as if nothing had happened");
            assert_eq!(text(&mut recovered(&d)), "una frase");
            // Not again without changes, and again with them.
            b.paint();
            assert!(!b.app.tabs.iter().any(|p| b.app.pending(p)));
            b.app.compose(String::new(), None);
            b.app.key(Key::Right, Mods::default(), None);
            write(&mut b, " más");
            assert_eq!(text(&mut b), "una frase más");
            tic(&mut b);
            assert_eq!(text(&mut recovered(&d)), "una frase más");
            std::fs::remove_dir_all(&d).ok();
        }
    }
    /// An RTF saves itself once it has been saved by hand, and while it loses nothing new.
    #[test]
    fn an_rtf_is_not_written_over_by_itself_until_it_is_agreed() {
        let d = folder("auto-rtf");
        let t = testdir::TempDir::new("auto-rtf");
        let p = t.join("a.rtf");
        std::fs::write(&p, r"{\rtf1\ansi hola\par}").unwrap();
        let before = std::fs::read(&p).unwrap();
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.common.recovery.autosave = Some(true);
        b.app.open(p.clone());
        b.wait();
        let typed = |b: &mut Bench| {
            b.app.key(Key::Char('x'), Mods::default(), Some("x"));
            b.paint();
            tic(b);
        };
        typed(&mut b);
        assert!(b.app.tabs[0].is_modified() && !copies(&d).is_empty());
        assert!(std::fs::read(&p).unwrap() == before);
        b.action(Action::Save);
        assert!(!b.app.tabs[0].is_modified() && std::fs::read_to_string(&p).unwrap().contains("xhola"));
        typed(&mut b);
        assert!(!b.app.tabs[0].is_modified() && std::fs::read_to_string(&p).unwrap().contains("xxhola"));
        // Something that does not go in it: it waits to be told.
        let section = document::NamedSection { name: "Anexo".into(), ..Default::default() };
        b.app.edit_word(|e, sel| e.insert_named_section(sel, &section));
        typed(&mut b);
        assert!(b.app.tabs[0].is_modified() && !std::fs::read_to_string(&p).unwrap().contains("xxxhola"));
        std::fs::remove_dir_all(&d).ok();
    }
    /// A text saves itself while it is only text: what does not fit in it is not thrown away without a word.
    #[test]
    fn a_text_with_more_than_text_does_not_save_itself() {
        let d = folder("auto-txt");
        let t = testdir::TempDir::new("auto-txt");
        let p = t.join("a.txt");
        std::fs::write(&p, "hola\n").unwrap();
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.common.recovery.autosave = Some(true);
        b.app.open(p.clone());
        b.wait();
        let typed = |b: &mut Bench| {
            b.app.key(Key::Char('x'), Mods::default(), Some("x"));
            b.paint();
            tic(b);
        };
        typed(&mut b);
        assert!(!b.app.tabs[0].is_modified() && std::fs::read_to_string(&p).unwrap() == "xhola\n");
        b.app.make(Action::Bold);
        typed(&mut b);
        assert!(b.app.tabs[0].is_modified() && !copies(&d).is_empty() && std::fs::read_to_string(&p).unwrap() == "xhola\n");
        std::fs::remove_dir_all(&d).ok();
    }
    #[cfg(unix)]
    #[test]
    fn a_new_workbook_recovered_keeps_its_name() {
        let d = folder("nombre");
        let mut former = Store::with_pid(d.clone(), dead(), 1);
        for (id, title) in [(1, "Libro 3"), (2, "Libro 3")] {
            let b = crate::formats::blank(odf::Kind::Sheet).unwrap();
            former.save(id, Info { path: PathBuf::new(), title: title.into(), ext: "xlsx".into(), date: crate::recovery::now(), stamp: None, protected: None }, b);
        }
        former.wait(Duration::from_secs(5));
        drop(former);
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.paint();
        b.action(Action::Common(Op::RecoverAll));
        let mut v: Vec<_> = b.app.tabs.iter().map(|p| p.title.clone()).collect();
        v.sort();
        assert_eq!(v, ["Libro 1", "Libro 3"]);
        std::fs::remove_dir_all(&d).ok();
    }
    /// A file that LibreOffice has open, or had: it does not save itself, and says so once.
    #[test]
    fn a_locked_file_that_does_not_save_itself_is_told() {
        let d = folder("auto-lock");
        let t = testdir::TempDir::new("auto-lock");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.common.recovery.autosave = Some(true);
        b.app.new_document();
        let p = t.join("a.odt");
        b.app.save_to(b.app.tabs[0].id, p.clone());
        std::fs::write(t.join(".~lock.a.odt#"), ",ana,pc1,,;").unwrap();
        let before = std::fs::read(&p).unwrap();
        for told in [true, false] {
            b.app.key(Key::Char('x'), Mods::default(), Some("x"));
            b.paint();
            b.app.tabs[0].note = None;
            tic(&mut b);
            assert_eq!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("no se guarda solo")), told, "{:?}", b.app.tabs[0].note);
            assert!(b.app.tabs[0].is_modified() && std::fs::read(&p).unwrap() == before);
        }
        assert!(!copies(&d).is_empty());
        std::fs::remove_file(t.join(".~lock.a.odt#")).unwrap();
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        b.paint();
        // What was being asked is still there after saving.
        b.app.ask_save(Action::DontSave(After::Close), Action::SaveThen(After::Close));
        let i = b.app.current;
        b.app.copy_tab(i);
        assert!(!b.app.tabs[0].is_modified() && b.app.prompt.is_some());
        std::fs::remove_dir_all(&d).ok();
    }
    /// With automatic saving, its file waits for the text box to be closed, and a copy is made.
    #[test]
    fn saving_by_itself_does_not_close_a_text_box() {
        let d = folder("auto-cuadro");
        let t = testdir::TempDir::new("auto-cuadro");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.common.recovery.autosave = Some(true);
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.app.save_to(b.app.tabs[0].id, t.join("a.pptx"));
        b.paint();
        let n = b.app.slides().unwrap().position.notes;
        b.click(n[0] + 30., n[1] + 20.);
        b.app.key(Key::Char('h'), Mods::default(), Some("hola"));
        b.paint();
        tic(&mut b);
        assert!(b.app.slides().unwrap().notes_field.is_some() && b.app.tabs[0].is_modified());
        assert_eq!(notes(&mut recovered(&d)), "hola");
        b.key(Key::Esc, false);
        b.paint();
        assert!(b.app.slides().unwrap().notes_field.is_none());
        tic(&mut b);
        assert!(!b.app.tabs[0].is_modified());
        assert_eq!(presentation::edit::Editor::new(std::fs::read(t.join("a.pptx")).unwrap()).unwrap().notes(0), "hola");
        std::fs::remove_dir_all(&d).ok();
    }
    #[test]
    fn a_very_large_workbook_is_not_read_again() {
        let first = |b: Vec<u8>| b.split(|c| *c == b'\n').next().unwrap().to_vec();
        let of = |rows: usize| "uno;dos\n".repeat(rows).into_bytes();
        assert_eq!(first(with_cell(of(10), true, 0, (0, 0), "tres".into()).0), b"tres;dos");
        let b = of(MOST_READ_AGAIN / 8 + 1);
        assert_eq!(with_cell(b.clone(), true, 0, (0, 0), "tres".into()), (b, Some("tres".into())));
    }
    #[test]
    fn a_cell_is_copied_while_it_is_typed() {
        let cell = |b: &mut Bench, f: u32| {
            let v = b.app.sheet_view().unwrap();
            let h = v.workbook.sheets[0].clone();
            super::super::arrays::edited(&v.workbook, &h, f, 0)
        };
        let d = folder("celda");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.new_workbook();
        b.paint();
        // Nothing else has changed in the workbook. A formula half way is kept as it is.
        for text in ["una nota larga", "=SUMA(B1;", "=1+*("] {
            b.app.start_cell(Some(text));
            b.paint();
            assert!(b.app.common.recovery.armed);
            tic(&mut b);
            let c = b.app.tabs[0].cell.as_ref().unwrap();
            assert!(c.field.text == text && !b.app.tabs[0].is_modified() && !b.app.pending(&b.app.tabs[0]));
            let got = cell(&mut recovered(&d), 0);
            assert!(got.trim_start_matches('\'').starts_with(text), "{got}");
        }
        // Given up, there is nothing to recover.
        b.app.cancel_cell();
        tic(&mut b);
        assert!(copies(&d).is_empty(), "{:?}", copies(&d));
        // A CSV too, with what it had.
        let f = d.join("x.csv");
        std::fs::write(&f, "uno;dos\n1;2\n").unwrap();
        b.app.open(f.clone());
        b.wait();
        b.app.start_cell(Some("tres"));
        b.paint();
        tic(&mut b);
        std::fs::remove_file(&f).unwrap();
        let mut c = recovered(&d);
        assert_eq!((cell(&mut c, 0), cell(&mut c, 1)), ("tres".into(), "1".into()));
        std::fs::remove_dir_all(&d).ok();
    }
    /// The title of a chart and a note in view, that are written where they are seen.
    #[test]
    fn what_is_written_in_its_place_is_copied() {
        let d = folder("in-place");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.new_workbook();
        b.app.paste("a\t1\nb\t2\n");
        b.app.edit(|e, v| {
            let k = e.insert_chart(&mut v.workbook, 0, ::spreadsheet::Range::read("A1:B2").unwrap(), 0)?;
            let mut g = v.workbook.refreshed_chart(v.workbook.sheets[0].chart(k).unwrap(), 0);
            g.title = Some("Head".into());
            e.set_chart(&mut v.workbook, 0, k, &g)?;
            e.set_comment(&mut v.workbook, 0, (30, 2), Some("one".into()))?;
            e.show_comment(&mut v.workbook, 0, (30, 2), true)
        })
        .unwrap();
        let type_in = |b: &mut Bench, s: &str| s.chars().for_each(|c| _ = b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string())));
        b.paint();
        tic(&mut b);
        assert!(b.app.write_note(0, (30, 2), None));
        // Nothing yet: there is no other copy.
        assert!(!b.app.pending(&b.app.tabs[0]));
        type_in(&mut b, " two");
        assert!(b.app.pending(&b.app.tabs[0]));
        tic(&mut b);
        assert!(b.app.in_place.is_some() && !b.app.pending(&b.app.tabs[0]));
        let mut c = recovered(&d);
        assert_eq!(c.app.sheet_view().unwrap().workbook.sheets[0].comments.get(&(30, 2)).map(|s| &**s), Some("one two"));
        b.app.key(Key::Esc, Mods::default(), None);
        b.app.sheet_view().unwrap().selected = Some(0);
        b.paint();
        // The title, which is near the top.
        let r = b.app.sheet_view().unwrap().chart_box(::spreadsheet::ChartAt { object: 0, member: None }).unwrap().0;
        let place = super::super::dialog::ChartPlace::Sheet { sheet: 0, object: 0, member: None };
        assert!((0..40).any(|y| b.app.write_title_at(place, (r[0] + r[2] / 2., r[1] + y as f32))));
        type_in(&mut b, "er");
        tic(&mut b);
        let mut c = recovered(&d);
        let l = &c.app.sheet_view().unwrap().workbook;
        assert_eq!(l.sheets[0].chart(::spreadsheet::ChartAt { object: 0, member: None }).unwrap().title.as_deref(), Some("Header"));
        // In a text document it goes by its side, to be seen when it is recovered.
        b.app.key(Key::Esc, Mods::default(), None);
        b.app.make(Action::NewDocument);
        b.paint();
        b.app.make(Action::Dialog(super::super::dialog::Act::Open(super::super::dialog::Open::NewChart)));
        b.app.dialog_action(super::super::dialog::Act::Accept);
        b.paint();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let r = v.to_screen(0, v.pages[0].objects[0].bbox);
        b.click(r[0] + r[2] / 2., r[1] + 60.);
        let place = b.app.chart_place().unwrap();
        let mut g = b.app.chart_of(place).unwrap();
        g.title = Some("Head".into());
        assert!(b.app.put_chart(place, &g, None));
        b.paint();
        assert!((0..40).any(|y| b.app.write_title_at(place, (r[0] + r[2] / 2., r[1] + y as f32))));
        type_in(&mut b, "er");
        let i = b.app.current;
        b.app.copy_only(i);
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(5));
        let copy = std::fs::read_dir(&d).unwrap().flatten().find(|e| e.path().extension().is_some_and(|x| x == "docx")).unwrap().path();
        assert_eq!(super::super::unaccepted::take(std::fs::read(copy).unwrap()).1.as_deref(), Some("Header"));
        std::fs::remove_dir_all(&d).ok();
    }
    #[test]
    fn save_deletes_copy_and_quit_leaves_nothing() {
        let d = folder("guardar");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.new_workbook();
        b.app.new_document();
        b.app.key(Key::Char('a'), Mods::default(), Some("a"));
        b.app.choose(0);
        b.app.key(Key::Char('7'), Mods::default(), Some("7"));
        b.app.key(Key::Enter, Mods::default(), None);
        b.paint();
        tic(&mut b);
        tic(&mut b);
        assert_eq!(copies(&d).len(), 5, "{:?}", copies(&d));
        // Saving the sheet removes its copy.
        let f = d.join("libro.xlsx");
        let id = b.app.tabs[0].id;
        b.app.save_to(id, f.clone());
        assert!(!b.app.tabs[0].is_modified());
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(5));
        assert_eq!(copies(&d).len(), 4, "{:?}", copies(&d));
        // Quitting with the document discarded leaves nothing from the session.
        b.app.choose(1);
        b.app.make(Action::DontSave(After::Quit));
        assert_eq!(b.app.quit(), Some(WindowCommand::Quit));
        crate::window::Screen::finish(&mut b.app, true);
        assert_eq!(copies(&d), ["libro.xlsx"]);
        std::fs::remove_dir_all(&d).ok();
    }

    fn dirty(b: &mut Bench, text: &str) -> u64 {
        b.app.new_document();
        b.paint();
        b.app.key(Key::Char('h'), Mods::default(), Some(text));
        tic(b);
        b.app.tabs.last().unwrap().id
    }
    /// PID of a process that has ended.
    #[cfg(unix)]
    fn dead() -> u32 {
        let mut h = std::process::Command::new("true").spawn().unwrap();
        h.wait().unwrap();
        h.id()
    }
    /// Closing a window leaves alone the copies of the others, which are offered if the program
    /// is killed next.
    #[cfg(unix)]
    #[test]
    fn a_window_closes_and_the_program_is_killed() {
        let d = folder("dos-ventanas");
        let mut a = Bench::new();
        a.app.start_recovery_with(Store::with_pid(d.clone(), dead(), 1));
        let mut b = a.beside();
        let (one, two) = (dirty(&mut a, "uno"), dirty(&mut b, "dos"));
        assert_ne!(one, two, "each tab of the program has its own number");
        assert_eq!(copies(&d).len(), 5, "{:?}", copies(&d));
        // Another process of the same program is open, and it comes and goes.
        let mut other = Bench::new();
        other.app.start_recovery_with(Store::with_pid(d.clone(), std::process::id(), 0));
        dirty(&mut other, "tres");
        crate::window::Screen::finish(&mut other.app, true);
        assert_eq!(copies(&d).len(), 5, "{:?}", copies(&d));
        // The first one closes without saving; whatever it still had goes, and nothing else.
        assert_eq!(a.app.start_closing(), None);
        assert_eq!(a.app.reply(Action::DontSave(After::Window)), Some(WindowCommand::CloseWindow));
        crate::window::Screen::close_down(&mut a.app);
        drop(a);
        // The copies are removed in their own thread.
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(3));
        assert_eq!(copies(&d).len(), 3, "{:?}", copies(&d));
        // Killed: nobody tidies up.
        std::mem::forget(b);
        let v = Store::new(d.clone()).orphans();
        assert_eq!(v.len(), 1);
        assert!(v[0].copy.to_string_lossy().ends_with(&format!("-{two}.docx")), "{v:?}");
        std::fs::remove_dir_all(&d).ok();
    }
    /// What is recovered of a file that is open in another window is a new document.
    #[cfg(unix)]
    #[test]
    fn recovered_beside_its_file() {
        let d = folder("al-lado");
        let mut a = Bench::new();
        a.app.start_recovery_with(Store::with_pid(d.clone(), dead(), 1));
        dirty(&mut a, "uno");
        let f = d.join("carta.docx");
        a.app.save_to(a.app.tabs[0].id, f.clone());
        a.app.key(Key::Char('h'), Mods::default(), Some(" dos"));
        a.paint();
        tic(&mut a);
        std::mem::forget(a);
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        let mut c = b.beside();
        c.app.open(f.clone());
        c.wait();
        c.app.publish();
        b.app.answer_recovery(Op::RecoverAll);
        b.wait();
        assert!(b.app.tabs.len() == 1 && b.app.tabs[0].path.as_os_str().is_empty() && b.app.tabs[0].is_modified());
        assert_eq!(c.app.tabs[0].path, f);
        std::fs::remove_dir_all(&d).ok();
    }
    /// A tab that goes to another window keeps its copy all the way, whether the program is
    /// killed halfway or after closing the window it was in.
    #[cfg(unix)]
    #[test]
    fn killed_while_a_tab_moves() {
        for arrives in [false, true] {
            let d = folder(if arrives { "movida" } else { "a-medias" });
            let mut a = Bench::new();
            a.app.start_recovery_with(Store::with_pid(d.clone(), dead(), 1));
            let mut b = a.beside();
            let (one, two) = (dirty(&mut a, "uno"), dirty(&mut b, "dos"));
            let m = a.app.take_tab().expect("nothing is under way");
            if arrives {
                assert!(b.app.receive_tab(m).is_ok());
                crate::window::Screen::close_down(&mut a.app);
                // What is typed next is copied from there, over the same copy.
                b.paint();
                b.app.key(Key::Char('h'), Mods::default(), Some(" y más"));
                tic(&mut b);
            } else {
                std::mem::forget(m);
            }
            std::mem::forget((a, b));
            let v = Store::new(d.clone()).orphans();
            let mut got: Vec<String> = v.iter().map(|h| h.copy.file_name().unwrap().to_string_lossy().into_owned()).collect();
            got.sort();
            assert!(got.len() == 2 && got[0].ends_with(&format!("-{one}.docx")) && got[1].ends_with(&format!("-{two}.docx")), "{got:?}");
            if arrives {
                let mut c = Bench::new();
                c.app.start_recovery_with(Store::new(d.clone()));
                c.app.common.dialog = None;
                let h = v.into_iter().find(|h| h.copy.to_string_lossy().ends_with(&format!("-{one}.docx"))).unwrap();
                c.app.recover(&h, false, None).unwrap();
                c.wait();
                let f = d.join("vuelta.docx");
                c.app.save_to(c.app.tabs[0].id, f.clone());
                let t = String::from_utf8(ooxml::Package::open(&f).unwrap().part("word/document.xml").unwrap()).unwrap();
                assert!(t.contains("uno y más"), "{t}");
            }
            std::fs::remove_dir_all(&d).ok();
        }
    }
    /// The end of the program: with something unsaved somewhere (a Mac that shuts down), that is
    /// kept; with nothing, everything goes.
    #[test]
    fn the_end_with_two_windows() {
        let d = folder("fin");
        let mut a = Bench::new();
        a.app.start_recovery_with(Store::new(d.clone()));
        let mut b = a.beside();
        let (_, two) = (dirty(&mut a, "uno"), dirty(&mut b, "dos"));
        // Saved, with its copy not yet removed.
        let f = d.join("uno.docx");
        a.app.save_to(a.app.tabs[0].id, f.clone());
        assert!(!a.app.unsaved() && b.app.unsaved());
        crate::window::end([&mut a.app, &mut b.app].into_iter(), false);
        let pid = a.app.common.recovery.storage.as_ref().unwrap().borrow().key;
        assert_eq!(copies(&d), [format!("{pid}-{two}.docx"), format!("{pid}-{two}.info"), format!("sesion-{pid}"), "uno.docx".into()]);
        crate::window::end([&mut a.app, &mut b.app].into_iter(), false);
        assert_eq!(copies(&d), ["uno.docx"]);
        std::fs::remove_dir_all(&d).ok();
    }

    /// One of the programs of `the_same_number_in_two_sandboxes`: `SANDBOX_ROLE` says what it does.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "it is started by another test"]
    fn in_a_sandbox() {
        let (Ok(role), Some(d)) = (std::env::var("SANDBOX_ROLE"), std::env::var_os("SANDBOX_DIR").map(PathBuf::from)) else { return };
        let (what, name) = role.split_once(':').unwrap();
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.join("copies")));
        let mut said = vec![];
        if what == "recovers" {
            b.app.answer_recovery(Op::RecoverAll);
            b.wait();
            said.extend(b.app.tabs.iter().filter_map(|p| if let View::Word(v) = &p.view { v.document() } else { None }).map(|d| String::from_utf8(document::plain::from_document(d, document::plain::Format::Text, None, "").0).unwrap().trim().to_string()));
            said.sort();
        } else {
            dirty(&mut b, name);
        }
        let to = d.join(name);
        std::fs::write(to.with_extension("tmp"), format!("{} {}", std::process::id(), said.join(","))).unwrap();
        std::fs::rename(to.with_extension("tmp"), &to).unwrap();
        if what == "stays" {
            std::thread::sleep(Duration::from_secs(120));
        }
        // It ends asking everybody: nothing of its own is left.
        crate::window::Screen::finish(&mut b.app, true);
    }
    /// Each sandbox counts its processes from one: two programs that are open, or one after another, have the
    /// same number and the same folder.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_same_number_in_two_sandboxes() {
        use std::process::{Command, Stdio};
        const WAYS: [&[&str]; 2] = [&["bwrap", "--dev-bind", "/", "/", "--unshare-user", "--unshare-pid", "--proc", "/proc", "--die-with-parent"], &["unshare", "--user", "--map-current-user", "--pid", "--fork", "--mount-proc", "--kill-child=SIGKILL"]];
        let quiet = |v: &[&str]| {
            let mut c = Command::new(v[0]);
            c.args(&v[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            c
        };
        let Some(way) = WAYS.into_iter().find(|v| quiet(v).arg("true").status().is_ok_and(|s| s.success())) else {
            eprintln!("there are no sandboxes here");
            return;
        };
        let d = folder("sandboxes");
        std::fs::create_dir_all(&d).unwrap();
        let start = |role: &str| quiet(way).arg(std::env::current_exe().unwrap()).args(["--ignored", "--exact", "ui::recover::tests::in_a_sandbox"]).env("SANDBOX_ROLE", role).env("SANDBOX_DIR", &d).spawn().unwrap();
        let said = |name: &str| {
            let t = Instant::now();
            loop {
                if let Ok(s) = std::fs::read_to_string(d.join(name)) {
                    return s.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).unwrap();
                }
                assert!(t.elapsed() < Duration::from_secs(60), "{name} does nothing");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let (mut one, mut two) = (start("stays:one"), start("stays:two"));
        let same = said("one").0;
        assert_eq!(said("two").0, same, "they have the same number");
        // Both are alive: nothing is offered. Another that comes and goes takes nothing with it.
        assert!(start("recovers:first").wait().unwrap().success());
        assert_eq!(said("first"), (same.clone(), String::new()));
        assert!(start("leaves:three").wait().unwrap().success());
        // One is killed: its copy is offered, and not that of the other.
        one.kill().unwrap();
        one.wait().unwrap();
        let since = Instant::now();
        for n in 0.. {
            // What was inside the sandbox may take a moment to end.
            let name = format!("second{n}");
            assert!(start(&format!("recovers:{name}")).wait().unwrap().success());
            let (pid, got) = said(&name);
            assert_eq!(pid, same);
            if got == "one" {
                break;
            }
            assert!(got.is_empty() && since.elapsed() < Duration::from_secs(60), "{got}");
        }
        assert_eq!(copies(&d.join("copies")).len(), 3, "that of the other is there: {:?}", copies(&d.join("copies")));
        two.kill().unwrap();
        two.wait().unwrap();
        let since = Instant::now();
        while Store::new(d.join("copies")).orphans().is_empty() {
            assert!(since.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(start("recovers:last").wait().unwrap().success());
        assert_eq!(said("last"), (same, "two".into()));
        std::fs::remove_dir_all(&d).ok();
    }

    /// The session closes with what has just been typed still not copied: nobody is asked, and it is offered.
    #[test]
    fn told_to_end_with_something_new() {
        let d = folder("fin-de-sesion");
        let mut a = Bench::new();
        a.app.start_recovery_with(Store::new(d.clone()));
        dirty(&mut a, "uno");
        // The window draws after the timer.
        a.paint();
        let mut b = a.beside();
        a.app.key(Key::Char('h'), Mods::default(), Some(" y dos"));
        b.app.new_document();
        b.paint();
        b.app.key(Key::Char('h'), Mods::default(), Some("tres"));
        b.paint();
        // First of all, what was being written.
        let first = |a: &mut Bench, b: &mut Bench| crate::window::last_seen_first(&[&mut a.app, &mut b.app]).iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(first(&mut a, &mut b), [1, 0]);
        a.paint();
        assert_eq!(first(&mut a, &mut b), [0, 1]);
        crate::window::end([&mut a.app, &mut b.app].into_iter(), false);
        drop((a, b));
        let t = Instant::now();
        // The threads of the disk end on their own.
        while Store::new(d.clone()).orphans().len() < 2 {
            assert!(t.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut c = Bench::new();
        c.app.start_recovery_with(Store::new(d.clone()));
        c.app.answer_recovery(Op::RecoverAll);
        c.wait();
        let mut said: Vec<String> = c.app.tabs.iter().filter_map(|p| if let View::Word(v) = &p.view { v.document() } else { None }).map(|d| String::from_utf8(document::plain::from_document(d, document::plain::Format::Text, None, "").0).unwrap().trim().to_string()).collect();
        said.sort();
        assert_eq!(said, ["tres", "uno y dos"]);
        std::fs::remove_dir_all(&d).ok();
    }

    fn first_cell(b: &mut Bench) -> String {
        let l = &b.app.sheet_view().unwrap().workbook;
        super::super::arrays::edited(l, &l.sheets[0], 0, 0)
    }
    /// The program is told to end, and what it leaves is recovered by the next one.
    fn after_the_end(mut b: Bench, d: &Path) -> Bench {
        crate::window::end([&mut b.app].into_iter(), false);
        drop(b);
        let mut c = recovered(d);
        c.paint();
        c
    }
    /// What was half written when the session closed, wherever it was.
    #[test]
    fn told_to_end_in_the_middle_of_something() {
        let type_in = |b: &mut Bench, s: &str| s.chars().for_each(|c| _ = b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string())));
        let new = |n: &str| {
            let d = folder(n);
            let mut b = Bench::new();
            b.app.start_recovery_with(Store::new(d.clone()));
            (d, b)
        };
        // A cell.
        let (d, mut b) = new("fin-celda");
        b.app.new_workbook();
        type_in(&mut b, "half");
        assert!(b.app.tabs[0].cell.is_some());
        assert_eq!(first_cell(&mut after_the_end(b, &d)), "half");
        std::fs::remove_dir_all(&d).ok();
        // A header, and over it a comment that nobody accepted.
        let (d, mut b) = new("fin-cabecera");
        b.app.new_document();
        b.paint();
        b.app.enter_edge(false, true);
        type_in(&mut b, "Top");
        b.app.make(Action::Writer(super::super::writer::Extra::Comment));
        type_in(&mut b, "why");
        let c = after_the_end(b, &d);
        let Some(View::Word(v)) = c.app.view() else { panic!() };
        let e = v.editor().unwrap();
        assert_eq!(e.story_start(0, false, document::edit::header_text::Pages::Usual).map(|p| e.logical(p.p)).as_deref(), Some("Top"));
        let copy = std::fs::read_dir(&d).unwrap().flatten().find(|e| e.path().extension().is_some_and(|x| x == "docx")).unwrap().path();
        assert_eq!(super::super::unaccepted::take(std::fs::read(copy).unwrap()).1.as_deref(), Some("why"));
        std::fs::remove_dir_all(&d).ok();
        // The title of a slide.
        let (d, mut b) = new("fin-cuadro");
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        let v = b.app.slides().unwrap();
        let f = v.shapes().iter().find(|f| f.text.is_some()).unwrap().clone();
        let at = v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.));
        b.click(at.0, at.1);
        type_in(&mut b, "Title");
        assert_eq!(after_the_end(b, &d).app.slides().unwrap().editor.as_mut().unwrap().outline(0).title.as_deref(), Some("Title"));
        std::fs::remove_dir_all(&d).ok();
    }
    /// A change of many cells is still being made in another thread: the workbook as it was.
    #[test]
    fn told_to_end_while_the_sheet_is_busy() {
        let d = folder("fin-ocupada");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.new_workbook();
        b.app.paste("seven");
        b.paint();
        let went = b.app.edit_apart(1 << 40, |_, _| { std::thread::sleep(Duration::from_millis(300)); Ok(()) }, |_, ()| {});
        assert!(went == super::super::apart::Went::Apart);
        assert_eq!(first_cell(&mut after_the_end(b, &d)), "seven");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn unexpected_shutdown_and_recover() {
        let d = folder("recuperar");
        std::fs::create_dir_all(&d).unwrap();
        let original = d.join("carta.docx");
        // Session cut off without closing: its process no longer exists.
        let dead = {
            let mut h = std::process::Command::new("true").spawn().unwrap();
            let p = h.id();
            h.wait().unwrap();
            p
        };
        {
            let mut b = Bench::new();
            b.app.start_recovery_with(Store::with_pid(d.clone(), dead, 1));
            b.app.new_document();
            b.app.key(Key::Char('x'), Mods::default(), Some("Texto recuperado"));
            b.app.save_to(b.app.tabs[0].id, original.clone());
            b.app.key(Key::Char('x'), Mods::default(), Some(" y sin guardar"));
            b.app.new_workbook();
            b.app.key(Key::Char('5'), Mods::default(), Some("5"));
            b.app.key(Key::Enter, Mods::default(), None);
            b.paint();
            tic(&mut b);
            tic(&mut b);
            // The application dies here: there is no `quit()` or `close()`.
            std::mem::forget(b);
        }
        let saved = std::fs::read(&original).unwrap();
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        let Some(Dialog::Recover(v)) = &b.app.common.dialog else { panic!("no se ofrece recuperar") };
        assert_eq!(v.len(), 2);
        b.paint();
        // The panel is shown, with its buttons.
        assert!(b.app.areas.iter().any(|z| z.1 == Action::Common(Op::Recover(1))));
        b.action(Action::Common(Op::RecoverAll));
        assert!(b.app.common.dialog.is_none());
        assert_eq!(b.app.tabs.len(), 2);
        let w = b.app.tabs.iter().find(|p| matches!(p.view, View::Word(_))).unwrap();
        assert_eq!(w.path, original);
        assert_eq!(w.title, "carta.docx");
        assert!(w.is_modified());
        let View::Word(v) = &w.view else { unreachable!() };
        let all: String = v.pages.iter().flat_map(|p| &p.texts).map(|t| &*t.shape.text).collect();
        assert!(all.contains("y sin guardar"), "lleva lo no guardado: {all}");
        let h = b.app.tabs.iter().find(|p| matches!(p.view, View::Sheet(_))).unwrap();
        assert!(h.path.as_os_str().is_empty() && h.is_modified());
        // The original stays as it was until it is saved.
        assert_eq!(std::fs::read(&original).unwrap(), saved);
        let i = b.app.tabs.iter().position(|p| p.path == original).unwrap();
        b.app.choose(i);
        assert_eq!(b.app.save(After::Nothing), None);
        assert!(!b.app.tabs[i].is_modified());
        assert_ne!(std::fs::read(&original).unwrap(), saved);
        // Nothing from the dead session. As it is of an earlier version, its own file waits for an hour.
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(5));
        let left: Vec<String> = copies(&d).into_iter().filter(|n| n.contains(&dead.to_string())).collect();
        assert_eq!(left, [format!("sesion-{dead}")]);
        std::fs::File::options().write(true).open(d.join(&left[0])).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(7200)).unwrap();
        assert!(Store::new(d.clone()).orphans().is_empty() && !d.join(&left[0]).exists());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn discard_and_save_elsewhere() {
        let d = folder("descartar");
        let dead = {
            let mut h = std::process::Command::new("true").spawn().unwrap();
            let p = h.id();
            h.wait().unwrap();
            p
        };
        let mut former = Store::with_pid(d.clone(), dead, 1);
        for (id, t) in [(1, "uno.xlsx"), (2, "dos.xlsx")] {
            let b = crate::templates::builtin(crate::templates::Sketch::Expenses, &Default::default());
            former.save(id, Info { path: d.join(t), title: t.into(), ext: "xlsx".into(), date: crate::recovery::now(), stamp: None, protected: None }, b);
        }
        former.wait(Duration::from_secs(5));
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.paint();
        b.action(Action::Common(Op::Discard(0)));
        let Some(Dialog::Recover(v)) = &b.app.common.dialog else { panic!() };
        assert_eq!(v.len(), 1);
        let r = b.action(Action::Common(Op::SaveIn(0)));
        assert!(matches!(r, Some(WindowCommand::SaveAs { .. })), "{r:?}");
        assert!(b.app.common.dialog.is_none());
        assert!(b.app.tabs[0].path.as_os_str().is_empty());
        assert!(b.app.tabs[0].is_modified());
        assert!(Store::new(d.clone()).orphans().is_empty());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn readable_dates() {
        let now = crate::recovery::now();
        assert!(when_text(now).starts_with("de hoy a las "));
        assert!(when_text(now - 86_400).starts_with("de ayer a las "));
        assert!(when_text(1_000_000_000).starts_with("del 9-9-2001 a las "));
    }
}
