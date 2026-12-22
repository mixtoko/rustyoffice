//! Printers: list them, ask for their trays and send them a job. Linux and macOS have CUPS
//! (`lpstat`, `lpoptions` and `lp`, which takes a PDF): no root, no libraries. Windows prints
//! the pages by itself (`platform::print_win`).
//! Everything that runs those programs lives in `Programs`, so the tests can replace them.
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// If CUPS takes longer than this, it is treated as unavailable.
const WAIT: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq)]
pub struct Printer {
    pub name: String,
    /// "lista", "imprimiendo" or "parada", if known.
    pub state: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Printers {
    pub list: Vec<Printer>,
    pub default: Option<String>,
    /// Why there are none, if CUPS is the reason.
    pub failure: Option<String>,
}

/// Where the paper comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Tray {
    /// For the system.
    pub id: String,
    /// For the user, as the printer names it.
    pub name: String,
}
/// Why a job the program draws by itself did not come out.
#[derive(Debug, PartialEq)]
#[cfg_attr(not(any(windows, clip_check)), allow(dead_code))]
pub enum Failure {
    /// Nothing was printed: there is still the PDF viewer.
    Before(String),
    /// It was cancelled or cut short with pages already on their way.
    Midway(String),
}

/// Where to look for `lp`, `lpstat` and `lpoptions`. Tests put fake ones first.
#[derive(Clone, Debug, Default)]
pub struct Programs {
    pub path: Option<OsString>,
    /// Whether a job the printer does not take opens in the PDF viewer; by default, not on Linux,
    /// where the viewer would send it to the same CUPS.
    pub viewer: Option<bool>,
}
impl Programs {
    pub fn falls_back(&self) -> bool {
        self.viewer.unwrap_or(cfg!(any(windows, target_os = "macos")))
    }
    fn order(&self, prog: &str) -> Command {
        let mut c = Command::new(prog);
        // English messages: parsed the same whatever the locale.
        c.env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(p) = &self.path {
            c.env("PATH", p);
        }
        c
    }
    /// Without a window only the programs of the tests are run, never those of the system.
    pub fn allowed(&self) -> bool {
        self.path.is_some() || crate::outside::is_open()
    }
    /// Output of a command, or why it failed. Waits at most `WAIT`.
    fn run(&self, prog: &str, args: &[OsString]) -> Result<String, String> {
        if !self.allowed() {
            return Err("CUPS no está instalado".into());
        }
        let mut h = self.order(prog).args(args).spawn().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "CUPS no está instalado".to_string(),
            _ => format!("no se puede ejecutar {prog}: {e}"),
        })?;
        let begin = Instant::now();
        loop {
            match h.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if begin.elapsed() < WAIT => std::thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = h.kill();
                    let _ = h.wait();
                    return Err("CUPS no contesta".into());
                }
            }
        }
        let o = h.wait_with_output().map_err(|e| e.to_string())?;
        let outside = String::from_utf8_lossy(&o.stdout).into_owned();
        if o.status.success() {
            return Ok(outside);
        }
        let e = String::from_utf8_lossy(&o.stderr);
        let e = e.lines().find(|l| !l.trim().is_empty()).unwrap_or("error desconocido").trim();
        Err(e.strip_prefix(&format!("{prog}: ")).unwrap_or(e).chars().take(200).collect())
    }

    pub fn printers(&self) -> Printers {
        if let Some(p) = self.allowed().then(crate::platform::own_printers).flatten() {
            return p;
        }
        let a = |s: &str| vec![OsString::from(s)];
        let names = match self.run("lpstat", &a("-e")) {
            Ok(s) => s,
            Err(e) => return Printers { failure: Some(e), ..Default::default() },
        };
        let mut list: Vec<Printer> = names.lines().map(str::trim).filter(|l| !l.is_empty()).take(200).map(|n| Printer { name: n.into(), state: None }).collect();
        let default = self.run("lpstat", &a("-d")).ok().and_then(|s| s.lines().find_map(|l| l.split_once("destination:").map(|x| x.1.trim().to_string()))).filter(|n| list.iter().any(|i| &i.name == n));
        // State of all of them at once.
        if let Ok(s) = self.run("lpstat", &a("-p")) {
            for l in s.lines() {
                let Some(r) = l.strip_prefix("printer ") else { continue };
                let Some((n, rest)) = r.split_once(' ') else { continue };
                let e = if rest.starts_with("disabled") {
                    "parada"
                } else if rest.contains("printing") {
                    "imprimiendo"
                } else {
                    "lista"
                };
                if let Some(i) = list.iter_mut().find(|i| i.name == n) {
                    i.state = Some(e.into());
                }
            }
        }
        if let Some(i) = default.as_ref().and_then(|p| list.iter().position(|x| &x.name == p)) {
            let p = list.remove(i);
            list.insert(0, p);
        }
        Printers { list, default, failure: None }
    }

    /// The trays of a printer; none if it has only one or does not say.
    pub fn trays(&self, printer: &str) -> Vec<Tray> {
        let v = self.allowed().then(|| crate::platform::own_trays(printer)).flatten().unwrap_or_else(|| {
            let a: Vec<OsString> = ["-p", printer, "-l"].map(OsString::from).into();
            // «InputSlot/Media Source: *Auto Tray1 Tray2»: the star is on the one in use.
            let s = self.run("lpoptions", &a).unwrap_or_default();
            let line = s.lines().find(|l| l.starts_with("InputSlot/") || l.starts_with("InputSlot:")).and_then(|l| l.split_once(':'));
            line.map_or("", |l| l.1).split_whitespace().take(64).map(|t| t.trim_start_matches('*')).map(|t| Tray { id: t.into(), name: t.into() }).collect()
        });
        // Letting it choose is always there, as the first option.
        let v: Vec<Tray> = v.into_iter().filter(|t| !matches!(t.id.to_ascii_lowercase().as_str(), "" | "auto" | "automatic" | "autoselect")).collect();
        if v.len() > 1 { v } else { vec![] }
    }

    /// Sends the PDF. Returns the job id CUPS gives.
    pub fn send(&self, e: &Submission, pdf: &Path) -> Result<String, String> {
        let mut args: Vec<OsString> = e.arguments().into_iter().map(OsString::from).collect();
        args.push("--".into());
        args.push(pdf.into());
        let s = self.run("lp", &args)?;
        // "request id is Impresora-12 (1 file(s))"
        Ok(s.split_whitespace().skip_while(|w| *w != "is").nth(1).unwrap_or("").to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Sides {
    #[default]
    OneCell,
    /// Flipped on the long edge (books) or the short edge (notepads).
    LongEdge,
    ShortEdge,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Paper {
    #[default]
    A4,
    Letter,
    Legal,
    A3,
    A5,
    B5,
}
impl Paper {
    pub const ALL: [Paper; 6] = [Paper::A4, Paper::Letter, Paper::Legal, Paper::A3, Paper::A5, Paper::B5];
    pub fn name(self) -> &'static str {
        match self {
            Paper::A4 => "A4",
            Paper::Letter => "Carta",
            Paper::Legal => "Legal",
            Paper::A3 => "A3",
            Paper::A5 => "A5",
            Paper::B5 => "B5",
        }
    }
    fn cups(self) -> &'static str {
        match self {
            Paper::Letter => "Letter",
            Paper::Legal => "Legal",
            // The ISO one: plain B5 is the Japanese one for some printers.
            Paper::B5 => "iso_b5_176x250mm",
            p => p.name(),
        }
    }
    /// Portrait, in points.
    pub fn sizes(self) -> (f32, f32) {
        match self {
            Paper::A4 => (595.3, 841.9),
            Paper::Letter => (612., 792.),
            Paper::Legal => (612., 1008.),
            Paper::A3 => (841.9, 1190.6),
            Paper::A5 => (419.5, 595.3),
            Paper::B5 => (498.9, 708.7),
        }
    }
    /// The one that best fits a page, in either orientation.
    pub fn from_size(width: f32, height: f32) -> Paper {
        let (a, b) = (width.min(height), width.max(height));
        Paper::ALL.into_iter().find(|p| (p.sizes().0 - a).abs() < 6. && (p.sizes().1 - b).abs() < 6.).unwrap_or_default()
    }
}

/// A job for `lp`.
#[derive(Clone, Debug, PartialEq)]
pub struct Submission {
    pub printer: String,
    pub copies: u32,
    pub interleaved: bool,
    pub faces: Sides,
    pub paper: Paper,
    /// Id of the tray, if one was chosen.
    pub tray: Option<String>,
    /// The pages already come in greys: this keeps the printer from mixing them with colours.
    pub grey: bool,
    pub title: String,
}
impl Submission {
    pub fn arguments(&self) -> Vec<String> {
        let mut v = vec!["-d".into(), self.printer.clone(), "-n".into(), self.copies.clamp(1, 999).to_string(), "-t".into(), self.title.chars().filter(|c| !c.is_control()).take(120).collect()];
        let mut o = |s: String| v.extend(["-o".to_string(), s]);
        if self.copies > 1 {
            o(format!("collate={}", self.interleaved));
        }
        o(format!("sides={}", match self.faces {
            Sides::OneCell => "one-sided",
            Sides::LongEdge => "two-sided-long-edge",
            Sides::ShortEdge => "two-sided-short-edge",
        }));
        o(format!("media={}", self.paper.cups()));
        if let Some(t) = &self.tray {
            o(format!("InputSlot={t}"));
        }
        if self.grey {
            o("print-color-mode=monochrome".into());
        }
        v
    }
}

// Fake `lp` and `lpstat` are shell scripts.
#[cfg(all(test, unix))]
pub(super) mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    /// Fake `lp` and `lpstat` that log what they get in `pedidos.txt`. Nothing ever reaches a printer.
    pub fn fake_programs(name: &str, printers: &str, default: &str) -> (PathBuf, Programs) {
        let d = testdir::shared_file(&format!("cups-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let reg = d.join("pedidos.txt");
        let lpstat = format!(
            "#!/bin/sh\necho \"lpstat $*\" >> '{r}'\ncase \"$1\" in\n -e) printf '{printers}' ;;\n -d) {default_mark} ;;\n -p) printf 'printer Laser is idle.  enabled since hoy\\nprinter Vieja disabled since ayer -\\n\\treason unknown\\n' ;;\nesac\n",
            r = reg.display(),
            default_mark = if default.is_empty() { "echo 'no system default destination'".to_string() } else { format!("echo 'system default destination: {default}'") }
        );
        let lp = format!("#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\" >> '{r}'; done\nf=\"$(eval echo \\${{$#}})\"\necho \"bytes $(wc -c < \"$f\" | tr -d ' ')\" >> '{r}'\ncp \"$f\" '{d}/ultimo.pdf'\necho 'request id is Laser-42 (1 file(s))'\n", r = reg.display(), d = d.display());
        let lpoptions = "#!/bin/sh\n[ \"$2\" = Laser ] && printf 'PageSize/Media Size: *A4 Letter\\nInputSlot/Media Source: *Auto Upper Manual\\nDuplex/2-Sided: *None\\n'\nexit 0\n".to_string();
        for (n, s) in [("lpstat", lpstat), ("lp", lp), ("lpoptions", lpoptions)] {
            let p = d.join(n);
            std::fs::write(&p, s).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = std::env::join_paths(std::iter::once(d.clone()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()))).unwrap();
        (d, Programs { path: Some(path), viewer: None })
    }

    #[test]
    fn list_with_state_and_default_first() {
        let (d, p) = fake_programs("lista", "Vieja\\nLaser\\n", "Laser");
        let i = p.printers();
        assert_eq!(i.default.as_deref(), Some("Laser"));
        assert_eq!(i.list, [Printer { name: "Laser".into(), state: Some("lista".into()) }, Printer { name: "Vieja".into(), state: Some("parada".into()) }]);
        let (d2, p) = fake_programs("vacia", "", "");
        assert_eq!(p.printers(), Printers::default());
        // Without CUPS there is not even lpstat.
        let sin = Programs { path: Some(d.join("nada").into()), viewer: None };
        assert_eq!(sin.printers().failure.as_deref(), Some("CUPS no está instalado"));
        let _ = [d, d2].map(std::fs::remove_dir_all);
    }

    #[test]
    fn trays_of_a_printer() {
        let (d, p) = fake_programs("bandejas", "Laser\\nVieja\\n", "Laser");
        let v = p.trays("Laser");
        assert_eq!(v.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["Upper", "Manual"]);
        assert!(p.trays("Vieja").is_empty());
        assert!(Programs { path: Some(d.join("nada").into()), viewer: None }.trays("Laser").is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn lp_options() {
        let (d, p) = fake_programs("envio", "Laser\\n", "Laser");
        let pdf = d.join("doc.pdf");
        std::fs::write(&pdf, b"%PDF-1.7 prueba").unwrap();
        let e = Submission { printer: "Laser".into(), copies: 3, interleaved: false, faces: Sides::ShortEdge, paper: Paper::Letter, tray: Some("Upper".into()), grey: true, title: "Informe\n.docx".into() };
        assert_eq!(p.send(&e, &pdf).unwrap(), "Laser-42");
        let r = std::fs::read_to_string(d.join("pedidos.txt")).unwrap();
        let v: Vec<&str> = r.lines().collect();
        assert_eq!(
            v,
            ["-d", "Laser", "-n", "3", "-t", "Informe.docx", "-o", "collate=false", "-o", "sides=two-sided-short-edge", "-o", "media=Letter", "-o", "InputSlot=Upper", "-o", "print-color-mode=monochrome", "--", pdf.to_str().unwrap(), "bytes 15"]
        );
        // One copy, one side: just the essentials.
        let e = Submission { copies: 1, faces: Sides::OneCell, paper: Paper::A4, tray: None, grey: false, ..e };
        assert_eq!(e.arguments(), ["-d", "Laser", "-n", "1", "-t", "Informe.docx", "-o", "sides=one-sided", "-o", "media=A4"]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn page_paper() {
        assert_eq!([Paper::from_size(595., 842.), Paper::from_size(792., 612.), Paper::from_size(720., 405.)], [Paper::A4, Paper::Letter, Paper::A4]);
    }
}
