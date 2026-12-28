use super::*;
use ::spellcheck::install::{Failed, Why};

const T: u64 = 1_800_000_000;
fn v(s: &str) -> Version {
    Version::own(s).unwrap()
}
fn answer(tag: &str, body: &str) -> Asked {
    Ok(format!(r#"[{{"tag_name":"v{tag}","draft":false,"prerelease":true,"body":"{body}"}}]"#).into_bytes())
}
fn never() -> Asked {
    panic!("nobody is asked")
}
struct Place(testdir::TempDir);
impl Place {
    fn new(n: &str) -> Place {
        Place(testdir::TempDir::new(n))
    }
    fn weekly(&self, own: &str, now: u64, ask: impl FnOnce() -> Asked) -> Option<String> {
        Memory::read(&self.0.join("versiones")).weekly(&v(own), now, ask).map(|f| f.version.to_string())
    }
}

#[test]
fn once_a_week() {
    let p = Place::new("versions-week");
    assert_eq!(p.weekly("0.1.0-beta", T, || answer("0.2.0-beta", "a")).as_deref(), Some("0.2.0-beta"));
    // It is said again, without asking, until it is installed.
    assert_eq!(p.weekly("0.1.0-beta", T + WEEK - 1, never).as_deref(), Some("0.2.0-beta"));
    assert_eq!(p.weekly("0.2.0-beta", T + 1, never), None);
    assert_eq!(p.weekly("0.1.0", T + 1, never), None, "a finished one does not go to a beta");
    assert_eq!(p.weekly("0.1.0-beta", T + WEEK, || answer("0.1.0-beta", "a")), None);
    // The clock went back.
    assert_eq!(p.weekly("0.1.0-beta", T, || answer("0.3.0-beta", "a")).as_deref(), Some("0.3.0-beta"));
}
#[test]
fn what_fails_is_not_repeated() {
    let p = Place::new("versions-fail");
    // Refused, slow, cut, or something else.
    for (i, a) in [Err(Failed::from("la descarga tardó demasiado o se quedó parada")), Ok(b"[{\"tag_name\":\"v9.0.0\",".to_vec()), Ok(b"<html>".to_vec())].into_iter().enumerate() {
        let t = T + i as u64 * WEEK;
        assert_eq!(p.weekly("0.1.0", t, || a), None);
        assert_eq!(p.weekly("0.1.0", t + WEEK - 1, never), None);
    }
    // Without a connection, the next day.
    let t = T + 9 * WEEK;
    for (i, why) in [Why::Unreached, Why::Busy].into_iter().enumerate() {
        assert_eq!(p.weekly("0.1.0-beta", t + i as u64 * DAY, || Err(Failed { why, text: "x".into() })), None);
        assert_eq!(p.weekly("0.1.0-beta", t + (i as u64 + 1) * DAY - 1, never), None);
    }
    let t = t + DAY;
    assert_eq!(p.weekly("0.1.0-beta", t + DAY, || answer("0.2.0-beta", "")).as_deref(), Some("0.2.0-beta"));
    // Where nothing can be written, it would be asked every time: it is not.
    let f = p.0.join("versiones");
    let mut m = Memory::read(&f.join("inside-a-file"));
    assert_eq!(m.weekly(&v("0.1.0"), T, never), None);
}
#[test]
fn skipped_and_later() {
    let p = Place::new("versions-skip");
    settings::HERE.set(Some(p.0.to_path_buf()));
    let found = |t, a: &'static str| p.weekly("0.1.0-beta", t, move || answer(a, "a"));
    assert!(found(T, "0.2.0-beta").is_some());
    later();
    assert_eq!(p.weekly("0.1.0-beta", T + 1, never), None);
    assert!(found(T + WEEK, "0.2.0-beta").is_some());
    skip(&v("0.2.0-beta"));
    assert_eq!(p.weekly("0.1.0-beta", T + WEEK + 1, never), None);
    assert_eq!(found(T + 2 * WEEK, "0.2.0-beta"), None);
    assert_eq!(found(T + 3 * WEEK, "0.2.1-beta").as_deref(), Some("0.2.1-beta"), "the next one is");
    settings::HERE.set(None);
}
#[test]
fn by_hand_it_is_always_said() {
    let p = Place::new("versions-hand");
    let mut m = Memory::read(&p.0.join("versiones"));
    m.kept.set(SKIPPED, "0.2.0-beta");
    let own = v("0.1.0-beta");
    let f = m.by_hand(&own, T, || answer("0.2.0-beta", "### Please update\\n- One\\n- Two = 2")).unwrap().unwrap();
    assert_eq!((f.version.to_string().as_str(), f.urgent, f.news.as_slice()), ("0.2.0-beta", true, ["One".to_string(), "Two = 2".into()].as_slice()));
    assert_eq!(Memory::read(&m.path).found(), Some(f));
    assert_eq!(m.by_hand(&own, T, || answer("0.1.0-beta", "")), Ok(None));
    assert_eq!(m.by_hand(&own, T, || Err(Failed { why: Why::Unreached, text: "x".into() })), Err("x".into()));
    assert_eq!(m.by_hand(&own, T, || Err("cancelado".into())), Err("cancelado".into()));
}
#[test]
fn until_it_is_answered_there_is_no_question() {
    let mut a = Settings::default();
    assert_eq!(choice(&a), None);
    a.set(KEY, "no");
    assert_eq!(choice(&a), Some(false));
    a.set(KEY, "si");
    assert_eq!(choice(&a), Some(true));
    // And the tests do not reach the network.
    assert_eq!(at_start(), Start::Nothing);
    assert_eq!(weekly(), None);
    assert_eq!(by_hand(&AtomicBool::new(false)), Err(crate::outside::SHUT.into()));
}
/// What a package measures goes with the version.
#[test]
fn the_size_is_kept() {
    let mut m = Memory { path: PathBuf::new(), kept: Settings::default() };
    for (size, waiting) in [(Some(7), false), (None, true), (None, false)] {
        let f = Found { size, waiting, ..example(false).unwrap() };
        m.keep(Some(&f));
        assert_eq!(m.found().as_ref(), Some(&f));
        assert_eq!(can_install(&f), size.is_some());
    }
}
/// One whose files are still being sent: it is said, and looked at again the next day.
#[test]
fn a_version_without_its_package_yet() {
    let p = Place::new("versions-waiting");
    let mut m = Memory::read(&p.0.join("versiones"));
    let own = v("0.1.0-beta");
    let mut f = Found { waiting: true, ..example(false).unwrap() };
    assert!(!can_install(&f) && details(&f).iter().any(|l| l.contains("todavía")));
    m.tomorrow(T);
    m.keep(Some(&f));
    assert!(!m.due(T + DAY - 1) && m.due(T + DAY));
    m.save();
    assert!(p.weekly("0.1.0-beta", T, never).is_some());
    // The next day it has it, and it is a week again.
    f = m.weekly(&own, T + DAY, || answer("9.0.0", "a")).unwrap();
    assert!(!f.waiting && !m.due(T + 8 * DAY - 1));
}
#[test]
fn only_one_says_it() {
    let d = testdir::TempDir::new("versions-sign");
    let f = d.join("state/x");
    let first = says(&f).unwrap();
    assert!(says(&f).is_none());
    drop(first);
    // What another test is starting has it for an instant.
    assert!((0..200).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(20));
        says(&f).is_some()
    }));
    // In the tests nobody looks.
    look_quietly(|_| panic!());
}

