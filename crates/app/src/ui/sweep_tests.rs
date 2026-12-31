//! Goes through the whole interface as somebody trying every button would: each button of the
//! bars, each entry of its menus, each dialog and what opens from it. Whatever is on screen must
//! be whole: nothing outside the window, no text over another or wider than its place, in any
//! language. A dialog or a menu that is added is looked at without writing anything here.
use super::*;
use crate::lang::{self, Lang};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver};

// ---------- What painting notes ----------

#[derive(Clone, Debug)]
struct Text {
    c: Rect,
    s: String,
    /// How many areas there were: which layer it belongs to.
    seq: usize,
}
#[derive(Default)]
struct Notes {
    texts: Vec<Text>,
    /// Strings of the interface that did not fit and were cut short.
    cut: Vec<(String, usize)>,
    /// Rectangles that hide what is under them, in order, and where each text goes among them.
    rects: Vec<(Rect, u32)>,
    /// Position, colour, how many rectangles were under it, and the part of the window it is held to.
    colors: Vec<(f32, f32, u32, usize, Rect)>,
    /// Boxes of dialogs and menus: the ones with a shadow.
    panels: Vec<Rect>,
    /// The letters drawn, and where.
    letters: Vec<(f32, f32, String)>,
}
thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static NOTES: RefCell<Notes> = RefCell::default();
}
/// What is wrong in what `paint` draws; it returns its areas and the colour of what is off.
pub(crate) fn look_at<A: std::fmt::Debug>(w: f32, h: f32, paint: impl FnOnce() -> (Vec<(Rect, A)>, u32)) -> Vec<(&'static str, String)> {
    NOTES.with(|n| *n.borrow_mut() = Notes::default());
    ON.set(true);
    let (areas, off) = paint();
    ON.set(false);
    let n = NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()));
    faults(&areas, [0.; 4], off, &n, 1, w, h)
}
fn note(f: impl FnOnce(&mut Notes)) {
    if ON.get() {
        NOTES.with(|n| f(&mut n.borrow_mut()));
    }
}
/// `y` is the centre.
pub(crate) fn text(s: &str, x: f32, y: f32, w: f32, size: f32, seq: usize) {
    if !s.trim().is_empty() {
        note(|n| n.texts.push(Text { c: [x, y - size * 0.5, w, size], s: s.to_string(), seq }));
    }
}
pub(crate) fn cut(s: &str, seq: usize) {
    // What the document or the user wrote may be cut; what we wrote may not. «lambda» is a Greek
    // letter to us, and to the function wizard an argument that the engine names.
    if s == "lambda" {
        return;
    }
    if lang::in_language(Lang::De, s) != s || lang::in_language(Lang::En, s) != s {
        note(|n| n.cut.push((lang::tr(s).to_string(), seq)));
    }
}
pub(crate) fn painted(o: &[Command]) {
    note(|n| {
        let mut shadow = false;
        let mut clips = vec![[-1e6, -1e6, 2e6, 2e6]];
        for c in o {
            match c {
                Command::Overlay { alpha, .. } if *alpha == 0.18 => shadow = true,
                Command::Rect { x, y, w, h, color } => {
                    if std::mem::take(&mut shadow) {
                        n.panels.push(common([*x, *y, *w, *h], clips[clips.len() - 1]));
                    }
                    n.rects.push((common([*x, *y, *w, *h], clips[clips.len() - 1]), *color));
                }
                Command::Text { x, y, color, size, shape, .. } => {
                    n.colors.push((*x, *y - size * 0.3, *color, n.rects.len(), clips[clips.len() - 1]));
                    n.letters.push((*x, *y, shape.text.to_string()));
                }
                Command::Clip { x, y, w, h } => clips.push(common(clips[clips.len() - 1], [*x, *y, *w, *h])),
                Command::EndClip if clips.len() > 1 => drop(clips.pop()),
                _ => {}
            }
        }
    });
}

// ---------- What is wrong with it ----------

