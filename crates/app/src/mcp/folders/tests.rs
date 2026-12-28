use super::*;
use testdir::TempDir;

fn any(_: &str) -> bool {
    true
}
fn text(n: &str) -> bool {
    n.ends_with(".txt")
}
fn folders(d: &TempDir, names: &[&str]) -> Folders {
    let (f, wrong) = Folders::new(&names.iter().map(|n| d.join(n)).collect::<Vec<_>>(), true);
    assert_eq!(wrong, [""; 0]);
    f
}
/// A folder that is given, `in`, with something below, and what is next to it.
fn some(name: &str) -> TempDir {
    let d = TempDir::new(name);
    for n in ["in/below", "in-other", "out"] {
        std::fs::create_dir_all(d.join(n)).unwrap();
    }
    for n in ["in/a.txt", "in/below/b.txt", "in/.hidden.txt", "in-other/c.txt", "out/secret.txt"] {
        std::fs::write(d.join(n), n).unwrap();
    }
    d
}
fn bytes(f: &Folders, p: &str) -> Result<String, No> {
    f.read(p, any).map(|d| String::from_utf8(d.bytes).unwrap())
}

#[test]
fn only_what_is_inside_is_read() {
    let d = some("mcp-read");
    let f = folders(&d, &["in"]);
    let whole = |n: &str| d.join(n).to_string_lossy().into_owned();
    for p in ["a.txt", "./a.txt", "below/../a.txt", "below//b.txt", &whole("in/a.txt"), &whole("in/below/../a.txt")] {
        assert!(bytes(&f, p).is_ok(), "{p}");
    }
    for p in ["..", "../out/secret.txt", "below/../../out/secret.txt", "../in/a.txt", &whole("out/secret.txt"), &whole("in/../out/secret.txt"), &whole("in-other/c.txt"), &whole("in/../in/a.txt"), "/etc/passwd", "/", &whole("")] {
        assert_eq!(bytes(&f, p).unwrap_err(), No::Outside, "{p}");
    }
    // The same is said whether it is there or not.
    assert_eq!(bytes(&f, "../out/none.txt").unwrap_err(), No::Outside);
    for (p, e) in [(".hidden.txt", No::Name), ("none.txt", No::Missing), ("a.txt/b", No::Missing), ("below", No::Kind), ("", No::Kind), ("a\0.txt", No::Name), ("a\n.txt", No::Name), ("\u{200c}.hidden.txt", No::Name), ("\u{200b}", No::Name), (&"a/".repeat(4000), No::Name)] {
        assert_eq!(bytes(&f, p).unwrap_err(), e, "{p:?}");
    }
    assert!(matches!(f.read("a.txt", |n| n.ends_with(".docx")), Err(No::Name)));
    assert_eq!(bytes(&Folders::default(), "a.txt").unwrap_err(), No::Outside);
}

#[test]
fn several_folders() {
    let d = some("mcp-several");
    let f = folders(&d, &["in", "in-other", "in/below"]);
    assert_eq!(bytes(&f, "c.txt").unwrap(), "in-other/c.txt");
    std::fs::write(d.join("in-other/a.txt"), "2").unwrap();
    assert!(matches!(bytes(&f, "a.txt"), Err(No::System(_))));
    assert_eq!(bytes(&f, &d.join("in-other/a.txt").to_string_lossy()).unwrap(), "2");
    assert!(matches!(f.create("new.txt", text, b""), Err(No::System(_))));
    let (f, wrong) = Folders::new(&[d.join("none"), d.join("in/a.txt")], true);
    assert!(f.is_empty() && wrong.len() == 2);
}

