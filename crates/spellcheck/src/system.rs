//! The operating system's own spell checker, behind the same `Dictionary` as Hunspell:
//! Windows 8 and later (`ISpellCheckerFactory`) and macOS (`NSSpellChecker`). Linux and the BSDs
//! have none and use Hunspell files only.
//!
//! The editor must never wait for it while drawing or typing, so words are queued and answered
//! later, in batches: on Windows a thread of its own owns the checker (COM objects stay on the
//! thread that made them); on macOS AppKit is only safe on the main thread, so the queue is
//! worked there, between frames and with a time budget. Either way a waker tells the
//! application when answers are ready.
use ooxml::light_sort::LightSort as _;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[cfg(windows)]
#[path = "system/windows.rs"]
mod native;
#[cfg(target_os = "macos")]
#[path = "system/macos.rs"]
mod native;
#[cfg(not(any(windows, target_os = "macos")))]
mod native {
    /// No system checker here.
    pub fn languages() -> Vec<String> {
        vec![]
    }
    pub fn usable_here() -> bool {
        true
    }
    pub fn open(_: &str) -> Result<Box<dyn super::Native>, String> {
        Err("no hay corrector del sistema".into())
    }
}
// `--cfg com_check` type-checks the Windows checker on other systems: it is only std and raw COM.
#[cfg(all(com_check, not(windows)))]
#[path = "system/windows.rs"]
mod windows_check;

/// What a platform checker does. One call checks a whole batch of words.
pub trait Native {
    /// For each word, whether it is misspelled.
    fn misspelled(&self, words: &[&str]) -> Vec<bool>;
    fn suggest(&self, word: &str, max: usize) -> Vec<String>;
}

/// Called (from any thread) when answers are waiting to be collected.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Words per call to the platform checker.
const BATCH: usize = 400;
/// Time the main thread spends on the macOS queue per frame; the rest waits for the next.
const BUDGET: Duration = Duration::from_millis(6);
/// Longest wait for suggestions or a single check asked for directly.
const WAIT: Duration = Duration::from_secs(3);
/// Longest wait, when a threaded checker is dropped, for its thread to release the platform
/// checker (it finishes the batch in hand first).
const END_WAIT: Duration = Duration::from_secs(1);

static OFF: AtomicBool = AtomicBool::new(false);
/// Never use the system checker in this process (tests, which must give the same results on
/// every machine).
pub fn disable() {
    OFF.store(true, Ordering::Relaxed);
}
fn off() -> bool {
    OFF.load(Ordering::Relaxed) || crate::test_folders().is_some()
}

static LANGUAGES: OnceLock<Vec<String>> = OnceLock::new();
/// The languages the system can check, as it names them (`es-ES` on Windows, `es` or `en_GB`
/// on macOS). Asked once; on macOS only the main thread may ask.
pub fn languages() -> &'static [String] {
    if off() {
        return &[];
    }
    if let Some(v) = LANGUAGES.get() {
        return v;
    }
    if !native::usable_here() {
        return &[];
    }
    LANGUAGES.get_or_init(|| {
        let mut v = std::panic::catch_unwind(native::languages).unwrap_or_default();
        v.retain(|t| crate::dictionaries::plain_code(t));
        v.light_sort();
        v.dedup();
        v.truncate(300);
        v
    })
}
/// Asks for the list in the background (Windows), so the first document never waits for COM.
pub fn warm() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if cfg!(windows) && !off() {
        ONCE.call_once(|| {
            std::thread::spawn(|| {
                languages();
            });
        });
    }
}

