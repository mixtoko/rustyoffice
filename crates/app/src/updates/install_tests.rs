//! Whole installations, in folders of their own, from a server that is a function. The programs that are
//! put are little scripts.
use super::super::signed::testing::Signer;
use super::super::unpack::testing::{entry, gzip};
use super::*;
use std::cell::RefCell;
use std::os::unix::fs::PermissionsExt;

const NEW: &str = "2.0.0-beta";
fn program(v: &str) -> Vec<u8> {
    format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'RustyOffice {v}'\n").into_bytes()
}
/// What `install.sh` does with the program, and `then` afterwards.
fn package(program: &[u8], then: &str) -> Vec<u8> {
    package_with(program, "", then)
}
fn package_with(program: &[u8], before: &str, then: &str) -> Vec<u8> {
    let top = format!("rustyoffice-{NEW}-linux-{}", std::env::consts::ARCH);
    let sh = format!("#!/bin/sh\nset -eu\nHERE=$(dirname \"$0\")\n[ \"$1\" = --prefix ]\ncp \"$HERE/bin/rustyoffice\" \"$2/bin/rustyoffice.new\"\n{before}\nmv -f \"$2/bin/rustyoffice.new\" \"$2/bin/rustyoffice\"\n{then}\n");
    gzip(&[entry(&format!("{top}/"), b'5', 0o755, b""), entry(&format!("{top}/bin/rustyoffice"), b'0', 0o755, program), entry(&format!("{top}/bin/rustycalc"), b'2', 0o777, b""), entry(&format!("{top}/install.sh"), b'0', 0o755, sh.as_bytes())].concat())
}

fn done(s: Step) -> PathBuf {
    if let Step::Done(p) = s { p } else { panic!("{s:?}") }
}