#[test]
fn it_only_writes_what_is_not_there() {
    let d = some("mcp-write");
    let f = folders(&d, &["in"]);
    assert_eq!(f.vacant("new.txt", text), Ok(()));
    let at = f.create("below/../new.txt", text, b"1").unwrap();
    assert_eq!(std::fs::read(&at).unwrap(), b"1");
    for (p, e) in [("new.txt", No::Exists), ("below", No::Name), ("below.txt/x.txt", No::Missing), ("../x.txt", No::Outside), ("x.exe", No::Name), (".x.txt", No::Name), ("none/x.txt", No::Missing)] {
        assert_eq!(f.vacant(p, text).unwrap_err(), e, "{p}");
        assert_eq!(f.create(p, text, b"2").unwrap_err(), e, "{p}");
    }
    assert_eq!(std::fs::read(&at).unwrap(), b"1");
    let (f, _) = Folders::new(&[d.join("in")], false);
    assert_eq!((f.vacant("y.txt", text), f.create("y.txt", text, b"")), (Err(No::ReadOnly), Err(No::ReadOnly)));
    assert!(!d.join("in/y.txt").exists() && !d.join("x.txt").exists());
}

/// Where a file has no name until it is whole, and where it has one: nothing else is left in the folder.
#[test]
fn nothing_is_left_beside() {
    let d = TempDir::new("mcp-beside");
    let f = folders(&d, &[""]);
    f.create("a.txt", text, b"1").unwrap();
    assert_eq!(f.create("a.txt", text, b"2"), Err(No::Exists));
    #[cfg(unix)]
    {
        assert_eq!(f.all[0].dir.create_named("a.txt", b"2"), Err(No::Exists));
        assert_eq!(f.all[0].dir.create_named("b.txt", b"3"), Ok(()));
        assert_eq!(std::fs::read(d.join("b.txt")).unwrap(), b"3");
        std::fs::remove_file(d.join("b.txt")).unwrap();
    }
    let names: Vec<_> = std::fs::read_dir(&*d).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!((names, std::fs::read(d.join("a.txt")).unwrap()), (vec!["a.txt".into()], b"1".to_vec()));
}

#[test]
fn a_folder_is_listed() {
    let d = some("mcp-list");
    let f = folders(&d, &["in"]);
    let names = |l: &Listed| l.files.iter().map(|x| x.1.name.clone()).collect::<Vec<_>>();
    let l = f.list(None, false, 10, text, &|| false).unwrap();
    assert_eq!((names(&l), l.folders.len(), l.cut), (vec!["a.txt".into()], 1, false));
    let l = f.list(None, true, 10, text, &|| false).unwrap();
    assert_eq!((names(&l), l.folders.len()), (vec!["a.txt".to_string(), "b.txt".into()], 0));
    assert!(f.list(None, true, 1, text, &|| false).unwrap().cut);
    let l = f.list(None, true, 10, text, &|| true).unwrap();
    assert!(l.cut && l.files.is_empty());
    assert_eq!(names(&f.list(Some("below"), false, 10, text, &|| false).unwrap()), ["b.txt"]);
    for (p, e) in [("..", No::Outside), ("a.txt", No::Kind), ("none", No::Missing)] {
        assert_eq!(f.list(Some(p), false, 10, text, &|| false).err(), Some(e), "{p}");
    }
}

