//! `fuzz TARGET [--seconds N] [--seed S] [--work DIR]`: fuzzes one target for a while.
//!
//! The process supervises a child that does the work, so that what cannot be caught (a stack
//! overflow, an abort on a failed allocation) still leaves the input saved and the run going
//! on with another seed. In the child, each input runs under `catch_unwind`; a watchdog thread
//! reports an input that takes longer than `--hang` seconds of processor, or six times that on
//! the clock (with the stack, if `eu-stack` is there); allocations beyond `--mem-mb` fail, which aborts with the input saved.
//!
//! `fuzz TARGET --replay FILE...` feeds saved inputs to the target once.
use fuzz::targets::Target;
use fuzz::Fuzzer;
use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

// ---- Memory: a counting allocator with a ceiling (only in this binary). ----

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
/// Bytes the heap may hold; 0 is no limit.
static LIMIT: AtomicUsize = AtomicUsize::new(0);
static OVER: AtomicBool = AtomicBool::new(false);
/// MB of heap from which an input is reported (and kept) as heavy, unless `--heavy-mb` says.
const HEAVY_MB: usize = 256;

extern "C" {
    fn write(fd: i32, buf: *const std::ffi::c_void, count: usize) -> isize;
    fn setrlimit(resource: i32, rlim: *const RLimit) -> i32;
    fn prctl(option: i32, ...) -> i32;
    fn clock() -> std::ffi::c_long;
}
#[repr(C)]
struct RLimit {
    cur: u64,
    max: u64,
}
const RLIMIT_AS: i32 = 9;
const PR_SET_PTRACER: i32 = 0x5961_6d61;

/// Whether `extra` more bytes would go over the limit; says so once on stderr, without
/// allocating.
fn over(extra: usize) -> bool {
    let lim = LIMIT.load(Relaxed);
    if lim == 0 || LIVE.load(Relaxed).saturating_add(extra) <= lim {
        return false;
    }
    if !OVER.swap(true, Relaxed) {
        let m = b"\nfuzz: MEMORY LIMIT: an input asked for more heap than --mem-mb allows\n";
        // SAFETY: a valid buffer and its length.
        unsafe { write(2, m.as_ptr().cast(), m.len()) };
    }
    true
}
fn grew(n: usize) {
    let now = LIVE.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(now, Relaxed);
}

