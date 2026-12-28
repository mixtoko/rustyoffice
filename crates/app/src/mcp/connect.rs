//! What has to be told to the program of an agent so that it starts this one: the block for its settings and
//! the command. Nothing is written anywhere: the user takes it where it has to go.
use super::json::Json;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// How this program is started from outside, wherever it was installed.
pub struct Start {
    pub command: String,
    before: Vec<String>,
}
/// Inside a package the path of the program is only good in there, or while it runs.
pub fn start() -> Option<Start> {
    let exe = std::env::current_exe().ok()?;
    start_from(&exe, |k| std::env::var_os(k).filter(|v| !v.is_empty()))
}
fn start_from(exe: &Path, var: impl Fn(&str) -> Option<OsString>) -> Option<Start> {
    let text = |v: OsString| v.into_string().ok().filter(|s| !s.contains(char::is_control));
    let under = |k: &str| var(k).is_some_and(|d| exe.starts_with(d));
    if let Some(id) = var("FLATPAK_ID").filter(|_| exe.starts_with("/app")) {
        return Some(Start { command: "flatpak".into(), before: vec!["run".into(), text(id)?] });
    }
    // The variables of a package reach the programs that are opened from it.
    if let Some(name) = var("SNAP_INSTANCE_NAME").or_else(|| var("SNAP_NAME")).filter(|_| under("SNAP")) {
        return Some(Start { command: "snap".into(), before: vec!["run".into(), text(name)?] });
    }
    if let Some(image) = var("APPIMAGE").filter(|i| under("APPDIR") && Path::new(i).is_absolute()) {
        return Some(Start { command: text(image)?, before: vec![] });
    }
    let path = text(exe.as_os_str().to_owned())?;
    // Linux says so of one that has been updated while it was open: the new one is there.
    let path = path.strip_suffix(" (deleted)").unwrap_or(&path);
    Some(Start { command: path.strip_prefix(r"\\?\").filter(|p| p.as_bytes().get(1) == Some(&b':')).unwrap_or(path).into(), before: vec![] })
}
impl Start {
    /// macOS runs from another place, different each time, what was opened where it was downloaded.
    pub fn moves(&self) -> bool {
        self.command.contains("/AppTranslocation/")
    }
    fn arguments(&self, folders: &[String], read_only: bool) -> Vec<String> {
        let mut v = self.before.clone();
        v.push(super::OPTION.into());
        if read_only {
            v.push("--read-only".into());
        }
        v.extend(folders.iter().flat_map(|f| ["--folder".into(), f.clone()]));
        v
    }
    /// What most programs take in their settings.
    pub fn block(&self, folders: &[String], read_only: bool) -> String {
        let s = |t: &str| Json::from(t).text();
        let all: Vec<String> = self.arguments(folders, read_only).iter().map(|a| s(a)).collect();
        format!("{{\n  \"mcpServers\": {{\n    \"rustyoffice\": {{\n      \"command\": {},\n      \"args\": [{}]\n    }}\n  }}\n}}", s(&self.command), all.join(", "))
    }
    /// The same in a line, if there is one that every terminal of the system takes as it is.
    pub fn line(&self, folders: &[String], read_only: bool) -> Option<String> {
        let quoted = if cfg!(windows) { windows } else { posix };
        let v: Option<Vec<String>> = std::iter::once(quoted(&self.command)).chain(self.arguments(folders, read_only).iter().map(|a| quoted(a))).collect();
        v.map(|v| v.join(" "))
    }
}
fn plain(s: &str, more: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c))
}
/// The bar goes out of the quotes too: inside them, fish takes it with the quote that follows.
#[cfg_attr(windows, allow(dead_code))]
fn posix(s: &str) -> Option<String> {
    Some(if plain(s, "/._-+:,@") { s.into() } else { format!("'{}'", s.replace('\\', "\0").replace('\'', r"'\''").replace('\0', r"'\\'")) })
}
/// No name has quotes there. A bar before the last one would take it as a letter. Nothing keeps PowerShell and
/// the old terminal both from reading these signs their way: a folder with them could run a program.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows(s: &str) -> Option<String> {
    if s.contains(['$', '`', '%', '"', '\u{201c}', '\u{201d}', '\u{201e}']) {
        return None;
    }
    let bars = s.len() - s.trim_end_matches('\\').len();
    Some(if plain(s, r"\/._-+:") { s.into() } else { format!("\"{s}{}\"", r"\".repeat(bars)) })
}

/// Why a folder cannot be given that way.
#[derive(PartialEq, Debug)]
pub enum Not {
    /// It has no name that can be written.
    Name,
    /// It is a door of the sandbox to one of outside, which only this process sees.
    Door,
}
pub fn folder(p: &Path) -> Result<String, Not> {
    // Some programs put a variable where their settings have `${…}`: it would be another folder.
    let s = p.to_str().filter(|s| p.is_absolute() && !s.contains(char::is_control) && !s.contains("${")).ok_or(Not::Name)?;
    let mut parts = p.iter();
    // /run/user/1000/doc/…, and /run/flatpak/doc/…
    if s.starts_with("/run/") && parts.any(|x| x == "doc") { Err(Not::Door) } else { Ok(s.into()) }
}
/// Whether it is the whole home folder, one that has it inside, or a whole disk.
pub fn is_all(p: &Path) -> bool {
    // Inside a snap the home is another.
    let homes = crate::platform::home_dir().into_iter().chain(std::env::var_os("SNAP_REAL_HOME").map(PathBuf::from));
    is_all_of(p, homes)
}
fn is_all_of(p: &Path, mut homes: impl Iterator<Item = PathBuf>) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let q = real(p);
    q.parent().is_none() || homes.any(|h| real(&h).starts_with(&q))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(exe: &str, vars: &[(&str, &str)]) -> Start {
        start_from(Path::new(exe), |k| vars.iter().find(|v| v.0 == k).map(|v| v.1.into())).unwrap()
    }
    fn args(s: &Start) -> Vec<String> {
        s.arguments(&["/home/ana/Mis cosas".into()], true)
    }
    #[cfg(unix)]
    #[test]
    fn started_from_outside_of_its_package() {
        let s = from("/usr/bin/rustyoffice", &[]);
        assert_eq!((&*s.command, args(&s)), ("/usr/bin/rustyoffice", ["--mcp", "--read-only", "--folder", "/home/ana/Mis cosas"].map(String::from).to_vec()));
        assert_eq!(s.line(&["/home/ana/Mis cosas".into(), "/srv/it's".into()], false).unwrap(), r"/usr/bin/rustyoffice --mcp --folder '/home/ana/Mis cosas' --folder '/srv/it'\''s'");
        assert_eq!(from("/usr/bin/rustyoffice (deleted)", &[]).command, "/usr/bin/rustyoffice");
        let s = from("/app/bin/rustyoffice", &[("FLATPAK_ID", "io.example.Office")]);
        assert_eq!((&*s.command, &args(&s)[..3]), ("flatpak", &["run", "io.example.Office", "--mcp"].map(String::from)[..]));
        let s = from("/snap/rustyoffice/12/bin/rustyoffice", &[("SNAP", "/snap/rustyoffice/12"), ("SNAP_NAME", "rustyoffice")]);
        assert_eq!((&*s.command, &args(&s)[..3]), ("snap", &["run", "rustyoffice", "--mcp"].map(String::from)[..]));
        let image = [("APPIMAGE", "/home/ana/Apps/RustyOffice.AppImage"), ("APPDIR", "/tmp/.mount_Rusty1")];
        assert_eq!(from("/tmp/.mount_Rusty1/usr/bin/rustyoffice", &image).command, "/home/ana/Apps/RustyOffice.AppImage");
        // Opened from the terminal of another package.
        assert_eq!(from("/usr/bin/rustyoffice", &image).command, "/usr/bin/rustyoffice");
        assert_eq!(from("/usr/bin/rustyoffice", &[("FLATPAK_ID", "x"), ("SNAP", "/snap/code/1"), ("SNAP_NAME", "code")]).command, "/usr/bin/rustyoffice");
        assert!(from("/private/var/folders/x/AppTranslocation/1/d/RustyOffice.app/Contents/MacOS/rustyoffice", &[]).moves());
    }
    #[test]
    fn written_for_each_shell() {
        let win = |s: &str| super::windows(s).unwrap();
        assert_eq!(win(r"C:\Users\Ana\Documents"), r"C:\Users\Ana\Documents");
        assert_eq!(win(r"C:\Program Files\RustyOffice\rustyoffice.exe"), r#""C:\Program Files\RustyOffice\rustyoffice.exe""#);
        assert_eq!(win(r"D:\Año nuevo\"), r#""D:\Año nuevo\\""#);
        assert_eq!(from(r"\\?\C:\R\rustyoffice.exe", &[]).command, r"C:\R\rustyoffice.exe");
        for s in ["C:\\$(reboot)", "C:\\x\u{201d} ; reboot ; \u{201c}y", "C:\\x\u{201e}", "C:\\`n", "C:\\%PATH%"] {
            assert_eq!(super::windows(s), None, "{s}");
        }
        let posix = |s: &str| super::posix(s).unwrap();
        assert_eq!(posix("$(reboot)"), "'$(reboot)'");
        assert_eq!(posix("~"), "'~'");
        assert_eq!(posix(r"/a\' ; reboot"), r"'/a'\\''\'' ; reboot'");
    }
    #[test]
    fn the_block_says_what_the_server_takes() {
        let s = Start { command: "C:\\R \"x\"\\r.exe".into(), before: vec![] };
        let folders = ["/a \"b\"\\".to_string(), "/ñ".into()];
        let v = Json::read(&s.block(&folders, true)).unwrap();
        let v = v.get("mcpServers").get("rustyoffice");
        assert_eq!(v.get("command").str(), Some(&*s.command));
        let given: Vec<OsString> = v.get("args").list().unwrap().iter().map(|a| a.str().unwrap().into()).collect();
        assert_eq!(given[0], super::super::OPTION);
        assert_eq!(super::super::options(&given[1..]).unwrap(), (folders.iter().map(PathBuf::from).collect(), true));
    }
    #[cfg(unix)]
    #[test]
    fn folders_that_can_be_given() {
        assert_eq!(folder(Path::new("/home/ana/doc")), Ok("/home/ana/doc".into()));
        assert_eq!(folder(Path::new("/run/user/1000/doc/ab12/Papers")), Err(Not::Door));
        assert_eq!(folder(Path::new("/run/media/ana/USB")), Ok("/run/media/ana/USB".into()));
        assert_eq!(folder(Path::new("/a\nb")), Err(Not::Name));
        assert_eq!(folder(Path::new("/a/${X:-..}")), Err(Not::Name));
        assert_eq!(folder(Path::new("a")), Err(Not::Name));
        let home = || [PathBuf::from("/none/ana")].into_iter();
        assert!(["/", "/none", "/none/ana"].iter().all(|p| is_all_of(Path::new(p), home())));
        assert!(!["/none/ana/Papers", "/none/an", "/none/other"].iter().any(|p| is_all_of(Path::new(p), home())));
    }
}
