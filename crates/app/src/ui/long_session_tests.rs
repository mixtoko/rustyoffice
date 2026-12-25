//! What happens to a program that stays open for hours: the clock jumps, the screen is another one,
//! nobody touches it.
use super::tests::Bench;
use super::*;
use std::time::{Duration, SystemTime};

const TABLE: &str = "a;b\n1;2\n";

/// The program with a document, and the file it is.
fn opened(b: &mut Bench) -> PathBuf {
    b.open("day.txt", "uno dos tres\n".as_bytes());
    b.app.tabs[0].path.clone()
}
/// The computer sleeps and wakes up another day, or the clock goes back: a file with a date from
/// tomorrow or from the last century is read again once, and not each time that it is looked at.
#[test]
fn a_file_with_another_date_is_read_once() {
    let mut b = Bench::new();
    let f = opened(&mut b);
    let day = Duration::from_secs(86_400);
    let now = SystemTime::now();
    for t in [now + 400 * day, now - 400 * day, now + day / 24, now - day / 24, SystemTime::UNIX_EPOCH + day] {
        let before = b.app.tabs[0].id;
        std::fs::File::options().write(true).open(&f).unwrap().set_modified(t).unwrap();
        b.app.check();
        b.wait();
        let id = b.app.tabs[0].id;
        assert_ne!(id, before, "it may be another file");
        for _ in 0..5 {
            b.app.check();
            b.paint();
            assert!(b.app.tabs[0].id == id && !b.app.is_loading(), "it is the same one");
        }
    }
}
/// With nothing to do there is nothing to wait for: no event comes and no copy is due, however many
/// times it is drawn and whatever screen it is on.
#[test]
fn nobody_touches_it() {
    let mut b = Bench::new();
    b.app.start_recovery_with(crate::recovery::Store::new(testdir::shared_file("long-session-quiet")));
    opened(&mut b);
    b.open("day.csv", TABLE.as_bytes());
    b.app.accept_csv();
    for tab in 0..b.app.tabs.len() {
        b.app.choose(tab);
        for (k, scale) in [1., 1.5, 3., 1.25, 1.].into_iter().enumerate() {
            let (w, h) = ((900. * scale) as usize, (600. * scale) as usize);
            b.app.paint(&mut vec![0; w * h], w, h, scale);
            assert!(!b.app.is_copy_due(), "tab {tab}, screen {k}");
        }
    }
    // What was still being read ends, and then it is quiet.
    while let Ok(e) = b.rx.recv_timeout(Duration::from_millis(700)) {
        b.app.handle_event(e);
    }
    b.paint();
    b.paint();
    assert!(b.rx.recv_timeout(Duration::from_millis(700)).is_err(), "something goes on by itself");
}