/// Files in a folder, without those that were put by hand.
fn inside_of(d: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}
/// What the copies made there have.
fn copies(d: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap()).filter(|e| e.file_name().to_string_lossy().split('.').rev().take(2).all(|p| p == "bak" || p.len() > 14)).map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
    v.sort();
    v
}
#[test]
fn names_of_the_copies() {
    let n = format!("a.b.md{}", backup_end(0));
    assert!(is_backup(&n, "a.b.md") && is_backup(&format!("a.md{}", backup_end(3)), "a.md"), "{n}");
    let long = "x".repeat(250) + ".md";
    assert!(is_backup(&ooxml::fits(&long, &backup_end(0)), &long));
    for n in ["a.md.bak", "a.md.20261228.bak", "a.md.20261228-0130.bak", "a.md.20261228-01301x.bak", "a.md.20261228-013012-.bak", "b.md.20261228-013012.bak", "a.md.20261228-013012"] {
        assert!(!is_backup(n, "a.md"), "{n}");
    }
}
#[test]
fn what_was_read_is_replaced() {
    let d = some("mcp-replace");
    let f = folders(&d, &["in"]);
    let put = |p: &str, was: &str, b: &str, bak: bool| f.replace(p, text, &|x| x == was.as_bytes(), b.as_bytes(), bak);
    let now = |p: &str| std::fs::read_to_string(d.join(p)).unwrap();
    let before = inside_of(&d.join("in"));
    let (at, bak) = put("a.txt", "in/a.txt", "two", false).unwrap();
    assert!(at.ends_with("a.txt") && bak.is_none() && now("in/a.txt") == "two");
    assert_eq!(inside_of(&d.join("in")), before);
    // It is another one by now.
    assert_eq!(put("a.txt", "in/a.txt", "three", true).unwrap_err(), No::Changed);
    assert_eq!((now("in/a.txt"), inside_of(&d.join("in"))), ("two".into(), before));
    let (_, bak) = put("below/b.txt", "in/below/b.txt", "new", true).unwrap();
    let bak = bak.unwrap();
    assert!(is_backup(bak.rsplit(['/', '\\']).next().unwrap(), "b.txt") && std::fs::read(&bak).unwrap() == b"in/below/b.txt" && now("in/below/b.txt") == "new");
    // Each one has its own, also in the same second, and one that is already there is enough.
    assert_eq!(put("below/b.txt", "new", "newer", true).map(|x| x.0.ends_with("b.txt")), Ok(true));
    assert_eq!(copies(&d.join("in/below")), ["in/below/b.txt", "new"]);
    put("below/b.txt", "newer", "new", true).unwrap();
    let (_, again) = put("below/b.txt", "new", "end", true).unwrap();
    assert_eq!((copies(&d.join("in/below")), std::fs::read(again.unwrap()).unwrap()), (vec!["in/below/b.txt".into(), "new".into(), "newer".into()], b"new".to_vec()));
    for (p, e) in [("../out/secret.txt", No::Outside), ("none.txt", No::Missing), ("below", No::Kind), (".hidden.txt", No::Name)] {
        assert_eq!(put(p, "", "x", false).unwrap_err(), e, "{p}");
    }
    let (closed, _) = Folders::new(&[d.join("in")], false);
    assert_eq!(closed.replace("a.txt", text, &|_| true, b"x", false).unwrap_err(), No::ReadOnly);
}

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn a_link_does_not_lead_outside() {
        let d = some("mcp-links");
        let f = folders(&d, &["in"]);
        let to = |to: &std::path::Path, n: &str| symlink(to, d.join("in").join(n)).unwrap();
        to(&d.join("out/secret.txt"), "file.txt");
        to(&d.join("out"), "folder");
        to("../out/secret.txt".as_ref(), "relative.txt");
        to("below/../../out/secret.txt".as_ref(), "round.txt");
        to("/proc/self/environ".as_ref(), "proc.txt");
        to("file.txt".as_ref(), "twice.txt");
        for p in ["file.txt", "folder/secret.txt", "relative.txt", "round.txt", "proc.txt", "twice.txt"] {
            assert_eq!(bytes(&f, p).unwrap_err(), No::Outside, "{p}");
        }
        assert_eq!(f.create("folder/x.txt", text, b"").unwrap_err(), No::Outside);
        assert_eq!(f.list(Some("folder"), false, 9, any, &|| false).err(), Some(No::Outside));
        // One that hides what it leads to, one that goes round for ever, and those that are fine.
        to(".hidden.txt".as_ref(), "seen.txt");
        to("loop.txt".as_ref(), "loop.txt");
        to("below/b.txt".as_ref(), "good.txt");
        to(&d.join("in/below"), "good");
        assert_eq!((bytes(&f, "seen.txt").unwrap_err(), bytes(&f, "loop.txt").unwrap_err()), (No::Name, No::Name));
        assert_eq!((bytes(&f, "good.txt").unwrap(), bytes(&f, "good/b.txt").unwrap()), ("in/below/b.txt".into(), "in/below/b.txt".into()));
        // Its name is the one it has, and that is the one that says what it is.
        to("a.txt".as_ref(), "a.docx");
        assert!(matches!(f.read("a.docx", |n| n.ends_with(".docx")), Err(No::Name)));
        // Not written through one either, wherever it leads and even if it is nowhere yet.
        to(&d.join("out/new.txt"), "new.txt");
        to("inner.txt".as_ref(), "hole.txt");
        for p in ["new.txt", "hole.txt", "good.txt", "file.txt"] {
            assert_eq!((f.vacant(p, text), f.create(p, text, b"1")), (Err(No::Exists), Err(No::Exists)), "{p}");
        }
        assert!(!d.join("out/new.txt").exists() && !d.join("in/inner.txt").exists());
        // And none of them is said.
        assert!(f.list(None, true, 99, any, &|| false).unwrap().files.iter().all(|x| ["a.txt", "b.txt"].contains(&&*x.1.name)));
    }

    #[test]
    fn the_folder_itself_may_be_given_by_a_link() {
        let d = some("mcp-root-link");
        symlink(d.join("in"), d.join("link")).unwrap();
        let f = folders(&d, &["link"]);
        assert!(bytes(&f, &d.join("link/a.txt").to_string_lossy()).is_ok() && bytes(&f, &d.join("in/a.txt").to_string_lossy()).is_ok());
        // If it is changed for another later, the one that was given is still the one.
        std::fs::remove_file(d.join("link")).unwrap();
        symlink(d.join("out"), d.join("link")).unwrap();
        assert_eq!(bytes(&f, "a.txt").unwrap(), "in/a.txt");
        assert_eq!(bytes(&f, "secret.txt").unwrap_err(), No::Missing);
    }

    /// The folder is reached through a link that is above it, as the temporary ones of a Mac: `/var` leads to
    /// `/private/var`. Both ways of writing its path are of the same folder, also in the links inside it.
    #[test]
    fn what_is_above_may_be_a_link() {
        let d = some("mcp-above");
        symlink(&*d, d.join("way")).unwrap();
        let way = d.join("way");
        for given in ["in", "way/in"] {
            let f = folders(&d, &[given]);
            let at = |p: &str| way.join(p).to_string_lossy().into_owned();
            assert_eq!(bytes(&f, &at("in/a.txt")).unwrap(), "in/a.txt");
            assert_eq!(bytes(&f, &at("way/in/below/b.txt")).unwrap(), "in/below/b.txt");
            assert_eq!(f.list(Some(&at("in/below")), false, 9, text, &|| false).unwrap().files.len(), 1);
            assert_eq!(f.vacant(&at("in/new.txt"), text), Ok(()));
            // What is beside it, above it or nowhere is still outside.
            for p in ["out/secret.txt", "in/../out/secret.txt", "in/below/../../out/secret.txt", "in2/a.txt", "none/in/a.txt"] {
                assert_eq!(bytes(&f, &at(p)).unwrap_err(), No::Outside, "{p}");
            }
            assert_eq!((f.vacant(&at("out/new.txt"), text), f.vacant(&at("new.txt"), text)), (Err(No::Outside), Err(No::Outside)));
        }
        let f = folders(&d, &["way/in"]);
        let to = |to: &std::path::Path, n: &str| symlink(to, d.join("in").join(n)).unwrap();
        to(&way.join("in/below"), "good");
        to(&way.join("out"), "bad");
        to(&way.join("in/../out/secret.txt"), "round.txt");
        assert_eq!(bytes(&f, "good/b.txt").unwrap(), "in/below/b.txt");
        assert_eq!((bytes(&f, "bad/secret.txt").unwrap_err(), bytes(&f, "round.txt").unwrap_err()), (No::Outside, No::Outside));
        // One that is changed for another place later is of nobody: what counts is where it leads.
        std::fs::remove_file(&way).unwrap();
        symlink(d.join("out"), &way).unwrap();
        assert_eq!(bytes(&f, &way.join("secret.txt").to_string_lossy()).unwrap_err(), No::Outside);
    }

    #[test]
    fn what_is_replaced_keeps_what_it_had() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let d = some("mcp-replace-links");
        let f = folders(&d, &["in"]);
        let p = d.join("in/a.txt");
        std::fs::set_permissions(&p, PermissionsExt::from_mode(0o640)).unwrap();
        symlink("a.txt", d.join("in/way.txt")).unwrap();
        #[cfg(target_os = "linux")]
        let (path, tag) = (std::ffi::CString::new(p.to_str().unwrap()).unwrap(), c"user.colour");
        // SAFETY: names that end in zero and the length of what is written. Some disks do not have them.
        #[cfg(target_os = "linux")]
        let tagged = unsafe { libc::setxattr(path.as_ptr(), tag.as_ptr(), c"red".as_ptr().cast(), 3, 0) } == 0;
        // Through a link it is the file that changes, and the link stays.
        f.replace("way.txt", text, &|_| true, b"new", false).unwrap();
        assert!(d.join("in/way.txt").symlink_metadata().unwrap().is_symlink());
        assert_eq!((std::fs::read(&p).unwrap(), p.metadata().unwrap().mode() & 0o777), (b"new".to_vec(), 0o640));
        #[cfg(target_os = "linux")]
        if tagged {
            let mut v = [0u8; 9];
            // SAFETY: names that end in zero, and it writes at most what there is room for.
            assert_eq!((unsafe { libc::getxattr(path.as_ptr(), tag.as_ptr(), v.as_mut_ptr().cast(), 9) }, &v[..3]), (3, &b"red"[..]));
        }
        symlink(d.join("out/secret.txt"), d.join("in/bad.txt")).unwrap();
        assert_eq!(f.replace("bad.txt", text, &|_| true, b"new", false).unwrap_err(), No::Outside);
        // One that the user has made stays, and so does what it leads to.
        symlink(d.join("out/secret.txt"), d.join("in/a.txt.bak")).unwrap();
        f.replace("a.txt", text, &|_| true, b"newer", true).unwrap();
        assert!(d.join("in/a.txt.bak").symlink_metadata().unwrap().is_symlink());
        assert_eq!(super::copies(&d.join("in")), ["new"]);
        assert_eq!(std::fs::read(d.join("out/secret.txt")).unwrap(), b"out/secret.txt");
        // Somebody writes in it while it is being done.
        let r = f.replace("a.txt", text, &|b| {
            std::fs::write(&p, "of others").unwrap();
            b == b"newer"
        }, b"x", true);
        assert_eq!((r.unwrap_err(), std::fs::read(&p).unwrap()), (No::Changed, b"of others".to_vec()));
        assert!(super::inside_of(&d.join("in")).iter().all(|n| !n.contains("rustyoffice")));
        // If in the end it is not changed, its copy goes away, and only that one.
        let others = std::cell::RefCell::new(vec![]);
        let r = f.replace("a.txt", text, &|_| {
            let p = p.clone();
            let (tx, begun) = std::sync::mpsc::channel();
            let t = std::thread::spawn(move || (0..400).for_each(|i| {
                let _ = std::fs::write(&p, format!("of others {i}"));
                let _ = tx.send(());
                std::thread::sleep(std::time::Duration::from_micros(50));
            }));
            others.borrow_mut().push(t);
            begun.recv().unwrap();
            true
        }, b"x", true);
        others.into_inner().into_iter().for_each(|t| t.join().unwrap());
        assert_eq!((r.unwrap_err(), super::copies(&d.join("in"))), (No::Changed, vec!["new".to_string()]));
        std::fs::write(&p, "of others").unwrap();
        // SAFETY: it only says who we are. To root nothing is read-only.
        if unsafe { libc::geteuid() } != 0 {
            std::fs::set_permissions(&p, PermissionsExt::from_mode(0o440)).unwrap();
            assert_eq!(f.replace("a.txt", text, &|_| true, b"x", false).unwrap_err(), No::Locked);
        }
        assert_eq!(std::fs::read(&p).unwrap(), b"of others");
    }

    /// In a disk that cannot swap two files the original is never out of its place.
    #[test]
    fn what_is_replaced_where_names_are_not_swapped() {
        let d = some("mcp-simple-disk");
        let f = folders(&d, &["in"]);
        let p = d.join("in/a.txt");
        let before = super::inside_of(&d.join("in"));
        sys::SIMPLE.set(true);
        let r = f.replace("a.txt", text, &|_| true, b"new", true);
        assert_eq!((r.is_ok(), std::fs::read(&p).unwrap(), super::copies(&d.join("in"))), (true, b"new".to_vec(), vec!["in/a.txt".to_string()]));
        // Somebody writes in it while it is being done.
        let r = f.replace("a.txt", text, &|_| std::fs::write(&p, "of others").is_ok(), b"x", false);
        assert_eq!((r.unwrap_err(), std::fs::read(&p).unwrap()), (No::Changed, b"of others".to_vec()));
        f.replace("a.txt", text, &|_| true, b"end", true).unwrap();
        assert_eq!((super::copies(&d.join("in")), super::inside_of(&d.join("in")).len()), (vec!["in/a.txt".into(), "of others".into()], before.len() + 2));
        assert!(super::inside_of(&d.join("in")).iter().all(|n| !n.contains("rustyoffice")));
        sys::SIMPLE.set(false);
    }

    #[test]
    fn what_is_no_file_does_not_wait() {
        let d = some("mcp-fifo");
        let p = std::ffi::CString::new(d.join("in/pipe.txt").to_str().unwrap()).unwrap();
        // SAFETY: a path that ends in zero.
        assert_eq!(unsafe { libc::mkfifo(p.as_ptr(), 0o600) }, 0);
        let _socket = std::os::unix::net::UnixListener::bind(d.join("in/socket.txt")).unwrap();
        let f = folders(&d, &["in"]);
        assert_eq!(bytes(&f, "pipe.txt").unwrap_err(), No::Kind);
        assert_eq!(bytes(&f, "socket.txt").unwrap_err(), No::Kind);
        assert_eq!(f.list(None, false, 9, any, &|| false).unwrap().files.len(), 1);
        let (dev, _) = Folders::new(&["/dev".into()], false);
        assert_eq!((bytes(&dev, "zero").unwrap_err(), bytes(&dev, "tty").unwrap_err()), (No::Kind, No::Kind));
    }

    /// Somebody changes a folder for a link to another place, and back, while it is read and written.
    #[test]
    fn a_change_at_the_wrong_moment_does_not_help() {
        let d = some("mcp-race");
        std::fs::write(d.join("in/below/secret.txt"), "mine").unwrap();
        std::fs::write(d.join("in/file.txt"), "mine").unwrap();
        let f = folders(&d, &["in"]);
        let on = std::sync::atomic::AtomicBool::new(true);
        std::thread::scope(|s| {
            s.spawn(|| {
                symlink(d.join("out"), d.join("link")).unwrap();
                symlink(d.join("out/secret.txt"), d.join("link.txt")).unwrap();
                let c = |p: &str| std::ffi::CString::new(d.join(p).to_str().unwrap()).unwrap();
                let (a, b, x, y) = (c("in/below"), c("link"), c("in/file.txt"), c("link.txt"));
                while on.load(std::sync::atomic::Ordering::Relaxed) {
                    // SAFETY: paths that end in zero.
                    #[cfg(target_os = "linux")]
                    unsafe {
                        libc::renameat2(libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_EXCHANGE);
                        libc::renameat2(libc::AT_FDCWD, x.as_ptr(), libc::AT_FDCWD, y.as_ptr(), libc::RENAME_EXCHANGE);
                    }
                    #[cfg(not(target_os = "linux"))]
                    let _ = (&a, &b, &x, &y);
                }
            });
            let mut good = 0;
            // As many times as there is time for: there are disks where each one takes long.
            let from = std::time::Instant::now();
            for i in (0..4000).take_while(|i| *i < 200 || from.elapsed().as_secs() < 5) {
                for p in ["below/secret.txt", "file.txt"] {
                    if let Ok(t) = bytes(&f, p) {
                        assert_eq!(t, "mine");
                        good += 1;
                    }
                }
                let _ = f.create(&format!("below/new{i}.txt"), text, b"");
                for p in ["below/secret.txt", "file.txt"] {
                    let _ = f.replace(p, text, &|b| b == b"mine", b"mine", i % 2 == 0);
                }
                if let Ok(l) = f.list(Some("below"), false, 9999, any, &|| false) {
                    assert!(l.files.iter().any(|x| x.1.name == "secret.txt") && l.files.iter().all(|x| x.1.name != "only-out.txt"));
                }
            }
            on.store(false, std::sync::atomic::Ordering::Relaxed);
            assert!(good > 0);
        });
        assert_eq!(std::fs::read(d.join("out/secret.txt")).unwrap(), b"out/secret.txt");
        assert_eq!(std::fs::read_dir(d.join("out")).unwrap().count() + std::fs::read_dir(d.join("link")).map_or(0, |v| v.filter(|x| x.as_ref().unwrap().file_name() == "secret.txt").count()), 2);
    }
}