/// The system's name for the best language it has for `lang`: the same, its main variant
/// (`es_ES` for `es_MX`), the bare language, or another variant.
pub fn best(lang: &str) -> Option<String> {
    best_in(languages(), lang)
}
pub(crate) fn best_in(list: &[String], lang: &str) -> Option<String> {
    let n = crate::normalize(lang);
    let l = n.split('_').next().unwrap_or("");
    if l.is_empty() || !l.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let main = format!("{l}_{}", l.to_ascii_uppercase());
    let rank = |t: &String| {
        let c = crate::normalize(t);
        if c == n {
            Some(0)
        } else if c == main {
            Some(1)
        } else if c == l {
            Some(2)
        } else if c.split('_').next() == Some(l) {
            Some(3)
        } else {
            None
        }
    };
    list.iter().filter_map(|t| Some((rank(t)?, t))).min().map(|x| x.1.clone())
}

enum Job {
    Check(Box<str>),
    Now(Vec<String>, mpsc::Sender<Vec<bool>>),
    Suggest(String, usize, mpsc::Sender<Vec<String>>),
}

enum Mode {
    /// A thread of its own owns the platform checker. `ended` disconnects once the thread has
    /// released it.
    Thread {
        jobs: Mutex<mpsc::Sender<Job>>,
        done: Arc<Mutex<Vec<(Box<str>, bool)>>>,
        pending: Arc<AtomicUsize>,
        ended: Mutex<mpsc::Receiver<()>>,
        // In a mutex, like the channels, so that dictionaries stay `RefUnwindSafe`.
        thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    },
    /// Only the thread that made it may call it: words wait in a queue until that thread
    /// collects.
    Inline { native: Box<dyn Native + Send + Sync + std::panic::RefUnwindSafe>, queue: Mutex<Vec<Box<str>>>, owner: Owner },
}

/// The only thread an inline checker may be called from.
#[derive(Clone, Copy, PartialEq)]
enum Owner {
    /// The process's main thread (AppKit), wherever the checker was made: dictionaries are
    /// loaded on another thread.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Main,
    Thread(std::thread::ThreadId),
}
impl Owner {
    fn here(self) -> bool {
        match self {
            Owner::Main => native::usable_here(),
            Owner::Thread(t) => std::thread::current().id() == t,
        }
    }
}

/// A system checker for one language.
pub struct Checker {
    mode: Mode,
    waker: Arc<Mutex<Option<Waker>>>,
}

fn wake(w: &Mutex<Option<Waker>>) {
    let f = w.lock().ok().and_then(|g| g.clone());
    if let Some(f) = f {
        f();
    }
}