fn across(a: Rect, b: Rect) -> (f32, f32) {
    ((a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]), (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]))
}
/// The part that both have.
fn common(a: Rect, b: Rect) -> Rect {
    let (w, h) = across(a, b);
    [a[0].max(b[0]), a[1].max(b[1]), w.max(0.), h.max(0.)]
}
fn within(a: Rect, b: Rect, by: f32) -> bool {
    a[0] >= b[0] - by && a[1] >= b[1] - by && a[0] + a[2] <= b[0] + b[2] + by && a[1] + a[3] <= b[1] + b[3] + by
}
fn luminance(c: u32) -> f32 {
    let f = |k: u32| {
        let v = (c >> k & 255) as f32 / 255.;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
}
fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// First area of the layer in front: a menu or a dialog starts by covering the whole window.
fn front<A>(areas: &[(Rect, A)], w: f32, h: f32) -> usize {
    areas.iter().rposition(|z| z.0[0] <= 0. && z.0[1] <= 0. && z.0[2] >= w && z.0[3] >= h).map_or(0, |i| i + 1)
}
/// What is wrong on screen: kind and detail.
fn faults<A: std::fmt::Debug>(all: &[(Rect, A)], content: Rect, off: u32, n: &Notes, menus: usize, w: f32, h: f32) -> Vec<(&'static str, String)> {
    let mut v = vec![];
    let from = front(all, w, h);
    let window = [0., 0., w, h];
    // Texts of the document in view follow their own rules.
    // They were drawn in the order they were noted, but for the odd one that goes in later.
    let mut next = 0;
    let mut of = |t: &Text| {
        let is = |k: &(f32, f32, u32, usize, Rect)| (k.0 - t.c[0]).abs() < 0.1 && (k.1 - t.c[1] - t.c[3] / 2.).abs() < 6.;
        let i = n.colors[next..].iter().position(is).map(|i| i + next);
        next = i.map_or(next, |i| i + 1);
        i.or_else(|| n.colors.iter().rposition(is)).map(|i| n.colors[i])
    };
    let seen: Vec<(Text, Option<(f32, f32, u32, usize, Rect, f32)>)> = n
        .texts
        .iter()
        .filter_map(|t| {
            let k = of(t);
            let c = k.map_or(t.c, |k| common(t.c, k.4));
            (c[2] > 0. && c[3] > t.c[3] / 2.).then(|| (Text { c, ..t.clone() }, k.map(|k| (k.0, k.1, k.2, k.3, k.4, t.c[2]))))
        })
        .collect();
    let drawn: Vec<_> = seen.iter().filter(|(t, _)| t.seq >= from && (from > 0 || across(t.c, content).0 <= 1. || across(t.c, content).1 <= 1.)).collect();
    // In a narrow window the box to search and its list go over the side panels until they are closed.
    let over: Vec<(usize, Rect)> = all.iter().enumerate().skip(from).filter(|(_, z)| w < 800. && z.0[3] > 30. && ["TextField(Search)", "Herr(FindAll)"].contains(&format!("{:?}", z.1).as_str())).map(|(i, z)| (i, z.0)).collect();
    let hit = |i: usize, c: Rect| over.iter().any(|(k, b)| i < *k && across(c, *b).0 > 0. && across(c, *b).1 > 0.);
    let drawn: Vec<_> = drawn.into_iter().filter(|(t, _)| !hit(t.seq.saturating_sub(1), t.c)).collect();
    let texts: Vec<&Text> = drawn.iter().map(|x| &x.0).collect();
    let areas: Vec<&(Rect, A)> = all.iter().enumerate().skip(from).filter(|(i, z)| !hit(*i, z.0)).map(|x| x.1).collect();
    for (c, a) in &areas {
        if !within(*c, window, 1.) {
            v.push(("button outside the window", format!("{a:?} {c:?}")));
        }
    }
    for (i, (c, a)) in areas.iter().enumerate() {
        for (d, b) in &areas[i + 1..] {
            let (x, y) = across(*c, *d);
            if x > 2. && y > 2. && !within(*c, *d, 1.) && !within(*d, *c, 1.) {
                v.push(("buttons over each other", format!("{a:?} {c:?} / {b:?} {d:?}")));
            }
        }
    }
    // Not the ones inside another, such as a sheet of paper in a dialog. A menu inside another
    // has that one still in view.
    let whole = (0..n.panels.len()).rev().filter(|&i| !n.panels[..i].iter().any(|q| within(n.panels[i], *q, 0.)));
    let panels: Vec<&Rect> = whole.take(menus.max(1)).map(|i| &n.panels[i]).filter(|_| from > 0).collect();
    for (i, t) in texts.iter().enumerate() {
        if !within(t.c, window, 1.) {
            v.push(("text outside the window", format!("{:?} {:?}", t.s, t.c)));
        } else if let Some(p) = panels.first().filter(|_| !panels.iter().any(|p| within(t.c, **p, 1.))) {
            v.push(("text outside its dialog", format!("{:?} {:?} {p:?}", t.s, t.c)));
        }
        for u in &texts[i + 1..] {
            let (x, y) = across(t.c, u.c);
            // The figures of the icon of numbered lists are smaller than any text.
            if x > 1. && y > 1.5 && t.c[3] > 8. {
                v.push(("text over text", format!("{:?} {:?} / {:?} {:?}", t.s, t.c, u.s, u.c)));
            }
        }
        // The smallest area where it starts is its button.
        let (x, y) = (t.c[0] + 1., t.c[1] + t.c[3] / 2.);
        if let Some((c, a)) = areas.iter().filter(|z| inside(z.0, x, y)).min_by(|a, b| (a.0[2] * a.0[3]).total_cmp(&(b.0[2] * b.0[3]))) {
            if t.c[0] + t.c[2] > c[0] + c[2] + 1. {
                v.push(("text wider than its button", format!("{:?} {:?} {a:?} {c:?}", t.s, t.c)));
            }
        }
        // It must not run into the next one either.
        if let Some((c, a)) = areas.iter().find(|z| !inside(z.0, x, y) && z.0[0] > x && inside(z.0, t.c[0] + t.c[2] - 2., y)) {
            v.push(("text under a button", format!("{:?} {:?} {a:?} {c:?}", t.s, t.c)));
        }
    }
    for (t, ink) in &drawn {
        // Its width is already that of what is seen.
        if ink.is_some_and(|k| k.5 > t.c[2] + 2.) {
            v.push(("text cut at the side", format!("{:?} {:?}", t.s, t.c)));
        }
    }
    v.extend(n.cut.iter().filter(|c| c.1 >= from).map(|c| ("text cut short", c.0.clone())));
    for (t2, ink) in &drawn {
        let Some((x, y, color, under, ..)) = *ink else { continue };
        if color != off {
            if let Some(b) = n.rects[..under].iter().rev().find(|r| inside(r.0, x + 1., y)) {
                let k = contrast(color, b.1);
                // The samples of the styles of a shape have the colours of the document.
                if k < 4.5 && t2.s != "Abc" {
                    v.push(("little contrast", format!("{:?} {color:06x} on {:06x}: {k:.1}", t2.s, b.1)));
                }
            }
        }
        if let Some(r) = n.rects[under..].iter().find(|r| across(r.0, t2.c).0 > 2. && across(r.0, t2.c).1 > 3.) {
            v.push(("text covered", format!("{:?} {:?} by {:?}", t2.s, t2.c, r.0)));
        }
    }
    v
}

// ---------- The walk ----------

#[derive(Clone, Debug)]
enum Step {
    Press(Action),
    Right(f32, f32),
}
struct Walk {
    app: App,
    rx: Receiver<Event>,
    px: Vec<u32>,
    size: (usize, usize),
    /// The list of colours was gone through with the keyboard.
    colors_seen: bool,
}
impl Walk {
    fn new(make: fn(&mut Walk), size: (usize, usize), dark: bool) -> Walk {
        let (tx, rx) = channel();
        let tx = std::sync::Mutex::new(tx);
        let mut w = Walk { app: App::fresh(Arc::new(move |e| drop(tx.lock().map(|t| t.send(e)))), dark), rx, px: vec![0; size.0 * size.1], size, colors_seen: false };
        make(&mut w);
        w.settle();
        w
    }
    fn paint(&mut self, e: f32) {
        self.app.paint(&mut self.px, self.size.0, self.size.1, e);
    }
    fn resize(&mut self, size: (usize, usize)) {
        self.size = size;
        self.px = vec![0; size.0 * size.1];
    }
    fn settle(&mut self) {
        self.paint(1.);
        while self.app.is_loading() || self.app.waits_for_printers() {
            let Ok(e) = self.rx.recv_timeout(std::time::Duration::from_secs(60)) else { panic!("still loading") };
            self.app.handle_event(e);
        }
        while let Ok(e) = self.rx.try_recv() {
            self.app.handle_event(e);
        }
        self.paint(1.);
    }
    fn typed(&mut self, s: &str) {
        for c in s.chars() {
            match c {
                '\n' => self.app.key(Key::Enter, Mods::default(), None),
                '\t' => self.app.key(Key::Tab, Mods::default(), None),
                c => self.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string())),
            };
        }
        self.settle();
    }
    fn step(&mut self, s: &Step) -> bool {
        match s {
            Step::Press(a) => {
                let Some(c) = self.app.areas.iter().rev().find(|z| z.1 == *a).map(|z| z.0) else { return false };
                let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
                self.app.move_to(x, y);
                self.app.press(x, y, Mods::default(), 1);
                self.app.release(x, y);
            }
            Step::Right(x, y) => self.app.right_click(*x, *y),
        }
        self.app.move_to(-9., -9.);
        self.settle();
        true
    }
    /// Paints it once more and says what is wrong and what can be read in the layer in front.
    fn look(&mut self, e: f32) -> (Vec<(&'static str, String)>, Vec<String>, Option<Rect>) {
        NOTES.with(|n| *n.borrow_mut() = Notes::default());
        ON.set(true);
        self.paint(e);
        ON.set(false);
        let n = NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()));
        let (w, h) = (self.size.0 as f32 / e, self.size.1 as f32 / e);
        let from = front(&self.app.areas, w, h);
        let panel = n.panels.iter().copied().max_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3])));
        (faults(&self.app.areas, self.app.content, bar::half(self.app.theme().line, self.app.theme().muted), &n, self.app.menu_levels.len(), w, h), n.texts.into_iter().filter(|t| t.seq >= from).map(|t| t.s).collect(), panel)
    }
    /// What a screen reader would not know of what is on screen.
    fn untold(&mut self) -> Vec<(&'static str, String)> {
        NOTES.with(|n| *n.borrow_mut() = Notes::default());
        crate::a11y::set_on(true);
        ON.set(true);
        self.paint(1.);
        ON.set(false);
        let n = NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()));
        let v = access::untold(&mut self.app, &n.letters);
        crate::a11y::set_on(false);
        v
    }
    /// Saves what is in front, in `d`.
    fn shot(&self, d: &std::path::Path, name: &str, e: f32, panel: Option<Rect>) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let [x, y, cw, ch] = common(panel.map_or([0., 0., 9999., 9999.], |p| [p[0] - 6., p[1] - 6., p[2] + 12., p[3] + 12.].map(|v| v * e)), [0., 0., w, h]).map(|v| v as usize);
        let px: Vec<u8> = (y..y + ch).flat_map(|r| &self.px[r * self.size.0 + x..r * self.size.0 + x + cw]).flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        let f = d.join(format!("{name}-{cw}x{ch}.raw"));
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, px);
    }
    /// What can be pressed in the layer in front, a few of each kind.
    fn presses(&self) -> Vec<Action> {
        let from = front(&self.app.areas, self.size.0 as f32, self.size.1 as f32);
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut v: Vec<Action> = vec![];
        for (_, a) in &self.app.areas[from..] {
            let s = format!("{a:?}");
            // Leaves this program, stops the walk or changes how the rest looks.
            if v.contains(a) || ["Libreoffice", "Theme", "CloseMenu", "MenuOff", "Tab(", "Mail)", "Close", "Ribbon(Use", "Ribbon(Fold", "Ribbon(Close"].iter().any(|x| s.starts_with(x) || s == format!("Shared({x}")) {
                continue;
            }
            let few = if s.starts_with("Menus") || s.starts_with("Ribbon") { 99 } else if s.contains("Choose") { 12 } else { 3 };
            let k = seen.entry(s.chars().filter(|c| !c.is_ascii_digit()).collect()).or_default();
            *k += 1;
            if *k <= few {
                v.push(*a);
            }
        }
        v
    }
}