/// The short names of Windows (`SECRET~1.TXT`), and what is out of sight there.
#[cfg(windows)]
#[test]
fn short_and_hidden_names() {
    let d = some("mcp-short");
    let f = folders(&d, &["in"]);
    std::fs::create_dir(d.join("in/.hiddenfolder")).unwrap();
    std::fs::write(d.join("in/.hiddenfolder/a.txt"), "secret").unwrap();
    std::fs::write(d.join("in/longername.txtsecret"), "secret").unwrap();
    let run = |a: &[&str]| std::process::Command::new(a[0]).args(&a[1..]).output().unwrap();
    std::fs::write(d.join("in/unseen.txt"), "secret").unwrap();
    assert!(run(&["attrib", "+h", &d.join("in/unseen.txt").to_string_lossy()]).status.success());
    // The disk may not make them; then there is nothing to try.
    let short = String::from_utf8_lossy(&run(&["cmd", "/c", "dir", "/x", "/a", &d.join("in").to_string_lossy()]).stdout).into_owned();
    // The path of the folder is said too, and may have one: that is the folder that was given.
    let v: Vec<&str> = short.split_whitespace().filter(|w| w.contains('~') && !w.contains('\\')).collect();
    // Straight to the output, for it to be seen when the test passes: with none, it has tried nothing.
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "short names tried: {}{}", v.len(), if v.is_empty() { " (this disk makes none: NOT TESTED)" } else { "" });
    for s in &v {
        for p in [s.to_string(), format!("{s}/a.txt")] {
            // What is looked at is the true name, whichever is asked for: with a filter that takes them all, the
            // only one that is given is the one that could be asked for by its own.
            assert!(f.read(&p, text).is_err(), "{p}");
            assert!(f.replace(&p, text, &|_| true, b"x", false).is_err(), "{p}");
            if let Ok(x) = f.read(&p, any) {
                assert_eq!((&*x.name, x.path.ends_with("longername.txtsecret")), ("longername.txtsecret", true), "{p}");
            }
        }
        assert!(f.create(&format!("{s}/new.txt"), text, b"").is_err(), "{s}");
    }
    assert_eq!(bytes(&f, "unseen.txt").unwrap_err(), No::Name);
    let l = f.list(None, true, 99, any, &|| false).unwrap();
    assert!(l.files.iter().all(|x| x.1.name != "unseen.txt" && x.1.name != ".hidden.txt"));
}

