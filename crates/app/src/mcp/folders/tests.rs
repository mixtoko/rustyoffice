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
            for i in 0..4000 {
                for p in ["below/secret.txt", "file.txt"] {
                    if let Ok(t) = bytes(&f, p) {
                        assert_eq!(t, "mine");
                        good += 1;
                    }
                }
                let _ = f.create(&format!("below/new{i}.txt"), text, b"");
                if let Ok(l) = f.list(Some("below"), false, 9999, any, &|| false) {
                    assert!(l.files.iter().any(|x| x.1.name == "secret.txt") && l.files.iter().all(|x| x.1.name != "only-out.txt"));
                }
            }
            on.store(false, std::sync::atomic::Ordering::Relaxed);
            assert!(good > 0);
        });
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
    let v: Vec<&str> = short.split_whitespace().filter(|w| w.contains('~')).collect();
    for s in &v {
        for p in [s.to_string(), format!("{s}/a.txt")] {
            assert!(bytes(&f, &p).map_or(true, |t| t != "secret"), "{p}");
        }
        assert!(f.create(&format!("{s}/new.txt"), text, b"").is_err(), "{s}");
    }
    assert_eq!(bytes(&f, "unseen.txt").unwrap_err(), No::Name);
    let l = f.list(None, true, 99, any, &|| false).unwrap();
    assert!(l.files.iter().all(|x| x.1.name != "unseen.txt" && x.1.name != ".hidden.txt"));
}