impl Checker {
    /// The system checker for one of `languages()`.
    pub fn open(tag: &str) -> Result<Checker, String> {
        if off() {
            return Err("corrector del sistema desactivado".into());
        }
        #[cfg(target_os = "macos")]
        return Ok(Checker::with_owner(native::open(tag)?, Owner::Main));
        #[cfg(not(target_os = "macos"))]
        {
            let t = tag.to_string();
            Checker::threaded(move || native::open(&t))
        }
    }
    /// Runs the checker `make` builds on a thread of its own.
    pub fn threaded(make: impl FnOnce() -> Result<Box<dyn Native>, String> + Send + 'static) -> Result<Checker, String> {
        let (tx, rx) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (end_tx, end_rx) = mpsc::channel::<()>();
        let done: Arc<Mutex<Vec<(Box<str>, bool)>>> = Arc::default();
        let pending = Arc::new(AtomicUsize::new(0));
        let waker: Arc<Mutex<Option<Waker>>> = Arc::default();
        let (d, p, w) = (done.clone(), pending.clone(), waker.clone());
        let thread = std::thread::Builder::new()
            .name("system-spelling".into())
            .spawn(move || {
                let n = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(make)).unwrap_or_else(|_| Err("el corrector del sistema falló".into())) {
                    Ok(n) => {
                        let _ = ready_tx.send(Ok(()));
                        n
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                work(&*n, rx, &d, &p, &w);
                // Released here, on the thread that made it (COM), before `drop` hears of it.
                drop(n);
                drop(end_tx);
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv_timeout(Duration::from_secs(20)).map_err(|_| "el corrector del sistema no responde".to_string())??;
        Ok(Checker { mode: Mode::Thread { jobs: Mutex::new(tx), done, pending, ended: Mutex::new(end_rx), thread: Mutex::new(Some(thread)) }, waker })
    }
    /// A checker that must only be called from this thread.
    pub fn inline(native: Box<dyn Native + Send + Sync + std::panic::RefUnwindSafe>) -> Checker {
        Checker::with_owner(native, Owner::Thread(std::thread::current().id()))
    }
    fn with_owner(native: Box<dyn Native + Send + Sync + std::panic::RefUnwindSafe>, owner: Owner) -> Checker {
        Checker { mode: Mode::Inline { native, queue: Mutex::default(), owner }, waker: Arc::default() }
    }
    pub fn set_waker(&self, w: Waker) {
        if let Ok(mut g) = self.waker.lock() {
            *g = Some(w);
        }
    }
    /// Queues a word; its answer comes from `results`.
    pub fn submit(&self, w: Box<str>) {
        match &self.mode {
            Mode::Thread { jobs, pending, done, .. } => {
                pending.fetch_add(1, Ordering::Relaxed);
                let sent = jobs.lock().map(|j| j.send(Job::Check(w.clone())).is_ok()).unwrap_or(false);
                if !sent {
                    // The thread is gone: the word counts as correct rather than wait forever.
                    pending.fetch_sub(1, Ordering::Relaxed);
                    if let Ok(mut d) = done.lock() {
                        d.push((w, false));
                    }
                }
            }
            Mode::Inline { queue, .. } => {
                let first = queue.lock().map(|mut q| {
                    q.push(w);
                    q.len() == 1
                });
                if first.unwrap_or(false) {
                    wake(&self.waker);
                }
            }
        }
    }
    /// Answers ready so far: each word and whether it is misspelled. Inline checkers do their
    /// work here, at most for a few milliseconds, and ask to be called again if words remain.
    pub fn results(&self, out: &mut Vec<(Box<str>, bool)>) {
        match &self.mode {
            Mode::Thread { done, .. } => {
                if let Ok(mut d) = done.lock() {
                    out.append(&mut d);
                }
            }
            Mode::Inline { native, queue, owner } => {
                if !owner.here() {
                    return;
                }
                let t = Instant::now();
                loop {
                    let batch: Vec<Box<str>> = match queue.lock() {
                        Ok(mut q) => {
                            let n = q.len().min(BATCH);
                            q.drain(..n).collect()
                        }
                        Err(_) => return,
                    };
                    if batch.is_empty() {
                        return;
                    }
                    out.extend(check_batch(&**native, batch));
                    if t.elapsed() > BUDGET {
                        if queue.lock().is_ok_and(|q| !q.is_empty()) {
                            wake(&self.waker);
                        }
                        return;
                    }
                }
            }
        }
    }
    /// Some word has no answer yet.
    pub fn waiting(&self) -> bool {
        match &self.mode {
            Mode::Thread { done, pending, .. } => pending.load(Ordering::Relaxed) > 0 || done.lock().is_ok_and(|d| !d.is_empty()),
            Mode::Inline { queue, .. } => queue.lock().is_ok_and(|q| !q.is_empty()),
        }
    }
    /// Must be called from the thread that made it.
    pub fn inline_only(&self) -> bool {
        matches!(self.mode, Mode::Inline { .. })
    }
    /// Checks now, waiting for the answer.
    pub fn check_now(&self, words: &[&str]) -> Vec<bool> {
        match &self.mode {
            Mode::Thread { jobs, .. } => {
                let (tx, rx) = mpsc::channel();
                let v = words.iter().map(|w| w.to_string()).collect();
                if jobs.lock().map(|j| j.send(Job::Now(v, tx)).is_ok()).unwrap_or(false) {
                    if let Ok(r) = rx.recv_timeout(WAIT) {
                        return r;
                    }
                }
                vec![false; words.len()]
            }
            Mode::Inline { native, owner, .. } => {
                if !owner.here() {
                    return vec![false; words.len()];
                }
                let clean: Vec<String> = words.iter().map(|w| crate::clear(w)).collect();
                let r: Vec<&str> = clean.iter().map(|s| s.as_str()).collect();
                fit(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| native.misspelled(&r))).unwrap_or_default(), words.len())
            }
        }
    }
    pub fn suggest(&self, w: &str, max: usize) -> Vec<String> {
        match &self.mode {
            Mode::Thread { jobs, .. } => {
                let (tx, rx) = mpsc::channel();
                if jobs.lock().map(|j| j.send(Job::Suggest(w.to_string(), max, tx)).is_ok()).unwrap_or(false) {
                    return rx.recv_timeout(WAIT).unwrap_or_default();
                }
                vec![]
            }
            Mode::Inline { native, owner, .. } => {
                if !owner.here() {
                    return vec![];
                }
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| native.suggest(&crate::clear(w), max))).unwrap_or_default()
            }
        }
    }
}

