//! What is done with the mouse, in the documents and places of `kept_orders`: what can be held is looked
//! for where the pointer changes, and it is clicked, dragged, dropped outside or given up, at any zoom, now
//! and then with an order or a key between. What is looked at after it is what `order_pairs` looks at, and
//! that a gesture given up with Escape leaves nothing.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ends {
    /// It is let go where it got to.
    There,
    /// Escape with the button still down.
    Esc,
    /// The wheel turns half way.
    Wheel,
    /// Those keys are held only from half way.
    Late(u8),
    /// One of `MEANWHILE` is pressed half way.
    Key(usize),
    /// The other button half way.
    Both,
}
/// Keys pressed with the button still down.
const MEANWHILE: &[&str] = &["Delete", "^z", "^x", "PageDown", "^Home", "Enter", "^d", "^PageDown", "F2", "Tab", "Right", "^v", "^a"];
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Click(u32),
    Right,
    Wheel(i32),
    /// With how many clicks it is held.
    Drag(u32, (i32, i32), Ends),
}
/// One gesture, in points of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Gesture {
    at: (i32, i32),
    /// 1 Ctrl, 2 Shift, 4 Alt.
    held: u8,
    what: What,
}
fn mods(k: u8) -> Mods {
    Mods { ctrl: k & 1 > 0, shift: k & 2 > 0, alt: k & 4 > 0 }
}
thread_local! {
    /// The last press left something held.
    static HOLDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// What a move may take, in seconds of processor: these programs are compiled without most of what makes them fast.
const MOVE: f64 = 0.4;

/// What a drag shows: where each thing goes, as five numbers with its angle.
fn goes(w: &mut Walk) -> (&'static str, Vec<[f32; 5]>) {
    match w.app.dnd {
        Drag::Impress => ("slides", w.app.dragged_to().into_iter().map(|t| t.1).collect()),
        Drag::WriterLayout => ("text", w.app.object_goes().into_iter().map(|t| t.1).collect()),
        Drag::Object { .. } => ("sheet", w.app.sheet_view().map(|v| v.picked.ghosts.iter().map(|g| { let b = g.0.map(|x| x as f32); [b[0], b[1], b[2], b[3], g.1] }).collect()).unwrap_or_default()),
        Drag::Fill(_) | Drag::Cells { .. } => ("cells", w.app.sheet_view().and_then(|v| v.fill).map(|r| [r.f0 as f32, r.c0 as f32, r.f1 as f32, r.c1 as f32, 0.]).into_iter().collect()),
        _ => ("", vec![]),
    }
}
/// What has not been left where it was shown. It may be higher, if what is written in it needs so.
fn elsewhere(w: &mut Walk, kind: &str, to: &[[f32; 5]]) -> Option<String> {
    if to.is_empty() || w.app.tabs.len() != 1 {
        return None;
    }
    let is: Vec<[f32; 5]> = match kind {
        "slides" => w.app.slides()?.shapes().iter().map(|f| [f.bbox[0], f.bbox[1], f.bbox[2], f.bbox[3], f.rotation]).collect(),
        "text" => w.app.object_is().into_iter().map(|t| t.1).collect(),
        "sheet" => {
            let v = w.app.sheet_view()?;
            let picks = v.picks();
            picks.iter().filter_map(|i| v.sheet()?.item_box(*i)).map(|b| { let b = b.map(|x| x as f32); [b[0], b[1], b[2], b[3], 0.] }).collect()
        }
        _ => w.app.ranges().iter().map(|r| [r.f0 as f32, r.c0 as f32, r.f1 as f32, r.c1 as f32, 0.]).collect(),
    };
    let near = |a: &[f32; 5], b: &[f32; 5]| (0..4).all(|k| a[k].is_nan() || (a[k] - b[k]).abs() < 1.5 || k == 3 && b[3] > a[3]) && (kind == "sheet" || (a[4] - b[4] + 180.).rem_euclid(360.) - 180. < 1.);
    let lost: Vec<_> = to.iter().filter(|a| !is.iter().any(|b| near(a, b))).collect();
    (!lost.is_empty()).then(|| format!("{lost:.1?} is not in {is:.1?}"))
}

impl Gesture {
    pub(super) fn said(&self) -> String {
        let (x, y) = self.at;
        let what = match self.what {
            What::Click(n) => format!("Click {n}"),
            What::Right => "Right".into(),
            What::Wheel(d) => format!("Wheel {d}"),
            What::Drag(n, (a, b), e) => format!("Drag {n} {a},{b} {}", match e {
                Ends::There => "There".into(),
                Ends::Esc => "Esc".into(),
                Ends::Wheel => "Turn".into(),
                Ends::Both => "Both".into(),
                Ends::Late(k) => format!("Late{k}"),
                Ends::Key(k) => MEANWHILE[k].into(),
            }),
        };
        format!("Mouse {x},{y} {} {what}", self.held)
    }
    pub(super) fn read(s: &str) -> Option<Gesture> {
        let v: Vec<&str> = s.strip_prefix("Mouse ")?.split(' ').collect();
        let point = |s: &str| s.split_once(',').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()));
        let what = match v[2] {
            "Click" => What::Click(v[3].parse().ok()?),
            "Right" => What::Right,
            "Wheel" => What::Wheel(v[3].parse().ok()?),
            _ => What::Drag(v[3].parse().ok()?, point(v[4])?, match v[5] {
                "There" => Ends::There,
                "Esc" => Ends::Esc,
                "Turn" => Ends::Wheel,
                "Both" => Ends::Both,
                k => match MEANWHILE.iter().position(|m| *m == k) {
                    Some(i) => Ends::Key(i),
                    None => Ends::Late(k.strip_prefix("Late")?.parse().ok()?),
                },
            }),
        };
        Some(Gesture { at: point(v[0])?, held: v[1].parse().ok()?, what })
    }
    pub(super) fn kind(&self) -> &'static str {
        match self.what {
            What::Click(_) => "click",
            What::Right => "right click",
            What::Wheel(_) => "wheel",
            What::Drag(..) => "drag",
        }
    }
    /// Whether the document has to be as it was. The first of several clicks may have done something, and so may
    /// a press that holds nothing: that of a button over the text.
    pub(super) fn leaves_nothing(&self) -> bool {
        matches!(self.what, What::Drag(..)) <= HOLDING.get() &&
        matches!(self.what, What::Right | What::Wheel(_) | What::Drag(1, _, Ends::Esc))
    }
    /// Whether it undoes something half way, so it is not one step more.
    pub(super) fn undoes(&self) -> bool {
        matches!(self.what, What::Drag(_, _, Ends::Key(k)) if MEANWHILE[k] == "^z")
    }
    /// Does it, painting as the window does, and says what took too long.
    pub(super) fn make(&self, w: &mut Walk) -> Vec<Fault> {
        let (x, y) = (self.at.0 as f32, self.at.1 as f32);
        let mut slow = 0f64;
        let mut moved = |w: &mut Walk, x: f32, y: f32| {
            let t = testdir::CpuTimer::start();
            if w.app.move_to(x, y).0 {
                w.paint(1.);
            }
            slow = slow.max(t.elapsed().as_secs_f64());
        };
        w.app.modifiers(mods(self.held));
        moved(w, x, y);
        match self.what {
            What::Click(n) => {
                for k in 1..=n {
                    w.app.press(x, y, mods(self.held), k);
                    w.app.release(x, y);
                    w.paint(1.);
                }
            }
            What::Right => w.app.right_click(x, y),
            What::Wheel(d) => w.app.wheel(0., f64::from(d), mods(self.held)),
            What::Drag(n, (a, b), end) => {
                for k in 1..n {
                    w.app.press(x, y, mods(self.held), k);
                    w.app.release(x, y);
                }
                w.app.press(x, y, mods(self.held), n);
                HOLDING.set(w.app.dnd != Drag::No);
                w.paint(1.);
                let (a, b) = (a as f32, b as f32);
                for k in 1..=4 {
                    let t = k as f32 / 4.;
                    moved(w, x + (a - x) * t, y + (b - y) * t);
                    if k == 2 {
                        match end {
                            Ends::Wheel => {
                                w.app.wheel(0., 60., Mods::default());
                                w.paint(1.);
                            }
                            Ends::Late(k) => {
                                w.app.modifiers(mods(k));
                                w.paint(1.);
                            }
                            Ends::Both => {
                                w.app.right_click(x + (a - x) * t, y + (b - y) * t);
                                w.paint(1.);
                            }
                            Ends::Key(k) => w.keys(MEANWHILE[k]),
                            _ => {}
                        }
                    }
                }
                if end == Ends::Esc {
                    w.app.key(Key::Esc, mods(self.held), None);
                    w.paint(1.);
                    moved(w, a + 3., b + 3.);
                    w.app.release(a + 3., b + 3.);
                } else {
                    let (kind, to) = goes(w);
                    // What is refused is said.
                    let k = w.app.current;
                    w.app.tabs[k].note = None;
                    w.app.release(a, b);
                    let refused = w.app.tabs[k].note.is_some();
                    w.settle();
                    if let Some(l) = (!refused && !matches!(end, Ends::Both | Ends::Key(_))).then(|| elsewhere(w, kind, &to)).flatten() {
                        return vec![(format!("DROP {kind}"), l)];
                    }
                }
            }
        }
        w.app.modifiers(Mods::default());
        w.settle();
        if w.app.dnd != Drag::No {
            return vec![(format!("STUCK {}", self.kind()), "let go, and still held".into())];
        }
        if slow > MOVE { vec![(format!("SLOW {}", self.kind()), format!("{slow:.2} s in a move"))] } else { vec![] }
    }
}

