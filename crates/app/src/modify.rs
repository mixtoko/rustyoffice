//! «Password to modify» and «read-only recommended» between the readers and the tabs.
//!
//! The readers only return a package, often a translation that has lost them. While a tab is
//! being read, what its file says is noted here, for the thread that reads it.
use encryption::modify::Modify;
use std::cell::RefCell;

thread_local! {
    static SEEN: RefCell<Option<Modify>> = const { RefCell::new(None) };
}

/// Runs a reader, and returns too what its file says.
pub fn watch<T>(f: impl FnOnce() -> T) -> (T, Modify) {
    SEEN.with(|s| *s.borrow_mut() = Some(Modify::default()));
    let r = f();
    (r, SEEN.with(|s| s.borrow_mut().take()).unwrap_or_default())
}

/// What the file being read says. Only looked at when a tab is being read. The file comes first: its
/// translation, after it, may say that it is recommended and not that there is a password.
pub fn note(f: impl FnOnce() -> Modify) {
    if !SEEN.with(|s| s.borrow().as_ref().is_some_and(|m| !m.any())) {
        return;
    }
    let m = f();
    if m.any() {
        SEEN.with(|s| *s.borrow_mut() = Some(m));
    }
}

/// A document or a template made from another one starts without its restrictions.
pub fn strip(b: Vec<u8>) -> Vec<u8> {
    if !ooxml::Package::from_bytes(b.clone()).is_ok_and(|mut q| encryption::modify::read(&mut q).any()) {
        return b;
    }
    encryption::modify::write(b.clone(), &Modify::default()).unwrap_or(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use encryption::modify::Verifier;

    #[test]
    fn only_notes_while_watched() {
        let yes = || Modify { recommended: true, verifier: None };
        note(|| panic!("nobody asked"));
        let (r, m) = watch(|| {
            note(yes);
            // The translation of the same file says nothing.
            note(Modify::default);
            // Or less than it.
            note(|| Modify { recommended: true, verifier: Some(Verifier::Unknown) });
            7
        });
        assert_eq!((r, m), (7, yes()));
        assert_eq!(watch(|| ()).1, Modify::default());
    }
}
