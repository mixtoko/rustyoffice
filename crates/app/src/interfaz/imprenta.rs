//! CUPS printers: list them (`lpstat`) and send them a PDF (`lp`). No root, no libraries.
//! Everything that runs those programs lives in `Programas`, so other systems can replace it.
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// If CUPS takes longer than this, it is treated as unavailable.
const ESPERA: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq)]
pub struct Impresora {
    pub nombre: String,
    /// "lista", "imprimiendo" or "parada", if known.
    pub estado: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Impresoras {
    pub lista: Vec<Impresora>,
    pub predeterminada: Option<String>,
    /// Why there are none, if CUPS is the reason.
    pub fallo: Option<String>,
}

/// Whether this system prints through CUPS (`lp`, `lpstat`). Elsewhere (Windows) the dialog
/// offers only to open the PDF in the system viewer, which prints it.
pub fn hay_cups() -> bool {
    cfg!(unix)
}

/// Where to look for `lp` and `lpstat`. Tests put fake ones first.
#[derive(Clone, Debug, Default)]
pub struct Programas {
    pub path: Option<OsString>,
}
impl Programas {
    fn orden(&self, prog: &str) -> Command {
        let mut c = Command::new(prog);
        // English messages: parsed the same whatever the locale.
        c.env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(p) = &self.path {
            c.env("PATH", p);
        }
        c
    }
    /// Output of a command, or why it failed. Waits at most `ESPERA`.
    fn ejecutar(&self, prog: &str, args: &[OsString]) -> Result<String, String> {
        let mut h = self.orden(prog).args(args).spawn().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "CUPS no está instalado".to_string(),
            _ => format!("no se puede ejecutar {prog}: {e}"),
        })?;
        let ini = Instant::now();
        loop {
            match h.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if ini.elapsed() < ESPERA => std::thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = h.kill();
                    let _ = h.wait();
                    return Err("CUPS no contesta".into());
                }
            }
        }
        let o = h.wait_with_output().map_err(|e| e.to_string())?;
        let fuera = String::from_utf8_lossy(&o.stdout).into_owned();
        if o.status.success() {
            return Ok(fuera);
        }
        let e = String::from_utf8_lossy(&o.stderr);
        let e = e.lines().find(|l| !l.trim().is_empty()).unwrap_or("error desconocido").trim();
        Err(e.strip_prefix(&format!("{prog}: ")).unwrap_or(e).chars().take(200).collect())
    }

    pub fn impresoras(&self) -> Impresoras {
        if !hay_cups() {
            return Impresoras { fallo: Some("este sistema no imprime con CUPS".into()), ..Default::default() };
        }
        let a = |s: &str| vec![OsString::from(s)];
        let nombres = match self.ejecutar("lpstat", &a("-e")) {
            Ok(s) => s,
            Err(e) => return Impresoras { fallo: Some(e), ..Default::default() },
        };
        let mut lista: Vec<Impresora> = nombres.lines().map(str::trim).filter(|l| !l.is_empty()).take(200).map(|n| Impresora { nombre: n.into(), estado: None }).collect();
        let predeterminada = self.ejecutar("lpstat", &a("-d")).ok().and_then(|s| s.lines().find_map(|l| l.split_once("destination:").map(|x| x.1.trim().to_string()))).filter(|n| lista.iter().any(|i| &i.nombre == n));
        // State of all of them at once.
        if let Ok(s) = self.ejecutar("lpstat", &a("-p")) {
            for l in s.lines() {
                let Some(r) = l.strip_prefix("printer ") else { continue };
                let Some((n, resto)) = r.split_once(' ') else { continue };
                let e = if resto.starts_with("disabled") {
                    "parada"
                } else if resto.contains("printing") {
                    "imprimiendo"
                } else {
                    "lista"
                };
                if let Some(i) = lista.iter_mut().find(|i| i.nombre == n) {
                    i.estado = Some(e.into());
                }
            }
        }
        if let Some(i) = predeterminada.as_ref().and_then(|p| lista.iter().position(|x| &x.nombre == p)) {
            let p = lista.remove(i);
            lista.insert(0, p);
        }
        Impresoras { lista, predeterminada, fallo: None }
    }

    /// Sends the PDF. Returns the job id CUPS gives.
    pub fn enviar(&self, e: &Envio, pdf: &Path) -> Result<String, String> {
        if !hay_cups() {
            return Err("este sistema no imprime con CUPS".into());
        }
        let mut args: Vec<OsString> = e.argumentos().into_iter().map(OsString::from).collect();
        args.push("--".into());
        args.push(pdf.into());
        let s = self.ejecutar("lp", &args)?;
        // "request id is Impresora-12 (1 file(s))"
        Ok(s.split_whitespace().skip_while(|w| *w != "is").nth(1).unwrap_or("").to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Caras {
    #[default]
    Una,
    /// Flipped on the long edge (books) or the short edge (notepads).
    Largo,
    Corto,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Papel {
    #[default]
    A4,
    Carta,
    Legal,
    A3,
    A5,
}
impl Papel {
    pub const TODOS: [Papel; 5] = [Papel::A4, Papel::Carta, Papel::Legal, Papel::A3, Papel::A5];
    pub fn nombre(self) -> &'static str {
        match self {
            Papel::A4 => "A4",
            Papel::Carta => "Carta",
            Papel::Legal => "Legal",
            Papel::A3 => "A3",
            Papel::A5 => "A5",
        }
    }
    fn cups(self) -> &'static str {
        match self {
            Papel::Carta => "Letter",
            Papel::Legal => "Legal",
            p => p.nombre(),
        }
    }
    /// Portrait, in points.
    pub fn medidas(self) -> (f32, f32) {
        match self {
            Papel::A4 => (595.3, 841.9),
            Papel::Carta => (612., 792.),
            Papel::Legal => (612., 1008.),
            Papel::A3 => (841.9, 1190.6),
            Papel::A5 => (419.5, 595.3),
        }
    }
    /// The one that best fits a page, in either orientation.
    pub fn de(ancho: f32, alto: f32) -> Papel {
        let (a, b) = (ancho.min(alto), ancho.max(alto));
        Papel::TODOS.into_iter().find(|p| (p.medidas().0 - a).abs() < 6. && (p.medidas().1 - b).abs() < 6.).unwrap_or_default()
    }
}

/// A job for `lp`.
#[derive(Clone, Debug, PartialEq)]
pub struct Envio {
    pub impresora: String,
    pub copias: u32,
    pub intercaladas: bool,
    pub caras: Caras,
    /// Only when asked for the opposite of the pages' own orientation.
    pub apaisado: Option<bool>,
    pub papel: Papel,
    pub por_hoja: u8,
    pub titulo: String,
}
impl Envio {
    pub fn argumentos(&self) -> Vec<String> {
        let mut v = vec!["-d".into(), self.impresora.clone(), "-n".into(), self.copias.clamp(1, 999).to_string(), "-t".into(), self.titulo.chars().filter(|c| !c.is_control()).take(120).collect()];
        let mut o = |s: String| v.extend(["-o".to_string(), s]);
        if self.copias > 1 {
            o(format!("collate={}", self.intercaladas));
        }
        o(format!("sides={}", match self.caras {
            Caras::Una => "one-sided",
            Caras::Largo => "two-sided-long-edge",
            Caras::Corto => "two-sided-short-edge",
        }));
        o(format!("media={}", self.papel.cups()));
        if let Some(a) = self.apaisado {
            o(format!("orientation-requested={}", if a { 4 } else { 3 }));
        }
        if self.por_hoja > 1 {
            o(format!("number-up={}", self.por_hoja));
        }
        v
    }
}

// Fake `lp` and `lpstat` are shell scripts.
#[cfg(all(test, unix))]
pub(super) mod pruebas {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    /// Fake `lp` and `lpstat` that log what they get in `pedidos.txt`. Nothing ever reaches a printer.
    pub fn falsos(nombre: &str, impresoras: &str, predeterminada: &str) -> (PathBuf, Programas) {
        let d = std::env::temp_dir().join(format!("oficina-cups-{}-{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let reg = d.join("pedidos.txt");
        let lpstat = format!(
            "#!/bin/sh\necho \"lpstat $*\" >> '{r}'\ncase \"$1\" in\n -e) printf '{impresoras}' ;;\n -d) {pred} ;;\n -p) printf 'printer Laser is idle.  enabled since hoy\\nprinter Vieja disabled since ayer -\\n\\treason unknown\\n' ;;\nesac\n",
            r = reg.display(),
            pred = if predeterminada.is_empty() { "echo 'no system default destination'".to_string() } else { format!("echo 'system default destination: {predeterminada}'") }
        );
        let lp = format!("#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\" >> '{r}'; done\nf=\"$(eval echo \\${{$#}})\"\necho \"bytes $(wc -c < \"$f\" | tr -d ' ')\" >> '{r}'\ncp \"$f\" '{d}/ultimo.pdf'\necho 'request id is Laser-42 (1 file(s))'\n", r = reg.display(), d = d.display());
        for (n, s) in [("lpstat", lpstat), ("lp", lp)] {
            let p = d.join(n);
            std::fs::write(&p, s).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = std::env::join_paths(std::iter::once(d.clone()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()))).unwrap();
        (d, Programas { path: Some(path) })
    }

    #[test]
    fn lista_con_estado_y_predeterminada_primero() {
        let (d, p) = falsos("lista", "Vieja\\nLaser\\n", "Laser");
        let i = p.impresoras();
        assert_eq!(i.predeterminada.as_deref(), Some("Laser"));
        assert_eq!(i.lista, [Impresora { nombre: "Laser".into(), estado: Some("lista".into()) }, Impresora { nombre: "Vieja".into(), estado: Some("parada".into()) }]);
        let (d2, p) = falsos("vacia", "", "");
        assert_eq!(p.impresoras(), Impresoras::default());
        // Without CUPS there is not even lpstat.
        let sin = Programas { path: Some(d.join("nada").into()) };
        assert_eq!(sin.impresoras().fallo.as_deref(), Some("CUPS no está instalado"));
        let _ = [d, d2].map(std::fs::remove_dir_all);
    }

    #[test]
    fn opciones_de_lp() {
        let (d, p) = falsos("envio", "Laser\\n", "Laser");
        let pdf = d.join("doc.pdf");
        std::fs::write(&pdf, b"%PDF-1.7 prueba").unwrap();
        let e = Envio { impresora: "Laser".into(), copias: 3, intercaladas: false, caras: Caras::Corto, apaisado: Some(true), papel: Papel::Carta, por_hoja: 4, titulo: "Informe\n.docx".into() };
        assert_eq!(p.enviar(&e, &pdf).unwrap(), "Laser-42");
        let r = std::fs::read_to_string(d.join("pedidos.txt")).unwrap();
        let v: Vec<&str> = r.lines().collect();
        assert_eq!(
            v,
            ["-d", "Laser", "-n", "3", "-t", "Informe.docx", "-o", "collate=false", "-o", "sides=two-sided-short-edge", "-o", "media=Letter", "-o", "orientation-requested=4", "-o", "number-up=4", "--", pdf.to_str().unwrap(), "bytes 15"]
        );
        // One copy, one side: just the essentials.
        let e = Envio { copias: 1, caras: Caras::Una, apaisado: None, papel: Papel::A4, por_hoja: 1, ..e };
        assert_eq!(e.argumentos(), ["-d", "Laser", "-n", "1", "-t", "Informe.docx", "-o", "sides=one-sided", "-o", "media=A4"]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn papel_de_la_pagina() {
        assert_eq!([Papel::de(595., 842.), Papel::de(792., 612.), Papel::de(720., 405.)], [Papel::A4, Papel::Carta, Papel::A4]);
    }
}