/// What is under each point of the window that can be held, by kind: what the pointer looks like there and,
/// if it is a piece of the window, which.
fn places(w: &mut Walk) -> BTreeMap<String, Vec<(i32, i32)>> {
    let mut m: BTreeMap<String, Vec<(i32, i32)>> = BTreeMap::new();
    let content = w.app.content;
    let (ww, h) = (w.size.0 as i32, w.size.1 as i32);
    for y in (60..h - 2).step_by(5) {
        for x in (2..ww - 2).step_by(6) {
            // Not always on the same line.
            let (x, y) = (x + y % 3, y + x % 5);
            let a = w.app.area(x as f32, y as f32).map(|a| format!("{a:?}"));
            let over = inside(content, x as f32, y as f32);
            let name = match a {
                // The tools of the bar.
                Some(a) if y < content[1] as i32 && !a.starts_with("Bar") && !a.contains("Ruler") => continue,
                Some(a) if HELD.iter().any(|k| a.starts_with(k)) && !["Menu", "GoTo"].iter().any(|k| a.contains(k)) => a.chars().filter(|c| !c.is_ascii_digit()).collect(),
                Some(_) => continue,
                None if !over => continue,
                // An object of a text does not change the pointer.
                None => format!("{:?}{}", w.app.move_to(x as f32, y as f32).1, if matches!(w.app.vw_layout(), Some(v) if v.over_object(x as f32, y as f32)) { " object" } else { "" }),
            };
            m.entry(name).or_default().push((x, y));
        }
    }
    w.app.move_to(-9., -9.);
    m
}
/// The pieces of the window that are of the document, or that are held.
const HELD: &[&str] = &["WriterLayout(Ruler", "Sheet(", "Bar { ", "Data(", "Impress(", "Writer(", "Slicer", "Control"];

