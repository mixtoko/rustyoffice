//! `day KIND [--seed S] [--steps N] [--every N] [--menus] [--reopen] [--only STEP,…] [--minutes N [--each N]] [--in FILE] [--slow MS] [--where] [--profile]`: a whole day
//! with the program open (`rustyoffice::typing::Plan`), without a window, and what it uses all
//! along: heap, memory of the process, threads, open files, and instructions of each kind of step.
//!
//! `day KIND --chore NAME [--in FILE_OR_FOLDER] [--steps N]` does only one thing, again and again.
//!
//! With `--minutes` it lasts that long, and each so many minutes the document is changed by the first
//! one, so that what is held can be compared. Each look says too the milliseconds of processor that
//! half of the steps took, 95 of each 100 and the slowest one, and the longest wait by the clock;
//! `--slow` tells each step that takes more than so many.
//!
//! `--where` says, at the end, which code asked for the memory held after the first look, with the
//! document open and closed; `--profile`, where the time goes. Both give addresses, for `addr2line`. Linux only.
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("day: Linux only");
}
#[cfg(target_os = "linux")]
fn main() {
    linux::main()
}

#[cfg(target_os = "linux")]
mod linux {
    use fuzz::targets::Home;
    use rustyoffice::typing::{Chore, Plan, Typist, Watch, CHORES};
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::collections::{BTreeMap, HashMap};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    use std::sync::Mutex;

    // ---- Heap: what is held, and by whom. ----