/// What an AppImage that unpacks itself is given to open again.
#[cfg(unix)]
#[test]
fn a_folder_that_is_only_ours() {
    use std::os::unix::fs::PermissionsExt;
    let d = testdir::TempDir::new("own-folder");
    let f = d.join("state/appimage");
    assert_eq!(own_folder(&f), Some(f.clone()));
    assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(own_folder(&f), Some(f.clone()), "and the next time");
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o770)).unwrap();
    assert_eq!(own_folder(&f), None, "somebody else could write there");
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o700)).unwrap();
    let link = d.join("link");
    std::os::unix::fs::symlink(&f, &link).unwrap();
    assert_eq!(own_folder(&link), None);
    std::fs::write(d.join("file"), "").unwrap();
    assert_eq!(own_folder(&d.join("file")), None);
    // Of somebody else.
    // SAFETY: it only says who we are.
    if unsafe { libc::geteuid() } != 0 {
        assert_eq!(own_folder(Path::new("/root")), None);
    }
}

#[cfg(unix)]
#[test]
fn what_an_appimage_left_unpacked() {
    let d = testdir::TempDir::new("sweep");
    let f = own_folder(&d.join("appimage")).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
    for n in ["appimage_extracted_1", "appimage_extracted_2", "appimage_extracted_3", "another"] {
        std::fs::create_dir(f.join(n)).unwrap();
        std::fs::write(f.join(n).join("program"), "").unwrap();
        // The last one is of now.
        if n != "appimage_extracted_3" {
            std::fs::File::open(f.join(n)).unwrap().set_modified(old).unwrap();
        }
    }
    let there = || {
        let mut v: Vec<_> = std::fs::read_dir(&f).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    };
    let all = d.join("proc");
    std::fs::create_dir_all(all.join("7")).unwrap();
    sweep(&f, &all);
    assert_eq!(there().len(), 4, "without knowing who uses them, nothing");
    std::os::unix::fs::symlink(f.canonicalize().unwrap().join("appimage_extracted_2/program"), all.join("7/exe")).unwrap();
    sweep(&f, &all);
    assert_eq!(there(), ["another", "appimage_extracted_2", "appimage_extracted_3"]);
}
/// It is said to one program and not to those that it opens.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "it is started by the next one"]
fn one_that_forgets() {
    let Some(stays) = std::env::var_os("STAYS") else { return };
    forget_where_it_unpacks();
    let there = std::env::var_os("TMPDIR").is_some() && std::env::var_os("APPIMAGE_EXTRACT_AND_RUN").is_some();
    assert_eq!(there, stays == "yes");
}
#[cfg(target_os = "linux")]
#[test]
fn it_forgets_where_it_unpacked() {
    let d = testdir::TempDir::new("forgets");
    let state = d.join("rustyoffice");
    for (at, stays) in [(state.join(UNPACKS), "no"), (d.join("other"), "yes")] {
        let s = std::process::Command::new(std::env::current_exe().unwrap()).args(["updates::tests::one_that_forgets", "--exact", "--ignored"]).env("XDG_STATE_HOME", &*d).env("TMPDIR", at).env("APPIMAGE_EXTRACT_AND_RUN", "1").env("STAYS", stays).stdout(std::process::Stdio::null()).status().unwrap();
        assert!(s.success(), "{stays}");
    }
}

#[test]
fn an_installer_that_does_not_start() {
    use std::cell::RefCell;
    let d = testdir::TempDir::new("no-installer");
    for starts in [true, false] {
        let i = others::sample(&d);
        let folder = i.folder().to_path_buf();
        let again = RefCell::new(vec![]);
        let r = Reopen::Install { installer: i, program: "/there".into(), component: "rustycalc", files: vec!["/a".into()] };
        r.open_with(&|_| if starts { Ok(()) } else { Err("x".into()) }, &|p, c, f, _| {
            again.borrow_mut().push((p.to_path_buf(), c.to_string(), f.to_vec()));
            Ok(())
        });
        if starts {
            assert!(again.borrow().is_empty() && folder.exists(), "it is still being read");
        } else {
            assert_eq!(*again.borrow(), [(PathBuf::from("/there"), "rustycalc".to_string(), vec![PathBuf::from("/a")])], "the one there was");
            assert!(!folder.exists());
        }
    }
}