fn gesture(w: &mut Walk, dice: &mut Dice) -> Option<Gesture> {
    let m = places(w);
    let kinds: Vec<&String> = m.keys().collect();
    if kinds.is_empty() {
        return None;
    }
    let (ww, h) = (w.size.0 as i32, w.size.1 as i32);
    let kind = *dice.of(&kinds);
    let at = *dice.of(&m[kind]);
    let held = *dice.of(&[0, 0, 0, 0, 0, 1, 2, 3, 4]);
    let near = |dice: &mut Dice, r: usize| (at.0 + dice.below(2 * r) as i32 - r as i32, at.1 + dice.below(2 * r) as i32 - r as i32);
    let what = match dice.below(20) {
        0 => What::Click(1),
        1 => What::Click(2),
        2 => What::Click(3),
        3 => What::Right,
        4 => return Some(Gesture { at, held: *dice.of(&[0, 1, 1, 2]), what: What::Wheel(*dice.of(&[-240, -60, 60, 120, 400])) }),
        _ => {
            let to = match dice.below(8) {
                0 | 1 => near(dice, 25),
                2 | 3 => near(dice, 120),
                4 => {
                    let k = *dice.of(&kinds);
                    *dice.of(&m[k])
                }
                5 => *dice.of(&[(-40, at.1), (at.0, h + 40), (ww + 40, at.1), (at.0, -20), (at.0, 30)]),
                6 => if dice.below(2) == 0 { (at.0, near(dice, 200).1) } else { (near(dice, 200).0, at.1) },
                _ => *dice.of(&m[kind]),
            };
            let end = match dice.below(9) {
                0 | 1 => Ends::Esc,
                2 => Ends::Wheel,
                3 => Ends::Late(*dice.of(&[0, 1, 2, 3, 4])),
                4 => Ends::Key(dice.below(MEANWHILE.len())),
                5 => Ends::Both,
                _ => Ends::There,
            };
            What::Drag(*dice.of(&[1, 1, 1, 1, 1, 2]), to, end)
        }
    };
    Some(Gesture { at, held, what })
}
/// Other ways of looking at a document, where the mouse finds other things.
const VIEWS: &[(&str, &[&str])] = &[
    ("writer", &["WebView", "Track(Record", "Cmd(Split", "Shared(Split"]),
    ("calc", &["Freeze", "CalcAct::Split", "Calc(Split", "PageView", "BreakView", "Formulas)"]),
    ("impress", &["Impress(Mode(1", "Impress(Mode(2", "Impress(Mode(4", "Impress(Mode(3", "Impress(Extra(Obj(Snap(Add", "Curve(Points", "Impress(Extra(Crop"]),
    ("draw", &["Impress(Extra(Obj(Snap(Add", "Curve(Points", "Extra(Crop"]),
];
/// One, two or three gestures, each one where the one before left things.
fn gestures(c: &Case, kind: &str, dice: &mut Dice, orders: &[(String, Action)]) -> Vec<Do> {
    let mut w = c.open();
    let mut v = vec![];
    let views = VIEWS.iter().find(|k| k.0 == kind).unwrap().1;
    let views: Vec<Action> = orders.iter().map(|o| o.1).filter(|a| views.iter().any(|n| format!("{a:?}").contains(n))).collect();
    if dice.below(3) == 0 && !views.is_empty() {
        let a = *dice.of(&views);
        give(&mut w, a, &How::AsIs);
        calm(&mut w);
        v.push(Do::Order(a, How::AsIs));
    }
    let keys = KEYS.iter().find(|k| k.0 == kind).unwrap().1;
    if dice.below(3) == 0 {
        let at = (500 + dice.below(300) as i32, 400 + dice.below(200) as i32);
        let g = Gesture { at, held: u8::from(dice.below(3) > 0), what: What::Wheel(*dice.of(&[-180, -60, 60, 120, 300])) };
        g.make(&mut w);
        v.push(Do::Mouse(g));
    }
    for i in 0..1 + dice.below(3) {
        if i > 0 && dice.below(3) == 0 {
            let d = if dice.below(2) == 0 { Some(Do::Keys(dice.of(keys))) } else { order(dice, orders, None) };
            match &d {
                Some(Do::Order(a, how)) => drop(give(&mut w, *a, how)),
                Some(Do::Keys(k)) => w.keys(k),
                _ => {}
            }
            v.extend(d);
            calm(&mut w);
        }
        if w.app.tabs.len() != 1 {
            break;
        }
        let Some(g) = gesture(&mut w, dice) else { break };
        g.make(&mut w);
        calm(&mut w);
        v.push(Do::Mouse(g));
        if dice.below(8) == 0 {
            v.extend([Do::Undo, Do::Redo]);
        }
    }
    v
}