    struct Counting;
    static LIVE: AtomicUsize = AtomicUsize::new(0);
    static WHO: AtomicBool = AtomicBool::new(false);
    /// One of so many bytes asked for is noted with its stack.
    const ONE_IN: usize = 32 << 10;
    /// Address of each one noted: its size, how many bytes it stands for and its stack.
    static NOTED: Mutex<Option<HashMap<usize, (usize, Vec<usize>)>>> = Mutex::new(None);
    thread_local! {
        static BUSY: Cell<bool> = const { Cell::new(false) };
        static SINCE: Cell<usize> = const { Cell::new(0) };
    }
    extern "C" {
        fn backtrace(b: *mut *mut std::ffi::c_void, n: i32) -> i32;
    }
    fn noted(p: usize, n: usize) {
        if !WHO.load(Relaxed) || p == 0 {
            return;
        }
        let _ = BUSY.try_with(|b| {
            let so_far = SINCE.get() + n;
            SINCE.set(so_far % ONE_IN);
            if so_far < ONE_IN || b.replace(true) {
                return;
            }
            let mut v = vec![std::ptr::null_mut(); 48];
            // SAFETY: room for that many.
            let k = unsafe { backtrace(v.as_mut_ptr(), 48) };
            let v = v[..k.max(0) as usize].iter().map(|x| *x as usize).collect();
            if let Some(m) = NOTED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                m.insert(p, (so_far / ONE_IN * ONE_IN, v));
            }
            b.set(false);
        });
    }
    fn forgotten(p: usize) {
        if !WHO.load(Relaxed) {
            return;
        }
        let _ = BUSY.try_with(|b| {
            if !b.replace(true) {
                if let Some(m) = NOTED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    m.remove(&p);
                }
                b.set(false);
            }
        });
    }
    // SAFETY: every call goes to `System`; the rest only counts.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = System.alloc(l);
            LIVE.fetch_add(l.size(), Relaxed);
            noted(p as usize, l.size());
            p
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            let p = System.alloc_zeroed(l);
            LIVE.fetch_add(l.size(), Relaxed);
            noted(p as usize, l.size());
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            forgotten(p as usize);
            System.dealloc(p, l);
            LIVE.fetch_sub(l.size(), Relaxed);
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
            forgotten(p as usize);
            let q = System.realloc(p, l, new);
            LIVE.fetch_add(new, Relaxed);
            LIVE.fetch_sub(l.size(), Relaxed);
            noted(q as usize, new);
            q
        }
    }
    #[global_allocator]
    static ALLOC: Counting = Counting;

    /// Which code holds what was noted, by the functions of this program in its stack.
    fn who(tag: &str) -> String {
        let was = WHO.swap(false, Relaxed);
        // What is let go of while it is told is noted too: only a copy can be looked at.
        let m = NOTED.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
        let mut by: HashMap<&[usize], (usize, usize)> = HashMap::new();
        for (n, v) in m.values() {
            let x = by.entry(v).or_default();
            (x.0, x.1) = (x.0 + n, x.1 + 1);
        }
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1 .0));
        let base = base();
        let mut o = String::new();
        for (stack, (n, times)) in v.iter().take(400) {
            o += &format!("{tag} {n} bytes in {times}:");
            stack.iter().for_each(|a| o += &format!(" {:#x}", a.wrapping_sub(base + 1)));
            o.push('\n');
        }
        WHO.store(was, Relaxed);
        o
    }
    /// Where the program was loaded.
    fn base() -> usize {
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
        maps.split('-').next().and_then(|s| usize::from_str_radix(s, 16).ok()).unwrap_or(0)
    }

    // ---- Where the time goes: the stack, each millisecond of processor. ----

    const MOST_SAMPLES: usize = 400_000;
    const DEEP: usize = 64;
    static SAMPLES: [std::sync::atomic::AtomicPtr<usize>; 1] = [std::sync::atomic::AtomicPtr::new(std::ptr::null_mut())];
    static TAKEN: AtomicUsize = AtomicUsize::new(0);
    extern "C" {
        fn signal(n: i32, f: usize) -> usize;
        fn setitimer(which: i32, new: *const [i64; 4], old: *mut [i64; 4]) -> i32;
    }
    extern "C" fn sampled(_: i32) {
        let i = TAKEN.fetch_add(1, Relaxed);
        let p = SAMPLES[0].load(Relaxed);
        if i < MOST_SAMPLES && !p.is_null() {
            // SAFETY: each sample writes in its own piece, zeroed and with room for so many.
            unsafe { backtrace(p.add(i * DEEP).cast(), DEEP as i32) };
        }
    }
    fn begin_samples() {
        // The first call loads what it needs, which cannot be done from the signal.
        noted(0, 0);
        let v = vec![0usize; MOST_SAMPLES * DEEP].leak();
        SAMPLES[0].store(v.as_mut_ptr(), Relaxed);
        // SAFETY: SIGPROF, and ITIMER_PROF each 1 ms.
        unsafe {
            backtrace(v.as_mut_ptr().cast(), 1);
            signal(27, sampled as *const () as usize);
            setitimer(2, &[0, 1000, 0, 1000], std::ptr::null_mut());
        }
    }
    fn samples() {
        // SAFETY: the timer off; nobody writes any more.
        let all = unsafe {
            setitimer(2, &[0; 4], std::ptr::null_mut());
            std::slice::from_raw_parts(SAMPLES[0].load(Relaxed), MOST_SAMPLES * DEEP)
        };
        let base = base();
        for v in all.chunks(DEEP).take(TAKEN.load(Relaxed)) {
            let at: Vec<String> = v.iter().take_while(|a| **a != 0).map(|a| format!("{:#x}", a.wrapping_sub(base + 1))).collect();
            println!("SAMPLE {}", at.join(" "));
        }
    }

    // ---- Instructions. ----

    extern "C" {
        fn syscall(n: i64, ...) -> i64;
        fn read(fd: i32, b: *mut std::ffi::c_void, n: usize) -> isize;
    }
    /// A counter for each kind of core there is.
    fn counters() -> Vec<i32> {
        let mut kinds: Vec<u64> = ["cpu_core", "cpu_atom"].iter().filter_map(|k| std::fs::read_to_string(format!("/sys/bus/event_source/devices/{k}/type")).ok()?.trim().parse().ok()).collect();
        if kinds.is_empty() {
            kinds.push(0);
        }
        kinds
            .iter()
            .filter_map(|k| {
                // PERF_TYPE_HARDWARE, 112 bytes; instructions; inherited, neither kernel nor hypervisor.
                let mut a = [0u64; 14];
                (a[0], a[1], a[5]) = (112 << 32, k << 32 | 1, 1 << 1 | 1 << 5 | 1 << 6);
                // SAFETY: perf_event_open with a whole attribute, for this process on any core.
                let fd = unsafe { syscall(298, a.as_ptr(), 0, -1, -1, 8) } as i32;
                (fd >= 0).then_some(fd)
            })
            .collect()
    }

    struct Seen {
        counters: Vec<i32>,
        began: u64,
        /// Of each kind of step since the last look: how many, and instructions.
        steps: BTreeMap<String, (u64, u64)>,
        first: BTreeMap<String, f64>,
        /// Milliseconds of each step: of this thread's processor, and by the clock.
        took: BTreeMap<String, Vec<(f64, f64)>>,
        started: (f64, std::time::Instant),
        who: bool,
        looks: usize,
        /// Steps that take more milliseconds than these are told.
        slow: f64,
        last: usize,
    }
    impl Seen {
        fn count(&self) -> u64 {
            self.counters
                .iter()
                .map(|f| {
                    let mut n = 0u64;
                    // SAFETY: eight bytes.
                    unsafe { read(*f, (&raw mut n).cast(), 8) };
                    n
                })
                .sum()
        }
    }
    fn status(what: &str) -> usize {
        let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        s.lines().find_map(|l| l.strip_prefix(what)?.trim_start_matches(':').split_whitespace().next()?.parse().ok()).unwrap_or(0)
    }
    /// Milliseconds of processor of this thread.
    fn thread_ms() -> f64 {
        extern "C" {
            fn clock_gettime(which: i32, t: *mut [i64; 2]) -> i32;
        }
        let mut t = [0i64; 2];
        // SAFETY: CLOCK_THREAD_CPUTIME_ID, and room for its seconds and nanoseconds.
        unsafe { clock_gettime(3, &raw mut t) };
        t[0] as f64 * 1e3 + t[1] as f64 / 1e6
    }
    impl Watch for Seen {
        fn begin(&mut self) {
            self.started = (thread_ms(), std::time::Instant::now());
            self.began = self.count();
        }
        fn end(&mut self, what: &str, did: &str) {
            let n = self.count() - self.began;
            let ms = thread_ms() - self.started.0;
            if ms > self.slow {
                println!("  SLOW {ms:.0} ms {what}: {did}");
            }
            self.took.entry(what.into()).or_default().push((ms, self.started.1.elapsed().as_secs_f64() * 1e3));
            let x = self.steps.entry(what.into()).or_default();
            (x.0, x.1) = (x.0 + 1, x.1 + n);
        }
        fn look(&mut self, step: usize, has: &str) {
            let files = std::fs::read_dir("/proc/self/fd").map_or(0, |d| d.count());
            println!("{step:>7} heap {:>7.1} MB  process {:>4} MB (own {:>4})  threads {:>2}  files {files:>3}  {has}", LIVE.load(Relaxed) as f64 / 1048576., status("VmRSS") >> 10, status("RssAnon") >> 10, status("Threads"));
            let mut line = String::new();
            for (k, (n, i)) in std::mem::take(&mut self.steps) {
                let each = i as f64 / n as f64 / 1e6;
                let first = *self.first.entry(k.clone()).or_insert(each);
                line += &format!(" {k} {each:.1}{}", if each > first * 1.5 { "!" } else { "" });
            }
            println!("        {line}");
            let mut line = String::new();
            for (k, mut v) in std::mem::take(&mut self.took) {
                let slowest = v.iter().map(|x| x.1).fold(0., f64::max);
                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                let at = |p: usize| v[(v.len() * p / 100).min(v.len() - 1)].0;
                line += &format!(" {k} {:.0}/{:.0}/{:.0}({slowest:.0})x{}", at(50), at(95), at(100), v.len());
            }
            if !line.is_empty() {
                println!("     ms {line}");
            }
            self.looks += 1;
            if self.who && step == self.last && has != "closed" {
                print!("{}", who("OPEN"));
            }
            if self.who && self.looks == 2 {
                *NOTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(HashMap::new());
                WHO.store(true, Relaxed);
            }
        }
    }

    pub fn main() {
        extern "C" {
            fn mallopt(what: i32, n: i32) -> i32;
        }
        // SAFETY: there are no other threads yet. M_ARENA_MAX, as in the program: otherwise it holds more.
        unsafe { mallopt(-8, 2) };
        let a: Vec<String> = std::env::args().skip(1).collect();
        let at = |k: &str| a.iter().position(|x| x == k);
        let number = |k: &str, d: usize| at(k).and_then(|i| a.get(i + 1)?.parse().ok()).unwrap_or(d);
        let Some(ext) = a.first().filter(|k| ["docx", "odt", "rtf", "xlsx", "ods", "csv", "tsv", "pptx", "odp", "odg"].contains(&k.as_str())) else {
            eprintln!("usage: day docx|odt|rtf|xlsx|ods|csv|tsv|pptx|odp|odg [--seed S] [--steps N] [--every N] [--menus] [--reopen] [--only STEP,...] [--minutes N [--each N]] [--in FILE] [--slow MS] [--where] [--profile]");
            std::process::exit(2);
        };
        let steps = number("--steps", 5000);
        let p = Plan { ext: ext.clone(), seed: number("--seed", 1) as u64, steps, every: number("--every", (steps / 20).max(1)), menus: at("--menus").is_some(), reopen: at("--reopen").is_some(), only: at("--only").and_then(|i| a.get(i + 1).cloned()), minutes: at("--minutes").map(|_| (number("--minutes", 60), number("--each", 5))), file: at("--in").and_then(|i| a.get(i + 1)).map(Into::into) };
        let home = Home::new();
        let dir = home.0.join("documents");
        std::fs::create_dir_all(&dir).expect("a folder for the documents");
        let mut w = Seen { counters: counters(), began: 0, steps: BTreeMap::new(), first: BTreeMap::new(), took: BTreeMap::new(), started: (0., std::time::Instant::now()), who: at("--where").is_some(), looks: 0, slow: at("--slow").map_or(f64::INFINITY, |_| number("--slow", 100) as f64), last: steps };
        let mut t = Typist::default();
        let profile = at("--profile").is_some();
        if profile {
            begin_samples();
        }
        if let Some(name) = at("--chore").and_then(|i| a.get(i + 1)) {
            let usual = CHORES.iter().find(|c| c.0 == name).map_or(1, |c| c.1);
            let times = number("--steps", usual);
            w.last = times;
            let c = Chore { name: name.clone(), file: at("--in").and_then(|i| a.get(i + 1)).map(Into::into), ext: ext.clone(), times, every: number("--every", (times / 10).max(1)) };
            if !t.chore(&c, &dir, &mut w) {
                eprintln!("the chores are: {}", CHORES.iter().map(|c| c.0).collect::<Vec<_>>().join(", "));
                std::process::exit(2);
            }
        } else {
            t.day(&p, &dir, &mut w);
        }
        if profile {
            samples();
        }
        if w.who {
            print!("{}", who("HELD"));
        }
    }
}