impl Drop for Checker {
    /// Closes a threaded checker's queue and waits, briefly, for its thread to release the
    /// platform checker and end: the program never exits while that thread is still tearing
    /// COM down. A thread stuck in the platform checker is left behind after `END_WAIT`.
    fn drop(&mut self) {
        let Mode::Thread { jobs, ended, thread, .. } = &mut self.mode else { return };
        drop(std::mem::replace(jobs.get_mut().unwrap_or_else(|e| e.into_inner()), mpsc::channel().0));
        let r = ended.get_mut().unwrap_or_else(|e| e.into_inner()).recv_timeout(END_WAIT);
        let t = thread.get_mut().unwrap_or_else(|e| e.into_inner()).take();
        if let (Err(mpsc::RecvTimeoutError::Disconnected), Some(t)) = (r, t) {
            let _ = t.join();
        }
    }
}

/// As many answers as words: missing ones count as correct.
fn fit(mut v: Vec<bool>, n: usize) -> Vec<bool> {
    v.resize(n, false);
    v
}

fn check_batch(n: &dyn Native, batch: Vec<Box<str>>) -> Vec<(Box<str>, bool)> {
    let clean: Vec<String> = batch.iter().map(|w| crate::clear(w)).collect();
    let r: Vec<&str> = clean.iter().map(|s| s.as_str()).collect();
    let bad = fit(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| n.misspelled(&r))).unwrap_or_default(), batch.len());
    batch.into_iter().zip(bad).collect()
}

/// The checker's thread: takes every job waiting, checks the words together, answers.
fn work(n: &dyn Native, rx: mpsc::Receiver<Job>, done: &Mutex<Vec<(Box<str>, bool)>>, pending: &AtomicUsize, waker: &Mutex<Option<Waker>>) {
    while let Ok(first) = rx.recv() {
        let mut words: Vec<Box<str>> = vec![];
        let mut next = Some(first);
        while let Some(j) = next.take().or_else(|| rx.try_recv().ok()) {
            match j {
                Job::Check(w) => words.push(w),
                Job::Now(v, tx) => {
                    let clean: Vec<String> = v.iter().map(|w| crate::clear(w)).collect();
                    let r: Vec<&str> = clean.iter().map(|s| s.as_str()).collect();
                    let _ = tx.send(fit(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| n.misspelled(&r))).unwrap_or_default(), v.len()));
                }
                Job::Suggest(w, max, tx) => {
                    let _ = tx.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| n.suggest(&crate::clear(&w), max))).unwrap_or_default());
                }
            }
        }
        if words.is_empty() {
            continue;
        }
        let k = words.len();
        let mut r = Vec::with_capacity(k);
        let mut rest = words;
        while !rest.is_empty() {
            let tail = rest.split_off(rest.len().min(BATCH));
            r.extend(check_batch(n, rest));
            rest = tail;
        }
        if let Ok(mut d) = done.lock() {
            d.extend(r);
        }
        pending.fetch_sub(k, Ordering::Relaxed);
        wake(waker);
    }
}

