//! When a file does not open: what happens with it, said without the words of the trade, and the buttons with what can be
//! done. All of it is worked out only after failing, in the thread that was reading: a file that opens pays nothing.
use super::*;
use crate::misnamed::{self, Is};

/// What is said of a file that could not be opened, and what there is to do.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Trouble {
    pub text: String,
    /// Something of it can be read: it has been tried.
    pub salvage: bool,
    pub libreoffice: bool,
    /// Its folder is there.
    pub folder: bool,
    /// The document that this file only accompanies.
    pub beside: Option<PathBuf>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    Salvage,
    Folder,
    Beside,
}

/// Files of a folder that are looked at to find the document of one of these: `~$forme.docx` is of `informe.docx`.
const MOST_BESIDE: usize = 5000;

/// Kinds of file that are not opened: how they are called, how they begin, what is said of them, and whether LibreOffice does open them.
struct Known {
    extensions: &'static [&'static str],
    begins: &'static [(usize, &'static [u8])],
    text: &'static str,
    libreoffice: bool,
}
const fn known(extensions: &'static [&'static str], begins: &'static [(usize, &'static [u8])], text: &'static str, libreoffice: bool) -> Known {
    Known { extensions, begins, text, libreoffice }
}
const KNOWN: &[Known] = &[
    known(&["pages"], &[], "Es un documento de Pages, de Apple, que RustyOffice no abre. En Pages, expórtalo a Word o a PDF.", true),
    known(&["numbers"], &[], "Es una hoja de cálculo de Numbers, de Apple, que RustyOffice no abre. En Numbers, expórtala a Excel.", true),
    known(&["key"], &[], "Es una presentación de Keynote, de Apple, que RustyOffice no abre. En Keynote, expórtala a PowerPoint.", true),
    known(&["one", "onepkg", "onetoc2"], &[(0, b"\xe4\x52\x5c\x7b\x8c\xd8\xa7\x4d")], "Son notas de OneNote, que RustyOffice no abre. En OneNote, expórtalas a Word o a PDF.", false),
    known(&["pub"], &[], "Es una publicación de Publisher, que RustyOffice no abre. En Publisher, guárdala como PDF.", true),
    known(&["mdb", "accdb"], &[(4, b"Standard Jet DB"), (4, b"Standard ACE DB")], "Es una base de datos de Access, que RustyOffice no abre. En Access, exporta a Excel las tablas que necesites.", false),
    known(&["wpd"], &[(0, b"\xffWPC")], "Es un documento de WordPerfect, que RustyOffice no abre. Pide que lo guarden como DOCX o RTF.", true),
    known(&["wps", "wks", "wdb"], &[], "Es un documento de Microsoft Works, que RustyOffice no abre. Pide que lo guarden como DOCX, XLSX o RTF.", true),
    known(&["vsd", "vsdx", "vsdm", "vdx"], &[], "Es un diagrama de Visio, que RustyOffice no abre. En Visio, guárdalo como PDF o SVG.", true),
    known(&["mpp"], &[], "Es un proyecto de Microsoft Project, que RustyOffice no abre. En Project, expórtalo a Excel o a PDF.", false),
    known(&["msg", "pst", "ost"], &[], "Es correo de Outlook, que RustyOffice no abre. Ábrelo con Outlook y guarda aparte lo que lleve adjunto.", false),
    known(&["gdoc", "gsheet", "gslides"], &[], "Es solo un enlace a un documento de Google, sin el documento dentro. Ábrelo en el navegador y descárgalo como Word, Excel o PowerPoint.", false),
    known(&["epub", "mobi", "azw", "azw3"], &[(30, b"mimetypeapplication/epub+zip")], "Es un libro electrónico, que RustyOffice no abre. Ábrelo con un lector de libros.", false),
    known(&["dwg", "dxf"], &[(0, b"AC10")], "Es un plano de CAD, que RustyOffice no abre. Pide que lo guarden como PDF o SVG.", false),
    known(&["heic", "heif", "avif", "psd", "xcf"], &[(4, b"ftyphei"), (4, b"ftypmif1"), (4, b"ftypavif"), (0, b"8BPS")], "Es una imagen de un tipo que RustyOffice no abre. Guárdala como PNG o JPEG desde otro programa.", false),
    known(
        &["zip", "rar", "7z", "gz", "tgz", "tar", "bz2", "xz", "zst"],
        &[(0, b"Rar!"), (0, b"7z\xbc\xaf\x27\x1c"), (0, b"\x1f\x8b"), (0, b"BZh"), (0, b"\xfd7zXZ"), (0, b"\x28\xb5\x2f\xfd")],
        COMPRESSED,
        false,
    ),
    known(
        &["mp4", "m4a", "m4v", "mov", "mkv", "webm", "avi", "mp3", "wav", "ogg", "flac", "wmv"],
        &[(4, b"ftyp"), (0, b"ID3"), (0, b"OggS"), (0, b"fLaC"), (0, b"\x1a\x45\xdf\xa3"), (8, b"WAVE"), (8, b"AVI ")],
        "Es un vídeo o un sonido, no un documento. Ábrelo con un reproductor.",
        false,
    ),
    known(&["exe", "msi", "dll", "deb", "rpm", "dmg", "apk", "appimage"], &[(0, b"MZ"), (0, b"\x7fELF")], "Es un programa, no un documento.", false),
];
const COMPRESSED: &str = "Es un archivo comprimido, no un documento. Descomprímelo y abre lo que lleve dentro.";
/// By its name, one of those that are not opened, whatever it has.
pub(crate) fn is_known(extension: &str) -> bool {
    KNOWN.iter().any(|k| k.extensions.contains(&extension))
}

