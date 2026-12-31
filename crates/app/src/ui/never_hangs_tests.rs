//! Every order and every dialog of the menus with what multiplies the work: whole columns, whole sheets and
//! numbers that nobody means. None may take long or fill the memory.
use super::*;
use ::spreadsheet::Range;
use std::time::{Duration, Instant};

const VALUES: &[&str] = &["0", "-1", "1", "0,0001", "255", "32767", "1048576", "1048577", "1000000000", "1E9", "1E15", "1E308", "", "abc", "A:A", "1:1048576", "A1:XFD1048576"];
/// What is chosen: its name and its ranges.
const CHOSEN: &[(&str, &[&str])] = &[
    ("cell", &["B2"]),
    ("column", &["B1:B1048576"]),
    ("sheet", &["A1:XFD1048576"]),
    ("several", &["B1:B1048576", "D1:D1048576"]),
    ("row", &["A2:XFD2"]),
    ("empty", &["J1:J1048576"]),
];

/// A list of many rows, with numbers, dates, texts that are repeated and formulas.
fn list(rows: u32) -> Vec<u8> {
    let b = ::spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = ::spreadsheet::edit::Editor::new(b, false).unwrap();
    let mut v: Vec<(u32, u32, String)> = ["Uno", "Dos", "Texto", "Fecha", "Suma", "Clase"].iter().enumerate().map(|(c, t)| (0, c as u32, t.to_string())).collect();
    for f in 1..rows {
        let k = f as u64 * 7919 % 10007;
        v.push((f, 0, k.to_string()));
        v.push((f, 1, format!("{}", f % 97)));
        v.push((f, 2, format!("texto {k}, otro {f}")));
        v.push((f, 3, format!("{:02}/{:02}/20{:02}", f % 28 + 1, f % 12 + 1, f % 30)));
        v.push((f, 4, format!("=A{0}+B{0}", f + 1)));
        v.push((f, 5, ["rojo", "verde", "azul"][f as usize % 3].into()));
    }
    e.write(&mut l, 0, v).unwrap();
    e.bytes(&l).unwrap()
}
fn chosen(w: &mut Walk, v: &[&str]) {
    if let Some(View::Sheet(s)) = w.app.tabs.get_mut(0).map(|t| &mut t.view) {
        s.choose_all(v.iter().map(|r| Range::read(r).unwrap()).collect());
    }
    w.settle();
}
/// The most memory that has been in use since the last time, in MB.
fn memory() -> u64 {
    let t = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak = t.lines().find_map(|l| l.strip_prefix("VmHWM:")).and_then(|l| l.trim().trim_end_matches(" kB").parse::<u64>().ok()).unwrap_or(0);
    let _ = std::fs::write("/proc/self/clear_refs", "5");
    peak / 1024
}

struct Look {
    what: String,
    limit: Duration,
    mark: PathBuf,
    /// How many have been looked at, to go on from there.
    n: usize,
    from: usize,
}
impl Look {
    /// Whether it is its turn.
    fn begins(&mut self, what: String) -> bool {
        self.n += 1;
        self.what = what;
        if self.n <= self.from {
            return false;
        }
        let _ = std::fs::write(&self.mark, format!("{} {}", self.n, self.what));
        true
    }
    fn timed<T>(&mut self, how: &str, w: &mut Walk, f: impl FnOnce(&mut Walk) -> T) -> T {
        memory();
        let base = memory();
        let (t, cpu) = (Instant::now(), testdir::CpuTimer::start());
        let r = f(w);
        let (t, cpu, mb) = (t.elapsed(), cpu.elapsed(), memory().saturating_sub(base));
        if cpu > self.limit || t > self.limit * 4 || mb > 300 {
            let note = w.app.tabs.get(w.app.current).and_then(|t| t.note.clone());
            eprintln!("@@ {} | {how}: {} ms ({} ms by the clock), {mb} MB {note:?}", self.what, cpu.as_millis(), t.as_millis());
        }
        r
    }
}

