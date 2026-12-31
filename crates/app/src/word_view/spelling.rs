//! Spelling in the Word view: which words on each page are not in the dictionary,
//! and their wavy underline. Only the pages being drawn are checked, each one only
//! once while it does not change: after a key press only the relaid-out page is checked again,
//! and on it only new words reach the dictionary (words already seen come from memory).
use super::*;
use crate::ui::{EventSender, Event};
use document::edit::TextPos;
use document::lang;
use render::Fonts;
use ::spellcheck::{SpellChecker, Dictionary, Personal};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Language when neither the text nor the document says anything.
pub const DEFAULT_LANG: &str = "es-ES";

/// Language for texts that do not say theirs: the one in Preferences, else the system's (so an
/// English system checks English). Read once and kept, so hot paths never copy the settings;
/// Preferences calls `refresh_default_lang` when it changes.
pub fn default_lang() -> Arc<str> {
    let g = DEFAULT_LANG_CACHE.read().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = &*g {
        return s.clone();
    }
    drop(g);
    refresh_default_lang()
}
pub fn refresh_default_lang() -> Arc<str> {
    let s: Arc<str> = crate::settings::lang().into();
    ::spellcheck::hyphen::set_default_language(&s);
    *DEFAULT_LANG_CACHE.write().unwrap_or_else(|e| e.into_inner()) = Some(s.clone());
    s
}
static DEFAULT_LANG_CACHE: std::sync::RwLock<Option<Arc<str>>> = std::sync::RwLock::new(None);
const RED: u32 = 0xE0201C;

/// Word that is not in the dictionary: text, and the byte where it starts and ends on its page.
#[derive(Clone, Debug, PartialEq)]
pub struct Misspelling {
    pub a: (usize, usize),
    pub b: (usize, usize),
    pub word: String,
    /// Code of the dictionary it was checked with, as `es-ES`.
    pub lang: String,
    /// It is well written, but it is the same as the one before.
    pub repeated: bool,
}

#[derive(Default)]
pub struct Misspellings {
    /// Per page: fingerprint of its text and what was found.
    pages: Vec<Option<(u64, Vec<Misspelling>)>>,
    /// Which version of the checker it was checked with.
    version: u64,
    /// What was found per paragraph, for pages that have only moved.
    paragraphs: Paragraphs,
    /// Language chosen for the whole document, instead of each text's own.
    pub lang: Option<String>,
    /// The one that the text that says none seems to be in, if it is not the usual one.
    pub guess: Option<Arc<str>>,
    /// Says also the words written twice in a row.
    pub repeats: bool,
    /// The application's checker; without it nothing is checked.
    pub rev: Option<SharedStr>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    Bien,
    Wrong,
    /// The dictionary is loading.
    Pending,
    /// There is no dictionary for that language, or checking is turned off.
    Unknown,
}

/// Languages written from right to left.
const RTL_LANGUAGES: [&str; 11] = ["ar", "he", "iw", "fa", "ur", "yi", "ps", "sd", "ug", "ckb", "dv"];

enum State {
    Loading,
    Ready(SpellChecker),
    Missing,
}
enum Arrival {
    /// Key, dictionary, load time and the `epoch` it was asked in.
    Dict(String, Result<Arc<Dictionary>, String>, Duration, u64),
    Personal(Personal),
    Suggestions(String, Vec<String>),
}

pub type SharedStr = Arc<Mutex<SpellService>>;

/// For measuring: total time spent checking pages (ns) and how many times.
pub static SPENT: [std::sync::atomic::AtomicU64; 2] = [std::sync::atomic::AtomicU64::new(0), std::sync::atomic::AtomicU64::new(0)];

/// Loaded dictionaries, personal dictionary and ignored words: one for the whole application.
pub struct SpellService {
    pub active: bool,
    /// What is checked besides the usual words.
    pub extra: ::spellcheck::Extra,
    /// The page being looked at says the words written twice.
    repeats: bool,
    dicts: HashMap<String, State>,
    /// Requested code → the dictionary that applies (`es-MX` → `es_ES`), or none.
    alias: HashMap<String, Option<String>>,
    personal: Option<Personal>,
    personal_requested: bool,
    ignored: HashSet<String>,
    suggested: HashMap<String, Vec<String>>,
    /// Changes whenever something may turn a word correct or incorrect.
    pub version: u64,
    inbox: Arc<Mutex<Vec<Arrival>>>,
    sender: Option<EventSender>,
    /// For measuring: how long each load took.
    pub loads: Vec<(String, Duration)>,
    /// Changes when dictionaries are installed or removed: loads asked before are stale.
    epoch: u64,
}

/// Tests never touch the real configuration.
fn personal_dict_path() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    let path = crate::settings::here("dictionary.txt").or_else(|| tests::OWN_PATH.with(|p| Some(p.clone())));
    #[cfg(not(test))]
    let path = Personal::default_path();
    path
}

fn sugg_key(lang: &str, w: &str) -> String {
    format!("{lang}\u{0}{w}")
}

/// `Hola` → `hola`, so that what was added in lowercase also counts at the start of a sentence.
fn lowercase_initial(w: &str) -> Option<String> {
    let mut c = w.chars();
    let p = c.next()?;
    (p.is_uppercase() && c.all(|x| !x.is_uppercase())).then(|| w.to_lowercase())
}