/// What a file opened as something else says in its tab.
pub(super) fn other_kind(p: &Path, e: &str) -> String {
    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if e == "html" {
        return trf!("«{}» es una página web. Si la has descargado, puede ser un aviso de la web y no el archivo que querías", name);
    }
    trf!("«{}» es en realidad {}, y así se ha abierto. Para guardar cambios, elige otro nombre", name, crate::lang::tr(misnamed::said(e)))
}

/// Why the file could not be opened. `e`: what whoever was reading it said, nothing if it is of a kind that is not read here.
pub(super) fn of(p: &Path, e: &str) -> Trouble {
    let folder = p.parent().is_some_and(|d| !d.as_os_str().is_empty() && d.is_dir() && !(cfg!(target_os = "macos") && is_bundle(d)));
    let say = |text: &str| Trouble { text: text.into(), folder, ..Default::default() };
    let m = match std::fs::metadata(p) {
        Ok(m) => m,
        Err(x) => {
            return match x.kind() {
                std::io::ErrorKind::NotFound if folder => say("El archivo ya no está en su sitio. Puede que lo hayan borrado, movido o cambiado de nombre."),
                std::io::ErrorKind::NotFound => say("La carpeta de este archivo ya no está. Si es de un disco externo o de la red, comprueba que esté conectado."),
                std::io::ErrorKind::PermissionDenied => say(FORBIDDEN),
                _ => Trouble { text: trf!("No se puede leer el archivo: {}", x), folder, ..Default::default() },
            }
        }
    };
    if m.is_dir() {
        return say("Es una carpeta, no un archivo. Ábrela y elige dentro el documento.");
    }
    if !m.is_file() {
        return say("No es un archivo que se pueda abrir.");
    }
    if misnamed::is_mark(p) {
        let beside = document_of(p);
        let text = match &beside {
            Some(d) => trf!("Este archivo solo indica que alguien tiene abierto «{}»: no lleva el documento dentro.", d.file_name().unwrap_or_default().to_string_lossy()),
            None => "Este archivo solo indica que alguien tiene abierto un documento: no lo lleva dentro. Abre el documento, que está o estaba en la misma carpeta.".into(),
        };
        return Trouble { text, folder, beside, ..Default::default() };
    }
    if m.len() == 0 {
        return say("El archivo está vacío: no tiene nada dentro. Si lo has copiado o descargado, prueba a hacerlo otra vez.");
    }
    let b = match read_head(p) {
        Ok(b) => b,
        Err(x) if x.kind() == std::io::ErrorKind::PermissionDenied => return say(FORBIDDEN),
        Err(x) => return Trouble { text: trf!("No se puede leer el archivo: {}", x), folder, ..Default::default() },
    };
    let installed = || libreoffice::program().is_some();
    let ext = crate::formats::extension(p);
    if let Some(k) = KNOWN.iter().find(|k| k.extensions.contains(&ext.as_str()) || k.begins.iter().any(|(at, x)| b.get(*at..).is_some_and(|b| b.starts_with(x)))) {
        return Trouble { libreoffice: k.libreoffice && installed(), ..say(k.text) };
    }
    if b.iter().all(|x| *x == 0) {
        return say("El archivo está dañado: dentro solo hay ceros. Suele pasar cuando se interrumpe una copia. Vuelve a copiarlo del original.");
    }
    let is = misnamed::is(&b);
    if m.len() > crate::formats::MOST_SALVAGED || e.contains(TOO_LARGE) {
        return Trouble { text: trf!("El archivo ocupa {} y es demasiado grande para abrirlo aquí. Si puedes, divídelo en varios.", size(m.len())), folder, libreoffice: is != Is::Other && installed(), ..Default::default() };
    }
    if is == Is::Zip {
        return zip(p, &b, folder);
    }
    // Of what is damaged, only its programmers care where.
    if let Some(e) = crate::formats::foreign(e).filter(|e| !e.contains("dañado")) {
        // Known, and something in it could not be read.
        return Trouble { text: trf!("No se ha podido leer: {}", crate::lang::message(&e)), folder, libreoffice: installed(), ..Default::default() };
    }
    match is {
        Is::Compound => Trouble { libreoffice: installed(), ..say("Es de un programa de Microsoft que RustyOffice no abre, o está dañado. Pide que lo guarden como DOCX, XLSX, PPTX o PDF.") },
        Is::Pdf | Is::Rtf | Is::Picture(_) => Trouble { libreoffice: is != Is::Rtf && installed(), ..say(DAMAGED) },
        // Of the readable ones, those that got here are not badly named: they have something wrong.
        _ if e == "El archivo tiene algo que RustyOffice no sabe leer." || e.is_empty() => Trouble { libreoffice: installed(), ..say("El archivo tiene algo que RustyOffice no sabe leer.") },
        _ => say("No se reconoce lo que tiene dentro: o está dañado, o es de otro programa. Si lo has descargado o te lo han enviado, consíguelo otra vez."),
    }
}
/// What those that read say of one that is.
const TOO_LARGE: &str = "demasiado grande";
const FORBIDDEN: &str = "No tienes permiso para leer este archivo. Pídeselo a su dueño, o cámbialo en las propiedades del archivo si es tuyo.";
const DAMAGED: &str = "El archivo está dañado y no se puede leer. Busca una copia anterior, o consíguelo otra vez.";