#[test]
#[ignore = "run apart, with an empty home"]
fn nothing_hangs() {
    let Some(d) = std::env::var_os("KEPT_DIR").map(PathBuf::from) else { return };
    let Some(alone) = std::env::var_os(ALONE) else { return };
    assert!(["HOME", "PATH", "XDG_RUNTIME_DIR"].iter().all(|k| std::env::var_os(k).as_ref() == Some(&alone)), "not on its own");
    std::fs::create_dir_all(&d).unwrap();
    let env = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let named = std::env::var("KEPT_NAME").unwrap_or_default();
    let only = std::env::var("HANG_CHOSEN").unwrap_or_default();
    let fields = std::env::var_os("HANG_FIELDS").is_some();
    let file = d.join("list.xlsx");
    std::fs::write(&file, list(env("HANG_ROWS", 3000) as u32)).unwrap();
    let c = Case { file, keys: "" };
    let mut look = Look { what: String::new(), limit: Duration::from_millis(env("HANG_MS", 700) as u64), mark: d.join("mark"), n: 0, from: env("HANG_FROM", 0) };
    // What does not end is told, and the next time it goes on after it.
    let (seen, most) = (d.join("mark"), env("HANG_MOST", 60));
    std::thread::spawn(move || {
        let (mut last, mut since) = (String::new(), Instant::now());
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let now = std::fs::read_to_string(&seen).unwrap_or_default();
            if now != last {
                (last, since) = (now, Instant::now());
            } else if since.elapsed() > Duration::from_secs(most as u64) && !last.is_empty() {
                eprintln!("HANG {last}");
                std::process::exit(3);
            }
        }
    });
    std::panic::set_hook(Box::new(|i| eprintln!("@@ PANIC {}", i.to_string().replace('\n', " "))));
    for (name, ranges) in CHOSEN.iter().filter(|x| only.is_empty() || only.split(',').any(|o| o == x.0)) {
        let mut known = HashSet::new();
        let mut w = c.open();
        chosen(&mut w, ranges);
        let orders = w.orders();
        eprintln!("-- {name}: {} orders", orders.len());
        for (order, a) in orders {
            let s = format!("{a:?}");
            if !order.contains(&named) && !s.contains(&named) || LEAVES.iter().any(|x| s.contains(x)) && !THESE.iter().any(|x| s.contains(x)) {
                continue;
            }
            let start = || {
                let mut w = c.open();
                chosen(&mut w, ranges);
                w
            };
            if !fields {
                if !look.begins(format!("[{name}] {order} ({s})")) {
                    continue;
                }
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut w = start();
                    look.timed("opens", &mut w, |w| super::order(w, a));
                    if front(&w).is_some() {
                        let r = look.timed("accepts", &mut w, accept);
                        if r.is_err() {
                            cancel(&mut w);
                        }
                    }
                    look.timed("undo", &mut w, |w| w.keys("^z"));
                }));
                continue;
            }
            let mut queue: std::collections::VecDeque<Path> = [vec![]].into();
            while let Some(p) = queue.pop_front() {
                let Ok(Some(s)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| to(&mut start(), a, &p))) else { continue };
                let new: Vec<Told> = s.told.iter().filter(|t| known.insert((s.title.clone(), t.id, t.name.clone()))).cloned().collect();
                for t in new {
                    if t.kind == Is::Tabs && p.len() < 3 {
                        queue.extend((0..t.options).filter(|k| *k != t.at).map(|k| p.iter().cloned().chain([(Do::Page(t.id, k as u16), true)]).collect()));
                    }
                    if p.len() < 2 {
                        for x in changes(&t).into_iter().filter(|x| matches!(x, Do::Choose(..) | Do::Toggle(_))) {
                            queue.push_back(p.iter().cloned().chain([(x, true)]).collect());
                        }
                        if t.kind == Is::Button && !QUIET.iter().any(|x| t.name.contains(x)) {
                            queue.push_back(p.iter().cloned().chain([(Do::Press(t.id), true)]).collect());
                        }
                    }
                    if !matches!(t.kind, Is::Text) {
                        continue;
                    }
                    eprintln!("## {order} | {} | {:?} | {:?} «{}»", s.title, p.iter().map(|x| &x.0).collect::<Vec<_>>(), t.name, t.now);
                    for v in VALUES {
                        if !look.begins(format!("[{name}] {order} | {} | {:?} | {:?} «{}» ← «{v}»", s.title, p.iter().map(|x| &x.0).collect::<Vec<_>>(), t.name, t.now)) {
                            continue;
                        }
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            let mut w = start();
                            let Some(_) = to(&mut w, a, &p) else { return };
                            look.timed("writes", &mut w, |w| act(w, &Do::Write(t.id, v.to_string())));
                            if look.timed("accepts", &mut w, accept).is_err() {
                                cancel(&mut w);
                            }
                            look.timed("undo", &mut w, |w| w.keys("^z"));
                        }));
                    }
                }
            }
        }
    }
    eprintln!("== {} looked at", look.n);
}