/// Where each word of a batch starts, in UTF-16 units, once joined with line breaks: both
/// platform checkers take one text and answer with UTF-16 ranges.
#[cfg_attr(not(any(windows, target_os = "macos", test)), allow(dead_code))]
pub(crate) fn joined(words: &[&str]) -> (Vec<u16>, Vec<usize>) {
    let mut text = Vec::new();
    let mut starts = Vec::with_capacity(words.len());
    for w in words {
        starts.push(text.len());
        text.extend(w.encode_utf16());
        text.push(u16::from(b'\n'));
    }
    (text, starts)
}
/// The word a misspelled range `[a, a + n)` falls in, if it lies inside one.
#[cfg_attr(not(any(windows, target_os = "macos", test)), allow(dead_code))]
pub(crate) fn word_at(starts: &[usize], words: &[&str], a: usize, n: usize) -> Option<usize> {
    let i = starts.partition_point(|&s| s <= a).checked_sub(1)?;
    let end = starts[i] + words[i].encode_utf16().count();
    (n > 0 && a + n <= end).then_some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words with an `x` are wrong; suggestions drop the `x`.
    struct Fake;
    impl Native for Fake {
        fn misspelled(&self, words: &[&str]) -> Vec<bool> {
            words.iter().map(|w| w.contains('x')).collect()
        }
        fn suggest(&self, word: &str, _: usize) -> Vec<String> {
            vec![word.replace('x', "")]
        }
    }

    #[test]
    fn best_language() {
        let l: Vec<String> = ["en-US", "en-GB", "es-ES", "fr", "de_CH"].map(String::from).to_vec();
        assert_eq!(best_in(&l, "en-GB").as_deref(), Some("en-GB"));
        assert_eq!(best_in(&l, "en-AU").as_deref(), Some("en-GB"));
        assert_eq!(best_in(&l, "es-MX").as_deref(), Some("es-ES"));
        assert_eq!(best_in(&l, "fr-CA").as_deref(), Some("fr"));
        assert_eq!(best_in(&l, "de").as_deref(), Some("de_CH"));
        assert_eq!(best_in(&l, "it"), None);
        assert_eq!(best_in(&l, "../x"), None);
    }

    #[test]
    fn ranges_to_words() {
        let w = ["hola", "ñandú", "a😀b"];
        let (t, s) = joined(&w);
        assert_eq!(s, [0, 5, 11]);
        assert_eq!(t.len(), 11 + 4 + 1);
        assert_eq!(word_at(&s, &w, 5, 5), Some(1));
        assert_eq!(word_at(&s, &w, 6, 2), Some(1));
        assert_eq!(word_at(&s, &w, 11, 4), Some(2));
        // A range across the line break belongs to no word.
        assert_eq!(word_at(&s, &w, 3, 3), None);
        assert_eq!(word_at(&s, &w, 0, 0), None);
    }

    fn wait_all(c: &Checker, n: usize) -> Vec<(Box<str>, bool)> {
        let mut out = vec![];
        let t = Instant::now();
        while out.len() < n && t.elapsed() < Duration::from_secs(20) {
            c.results(&mut out);
            std::thread::sleep(Duration::from_millis(1));
        }
        out
    }

    #[test]
    fn threaded_answers_in_batches_and_wakes() {
        let woken = Arc::new(AtomicUsize::new(0));
        let c = Checker::threaded(|| Ok(Box::new(Fake) as Box<dyn Native>)).unwrap();
        let w = woken.clone();
        c.set_waker(Arc::new(move || {
            w.fetch_add(1, Ordering::Relaxed);
        }));
        for x in ["casa", "cxsa", "perro"] {
            c.submit(x.into());
        }
        let mut r = wait_all(&c, 3);
        r.sort();
        assert_eq!(r, [("casa".into(), false), ("cxsa".into(), true), ("perro".into(), false)]);
        assert!(!c.waiting());
        assert!(woken.load(Ordering::Relaxed) >= 1);
        assert_eq!(c.check_now(&["bien", "mxl"]), [false, true]);
        assert_eq!(c.suggest("cxsa", 5), ["csa"]);
        // A checker that cannot start says why.
        assert!(Checker::threaded(|| Err("no".into())).is_err());
    }

    /// Dropping a threaded checker waits until its thread has released the platform checker,
    /// there and not here.
    #[test]
    fn dropping_waits_for_the_thread_to_release_the_checker() {
        struct Noted(Arc<Mutex<Option<std::thread::ThreadId>>>);
        impl Native for Noted {
            fn misspelled(&self, words: &[&str]) -> Vec<bool> {
                vec![false; words.len()]
            }
            fn suggest(&self, _: &str, _: usize) -> Vec<String> {
                vec![]
            }
        }
        impl Drop for Noted {
            fn drop(&mut self) {
                // Slow to release, as COM may be.
                std::thread::sleep(Duration::from_millis(50));
                *self.0.lock().unwrap() = Some(std::thread::current().id());
            }
        }
        let released = Arc::new(Mutex::new(None));
        let r = released.clone();
        let c = Checker::threaded(move || Ok(Box::new(Noted(r)) as Box<dyn Native>)).unwrap();
        c.submit("hola".into());
        drop(c);
        let by = released.lock().unwrap().expect("released before the drop returned");
        assert_ne!(by, std::thread::current().id());
    }

    /// The real checker on Windows: its threads start and end without touching a COM object
    /// after leaving the apartment (an enumerator released after `CoUninitialize` crashed the
    /// program while it exited).
    #[cfg(windows)]
    #[test]
    fn windows_checker_threads_start_and_end_cleanly() {
        let mut tags = vec![];
        for _ in 0..3 {
            tags = native::languages();
        }
        // GitHub's Windows images have the system checker; another machine may have none, and then
        // there is nothing more to try.
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            assert!(!tags.is_empty(), "the system checker has no languages");
        }
        let Some(tag) = tags.iter().find(|t| t.starts_with("en")).or(tags.first()).cloned() else { return };
        for _ in 0..3 {
            let t = tag.clone();
            let c = Checker::threaded(move || native::open(&t)).unwrap();
            if tag.starts_with("en") {
                assert_eq!(c.check_now(&["hello", "qzxwvkjq"]), [false, true]);
                assert!(c.suggest("helo", 5).len() <= 5);
            } else {
                assert_eq!(c.check_now(&["a", "b"]).len(), 2);
            }
            drop(c);
        }
    }

    #[test]
    fn inline_works_only_on_its_thread() {
        let c = Arc::new(Checker::inline(Box::new(Fake)));
        let woken = Arc::new(AtomicUsize::new(0));
        let w = woken.clone();
        c.set_waker(Arc::new(move || {
            w.fetch_add(1, Ordering::Relaxed);
        }));
        c.submit("uno".into());
        c.submit("dxs".into());
        // One wake for the batch, not one per word.
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        assert!(c.waiting());
        // Another thread gets nothing and leaves the queue alone.
        let c2 = c.clone();
        let other = std::thread::spawn(move || {
            let mut out = vec![];
            c2.results(&mut out);
            (out.len(), c2.suggest("x", 3).len())
        })
        .join()
        .unwrap();
        assert_eq!(other, (0, 0));
        let mut out = vec![];
        c.results(&mut out);
        assert_eq!(out, [("uno".into(), false), ("dxs".into(), true)]);
        assert!(!c.waiting());
        assert_eq!(c.suggest("dxs", 3), ["ds"]);
    }
}