/// One that looks for viruses has it open a moment, just after it is written.
#[cfg(windows)]
#[test]
fn somebody_has_it_open() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = some("mcp-open");
    let f = folders(&d, &["in"]);
    let p = d.join("in/a.txt");
    let was = std::fs::read(&p).unwrap();
    let put = |old: &[u8], new: &str| f.replace("a.txt", text, &|b| b == old, new.as_bytes(), false).map(|_| ());
    // Without letting anybody else in; and letting them read, so that only the last step fails.
    for (i, share) in [0u32, 1].into_iter().enumerate() {
        let new = format!("new {i}");
        let old = std::fs::read(&p).unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(share).open(&p).unwrap();
        let t = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(held);
        });
        assert_eq!(put(&old, &new), Ok(()), "{share}");
        t.join().unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), new.as_bytes());
    }
    // Whoever has it open was writing in it.
    std::fs::write(&p, &was).unwrap();
    let mut held = std::fs::OpenOptions::new().write(true).share_mode(1).open(&p).unwrap();
    let t = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::io::Write::write_all(&mut held, b"#").unwrap();
    });
    assert_eq!(put(&was, "lost"), Err(No::Changed));
    t.join().unwrap();
    assert_eq!(std::fs::read(&p).unwrap()[0], b'#');
    // One that does not let go: it is said, and nothing is left beside it.
    let old = std::fs::read(&p).unwrap();
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap();
    let e = put(&old, "never").unwrap_err();
    assert!(matches!(&e, No::System(s) if s.contains("putting the new version in its place") && s.contains("another program")), "{e:?}");
    drop(held);
    assert_eq!(std::fs::read(&p).unwrap(), old);
    assert!(std::fs::read_dir(d.join("in")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));
    // One that is read-only is not waited for.
    let mut m = std::fs::metadata(&p).unwrap().permissions();
    m.set_readonly(true);
    std::fs::set_permissions(&p, m.clone()).unwrap();
    let t = std::time::Instant::now();
    assert_eq!(put(&old, "never"), Err(No::Locked));
    assert!(t.elapsed() < std::time::Duration::from_secs(1));
    #[allow(clippy::permissions_set_readonly_false)]
    m.set_readonly(false);
    std::fs::set_permissions(&p, m).unwrap();
}

