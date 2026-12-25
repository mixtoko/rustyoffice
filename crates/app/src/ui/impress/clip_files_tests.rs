use super::*;

const MP4: &[u8] = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
const MP3: &[u8] = b"ID3\x04\x00\x00\x00\x00\x00\x00rest of a sound";
const PROGRAM: &[u8] = b"MZ\x90\x00\x03\x00\x00\x00 this program cannot be run";

fn clips(base: &Path) -> Clips {
    Clips { own: None, base: Some(base.to_path_buf()) }
}
fn inside(d: &Path) -> usize {
    std::fs::read_dir(d).map_or(0, |v| v.count())
}
/// As if it were that old.
fn age(p: &Path, d: Duration) {
    let f = if p.is_dir() { File::open(p) } else { File::options().write(true).open(p) };
    f.unwrap().set_modified(std::time::SystemTime::now() - d).unwrap();
}

#[test]
fn clips_are_private_refused_when_not_media_and_go_with_the_show() {
    let d = testdir::TempDir::new("clips-write");
    let mut c = clips(&d);
    assert_eq!(c.write("ppt/media/x.exe", PROGRAM), Err(REFUSED.to_string()));
    assert_eq!(inside(&d), 0, "nothing is made for it");
    let f = c.write("ppt/media/x.exe", MP4).unwrap();
    assert!(f.ends_with(".mp4"), "{f}");
    assert_eq!(std::fs::read(&f).unwrap(), MP4);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // The same clip again is the same file.
    assert_eq!(c.write("ppt/media/y.mp4", MP4).unwrap(), f);
    // Another show has its own, and it stays when this one ends.
    let mut other = clips(&d);
    let g = other.write("ppt/media/y.mp4", MP4).unwrap();
    assert_ne!(f, g);
    drop(c);
    assert!(!Path::new(&f).exists() && Path::new(&g).exists());
    drop(other);
    assert_eq!(inside(&d), 0);
}
#[test]
fn a_folder_that_goes_in_the_middle_of_a_show_is_made_again() {
    let d = testdir::TempDir::new("clips-again");
    let mut c = clips(&d);
    let f = c.write("a.mp3", MP3).unwrap();
    std::fs::remove_dir_all(Path::new(&f).parent().unwrap()).unwrap();
    assert_eq!(std::fs::read(c.write("a.mp3", MP3).unwrap()).unwrap(), MP3);
    drop(c);
    assert_eq!(inside(&d), 0);
}
#[test]
fn what_another_program_plays_outlives_the_show() {
    let d = testdir::TempDir::new("clips-handed");
    let mut c = clips(&d);
    let f = c.write("a.mp4", MP4).unwrap();
    age(Path::new(&f), HANDED * 2);
    let out = c.hand_over(&f).unwrap();
    drop(c);
    assert!(!Path::new(&f).exists());
    // It counts from when it was handed.
    clean(&d);
    assert_eq!(std::fs::read(&out).unwrap(), MP4);
    age(Path::new(&out), HANDED * 2);
    // Handed again by another show, it is new again.
    let mut c = clips(&d);
    let f = c.write("a.mp4", MP4).unwrap();
    assert_eq!(c.hand_over(&f).unwrap(), out);
    clean(&d);
    assert!(Path::new(&out).exists());
    age(Path::new(&out), HANDED * 2);
    clean(&d);
    assert!(!Path::new(&out).exists());
    assert!(Path::new(&f).exists(), "that of the show stays");
}
#[test]
fn the_same_clip_handed_by_several_shows_at_once() {
    let d = testdir::TempDir::new("clips-at-once");
    let clip = [MP3, &[7; 300_000]].concat();
    for _ in 0..30 {
        let files: Vec<_> = std::thread::scope(|s| {
            let v: Vec<_> = (0..8).map(|_| s.spawn(|| {
                let mut c = clips(&d);
                let f = c.write("a.mp3", &clip).unwrap();
                let f = c.hand_over(&f).unwrap();
                assert_eq!(std::fs::read(&f).unwrap().len(), clip.len());
                f
            })).collect();
            v.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(files.iter().all(|f| *f == files[0]));
        // Nothing else is left.
        assert_eq!(inside(&d), 1);
        std::fs::remove_file(&files[0]).unwrap();
    }
}
/// What a program that fell leaves is removed by a later show; that of one that goes on, or that is
/// beginning, is not.
#[cfg(unix)]
#[test]
fn only_the_folders_of_shows_that_fell_are_removed() {
    let d = testdir::TempDir::new("clips-fallen");
    let mut alive = clips(&d);
    let f = alive.write("a.mp4", MP4).unwrap();
    age(Path::new(&f).parent().unwrap(), HANDED * 2);
    let make = |name: &str, lock: bool, old: bool| {
        let p = d.join(name);
        std::fs::create_dir(&p).unwrap();
        std::fs::write(p.join("x.mp4"), MP4).unwrap();
        if lock {
            std::fs::write(p.join(LOCK), b"").unwrap();
        }
        if old {
            age(&p, NEW * 2);
        }
        p
    };
    let gone = [make("show-1-0", true, true), make("show-1-1", false, true)];
    let stay = [make("show-1-2", true, false), make("show-1-3", false, false), make("other", true, true)];
    clean(&d);
    assert!(gone.iter().all(|p| !p.exists()));
    assert!(stay.iter().all(|p| p.join("x.mp4").exists()));
    assert!(Path::new(&f).exists());
}
/// On Windows a file that a player still has open cannot be removed. Here, a folder in its place.
#[test]
fn what_cannot_go_yet_is_tried_again() {
    let d = testdir::TempDir::new("clips-busy");
    let mut c = clips(&d);
    let f = c.write("a.mp4", MP4).unwrap();
    let dir = Path::new(&f).parent().unwrap().to_path_buf();
    let busy = dir.join("busy");
    std::fs::create_dir(&busy).unwrap();
    drop(c);
    assert!(!Path::new(&f).exists() && busy.exists(), "the others go at once");
    std::fs::remove_dir(&busy).unwrap();
    let begun = std::time::Instant::now();
    while dir.exists() && begun.elapsed() < AGAIN * TIMES as u32 * 4 {
        std::thread::sleep(AGAIN / 5);
    }
    assert!(!dir.exists());
}
#[cfg(unix)]
#[test]
fn planted_links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let t = testdir::TempDir::new("clips-links");
    let (d, victim, other) = (t.join("media"), t.join("victim"), t.join("other"));
    std::fs::create_dir(&other).unwrap();
    let precious = other.join("precious.mp4");
    for p in [&victim, &precious] {
        std::fs::write(p, b"precious").unwrap();
        age(p, HANDED * 2);
    }
    let safe = || [&victim, &precious].iter().all(|p| std::fs::read(p).unwrap() == b"precious");
    // A link where the clip goes: it is replaced, the file it points at is untouched.
    let mut c = clips(&d);
    let f = c.write("a.mp3", MP3).unwrap();
    std::fs::remove_file(&f).unwrap();
    symlink(&victim, &f).unwrap();
    assert_eq!(c.write("a.mp3", MP3).unwrap(), f);
    assert_eq!(std::fs::read(&f).unwrap(), MP3);
    // The same where it is handed over.
    symlink(&victim, d.join(Path::new(&f).file_name().unwrap())).unwrap();
    assert_eq!(std::fs::read(c.hand_over(&f).unwrap()).unwrap(), MP3);
    // Links in a show that ends and in one that fell, and in the place of one.
    symlink(&victim, Path::new(&f).parent().unwrap().join("x")).unwrap();
    symlink(&other, Path::new(&f).parent().unwrap().join("y")).unwrap();
    drop(c);
    let fell = d.join("show-1-0");
    std::fs::create_dir(&fell).unwrap();
    symlink(&other, fell.join("x")).unwrap();
    symlink(&victim, fell.join(LOCK)).unwrap();
    age(&fell, NEW * 2);
    symlink(&other, d.join("show-1-1")).unwrap();
    clean(&d);
    assert!(safe());
    assert!(!d.join("show-1-1").is_symlink());
    // The folder itself as a link (another user's planted one) is refused, and not cleaned.
    let linked = t.join("linked");
    symlink(&other, &linked).unwrap();
    assert_eq!(clips(&linked).write("a.mp3", MP3), Err(REFUSED.to_string()));
    clean(&linked);
    assert!(safe() && inside(&other) == 1);
}