struct Place {
    dir: testdir::TempDir,
    kind: Kind,
    own: PathBuf,
    b: Vec<u8>,
    size: u64,
    /// The list that is served; that of the file, if none is said.
    list: Option<Vec<u8>>,
    signer: Signer,
    cancel: AtomicBool,
    said: RefCell<Vec<Step>>,
    asked: RefCell<Vec<String>>,
}
impl Place {
    fn new(name: &str, archive: bool) -> Place {
        let dir = testdir::TempDir::new(name);
        let at = dir.to_path_buf();
        Place::at(dir, &at, archive, true)
    }
    fn at(dir: testdir::TempDir, at: &Path, archive: bool, fresh: bool) -> Place {
        let own = at.join(if archive { "bin/rustyoffice" } else { "bin/My office.AppImage" });
        fs::create_dir_all(own.parent().unwrap()).unwrap();
        if fresh {
            write(&own, &program("1.0.0-beta"), true).unwrap();
        }
        let own = own.canonicalize().unwrap();
        let kind = if archive { Kind::Archive(at.canonicalize().unwrap()) } else { Kind::AppImage(own.clone()) };
        let b = if archive { package(&program(NEW), "") } else { program(NEW) };
        let size = b.len() as u64;
        Place { dir, kind, own, b, size, list: None, signer: Signer::new(7), cancel: AtomicBool::new(false), said: RefCell::default(), asked: RefCell::default() }
    }
    fn both(name: &str, check: impl Fn(Place)) {
        check(Place::new(&format!("{name}-image"), false));
        check(Place::new(&format!("{name}-archive"), true));
    }
    fn put(&mut self, b: Vec<u8>) {
        (self.size, self.b) = (b.len() as u64, b);
    }
    fn version(&self) -> Version {
        Version::read(NEW).unwrap()
    }
    fn name(&self) -> String {
        file(&self.kind, &self.version()).unwrap()
    }
    fn list_of(&self, b: &[u8], name: &str) -> Vec<u8> {
        let sum: String = Hash::Sha256.digest(b).iter().map(|b| format!("{b:02x}")).collect();
        format!("{sum}  {name}\n").into_bytes()
    }
    fn serve(&self, name: &str, max: u64, got: &dyn Fn(u64)) -> Result<Vec<u8>, String> {
        self.asked.borrow_mut().push(name.into());
        let list = self.list.clone().unwrap_or_else(|| self.list_of(&self.b, &self.name()));
        let b = match name {
            signed::LIST => list,
            signed::SIGNATURE => self.signer.sign(&list),
            n => {
                assert_eq!(n, self.name());
                got(1);
                self.b.clone()
            }
        };
        // As the download does.
        if b.len() as u64 > max { Err("la descarga es más grande de lo esperado".into()) } else { Ok(b) }
    }
    fn run_with(&self, fetch: Fetch) -> Result<PathBuf, String> {
        let key = Signer::new(7).public();
        Job { own: &Version::read("1.0.0-alpha").unwrap(), kind: &self.kind, version: &self.version(), size: self.size, keys: &[&key], state: &self.dir.join("state"), fetch, say: &|s| self.said.borrow_mut().push(s), cancel: &self.cancel }.run().map(done)
    }
    fn run(&self) -> Result<PathBuf, String> {
        self.run_with(&|n, m, g| self.serve(n, m, g))
    }
    fn says(&self, f: &Path) -> String {
        let o = std::process::Command::new(f).arg("--version").output().unwrap();
        String::from_utf8(o.stdout).unwrap().trim().into()
    }
    /// Nothing is left of the attempt but, perhaps, the copy of the old one.
    fn clean(&self) {
        let mut v: Vec<_> = fs::read_dir(self.own.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.retain(|n| !n.ends_with(".previous"));
        assert_eq!(v, [self.own.file_name().unwrap().to_str().unwrap()]);
    }
    fn unchanged(&self) {
        assert_eq!(self.says(&self.own), "RustyOffice 1.0.0-beta");
        self.clean();
    }
    fn fails(&self, with: &str) {
        let e = self.run().unwrap_err();
        assert!(e.contains(with), "{e}");
        self.unchanged();
    }
}

#[test]
fn a_new_one_and_the_old_beside_it() {
    Place::both("put", |p| {
        assert_eq!(p.run().unwrap(), p.own);
        assert_eq!(p.says(&p.own), format!("RustyOffice {NEW}"));
        assert_eq!(p.says(&previous(&p.own)), "RustyOffice 1.0.0-beta");
        p.clean();
        assert_eq!(*p.said.borrow(), [Step::Getting(0, p.size), Step::Getting(1, p.size), Step::Installing]);
        assert_eq!(*p.asked.borrow(), [signed::LIST.to_string(), signed::SIGNATURE.into(), p.name()], "the list first");
        // And again over it: it is already there.
        assert!(p.run().unwrap_err().contains("más nueva"));
        assert_eq!(p.says(&previous(&p.own)), "RustyOffice 1.0.0-beta");
    });
}
#[test]
fn an_image_is_changed_where_it_is_and_not_its_link() {
    let mut p = Place::new("put-link", false);
    let link = p.dir.join("office");
    std::os::unix::fs::symlink(&p.own, &link).unwrap();
    p.kind = Kind::AppImage(link.clone());
    assert_eq!(p.run().unwrap(), p.own);
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink() && p.says(&link).ends_with(NEW));
}
#[test]
fn what_is_not_as_it_should() {
    Place::both("wrong", |mut p| {
        let good = p.b.clone();
        let list = p.list_of(&good, &p.name());
        // Changed, and cut in half.
        p.list = Some(list.clone());
        p.b[20] ^= 1;
        p.fails("dañada");
        p.b = good[..good.len() / 2].to_vec();
        p.fails("dañada");
        // Another size than the one that was said.
        p.b = good.clone();
        p.size -= 1;
        p.fails("más grande");
        p.size += 2;
        p.fails("dañada");
        p.size = good.len() as u64;
        // Signed by somebody else.
        p.signer = Signer::new(8);
        p.fails("firma");
        assert!(!p.asked.borrow().last().unwrap().contains(NEW), "it is not even downloaded");
        p.signer = Signer::new(7);
        // The list of an older version, well signed: a way back to its faults.
        p.list = Some(p.list_of(&good, &p.name().replace(NEW, "1.5.0")));
        p.fails("no tiene este paquete");
        // An older program in a package that says that it is new.
        p.list = None;
        let old = program("1.5.0");
        p.put(if matches!(p.kind, Kind::Archive(_)) { package(&old, "") } else { old });
        p.fails("no arranca");
        // One that does not start here.
        p.put(if matches!(p.kind, Kind::Archive(_)) { package(b"\x7fELF", "") } else { b"\x7fELF".to_vec() });
        p.fails("no arranca");
        assert!(!previous(&p.own).exists());
    });
}
#[test]
fn without_a_key_nothing_is_installed() {
    let p = Place::new("no-key", false);
    let r = Job { own: &Version::read("1.0.0-alpha").unwrap(), kind: &p.kind, version: &p.version(), size: p.size, keys: &[], state: &p.dir, fetch: &|_, _, _| panic!(), say: &|_| (), cancel: &p.cancel }.run().map(done);
    assert!(r.is_err());
    p.unchanged();
    // Nor where it is not put from here.
    for k in [Kind::Deb, Kind::Unknown, Kind::System, Kind::Flatpak] {
        assert_eq!(file(&k, &p.version()), None);
    }
}
#[test]
fn the_network_fails_or_it_is_left() {
    Place::both("network", |p| {
        for e in ["No hay conexión con GitHub", "la descarga tardó demasiado o se quedó parada", "cancelado"] {
            // At the beginning, and in the middle.
            for at in [signed::LIST.to_string(), signed::SIGNATURE.into(), p.name()] {
                let r = p.run_with(&|n, m, g| if n == at { Err(e.into()) } else { p.serve(n, m, g) });
                assert_eq!(r, Err(e.into()));
                p.unchanged();
            }
        }
        // Left when everything had arrived.
        p.cancel.store(true, Relaxed);
        p.fails("cancelado");
        assert!(!p.said.borrow().contains(&Step::Installing));
    });
}
#[test]
fn two_at_once() {
    let p = Place::new("two", false);
    let first = p.run_with(&|n, m, g| {
        assert!(p.run().unwrap_err().contains("Ya se está instalando"));
        p.serve(n, m, g)
    });
    assert_eq!(first.unwrap(), p.own);
    fs::write(&p.own, program("1.0.0-beta")).unwrap();
    assert_eq!(p.run().unwrap(), p.own, "and then it is free");
}
#[test]
fn where_it_cannot_be_written() {
    // Root writes anywhere.
    if fs::metadata("/proc/self").is_ok_and(|m| std::os::unix::fs::MetadataExt::uid(&m) == 0) {
        return;
    }
    let p = Place::new("read-only", true);
    let bin = p.own.parent().unwrap();
    fs::set_permissions(bin, fs::Permissions::from_mode(0o555)).unwrap();
    let r = p.run();
    fs::set_permissions(bin, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(r.unwrap_err().contains("permiso"));
    assert!(p.asked.borrow().is_empty(), "before downloading anything");
    p.unchanged();
}
/// Its installer ends halfway, as with a full disk, or does not put the program: the old one comes back.
#[test]
fn the_installer_fails() {
    for (i, then) in ["exit 1", "echo half > \"$2/bin/rustyoffice\"", "rm \"$2/bin/rustyoffice\"", "echo x > \"$2/bin/rustyoffice.new\"; exit 1"].into_iter().enumerate() {
        let mut p = Place::new(&format!("installer-{i}"), true);
        p.put(package(&program(NEW), then));
        p.fails("No se han podido poner");
        assert_eq!(p.says(&previous(&p.own)), "RustyOffice 1.0.0-beta");
    }
}
#[test]
fn what_an_interrupted_one_left() {
    let p = Place::new("interrupted", false);
    let left = p.own.with_file_name(format!("{PRIVATE}1-2"));
    fs::create_dir(&left).unwrap();
    fs::write(left.join("new"), b"half").unwrap();
    p.run().unwrap();
    p.clean();
}
#[test]
fn only_this_person_can_look_inside() {
    let p = Place::new("private", false);
    let bin = p.own.parent().unwrap();
    p.run_with(&|n, m, g| {
        let d = fs::read_dir(bin).unwrap().map(|e| e.unwrap()).find(|e| e.file_name().to_str().unwrap().starts_with(PRIVATE)).unwrap();
        assert_eq!(d.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        p.serve(n, m, g)
    })
    .unwrap();
}
/// The disk is full: what the system says is said, and nothing is left halfway.
#[test]
fn a_full_disk() {
    let f = Path::new("/dev/full");
    if !f.exists() {
        return;
    }
    let e = OpenOptions::new().write(true).open(f).and_then(|mut f| f.write_all(b"x")).unwrap_err();
    assert_eq!(why(&e), ooxml::why_not_written(&e));
    assert!(!why(&e).contains("permiso"));
}
/// The installer that goes in the packages, with this version of it.
#[test]
fn the_real_installer() {
    let s = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/packaging/linux.sh")).unwrap();
    let sh = s.split_once("<<'INSTALL'\n").unwrap().1.split_once("\nINSTALL\n").unwrap().0;
    let mut p = Place::new("real", true);
    let top = format!("rustyoffice-{NEW}-linux-{}", std::env::consts::ARCH);
    let prog = format!("#!/bin/sh\ncase $1 in --version) echo 'RustyOffice {NEW}' ;; --components) echo rustyoffice rustycalc ;; --desktop-entry) echo \"Exec=$3\" ;; esac\n");
    let e = |n: &str, m, b: &[u8]| entry(&format!("{top}/{n}"), b'0', m, b);
    p.put(gzip(&[e("bin/rustyoffice", 0o755, prog.as_bytes()), e("install.sh", 0o755, sh.as_bytes()), e("share/icons/hicolor/scalable/apps/rustyoffice.svg", 0o644, b"a"), e("share/icons/hicolor/scalable/apps/rustycalc.svg", 0o644, b"b"), e("share/metainfo/x.metainfo.xml", 0o644, b"c"), e("share/doc/rustyoffice/README.md", 0o644, b"d")].concat()));
    p.run().unwrap();
    let at = |n: &str| fs::read_to_string(p.dir.join(n)).unwrap();
    assert_eq!(at("share/doc/rustyoffice/installed-from.txt"), "tar.gz\n");
    assert!(at("share/applications/rustycalc.desktop").contains("/bin/rustycalc"));
    assert_eq!(p.says(&p.dir.join("bin/rustycalc")), format!("RustyOffice {NEW}"));
    assert_eq!(p.says(&previous(&p.own)), "RustyOffice 1.0.0-beta");
}
/// However well signed it is: a lower one, the same one, and a trial over a finished one.
#[test]
fn never_an_older_one() {
    Place::both("older", |p| {
        let v = |s: &str| Version::read(s).unwrap();
        let key = Signer::new(7).public();
        for own in ["2.0.0-beta", "2.0.0-rc.1", "2.0.0", "3.0.0-alpha", "1.0.0"] {
            let r = Job { own: &v(own), kind: &p.kind, version: &p.version(), size: p.size, keys: &[&key], state: &p.dir.join("state"), fetch: &|_, _, _| panic!("nothing is downloaded"), say: &|_| (), cancel: &p.cancel }.run().map(done);
            assert_eq!(r, Err(NOT_NEWER.into()), "{own}");
            p.unchanged();
        }
        // The one that runs is old, and the one that is there no longer is.
        for there in ["2.0.0", "2.0.0-beta", "1.9.0", "9.0.0-alpha", "what"] {
            fs::write(&p.own, program(there)).unwrap();
            assert_eq!(p.run(), Err(NOT_NEWER.into()), "{there}");
            assert!(p.says(&p.own).ends_with(there) && p.asked.borrow().is_empty());
        }
    });
}

/// In a program of the next test, the step in which it ends all at once.
pub(super) fn step() {
    use std::sync::atomic::AtomicUsize;
    static DONE: AtomicUsize = AtomicUsize::new(1);
    let Some(n) = std::env::var("END_AT_STEP").ok().and_then(|n| n.parse::<usize>().ok()) else { return };
    if DONE.fetch_add(1, Relaxed) == n {
        let me = std::process::id() as i32;
        // SAFETY: it only ends this program, as somebody else would.
        unsafe { libc::kill(me, libc::SIGKILL) };
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}
#[test]
#[ignore = "it is started by the next one"]
fn one_that_ends() {
    let (Some(d), Some(a)) = (std::env::var_os("END_IN").map(PathBuf::from), std::env::var("END_ARCHIVE").ok()) else { return };
    let mut p = Place::at(testdir::TempDir::new("ending-unused"), &d, a != "no", false);
    if a.starts_with("sh") {
        p.put(package_with(&program(NEW), if a == "sh1" { "kill -9 $PPID; kill -9 $$" } else { "" }, if a == "sh2" { "kill -9 $PPID; kill -9 $$" } else { "" }));
    }
    p.run().unwrap();
}
/// It is killed after each thing that it does. There is always a whole program in its place, which is the
/// old one until the last step, and the next installation goes well.
#[test]
fn killed_at_any_step() {
    let exe = std::env::current_exe().unwrap();
    for how in ["no", "yes", "sh1", "sh2"] {
        for n in 1.. {
            assert!(n < 50);
            let p = Place::new(&format!("killed-{how}-{n}"), how != "no");
            let root = if how == "no" { p.own.parent().unwrap().parent().unwrap().to_path_buf() } else { p.dir.to_path_buf() };
            let step = if how.starts_with("sh") { 1000 } else { n };
            let s = std::process::Command::new(&exe).args(["updates::install::tests::one_that_ends", "--exact", "--ignored"]).env("END_IN", &root).env("END_ARCHIVE", how).env("END_AT_STEP", step.to_string()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().unwrap();
            let there = p.says(&p.own);
            if s.success() {
                assert!(n > 5, "{how}: it ended at {n} steps");
                assert_eq!(there, format!("RustyOffice {NEW}"));
                break;
            }
            let is_new = there == format!("RustyOffice {NEW}");
            assert!(is_new || there == "RustyOffice 1.0.0-beta", "{how} {n}: {there}");
            if is_new {
                assert_eq!(p.says(&previous(&p.own)), "RustyOffice 1.0.0-beta", "{how} {n}");
            } else {
                assert!(!how.starts_with("sh"), "the program goes before its installer");
                p.run().unwrap();
                assert_eq!(p.says(&p.own), format!("RustyOffice {NEW}"), "{how} {n}: and the next time");
                p.clean();
            }
            if how.starts_with("sh") {
                break;
            }
        }
    }
}

/// An AppImage without FUSE: when it is asked to, it unpacks itself in `TMPDIR`, keeps what is already
/// there, runs it, and removes it. It says where.
fn needs_unpacking(v: &str, log: &Path) -> Vec<u8> {
    format!(
        "#!/bin/sh\nd=${{TMPDIR:-/tmp}}/appimage_extracted_1\necho \"$d $(stat -c %a \"$(dirname \"${{TMPDIR:-/tmp}}\")\")\" >> '{}'\n[ \"$1\" = --appimage-extract-and-run ] || exit 127\nmkdir -p \"$d\"\n[ -e \"$d/AppRun\" ] || echo \"echo 'RustyOffice {v}'\" > \"$d/AppRun\"\nsh \"$d/AppRun\"\nrm -rf \"$d\"\n",
        log.display()
    )
    .into_bytes()
}
#[test]
fn it_unpacks_where_nobody_else_writes() {
    let mut p = Place::new("no-fuse", false);
    let log = p.dir.join("log");
    fs::write(&p.own, needs_unpacking("1.0.0-beta", &log)).unwrap();
    p.put(needs_unpacking(NEW, &log));
    assert_eq!(p.run().unwrap(), p.own);
    let said = fs::read_to_string(&log).unwrap();
    // The one there was and the new one, each asked twice.
    assert_eq!(said.lines().count(), 4, "{said}");
    let start = p.own.with_file_name(PRIVATE);
    for l in said.lines() {
        // Neither where another person could have left something, nor where the one that is open is.
        assert!(l.starts_with(start.to_str().unwrap()) && l.ends_with("/temp/appimage_extracted_1 700"), "{l}");
    }
    p.clean();
}
/// The one that is being asked leaves another program that goes on with its output.
#[test]
fn one_that_does_not_close_its_output() {
    let d = testdir::TempDir::new("says");
    fs::create_dir_all(&*d).unwrap();
    let new = |n: &str, s: &str| {
        write(&d.join(n), format!("#!/bin/sh\n{s}\n").as_bytes(), true).unwrap();
        d.join(n)
    };
    let most = Duration::from_millis(1500);
    let start = Instant::now();
    assert_eq!(says_in(&new("a", "sleep 40 &\necho 'RustyOffice 1.0.0'"), &[], &d, TO_SAY), Version::read("1.0.0"));
    assert_eq!(says_in(&new("b", "sleep 40 &"), &[], &d, most), None);
    let pid = d.join("pid");
    assert_eq!(says_in(&new("c", &format!("sleep 40 &\necho $! > '{}'\nwait", pid.display())), &[], &d, most), None);
    assert!(start.elapsed().as_secs() < 30);
    // And it is stopped with what it started.
    let pid: i32 = fs::read_to_string(pid).unwrap().trim().parse().unwrap();
    for i in 0.. {
        let state = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        if state.is_empty() || state.contains(") Z") {
            break;
        }
        assert!(i < 500, "{state}");
        std::thread::sleep(Duration::from_millis(20));
    }
}
#[test]
fn the_old_one_cannot_go_back() {
    let mut p = Place::new("broken", true);
    p.put(package(&program(NEW), "rm \"$2/bin/rustyoffice\"; mkdir -p \"$2/bin/rustyoffice/x\"; exit 1"));
    let key = Signer::new(7).public();
    let r = Job { own: &Version::read("1.0.0-alpha").unwrap(), kind: &p.kind, version: &p.version(), size: p.size, keys: &[&key], state: &p.dir.join("state"), fetch: &|n, m, g| p.serve(n, m, g), say: &|_| (), cancel: &p.cancel }.run();
    let old = previous(&p.own);
    assert_eq!(r, Ok(Step::Broken(old.clone())));
    assert_eq!(p.says(&old), "RustyOffice 1.0.0-beta");
    let said = crate::updates::said(&p.version(), &Step::Broken(old.clone())).1.join(" ");
    assert!(said.contains(old.to_str().unwrap()) && !said.contains("sigue en su sitio"), "{said}");
}
/// The program that started it ends, and `install.sh` goes on: another one waits for its turn.
#[test]
fn its_installer_keeps_the_turn() {
    let d = testdir::TempDir::new("turn");
    let first = only(&d).unwrap();
    let mut c = Command::new("sleep").arg("30").stdin(Stdio::from(first.try_clone().unwrap())).spawn().unwrap();
    drop(first);
    assert!(only(&d).is_err());
    c.kill().unwrap();
    c.wait().unwrap();
    assert!(only(&d).is_ok());
}
#[test]
fn quitting_waits_for_it() {
    let busy = Busy::new();
    let start = Instant::now();
    wait(Duration::from_millis(100));
    assert!(start.elapsed() >= Duration::from_millis(100), "no longer than that");
    let t = std::thread::spawn(|| wait(Duration::from_secs(60)));
    drop(busy);
    t.join().unwrap();
}