/// One that is a ZIP, as the documents of today are.
fn zip(p: &Path, begin: &[u8], folder: bool) -> Trouble {
    let say = |text: &str| Trouble { text: text.into(), folder, ..Default::default() };
    // Without its end it was salvaged on opening it, if there was anything.
    let Ok(mut q) = ooxml::Package::open(p) else {
        return say("El archivo está cortado: le falta el final, y lo que hay no basta para enseñar nada. Vuelve a descargarlo o a copiarlo.");
    };
    const PARTS: [&[u8]; 5] = [b"word/document", b"xl/workbook", b"ppt/presentation", b"[Content_Types].xml", b"mimetypeapplication/vnd.oasis"];
    let office = ["[Content_Types].xml", "word/document.xml", "xl/workbook.xml", "ppt/presentation.xml", "content.xml"].iter().any(|x| q.exists(x));
    if !office && !PARTS.iter().any(|x| memchr::memmem::find(begin, x).is_some()) {
        return say(COMPRESSED);
    }
    if q.head("[Content_Types].xml", 1 << 20).is_ok_and(|t| memchr::memmem::find(&t, b"ms-visio").is_some()) {
        return Trouble { libreoffice: libreoffice::program().is_some(), ..say("Es un diagrama de Visio, que RustyOffice no abre. En Visio, guárdalo como PDF o SVG.") };
    }
    drop(q);
    let salvage = can_be_salvaged(p);
    let text = if salvage { "El archivo está dañado, pero se puede leer una parte. Recupérala y guárdala con otro nombre: el original no se cambia." } else { DAMAGED };
    Trouble { salvage, libreoffice: libreoffice::program().is_some(), ..say(text) }
}
/// Whether reading what is left of the file gives something: it is read, so that the button is not there for nothing.
fn can_be_salvaged(p: &Path) -> bool {
    if !std::fs::read(p).ok().and_then(|b| ooxml::salvage::salvage(&b)).is_some_and(has_something) {
        return false;
    }
    crate::formats::salvage(p, true);
    let nobody: EventSender = Arc::new(|_| ());
    let r = catch_unwind(AssertUnwindSafe(|| read(0, p, (false, true), &nobody, &AtomicBool::new(false))));
    crate::formats::salvage(p, false);
    matches!(r, Ok(Ok(Some(_))))
}
/// Whether there is any text or picture in what was salvaged: an empty page is not worth recovering.
fn has_something(b: Vec<u8>) -> bool {
    let Ok(mut q) = ooxml::Package::from_bytes(b) else { return false };
    let names: Vec<String> = q.names().filter(|n| matches!(*n, "word/document.xml" | "content.xml") || (n.ends_with(".xml") && (n.starts_with("xl/worksheets/sheet") || n.starts_with("ppt/slides/slide")))).map(String::from).collect();
    names.iter().any(|n| {
        let Ok(x) = q.part(n) else { return false };
        // What an ODF has before its body are styles.
        let x = &x[memchr::memmem::find(&x, b"<office:body").unwrap_or(0)..];
        // The text of a tag goes until the next one.
        let text = x.split(|c| *c == b'>').skip(1).any(|s| s.split(|c| *c == b'<').next().is_some_and(|s| !s.trim_ascii().is_empty()));
        text || [&b"<w:drawing"[..], b"<w:pict", b"<p:pic", b"<draw:image"].iter().any(|t| memchr::memmem::find(x, t).is_some())
    })
}
/// A folder of a Mac that is a program or something else of one: opening it would run it.
pub(super) fn is_bundle(d: &Path) -> bool {
    d.extension().is_some()
}
fn read_head(p: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut b = vec![];
    std::fs::File::open(p)?.take(misnamed::HEAD).read_to_end(&mut b)?;
    Ok(b)
}
fn size(b: u64) -> String {
    let gb = b as f64 / (1u64 << 30) as f64;
    if gb >= 1. { format!("{gb:.1} GB").replace('.', &ooxml::regional::current().decimal.to_string()) } else { format!("{} MB", b.div_ceil(1 << 20)) }
}
/// The document that one of the marks of `misnamed::is_mark` is of, if it is there.
fn document_of(p: &Path) -> Option<PathBuf> {
    let name = p.file_name()?.to_str()?;
    if let Some(n) = name.strip_prefix(".~lock.").and_then(|n| n.strip_suffix('#')) {
        return Some(p.with_file_name(n)).filter(|d| d.is_file());
    }
    let n = name.strip_prefix("~$")?;
    let whole = p.with_file_name(n);
    if whole.is_file() {
        return Some(whole);
    }
    // Word puts its mark over the first two letters, or over one of the names of seven.
    let mut v: Vec<PathBuf> = std::fs::read_dir(p.parent()?).ok()?.take(MOST_BESIDE).flatten().map(|f| f.path()).filter(|f| {
        let Some(x) = f.file_name().and_then(|x| x.to_str()) else { return false };
        !x.starts_with("~$") && x.strip_suffix(n).is_some_and(|x| (1..=2).contains(&x.chars().count())) && f.is_file()
    }).collect();
    // With two that could be, nobody knows which.
    if v.len() == 1 { v.pop() } else { None }
}