impl SpellService {
    pub fn new(sender: Option<EventSender>) -> SpellService {
        // Tests give the same results on every machine; the app asks the system early (Windows
        // answers from COM, which is slow the first time).
        if cfg!(test) {
            ::spellcheck::system::disable();
        } else {
            ::spellcheck::system::warm();
        }
        SpellService {
            active: true,
            extra: Default::default(),
            repeats: false,
            dicts: HashMap::new(),
            alias: HashMap::new(),
            personal: None,
            personal_requested: false,
            ignored: HashSet::new(),
            suggested: HashMap::new(),
            version: 1,
            inbox: Arc::default(),
            sender,
            loads: vec![],
            epoch: 0,
        }
    }
    pub fn shared(sender: Option<EventSender>) -> SharedStr {
        Arc::new(Mutex::new(SpellService::new(sender)))
    }
    /// Dictionary for a code, or none if it is not installed.
    fn key(&mut self, code: &str) -> Option<String> {
        if let Some(c) = self.alias.get(code) {
            return c.clone();
        }
        // A few file checks, once per language: the user's dictionaries, the system's checker,
        // other dictionaries on the machine.
        let c = ::spellcheck::resolve(code).map(|s| s.key());
        self.alias.insert(code.to_string(), c.clone());
        c
    }
    /// Reads a dictionary in another thread (and the personal one the first time).
    fn request(&mut self, key: &str) {
        self.dicts.insert(key.to_string(), State::Loading);
        let (inbox, em, c, epoch) = (self.inbox.clone(), self.sender.clone(), key.to_string(), self.epoch);
        let personal = !std::mem::replace(&mut self.personal_requested, true);
        let personal = personal.then(personal_dict_path);
        std::thread::spawn(move || {
            let t = Instant::now();
            let d = std::panic::catch_unwind(|| Dictionary::load(&c)).unwrap_or_else(|_| Err("diccionario dañado".into()));
            let mut v = vec![Arrival::Dict(c, d.map(Arc::new), t.elapsed(), epoch)];
            if let Some(path) = personal {
                v.push(Arrival::Personal(Personal::load(path)));
            }
            if let Ok(mut b) = inbox.lock() {
                b.extend(v);
            }
            if let Some(e) = em {
                e(Event::Spelling);
            }
        });
    }
    /// Collects what the other threads have finished. Returns whether anything changes.
    pub fn collect(&mut self) -> bool {
        let v = match self.inbox.lock() {
            Ok(mut b) => std::mem::take(&mut *b),
            Err(_) => return false,
        };
        let mut changes = false;
        for l in v {
            match l {
                Arrival::Dict(c, d, t, epoch) => {
                    self.loads.push((c.clone(), t));
                    // Asked for before dictionaries changed: it may be the one just removed.
                    if epoch != self.epoch {
                        continue;
                    }
                    // The system checker answers later: it says so through the event loop.
                    if let (Ok(Some(k)), Some(em)) = (d.as_ref().map(|d| d.checker()), &self.sender) {
                        let em = em.clone();
                        k.set_waker(Arc::new(move || em(Event::Spelling)));
                    }
                    self.dicts.insert(c, d.map_or(State::Missing, |d| State::Ready(SpellChecker::new(d))));
                    changes = true;
                }
                Arrival::Personal(p) => {
                    self.personal = Some(p);
                    changes = true;
                }
                Arrival::Suggestions(k, s) => {
                    self.suggested.insert(k, s);
                }
            }
        }
        if changes {
            self.version += 1;
        }
        // Answers of the system checker. Pages and paragraphs with words still waiting were not
        // kept, so the next frame checks them again: nothing else to invalidate.
        for d in self.dicts.values_mut() {
            if let State::Ready(c) = d {
                c.absorb();
            }
        }
        changes
    }
    /// Some dictionary is half loaded, or some word is waiting for the system checker.
    pub fn loading(&self) -> bool {
        self.dicts.values().any(|e| match e {
            State::Loading => true,
            State::Ready(c) => c.waiting(),
            State::Missing => false,
        })
    }
    /// Dictionaries were installed or removed: look the languages up again and load them anew,
    /// so a downloaded dictionary replaces the system's at once and a removed one stops checking.
    pub fn refresh_dictionaries(&mut self) {
        ::spellcheck::hyphen::forget();
        ::spellcheck::thesaurus::forget();
        self.drop_loaded();
    }
    /// This service's part of a refresh (the hyphenation and thesaurus caches are process-wide).
    fn drop_loaded(&mut self) {
        self.alias.clear();
        self.dicts.clear();
        self.suggested.clear();
        self.epoch += 1;
        self.version += 1;
    }
    fn accepted(&self, w: &str) -> bool {
        let en = |s: &str| self.ignored.contains(s) || self.personal.as_ref().is_some_and(|p| p.contains(s));
        en(w) || lowercase_initial(w).is_some_and(|m| en(&m))
    }
    pub fn inspect(&mut self, code: &str, w: &str) -> Verdict {
        if !self.active {
            return Verdict::Unknown;
        }
        // The usual case, without copying strings: language already seen and dictionary ready.
        let ok = match self.alias.get(code) {
            Some(None) => return Verdict::Unknown,
            Some(Some(key)) => match self.dicts.get_mut(key.as_str()) {
                Some(State::Ready(c)) => match c.check(w) {
                    Some(b) => Some(b),
                    // Asked to the system checker: the answer comes with `collect`.
                    None => return Verdict::Pending,
                },
                Some(State::Missing) => return Verdict::Unknown,
                Some(State::Loading) => return Verdict::Pending,
                None => None,
            },
            None => None,
        };
        let Some(ok) = ok else {
            if let Some(key) = self.key(code).filter(|c| !self.dicts.contains_key(c)) {
                self.request(&key);
            }
            return if self.alias.get(code).is_some_and(Option::is_none) { Verdict::Unknown } else { Verdict::Pending };
        };
        if ok || self.accepted(w) {
            Verdict::Bien
        } else if render::bidi::has_rtl(w) && !RTL_LANGUAGES.contains(&code.split(['-', '_']).next().unwrap_or(code)) {
            // A Hebrew word in a Spanish cell is not a mistake: that dictionary knows nothing of it.
            Verdict::Unknown
        } else {
            Verdict::Wrong
        }
    }
    /// Whether a language was looked for and has no dictionary.
    pub fn lacks(&self, code: &str) -> bool {
        match self.alias.get(code) {
            Some(Some(key)) => matches!(self.dicts.get(key.as_str()), Some(State::Missing)),
            Some(None) => true,
            None => false,
        }
    }
    /// For tests: an already loaded dictionary for a code.
    #[cfg(test)]
    pub fn with_dictionary(&mut self, code: &str, d: Dictionary) {
        self.alias.insert(code.into(), Some(code.into()));
        self.dicts.insert(code.into(), State::Ready(SpellChecker::new(Arc::new(d))));
        self.personal = Some(Personal::load(personal_dict_path()));
        self.personal_requested = true;
        self.version += 1;
    }
    /// For tests: behave as if no dictionary for this code were installed, whatever the
    /// machine has (CI runners ship an English dictionary, this machine does not).
    #[cfg(test)]
    pub fn without_dictionary(&mut self, code: &str) {
        self.alias.insert(code.into(), None);
    }
    pub fn ignore(&mut self, w: &str) {
        self.ignored.insert(w.to_string());
        self.version += 1;
    }
    pub fn add(&mut self, w: &str) -> Result<(), String> {
        let p = self.personal.get_or_insert_with(|| Personal::load(personal_dict_path()));
        let r = p.add(w);
        self.version += 1;
        r
    }
    /// The words of the personal dictionary, in order, with what other windows added.
    pub fn own_words(&mut self) -> Vec<String> {
        self.personal_requested = true;
        self.personal.insert(Personal::load(personal_dict_path())).words()
    }
    pub fn remove_word(&mut self, w: &str) -> Result<(), String> {
        let r = self.personal.get_or_insert_with(|| Personal::load(personal_dict_path())).remove(w);
        self.version += 1;
        r
    }
    pub fn cached_suggestions(&mut self, code: &str, w: &str) -> Option<Vec<String>> {
        self.collect();
        self.suggested.get(&sugg_key(code, w)).cloned()
    }
    /// Requests suggestions in another thread: long ones may take tens of milliseconds.
    pub fn request_suggestions(&mut self, code: &str, w: &str, max: usize) -> Option<mpsc::Receiver<Vec<String>>> {
        let key = self.key(code)?;
        let Some(State::Ready(c)) = self.dicts.get(&key) else { return None };
        let (d, inbox, em, k, w) = (c.dict.clone(), self.inbox.clone(), self.sender.clone(), sugg_key(code, w), w.to_string());
        let (tx, rx) = mpsc::channel();
        // macOS's checker only answers on this thread; a single word takes a moment.
        if d.inline_only() {
            let v = d.suggestions(&w, max);
            self.suggested.insert(k, v.clone());
            let _ = tx.send(v);
            return Some(rx);
        }
        std::thread::spawn(move || {
            let v = std::panic::catch_unwind(|| d.suggestions(&w, max)).unwrap_or_default();
            // Into memory first: whoever receives through the channel finds them there already.
            if let Ok(mut b) = inbox.lock() {
                b.push(Arrival::Suggestions(k, v.clone()));
            }
            let _ = tx.send(v);
            if let Some(e) = em {
                e(Event::Spelling);
            }
        });
        Some(rx)
    }
}