// SAFETY: every call goes to `System`; the counters only decide whether to fail first.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if over(l.size()) {
            return std::ptr::null_mut();
        }
        let p = System.alloc(l);
        if !p.is_null() {
            grew(l.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if over(l.size()) {
            return std::ptr::null_mut();
        }
        let p = System.alloc_zeroed(l);
        if !p.is_null() {
            grew(l.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l);
        LIVE.fetch_sub(l.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        if new > l.size() && over(new - l.size()) {
            return std::ptr::null_mut();
        }
        let q = System.realloc(p, l, new);
        if !q.is_null() {
            if new > l.size() {
                grew(new - l.size());
            } else {
                LIVE.fetch_sub(l.size() - new, Relaxed);
            }
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

// ---- Options ----

struct Options {
    target: Target,
    seconds: u64,
    seed: Option<u64>,
    iterations: Option<u64>,
    work: PathBuf,
    hang: u64,
    mem_mb: usize,
    heavy_mb: usize,
    child: bool,
    replay: Vec<PathBuf>,
    check_seeds: bool,
}

const USAGE: &str = "usage: fuzz TARGET [--seconds N] [--seed S] [--iterations N] [--work DIR] [--hang SECONDS (5; 30 for encryption and signatures)] [--mem-mb MB] [--heavy-mb MB]\n       fuzz TARGET --replay FILE...\n       fuzz TARGET --check-seeds\ntargets: svg encryption slides sheets docx binary plain metafile picture clipboard odf embedded pdf redact signatures, and typing, convert, mcp and updates if built with --features typing";

fn options() -> Result<Options, String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let target = a.first().and_then(|t| Target::from_name(t)).ok_or(USAGE)?;
    let mut o = Options { target, seconds: 60, seed: None, iterations: None, work: PathBuf::from("target/fuzz"), hang: target.hang_secs(), mem_mb: 2048, heavy_mb: HEAVY_MB, child: false, replay: vec![], check_seeds: false };
    let mut i = 1;
    let num = |i: usize| a.get(i).and_then(|v| v.parse::<u64>().ok()).ok_or(format!("{} needs a number\n{USAGE}", a[i - 1]));
    while i < a.len() {
        match a[i].as_str() {
            "--seconds" => o.seconds = num(i + 1)?,
            "--seed" => o.seed = Some(num(i + 1)?),
            "--iterations" => o.iterations = Some(num(i + 1)?),
            "--hang" => o.hang = num(i + 1)?.max(1),
            "--mem-mb" => o.mem_mb = num(i + 1)? as usize,
            "--heavy-mb" => o.heavy_mb = num(i + 1)? as usize,
            "--work" => o.work = a.get(i + 1).map(PathBuf::from).ok_or(USAGE)?,
            "--child" => {
                o.child = true;
                i += 1;
                continue;
            }
            "--check-seeds" => {
                o.check_seeds = true;
                i += 1;
                continue;
            }
            "--replay" => {
                o.replay = a[i + 1..].iter().map(PathBuf::from).collect();
                break;
            }
            _ => return Err(USAGE.into()),
        }
        i += 2;
    }
    Ok(o)
}

pub(crate) fn main() -> ExitCode {
    let o = match options() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    if !o.replay.is_empty() {
        return replay(&o);
    }
    if o.check_seeds {
        let mut r = fuzz::targets::Runner::default();
        for (i, b) in o.target.seeds().iter().enumerate() {
            let t = Instant::now();
            let ok = r.run(o.target, b);
            println!("seed {i}: {} bytes, {} in {:.1?}", b.len(), if ok { "read" } else { "REJECTED" }, t.elapsed());
        }
        return ExitCode::SUCCESS;
    }
    if let Err(e) = std::fs::create_dir_all(&o.work) {
        eprintln!("fuzz: cannot create {}: {e}", o.work.display());
        return ExitCode::from(2);
    }
    if o.child {
        child(&o)
    } else {
        supervise(&o)
    }
}

// ---- Panics: the first one of each input, with where it happened. ----

static PANIC: Mutex<Option<String>> = Mutex::new(None);
/// Whether a panic keeps where it came from (the frames in this workspace): in `--replay`.
static TRACE: AtomicBool = AtomicBool::new(false);

fn quiet_panics() {
    std::panic::set_hook(Box::new(|info| {
        let msg = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let at = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
        let trace = if TRACE.load(Relaxed) {
            let b = std::backtrace::Backtrace::force_capture().to_string();
            let frames: Vec<&str> = b.lines().map(str::trim).filter(|l| l.starts_with("at ./crates/") || l.starts_with("at crates/")).filter(|l| !l.contains("crates/fuzz/")).take(12).collect();
            format!("\n    {}", frames.join("\n    "))
        } else {
            String::new()
        };
        let mut p = PANIC.lock().unwrap_or_else(|e| e.into_inner());
        // The first one counts: a scoped thread's panic is raised again by its parent.
        if p.is_none() {
            *p = Some(format!("{at}\t{msg}{trace}"));
        }
    }));
}

fn short(s: &str, n: usize) -> String {
    let mut o: String = s.chars().take(n).collect();
    if o.len() < s.len() {
        o.push('…');
    }
    o
}

fn replay(o: &Options) -> ExitCode {
    quiet_panics();
    TRACE.store(true, Relaxed);
    let mut r = fuzz::targets::Runner::default();
    let mut bad = false;
    for p in &o.replay {
        let Ok(b) = std::fs::read(p) else {
            println!("{}: cannot read", p.display());
            continue;
        };
        // A saved `.current` file starts with the iteration number.
        let b = if p.extension().is_some_and(|e| e == "current") && b.len() >= 8 { b[8..].to_vec() } else { b };
        *PANIC.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let t = Instant::now();
        PEAK.store(LIVE.load(Relaxed), Relaxed);
        let base = LIVE.load(Relaxed);
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| r.run(o.target, &b)));
        let took = t.elapsed();
        let hidden = matches!(o.target.name(), "typing" | "convert" | "mcp" | "updates") && PANIC.lock().is_ok_and(|p| p.is_some());
        match res {
            Ok(ok) if !hidden => println!("{}: {} in {took:.1?}, peak heap {} MB", p.display(), if ok { "read" } else { "rejected" }, (PEAK.load(Relaxed) - base) >> 20),
            _ => {
                bad = true;
                let m = PANIC.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
                println!("{}: PANIC at {} in {took:.1?}", p.display(), short(&m, 2000));
            }
        }
    }
    if bad {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

// ---- The child: the loop itself. ----

static STARTED: OnceLock<Instant> = OnceLock::new();
/// Nanoseconds since `STARTED` when the current input began; 0 between inputs.
static BEGAN: AtomicU64 = AtomicU64::new(0);
static ITER: AtomicU64 = AtomicU64::new(0);
/// Processor time spent when the current input began, in nanoseconds.
static BEGAN_CPU: AtomicU64 = AtomicU64::new(0);

/// Processor time this process has spent, in nanoseconds.
fn cpu() -> u64 {
    // SAFETY: no arguments. In microseconds, whatever the system (POSIX).
    unsafe { clock() }.max(0) as u64 * 1000
}
/// Whether an input is stuck: on the clock alone, a busy machine makes slow what is not. What
/// waits for something that never comes spends no processor, hence the second limit.
fn stuck(hang: u64, clock: u64, cpu: u64) -> bool {
    clock >= hang && cpu >= hang || clock >= hang * 6
}

fn files(o: &Options) -> (PathBuf, PathBuf) {
    let t = o.target.name();
    (o.work.join(format!("{t}.current")), o.work.join(format!("{t}.stats")))
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// The stack of every thread, from `eu-stack` (elfutils) if it is installed.
fn stacks() -> String {
    let pid = std::process::id().to_string();
    let out = Command::new("timeout").args(["10", "eu-stack", "-s", "-p", &pid]).output();
    match out {
        Ok(o) => {
            let s = String::from_utf8_lossy(&o.stdout);
            // The main thread (the first) does the work; its frames are enough.
            s.lines().skip_while(|l| !l.starts_with("TID")).skip(1).take_while(|l| !l.starts_with("TID")).take(60).collect::<Vec<_>>().join("\n")
        }
        Err(_) => "(eu-stack not available)".into(),
    }
}

fn watchdog(o: &Options, seed: u64) {
    let hang = Duration::from_secs(o.hang);
    let (current, _) = files(o);
    let dir = o.work.clone();
    let name = o.target.name();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(50));
        let b = BEGAN.load(Relaxed);
        let now = STARTED.get().map_or(0, |s| s.elapsed().as_nanos() as u64);
        if b == 0 || !stuck(hang.as_nanos() as u64, now.saturating_sub(b), cpu().saturating_sub(BEGAN_CPU.load(Relaxed))) {
            continue;
        }
        let it = ITER.load(Relaxed);
        let saved = dir.join(format!("{name}-hang-{seed}-{it}.bin"));
        let copied = std::fs::read(&current).ok().map(|c| std::fs::write(&saved, &c[8.min(c.len())..]));
        println!("fuzz: HANG target={name} seed={seed} iteration={it}: over {}s; input {} {}", hang.as_secs(), saved.display(), if copied.is_some() { "saved" } else { "NOT saved" });
        println!("{}", stacks());
        std::process::exit(3);
    });
}

fn child(o: &Options) -> ExitCode {
    // SAFETY: plain system calls with valid arguments.
    unsafe {
        // Room for the heap limit plus what the allocator cannot see; a backstop only.
        let l = RLimit { cur: ((o.mem_mb as u64) << 20).saturating_mul(4).max(8 << 30), max: u64::MAX };
        setrlimit(RLIMIT_AS, &l);
        // Lets eu-stack attach to this process whatever the Yama setting.
        prctl(PR_SET_PTRACER, usize::MAX);
    }
    quiet_panics();
    STARTED.get_or_init(Instant::now);
    let seed = o.seed.unwrap_or(1);
    let name = o.target.name();
    let (current, stats) = files(o);
    let mut f = Fuzzer::new(o.target, seed);
    println!("fuzz: target={name} seed={seed} seeds={} seconds={} hang={}s heap limit={} MB", f.num_seeds(), o.seconds, o.hang, o.mem_mb);
    watchdog(o, seed);
    // Seeds are read before the limit is set: they are valid files of any size.
    LIMIT.store(o.mem_mb << 20, Relaxed);
    let start = Instant::now();
    let deadline = start + Duration::from_secs(o.seconds);
    let (mut accepted, mut panics) = (0u64, 0u64);
    // Heap of the heaviest input so far, and of the whole run.
    let (mut heaviest, mut peak) = (o.heavy_mb << 20, 0usize);
    let mut last = Instant::now();
    let mut it = 0u64;
    let write_stats = |it: u64, accepted: u64, panics: u64, secs: f64| {
        let _ = std::fs::write(&stats, format!("{it} {accepted} {panics} {secs:.0}\n"));
    };
    while Instant::now() < deadline && o.iterations.is_none_or(|n| it < n) {
        it += 1;
        ITER.store(it, Relaxed);
        let input = f.input();
        let mut rec = it.to_le_bytes().to_vec();
        rec.extend_from_slice(&input);
        let _ = std::fs::write(&current, &rec);
        drop(rec);
        *PANIC.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let base = LIVE.load(Relaxed);
        // The limit counts what this input allocates, on top of what is already held.
        LIMIT.store(base + (o.mem_mb << 20), Relaxed);
        PEAK.store(base, Relaxed);
        BEGAN_CPU.store(cpu(), Relaxed);
        BEGAN.store(STARTED.get().map_or(1, |s| s.elapsed().as_nanos() as u64).max(1), Relaxed);
        let runner = &mut f.runner;
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| runner.run(o.target, &input)));
        BEGAN.store(0, Relaxed);
        let used = PEAK.load(Relaxed).saturating_sub(base);
        peak = peak.max(PEAK.load(Relaxed));
        if used > heaviest {
            // Not a failure, but a small input that needs this much is worth a look.
            heaviest = used;
            let saved = o.work.join(format!("{name}-heavy.bin"));
            let _ = std::fs::write(&saved, &input);
            println!("fuzz: HEAVY target={name} seed={seed} iteration={it}: {} MB of heap for {} KB of input; input {}", used >> 20, input.len() >> 10, saved.display());
        }
        // The app lives through a panic in one of its threads: nobody sees it, but it is one.
        let hidden = matches!(o.target.name(), "typing" | "convert" | "mcp" | "updates") && PANIC.lock().is_ok_and(|p| p.is_some());
        match res {
            Ok(true) if !hidden => {
                accepted += 1;
                f.keep(input);
            }
            Ok(false) if !hidden => {}
            _ => {
                panics += 1;
                let m = PANIC.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
                let at = m.split('\t').next().unwrap_or("").to_string();
                let saved = o.work.join(format!("{name}-panic-{:016x}.bin", hash(&at)));
                // One file per place in the code; a smaller input replaces a larger one.
                let known = std::fs::metadata(&saved).ok().map(|m| m.len());
                if known.is_none_or(|n| (input.len() as u64) < n) {
                    let _ = std::fs::write(&saved, &input);
                }
                if known.is_none() {
                    println!("fuzz: PANIC target={name} seed={seed} iteration={it} at {}; input {}", short(&m, 400), saved.display());
                }
            }
        }
        if last.elapsed() > Duration::from_secs(30) {
            last = Instant::now();
            let s = start.elapsed().as_secs_f64();
            println!("fuzz: {name} {it} inputs in {s:.0}s ({:.0}/s), {accepted} read, {panics} panics, pool {}, peak heap {} MB", it as f64 / s, f.pool_len(), peak >> 20);
            write_stats(it, accepted, panics, s);
        }
    }
    let s = start.elapsed().as_secs_f64();
    write_stats(it, accepted, panics, s);
    println!("fuzz: DONE target={name} seed={seed} inputs={it} seconds={s:.0} read={accepted} panics={panics} peak heap {} MB", peak >> 20);
    let _ = std::fs::remove_file(&current);
    ExitCode::SUCCESS
}