/// What is made of a document that was downloaded has come from the same place.
#[cfg(target_os = "linux")]
#[test]
fn what_is_made_of_it_came_from_there_too() {
    let d = some("mcp-origin");
    let f = folders(&d, &["in"]);
    let at = |n: &str| std::ffi::CString::new(d.join(n).to_str().unwrap()).unwrap();
    let (name, url) = (c"user.xdg.origin.url", b"http://a.example/x");
    // SAFETY: names that end in zero and the length of what is written.
    if unsafe { libc::setxattr(at("in/a.txt").as_ptr(), name.as_ptr(), url.as_ptr().cast(), url.len(), 0) } != 0 {
        return;
    }
    let x = f.read("a.txt", text).unwrap();
    f.create_from("new.txt", text, b"1", &x.origin).unwrap();
    let mut b = [0u8; 64];
    // SAFETY: names that end in zero, and it writes at most what there is room for.
    let n = unsafe { libc::getxattr(at("in/new.txt").as_ptr(), name.as_ptr(), b.as_mut_ptr().cast(), b.len()) };
    assert_eq!(&b[..n.max(0) as usize], url);
    assert!(f.read("below/b.txt", text).unwrap().origin.is_empty());
}

/// A document that somebody sent goes on being from outside after it is changed, and its copy too.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn where_it_came_from_is_kept() {
    let d = some("mcp-origin");
    let f = folders(&d, &["in"]);
    let p = d.join("in/a.txt");
    #[cfg(windows)]
    let (mark, set, get) = {
        let at = |p: &std::path::Path| format!("{}:Zone.Identifier", p.display());
        ("[ZoneTransfer]\r\nZoneId=3\r\n", move |p: &std::path::Path, m: &str| std::fs::write(at(p), m).unwrap(), move |p: &std::path::Path| std::fs::read_to_string(at(p)).unwrap())
    };
    #[cfg(target_os = "macos")]
    let (mark, set, get) = {
        const NAME: &str = "com.apple.quarantine";
        let run = |a: &[&str], p: &std::path::Path| std::process::Command::new("xattr").args(a).arg(p).output().unwrap();
        (
            "0083;00000000;Test;",
            move |p: &std::path::Path, m: &str| assert!(run(&["-w", NAME, m], p).status.success()),
            move |p: &std::path::Path| String::from_utf8(run(&["-p", NAME], p).stdout).unwrap().trim_end().to_string(),
        )
    };
    set(&p, mark);
    let (_, bak) = f.replace("a.txt", text, &|_| true, b"new", true).unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), b"new");
    assert_eq!((get(&p), get(std::path::Path::new(&bak.unwrap()))), (mark.to_string(), mark.to_string()));
    let origin = f.read("a.txt", text).unwrap().origin;
    f.create_from("other.txt", text, b"1", &origin).unwrap();
    assert_eq!(get(&d.join("in/other.txt")), mark);
}