/// Fingerprint of what is on a page: if it does not change, what was found still holds.
/// It is computed on every draw: a fast mix, no SipHash.
fn fingerprint(g: &Page) -> u64 {
    let blend = |h: u64, x: u64| (h.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    g.texts.iter().fold(g.texts.len() as u64, |h, t| {
        let h = blend(h, Arc::as_ptr(&t.shape) as usize as u64 ^ (t.shape.text.len() as u64) << 48);
        // In a long session another word may be where one that is gone was.
        let (words, rest) = t.shape.text.as_bytes().as_chunks::<8>();
        let h = words.iter().fold(h, |h, c| blend(h, u64::from_le_bytes(*c)));
        let h = blend(h, rest.iter().fold(0, |x, b| x << 8 | u64::from(*b)));
        let h = blend(h, (t.x.to_bits() as u64) << 32 | t.y.to_bits() as u64);
        blend(h, t.source.lang as u64 | (t.source.fixed as u64) << 16 | (t.following as u64) << 17)
    })
}

/// Unknown words of a paragraph (or of its piece on a page): start, end, language and whether it is one written twice.
type ParaResult = Arc<[(usize, usize, Arc<str>, bool)]>;
/// What was found in each paragraph according to its content: a paragraph that has only moved
/// (because the one above grew) is not split into words again.
pub type Paragraphs = HashMap<u64, ParaResult, ::spellcheck::FastBuildHasher>;

/// Whether a text is the letters of a drop cap, with the rest of their word beside them.
pub(super) fn is_drop_cap(t: &layout::PageText, next: &layout::PageText) -> bool {
    let beside = t.is_level() && next.x >= t.x + t.w * 0.9 && next.y < t.y + t.h && next.y + next.h > t.y;
    t.following == After::Paragraph && beside && t.h > next.h * 1.3 && t.shape.text.chars().last().is_some_and(char::is_alphabetic)
}

/// How it is kept that a word can be written twice.
pub fn twice(w: &str) -> String {
    format!("{w} {w}")
}

/// Finds the unknown words of a page. Also returns whether it is complete
/// (false if it was waiting for some dictionary).
pub fn check_page(g: &Page, r: &mut SpellService, selected: Option<&str>, usual: &Arc<str>, memo: &mut Paragraphs) -> (Vec<Misspelling>, bool) {
    use std::hash::{Hash, Hasher};
    let mut v = vec![];
    let mut full = true;
    // Consecutive texts of the same line or paragraph, with where each one starts.
    let mut strip = String::new();
    let mut chunks: Vec<(usize, usize)> = vec![];
    // Code of each language on the page, computed once.
    let mut names: HashMap<u16, Arc<str>> = HashMap::new();
    if memo.len() > 50_000 {
        memo.clear();
    }
    // The first word continues the letter of a drop cap.
    let mut cut = false;
    let mut release = |strip: &mut String, chunks: &mut Vec<(usize, usize)>, cut: bool| {
        if strip.is_empty() {
            chunks.clear();
            return;
        }
        let lang_of = |x: usize| g.texts[chunks[x].1].source.lang;
        let mut h = ::spellcheck::FastHasher::default();
        (&*strip, cut).hash(&mut h);
        chunks.iter().enumerate().for_each(|(i, t)| (t.0, lang_of(i)).hash(&mut h));
        let key = h.finish();
        let place = |x: usize| chunks.partition_point(|t| t.0 <= x).saturating_sub(1);
        let found = match memo.get(&key) {
            Some(x) => x.clone(),
            None => {
                let mut w: Vec<(usize, usize, Arc<str>, bool)> = vec![];
                let mut whole = true;
                let mut code_of = |n: u16| names.entry(n).or_insert_with(|| selected.map(Arc::from).or(lang::name(n)).unwrap_or_else(|| usual.clone())).clone();
                for (a, b) in ::spellcheck::words_of(strip, r.extra) {
                    let n = lang_of(place(a));
                    if n == lang::NO_PROOFING || cut && a == 0 {
                        continue;
                    }
                    let code = &code_of(n);
                    match r.inspect(code, &strip[a..b]) {
                        Verdict::Wrong if ::spellcheck::abbreviated(strip, (a, b), code) => {}
                        Verdict::Wrong => w.push((a, b, code.clone(), false)),
                        Verdict::Pending => whole = false,
                        _ => {}
                    }
                }
                if r.repeats {
                    let from = w.len();
                    for (a, b) in ::spellcheck::repeated(strip) {
                        let (word, code) = (&strip[a..b], code_of(lang_of(place(a))));
                        if !::spellcheck::often_twice(word, &code) && !r.ignored.contains(&twice(word)) && !w[..from].iter().any(|x| x.0 == a) {
                            w.push((a, b, code, true));
                        }
                    }
                    if w.len() > from {
                        w.sort_by_key(|x| x.0);
                    }
                }
                let w: ParaResult = w.into();
                // Half loaded, it is not stored.
                if whole {
                    memo.insert(key, w.clone());
                }
                full &= whole;
                w
            }
        };
        for (a, b, code, repeated) in found.iter() {
            let (qa, qb) = (place(*a), place(b - 1));
            v.push(Misspelling { a: (chunks[qa].1, a - chunks[qa].0), b: (chunks[qb].1, b - chunks[qb].0), word: strip[*a..*b].to_string(), lang: code.to_string(), repeated: *repeated });
        }
        strip.clear();
        chunks.clear();
    };
    for (q, t) in g.texts.iter().enumerate() {
        // Fields, objects and marks split words, but what floats is not in the line.
        if t.source.fixed && !t.floats() {
            release(&mut strip, &mut chunks, cut);
            cut = false;
            continue;
        }
        // The words around a deleted piece are read as they will be without it.
        if t.source.lang != lang::NO_PROOFING && !t.source.fixed {
            chunks.push((strip.len(), q));
            strip.push_str(&t.shape.text);
        }
        if t.following != After::Nothing {
            release(&mut strip, &mut chunks, cut);
            cut = g.texts.get(q + 1).is_some_and(|n| is_drop_cap(t, n));
        }
    }
    release(&mut strip, &mut chunks, cut);
    (v, full)
}

/// The language to check texts with if they say none and what they say is not in the usual one. For
/// whoever reads the file: it looks at all of it, and at the dictionaries that there are.
pub fn guessed<'a>(texts: impl Iterator<Item = &'a str>) -> Option<Arc<str>> {
    let g = ::spellcheck::guess::guess(texts)?;
    ::spellcheck::guess::other_than(g, &default_lang(), &::spellcheck::available()).map(Arc::from)
}

