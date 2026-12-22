//! Temporary directories for tests that clean up after themselves.
//!
//! [`TempDir`] is a fresh directory removed when it is dropped. [`shared`] is one directory per
//! test process for helpers that return a path outliving their scope; it is removed at exit.

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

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

#[cfg(test)]
mod tests {
    use super::*;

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
