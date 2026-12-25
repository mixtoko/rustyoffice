//! Reading a document aloud: a process of its own (`speaker`) has the voices of the system, and
//! here is what it is given, phrase by phrase, and the small bar with its buttons. Pausing is to
//! be quiet and go on later from the same word, and so is another speed or another voice: no
//! system has to know how to do it.
use super::super::spelling::lang_name;
use super::*;
use crate::speaker::{self, speaks, Order, Said, Speech, Voice};
use document::aloud::Course;
use std::collections::VecDeque;
use std::io::{BufRead, Read, Write};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum AloudOp {
    /// Begins, stops for a while and goes on.
    Read,
    /// The same, in the bar.
    Pause,
    /// The next paragraph, or (`true`) the one before.
    Go(bool),
    /// The menus of the bar, and what is chosen in them.
    Speeds,
    Speed(u16),
    Voices,
    /// By its place among the voices; `None`, the one the system gives.
    Voice(Option<u16>),
    End,
    /// On the bar, but on no button.
    Nothing,
}
const fn order(o: AloudOp) -> Action {
    Action::Shared(Cmd::Aloud(o))
}
pub(in crate::ui) fn help(o: AloudOp) -> &'static str {
    match o {
        AloudOp::Pause => "Pausar o seguir leyendo",
        AloudOp::Go(true) => "Párrafo anterior",
        AloudOp::Go(false) => "Párrafo siguiente",
        AloudOp::Speeds => "Velocidad de la voz",
        AloudOp::Voices => "Voz que lee",
        AloudOp::End => "Dejar de leer",
        _ => "",
    }
}
/// Speeds that are offered, where 100 is that of the voice.
const SPEEDS: [u16; 8] = [50, 75, 90, 100, 125, 150, 175, 200];
const SPEED_KEY: &str = "voz_velocidad";
/// Followed by a language: the voice chosen for it.
const VOICE_KEY: &str = "voz_lectura_";
/// How long the service may take to give its voices, and a voice to say something: a long phrase
/// at the slowest speed, if it does not tell its words.
const OPENING: Duration = Duration::from_secs(20);
const SILENCE: Duration = Duration::from_secs(120);
/// Phrases given ahead, so that there is no gap between them.
const AHEAD: usize = 2;
/// News that nobody has looked at, and longest line of one.
const MAX_NEWS: usize = 20_000;
const MAX_LINE: u64 = 4096;