/// Without what is not of the document: the button of the last fill and the lines under the misspelt words.
fn seen(w: &mut Walk) -> (Vec<u32>, Rect) {
    w.app.calc.filled = None;
    if w.app.spelling_active().0 {
        w.app.spell_cmd(spelling::Oo::Activate);
    }
    w.seen()
}
/// What is on screen from the start of the document, at its size: once all is undone it is what there was, and what is
/// saved in its own format looks the same when it is opened.
fn on_screen(c: &Case, base: &Base, first: &(Vec<u32>, Rect), seq: &[Do], d: &std::path::Path) -> Vec<Fault> {
    let looks = |s: &Do| match s {
        Do::Mouse(g) => matches!(g.what, What::Wheel(_)) && g.held & 1 > 0,
        // What the orders leave open, or switch, is not of the document.
        Do::Order(..) => true,
        _ => false,
    };
    if seq.iter().any(looks) {
        return vec![];
    }
    let mut w = c.open();
    for s in seq {
        match s {
            Do::Mouse(g) => drop(g.make(&mut w)),
            Do::Keys(k) => w.keys(k),
            Do::Order(a, how) => drop(give(&mut w, *a, how)),
            Do::Undo => undo(&mut w),
            Do::Redo => redo(&mut w),
        }
        calm(&mut w);
    }
    if w.app.writer_layout.no_blank() {
        return vec![];
    }
    let mut bad = vec![];
    let mut say = |what: &str, a: &(Vec<u32>, Rect), b: &(Vec<u32>, Rect)| {
        if let Some(x) = orders_text::pixels(a, b, SIZE.0) {
            if std::env::var_os("KEEP").is_some() {
                for (n, p) in [("a", a), ("b", b)] {
                    let _ = crate::save_png(&p.0, SIZE.0, SIZE.1, &d.join(format!("{}-{n}.png", what.replace(' ', "-"))).to_string_lossy());
                }
            }
            bad.push((what.to_string(), x));
        }
    };
    let own = c.file.extension().unwrap().to_string_lossy().into_owned();
    let now = seen(&mut w);
    let f = d.join("again").join(c.file.file_name().unwrap());
    let _ = std::fs::create_dir_all(d.join("again"));
    let _ = std::fs::remove_file(&f);
    if w.app.tabs.len() == 1 && w.app.convert_to(&f.with_extension(&own)).is_ok() {
        let sheet = w.app.sheet_view().map(|v| v.idx);
        let mut o = Walk::new(|_| {}, SIZE, false);
        o.app.open(f);
        o.settle();
        o.app.load_editing();
        o.app.prepare_slides().ok();
        o.settle();
        if let (Some(i), Some(v)) = (sheet, o.app.sheet_view()) {
            v.go_to_sheet(i);
        }
        say("SCREEN AGAIN", &now, &seen(&mut o));
    }
    for _ in 0..30 {
        if w.file().is_ok_and(|p| same(&base.parts, &all_said(&p))) {
            say("SCREEN UNDONE", first, &seen(&mut w));
            break;
        }
        undo(&mut w);
    }
    bad
}

