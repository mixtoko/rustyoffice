//! Gives every order of the menus of RustyImpress and RustyDraw, and accepts the dialogs they open,
//! with several things chosen. What each one changes must go away with one undo and come back with
//! one redo, and be the same when the document is saved and opened again.
use super::*;
use crate::ui::impress::{Op, OpO, OpX};
use std::collections::BTreeMap;

/// What a document has: how its slides are drawn, and its parts.
#[derive(Clone, PartialEq)]
struct State {
    pages: Vec<String>,
    parts: BTreeMap<String, String>,
}
thread_local! {
    static PANICS: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
}
/// Pictures and glyphs are many numbers: their digest.
fn digest(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}
fn pages(b: &[u8], fonts: &mut Fonts) -> Vec<Vec<Command>> {
    let mut e = presentation::edit::Editor::new(b.to_vec()).unwrap();
    (0..e.num()).map(|i| e.draw(i, fonts).unwrap().0.commands).collect()
}
fn lines(p: &[Vec<Command>]) -> Vec<String> {
    p.iter()
        .map(|c| {
            c.iter()
                .map(|c| match c {
                    Command::Image { x, y, w, h, data, clip } => format!("Image {x} {y} {w} {h} {clip:?} {}", data.len()),
                    Command::Text { x, y, size, color, shape, rotation } => format!("Text {x:.2} {y:.2} {size} {color:x} {rotation} {} {:?}", shape.width, shape.glyphs.iter().map(|g| g.id).collect::<Vec<_>>()),
                    c => {
                        let s = format!("{c:?}");
                        if s.len() > 3000 { format!("{}… {}", s.chars().take(200).collect::<String>(), digest(&s)) } else { s }
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}
fn pixels(c: &[Command]) -> Vec<u32> {
    let mut px = vec![0xffffffu32; 480 * 360];
    let mut l = render::Canvas::new(&mut px, 480, 360);
    render::Painter::default().paint(&mut l, c, 0.4, 0., 0.);
    px
}
/// How many of each ten thousand pixels are clearly not the same.
fn apart(a: &[Command], b: &[Command]) -> usize {
    let (a, b) = (pixels(a), pixels(b));
    let off = |x: u32, y: u32| [0, 8, 16].iter().any(|k| ((x >> k & 255) as i32 - (y >> k & 255) as i32).abs() > 60);
    a.iter().zip(&b).filter(|(x, y)| off(**x, **y)).count() * 10_000 / a.len()
}

impl Walk {
    fn saved(&mut self) -> Vec<u8> {
        self.app.tabs[self.app.current].bytes().unwrap()
    }
    fn state(&mut self) -> State {
        let b = self.saved();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let names: Vec<String> = q.names().map(String::from).collect();
        let parts = names.into_iter().filter(|n| n.starts_with("ppt/") && n.ends_with(".xml") || n.starts_with("ppt/slides/")).map(|n| {
            let b = q.part(&n).unwrap();
            (n, String::from_utf8_lossy(&b).into_owned())
        }).collect();
        let app = &mut self.app;
        let Some(View::Slides(v)) = app.tabs.get_mut(app.current).map(|t| &mut t.view) else { panic!("not slides") };
        let e = v.editor.as_mut().unwrap();
        let p: Vec<_> = (0..e.num()).map(|i| e.draw(i, &mut app.fonts).unwrap().0.commands).collect();
        State { pages: lines(&p), parts }
    }
    fn front(&self) -> usize {
        front(&self.app.areas, self.size.0 as f32, self.size.1 as f32)
    }
}

fn slides(w: &mut Walk) {
    if let Some(f) = std::env::var_os("ORDERS_FILE") {
        w.app.open(f.into());
    } else {
        w.app.suite.component = crate::component::Component::Impress;
        w.app.new_presentation();
    }
    w.settle();
    w.app.prepare_slides().unwrap();
}
fn text_box(w: &mut Walk) {
    slides(w);
    w.app.key(Key::Char('m'), Mods { ctrl: true, ..Default::default() }, None);
    w.settle();
    let id = w.app.slides().unwrap().shapes()[1].id;
    w.app.slides().unwrap().sel = vec![id];
    w.app.key(Key::F2, Mods::default(), None);
    w.settle();
    w.typed("Uno dos\nTres cuatro\n");
}
fn chosen_text(w: &mut Walk) {
    text_box(w);
    w.app.key(Key::Up, Mods::default(), None);
    w.app.key(Key::Home, Mods::default(), None);
    w.app.key(Key::End, Mods { shift: true, ..Default::default() }, None);
}
fn cursor(w: &mut Walk) {
    text_box(w);
    w.app.key(Key::Up, Mods::default(), None);
}
fn shape(w: &mut Walk) {
    slides(w);
    w.app.make(Action::Impress(Op::Shape(2)));
    w.settle();
    w.typed("Hola");
    w.app.key(Key::Esc, Mods::default(), None);
}
fn two(w: &mut Walk) {
    shape(w);
    w.app.make(Action::Impress(Op::Shape(0)));
    w.settle();
    for _ in 0..5 {
        w.app.key(Key::Right, Mods::default(), None);
        w.app.key(Key::Down, Mods::default(), None);
    }
    let v = w.app.slides().unwrap();
    let ids: Vec<u32> = v.shapes().iter().rev().take(2).map(|f| f.id).collect();
    v.sel = ids;
}
fn group(w: &mut Walk) {
    two(w);
    w.app.make(Action::Impress(Op::Group));
}
fn table(w: &mut Walk) {
    slides(w);
    w.app.make(Action::Table(3, 3));
    w.settle();
}
fn chart(w: &mut Walk) {
    slides(w);
    w.app.make(Action::Dialog(super::super::dialog::Act::Open(super::super::dialog::Open::NewChart)));
    w.settle();
    w.app.key(Key::Enter, Mods::default(), None);
    w.settle();
}
fn picture(w: &mut Walk) {
    slides(w);
    let png = render::image_write::png(&(0..64 * 48 * 3).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>(), 64, 48, image::ExtendedColorType::Rgb8).unwrap();
    let p = testdir::shared_file(&format!("orders-{:?}.png", std::thread::current().id()));
    std::fs::write(&p, png).unwrap();
    let id = w.app.tabs[w.app.current].id;
    w.app.handle_event(Event::Image(id, p));
    w.settle();
}
fn arrow(w: &mut Walk) {
    slides(w);
    w.app.make(Action::Impress(Op::Shape(4)));
}
fn curve(w: &mut Walk) {
    shape(w);
    w.app.make(Action::Impress(Op::Extra(OpX::Obj(OpO::Curve(impress::CurveCmd::ToCurve)))));
}
fn drawing(w: &mut Walk) {
    w.app.suite.component = crate::component::Component::Draw;
    w.app.new_drawing();
    w.settle();
    w.app.prepare_slides().unwrap();
    w.app.make(Action::Impress(Op::Shape(2)));
    w.settle();
    w.typed("Hola");
    w.app.key(Key::Esc, Mods::default(), None);
}
use super::super::menus::{named_orders, Kind};
fn named(k: Kind) -> Vec<(String, Action)> {
    named_orders(k).into_iter().map(|(s, _, a)| (s.to_string(), a)).collect()
}
pub(super) const STARTS: [Start; 12] = [
    ("nothing", slides),
    ("cursor", cursor),
    ("chosen text", chosen_text),
    ("shape", shape),
    ("two shapes", two),
    ("group", group),
    ("table", table),
    ("chart", chart),
    ("picture", picture),
    ("arrow", arrow),
    ("curve", curve),
    ("drawing", drawing),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Order(Action),
    Press(Action),
    /// Types it in the field that has the keyboard.
    Type(&'static str),
    Accept,
}
impl Walk {
    fn does(&mut self, d: Do) -> bool {
        let r = match d {
            Do::Order(a) => return self.app.order_now(a).is_none() && { self.settle(); true },
            Do::Press(a) => return self.step(&Step::Press(a)),
            Do::Type(s) => {
                self.typed(s);
                None
            }
            Do::Accept => self.app.key(Key::Enter, Mods::default(), None),
        };
        self.settle();
        r.is_none()
    }
}
/// The first thing that is not the same in two states.
fn difference(a: &State, b: &State, drawn: bool) -> Option<String> {
    let cut = |x: &str, y: &str| {
        let i = x.bytes().zip(y.bytes()).take_while(|(a, b)| a == b).count().min(x.len()).min(y.len());
        let part = |s: &str| s.as_bytes()[i.saturating_sub(60)..(i + 100).min(s.len())].iter().map(|b| *b as char).collect::<String>().replace('\n', "⏎");
        format!("«{}» / «{}»", part(x), part(y))
    };
    if a.pages.len() != b.pages.len() {
        return Some(format!("{} slides / {}", a.pages.len(), b.pages.len()));
    }
    if let Some(i) = (0..a.pages.len()).find(|&i| a.pages[i] != b.pages[i]) {
        return Some(format!("drawn, slide {i}: {}", cut(&a.pages[i], &b.pages[i])));
    }
    if drawn {
        return None;
    }
    a.parts.iter().find_map(|(n, x)| match b.parts.get(n) {
        None => Some(format!("{n} only in the first; {:?} in the second", b.parts.keys().filter(|n| !a.parts.contains_key(*n)).collect::<Vec<_>>())),
        Some(y) if x != y => Some(format!("{n}: {}", cut(x, y))),
        _ => None,
    }).or_else(|| b.parts.keys().find(|n| !a.parts.contains_key(*n)).map(|n| format!("{n} only in the second")))
}

/// Does it in a document and looks at what it left.
fn follow(name: &str, make: fn(&mut Walk), path: &[Do], first: &State, odp: &mut HashMap<String, usize>, out: &mut Vec<String>) -> Option<Walk> {
    let what = format!("[{name}] {path:?}");
    let mut w = Walk::new(make, (900, 600), false);
    let modified = |w: &mut Walk| w.app.slides().and_then(|v| v.editor.as_ref().map(|e| (e.num(), e.current_version())));
    if w.app.slides().is_none() {
        return None;
    }
    let was = modified(&mut w);
    PANICS.with(|p| p.borrow_mut().clear());
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| path.iter().all(|d| w.does(*d))));
    PANICS.with(|p| p.borrow_mut().drain(..).for_each(|p| out.push(format!("PANIC {what} {p}"))));
    if !matches!(done, Ok(true)) || w.app.tabs.len() != 1 || w.app.slides().is_none() {
        return None;
    }
    if modified(&mut w) == was {
        return Some(w);
    }
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let after = w.state();
        if difference(first, &after, false).is_none() {
            out.push(format!("EMPTY STEP {what}"));
        }
        // Saved and opened.
        let b = w.saved();
        let live = pages(&b, &mut w.app.fonts);
        let again = State { pages: lines(&live), parts: after.parts.clone() };
        if let Some(d) = difference(&after, &again, true) {
            out.push(format!("REOPENED {what} {d}"));
        }
        if difference(first, &after, false).is_some() {
            let kind = if name == "drawing" { odf::slides::from_pptx_drawing(&b) } else { odf::slides::from_pptx(&b) };
            match kind.and_then(|o| odf::slides::to_pptx(&o.bytes)) {
                Ok(o) => {
                    let there = pages(&o.bytes, &mut w.app.fonts);
                    let far = if there.len() != live.len() { 10_000 } else { live.iter().zip(&there).map(|(a, b)| apart(a, b)).max().unwrap_or(0) };
                    let base = *odp.entry(name.to_string()).or_insert(far);
                    if far > base + 4 {
                        out.push(format!("ODP {what} {far} (usually {base})"));
                    }
                }
                Err(e) => out.push(format!("ODP {what} {e}")),
            }
        }
        // Undone and done again.
        for k in 0..6 {
            w.app.make(Action::Undo);
            w.settle();
            let now = w.state();
            match difference(first, &now, false) {
                None => {
                    if k > 0 {
                        out.push(format!("UNDO {what} takes {} steps", k + 1));
                    }
                    break;
                }
                Some(d) if k == 5 => out.push(format!("UNDO {what} {d}")),
                _ => {}
            }
        }
        for _ in 0..6 {
            w.app.make(Action::Redo);
        }
        w.settle();
        let now = w.state();
        if let Some(d) = difference(&after, &now, false) {
            out.push(format!("REDO {what} {d}"));
        }
    }));
    PANICS.with(|p| p.borrow_mut().drain(..).for_each(|p| out.push(format!("PANIC after {what} {p}"))));
    if r.is_err() {
        out.push(format!("BROKEN {what}"));
    }
    // As it was when it was done, to go on from there.
    let mut w = Walk::new(make, (900, 600), false);
    path.iter().all(|d| w.does(*d)).then_some(w)
}

#[test]
#[ignore = "takes minutes"]
fn every_order() {
    let Some(alone) = std::env::var_os(ALONE) else { return };
    assert!(["HOME", "PATH", "XDG_RUNTIME_DIR"].iter().all(|k| std::env::var_os(k).as_ref() == Some(&alone)), "not on its own");
    std::panic::set_hook(Box::new(|i| {
        let s = i.to_string();
        PANICS.with(|p| p.borrow_mut().push(s));
    }));
    let only = std::env::var("ORDERS_ONLY").unwrap_or_default();
    let depth: usize = std::env::var("ORDERS_DEPTH").ok().and_then(|s| s.parse().ok()).unwrap_or(2);
    for (name, make) in STARTS {
        if !only.is_empty() && only != name {
            continue;
        }
        let mut out = vec![];
        let first = Walk::new(make, (900, 600), false).state();
        if let Some(d) = difference(&first, &Walk::new(make, (900, 600), false).state(), false) {
            eprintln!("[{name}] is not the same twice: {d}");
        }
        // How far an ODP is from it before touching anything.
        let mut odp = HashMap::new();
        {
            let mut w = Walk::new(make, (900, 600), false);
            let b = w.saved();
            let o = if name == "drawing" { odf::slides::from_pptx_drawing(&b) } else { odf::slides::from_pptx(&b) }.unwrap();
            let there = pages(&odf::slides::to_pptx(&o.bytes).unwrap().bytes, &mut w.app.fonts);
            odp.insert(name.to_string(), pages(&b, &mut w.app.fonts).iter().zip(&there).map(|(a, b)| apart(a, b)).max().unwrap_or(0));
        }
        let k = if name == "drawing" { Kind::Draw } else { Kind::Impress };
        let mut n = 0;
        let mut seen: HashSet<Vec<String>> = HashSet::new();
        let mut queue: std::collections::VecDeque<Vec<Do>> = named(k).into_iter().map(|x| vec![Do::Order(x.1)]).collect();
        let t = std::time::Instant::now();
        while let Some(path) = queue.pop_front() {
            if ["Libreoffice", "Theme", "Order(Undo)", "Order(Redo)", "Templates", "Menus(Quit)", "Mail", "Windows", "Help"].iter().any(|s| format!("{path:?}").contains(s)) {
                continue;
            }
            n += 1;
            let told = out.len();
            let w = follow(name, make, &path, &first, &mut odp, &mut out);
            out[told..].iter().for_each(|l| eprintln!("{l}"));
            let Some(mut w) = w else { continue };
            if w.front() == 0 || path.len() > depth {
                continue;
            }
            // A menu or a dialog: what it has, and accepting it.
            let (_, mut texts, _) = w.look(1.);
            texts.sort();
            if !seen.insert(texts) {
                continue;
            }
            let with = |d: &[Do]| path.iter().copied().chain(d.iter().copied()).collect::<Vec<_>>();
            if w.app.menu.is_none() {
                queue.push_back(with(&[Do::Accept]));
                queue.push_back(with(&[Do::Type("3"), Do::Accept]));
                for a in w.presses().into_iter().filter(|a| !["Cancel", "Close", "Nothing"].iter().any(|s| format!("{a:?}").contains(s))) {
                    queue.push_back(with(&[Do::Press(a), Do::Accept]));
                    queue.push_back(with(&[Do::Press(a), Do::Type("3"), Do::Accept]));
                }
            }
            for a in w.presses() {
                queue.push_back(with(&[Do::Press(a)]));
            }
        }
        eprintln!("== {name}: {n} orders, {:.0?}, {} to look at", t.elapsed(), out.len());
    }
}

/// Many orders one after another, as they come: keys, the mouse, menus and dialogs. In the end,
/// undoing all of it leaves the document as it was, and doing it again, as it was left.
#[test]
#[ignore = "takes minutes"]
fn random_orders() {
    let Some(alone) = std::env::var_os(ALONE) else { return };
    assert!(["HOME", "PATH", "XDG_RUNTIME_DIR"].iter().all(|k| std::env::var_os(k).as_ref() == Some(&alone)), "not on its own");
    std::panic::set_hook(Box::new(|i| {
        let s = i.to_string();
        PANICS.with(|p| p.borrow_mut().push(s));
    }));
    let num = |n: &str, d: u64| std::env::var(n).ok().and_then(|s| s.parse().ok()).unwrap_or(d);
    let (from, count, steps) = (num("ORDERS_SEED", 1), num("ORDERS_COUNT", 50), num("ORDERS_STEPS", 25));
    let mut faults = 0;
    for seed in from..from + count {
        let (name, make) = STARTS[(seed % STARTS.len() as u64) as usize];
        let k = if name == "drawing" { Kind::Draw } else { Kind::Impress };
        // Nothing that leaves the document, asks for a file or starts another program.
        const NOT: [&str; 24] = ["Libreoffice", "Theme", "Menus(", "Mail", "Windows", "Help", "Undo", "Redo", "Templates", "Close", "Reload", "Open(Open", "Save", "Print", "Pdf", "Export", "Mode(", "Preferences", "Keys(", "Lighter", "Recent", "Present", "FullScreen", "Spell("];
        let all: Vec<Action> = named(k).into_iter().map(|x| x.1).filter(|a| {
            let a = format!("{a:?}");
            !NOT.iter().any(|s| a.contains(s)) && (!a.contains("New") || ["NewSlide", "NewChart", "NewPage"].iter().any(|s| a.contains(s)))
        }).collect();
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut rnd = move |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) as usize % n.max(1)
        };
        PANICS.with(|p| p.borrow_mut().clear());
        let mut did: Vec<String> = vec![];
        let mut w = Walk::new(make, (900, 600), false);
        if let Some(v) = w.app.slides() {
            v.leave_text();
        }
        let first = w.state();
        let base = w.app.slides().unwrap().editor.as_ref().unwrap().undo_steps();
        // Undoing went further back than where it began.
        let mut further = false;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut clip = crate::clip::Memory::default();
            for _ in 0..steps {
                let none = Mods::default();
                let (ctrl, shift) = (Mods { ctrl: true, ..none }, Mods { shift: true, ..none });
                let mut key = |w: &mut Walk, k: Key, m: Mods, did: &mut Vec<String>| {
                    did.push(format!("{k:?}{}{}", if m.ctrl { "^" } else { "" }, if m.shift { "+" } else { "" }));
                    match w.app.key(k, m, None) {
                        Some(WindowCommand::Copy(s)) => {
                            let extra = w.app.take_extra();
                            if !s.is_empty() || extra.is_some() {
                                clip = crate::clip::Memory(Some(crate::clip::Offer::new(s, extra)));
                            }
                        }
                        Some(WindowCommand::Paste) => w.app.paste_from(&mut clip),
                        _ => {}
                    }
                };
                match rnd(14) {
                    0..=4 => {
                        let a = all[rnd(all.len())];
                        did.push(format!("{a:?}"));
                        w.app.order_now(a);
                        w.settle();
                        for _ in 0..4 {
                            if w.front() == 0 {
                                break;
                            }
                            let v = w.presses();
                            if v.is_empty() || w.app.menu.is_none() && rnd(3) == 0 {
                                key(&mut w, Key::Enter, none, &mut did);
                            } else {
                                let a = v[rnd(v.len())];
                                did.push(format!("press {a:?}"));
                                w.step(&Step::Press(a));
                                if rnd(3) == 0 {
                                    did.push("type 3".into());
                                    w.typed("3");
                                }
                            }
                            w.settle();
                        }
                        for _ in 0..4 {
                            if w.front() > 0 {
                                key(&mut w, Key::Esc, none, &mut did);
                                w.settle();
                            }
                        }
                    }
                    5 => {
                        let s = ["Hola ", "ñu\n", "a b", "1\t2", "x"][rnd(5)];
                        did.push(format!("type {s:?}"));
                        w.typed(s);
                    }
                    6 | 7 => {
                        let (a, b) = ((200 + rnd(560)) as f32, (110 + rnd(300)) as f32);
                        let n = 1 + rnd(2) as u32;
                        did.push(format!("click {n} {a},{b}"));
                        w.app.move_to(a, b);
                        w.app.press(a, b, if rnd(4) == 0 { shift } else { none }, n);
                        w.app.release(a, b);
                    }
                    8 => {
                        let p: Vec<f32> = (0..4).map(|i| if i % 2 == 0 { 200 + rnd(560) } else { 110 + rnd(300) } as f32).collect();
                        did.push(format!("drag {p:?}"));
                        w.app.move_to(p[0], p[1]);
                        w.app.press(p[0], p[1], none, 1);
                        for t in 1..=4 {
                            let t = t as f32 / 4.;
                            w.app.move_to(p[0] + (p[2] - p[0]) * t, p[1] + (p[3] - p[1]) * t);
                            w.paint(1.);
                        }
                        w.app.release(p[2], p[3]);
                    }
                    9 => key(&mut w, Key::Esc, none, &mut did),
                    10 => {
                        let k = [Key::Delete, Key::Backspace, Key::Left, Key::Down, Key::Tab, Key::Enter, Key::F2, Key::PageDown, Key::PageUp, Key::Home][rnd(10)];
                        key(&mut w, k, if rnd(4) == 0 { shift } else { none }, &mut did);
                    }
                    11 | 12 => {
                        let k = ['a', 'c', 'v', 'x', 'd', 'm', 'v', 'z', 'y', 'b'][rnd(10)];
                        key(&mut w, Key::Char(k), ctrl, &mut did);
                    }
                    _ => {
                        let (a, b) = ((200 + rnd(560)) as f32, (110 + rnd(300)) as f32);
                        did.push(format!("right {a},{b}"));
                        w.app.right_click(a, b);
                        w.settle();
                        let v = w.presses();
                        if !v.is_empty() {
                            let a = v[rnd(v.len())];
                            if !["Present", "Export", "Save"].iter().any(|s| format!("{a:?}").contains(s)) {
                                did.push(format!("press {a:?}"));
                                w.step(&Step::Press(a));
                            }
                        }
                        for _ in 0..4 {
                            if w.front() > 0 {
                                key(&mut w, Key::Esc, none, &mut did);
                                w.settle();
                            }
                        }
                    }
                }
                w.settle();
                if w.app.tabs.len() != 1 || w.app.slides().is_none() {
                    return None;
                }
                further |= w.app.slides().and_then(|v| v.editor.as_ref()).is_some_and(|e| e.undo_steps() < base);
            }
            for _ in 0..3 {
                w.app.key(Key::Esc, Mods::default(), None);
            }
            w.settle();
            let v = w.app.slides()?;
            v.leave_text();
            let steps = v.editor.as_ref()?.undo_steps() as i64 - base as i64;
            let after = w.state();
            let b = w.saved();
            let live = pages(&b, &mut w.app.fonts);
            let again = State { pages: lines(&live), parts: after.parts.clone() };
            let mut bad = vec![];
            if let Some(d) = difference(&after, &again, true) {
                bad.push(format!("REOPENED {d}"));
            }
            let kind = if k == Kind::Draw { odf::slides::from_pptx_drawing(&b) } else { odf::slides::from_pptx(&b) };
            match kind.and_then(|o| odf::slides::to_pptx(&o.bytes)) {
                Ok(o) => {
                    let there = pages(&o.bytes, &mut w.app.fonts);
                    let far = if there.len() != live.len() { 10_000 } else { live.iter().zip(&there).map(|(a, b)| apart(a, b)).max().unwrap_or(0) };
                    if far > 100 {
                        bad.push(format!("ODP {far}"));
                    }
                }
                Err(e) => bad.push(format!("ODP {e}")),
            }
            if steps > 0 && !further {
                for _ in 0..steps {
                    w.app.make(Action::Undo);
                }
                w.settle();
                let now = w.state();
                if let Some(d) = difference(&first, &now, false) {
                    bad.push(format!("UNDO {steps} {d}"));
                }
                for _ in 0..steps {
                    w.app.make(Action::Redo);
                }
                w.settle();
                let now = w.state();
                if let Some(d) = difference(&after, &now, false) {
                    bad.push(format!("REDO {d}"));
                }
            }
            Some(bad)
        }));
        PANICS.with(|p| p.borrow_mut().drain(..).for_each(|p| eprintln!("PANIC {seed} [{name}] {p}\n   {did:?}")));
        faults += match &r {
            Err(_) => 1,
            Ok(v) => v.as_ref().map_or(0, |v| v.len()),
        };
        match r {
            Err(_) => eprintln!("BROKEN {seed} [{name}]"),
            Ok(None) => eprintln!("LEFT {seed} [{name}] {}", did.last().cloned().unwrap_or_default()),
            Ok(Some(bad)) => {
                if bad.is_empty() {
                    eprintln!("FINE {seed}");
                }
                for l in bad {
                    eprintln!("{l} · {seed} [{name}]\n   {did:?}");
                }
            }
        }
    }
    assert_eq!(faults, 0, "documents that did not end well");
}