/// What the thread that listens to the process leaves for the window.
#[derive(Default)]
struct Heard {
    news: VecDeque<Said>,
    gone: bool,
    /// The window has been woken and has not looked yet.
    told: bool,
}
type Shared = Arc<Mutex<Heard>>;
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
/// Reads what the process says until it ends.
fn listen(r: impl Read, heard: &Shared, wake: &dyn Fn()) {
    let mut r = std::io::BufReader::new(r);
    let mut l = vec![];
    loop {
        l.clear();
        let whole = (&mut r).take(MAX_LINE).read_until(b'\n', &mut l).is_ok() && l.ends_with(b"\n");
        let mut h = lock(heard);
        h.gone = !whole || h.news.len() >= MAX_NEWS;
        h.news.extend(std::str::from_utf8(&l).ok().filter(|_| whole).and_then(Said::read));
        let (gone, first) = (h.gone, !std::mem::replace(&mut h.told, true));
        drop(h);
        if first {
            wake();
        }
        if gone {
            return;
        }
    }
}
/// The process that speaks. When this goes it has no more orders, and it is quiet and ends by itself.
struct Link {
    heard: Shared,
    orders: Sender<Order>,
}
impl Link {
    fn start(wake: EventSender) -> std::io::Result<Link> {
        use std::process::Stdio;
        let mut c = speaker::command().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (Some(mut input), Some(output)) = (c.stdin.take(), c.stdout.take()) else { return Err(std::io::ErrorKind::BrokenPipe.into()) };
        let (orders, waiting) = channel::<Order>();
        let heard = Shared::default();
        // In a thread: one that does not listen would stop the window. It ends with the orders.
        std::thread::Builder::new().name("voice-out".into()).spawn(move || {
            for x in waiting {
                if input.write_all(x.line().as_bytes()).is_err() {
                    break;
                }
            }
        })?;
        let ours = heard.clone();
        std::thread::Builder::new().name("voice".into()).spawn(move || {
            listen(output, &ours, &|| wake(Event::Aloud));
            let _ = c.wait();
        })?;
        Ok(Link { heard, orders })
    }
    fn say(&self, o: Order) {
        let _ = self.orders.send(o);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    /// It has not given its voices yet.
    Opening,
    Playing,
    Paused,
}
/// A phrase that has been given to the voice.
#[derive(Debug)]
struct Told {
    n: u32,
    /// The phrase, and the byte of it that was the first one.
    i: usize,
    from: usize,
}
struct Session {
    tab: u64,
    version: Option<u64>,
    link: Link,
    course: Course,
    phase: Phase,
    /// The phrase that is being said, and its byte.
    at: (usize, usize),
    told: VecDeque<Told>,
    n: u32,
    voices: Vec<Voice>,
    tastes: Tastes,
    /// The language of what is being said.
    lang: String,
    /// This voice tells where it is. If it does not, the whole phrase is seen.
    words: bool,
    /// It has told some word of this phrase.
    telling: bool,
    /// The view goes to the next word, wherever it is.
    asked: bool,
    /// Already said that a language has no voice.
    lacking: bool,
    heard: Instant,
}
#[derive(Default)]
pub(in crate::ui) struct State {
    session: Option<Session>,
    #[cfg(test)]
    fake: Option<Fakes>,
}
/// In the tests there are no processes: what they would say is given, and what they are told is seen.
#[cfg(test)]
type Fakes = Arc<Mutex<Vec<(Shared, std::sync::mpsc::Receiver<Order>)>>>;

/// What says that there is nothing to speak with, and what to do about it.
const fn missing() -> &'static str {
    if cfg!(windows) {
        "No hay ninguna voz para leer: añade una en Configuración, Hora e idioma, Voz"
    } else if cfg!(target_os = "macos") {
        "No hay ninguna voz para leer: añade una en Ajustes del Sistema, Accesibilidad, Contenido leído"
    } else {
        "No hay ninguna voz para leer: instala speech-dispatcher y una voz, como espeak-ng"
    }
}
/// What has been chosen in the bar, now or another day.
struct Tastes {
    speed: u16,
    /// The voice for each language, by the name of its setting.
    voices: Vec<(String, String)>,
}
impl Tastes {
    fn kept() -> Tastes {
        let s = crate::settings::current();
        let speed = s.value(SPEED_KEY).and_then(|v| v.parse().ok()).filter(|v| SPEEDS.contains(v)).unwrap_or(100);
        Tastes { speed, voices: s.starting(VOICE_KEY).map(|(k, v)| (k.into(), v.into())).collect() }
    }
    /// The voice for a language, if it is still here.
    fn voice<'a>(&self, v: &'a [Voice], lang: &str) -> Option<&'a Voice> {
        let k = voice_key(lang);
        let id = &self.voices.iter().find(|x| x.0 == k)?.1;
        v.iter().find(|v| v.id == *id && speaks(&v.lang, lang))
    }
}
fn voice_key(lang: &str) -> String {
    format!("{VOICE_KEY}{}", lang.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase())
}
/// The language to ask for, or that of always if none speaks that one, and whether it is so.
fn spoken(v: &[Voice], lang: &str) -> (String, bool) {
    if v.iter().any(|v| speaks(&v.lang, lang)) {
        return (lang.into(), true);
    }
    let usual = crate::word_view::spelling::default_lang().replace('_', "-");
    (if v.iter().any(|v| speaks(&v.lang, &usual)) { usual } else { String::new() }, false)
}