/// As `order_pairs`, with its same variables: `MOUSE_WHERE=1` says what can be held in each place, `MOUSE_SHOT=1`
/// leaves what is on screen after `PAIRS_ONLY`.
#[test]
#[ignore = "run apart, with an empty home"]
fn mouse_orders() {
    let Some(d) = std::env::var_os("KEPT_DIR").map(PathBuf::from) else { return };
    let Some(home) = std::env::var_os(ALONE) else { return };
    assert!(["HOME", "PATH", "XDG_RUNTIME_DIR"].iter().all(|k| std::env::var_os(k).as_ref() == Some(&home)), "not on its own");
    std::fs::create_dir_all(&d).unwrap();
    let num = |n: &str, or: u64| std::env::var(n).ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(or);
    std::panic::set_hook(Box::new(|i| PANICS.with(|p| p.borrow_mut().push(i.to_string().replace('\n', " ")))));
    let asked: &'static str = std::env::var("KEPT_PLACES").unwrap_or_default().leak();
    let odf = std::env::var_os("KEPT_ODF").is_some();
    for p in asked.split(';') {
        let t = std::time::Instant::now();
        let mut i = p.splitn(3, '/');
        let (kind, sample, keys) = (i.next().unwrap(), i.next().unwrap(), i.next().unwrap_or(""));
        let c = opened(&d, kind, sample, keys, odf);
        let place = format!("{kind}/{sample}/{keys}");
        if std::env::var_os("MOUSE_WHERE").is_some() {
            let t = testdir::CpuTimer::start();
            let m = places(&mut c.open());
            println!("{place} ({:.1} s): {}", t.elapsed().as_secs_f64(), m.iter().map(|(k, v)| format!("{k} {} {:?}", v.len(), v[0])).collect::<Vec<_>>().join(", "));
            continue;
        }
        let orders: Vec<(String, Action)> = c.open().orders().into_iter().filter(|(_, a)| !matches!(a, Action::Open | Action::Image | Action::Find) && !LEAVES.iter().chain(LOOKS).any(|x| format!("{a:?}").contains(x))).collect();
        let base = base(&c, &d);
        let first = seen(&mut c.open());
        let exts = others(&c.file.extension().unwrap().to_string_lossy());
        let seed = num("PAIRS_SEED", 1);
        let name = |v: &[Do]| v.iter().map(Do::said).collect::<Vec<_>>().join(" ;; ");
        let only = std::env::var("PAIRS_ONLY").ok().map(|s| s.split(" ;; ").map(|s| Do::read(s, &orders)).collect::<Vec<_>>());
        if let (Some(v), true) = (&only, std::env::var_os("MOUSE_SHOT").is_some()) {
            let mut w = c.open();
            for i in 0..=v.len() {
                let _ = crate::save_png(&w.px, w.size.0, w.size.1, &d.join(format!("shot-{i}.png")).to_string_lossy());
                match v.get(i) {
                    Some(Do::Mouse(g)) => drop(g.make(&mut w)),
                    Some(Do::Keys(k)) => w.keys(k),
                    Some(Do::Order(a, how)) => drop(give(&mut w, *a, how)),
                    Some(Do::Undo) => undo(&mut w),
                    Some(Do::Redo) => redo(&mut w),
                    None => {}
                }
                calm(&mut w);
            }
        }
        let (mut n, mut bad) = (0, 0);
        let mut known: HashMap<String, Vec<Fault>> = HashMap::new();
        let mut told = std::collections::HashSet::new();
        for k in 0..if only.is_some() { 1 } else { num("PAIRS", 100) } {
            let mut dice = Dice(seed.wrapping_mul(1_000_003).wrapping_add(k) ^ place.bytes().fold(7, |h: u64, b| h.wrapping_mul(31).wrapping_add(b as u64)));
            PANICS.with(|p| p.borrow_mut().clear());
            let made = only.clone().map(Ok).unwrap_or_else(|| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gestures(&c, kind, &mut dice, &orders))));
            let Ok(seq) = made else {
                bad += 1;
                eprintln!("@@ [{place}] PANIC | seed {seed} number {k} | {}", PANICS.with(|p| p.borrow().join(" | ")));
                continue;
            };
            let Some(mut v) = tried(&c, &base, &seq, &d, exts) else { continue };
            n += 1;
            let screen = |seq: &[Do]| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| on_screen(&c, &base, &first, seq, &d))).unwrap_or_else(|_| vec![("PANIC".into(), PANICS.with(|p| p.borrow().join(" | ")))]);
            if v.is_empty() {
                for (what, l) in screen(&seq) {
                    // The fewest gestures that still do it.
                    let some = (1..(1u32 << seq.len()) - 1).map(|m| (0..seq.len()).filter(|i| m >> i & 1 == 1).map(|i| seq[i].clone()).collect::<Vec<Do>>()).filter(|s| s.len() == 1).find(|s| screen(s).iter().any(|f| f.0 == what));
                    let less = some.unwrap_or_else(|| seq.clone());
                    if told.insert((what.clone(), name(&less))) {
                        bad += 1;
                        eprintln!("@@ [{place}] {what} | {} | {l}", name(&less));
                    }
                }
                v.clear();
            }
            for (what, l) in v {
                let (less, m) = if only.is_some() { (seq.clone(), None) } else { fewest(&c, &base, &seq, &what, &d, &mut known) };
                // What orders and keys do without the mouse is for the others.
                let mouse = less.iter().any(|s| matches!(s, Do::Mouse(g) if !matches!(g.what, What::Wheel(_))));
                if told.insert((what.clone(), name(&less))) {
                    bad += usize::from(mouse);
                    eprintln!("{} [{place}] {what} | {} | {}", if mouse || only.is_some() { "@@" } else { "##" }, name(&less), m.unwrap_or(l));
                }
            }
        }
        eprintln!("== [{place}] seed {seed}: {n} done, {bad} to look at, {:.0?}", t.elapsed());
    }
}