impl App {
    /// A picture that could not be read, in the tab that has just been added for it.
    pub(super) fn picture_failed(&mut self, path: &Path, e: String) {
        let Some(t) = self.tabs.last_mut() else { return };
        (t.path, t.stamp) = (path.to_path_buf(), stamp(path));
        let mut x = of(path, &e);
        // What it says is known better by who tried to read it, if it is a picture.
        if e.contains(TOO_LARGE) {
            x.text = crate::lang::sentence(&e);
        }
        t.view = View::Error(x.text.clone());
        t.trouble = Some(Box::new(x));
    }
    /// The buttons of a file that has not been opened, the most useful one first.
    pub(super) fn trouble_buttons(&self) -> Vec<(String, Action)> {
        let Some(p) = self.tabs.get(self.current).filter(|p| matches!(p.view, View::Error(_) | View::Foreign(_))) else { return vec![] };
        let tr = |s: &str| crate::lang::tr(s).to_string();
        let mut v: Vec<(String, Action)> = self.password_button().map(|(s, a)| (tr(s), a)).into_iter().collect();
        let t = p.trouble.as_deref();
        if t.is_some_and(|t| t.salvage) {
            v.push((tr("Recuperar lo que se pueda"), Action::Trouble(Op::Salvage)));
        }
        if let Some(n) = t.and_then(|t| t.beside.as_ref()).and_then(|d| d.file_name()) {
            v.push((trf!("Abrir «{}»", super::suite::short(&n.to_string_lossy(), 40)), Action::Trouble(Op::Beside)));
        }
        v.push((tr("Abrir otro…"), Action::Open));
        if t.is_some_and(|t| t.folder) {
            v.push((tr("Abrir la carpeta"), Action::Trouble(Op::Folder)));
        }
        if t.is_some_and(|t| t.libreoffice) {
            v.push((tr("Ver con LibreOffice"), Action::Libreoffice));
        }
        v
    }
    /// The button that has the keyboard.
    fn trouble_at(&self) -> Option<(usize, Vec<(String, Action)>)> {
        let v = self.trouble_buttons();
        (!v.is_empty()).then(|| (self.trouble_button.min(v.len() - 1), v))
    }
    pub(super) fn trouble_has(&self, a: Action) -> bool {
        self.access.pane.is_none() && self.trouble_at().is_some_and(|(i, v)| v[i].1 == a)
    }
    /// The keys of that screen: Tab and the arrows go through its buttons, Enter and Space press them. `None`: it is not for it.
    pub(super) fn trouble_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        if m.ctrl || m.alt || self.modal() {
            return None;
        }
        let (i, v) = self.trouble_at()?;
        let n = v.len();
        self.trouble_button = match k {
            Key::Tab if m.shift => (i + n - 1) % n,
            Key::Left | Key::Up => (i + n - 1) % n,
            Key::Tab | Key::Right | Key::Down => (i + 1) % n,
            Key::Home => 0,
            Key::End => n - 1,
            Key::Enter | Key::Char(' ') => return Some(self.make(v[i].1)),
            _ => return None,
        };
        Some(None)
    }
    pub(super) fn trouble_action(&mut self, o: Op) {
        let Some(p) = self.tabs.get(self.current).filter(|p| p.trouble.is_some()) else { return };
        let path = p.path.clone();
        match o {
            Op::Salvage => {
                crate::formats::salvage(&path, true);
                self.reread();
            }
            Op::Folder => {
                let Some(d) = path.parent() else { return };
                if let Err(e) = crate::outside::open(d.as_os_str()) {
                    self.notify(e);
                }
            }
            Op::Beside => {
                if let Some(d) = p.trouble.as_ref().and_then(|t| t.beside.clone()) {
                    self.open(d);
                }
            }
        }
    }
    /// Buttons in the middle of the window, in as many rows as they need.
    pub(super) fn center_buttons(&mut self, o: &mut Vec<Command>, v: &[(String, Action)], (cx, y): (f32, f32), t: &Theme) {
        const H: f32 = 30.;
        const GAP: f32 = 8.;
        let room = self.content[2] - 16.;
        let mut rows: Vec<(f32, Vec<(usize, f32)>)> = vec![];
        for (i, b) in v.iter().enumerate() {
            let w = self.raw_width(&b.0, SIZE, false) + 20.;
            match rows.last_mut().filter(|r| r.0 + GAP + w <= room) {
                Some(r) => {
                    r.0 += GAP + w;
                    r.1.push((i, w));
                }
                None => rows.push((w, vec![(i, w)])),
            }
        }
        for (r, (whole, row)) in rows.into_iter().enumerate() {
            let (mut x, y) = (cx - whole / 2., y + r as f32 * (H + GAP));
            for (i, w) in row {
                let (s, a) = &v[i];
                let on = self.trouble_has(*a) && !self.modal();
                o.extend(render::frame(x, y, w, H, if on { 2. } else { 1. }, if on { t.accent } else { t.line }));
                self.button(o, s, x, y, H, *a, t);
                x += w + GAP;
            }
        }
    }
}