impl Session {
    /// Gives it phrases until it has enough. `false`: there is nothing left to say.
    fn feed(&mut self, v: &crate::word_view::WordView) -> bool {
        let Some(e) = v.editor() else { return false };
        while self.phase == Phase::Playing && self.told.len() < AHEAD {
            let (i, from) = self.told.back().map_or(self.at, |t| (t.i + 1, 0));
            let Some(f) = self.course.get(&e.doc, i, &|s| v.shown_at(s)) else { break };
            let lang = document::lang::name(f.lang).map_or_else(|| crate::word_view::spelling::default_lang().replace('_', "-"), |l| l.to_string());
            let (lang, _) = spoken(&self.voices, &lang);
            let voice = self.tastes.voice(&self.voices, &lang).map(|v| v.id.clone()).unwrap_or_default();
            let text = f.text.get(from..).unwrap_or("").to_string();
            self.n += 1;
            self.told.push_back(Told { n: self.n, i, from });
            self.link.say(Order::Say(Speech { n: self.n, speed: self.tastes.speed.into(), lang, voice, text }));
        }
        !self.told.is_empty() || self.phase != Phase::Playing
    }
    fn quiet(&mut self) {
        if !self.told.is_empty() {
            self.told.clear();
            self.link.say(Order::Stop);
        }
    }
    /// From where it is, with another voice, or after a pause.
    fn again(&mut self) {
        self.quiet();
        self.heard = Instant::now();
    }
    /// What to paint: the word, or the phrase if the voice does not tell.
    fn word(&mut self, v: &crate::word_view::WordView) -> Option<(document::edit::TextPos, document::edit::TextPos)> {
        let e = v.editor()?;
        let (i, at) = self.at;
        let f = self.course.get(&e.doc, i, &|s| v.shown_at(s))?;
        if !self.words {
            return f.source(0, f.text.len());
        }
        let (a, b) = f.words(at).next()?;
        // Without the commas and quotes around it, unless there is nothing else.
        let w = &f.text[a..b];
        let mark = |c: char| !c.is_alphanumeric();
        let (from, len) = (w.len() - w.trim_start_matches(mark).len(), w.trim_matches(mark).len());
        if len == 0 { f.source(a, b) } else { f.source(a + from, a + from + len) }
    }
}

