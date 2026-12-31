//! Temporary directories for tests that clean up after themselves, and a clock for the tests
//! that check that something is quick ([`CpuTimer`]). [`package`] checks a saved document as strictly
//! as other programs do.
//!
//! [`TempDir`] is a fresh directory removed when it is dropped. [`shared`] is one directory per
//! test process for helpers that return a path outliving their scope; it is removed at exit.

pub mod charts;
pub mod odd;
pub mod package;

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn next() -> usize {
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

/// A fresh, unique directory under the system temp dir, removed recursively on drop.
#[derive(Debug)]
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// Creates `<temp_dir>/rustyoffice-test-<prefix>-<pid>-<counter>`.
    pub fn new(prefix: &str) -> TempDir {
        let path = std::env::temp_dir().join(format!("rustyoffice-test-{prefix}-{}-{}", std::process::id(), next()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create test temp dir");
        TempDir { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Deref for TempDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

extern "C" {
    fn atexit(cb: extern "C" fn()) -> i32;
}

static SHARED: OnceLock<PathBuf> = OnceLock::new();

extern "C" fn remove_shared() {
    if let Some(p) = SHARED.get() {
        let _ = std::fs::remove_dir_all(p);
    }
}

/// One directory per process (`<temp_dir>/rustyoffice-test-<pid>`), removed when the process exits.
pub fn shared() -> &'static Path {
    SHARED.get_or_init(|| {
        let p = std::env::temp_dir().join(format!("rustyoffice-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("create shared test temp dir");
        // SAFETY: registers a plain function with no captured state; it only touches a static.
        unsafe {
            atexit(remove_shared);
        }
        p
    })
}

/// A unique path `<shared>/<counter>-<name>` inside [`shared`] (nothing is created there).
pub fn shared_file(name: &str) -> PathBuf {
    shared().join(format!("{}-{name}", next()))
}

/// Measures the processor time this thread uses, for tests that check that something is not
/// slow: what other programs and tests take from the machine does not count. Only for work done
/// in the calling thread. Where there is no such clock (Windows), the time that passes.
/// `RUSTYOFFICE_TEST_SLOWNESS=10` says that this machine is ten times slower than usual, and the
/// time is divided by it: the limits are there to catch what never ends, not to compare machines.
#[derive(Clone, Copy, Debug)]
pub struct CpuTimer(Duration);

impl CpuTimer {
    pub fn start() -> CpuTimer {
        CpuTimer(thread_time())
    }
    pub fn elapsed(&self) -> Duration {
        thread_time().saturating_sub(self.0).div_f64(slowness())
    }
}

fn slowness() -> f64 {
    static FACTOR: OnceLock<f64> = OnceLock::new();
    *FACTOR.get_or_init(|| std::env::var("RUSTYOFFICE_TEST_SLOWNESS").ok().and_then(|v| v.parse().ok()).filter(|v| (1. ..=100.).contains(v)).unwrap_or(1.))
}

#[cfg(all(any(target_os = "linux", target_os = "macos"), target_pointer_width = "64"))]
fn thread_time() -> Duration {
    #[repr(C)]
    struct Timespec {
        s: i64,
        ns: i64,
    }
    extern "C" {
        fn clock_gettime(clock: i32, t: *mut Timespec) -> i32;
    }
    // CLOCK_THREAD_CPUTIME_ID.
    const CLOCK: i32 = if cfg!(target_os = "macos") { 16 } else { 3 };
    let mut t = Timespec { s: 0, ns: 0 };
    // SAFETY: a valid pointer to what the call fills in; `timespec` is two 64-bit integers here.
    let r = unsafe { clock_gettime(CLOCK, &mut t) };
    assert_eq!(r, 0, "the clock of the thread");
    Duration::new(t.s as u64, t.ns as u32)
}
#[cfg(not(all(any(target_os = "linux", target_os = "macos"), target_pointer_width = "64")))]
fn thread_time() -> Duration {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_counts_work() {
        let t = CpuTimer::start();
        let mut x = 1u64;
        while t.elapsed() < Duration::from_millis(5) {
            x = std::hint::black_box(x.wrapping_mul(3));
        }
        assert!(t.elapsed() >= Duration::from_millis(5));
    }

    #[cfg(all(any(target_os = "linux", target_os = "macos"), target_pointer_width = "64"))]
    #[test]
    fn timer_does_not_count_waiting() {
        let t = CpuTimer::start();
        std::thread::sleep(Duration::from_millis(300));
        assert!(t.elapsed() < Duration::from_millis(200), "{:?}", t.elapsed());
    }

    #[test]
    fn drop_removes_the_directory() {
        let d = TempDir::new("self");
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub/f.txt"), b"hi").unwrap();
        let p = d.path().to_path_buf();
        assert!(p.is_dir());
        drop(d);
        assert!(!p.exists());
    }

    #[test]
    fn names_are_unique() {
        let a = TempDir::new("self");
        let b = TempDir::new("self");
        assert_ne!(a.path(), b.path());
        assert!(a.file_name().unwrap().to_str().unwrap().starts_with("rustyoffice-test-self-"));
        assert_ne!(shared_file("x"), shared_file("x"));
    }

    #[test]
    fn shared_dir_exists() {
        assert!(shared().is_dir());
        assert_eq!(shared(), shared());
        let f = shared_file("f.txt");
        assert_eq!(f.parent(), Some(shared()));
        std::fs::write(&f, b"ok").unwrap();
        assert!(f.is_file());
    }
}