impl Misspellings {
    /// Language of the texts that do not say theirs.
    pub fn usual(&self) -> Arc<str> {
        self.guess.clone().unwrap_or_else(default_lang)
    }
    /// The one that they seem to be in.
    pub fn suppose(&mut self, guess: &Option<Arc<str>>) {
        if self.guess != *guess {
            self.guess.clone_from(guess);
            self.forget();
        }
    }
    /// What was found on a page, checking it if needed.
    pub fn from_page(&mut self, i: usize, g: &Page) -> Option<&[Misspelling]> {
        let t = Instant::now();
        self.scan_page(i, g)?;
        SPENT[0].fetch_add(t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        SPENT[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.pages[i].as_ref().map(|x| x.1.as_slice())
    }
    fn scan_page(&mut self, i: usize, g: &Page) -> Option<()> {
        let rev = self.rev.clone()?;
        let usual = self.usual();
        let mut r = rev.lock().ok()?;
        if !r.active {
            return None;
        }
        r.collect();
        if r.version != self.version {
            self.pages.clear();
            self.paragraphs.clear();
            self.version = r.version;
        }
        if self.pages.len() <= i {
            self.pages.resize(i + 1, None);
        }
        r.repeats = self.repeats;
        let h = fingerprint(g);
        if self.pages[i].as_ref().is_none_or(|x| x.0 != h) {
            let (v, full) = check_page(g, &mut r, self.lang.as_deref(), &usual, &mut self.paragraphs);
            // Half loaded, it is not stored: it is checked again when the dictionary arrives.
            self.pages[i] = Some((if full { h } else { h ^ 1 }, v));
        }
        Some(())
    }
    pub fn full(&self, i: usize, g: &Page) -> bool {
        self.pages.get(i).and_then(|x| x.as_ref()).is_some_and(|x| x.0 == fingerprint(g))
    }
    pub fn forget(&mut self) {
        self.pages.clear();
        self.paragraphs.clear();
    }
}

/// Red wavy line from `x0` to `x1` on `y`; `px` is one screen pixel in the units drawn.
pub fn wavy(x0: f32, x1: f32, y: f32, px: f32) -> Command {
    let (step, height, thickness) = (2. * px, 1.25 * px, px);
    // A long word gets at most a few hundred peaks.
    let step = step.max((x1 - x0) / 400.);
    // One filled zigzag band per word: far cheaper to draw than a line per segment.
    let mut top = vec![];
    let mut p = x0;
    let mut peak = false;
    while p < x1 {
        top.push((p, if peak { y - height } else { y }));
        peak = !peak;
        p += step;
    }
    top.push((x1, if peak { y - height } else { y }));
    let bottom: Vec<(f32, f32)> = top.iter().rev().map(|&(x, y)| (x, y + thickness)).collect();
    top.extend(bottom);
    Command::Polygon { points: top, color: RED }
}

/// Underlines the unknown words of a page with a red wavy line. `cursor` is where typing happens:
/// the word that ends right there is still being typed and is not marked.
pub(super) fn paint(er: &mut Misspellings, i: usize, g: &Page, cursor: Option<Pos>, k: f32, o: &mut Vec<Command>) {
    let end = cursor.filter(|c| c.page_idx == i).map(|c| (c.txt, c.byte));
    paint_in(er, i, g, &|e| Some(e.b) == end, k, &mut |_, c| o.push(c));
}
/// Same, for any page (slides too); `skip` says which words are still being typed, and `put`
/// gets each line with the text it goes under.
pub fn paint_in(er: &mut Misspellings, i: usize, g: &Page, skip: &dyn Fn(&Misspelling) -> bool, k: f32, put: &mut dyn FnMut(usize, Command)) {
    let Some(v) = er.from_page(i, g) else { return };
    for x in v {
        if skip(x) {
            continue;
        }
        for (q, x0, x1) in misspelling_spans(g, x) {
            let t = &g.texts[q];
            put(q, t.over(wavy(x0, x1, under_letters(g, t), 1. / k)));
        }
    }
}
/// Where the line under a word goes. Below the baseline, which sits a quarter of the font size above the bottom
/// edge if the line is only as high as its letters; with more line spacing, or other letters in it, that of the letters.
fn under_letters(g: &Page, t: &layout::PageText) -> f32 {
    let own = t.shape.faces.first().map_or(f32::MAX, |f| f.height() * t.size);
    let drawn = |c: &Command| match c {
        Command::Text { x, y, shape, .. } if Arc::ptr_eq(shape, &t.shape) && (x - t.x).abs() < 0.1 && (t.y..=t.y + t.h).contains(y) => Some(y + t.size * 0.15),
        _ => None,
    };
    let higher = (t.h - own).abs() > t.size * 0.05;
    let base = if higher { g.commands.iter().find_map(drawn) } else { None };
    base.unwrap_or(t.y + t.h - t.size * 0.1)
}
/// Pieces of a misspelled word on its page: text, and where it starts and ends.
pub fn misspelling_spans(g: &Page, x: &Misspelling) -> Vec<(usize, f32, f32)> {
    let mut v = vec![];
    for q in x.a.0..=x.b.0.min(g.texts.len().saturating_sub(1)) {
        let t = &g.texts[q];
        if t.turn != 0 {
            continue;
        }
        let begin = if q == x.a.0 { x.a.1 } else { 0 };
        let end = if q == x.b.0 { x.b.1 } else { t.shape.text.len() };
        v.push((q, t.x + edit::x_of(t, begin), t.x + edit::x_of(t, end)));
    }
    v
}

/// Text before the cursor, for AutoCorrect: from the start of the paragraph on this page.
pub struct Before {
    pub text: String,
    /// The text really starts the paragraph.
    pub start: bool,
    /// Language of the text at the cursor, as `es-ES`.
    pub lang: String,
    page_idx: usize,
    chunks: Vec<(usize, usize)>,
}

impl WordView {
    /// Unknown word under a point of the screen.
    pub fn misspelling_at(&mut self, x: f32, y: f32) -> Option<(usize, Misspelling)> {
        if self.slides.is_some() {
            return None;
        }
        let p = self.page_pos_at(x, y)?;
        let (page_idx, px, py) = self.in_page(x, y)?;
        let g = self.pages.get(page_idx)?;
        let t = g.texts.get(p.txt)?;
        // It must fall on the text, not beside it.
        let (px, py) = t.flat(px, py);
        if !crate::inside([t.x - 1., t.y, t.w + 2., t.h], px, py) {
            return None;
        }
        let v = self.misspellings.from_page(page_idx, g)?;
        v.iter().find(|e| e.a <= (p.txt, p.byte) && (p.txt, p.byte) <= e.b).map(|e| (page_idx, e.clone()))
    }
    /// For tests: screen point in the middle of misspelling number `n` on the first page.
    #[cfg(test)]
    pub fn misspelling_point(&mut self, n: usize) -> Option<(f32, f32)> {
        let g = self.pages.first()?;
        let e = self.misspellings.from_page(0, g)?.get(n)?.clone();
        let t = &self.pages[0].texts[e.a.0];
        let (ox, oy) = self.origin(0);
        let x = t.x + edit::x_of(t, e.a.1) + 2.;
        Some((ox + x * self.k(), oy + (t.y + t.h / 2.) * self.k()))
    }
    /// For tests: the words marked on the first page.
    #[cfg(test)]
    pub fn marked(&mut self) -> Vec<String> {
        let Some(g) = self.pages.first() else { return vec![] };
        self.misspellings.from_page(0, g).map(|v| v.iter().map(|e| e.word.clone()).collect()).unwrap_or_default()
    }
    /// The paragraph up to the cursor, if there is a cursor in editable text.
    pub fn before_cursor(&self) -> Option<Before> {
        let (_, b) = self.sel.filter(|s| s.0 == s.1 && self.editing.is_some() && self.slides.is_none())?;
        let g = self.pages.get(b.page_idx)?;
        let t = g.texts.get(b.txt).filter(|t| t.source.p != 0 && !t.source.fixed)?;
        let p = t.source.p;
        let mut begin = b.txt;
        while begin > 0 && g.texts[begin - 1].source.p == p {
            begin -= 1;
        }
        // What is struck out is not there any more: the paragraph begins, and its words are, without it.
        let mut struck: Vec<(u32, u32)> = vec![];
        if let Some(q) = self.editing.as_ref().filter(|e| e.ed.doc.has_changes).and_then(|e| e.ed.paragraph(p)) {
            let mut i = 0;
            for r in &q.chunks {
                let end = i + r.content.len() as u32;
                if r.prop.change.as_ref().is_some_and(|c| c.kind == document::RevisionKind::Deleted) {
                    struck.push((i, end));
                }
                i = end;
            }
        }
        let is_struck = |x: &layout::PageText| {
            let i = struck.partition_point(|z| z.1 <= x.source.begin);
            struck.get(i).is_some_and(|z| z.0 <= x.source.begin)
        };
        let mut s = String::new();
        let mut chunks: Vec<(usize, usize)> = vec![];
        let mut first = g.texts[begin].source.begin == 0;
        for q in begin..=b.txt {
            let x = &g.texts[q];
            if is_struck(x) && q < b.txt {
                continue;
            }
            // A field at the beginning: the text after it does not begin the paragraph.
            first &= !chunks.is_empty() || !x.source.fixed;
            if is_struck(x) {
                chunks.push((s.len(), q));
                continue;
            }
            if x.floats() {
                continue;
            }
            if x.source.fixed {
                s.push('\u{1}');
                continue;
            }
            chunks.push((s.len(), q));
            let end = if q == b.txt { b.byte.min(x.shape.text.len()) } else { x.shape.text.len() };
            s.push_str(x.shape.text.get(..end).unwrap_or(""));
            match x.following {
                After::Tab => s.push('\t'),
                After::Line | After::Paragraph if q < b.txt => s.push('\n'),
                _ => {}
            }
        }
        let start = first && !chunks.is_empty();
        let n = t.source.lang;
        let lang = self.misspellings.lang.clone().or_else(|| (n != lang::NO_PROOFING).then(|| lang::name(n)).flatten().map(|x| x.to_string())).unwrap_or_else(|| self.misspellings.usual().to_string());
        // After «Sehr geehrte Frau Müller,» the letter goes on in lower case in these languages.
        let greeting = ["de", "it", "pl"].contains(&lang.split(['-', '_']).next().unwrap_or("")) && g.texts[..begin].iter().rev().map(|x| x.shape.text.trim_end()).find(|x| !x.is_empty()).is_some_and(|x| x.ends_with(','));
        Some(Before { text: s, start: start && !greeting, lang, page_idx: b.page_idx, chunks })
    }
    /// Applies an AutoCorrect change as its own undo step; the cursor stays after what
    /// was typed. Fields in the way (or anything odd) leave the text as it is.
    pub fn apply_autocorrect(&mut self, f: &mut Fonts, a: &Before, c: &::spellcheck::autocorrect::Change) -> Result<bool, String> {
        use ::spellcheck::autocorrect::Style;
        if a.text.get(c.from..c.until).is_none_or(|x| x.contains('\u{1}')) {
            return Ok(false);
        }
        // The end, where the last letter is: what follows may be after something struck out.
        let pos = |x: usize, end: bool| {
            let i = a.chunks.partition_point(|t| if end { t.0 < x } else { t.0 <= x }).saturating_sub(1);
            a.chunks.get(i).map(|t| Pos { page_idx: a.page_idx, txt: t.1, byte: x - t.0 })
        };
        let (Some(sa), Some(sb)) = (pos(c.from, false).and_then(|x| self.position(x)), pos(c.until, c.until > c.from).and_then(|x| self.position(x))) else { return Ok(false) };
        if sa.p != sb.p {
            return Ok(false);
        }
        let format: Vec<document::edit::CharFormat> = match c.style {
            Some(Style::Bold) => vec![document::edit::CharFormat::Bold(true)],
            Some(Style::Underline) => vec![document::edit::CharFormat::Underline(true)],
            None => vec![],
        };
        let (text, link) = (c.text.clone(), c.link.clone());
        self.edit(f, |ed, s| {
            let over_link = ed.is_over_link(s.1);
            ed.close_group();
            let mark = ed.step_mark();
            let before = ed.len(s.1.p) as i64;
            match &link {
                Some(u) => {
                    ed.set_link((sa, sb), u, "")?;
                }
                None => {
                    ed.write((sa, sb), &text, &format)?;
                }
            }
            // A pure insertion («dont» → «don't») would otherwise take the next keys with it.
            ed.close_group();
            // What it grew: with the changes tracked, the letters replaced are still there, struck out.
            let c = document::edit::TextPos { p: s.1.p, i: (s.1.i as i64 + ed.len(s.1.p) as i64 - before).max(0) as u32 };
            // Taken back, writing goes on after it too: what was corrected is not left chosen.
            ed.step_leaves_cursor(mark, (s.1, s.1), (c, c));
            if over_link {
                ed.goes_on_over_link(c);
            }
            Ok((c, c))
        })?;
        Ok(true)
    }
    /// Pages laid out so far, for word completion.
    pub fn laid_out_pages(&self) -> &[Page] {
        &self.pages
    }
    /// Where the cursor is on the screen: x, top, height and text size.
    pub fn completion_point(&self) -> Option<(f32, f32, f32, f32)> {
        let (page_idx, c) = self.cursor()?;
        let t = self.pages.get(page_idx)?.texts.get(self.sel?.1.txt)?;
        let (ox, oy) = self.origin(page_idx);
        let k = self.k();
        Some((ox + c[0] * k, oy + c[1] * k, c[3] * k, t.size * k))
    }
    #[cfg(test)]
    pub fn at_end(&mut self) {
        if let Some(s) = self.editing.as_ref().map(|e| e.ed.final_()) {
            self.set_sel((s, s));
        }
    }
    /// For tests: the document's main XML.
    #[cfg(test)]
    pub fn document_bytes(&mut self) -> Vec<u8> {
        let b = self.bytes().unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        q.part("word/document.xml").unwrap()
    }
    /// The misspelling is still where it was, with the same text.
    fn continues(&self, page_idx: usize, e: &Misspelling) -> bool {
        let Some(g) = self.pages.get(page_idx) else { return false };
        let mut s = String::new();
        for q in e.a.0..=e.b.0 {
            let Some(t) = g.texts.get(q) else { return false };
            let begin = if q == e.a.0 { e.a.1 } else { 0 };
            let end = if q == e.b.0 { e.b.1 } else { t.shape.text.len() };
            s += t.shape.text.get(begin..end.max(begin)).unwrap_or("");
        }
        s == e.word
    }
    /// Selects the word in the document and shows it.
    pub fn select_misspelling(&mut self, page_idx: usize, e: &Misspelling) {
        let a = Pos { page_idx, txt: e.a.0, byte: e.a.1 };
        let b = Pos { page_idx, txt: e.b.0, byte: e.b.1 };
        self.sel = Some((a, b));
        self.reveal_cursor();
    }
    /// The selection in the document is still that word.
    pub fn misspelling_selected(&self, page_idx: usize, e: &Misspelling) -> bool {
        self.sel == Some((Pos { page_idx, txt: e.a.0, byte: e.a.1 }, Pos { page_idx, txt: e.b.0, byte: e.b.1 }))
    }
    /// Replaces the word, as a change that can be undone.
    pub fn change_misspelling(&mut self, f: &mut Fonts, page_idx: usize, e: &Misspelling, fresh: &str) -> Result<(), String> {
        if !self.continues(page_idx, e) {
            return Err("El texto ha cambiado: vuelve a pulsar sobre la palabra".into());
        }
        let a = Pos { page_idx, txt: e.a.0, byte: e.a.1 };
        let b = Pos { page_idx, txt: e.b.0, byte: e.b.1 };
        if self.position(a).is_none() || self.position(b).is_none() {
            return Err("Aquí no se puede cambiar el texto".into());
        }
        self.sel = Some((a, b));
        self.edit(f, |ed, s| ed.write(s, fresh, &[]))
    }
    /// Takes away a word that is the same as the one before, with the spaces between them.
    pub fn remove_repeated(&mut self, f: &mut Fonts, page_idx: usize, e: &Misspelling) -> Result<(), String> {
        let (a, b) = self.misspelling_in_text(page_idx, e)?;
        self.edit(f, |ed, _| {
            let t = ed.logical(a.p);
            let before = t.get(..a.i as usize).ok_or("el texto ha cambiado")?;
            let a = TextPos { i: before.trim_end_matches([' ', '\u{a0}']).len() as u32, ..a };
            ed.write((a, b), "", &[])
        })
    }
    /// Changes a word in the whole document, as one step. Returns in how many places.
    pub fn change_everywhere(&mut self, f: &mut Fonts, page_idx: usize, e: &Misspelling, fresh: &str) -> Result<usize, String> {
        let (a, b) = self.misspelling_in_text(page_idx, e)?;
        let (old, mut n) = (e.word.clone(), 0);
        self.edit(f, |ed, _| {
            let before = ed.logical(a.p).get(..a.i as usize).unwrap_or("").to_string();
            let search = std::mem::replace(&mut ed.search, search::Options { caps: true, word: true, accents: false, ..Default::default() });
            let (format, new_format) = (std::mem::take(&mut ed.format), std::mem::take(&mut ed.new_format));
            let ranges = ed.take_within();
            let earlier = search::Pattern::lines(&old, ed.search).map_or(0, |p| p.find_matches(&before).len());
            let r = ed.replace(&old, fresh, None, (a, b));
            (ed.search, ed.format, ed.new_format) = (search, format, new_format);
            ed.put_within(ranges);
            let r = r?;
            n = r.0;
            // After the one it was asked for, whatever has changed before it.
            let gone = if ed.doc.track_changes { 0 } else { old.len() };
            let t = ed.logical(a.p);
            let mut i = (a.i as usize + earlier * fresh.len() + fresh.len()).saturating_sub(earlier * gone).min(t.len());
            while !t.is_char_boundary(i) {
                i -= 1;
            }
            let c = TextPos { i: i as u32, ..a };
            Ok((c, c))
        })?;
        Ok(n)
    }
    /// Where a word of a page is in the document, if it can be changed.
    fn misspelling_in_text(&self, page_idx: usize, e: &Misspelling) -> Result<(TextPos, TextPos), String> {
        if !self.continues(page_idx, e) {
            return Err("El texto ha cambiado: vuelve a pulsar sobre la palabra".into());
        }
        let at = |x: (usize, usize)| self.position(Pos { page_idx, txt: x.0, byte: x.1 });
        let (a, b) = at(e.a).zip(at(e.b)).ok_or("Aquí no se puede cambiar el texto")?;
        Ok((a, b))
    }
    /// Cursor, or start of the selection.
    pub fn cursor_spot(&self) -> Option<(usize, usize, usize)> {
        self.ordered_sel().map(|s| s.0).or(self.sel.map(|s| s.1)).map(|p| (p.page_idx, p.txt, p.byte))
    }
    /// Next unknown word from one point (page, text, byte) up to another or up to
    /// the end. `Err` if some dictionary is still loading.
    pub fn next_misspelling(&mut self, from: (usize, usize, usize), until: Option<(usize, usize, usize)>) -> Result<Option<(usize, Misspelling)>, ()> {
        let end = until.map_or(self.pages.len(), |h| (h.0 + 1).min(self.pages.len()));
        for i in from.0..end {
            let Some(g) = self.pages.get(i) else { break };
            let Some(v) = self.misspellings.from_page(i, g) else { return Ok(None) };
            let inside = |e: &&Misspelling| (i, e.a.0, e.a.1) >= from && until.is_none_or(|h| (i, e.a.0, e.a.1) < h);
            let found = v.iter().find(inside).cloned();
            // With a half-checked page one could be skipped.
            if !self.misspellings.full(i, g) {
                return Err(());
            }
            if let Some(e) = found {
                return Ok(Some((i, e)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    thread_local! {
        /// Each test has its own personal dictionary: some take the file away when they end.
        pub static OWN_PATH: std::path::PathBuf = testdir::shared_file("spelling").join("personal-dictionary.txt");
    }
    /// Small test dictionary, standing in for the Spanish one.
    pub fn dictionary() -> Dictionary {
        let aff = "SET UTF-8\nTRY aeoinsrtlcdmpuh\nREP 1\nREP on ón\nSFX S Y 1\nSFX S 0 s [aeiou]\n";
        let dict = "12\nhola\nmundo\ncamión\ncasa/S\nprueba/S\ntexto/S\nel\nla\nde\ncon\nuno\ndos\n";
        Dictionary::from_strs(aff, dict).unwrap()
    }
    pub fn test_dict_path() -> std::path::PathBuf {
        personal_dict_path().unwrap()
    }
    pub fn spell_service() -> SharedStr {
        let r = SpellService::shared(None);
        r.lock().unwrap().with_dictionary("es-ES", dictionary());
        r
    }
    fn page(chunks: &[(&str, After, u16)]) -> Page {
        let mut f = render::Fonts::default();
        let c = f.find("Carlito", false, false);
        let mut p = Page { width: 200., height: 100., ..Default::default() };
        let mut x = 0.;
        for (s, following, lang) in chunks {
            let shape = f.shape_text(&c, s);
            let w = shape.width * 10.;
            p.texts.push(PageText { turn: 0, angle: layout::Angle::NONE, x, y: 10., w, h: 12., size: 10., shape, following: *following, source: layout::SourcePos { lang: *lang, ..Default::default() } });
            x += w;
        }
        p
    }
    /// The place of a text that is gone may be given to another one of the same length and as wide.
    #[test]
    fn another_word_in_the_same_place_is_another() {
        let mut p = page(&[("el mundo ", After::Paragraph, 0)]);
        let (at, was) = (Arc::as_ptr(&p.texts[0].shape), fingerprint(&p));
        for other in ["el mumdo ", "el mundo.", "al mundo "] {
            Arc::get_mut(&mut p.texts[0].shape).expect("nobody else has it").text = other.into();
            assert_eq!(Arc::as_ptr(&p.texts[0].shape), at);
            assert_ne!(fingerprint(&p), was, "{other}");
        }
    }
    /// The Spanish dictionary has nothing to say of a Hebrew word.
    #[test]
    fn other_scripts_are_not_mistakes() {
        let r = SpellService::shared(None);
        let mut r = r.lock().unwrap();
        r.with_dictionary("es", dictionary());
        assert!(r.inspect("es", "qwrtz") == Verdict::Wrong && r.inspect("es", "שלום") == Verdict::Unknown);
    }
    fn words(v: &[Misspelling]) -> Vec<&str> {
        v.iter().map(|e| e.word.as_str()).collect()
    }

    /// `Hola` with a drop cap is `H` and `ola`, side by side.
    #[test]
    fn a_word_that_begins_in_a_drop_cap() {
        let r = spell_service();
        let mut r = r.lock().unwrap();
        let mut g = page(&[("H", After::Paragraph, 0), ("ola mundoo", After::Paragraph, 0), ("ola", After::Paragraph, 0)]);
        g.texts[2].y = 60.;
        let mut memo = Paragraphs::default();
        assert_eq!(words(&check_page(&g, &mut r, None, &default_lang(), &mut memo).0), ["ola", "mundoo", "ola"]);
        g.texts[0].h = 36.;
        assert_eq!(words(&check_page(&g, &mut r, None, &default_lang(), &mut memo).0), ["mundoo", "ola"]);
    }

    #[test]
    fn languages_pieces_and_no_checking() {
        let r = spell_service();
        let mut r = r.lock().unwrap();
        r.without_dictionary("en-US");
        let en = lang::number("en-US");
        let es = lang::number("es-ES");
        let g = page(&[
            ("hola camion ", After::Nothing, 0),
            ("cam", After::Nothing, es),
            ("ionn", After::Nothing, es),
            (" mundo", After::Paragraph, 0),
            // Without an English dictionary: not marked.
            ("this is wrongg", After::Paragraph, en),
            ("xyzzy", After::Nothing, lang::NO_PROOFING),
            (" casas ONU 3er pepe@x.es", After::Paragraph, 0),
            // A word replaced with tracked changes.
            ("cas", After::Nothing, lang::NO_PROOFING),
            ("casas", After::Paragraph, 0),
        ]);
        let (v, full) = check_page(&g, &mut r, None, &default_lang(), &mut Paragraphs::default());
        assert!(full);
        assert_eq!(words(&v), ["camion", "camionn"]);
        // The word split across two texts goes from one to the other.
        assert_eq!((v[1].a, v[1].b), ((1, 0), (2, 4)));
        assert_eq!(v[0].lang, "es-ES");
        // With a language chosen for everything, English is also checked with it.
        let (v, _) = check_page(&g, &mut r, Some("es-ES"), &default_lang(), &mut Paragraphs::default());
        assert_eq!(words(&v), ["camion", "camionn", "this", "is", "wrongg"]);
        // Without a dictionary for the chosen one, nothing.
        let (v, _) = check_page(&g, &mut r, Some("zz-ZZ"), &default_lang(), &mut Paragraphs::default());
        assert!(v.is_empty());
        r.active = false;
        assert!(check_page(&g, &mut r, None, &default_lang(), &mut Paragraphs::default()).0.is_empty());
    }

    #[test]
    fn memo_by_page_and_version() {
        let r = spell_service();
        let mut e = Misspellings { rev: Some(r.clone()), ..Default::default() };
        let g = page(&[("hola holaa", After::Paragraph, 0)]);
        assert_eq!(words(e.from_page(0, &g).unwrap()), ["holaa"]);
        assert!(e.full(0, &g));
        // Ignoring changes the version: it is checked again and no longer shows up.
        r.lock().unwrap().ignore("holaa");
        assert!(e.from_page(0, &g).unwrap().is_empty());
        // Another page in the same place (another text) is checked again.
        let g2 = page(&[("hola mundoo", After::Paragraph, 0)]);
        assert_eq!(words(e.from_page(0, &g2).unwrap()), ["mundoo"]);
        // What was added in lowercase also counts with an initial capital.
        let g3 = page(&[("Mundoo", After::Paragraph, 0)]);
        r.lock().unwrap().ignore("mundoo");
        assert!(e.from_page(1, &g3).unwrap().is_empty());
    }

    /// Stands in for the Windows or macOS checker: words with an `x` are wrong.
    struct SystemLike;
    impl ::spellcheck::system::Native for SystemLike {
        fn misspelled(&self, words: &[&str]) -> Vec<bool> {
            words.iter().map(|w| w.contains('x')).collect()
        }
        fn suggest(&self, w: &str, _: usize) -> Vec<String> {
            vec![w.replace('x', "")]
        }
    }

    #[test]
    fn system_checker_answers_later_without_blocking() {
        let c = ::spellcheck::system::Checker::threaded(|| Ok(Box::new(SystemLike) as Box<dyn ::spellcheck::system::Native>)).unwrap();
        let r = SpellService::shared(None);
        r.lock().unwrap().with_dictionary("es-ES", Dictionary::from_checker(c, "system:es-ES"));
        let mut e = Misspellings { rev: Some(r.clone()), ..Default::default() };
        let g = page(&[("hola mxndo casa", After::Paragraph, 0)]);
        // First frame: nothing known yet, nothing marked, the page not kept as checked.
        assert!(e.from_page(0, &g).unwrap().is_empty());
        assert!(!e.full(0, &g));
        let t = Instant::now();
        while r.lock().unwrap().loading() && t.elapsed() < Duration::from_secs(20) {
            r.lock().unwrap().collect();
            std::thread::sleep(Duration::from_millis(1));
        }
        // Next frame: the answers are in and the page is complete.
        assert_eq!(words(e.from_page(0, &g).unwrap()), ["mxndo"]);
        assert!(e.full(0, &g));
        let s = r.lock().unwrap().request_suggestions("es-ES", "mxndo", 5).unwrap().recv().unwrap();
        assert_eq!(s, ["mndo"]);
        // Ignore and the personal dictionary still apply on top.
        r.lock().unwrap().ignore("mxndo");
        assert!(e.from_page(0, &g).unwrap().is_empty());
    }

    #[test]
    fn refreshing_drops_loaded_dictionaries_and_stale_loads() {
        let r = SpellService::shared(None);
        let mut r = r.lock().unwrap();
        r.with_dictionary("qq-QQ", dictionary());
        assert_eq!(r.inspect("qq-QQ", "hola"), Verdict::Bien);
        // Not the whole refresh: other tests use the process-wide thesaurus meanwhile.
        r.drop_loaded();
        // No `qq` dictionary anywhere: the one that was loaded no longer checks.
        assert_eq!(r.inspect("qq-QQ", "hola"), Verdict::Unknown);
        // A load asked for before the change arrives late and is dropped.
        let old = r.epoch - 1;
        r.inbox.lock().unwrap().push(Arrival::Dict("qq_QQ".into(), Ok(Arc::new(dictionary())), Duration::ZERO, old));
        r.collect();
        assert!(!r.dicts.contains_key("qq_QQ"));
    }

    #[test]
    fn waits_for_dictionary_without_storing() {
        // A language that does not exist on the system: neither marked nor waited for.
        let r = SpellService::shared(None);
        let mut e = Misspellings { rev: Some(r.clone()), lang: Some("qq-QQ".into()), ..Default::default() };
        let g = page(&[("holaa", After::Paragraph, 0)]);
        assert!(e.from_page(0, &g).unwrap().is_empty());
        assert!(!r.lock().unwrap().loading());
    }

    #[test]
    fn single_page_performance() {
        let (a, d) = (std::path::Path::new("/usr/share/hunspell/es_ES.aff"), std::path::Path::new("/usr/share/hunspell/es_ES.dic"));
        if !a.exists() {
            return;
        }
        let r = SpellService::shared(None);
        let t = Instant::now();
        r.lock().unwrap().with_dictionary("es-ES", Dictionary::from_files(a, d).unwrap());
        let load_time = t.elapsed();
        let sentence = "El corrector ortográfico revisa el texto mientras escribes y subraya las palabras que no conoce. ";
        // Each paragraph different: the same words in another order.
        let p: Vec<&str> = sentence.split(' ').collect();
        let sentences: Vec<String> = (0..40).map(|i| (0..p.len()).map(|k| p[(k * 7 + i) % p.len()]).collect::<Vec<_>>().join(" ") + " ").collect();
        let chunks: Vec<(&str, After, u16)> = sentences.iter().map(|f| (f.as_str(), After::Paragraph, 0)).collect();
        let g = page(&chunks);
        let mut e = Misspellings { rev: Some(r.clone()), ..Default::default() };
        let t = Instant::now();
        assert!(e.from_page(0, &g).unwrap().is_empty());
        let first_line = t.elapsed();
        let t = Instant::now();
        e.from_page(0, &g);
        let repeated = t.elapsed();
        e.forget();
        let t = Instant::now();
        e.from_page(0, &g);
        let memo_time = t.elapsed();
        // The same page moved: its paragraphs are already seen.
        let mut g2 = g.clone();
        g2.texts.iter_mut().for_each(|t| t.y += 5.);
        let t = Instant::now();
        e.from_page(0, &g2);
        let moved = t.elapsed();
        let t = Instant::now();
        let s = r.lock().unwrap().request_suggestions("es-ES", "ortografico", 5).unwrap().recv().unwrap();
        eprintln!("es_ES: carga {load_time:?}; página de 640 palabras: {first_line:?} la primera vez, {memo_time:?} con las palabras ya vistas, {moved:?} con los párrafos ya vistos, {repeated:?} sin cambios; sugerencias {:?} ({s:?})", t.elapsed());
        assert_eq!(s.first().map(String::as_str), Some("ortográfico"));
    }
}