impl App {
    fn aloud_view(&self, id: u64) -> Option<&crate::word_view::WordView> {
        match &self.tabs.iter().find(|p| p.id == id)?.view {
            View::Word(v) => Some(v),
            _ => None,
        }
    }
    pub(super) fn aloud_op(&mut self, o: AloudOp) {
        match o {
            AloudOp::Read | AloudOp::Pause => {
                let Some(s) = &mut self.shared.aloud.session else {
                    if let Err(e) = self.read_aloud() {
                        self.notify(e);
                    }
                    return;
                };
                match s.phase {
                    Phase::Opening => {}
                    Phase::Playing => {
                        s.quiet();
                        s.phase = Phase::Paused;
                    }
                    Phase::Paused => {
                        (s.phase, s.asked) = (Phase::Playing, true);
                        s.again();
                    }
                }
            }
            AloudOp::Go(back) => self.aloud_go(back),
            AloudOp::Speeds => {
                let Some(now) = self.shared.aloud.session.as_ref().map(|s| s.tastes.speed) else { return };
                let v = SPEEDS.iter().map(|&n| op(format!("{}{n} %", if n == now { "✓ " } else { "     " }), "", order(AloudOp::Speed(n)))).collect();
                self.aloud_menu(o, v);
            }
            AloudOp::Voices => {
                let Some(s) = &self.shared.aloud.session else { return };
                let lang = &s.lang;
                let now = s.tastes.voice(&s.voices, lang).map(|v| v.id.as_str());
                let mark = |on: bool, s: &str| format!("{}{s}", if on { "✓ " } else { "     " });
                let mut v = vec![op(mark(now.is_none(), crate::lang::tr("Voz del sistema")), "", order(AloudOp::Voice(None))), rule()];
                // Of the same country first.
                let ours = || s.voices.iter().enumerate().filter(|x| speaks(&x.1.lang, lang));
                let same = |x: &(usize, &Voice)| x.1.lang.eq_ignore_ascii_case(lang);
                v.extend(ours().filter(same).chain(ours().filter(|x| !same(x))).take(40).map(|(i, x)| op(mark(now == Some(&x.id), &format!("{} ({})", x.name, x.lang)), "", order(AloudOp::Voice(Some(i as u16))))));
                self.aloud_menu(o, v);
            }
            AloudOp::Speed(n) => {
                let _ = crate::settings::change(|a| a.set(SPEED_KEY, n.to_string()));
                if let Some(s) = &mut self.shared.aloud.session {
                    s.tastes.speed = n;
                }
                self.aloud_changed();
            }
            AloudOp::Voice(i) => {
                let Some(s) = &mut self.shared.aloud.session else { return };
                let id = i.and_then(|i| s.voices.get(i as usize)).map(|v| v.id.clone());
                let k = voice_key(&s.lang);
                s.tastes.voices.retain(|x| x.0 != k);
                s.tastes.voices.extend(id.iter().map(|id| (k.clone(), id.clone())));
                let _ = crate::settings::change(|a| match &id {
                    Some(id) => a.set(&k, id),
                    None => a.remove(&k),
                });
                self.aloud_changed();
            }
            AloudOp::End => drop(self.aloud_ends()),
            AloudOp::Nothing => {}
        }
    }
    fn aloud_menu(&mut self, o: AloudOp, v: Vec<bar::Choice>) {
        let c = self.areas.iter().find(|z| z.1 == order(o)).map_or([0.; 4], |z| z.0);
        self.open_menu(c[0], c[1] + c[3] + 1., v);
    }
    /// What it was saying, as it is asked for now.
    fn aloud_changed(&mut self) {
        if let Some(s) = self.shared.aloud.session.as_mut().filter(|s| s.phase == Phase::Playing) {
            s.again();
        }
    }
    fn aloud_go(&mut self, back: bool) {
        let Some(mut s) = self.shared.aloud.session.take() else { return };
        if let Some((v, e)) = self.aloud_view(s.tab).and_then(|v| Some((v, v.editor()?))) {
            let shown = |s| v.shown_at(s);
            let (i, at) = s.at;
            if back {
                // A word or two in, it is still the start.
                let far = s.course.get(&e.doc, i, &shown).is_some_and(|f| f.words(0).take_while(|w| w.0 < at).count() > 2);
                s.at = (s.course.before(&e.doc, i, far, &shown).0, 0);
            } else if let Some(k) = s.course.after(&e.doc, i, &shown) {
                s.at = (k, 0);
            }
            s.asked = true;
            s.again();
        }
        self.shared.aloud.session = Some(s);
    }
    /// Begins to read what is selected, or from the cursor.
    fn read_aloud(&mut self) -> Result<(), String> {
        if !matches!(self.view(), Some(View::Word(_))) {
            return Ok(());
        }
        // Also in a document that is only to be read.
        self.load_word()?;
        let tab = self.tabs[self.current].id;
        let v = self.aloud_view(tab).ok_or("no es un documento")?;
        let e = v.editor().ok_or("no es un documento")?;
        const NOTHING: &str = "Aquí no hay texto que leer";
        let s = v.to_read().ok_or(NOTHING)?;
        let shown = |s| v.shown_at(s);
        let (mut course, i, at) = Course::new(&e.doc, s.from, s.until, s.only.as_ref(), &shown).ok_or(NOTHING)?;
        // From the start of the word, unless that is what is selected.
        let at = if s.until.is_some() { at } else { course.get(&e.doc, i, &shown).map_or(0, |f| f.word_start(at)) };
        course.get(&e.doc, i, &shown).ok_or(NOTHING)?;
        let version = v.version();
        let Some(link) = self.aloud_link() else { return Err(missing().into()) };
        self.shared.aloud.session = Some(Session { tab, version, link, course, phase: Phase::Opening, at: (i, at), told: VecDeque::new(), n: 0, voices: vec![], tastes: Tastes::kept(), lang: String::new(), words: true, telling: false, asked: true, lacking: false, heard: Instant::now() });
        Ok(())
    }
    #[cfg(not(test))]
    fn aloud_link(&self) -> Option<Link> {
        // Nobody to read for: a capture.
        if !speaker::wanted(super::super::slides::sound::audible()) {
            return None;
        }
        Link::start(self.sender.clone()).ok()
    }
    #[cfg(test)]
    fn aloud_link(&self) -> Option<Link> {
        let _ = (Link::start as fn(_) -> _, speaker::wanted as fn(_) -> _);
        let (orders, r) = channel();
        let heard = Shared::default();
        lock(self.shared.aloud.fake.as_ref()?).push((heard.clone(), r));
        Some(Link { heard, orders })
    }
    /// Quiet. Whether it was reading.
    pub(in crate::ui) fn aloud_ends(&mut self) -> bool {
        let Some(s) = self.shared.aloud.session.take() else { return false };
        s.link.say(Order::Stop);
        if let Some(View::Word(v)) = self.tabs.iter_mut().find(|p| p.id == s.tab).map(|p| &mut p.view) {
            v.say_word(None, false);
        }
        true
    }
    /// When to look at it, if it says nothing.
    pub(in crate::ui) fn aloud_tick(&self) -> Option<Instant> {
        let s = self.shared.aloud.session.as_ref()?;
        match s.phase {
            Phase::Opening => Some(s.heard + OPENING),
            Phase::Playing => Some(s.heard + SILENCE),
            Phase::Paused => None,
        }
    }
    /// Before each painting: what the voice has said, and what it has to say next.
    pub(in crate::ui) fn aloud_goes_on(&mut self) {
        let Some(s) = &self.shared.aloud.session else { return };
        // It ends with its document, when another one is in view, and when something is written.
        let here = self.tabs.get(self.current).is_some_and(|p| p.id == s.tab && !p.is_loading);
        if !here || self.aloud_view(s.tab).is_none_or(|v| v.version() != s.version || v.version().is_none()) {
            self.aloud_ends();
            return;
        }
        let r = self.aloud_news();
        if let Err(e) = r {
            self.aloud_ends();
            if !e.is_empty() {
                self.notify(e);
            }
        }
    }
    /// An error is why it ends; empty, because everything has been said.
    fn aloud_news(&mut self) -> Result<(), String> {
        const BROKEN: &str = "La voz del sistema ha dejado de funcionar";
        let Some(mut s) = self.shared.aloud.session.take() else { return Ok(()) };
        let (news, gone) = {
            let mut h = lock(&s.link.heard);
            h.told = false;
            (std::mem::take(&mut h.news), h.gone)
        };
        if !news.is_empty() {
            s.heard = Instant::now();
        }
        let mut moved = false;
        let mut end = None;
        for x in news {
            let of = |s: &Session, n: u32| s.told.iter().position(|t| t.n == n);
            match x {
                Said::Voice(v) => s.voices.push(v),
                Said::Ready if s.phase == Phase::Opening => s.phase = Phase::Playing,
                Said::Ready => {}
                Said::Missing => end = Some(missing().to_string()),
                Said::Broken => end = Some(BROKEN.into()),
                Said::Began(n) => {
                    if let Some(k) = of(&s, n) {
                        s.told.drain(..k);
                        s.at = (s.told[0].i, s.told[0].from);
                        (s.telling, moved) = (false, true);
                    }
                }
                Said::Word(n, at) => {
                    if let Some(k) = of(&s, n) {
                        s.told.drain(..k);
                        s.at = (s.told[0].i, s.told[0].from.saturating_add(at));
                        (s.words, s.telling, moved) = (true, true, true);
                    }
                }
                Said::Ended(n) => {
                    if let Some(k) = of(&s, n) {
                        s.told.drain(..=k);
                        // Not a word of all of it: this voice does not tell.
                        s.words = s.telling;
                        s.at = s.told.front().map_or((s.at.0 + 1, 0), |t| (t.i, t.from));
                    }
                }
            }
        }
        let quiet = s.heard.elapsed();
        let late = match s.phase {
            Phase::Opening => quiet >= OPENING,
            Phase::Playing => quiet >= SILENCE,
            Phase::Paused => false,
        };
        if late {
            end = end.or(Some("La voz del sistema no contesta".into()));
        } else if gone {
            end = end.or(Some(BROKEN.into()));
        }
        if let Some(e) = end {
            self.shared.aloud.session = Some(s);
            return Err(e);
        }
        let mut lacks = None;
        if s.phase != Phase::Opening {
            let Some(v) = self.aloud_view(s.tab) else { return Ok(()) };
            let left = s.feed(v);
            if !left {
                self.shared.aloud.session = Some(s);
                return Err(String::new());
            }
            // The language of the phrase it is at, for the list of voices and to say that there is none.
            let own = v.editor().and_then(|e| s.course.get(&e.doc, s.at.0, &|p| v.shown_at(p))).and_then(|f| document::lang::name(f.lang)).map_or_else(|| crate::word_view::spelling::default_lang().replace('_', "-"), |l| l.to_string());
            let (lang, there) = spoken(&s.voices, &own);
            s.lang = lang;
            if !there && !std::mem::replace(&mut s.lacking, true) {
                lacks = Some(own);
            }
            if moved || s.asked {
                let word = s.word(v);
                let asked = std::mem::take(&mut s.asked);
                if let Some(View::Word(v)) = self.tabs.iter_mut().find(|p| p.id == s.tab).map(|p| &mut p.view) {
                    v.say_word(word, asked);
                }
            }
        }
        self.shared.aloud.session = Some(s);
        if let Some(l) = lacks {
            self.notify(trf!("No hay ninguna voz en este idioma ({}): se lee con la de siempre", lang_name(&l)));
        }
        Ok(())
    }
    pub(in crate::ui) fn paint_aloud(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        let Some(s) = &self.shared.aloud.session else { return };
        let (phase, lang) = (s.phase, s.lang.clone());
        let voice = s.tastes.voice(&s.voices, &lang).map_or_else(|| crate::lang::tr("Voz del sistema").to_string(), |v| v.name.clone());
        const H: f32 = 34.;
        const B: f32 = 30.;
        let [cx, cy, cw, ch] = self.whole();
        let speed = format!("{} %", s.tastes.speed);
        let sw = self.raw_width(&speed, SIZE, false) + 20.;
        let opening = phase == Phase::Opening;
        let voice = if opening { crate::lang::tr("Buscando las voces…").to_string() } else { voice };
        let vw = (self.raw_width(&voice, SIZE, false) + 20.).min(170.).min((aw - 4. * B - sw - 40.).max(40.));
        let w = 4. * B + sw + vw + 12.;
        let (x, y) = ((cx + (cw - w) / 2.).max(2.), (cy + ch - H - 14.).max(cy));
        o.push(Command::Overlay { x: x + 2., y: y + 2., w, h: H, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w, h: H, color: t.bar });
        o.extend(render::frame(x, y, w, H, 1., t.line));
        self.areas.push(([x, y, w, H], order(AloudOp::Nothing)));
        let (y, h, m) = (y + 2., H - 4., y + H / 2.);
        let mut x = x + 4.;
        for a in [AloudOp::Go(true), AloudOp::Pause, AloudOp::Go(false), AloudOp::Speeds, AloudOp::Voices, AloudOp::End] {
            let w = match a {
                AloudOp::Speeds => sw,
                AloudOp::Voices => vw + 4.,
                _ => B,
            };
            let c = [x, y, w, h];
            if inside(c, self.mouse.0, self.mouse.1) && !(opening && a == AloudOp::Voices) {
                o.push(Command::Rect { x, y, w, h, color: t.over });
            }
            let i = x + w / 2.;
            let arrow = |o: &mut Vec<Command>, x: f32, d: f32| o.push(Command::Polygon { points: vec![(x - 4. * d, m - 5.5), (x + 4. * d, m), (x - 4. * d, m + 5.5)], color: t.text });
            match a {
                AloudOp::Go(back) => {
                    let d = if back { -1. } else { 1. };
                    arrow(o, i - d, d);
                    o.push(Command::Rect { x: i + 4. * d - 1., y: m - 5.5, w: 2., h: 11., color: t.text });
                }
                AloudOp::Pause if phase == Phase::Paused => o.push(Command::Polygon { points: vec![(i - 5., m - 7.), (i + 7., m), (i - 5., m + 7.)], color: t.text }),
                AloudOp::Pause => o.extend([-5., 2.].map(|d| Command::Rect { x: i + d, y: m - 7., w: 3.5, h: 14., color: if opening { t.muted } else { t.text } })),
                AloudOp::Speeds => drop(self.raw_label(o, &speed, x + 10., m, SIZE, t.text, false)),
                AloudOp::Voices => self.raw_clipped(o, &voice, x + 10., m, w - 16., SIZE, if opening { t.muted } else { t.text }),
                _ => App::cross(o, i, m, 4.5, t.text),
            }
            if !(opening && a == AloudOp::Voices) {
                self.areas.push((c, order(a)));
            }
            x += w;
        }
    }
}

#[cfg(test)]
#[path = "aloud_tests.rs"]
mod tests;