// ---- The supervisor ----

fn supervise(o: &Options) -> ExitCode {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("fuzz: {e}");
            return ExitCode::from(2);
        }
    };
    let name = o.target.name();
    let (current, stats) = files(o);
    let mut seed = o.seed.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 & 0xFFFF_FFFF));
    let start = Instant::now();
    let end = start + Duration::from_secs(o.seconds);
    let (mut total, mut children, mut problems, mut panics) = (0u64, 0u32, 0u32, 0u64);
    loop {
        let left = end.saturating_duration_since(Instant::now()).as_secs();
        if left == 0 && children > 0 {
            break;
        }
        children += 1;
        let _ = std::fs::remove_file(&stats);
        let mut c = Command::new(&exe);
        c.arg(name).args(["--child", "--seed", &seed.to_string(), "--seconds", &left.max(1).to_string(), "--work"]).arg(&o.work);
        c.args(["--hang", &o.hang.to_string(), "--mem-mb", &o.mem_mb.to_string(), "--heavy-mb", &o.heavy_mb.to_string()]);
        if let Some(n) = o.iterations {
            c.args(["--iterations", &n.to_string()]);
        }
        let status = match c.status() {
            Ok(s) => s,
            Err(e) => {
                eprintln!("fuzz: cannot run the child: {e}");
                return ExitCode::from(2);
            }
        };
        let written = std::fs::read_to_string(&stats).unwrap_or_default();
        let number = |i: usize| written.split_whitespace().nth(i).and_then(|n| n.parse::<u64>().ok());
        let done = number(0);
        panics += number(2).unwrap_or(0);
        if status.success() {
            total += done.unwrap_or(0);
            break;
        }
        problems += 1;
        // The child died on an input: the last one it wrote down.
        let last = std::fs::read(&current).unwrap_or_default();
        let it = last.get(..8).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap_or_default()));
        total += it.max(done.unwrap_or(0));
        if status.code() != Some(3) {
            let why = exit_reason(&status);
            let saved = o.work.join(format!("{name}-{why}-{seed}-{it}.bin"));
            let _ = std::fs::write(&saved, last.get(8..).unwrap_or_default());
            println!("fuzz: CRASH target={name} seed={seed} iteration={it}: {why} (stack overflow, abort or memory limit: see above); input {}", saved.display());
        }
        let _ = std::fs::remove_file(&current);
        if o.iterations.is_some() {
            break;
        }
        // Another seed: the same one would find the same input again.
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 16;
    }
    println!("fuzz: SUMMARY target={name} inputs={total} seconds={:.0} children={children} panics={panics} hangs/crashes={problems} work={}", start.elapsed().as_secs_f64(), o.work.display());
    if problems > 0 || panics > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// "signal11" for a child killed by a signal (Unix), "exit code Some(n)" otherwise.
fn exit_reason(status: &std::process::ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(s) = status.signal() {
            return format!("signal{s}");
        }
    }
    format!("exit code {:?}", status.code())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_busy_machine_is_not_a_hang() {
        let s = |clock, cpu| super::stuck(5, clock, cpu);
        assert!(!s(4, 4) && !s(12, 2) && !s(4, 20), "slow, or with several threads");
        assert!(s(5, 5) && s(30, 0), "a loop, and a wait for ever");
        let a = super::cpu();
        while super::cpu() < a + 2_000_000 {}
    }
}