fn writer(w: &mut Walk) {
    w.app.suite.component = crate::component::Component::Writer;
    w.app.new_document();
    w.settle();
    w.typed("Informe\nUna frase con palabras.\n");
}
fn calc(w: &mut Walk) {
    w.app.suite.component = crate::component::Component::Calc;
    w.app.new_workbook();
    w.settle();
    w.typed("Mes\tVentas\nEnero\t10\nFebrero\t20\n");
}
fn impress(w: &mut Walk) {
    w.app.suite.component = crate::component::Component::Impress;
    w.app.new_presentation();
}
fn draw(w: &mut Walk) {
    w.app.suite.component = crate::component::Component::Draw;
    w.app.new_drawing();
}

// With something chosen, text from right to left, and many tabs.
fn writer_table(w: &mut Walk) {
    writer(w);
    w.app.make(Action::Table(2, 2));
}
fn writer_rtl(w: &mut Walk) {
    w.app.suite.component = crate::component::Component::Writer;
    w.app.new_document();
    w.settle();
    w.typed("مرحبا بالعالم 123\nשלום עולם abc\n");
    w.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
}
fn writer_tabs(w: &mut Walk) {
    writer(w);
    (0..12).for_each(|_| w.app.new_document());
}
fn calc_chart(w: &mut Walk) {
    calc(w);
    w.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
    w.app.make(Action::Chart(0));
}
fn calc_rtl(w: &mut Walk) {
    w.app.suite.component = crate::component::Component::Calc;
    w.app.new_workbook();
    w.settle();
    w.typed("شهر\tמכירות\nيناير\t10\n");
}
fn impress_shape(w: &mut Walk) {
    impress(w);
    w.app.make(Action::Impress(impress::Op::Shape(2)));
}
fn impress_table(w: &mut Walk) {
    impress(w);
    w.app.make(Action::Table(2, 2));
}
fn draw_shape(w: &mut Walk) {
    draw(w);
    w.app.make(Action::Impress(impress::Op::Shape(2)));
}
#[path = "orders_tests.rs"]
mod orders;
type Start = (&'static str, fn(&mut Walk));
const MORE: [Start; 8] = [
    ("writer table", writer_table),
    ("writer rtl", writer_rtl),
    ("writer tabs", writer_tabs),
    ("calc chart", calc_chart),
    ("calc rtl", calc_rtl),
    ("impress shape", impress_shape),
    ("impress table", impress_table),
    ("draw shape", draw_shape),
];

/// Language, window, scale and dark theme.
const OTHERS: [(Lang, (f32, f32), f32, bool); 8] = [
    (Lang::De, (700., 460.), 1., false),
    (Lang::Es, (900., 600.), 1.25, true),
    (Lang::De, (1180., 800.), 1., true),
    (Lang::Fr, (1000., 640.), 2., false),
    (Lang::Es, (1700., 1000.), 1., false),
    // The smallest window there can be, and one of half a screen.
    (Lang::De, (420., 600.), 1., false),
    (Lang::Pl, (420., 600.), 1., true),
    (Lang::Pl, (700., 600.), 1., false),
];

/// Words of the documents made here that are also of the interface, the Polish for
/// «Series» and the names of languages in the list of them.
const WRITTEN: [&str; 5] = ["Informe", "Mes", "Serie", "Español", "Italiano"];

struct Found {
    faults: Vec<String>,
    /// Kind and detail already told, whatever the language.
    known: HashSet<(String, String)>,
    screens: usize,
}
/// Everything reached from `start` in up to `depth` steps.
fn sweep(name: &str, make: fn(&mut Walk), size: (usize, usize), depth: usize, found: &mut Found) {
    let shots = std::env::var_os("RUSTYOFFICE_SWEEP").map(PathBuf::from);
    let mut seen: HashSet<Vec<String>> = HashSet::new();
    let middle = (size.0 as f32 * 0.45, size.1 as f32 * 0.4);
    let mut queue: std::collections::VecDeque<Vec<Step>> = [vec![], vec![Step::Right(middle.0, middle.1)]].into();
    // With the documents made in that language too, says all that can be read.
    let read = std::env::var("SWEEP_LANG").ok().and_then(|l| lang::supported(&l));
    while let Some(path) = queue.pop_front() {
        lang::set_global(read.unwrap_or(Lang::Es));
        let mut w = Walk::new(make, size, false);
        if !path.iter().all(|s| w.step(s)) {
            continue;
        }
        let (_, mut texts, panel) = w.look(1.);
        texts.sort();
        if let Some(l) = read {
            for t in &texts {
                eprintln!("READ\t{t}\t{name} {path:?}");
                // What is left in Spanish, also after a mark.
                let k = t.trim_start_matches(['✓', '▸', '▾', ' ']);
                if lang::is_known(k) && lang::tr(k) != k && !WRITTEN.contains(&k) && found.known.insert(("not translated".into(), t.clone())) {
                    found.faults.push(format!("not translated [{name} {l:?}] {t} — {path:?}"));
                }
            }
        }
        if !seen.insert(texts) {
            continue;
        }
        found.screens += 1;
        let short = path.iter().map(|s| format!("{s:?}").replace("Press", "")).collect::<Vec<_>>().join(" ");
        if let Some(d) = &shots {
            let _ = std::fs::create_dir_all(d);
            w.shot(d, &format!("{name}-{:04}", found.screens), 1., panel);
            eprintln!("{name}-{:04} {short}", found.screens);
        }
        let mut views: Vec<_> = w.untold().into_iter().map(|f| (Lang::Es, f)).collect();
        for l in Lang::ALL.into_iter().filter(|_| read.is_none()) {
            lang::set_global(l);
            views.extend(w.look(1.).0.into_iter().map(|f| (l, f)));
        }
        // The same in other windows: small, usual and big, with other scales and the dark theme.
        for (l, (ww, hh), e, dark) in OTHERS.into_iter().filter(|_| read.is_none()) {
            lang::set_global(l);
            w.app.dark = dark;
            w.resize(((ww * e) as usize, (hh * e) as usize));
            let (faults, _, panel) = w.look(e);
            if let Some(d) = &shots {
                w.shot(d, &format!("{ww}{}/{name}-{:04}", if dark { "dark" } else { "" }, found.screens), e, panel);
            }
            views.extend(faults.into_iter().map(|(k, d)| (l, (k, format!("{ww}x{hh} at {e}{} {d}", if dark { " dark" } else { "" })))));
        }
        w.app.dark = false;
        w.resize(size);
        lang::set_global(read.unwrap_or(Lang::Es));
        for (l, (kind, detail)) in views {
            if found.known.insert((kind.into(), detail.clone())) {
                found.faults.push(format!("{kind} [{name} {l:?}] {detail} — {short}"));
            }
        }
        w.paint(1.);
        if path.len() < depth {
            // What the menus open is seen without the ribbon.
            queue.extend(w.presses().into_iter().filter(|a| !ribbon::on() || matches!(a, Action::Ribbon(_) | Action::Menus(_))).map(|a| path.iter().cloned().chain([Step::Press(a)]).collect()));
        }
    }
}

/// The walk presses everything, also what prints, saves or removes: it runs in a process of its own
/// with an empty home and no programs or desktop to reach.
#[cfg(target_os = "linux")]
#[test]
fn everything_whole() {
    let home = std::env::temp_dir().join(format!("rustyoffice-sweep-{}", std::process::id()));
    // Once more all in Polish, the language with the fewest words like the Spanish ones, to find
    // what is not translated.
    let runs: Vec<_> = [("writer", ""), ("calc", ""), ("impress", ""), ("draw", ""), ("writer", "pl"), ("calc", "pl"), ("impress", "pl"), ("draw", "pl"), ("writer", RIBBON), ("calc", RIBBON), ("impress", RIBBON), ("draw", RIBBON)]
        .map(|(n, language)| {
            let d = home.join(format!("{n}{language}"));
            std::fs::create_dir_all(&d).unwrap();
            let mut c = std::process::Command::new(std::env::current_exe().unwrap());
            c.args(["ui::sweep::walk", "--exact", "--ignored", "--nocapture"]).env_clear();
            c.env(ALONE, &d).env("SWEEP_ONLY", n).env("HOME", &d).env("PATH", &d).env("TMPDIR", &d).env("XDG_RUNTIME_DIR", &d);
            c.env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/none", d.display())).env("LANG", "es_ES.UTF-8");
            if language == RIBBON {
                c.env("SWEEP_RIBBON", "1");
            } else if !language.is_empty() {
                c.env("SWEEP_LANG", language).env("RUSTYOFFICE_LOCALE", language);
            }
            for k in ["SWEEP_DEPTH", "RUSTYOFFICE_SWEEP"] {
                if let Some(v) = std::env::var_os(k) {
                    c.env(k, v);
                }
            }
            c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().unwrap()
        })
        .into_iter()
        .map(|c| std::thread::spawn(|| c.wait_with_output().unwrap()))
        .collect();
    let mut wrong = String::new();
    for r in runs {
        let r = r.join().unwrap();
        if !r.status.success() {
            wrong.extend(String::from_utf8_lossy(&r.stderr).lines().filter(|l| !l.starts_with("READ\t")).map(|l| format!("{l}\n")));
        }
    }
    let _ = std::fs::remove_dir_all(&home);
    assert!(wrong.is_empty(), "{wrong}");
}
/// Instead of a language, with the ribbon in the place of the menus.
const RIBBON: &str = "ribbon";
const ALONE: &str = "RUSTYOFFICE_SWEEP_ALONE";
#[test]
#[ignore = "everything_whole runs it apart"]
fn walk() {
    // Never with somebody's own files, printers and desktop.
    let Some(alone) = std::env::var_os(ALONE) else { return };
    assert!(["HOME", "PATH", "XDG_RUNTIME_DIR"].iter().all(|k| std::env::var_os(k).as_ref() == Some(&alone)), "not on its own");
    // With the regional setting asked for, as in the program.
    crate::regional::apply();
    ribbon::in_test(std::env::var_os("SWEEP_RIBBON").is_some());
    let mut f = Found { faults: vec![], known: HashSet::new(), screens: 0 };
    let only = std::env::var("SWEEP_ONLY").unwrap_or_default();
    let depth = std::env::var("SWEEP_DEPTH").ok().and_then(|s| s.parse().ok()).unwrap_or(2);
    for (n, make) in [("writer", writer as fn(&mut Walk)), ("calc", calc), ("impress", impress), ("draw", draw)] {
        if only.is_empty() || only == n {
            let t = std::time::Instant::now();
            sweep(n, make, (900, 600), depth, &mut f);
            for (m, make) in MORE.iter().filter(|m| m.0.starts_with(n)) {
                sweep(m, *make, (900, 600), depth - 1, &mut f);
            }
            eprintln!("{n}: {} screens, {:.1?}", f.screens, t.elapsed());
        }
    }
    f.faults.sort();
    assert!(f.faults.is_empty(), "{}\n{} faults", f.faults.join("\n"), f.faults.len());
}
/// In a narrow window, what a button does from the "»" menu is what it does in the bar.
#[test]
fn hidden_buttons_work() {
    // The first entries of the menu, or the list or dialog that opened.
    let open = |w: &Walk| {
        let menu = w.app.menu.as_ref().map(|m| match &m.what {
            bar::List::Options(v) => v.iter().take(3).map(|c| c.text.trim().to_string()).collect(),
            other => vec![format!("{other:?}")],
        });
        (menu, w.app.picker.open.is_some(), w.app.dialog.is_some())
    };
    for (name, make) in [("writer", writer as fn(&mut Walk)), ("calc", calc), ("impress", impress), ("draw", draw)] {
        let narrow = Walk::new(make, (460, 500), false);
        let hidden = narrow.app.hidden.clone();
        assert!(hidden.len() > 5, "{name}: {}", hidden.len());
        for (a, _) in hidden {
            assert!(!impress::hidden_name(a).unwrap_or(bar::help(a)).is_empty(), "{name}: {a:?} has no name");
            let mut w = Walk::new(make, (460, 1600), false);
            assert!(w.step(&Step::Press(Action::HiddenButtons)), "{name}");
            assert!(w.step(&Step::Press(a)), "{name}: {a:?} is not in the menu");
            let from_menu = open(&w);
            let mut w = Walk::new(make, (2600, 1600), false);
            assert!(w.step(&Step::Press(a)), "{name}: {a:?} is not in the bar");
            assert_eq!(from_menu, open(&w), "{name}: {a:?}");
        }
    }
}
/// The help of every button stays in the window, and those that say nothing by themselves have one.
#[test]
fn help_whole() {
    let mut wrong = vec![];
    for (name, make) in [("writer", writer as fn(&mut Walk)), ("calc", calc), ("impress", impress), ("draw", draw)] {
        for size in [(900, 600), (700, 460)] {
            let mut w = Walk::new(make, size, false);
            NOTES.with(|n| *n.borrow_mut() = Notes::default());
            ON.set(true);
            w.paint(1.);
            ON.set(false);
            let texts = NOTES.with(|n| std::mem::take(&mut *n.borrow_mut())).texts;
            let content = w.app.content;
            for (c, a) in w.app.areas.clone() {
                // The bars to scroll and the rulers are not buttons.
                let s = format!("{a:?}");
                if s.starts_with("Bar(") || s.contains("(Ruler(") || across(c, content).0 > 1. && across(c, content).1 > 1. || c[2] > 200. {
                    continue;
                }
                let alone = !texts.iter().any(|t| t.s.chars().filter(|c| c.is_alphabetic()).count() > 1 && within(t.c, c, 2.));
                for l in Lang::ALL {
                    lang::set_global(l);
                    w.app.move_to(c[0] + c[2] / 2., c[1] + c[3] / 2.);
                    w.app.help_box = None;
                    w.paint(1.);
                    match w.app.help_box {
                        Some(b) if !within(b, [0., 0., size.0 as f32, size.1 as f32], 0.) => wrong.push(format!("{name} {l:?} {size:?} {a:?}: {b:?} is outside")),
                        None if alone && l == Lang::Es => wrong.push(format!("{name} {size:?} {a:?} {c:?}: no help")),
                        _ => {}
                    }
                }
                lang::set_global(Lang::Es);
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
/// The buttons behind a dialog do not answer to the mouse; those of the bar with a menu open do.
#[test]
fn nothing_answers_behind_a_dialog() {
    let mut w = Walk::new(calc, (1100, 700), false);
    let c = w.app.areas.iter().find(|a| super::access::tooltip(a.1).starts_with("Copiar formato")).unwrap().0;
    w.app.move_to(c[0] + 5., c[1] + 5.);
    w.paint(1.);
    assert!(w.app.help_box.is_some());
    let lit = w.px[(c[1] as usize + 3) * 1100 + c[0] as usize + 3];
    w.app.make(Action::Data(super::data::DataAction::GoalSeek));
    w.app.move_to(c[0] + 5., c[1] + 5.);
    w.app.help_box = None;
    w.paint(1.);
    let behind = w.px[(c[1] as usize + 3) * 1100 + c[0] as usize + 3];
    let beside = w.px[(c[1] as usize - 2) * 1100 + c[0] as usize + 3];
    assert!(w.app.covered() && w.app.help_box.is_none() && lit != behind && behind == beside, "{lit:x} {behind:x} {beside:x}");
    assert_eq!(w.app.mouse, (c[0] + 5., c[1] + 5.));
}
/// Those of the pages, tables and paragraphs of a text too, which are kept apart.
#[test]
fn nothing_answers_behind_a_dialog_of_a_text() {
    let mut w = Walk::new(writer, (1100, 700), false);
    let c = w.app.areas.iter().find(|a| a.1 == Action::Bold).unwrap().0;
    w.app.make(Action::WriterLayout(super::writer_layout::Am::PageFormat));
    w.app.move_to(c[0] + 5., c[1] + 5.);
    w.app.help_box = None;
    w.paint(1.);
    assert!(w.app.modal() && w.app.help_box.is_none());
    w.keys("Esc");
    assert!(!w.app.modal());
    w.app.move_to(c[0] + 6., c[1] + 5.);
    w.paint(1.);
    assert!(w.app.help_box.is_some());
}
/// What opens over the window leaves nothing painted when it is closed with Escape.
#[test]
fn nothing_left_behind() {
    let mut wrong = vec![];
    for (name, make) in [("writer", writer as fn(&mut Walk)), ("calc", calc), ("impress", impress), ("draw", draw)] {
        let size = (900, 600);
        let w = Walk::new(make, size, false);
        for a in w.presses() {
            let mut w = Walk::new(make, size, false);
            w.app.move_to(-9., -9.);
            w.settle();
            let before = w.px.clone();
            if !w.step(&Step::Press(a)) || front(&w.app.areas, 900., 600.) == 0 {
                continue;
            }
            for _ in 0..3 {
                if front(&w.app.areas, 900., 600.) > 0 {
                    w.app.key(Key::Esc, Mods::default(), None);
                    w.settle();
                }
            }
            if front(&w.app.areas, 900., 600.) > 0 {
                wrong.push(format!("{name} {a:?}: Escape does not close it"));
            } else if let Some(i) = (0..before.len()).find(|&i| before[i] != w.px[i]) {
                wrong.push(format!("{name} {a:?}: {} pixels are not as before, from {:?}", (0..before.len()).filter(|&i| before[i] != w.px[i]).count(), (i % 900, i / 900)));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
#[path = "orders_text_tests.rs"]
mod orders_text;
#[path = "kept_orders_tests.rs"]
mod kept_orders;
#[path = "by_key_tests.rs"]
mod by_key;
#[path = "named_tests.rs"]
mod named;
#[path = "costs_tests.rs"]
mod costs;