/// Where the short one looks, always the same ones.
#[cfg(target_os = "linux")]
const SHORT: &[&str] = &["writer/table/^Home Down ^Right ^+Right", "writer/picture/^Home Down ^Right ^+Right", "calc/merged/^Home Down Right", "calc/outline/^Home Right ^Space", "calc/shapes/^Home Down Right", "impress/group/Tab", "draw/lines/Tab", "draw/table/Tab"];

/// A few of them, on their own.
#[cfg(target_os = "linux")]
#[test]
fn a_few_mouse_orders() {
    a_few("mouse_orders::mouse_orders", SHORT, 6);
}

/// What each move takes in a big file, with what it paints, and letting go, in milliseconds of processor. Compiled as
/// the program is: `COST_FILE=big.docx cargo test --release -p app moves_in_a_big_file -- --ignored --nocapture`.
/// With `COST_KEYS` those keys are pressed first, and with `COST_CLICK=x,y` it is clicked there.
#[test]
#[ignore = "run apart, with a big file"]
fn moves_in_a_big_file() {
    let Some(file) = std::env::var_os("COST_FILE") else { return };
    let keys = std::env::var("COST_KEYS").unwrap_or_default();
    let click = std::env::var("COST_CLICK").ok().and_then(|s| s.split_once(',').map(|(a, b)| (a.parse::<f32>().unwrap(), b.parse::<f32>().unwrap())));
    let mut w = Walk::new(|_| {}, (1280, 860), false);
    w.app.open(file.into());
    w.settle();
    w.keys(&keys);
    if let Some((x, y)) = click {
        w.app.move_to(x, y);
        w.app.press(x, y, Mods::default(), 1);
        w.app.release(x, y);
    }
    w.settle();
    let ms = |t: &testdir::CpuTimer| t.elapsed().as_secs_f64() * 1e3;
    let mut hover = vec![];
    for k in 0..60 {
        let t = testdir::CpuTimer::start();
        if w.app.move_to(20. + 20. * k as f32, 200. + 9. * k as f32).0 {
            w.paint(1.);
        }
        hover.push(ms(&t));
    }
    hover.sort_by(f64::total_cmp);
    println!("@@ hover: {:.1} usual, {:.1} worst", hover[30], hover[59]);
    for (kind, at) in places(&mut w) {
        for (x, y) in [at[0], at[at.len() / 2]] {
            let (x, y) = (x as f32, y as f32);
            let was = recover::version(&w.app.tabs[0]);
            w.app.move_to(x, y);
            let t = testdir::CpuTimer::start();
            w.app.press(x, y, Mods::default(), 1);
            w.paint(1.);
            let (pressed, held, mut v) = (ms(&t), w.app.dnd != Drag::No, vec![]);
            for k in 1..=30 {
                let t = testdir::CpuTimer::start();
                if w.app.move_to(x + 3. * k as f32, y + 4. * k as f32).0 {
                    w.paint(1.);
                }
                v.push(ms(&t));
            }
            let t = testdir::CpuTimer::start();
            w.app.release(x + 90., y + 120.);
            w.paint(1.);
            let left = ms(&t);
            v.sort_by(f64::total_cmp);
            println!("@@ {kind} {x},{y}{}: {:.1} usual, {:.1} worst, press {pressed:.1}, let go {left:.1}", if held { "" } else { " (nothing held)" }, v[15], v[29]);
            w.settle();
            w.app.key(Key::Esc, Mods::default(), None);
            if recover::version(&w.app.tabs[0]) != was {
                undo(&mut w);
            }
            w.settle();
        }
    }
}
