//! Digital signatures of the open document (crate `signatures`): checked in the background once
//! it has been read, shown in a dialog, made with a .p12 certificate, and removed, after asking,
//! when a changed document is saved. A PDF (open as a drawing) shows the signatures of the PDF
//! file, can be signed as it is on disk, and any document can be exported as a signed PDF.
use super::dialog::{Content, Control, Dialog};
use super::file::Prompt;
use super::signing_box::{self, Placed, Stamp};
use super::{bar, stamp, Action, App, Event, EventSender, View, WindowCommand};
use crate::encrypted::Protection;
use ::signatures::pades::Empty;
use ::signatures::{Added, Report, Signature, Status, Trust};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The only thing about signing that is remembered: where the certificate is.
const CERTIFICATE_KEY: &str = "certificado_firma";
/// A .p12 file is a few kilobytes; nothing bigger is read.
const MAX_CERTIFICATE: u64 = 1 << 20;
/// Signatures listed in the dialog, and characters of each name shown.
const MAX_SHOWN: usize = 20;
const MAX_NAME: usize = 200;

/// Documents bigger than this are not checked (the parts themselves are limited by the crate).
const MAX_DOCUMENT: u64 = 2 << 30;

const PASSWORD: u8 = 1;
const COMMENT: u8 = 2;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    /// The dialog with the signatures.
    Show,
    /// Choose a certificate and sign.
    Sign,
    /// Save the changed document without its signatures, as was asked.
    SaveAnyway,
    /// Export to PDF and sign the PDF.
    ExportSigned,
}

pub enum Message {
    /// What the signatures of the file that was read are worth.
    Checked(Report),
    /// The certificate to sign with.
    Certificate(PathBuf),
    /// The signed document, to be written in place of the file, who signed it, and with what.
    Signed(Result<Vec<u8>, String>, String, PathBuf),
    /// The password of that certificate is not the right one.
    WrongPassword(PathBuf),
    /// Sign the PDF of the tab (from the dialog of its signatures).
    SignPdf,
    /// Where the signed PDF goes (`None`: nowhere, it was cancelled).
    Target(Option<PathBuf>),
    /// The key to sign the PDF being exported with, who it is, the certificate and the comment.
    Identity(Box<::signatures::pkcs12::Identity>, PathBuf, String, Option<Stamp>),
    /// The page the box of the signature goes on, to be seen in the dialog.
    Page(Option<signing_box::Seen>),
    /// Choose a picture for that box.
    Picture,
    /// What the PDF to be signed has that is not drawn here, and its fields that wait to be signed
    /// (`None`: it could not be read).
    Inspected(Option<(Vec<pdf_import::signed::Unseen>, Vec<Empty>)>),
    /// Sign the PDF even so, as was asked.
    SignAnyway,
}

#[derive(Default)]
pub(super) struct State {
    reports: HashMap<u64, Report>,
    /// Where the tab was going to be saved when it was asked whether to remove the signatures.
    held: Option<(u64, PathBuf)>,
    /// Tab whose signatures may be removed now.
    agreed: Option<u64>,
    /// A signature is being made for that tab.
    pub(super) signing: Option<u64>,
    /// Tabs whose file is being read, whose signatures are still to be checked.
    pending: HashSet<u64>,
    /// The PDF of this tab is to be signed when it is exported.
    export: Option<u64>,
    /// The export that waits for the certificate to sign it.
    pub(super) job: Option<(u64, super::paper::Job)>,
    /// Exports being signed, to say so when they are done.
    exporting: HashSet<u64>,
    /// The PDF of this tab may be signed: what it has that is not drawn here was told.
    confirmed: Option<u64>,
    /// The fields of the PDF of this tab that wait to be signed.
    pub(super) fields: Option<(u64, Vec<Empty>)>,
    /// What was chosen for the box of the signature being made.
    pub(super) placed: Option<Rc<RefCell<Placed>>>,
}

/// What is known of the signatures of a tab that goes to another window.
pub(super) struct Carried {
    report: Option<Report>,
    pending: bool,
}
impl State {
    /// It is being signed, or the certificate for its PDF is being opened.
    pub(super) fn under_way(&self, id: u64) -> bool {
        self.signing == Some(id)
    }
    /// It is being signed, or it was asked to be.
    pub(super) fn busy(&self, id: u64) -> bool {
        self.signing == Some(id) || self.export == Some(id) || self.exporting.contains(&id) || self.job.as_ref().is_some_and(|j| j.0 == id) || self.held.as_ref().is_some_and(|h| h.0 == id)
    }
    /// What was confirmed does not go: it is asked again.
    pub(super) fn take(&mut self, id: u64) -> Carried {
        self.agreed.take_if(|t| *t == id);
        self.confirmed.take_if(|t| *t == id);
        Carried { report: self.reports.remove(&id), pending: self.pending.remove(&id) }
    }
    pub(super) fn put(&mut self, id: u64, c: Carried) {
        self.reports.extend(c.report.map(|r| (id, r)));
        self.pending.extend(c.pending.then_some(id));
    }
    /// The reader of this tab will tell what its signatures are.
    pub(super) fn expect(&mut self, id: u64) {
        self.pending.insert(id);
    }
    /// The export of this tab that ended was a signed one.
    pub(super) fn exported(&mut self, id: u64) -> bool {
        self.exporting.remove(&id)
    }
    /// An export to PDF that is not a signed one: nothing is waiting to be signed.
    pub(super) fn plain_export(&mut self) {
        (self.export, self.job) = (None, None);
    }
    /// The next PDF of this tab is to be signed.
    pub(super) fn sign_next(&mut self, id: u64) {
        self.export = Some(id);
    }
    /// The PDF of this tab is going to be signed.
    pub(super) fn signs_export(&self, id: u64) -> bool {
        self.export == Some(id)
    }
}

/// Run by the reader once the file has been shown: an unsigned document only costs reading
/// the list of its entries, and nothing is sent for one that is not a package.
/// A PDF reads the whole file again (from the cache of the system) to look for a signature,
/// and only parses the file if it has one. Something is always sent, so that whoever waits for
/// the check (the command line) knows when it is over.
pub(super) fn probe(id: u64, path: &Path, em: &EventSender, closed: &AtomicBool) {
    let r = if closed.load(Relaxed) {
        Report::default()
    } else if crate::formats::pdf(path) {
        guarded(|| verify_pdf(path))
    } else if signable(path) && is_package(path) {
        guarded(|| if ::signatures::file_is_signed(path) { verify_file(path) } else { Report::default() })
    } else if signable(path) && is_compound(path) {
        guarded(|| verify_sealed(path))
    } else {
        Report::default()
    };
    em(Event::Signatures(id, Message::Checked(r)));
}

fn verify_pdf(path: &Path) -> Report {
    match std::fs::metadata(path) {
        Ok(m) if m.len() <= pdf_import::MAX_FILE as u64 => {}
        _ => return Report::default(),
    }
    match has_byte_range(path) {
        Ok(true) => {}
        Ok(false) => return Report::default(),
        Err(e) => return Report { problem: Some(e.to_string()), pdf: true, ..Default::default() },
    }
    match std::fs::read(path) {
        Ok(b) => ::signatures::pades::verify_with(&b, crate::encrypted::known(path).as_ref().map(|k| k.password.as_str()), ::signatures::trust::system(), ::signatures::date::now()),
        Err(e) => Report { problem: Some(e.to_string()), pdf: true, ..Default::default() },
    }
}

/// Whether the file has `/ByteRange`, read in pieces: an unsigned PDF is not kept in memory
/// whole a second time.
fn has_byte_range(path: &Path) -> std::io::Result<bool> {
    use std::io::Read as _;
    const KEY: usize = ::signatures::pades::MARK.len();
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut kept = 0;
    loop {
        let n = match f.read(&mut buf[kept..]) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            n => n?,
        };
        if n == 0 {
            return Ok(false);
        }
        let end = kept + n;
        if ::signatures::pades::has_mark(&buf[..end]) {
            return Ok(true);
        }
        // The end of this piece may hold the start of the key.
        kept = (KEY - 1).min(end);
        buf.copy_within(end - kept..end, 0);
    }
}

/// The check, and if it ever failed in a way not foreseen, a report that says the signatures
/// could not be read (never one that says "not signed").
fn guarded(f: impl FnOnce() -> Report) -> Report {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Report { problem: Some(String::new()), ..Default::default() })
}

fn starts_with(path: &Path, magic: [u8; 4]) -> bool {
    use std::io::Read;
    let mut b = [0; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut b)).is_ok() && b == magic
}
fn is_package(path: &Path) -> bool {
    starts_with(path, *b"PK\x03\x04")
}
/// What a package of Office with a password is.
fn is_compound(path: &Path) -> bool {
    starts_with(path, [0xD0, 0xCF, 0x11, 0xE0])
}
/// The signatures inside an encrypted package of Office, opened in memory with the password it was
/// read with.
fn verify_sealed(path: &Path) -> Report {
    let unread = || Report { problem: Some(String::new()), ..Default::default() };
    match std::fs::metadata(path) {
        Ok(m) if m.len() <= MAX_DOCUMENT => {}
        _ => return unread(),
    }
    let Ok(b) = std::fs::read(path) else { return unread() };
    match crate::encrypted::open_office_with(&b, crate::encrypted::known(path).as_ref()) {
        Some(Ok((b, _))) if ::signatures::is_signed(&b) => ::signatures::verify(&b, ::signatures::trust::system(), ::signatures::date::now()),
        // Not one that is open here any more, or unsigned.
        _ => Report::default(),
    }
}

/// The formats whose signatures are read, made and removed here: packages, by their extension.
fn signable(p: &Path) -> bool {
    let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(
        e.as_str(),
        "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg" | "docx" | "docm" | "dotx" | "dotm" | "xlsx" | "xlsm" | "xltx" | "xltm" | "pptx" | "pptm" | "potx" | "potm" | "ppsx" | "ppsm"
    )
}

fn verify_file(path: &Path) -> Report {
    match std::fs::metadata(path) {
        Ok(m) if m.len() <= MAX_DOCUMENT => {}
        _ => return Report { problem: Some(String::new()), ..Default::default() },
    }
    match std::fs::read(path) {
        Ok(b) => ::signatures::verify(&b, ::signatures::trust::system(), ::signatures::date::now()),
        Err(e) => Report { problem: Some(e.to_string()), ..Default::default() },
    }
}

/// Before writing a document of a package format: removes any signature it brings from the
/// original, which would no longer match it.
pub(super) fn strip(b: Vec<u8>) -> Result<Vec<u8>, String> {
    if !::signatures::is_signed(&b) {
        return Ok(b);
    }
    ::signatures::strip(b).map_err(|_| crate::lang::tr("no se pueden quitar las firmas digitales").to_string())
}

fn certificate_command(id: u64) -> WindowCommand {
    let last = crate::settings::current().value(CERTIFICATE_KEY).map(PathBuf::from);
    WindowCommand::Certificate { id, folder: last.as_deref().and_then(Path::parent).map(Path::to_path_buf) }
}

/// What could not be signed, in words for the bar.
fn failed(e: ::signatures::Error) -> String {
    let s = match e {
        ::signatures::Error::Unsupported(s) if pdf_import::signed::REASONS.contains(&s.as_str()) => return crate::lang::message(&s).into_owned(),
        ::signatures::Error::Unsupported(_) => "RustyOffice no sabe firmar este documento",
        _ => "el documento está dañado",
    };
    crate::lang::tr(s).to_string()
}

fn short(s: &str) -> String {
    let s = s.trim();
    match s.char_indices().nth(MAX_NAME) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

fn who(r: &Report) -> String {
    let mut names: Vec<String> = vec![];
    for s in &r.signatures {
        let n = if s.signer.trim().is_empty() { crate::lang::tr("alguien sin nombre").to_string() } else { short(&s.signer) };
        if !names.contains(&n) {
            names.push(n);
        }
    }
    match names.len() {
        0 | 1 => names.pop().unwrap_or_default(),
        n => trf!("{} y {} más", names[0], n - 1),
    }
}

fn trusted(s: &Signature) -> bool {
    matches!(s.trust, Trust::Trusted { .. })
}

/// The line for the bar when a signed document has been read.
pub(super) fn summary(r: &Report) -> String {
    let s = verdict(r);
    // Said besides what the certificates are worth, not instead.
    if r.worst() == Some(Status::Valid) && r.signatures.iter().any(|s| s.added == Added::Other) {
        return trf!("{}; después se añadió algo al PDF", s);
    }
    if r.worst() == Some(Status::Valid) && r.signatures.iter().any(|s| s.added == Added::Boxes) {
        return trf!("{}; después se añadió otra firma con un recuadro a la vista", s);
    }
    s
}

/// A signature that an update took out of the document: it is told, not taken as unsigned.
const REMOVED: &str = "El PDF tiene restos de una firma que ya no está en el documento";

/// Something drawn over what was signed, by someone else whose signature holds.
const BOXES: &str = "Después se añadieron otras firmas, con un recuadro dibujado sobre las páginas";

fn verdict(r: &Report) -> String {
    if r.removed {
        return REMOVED.into();
    }
    if r.problem.is_some() && r.signatures.is_empty() {
        return "Las firmas digitales del documento no se pueden leer".into();
    }
    let who = who(r);
    match r.worst() {
        Some(Status::Invalid) => trf!("Firmado por {}: firma no válida", who),
        Some(Status::Changed) => trf!("Firmado por {}: el documento se modificó después de firmarlo", who),
        Some(Status::Unsupported) => trf!("Firmado por {}: la firma no se puede comprobar", who),
        _ if r.signatures.iter().any(|s| !s.uncovered.is_empty()) => trf!("Firmado por {}: firma válida, pero parte del documento no está firmada", who),
        _ if r.signatures.iter().any(|s| s.weak) => trf!("Firmado por {}: firma válida, con un algoritmo débil", who),
        _ if r.signatures.iter().all(trusted) => trf!("Firmado por {}: firma válida", who),
        _ if r.signatures.iter().any(|s| matches!(s.trust, Trust::Untrusted(x) if x != ::signatures::trust::Reason::UnknownRoot)) => trf!("Firmado por {}: firma válida, certificado no válido", who),
        _ => trf!("Firmado por {}: firma válida, certificado no comprobado", who),
    }
}

fn status(s: &Signature) -> &'static str {
    match s.status {
        Status::Valid if !s.uncovered.is_empty() => "Firma válida, pero no cubre todo el documento",
        Status::Valid if s.added == Added::Other => "Firma válida; después de firmar se cambiaron los metadatos del PDF o se le añadieron datos que no se muestran",
        Status::Valid if s.weak => "Firma válida, con un algoritmo débil (SHA-1 o RSA de menos de 2048 bits)",
        Status::Valid => "Firma válida",
        Status::Changed => "El documento se modificó después de firmarlo",
        Status::Unsupported => "Firma que RustyOffice no sabe comprobar",
        Status::Invalid => "Firma no válida",
    }
}

fn trust(s: &Signature) -> String {
    use ::signatures::trust::Reason;
    match &s.trust {
        Trust::Trusted { root } => trf!("Certificado de confianza: lo emite «{}», del sistema", short(root)),
        Trust::Untrusted(Reason::UnknownRoot) => "Certificado no comprobado: su autoridad no está entre las de confianza del sistema".into(),
        Trust::Untrusted(Reason::Expired) => "Certificado no válido: caducado o aún no válido, él o su autoridad".into(),
        Trust::Untrusted(Reason::NotCa | Reason::UnknownExtension | Reason::WrongUsage) => "Certificado no válido para firmar documentos".into(),
        Trust::Unchecked => "Certificado no comprobado".into(),
    }
}

/// `2026-12-22 10:30`, in local time; a signing time without zone is the signer's clock.
fn when(t: i64, local: bool) -> String {
    let t = if local { t } else { t + ooxml::local_utc_offset(t) };
    let (y, mo, d, h, mi, _) = ::signatures::date::from_unix(t);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

fn day(t: i64) -> String {
    let (y, mo, d, ..) = ::signatures::date::from_unix(t);
    format!("{y:04}-{mo:02}-{d:02}")
}

struct Signatures {
    id: u64,
    title: String,
    report: Option<Report>,
    /// The tab is a PDF, open as a drawing.
    pdf: bool,
}
impl Content for Signatures {
    fn title(&self) -> String {
        trf!("Firmas digitales de «{}»", self.title)
    }
    fn width(&self) -> f32 {
        560.
    }
    fn button(&self) -> Option<&'static str> {
        self.pdf.then_some("Firmar PDF existente…")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![];
        let Some(r) = self.report.as_ref().filter(|r| r.is_signed()) else {
            if self.pdf {
                v.push(vec![Control::Label("Este PDF no tiene firmas digitales".into())]);
                v.push(vec![Control::Muted("Para firmarlo tal como está: Firmar PDF existente…".into())]);
            } else {
                v.push(vec![Control::Label("Este documento no tiene firmas digitales".into())]);
                v.push(vec![Control::Muted("Para firmarlo: Archivo > Firmar digitalmente…".into())]);
            }
            return v;
        };
        if self.pdf {
            v.push(vec![Control::Muted("Son las firmas del archivo PDF original: lo que se cambie aquí se guarda como dibujo, sin ellas.".into())]);
        }
        if r.problem.is_some() && r.signatures.is_empty() {
            v.push(vec![Control::Label("Las firmas digitales del documento no se pueden leer".into())]);
        }
        if r.removed {
            v.push(vec![Control::Label(REMOVED.into())]);
        }
        let now = ::signatures::date::now();
        // The worst ones first, so that the valid ones do not hide them.
        let sorted: Vec<&Signature> = [Status::Invalid, Status::Changed, Status::Unsupported, Status::Valid].iter().flat_map(|k| r.signatures.iter().filter(move |s| s.status == *k)).collect();
        for s in sorted.iter().copied().take(MAX_SHOWN) {
            let name = if s.signer.trim().is_empty() { crate::lang::tr("alguien sin nombre").to_string() } else { short(&s.signer) };
            v.push(vec![Control::Label(name)]);
            v.push(vec![Control::Muted(crate::lang::tr(status(s)).to_string())]);
            if let Some(t) = s.time {
                v.push(vec![Control::Muted(trf!("Firmado el {}", when(t, s.time_local)))]);
            }
            if !s.issuer.is_empty() {
                v.push(vec![Control::Muted(trf!("Emitido por {}", short(&s.issuer)))]);
            }
            if let Some(c) = &s.cert {
                let expired = if s.expired(now) { format!(" ({})", crate::lang::tr("caducado")) } else { String::new() };
                v.push(vec![Control::Muted(format!("{}{expired}", trf!("Certificado válido del {} al {}", day(c.not_before), day(c.not_after))))]);
            }
            if matches!(s.status, Status::Valid | Status::Changed) {
                v.push(vec![Control::Muted(trust(s))]);
            }
            if !s.uncovered.is_empty() {
                let mut parts: Vec<String> = s.uncovered.iter().take(6).map(|p| short(p)).collect();
                if s.uncovered.len() > 6 {
                    parts.push("…".into());
                }
                v.push(vec![Control::Muted(trf!("Sin firmar: {}", parts.join(", ")))]);
            }
            if let Some(d) = s.description.as_deref().filter(|d| !d.trim().is_empty()) {
                v.push(vec![Control::Muted(trf!("Comentario: {}", short(d)))]);
            }
            if s.added == Added::Signatures {
                v.push(vec![Control::Muted("Después se añadieron otras firmas".into())]);
            }
            if s.added == Added::Boxes {
                v.push(vec![Control::Muted(BOXES.into())]);
            }
        }
        if r.signatures.len() > MAX_SHOWN {
            v.push(vec![Control::Muted(match r.signatures.len() - MAX_SHOWN {
                1 => crate::lang::tr("Y 1 firma más").to_string(),
                n => trf!("Y {} firmas más", n),
            })]);
            match sorted[MAX_SHOWN..].iter().filter(|s| s.status != Status::Valid).count() {
                0 => {}
                1 => v.push(vec![Control::Label("De las que no se muestran, 1 no es válida o no se sabe comprobar".into())]),
                n => v.push(vec![Control::Label(trf!("De las que no se muestran, {} no son válidas o no se saben comprobar", n))]),
            }
        }
        if r.skipped > 0 {
            v.push(vec![Control::Muted(if r.skipped == 1 { crate::lang::tr("Y 1 firma más que no se comprueba").to_string() } else { trf!("Y {} firmas más que no se comprueban", r.skipped) })]);
        }
        v.push(vec![Control::Muted("No se comprueba si algún certificado se ha revocado: RustyOffice no se conecta a la red para ello.".into())]);
        v
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        if self.pdf {
            // Choosing the certificate is a window of the system: asked for once this closes.
            (app.sender)(Event::Signatures(self.id, Message::SignPdf));
        }
        Ok(())
    }
}

/// What a PDF about to be signed has that is not drawn here.
struct Unshown {
    id: u64,
    lines: Vec<&'static str>,
}
impl Content for Unshown {
    fn title(&self) -> String {
        "Antes de firmar el PDF".into()
    }
    fn button(&self) -> Option<&'static str> {
        Some("Firmar de todas formas")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Label("Se firma el archivo PDF tal como está, con cosas que aquí no se ven y en otros programas sí:".into())]];
        v.extend(self.lines.iter().map(|l| vec![Control::Muted(format!("• {}", crate::lang::tr(l)))]));
        v
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        (app.sender)(Event::Signatures(self.id, Message::SignAnyway));
        Ok(())
    }
}

/// The password of the certificate, and a comment.
struct Sign {
    id: u64,
    certificate: PathBuf,
    /// For the PDF being exported, not for the file of the tab.
    export: bool,
    /// A PDF is signed, and may have a box.
    pdf: bool,
    placed: Rc<RefCell<Placed>>,
}
impl Content for Sign {
    fn title(&self) -> String {
        if self.export { "Exportar como PDF firmado".into() } else { "Firmar digitalmente".into() }
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let name = self.certificate.file_name().unwrap_or_default().to_string_lossy();
        let mut v = vec![
            vec![Control::Muted(trf!("Certificado: {}", short(&name)))],
            vec![Control::Label("Contraseña".into()), Control::Key { id: PASSWORD, width: 300. }],
            vec![Control::Label("Comentario".into()), Control::TextField { id: COMMENT, width: 300. }],
            vec![Control::Muted(if self.export { "La contraseña no se guarda. El PDF se firma al exportarlo.".into() } else { "La contraseña no se guarda. El documento se guarda firmado en su sitio.".into() })],
        ];
        if self.pdf {
            v.extend(self.placed.borrow().rows());
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: super::dialog::Act) {
        if self.pdf && app.signing_touch(&self.placed, d, a) {
            // Choosing a file is a window of the system.
            (app.sender)(Event::Signatures(self.id, Message::Picture));
        }
    }
    fn on_typed(&mut self, app: &mut App, d: &mut Dialog, id: u8) {
        if id == signing_box::PAGE {
            app.signing_typed(&self.placed, d);
        }
    }
    fn button(&self) -> Option<&'static str> {
        Some("Firmar")
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let comment = d.text(COMMENT).trim().to_string();
        self.placed.borrow_mut().comment.clone_from(&comment);
        if self.pdf && signing_box::wrong_page(&self.placed.borrow(), d) {
            return Err("No hay ninguna página con ese número".into());
        }
        if let Some(e) = self.placed.borrow().missing(&comment).filter(|_| self.pdf) {
            return Err(e);
        }
        let (look, field) = if self.pdf { (self.placed.borrow().stamp()?, self.placed.borrow().object()) } else { (None, None) };
        let pw = super::password::take(d, PASSWORD);
        let b = match std::fs::metadata(&self.certificate) {
            Ok(m) if m.len() <= MAX_CERTIFICATE => std::fs::read(&self.certificate).map_err(ooxml::why_not_read)?,
            Ok(_) => return Err("Ese archivo no es un certificado".into()),
            Err(e) => return Err(e.to_string()),
        };
        if self.export {
            app.signing_closed(&self.placed);
            app.signing.signing = Some(self.id);
            let (em, tab, certificate) = (app.sender.clone(), self.id, self.certificate.clone());
            std::thread::spawn(move || {
                let (em2, certificate2) = (em.clone(), certificate.clone());
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || open_for_export(b, pw, comment, look, em, tab, certificate))).is_err() {
                    em2(Event::Signatures(tab, Message::Signed(Err(crate::lang::tr("RustyOffice no sabe leer ese certificado").to_string()), String::new(), certificate2)));
                }
            });
            return Ok(());
        }
        let p = app.tabs.iter().find(|p| p.id == self.id).ok_or("La pestaña ya no está abierta")?;
        if stamp(&p.path) != p.stamp {
            return Err("El archivo ha cambiado: vuelve a abrirlo antes de firmarlo".into());
        }
        let (path, key) = (p.path.clone(), p.password.clone());
        app.signing_closed(&self.placed);
        app.signing.signing = Some(self.id);
        if let Some(p) = app.tabs.iter_mut().find(|p| p.id == self.id) {
            p.note = Some("Firmando el documento…".into());
        }
        let (em, tab, certificate) = (app.sender.clone(), self.id, self.certificate.clone());
        // Opening the certificate may take a second or two (its key derivation): not here.
        std::thread::spawn(move || {
            // Whatever happens in there, the tab must hear back, or signing stays taken.
            let (em2, certificate2) = (em.clone(), certificate.clone());
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || sign_in_thread(b, pw, What { comment, look, field, path, key }, em, tab, certificate))).is_err() {
                em2(Event::Signatures(tab, Message::Signed(Err(crate::lang::tr("RustyOffice no sabe leer ese certificado").to_string()), String::new(), certificate2)));
            }
        });
        Ok(())
    }
    fn cancel(&mut self, app: &mut App, d: &mut Dialog) {
        super::password::wipe(d);
        app.signing_closed(&self.placed);
        app.signing.placed = None;
    }
}

/// What is signed in another thread, and how.
struct What {
    comment: String,
    look: Option<Stamp>,
    /// The field of the PDF that is signed, if it is not a new one.
    field: Option<u32>,
    path: PathBuf,
    /// The password of the document.
    key: Option<Protection>,
}

/// Opens the certificate for an export: the key goes back to the window, to sign the PDF in the
/// thread of the export.
fn open_for_export(b: Vec<u8>, pw: encryption::Password, comment: String, look: Option<Stamp>, em: EventSender, tab: u64, certificate: PathBuf) {
    let id = match ::signatures::pkcs12::open(&b, pw.as_str()) {
        Ok(id) => id,
        Err(::signatures::Error::WrongPassword) => return em(Event::Signatures(tab, Message::WrongPassword(certificate))),
        Err(_) => return em(Event::Signatures(tab, Message::Signed(Err(crate::lang::tr("RustyOffice no sabe leer ese certificado").to_string()), String::new(), certificate))),
    };
    drop(pw);
    if !id.cert.valid_at(::signatures::date::now()) {
        return em(Event::Signatures(tab, Message::Signed(Err(crate::lang::tr("el certificado ha caducado o aún no es válido").to_string()), String::new(), certificate)));
    }
    em(Event::Signatures(tab, Message::Identity(Box::new(id), certificate, comment, look)));
}

fn sign_in_thread(b: Vec<u8>, pw: encryption::Password, w: What, em: EventSender, tab: u64, certificate: PathBuf) {
    let id = match ::signatures::pkcs12::open(&b, pw.as_str()) {
        Ok(id) => id,
        Err(::signatures::Error::WrongPassword) => return em(Event::Signatures(tab, Message::WrongPassword(certificate))),
        Err(_) => return em(Event::Signatures(tab, Message::Signed(Err(crate::lang::tr("RustyOffice no sabe leer ese certificado").to_string()), String::new(), certificate))),
    };
    drop(pw);
    let now = ::signatures::date::now();
    let signer = id.cert.subject.display();
    let r = if id.cert.valid_at(now) {
        std::fs::read(&w.path).map_err(ooxml::why_not_read).and_then(|b| signed(b, &w, &id, now))
    } else {
        Err(crate::lang::tr("el certificado ha caducado o aún no es válido").to_string())
    };
    // The key goes as soon as it is not needed.
    drop(id);
    em(Event::Signatures(tab, Message::Signed(r, signer, certificate)));
}

/// The options for the comment typed, at this moment.
fn options(comment: &str, now: i64) -> ::signatures::odf::Options {
    ::signatures::odf::Options { description: (!comment.is_empty()).then(|| comment.to_string()), now, utc_offset: ooxml::local_utc_offset(now) }
}

/// A PDF signed, with its box if it has one, and with its password if it is encrypted.
fn signed_pdf(b: &[u8], password: Option<&str>, id: &::signatures::pkcs12::Identity, comment: &str, (look, field): (Option<&Stamp>, Option<u32>), now: i64) -> Result<Vec<u8>, String> {
    let signer = id.cert.subject.display();
    let draw = |w: f64, h: f64| look.and_then(|s| s.draw((w, h), &signer, &when(now, false), comment));
    let look = look.map(|s| ::signatures::pades::Look { page: s.page, place: s.place, draw: &draw });
    ::signatures::pades::sign_field(b, password, id, &options(comment, now), look.as_ref(), field).map_err(failed)
}

/// The document signed. One with a password goes on having it, and nothing of it in the clear leaves
/// the memory: a package of Office is signed inside what is encrypted, as Office does, and one of
/// OpenDocument as it is, encrypted, as LibreOffice does.
fn signed(b: Vec<u8>, w: &What, id: &::signatures::pkcs12::Identity, now: i64) -> Result<Vec<u8>, String> {
    if ::signatures::pades::is_pdf(&b) {
        return signed_pdf(&b, w.key.as_ref().map(|k| k.password.as_str()), id, &w.comment, (w.look.as_ref(), w.field), now);
    }
    let o = options(&w.comment, now);
    match crate::encrypted::open_office_with(&b, w.key.as_ref()) {
        None => ::signatures::sign(&b, id, &o).map_err(failed),
        Some(r) => {
            let (plain, key) = r?;
            crate::encrypted::seal(Some(&key), ::signatures::sign(&plain, id, &o).map_err(failed)?)
        }
    }
}

impl App {
    /// The entries of the File menu.
    pub(super) fn signing_menu(&self) -> Vec<bar::Choice> {
        let Some(p) = self.tabs.get(self.current).filter(|p| matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_))) else { return vec![] };
        let mut v = vec![];
        if !p.path.as_os_str().is_empty() {
            if crate::formats::pdf(&p.path) {
                v.extend([bar::op("Firmas digitales…", "", Action::Signing(Op::Show)), bar::op("Firmar PDF existente…", "", Action::Signing(Op::Sign))]);
            } else if signable(&p.path) {
                v.extend([bar::op("Firmas digitales…", "", Action::Signing(Op::Show)), bar::op("Firmar digitalmente…", "", Action::Signing(Op::Sign))]);
            }
        }
        v.push(bar::op("Exportar como PDF firmado…", "", Action::Signing(Op::ExportSigned)));
        v
    }

    pub(super) fn signing_action(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::Show => {
                let p = self.tabs.get(self.current)?;
                // Not that it has none, before it is known.
                if self.signing.pending.contains(&p.id) {
                    self.notify("Espera a que termine de leerse");
                    return None;
                }
                let pdf = crate::formats::pdf(&p.path);
                let d = Signatures { id: p.id, title: p.title.clone(), report: self.signing.reports.get(&p.id).cloned(), pdf };
                self.open_dialog(Box::new(d), vec![], 0);
                None
            }
            Op::Sign => self.request_certificate(),
            Op::ExportSigned => {
                let p = self.tabs.get(self.current)?;
                if p.is_loading {
                    self.notify("Espera a que termine de leerse");
                    return None;
                }
                self.signing.job = None;
                self.signing.export = Some(p.id);
                self.confirm_cell(0, 0);
                self.open_print(super::print::Mode::Pdf);
                None
            }
            Op::SaveAnyway => {
                let (id, path) = self.signing.held.take()?;
                let i = self.tabs.iter().position(|p| p.id == id)?;
                self.choose(i);
                self.signing.agreed = Some(id);
                let before = self.tabs[i].stamp;
                let r = self.write_to(path);
                self.signing.agreed = None;
                if self.tabs.get(i).is_some_and(|p| p.id == id && p.stamp != before) {
                    self.signing.reports.remove(&id);
                }
                r
            }
        }
    }

    fn request_certificate(&mut self) -> Option<WindowCommand> {
        // Whatever export was waiting for one is forgotten.
        self.signing.plain_export();
        // Good for this once, whether it goes on or not.
        let confirmed = self.signing.confirmed.take();
        let p = self.tabs.get(self.current)?;
        let pdf = crate::formats::pdf(&p.path);
        let refuse = if p.is_loading || pdf && self.signing.pending.contains(&p.id) {
            Some("Espera a que termine de leerse")
        } else if p.is_modified() && pdf {
            Some("Deshaz los cambios antes de firmar el PDF: se firma el archivo tal como está")
        } else if p.is_modified() {
            Some("Guarda los cambios antes de firmar el documento")
        } else if stamp(&p.path) != p.stamp {
            Some("El archivo ha cambiado: vuelve a abrirlo antes de firmarlo")
        } else if self.signing.signing.is_some() {
            Some("Ya se está firmando un documento")
        } else {
            None
        };
        if let Some(s) = refuse {
            self.notify(s);
            return None;
        }
        if pdf && confirmed != Some(p.id) {
            // What other readers show and is not drawn here: looked for in the background.
            let (em, id, path, key) = (self.sender.clone(), p.id, p.path.clone(), p.password.clone());
            std::thread::spawn(move || {
                let found = std::panic::catch_unwind(|| {
                    let (b, key) = (std::fs::read(&path).ok()?, key.as_ref().map(|k| k.password.as_str()));
                    let mut unseen = signatures::pades::unseen(&b, key, signatures::date::now()).ok()?;
                    let not_read = pdf_import::signed::Unseen::NotRead;
                    if !unseen.contains(&not_read) && crate::pdf_open::incomplete(&path, b.clone(), key)? {
                        unseen.insert(0, not_read);
                    }
                    Some((unseen, pdf_import::signed::empty(&b, key).ok()?))
                });
                let found = found.unwrap_or_default();
                em(Event::Signatures(id, Message::Inspected(found)));
            });
            return None;
        }
        Some(certificate_command(p.id))
    }

    /// Asks before signing a PDF with things that are not drawn here, or whose earlier
    /// signatures do not hold.
    fn inspected(&mut self, i: usize, found: Option<(Vec<pdf_import::signed::Unseen>, Vec<Empty>)>) -> Option<WindowCommand> {
        use pdf_import::signed::Unseen;
        let Some((found, fields)) = found else {
            self.tabs[i].note = Some(trf!("No se ha firmado: {}", crate::lang::tr("no se puede leer entero")));
            return None;
        };
        let id = self.tabs[i].id;
        self.signing.fields = Some((id, fields));
        let mut lines: Vec<&'static str> = found
            .iter()
            .map(|u| match u {
                Unseen::NotRead => "Páginas u otras partes que no se han leído aquí",
                Unseen::Annotations => "Anotaciones que otros programas dibujan sobre las páginas",
                Unseen::Layers => "Capas que otros programas pueden mostrar u ocultar",
                Unseen::Xfa => "Un formulario XFA, que algunos programas muestran en lugar de las páginas",
                Unseen::Actions => "Acciones o JavaScript que se ejecutan al abrirlo",
                Unseen::Leftovers => "Objetos ocultos, que otros programas mostrarían si el índice del archivo se dañara",
            })
            .collect();
        if self.signing.reports.get(&id).is_some_and(|r| r.problem.is_some() || r.skipped > 0 || r.signatures.iter().any(|s| s.status != Status::Valid)) {
            lines.push("Una firma anterior que no es válida");
        }
        self.choose(i);
        if lines.is_empty() {
            self.signing.confirmed = Some(id);
            return self.request_certificate();
        }
        self.open_dialog(Box::new(Unshown { id, lines }), vec![], 0);
        None
    }

    /// Where the signed PDF goes: the export is prepared with the options chosen, and then the
    /// certificate is asked for.
    fn export_target(&mut self, id: u64, path: Option<PathBuf>) -> Option<WindowCommand> {
        let Some(path) = path.filter(|_| self.signing.export == Some(id)) else {
            self.signing.plain_export();
            self.forget_export();
            return None;
        };
        self.signing.export = None;
        let i = self.tabs.iter().position(|p| p.id == id)?;
        self.choose(i);
        let mut path = path;
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            let mut n = path.into_os_string();
            n.push(".pdf");
            path = PathBuf::from(n);
            if path.exists() {
                self.notify(trf!("No se ha exportado: ya existe {}", path.file_name().unwrap_or_default().to_string_lossy()));
                return None;
            }
        }
        let Some(job) = self.pdf_job(path) else {
            self.waits_to_be_signed();
            return None;
        };
        self.signing.job = Some((id, job));
        Some(certificate_command(id))
    }

    pub(super) fn sign_export_to(&mut self, id: u64, path: PathBuf) -> Option<WindowCommand> {
        self.signing.sign_next(id);
        self.export_target(id, Some(path))
    }

    /// The export goes on, signed with that key.
    fn export_signed(&mut self, id: u64, key: Box<::signatures::pkcs12::Identity>, certificate: PathBuf, comment: String, look: Option<Stamp>) {
        let Some((_, mut job)) = self.signing.job.take().filter(|j| j.0 == id) else { return };
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        let _ = crate::settings::change(|s| s.set(CERTIFICATE_KEY, certificate.to_string_lossy()));
        // Whoever makes the PDF is its owner, whatever it lets others do.
        let lock = job.op.lock.clone();
        job.sign = Some(Box::new(move |b: Vec<u8>| {
            let r = signed_pdf(&b, lock.as_ref().map(|k| k.owner()), &key, &comment, (look.as_ref(), None), ::signatures::date::now());
            drop(key);
            r
        }));
        self.choose(i);
        self.signing.exporting.insert(id);
        self.run_job(job);
    }

    pub(super) fn signing_event(&mut self, id: u64, m: Message) -> Option<WindowCommand> {
        if matches!(m, Message::Checked(_)) {
            self.signing.pending.remove(&id);
        }
        let ids: Vec<u64> = self.tabs.iter().map(|p| p.id).collect();
        self.signing.reports.retain(|k, _| ids.contains(k));
        self.signing.pending.retain(|k| ids.contains(k));
        let i = self.tabs.iter().position(|p| p.id == id)?;
        match m {
            Message::SignPdf => {
                self.choose(i);
                return self.request_certificate();
            }
            Message::Target(path) => return self.export_target(id, path),
            Message::Inspected(found) => return self.inspected(i, found),
            Message::SignAnyway => {
                self.choose(i);
                self.signing.confirmed = Some(id);
                return self.request_certificate();
            }
            Message::Page(s) => self.signing_page(id, s),
            Message::Picture => return Some(WindowCommand::Image(id)),
            Message::Identity(key, certificate, comment, look) => {
                (self.signing.signing, self.signing.placed) = (None, None);
                self.export_signed(id, key, certificate, comment, look);
                // The PDF is under way now, unless it could not start.
                if self.tabs.iter().any(|p| p.id == id && p.conversion.is_none()) {
                    return self.print_ended(id, false);
                }
            }
            Message::Checked(r) if r.is_signed() => {
                self.tabs[i].note = Some(summary(&r));
                self.signing.reports.insert(id, r);
            }
            Message::Checked(_) => {
                self.signing.reports.remove(&id);
            }
            Message::Certificate(c) => {
                self.signing.placed = None;
                self.ask_password(i, c, false);
            }
            Message::WrongPassword(c) => {
                self.signing.signing = None;
                self.tabs[i].note = None;
                // It is asked again: nothing closes meanwhile.
                self.stay_open(id);
                self.ask_password(i, c, true);
            }
            Message::Signed(Err(e), _, _) if self.signing.job.as_ref().is_some_and(|j| j.0 == id) => {
                // The certificate of an export could not be used: nothing was exported.
                (self.signing.job, self.signing.signing, self.signing.placed) = (None, None, None);
                self.tabs[i].note = Some(trf!("No se ha exportado: {}", e));
                return self.print_ended(id, false);
            }
            Message::Signed(r, signer, certificate) => {
                (self.signing.signing, self.signing.placed) = (None, None);
                if r.is_ok() {
                    let _ = crate::settings::change(|s| s.set(CERTIFICATE_KEY, certificate.to_string_lossy()));
                }
                let p = &mut self.tabs[i];
                let written = r.and_then(|b| {
                    // Written only over the very file that was signed, and only if nothing changed meanwhile.
                    if p.is_modified() || stamp(&p.path) != p.stamp {
                        return Err(crate::lang::tr("el documento ha cambiado mientras se firmaba").to_string());
                    }
                    ooxml::save_atomic(&p.path, &b).map_err(|e| e.to_string())
                });
                let done = written.is_ok();
                match written {
                    Ok(()) => {
                        let current = self.current;
                        self.choose(i);
                        self.reload();
                        self.choose(current);
                        self.tabs[i].note = Some(trf!("Firmado por {}", short(&signer)));
                    }
                    Err(e) => self.tabs[i].note = Some(trf!("No se ha firmado: {}", e)),
                }
                let now = self.tabs[i].id;
                self.waits_as(id, now);
                return self.print_ended(now, done);
            }
        }
        None
    }

    fn ask_password(&mut self, i: usize, certificate: PathBuf, wrong: bool) {
        let id = self.tabs[i].id;
        let export = self.signing.job.as_ref().is_some_and(|j| j.0 == id);
        self.choose(i);
        let pdf = export || crate::formats::pdf(&self.tabs[i].path);
        let placed = self.signing.placed.take().filter(|p| p.borrow().tab == id).unwrap_or_else(|| {
            let fields = self.signing.fields.take().filter(|f| f.0 == id && !export).map(|f| f.1).unwrap_or_default();
            Rc::new(RefCell::new(Placed::new(id).with_fields(fields)))
        });
        self.signing.placed = Some(placed.clone());
        let fields = vec![(PASSWORD, String::new()), (COMMENT, placed.borrow().comment.clone()), (signing_box::PAGE, placed.borrow().number())];
        self.open_dialog(Box::new(Sign { id, certificate, export, pdf, placed: placed.clone() }), fields, PASSWORD);
        self.signing_again(&placed);
        if let Some(d) = self.dialog.as_mut() {
            super::password::reserve(d);
            if wrong {
                d.note = Some("La contraseña no es correcta".into());
            }
        }
    }

    /// Before writing a changed signed document as a package: asks first, since saving removes
    /// the signatures. `true`: asked, nothing to do yet.
    pub(super) fn signing_holds(&mut self, path: &Path) -> bool {
        let Some(p) = self.tabs.get(self.current) else { return false };
        // Those of a PDF stay in the PDF, which is never written over.
        let signed = self.signing.reports.get(&p.id).is_some_and(|r| r.is_signed() && !r.pdf);
        let ext = |x: &Path| x.extension().map(|e| e.to_string_lossy().to_lowercase());
        // Unchanged in its own format the file is copied as it is (`signing_copy`); in another
        // format the signatures cannot go along either.
        let other_format = ext(path) != ext(&p.path);
        let version = self.shared.files.version.is_some();
        if !signed || !(p.is_modified() || other_format || version) || self.signing.agreed == Some(p.id) || self.shared.files.copying || !signable(path) {
            return false;
        }
        let detail = if p.is_modified() || version {
            "El documento ha cambiado desde que se firmó y las firmas ya no valdrían. Podrás volver a firmarlo."
        } else {
            "En otro formato las firmas ya no valdrían. Podrás volver a firmarlo."
        };
        self.signing.held = Some((p.id, path.to_path_buf()));
        self.prompt = Some(Prompt {
            de: Some(p.id),
            text: "Al guardarlo se quitan las firmas digitales".into(),
            detail: detail.into(),
            buttons: vec![("Guardar sin las firmas", Action::Signing(Op::SaveAnyway)), ("Cancelar", Action::Cancelled)],
        });
        true
    }

    /// Save As of a signed document without changes, in its own format: the file is copied as it
    /// is, so that its signatures still hold.
    pub(super) fn signing_copy(&mut self, id: u64, path: &Path) -> Option<Option<WindowCommand>> {
        let i = self.tabs.iter().position(|p| p.id == id)?;
        let p = &self.tabs[i];
        let ext = |x: &Path| x.extension().map(|e| e.to_string_lossy().to_lowercase());
        // A PDF export or a file open in another tab go the usual way.
        let busy = self.wants_pdf || self.in_another_window(path) || self.tabs.iter().enumerate().any(|(j, q)| j != i && q.path == path);
        if busy || !self.signing.reports.get(&id).is_some_and(Report::is_signed) || p.is_modified() || self.has_pending_password(id) || ext(path) != ext(&p.path) || stamp(&p.path) != p.stamp {
            return None;
        }
        // Its signatures are kept, and with them who it names: that is told, also to the command line.
        self.shared.files.lost.clear();
        let lost = &mut self.shared.files.lost;
        let mut said = |note: String, b: &[u8]| {
            let told = super::tools::properties::outgoing_file(&p.path, b, p.password.as_ref()).1;
            lost.clone_from(&told);
            if told.is_empty() { note } else { format!("{note}. {}", trf!("Puede faltar algo: {}", crate::formats::joined(&told))) }
        };
        if path == p.path {
            // Over itself: it already is that file.
            let note = said(crate::lang::tr("Guardado").into(), &std::fs::read(path).unwrap_or_default());
            self.tabs[i].note = Some(note);
            return Some(None);
        }
        let copying = self.shared.files.copying;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let note = if copying { trf!("Copia guardada en {}", name) } else { crate::lang::tr("Guardado").into() };
        let r = std::fs::read(&p.path).map_err(ooxml::why_not_read).and_then(|b| ooxml::save_atomic(path, &b).map_err(|e| e.to_string()).map(|()| said(note, &b)));
        let p = &mut self.tabs[i];
        match r {
            Ok(note) if copying => p.note = Some(note),
            Ok(note) => {
                crate::recent::record(path);
                crate::file_lock::let_go(&p.path);
                crate::encrypted::saved(&p.path, path, p.password.as_ref());
                (p.path, p.title, p.stamp) = (path.to_path_buf(), name, stamp(path));
                p.note = Some(note);
            }
            Err(e) => p.note = Some(trf!("No se ha guardado: {}", e)),
        }
        Some(None)
    }
}

impl App {
    /// Tabs whose signatures are still being checked (the command line waits for them).
    pub fn signatures_pending(&self) -> bool {
        self.signing.pending.iter().any(|id| self.tabs.iter().any(|p| p.id == *id && !p.is_loading))
    }
    /// The first tab is going to be saved without its signatures, and nobody has to be asked.
    pub(super) fn leave_signatures(&mut self) {
        self.signing.agreed = self.tabs.first().map(|p| p.id);
    }
    /// What the signatures of the first tab are worth, as the bar says it.
    pub fn signatures_summary(&self) -> Option<String> {
        let r = self.signing.reports.get(&self.tabs.first()?.id).filter(|r| r.is_signed())?;
        Some(crate::lang::tr(&summary(r)).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::super::{dialog::Act, Key, Mods};
    use super::*;

    const P12: &[u8] = include_bytes!("../../../signatures/tests/data/user-aes.p12");
    const SIGNED: &[u8] = include_bytes!("../../../signatures/tests/data/libreoffice-xmlsec1.odt");
    const SIGNER: &str = "FICTICIO PRUEBA - 00000000T";

    fn odt(text: &str) -> Vec<u8> {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        e.write((s, s), text, &[]).unwrap();
        odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes
    }
    /// Opens the file and waits for its signatures to be checked.
    fn open(b: &mut Bench, p: &Path) {
        b.app.open(p.to_path_buf());
        b.wait();
        b.wait_for(|e| matches!(e, Event::Signatures(..)));
    }
    fn report(b: &Bench) -> Option<&Report> {
        b.app.signing.reports.get(&b.app.tabs[b.app.current].id)
    }

    #[test]
    fn a_signed_document_says_so() {
        let d = testdir::TempDir::new("firmado");
        let p = d.path().join("firmado.odt");
        std::fs::write(&p, SIGNED).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        // The test root is not among those of the system.
        assert_eq!(b.app.tabs[0].note.as_deref(), Some(format!("Firmado por {SIGNER}: firma válida, certificado no comprobado").as_str()));
        assert_eq!(report(&b).and_then(Report::worst), Some(Status::Valid));
        assert!(b.app.signing_menu().len() == 3);
        b.app.make(Action::Signing(Op::Show));
        assert!(b.app.dialog.is_some());
        b.paint();
        // Changed on disk: the next reading says it.
        let changed = std::fs::read(&p).map(|x| x.to_vec()).unwrap();
        let mut q = ooxml::Package::from_bytes(changed).unwrap();
        q.set("meta.xml", b"<x/>".to_vec());
        std::fs::write(&p, q.write().unwrap()).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert_eq!(b.app.tabs[0].note.as_deref(), Some(format!("Firmado por {SIGNER}: el documento se modificó después de firmarlo").as_str()));
    }

    #[test]
    fn an_unsigned_document_costs_nothing_and_says_nothing() {
        let d = testdir::TempDir::new("sin-firma");
        let p = d.path().join("carta.odt");
        std::fs::write(&p, odt("Hola")).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert!(b.app.tabs[0].note.is_none() && report(&b).is_none());
        b.app.make(Action::Signing(Op::Show));
        assert!(b.app.dialog.is_some());
        b.paint();
    }

    #[test]
    fn signs_with_a_certificate_and_its_password() {
        let d = testdir::TempDir::new("firmar");
        let (p, cert) = (d.path().join("carta.odt"), d.path().join("yo.p12"));
        std::fs::write(&p, odt("Hola")).unwrap();
        std::fs::write(&cert, P12).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        let Some(WindowCommand::Certificate { id, .. }) = b.app.make(Action::Signing(Op::Sign)) else { panic!("asks for a certificate") };
        b.app.handle_event(Event::Signatures(id, Message::Certificate(cert.clone())));
        b.paint();
        // A wrong password keeps the dialog open.
        for c in "mala".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.app.make(Action::Dialog(Act::Accept));
        assert!(b.app.dialog.is_none(), "the certificate is opened in another thread");
        b.wait_for(|e| matches!(e, Event::Signatures(..)));
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.as_deref() == Some("La contraseña no es correcta")));
        b.paint();
        for c in "prueba".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.app.make(Action::Dialog(Act::Accept));
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        b.wait_for(|e| matches!(e, Event::Signatures(..)));
        b.wait();
        b.wait_for(|e| matches!(e, Event::Signatures(..)));
        let r = ::signatures::verify(&std::fs::read(&p).unwrap(), None, ::signatures::date::now());
        assert_eq!(r.worst(), Some(Status::Valid), "{r:?}");
        assert!(r.signatures[0].uncovered.is_empty());
        assert_eq!(report(&b).and_then(Report::worst), Some(Status::Valid));
        assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.starts_with(&format!("Firmado por {SIGNER}"))));
    }

    #[test]
    fn signing_needs_a_saved_document() {
        let d = testdir::TempDir::new("firmar-cambios");
        let p = d.path().join("carta.odt");
        std::fs::write(&p, odt("Hola")).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        let c = b.app.content;
        b.click(c[0] + c[2] / 2., c[1] + 200.);
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        assert!(b.app.tabs[0].is_modified());
        assert!(b.app.make(Action::Signing(Op::Sign)).is_none());
        assert_eq!(b.app.tabs[0].note.as_deref(), Some("Guarda los cambios antes de firmar el documento"));
    }

    #[test]
    fn saving_a_change_asks_and_removes_the_signatures() {
        let d = testdir::TempDir::new("guardar-firmado");
        let p = d.path().join("firmado.odt");
        std::fs::write(&p, SIGNED).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        // Unchanged, Save As in its own format keeps the very same file.
        let copy = d.path().join("copia.odt");
        let id = b.app.tabs[0].id;
        b.app.handle_event(Event::Save(id, Some(copy.clone())));
        assert_eq!(std::fs::read(&copy).unwrap(), SIGNED);
        assert_eq!(b.app.tabs[0].path, copy);
        let c = b.app.content;
        b.click(c[0] + c[2] / 2., c[1] + 200.);
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        assert!(b.app.tabs[0].is_modified());
        b.app.make(Action::Save);
        assert!(b.app.prompt.is_some(), "{:?}", b.app.tabs[0].note);
        assert_eq!(std::fs::read(&copy).unwrap(), SIGNED, "nothing is written before the answer");
        b.app.prompt = None;
        b.app.make(Action::Signing(Op::SaveAnyway));
        let saved = std::fs::read(&copy).unwrap();
        assert!(saved != SIGNED && !::signatures::is_signed(&saved), "{:?}", b.app.tabs[0].note);
        assert!(report(&b).is_none() && !b.app.tabs[0].is_modified());
    }

    #[test]
    fn a_signed_docx_is_saved_without_its_signatures() {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        e.write((s, s), "Hola", &[]).unwrap();
        let id = ::signatures::pkcs12::open(P12, "prueba").unwrap();
        let o = ::signatures::odf::Options { now: ::signatures::date::now(), ..Default::default() };
        let signed = ::signatures::sign(&e.bytes().unwrap(), &id, &o).unwrap();
        let d = testdir::TempDir::new("docx-firmado");
        let p = d.path().join("carta.docx");
        std::fs::write(&p, &signed).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert_eq!(report(&b).and_then(Report::worst), Some(Status::Valid), "{:?}", report(&b));
        let c = b.app.content;
        b.click(c[0] + c[2] / 2., c[1] + 200.);
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        b.app.make(Action::Save);
        assert!(b.app.prompt.take().is_some());
        b.app.make(Action::Signing(Op::SaveAnyway));
        let saved = std::fs::read(&p).unwrap();
        assert!(saved != signed && !::signatures::is_signed(&saved), "{:?}", b.app.tabs[0].note);
        assert!(ooxml::Package::from_bytes(saved).is_ok());
    }

    #[test]
    fn saving_as_itself_or_in_another_format_keeps_or_asks() {
        let d = testdir::TempDir::new("guardar-como-firmado");
        let p = d.path().join("firmado.odt");
        std::fs::write(&p, SIGNED).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        let id = b.app.tabs[0].id;
        // Over itself, unchanged: the file stays as it is.
        b.app.handle_event(Event::Save(id, Some(p.clone())));
        assert_eq!(std::fs::read(&p).unwrap(), SIGNED);
        // In another format, unchanged: asked first.
        let docx = d.path().join("firmado.docx");
        b.app.handle_event(Event::Save(id, Some(docx.clone())));
        assert!(b.app.prompt.take().is_some() && !docx.exists());
        b.app.make(Action::Signing(Op::SaveAnyway));
        assert!(docx.exists() && !::signatures::is_signed(&std::fs::read(&docx).unwrap()));
    }

    /// What says that the first file is being edited here does not stay behind.
    #[test]
    fn saving_a_signed_one_with_another_name_lets_go_of_the_first() {
        let d = testdir::TempDir::new("sign-lets-go");
        let (p, other) = (d.join("a.odt"), d.join("b.odt"));
        std::fs::write(&p, SIGNED).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        let lock = crate::file_lock::beside(&p).unwrap();
        let wait = |on: bool| {
            let start = std::time::Instant::now();
            while lock.exists() != on {
                assert!(start.elapsed().as_secs() < 20, "{on}");
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        // It was changed, and that undone.
        crate::file_lock::edited(&p);
        wait(true);
        let id = b.app.tabs[0].id;
        b.app.save_to(id, other.clone());
        assert!(b.app.tabs[0].path == other && std::fs::read(&other).unwrap() == SIGNED);
        wait(false);
    }
    /// The copy of one without changes keeps its signatures, and the names in it are told.
    #[test]
    fn a_signed_copy_says_that_it_names_somebody() {
        let d = testdir::TempDir::new("firmado-nombres");
        let id = ::signatures::pkcs12::open(P12, "prueba").unwrap();
        let o = ::signatures::odf::Options { now: ::signatures::date::now(), ..Default::default() };
        let who = ooxml::properties::Properties { author: "Zutana Gil".into(), ..Default::default() };
        let b = ::signatures::sign(&ooxml::properties::set_in_odf(odt("Hola"), &who).unwrap(), &id, &o).unwrap();
        for (private, copying) in [(false, false), (true, false), (true, true)] {
            let (p, other) = (d.join("a.odt"), d.join(format!("b {private} {copying}.odt")));
            std::fs::write(&p, &b).unwrap();
            let mut t = Bench::new();
            open(&mut t, &p);
            let id = t.app.tabs[0].id;
            crate::settings::PRIVATE_HERE.set(private);
            if copying {
                t.app.save_copy_to(id, other.clone());
            } else {
                t.app.save_to(id, other.clone());
            }
            let told = |t: &Bench| t.app.tabs[0].note.as_ref().is_some_and(|n| n.contains(crate::formats::STILL_THERE));
            let first = told(&t);
            // Over itself too.
            t.app.save_to(id, t.app.tabs[0].path.clone());
            crate::settings::PRIVATE_HERE.set(false);
            assert_eq!([first, told(&t)], [private; 2], "{:?}", t.app.tabs[0].note);
            assert!(std::fs::read(&other).unwrap() == b);
            // From the command line.
            let mut t = Bench::new();
            open(&mut t, &p);
            crate::settings::PRIVATE_HERE.set(private);
            let lost = t.app.convert_to(&d.join(format!("c {private} {copying}.odt")));
            crate::settings::PRIVATE_HERE.set(false);
            assert_eq!(lost.unwrap(), if private { vec![crate::formats::STILL_THERE] } else { vec![] });
        }
    }
    #[test]
    fn a_check_that_fails_says_the_signatures_cannot_be_read() {
        let r = guarded(|| panic!("a strange file"));
        assert_eq!(summary(&r), "Las firmas digitales del documento no se pueden leer");
    }

    #[test]
    fn weak_and_invalid_certificates_are_said() {
        let r = ::signatures::verify(SIGNED, None, ::signatures::date::now());
        let mut w = r.clone();
        w.signatures[0].weak = true;
        assert_eq!(summary(&w), format!("Firmado por {SIGNER}: firma válida, con un algoritmo débil"));
        let mut u = r.clone();
        u.signatures[0].trust = Trust::Untrusted(::signatures::trust::Reason::WrongUsage);
        assert_eq!(summary(&u), format!("Firmado por {SIGNER}: firma válida, certificado no válido"));
        assert_eq!(summary(&r), format!("Firmado por {SIGNER}: firma válida, certificado no comprobado"));
    }

    const PDF: &[u8] = include_bytes!("../../../pdf_import/tests/fixtures/libreoffice-draw.pdf");

    fn signed_pdf() -> Vec<u8> {
        let id = ::signatures::pkcs12::open(P12, "prueba").unwrap();
        let o = ::signatures::odf::Options { now: ::signatures::date::now(), description: Some("Conforme".into()), ..Default::default() };
        ::signatures::sign(PDF, &id, &o).unwrap()
    }

    /// Handles events until `ready` holds.
    fn until(b: &mut Bench, ready: impl Fn(&App) -> bool) {
        let t = std::time::Instant::now();
        while !ready(&b.app) {
            assert!(t.elapsed() < std::time::Duration::from_secs(30), "{:?}", b.app.tabs[0].note);
            b.wait_event();
        }
    }

    #[test]
    fn a_signed_pdf_says_so_and_whose_signatures_they_are() {
        let d = testdir::TempDir::new("pdf-firmado");
        let p = d.path().join("firmado.pdf");
        std::fs::write(&p, signed_pdf()).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert_eq!(b.app.tabs[0].note.as_deref(), Some(format!("Firmado por {SIGNER}: firma válida, certificado no comprobado").as_str()));
        let r = report(&b).unwrap();
        assert!(r.pdf && r.worst() == Some(Status::Valid));
        assert_eq!(b.app.signatures_summary().as_deref(), b.app.tabs[0].note.as_deref());
        assert!(!b.app.signatures_pending());
        let menu: Vec<String> = b.app.signing_menu().iter().map(|c| format!("{c:?}")).collect();
        assert!(menu.iter().any(|m| m.contains("Firmar PDF existente")) && menu.iter().any(|m| m.contains("Exportar como PDF firmado")), "{menu:?}");
        b.app.make(Action::Signing(Op::Show));
        assert!(b.app.dialog.is_some());
        b.paint();
        // A change in a later update: modified.
        let mut x = std::fs::read(&p).unwrap();
        let prev = String::from_utf8_lossy(&x).rsplit("startxref").next().unwrap().split_whitespace().next().unwrap().to_string();
        let at = x.len();
        x.extend_from_slice(b"1 0 obj\n<</Type/Page/Parent 18 0 R/MediaBox[0 0 10 10]>>\nendobj\n");
        let xref = x.len();
        x.extend_from_slice(format!("xref\n1 1\n{at:010} 00000 n \ntrailer\n<</Size 60/Root 41 0 R/Prev {prev}>>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
        std::fs::write(&p, x).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert_eq!(b.app.tabs[0].note.as_deref(), Some(format!("Firmado por {SIGNER}: el documento se modificó después de firmarlo").as_str()));
        // Editing the drawing and saving it does not ask about the signatures: the PDF keeps them.
        assert!(!b.app.signing_holds(&d.path().join("x.odg")));
    }

    #[test]
    fn a_signature_taken_out_of_a_pdf_is_told() {
        let d = testdir::TempDir::new("pdf-sin-firma");
        let p = d.path().join("manipulado.pdf");
        // The catalog as it was before signing: without the form.
        let mut x = signed_pdf();
        let object = |b: &[u8]| {
            let s = String::from_utf8_lossy(b).into_owned();
            let i = s.rfind("\n41 0 obj").unwrap();
            s[i + 1..i + s[i..].find("endobj").unwrap() + 7].to_string()
        };
        assert!(object(&x).contains("/AcroForm") && !object(PDF).contains("/AcroForm"));
        let prev = String::from_utf8_lossy(&x).rsplit("startxref").next().unwrap().split_whitespace().next().unwrap().to_string();
        let at = x.len();
        x.extend_from_slice(object(PDF).as_bytes());
        let xref = x.len();
        x.extend_from_slice(format!("xref\n41 1\n{at:010} 00000 n \ntrailer\n<</Size 60/Root 41 0 R/Prev {prev}>>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
        std::fs::write(&p, x).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert_eq!(b.app.tabs[0].note.as_deref(), Some(REMOVED));
        assert_eq!(b.app.signatures_summary().as_deref(), Some(REMOVED));
        b.app.make(Action::Signing(Op::Show));
        b.paint();
        assert!(b.app.dialog.is_some());
    }

    #[test]
    fn what_was_added_is_said_besides_the_certificate() {
        let mut r = ::signatures::verify(&signed_pdf(), None, ::signatures::date::now());
        r.signatures[0].added = Added::Other;
        assert_eq!(summary(&r), format!("Firmado por {SIGNER}: firma válida, certificado no comprobado; después se añadió algo al PDF"));
    }

    #[test]
    fn the_mark_of_a_signature_is_found_between_two_pieces() {
        let d = testdir::TempDir::new("pdf-trozos");
        let p = d.path().join("x");
        for at in [0, (1 << 20) - 10, (1 << 20) - 5, (1 << 20) - 1, 1 << 20, (2 << 20) - 15] {
            let mut b = vec![b' '; at];
            b.extend_from_slice(b"/ByteRange");
            std::fs::write(&p, &b).unwrap();
            assert!(has_byte_range(&p).unwrap(), "{at}");
            b.pop();
            std::fs::write(&p, &b).unwrap();
            assert!(!has_byte_range(&p).unwrap(), "{at}");
        }
        // A signed PDF of more than one piece: a comment makes the document longer.
        let mut big = PDF.to_vec();
        big.extend_from_slice(b"%");
        big.resize(big.len() + (3 << 20), b' ');
        let tail = PDF.windows(9).rposition(|w| w == b"startxref").unwrap();
        big.push(b'\n');
        big.extend_from_slice(&PDF[tail..]);
        let id = ::signatures::pkcs12::open(P12, "prueba").unwrap();
        let o = ::signatures::odf::Options { now: ::signatures::date::now(), ..Default::default() };
        std::fs::write(&p, ::signatures::sign(&big, &id, &o).unwrap()).unwrap();
        assert_eq!(verify_pdf(&p).worst(), Some(Status::Valid));
    }

    fn pdf_of(objs: &[&str]) -> Vec<u8> {
        let mut b = b"%PDF-1.7\n".to_vec();
        let mut offs = vec![];
        for (i, o) in objs.iter().enumerate() {
            offs.push(b.len());
            b.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let x = b.len();
        b.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offs {
            b.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        b.extend_from_slice(format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{x}\n%%EOF\n", objs.len() + 1).as_bytes());
        b
    }
    /// A page put behind more entries than are read is not shown here, and others do show it.
    #[test]
    fn pages_that_are_not_read_are_told_before_signing() {
        let d = testdir::TempDir::new("pdf-escondida");
        let p = d.path().join("contrato.pdf");
        let page = "<</Type/Page/Parent 2 0 R/Contents 4 0 R>>";
        let pages = format!("<</Type/Pages/Kids[3 0 R {} 5 0 R]/Count 2/MediaBox[0 0 612 792]>>", "null ".repeat(20_000));
        std::fs::write(&p, pdf_of(&["<</Type/Catalog/Pages 2 0 R>>", &pages, page, "<</Length 10>>\nstream\n0 0 m 9 9 l\nendstream", page])).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        // Reading it already says so, and signing it says it again.
        assert!(b.app.tabs[0].warnings.iter().any(|w| w.contains("se ha dejado fuera una parte")), "{:?}", b.app.tabs[0].warnings);
        assert!(b.app.make(Action::Signing(Op::Sign)).is_none());
        b.wait_for(|e| matches!(e, Event::Signatures(_, Message::Inspected(Some((f, _)))) if f == &[pdf_import::signed::Unseen::NotRead]));
        assert!(b.app.dialog.is_some(), "{:?}", b.app.tabs[0].note);
    }

    /// The same of a page that is read, but not all that it draws; although another PDF has been read since, or it
    /// is not kept.
    #[test]
    fn a_page_drawn_in_part_is_told_before_signing() {
        use pdf_import::signed::Unseen;
        let d = testdir::TempDir::new("pdf-incompleto");
        let made = |name: &str, content: &str| {
            let p = d.path().join(name);
            let c = format!("<</Length {}>>\nstream\n{content}\nendstream", content.len());
            std::fs::write(&p, pdf_of(&["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>", "<</Type/Page/Parent 2 0 R/Contents 4 0 R>>", &c])).unwrap();
            p
        };
        let good = made("bueno.pdf", "0 0 m 9 9 l S");
        // More than the importer takes, and more than the drawing does.
        let long = made("largo.pdf", &"9 9 m 9 99 l S 5 5 2 2 re f\n".repeat(30_001));
        let shapes = made("formas.pdf", &"9 9 m 9 99 l S 5 5 2 2 re f\n".repeat(11_000));
        for (p, forget) in [(&long, false), (&shapes, false), (&shapes, true)] {
            let mut b = Bench::new();
            open(&mut b, p);
            open(&mut b, &good);
            if forget {
                crate::pdf_open::forget(p);
            }
            assert!(b.app.make(Action::Signing(Op::Sign)).is_none());
            b.wait_for(|e| matches!(e, Event::Signatures(_, Message::Inspected(Some((f, _)))) if f.is_empty()));
            b.app.choose(0);
            assert!(b.app.make(Action::Signing(Op::Sign)).is_none());
            b.wait_for(|e| matches!(e, Event::Signatures(_, Message::Inspected(Some((f, _)))) if f == &[Unseen::NotRead]));
            assert!(b.app.dialog.is_some(), "{:?}", b.app.tabs[0].note);
        }
    }

    #[test]
    fn what_other_readers_show_is_told_before_signing_a_pdf() {
        let d = testdir::TempDir::new("pdf-anotado");
        let p = d.path().join("anotado.pdf");
        let objs = [
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>",
            "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Annots[5 0 R]>>",
            "<</Length 10>>\nstream\n0 0 m 9 9 l\nendstream",
            "<</Type/Annot/Subtype/Stamp/Rect[300 600 500 650]/AP<</N 6 0 R>>>>",
            "<</Type/XObject/Subtype/Form/BBox[0 0 200 50]/Length 0>>\nstream\n\nendstream",
        ];
        std::fs::write(&p, pdf_of(&objs)).unwrap();
        let mut bench = Bench::new();
        open(&mut bench, &p);
        assert!(bench.app.make(Action::Signing(Op::Sign)).is_none());
        bench.wait_for(|e| matches!(e, Event::Signatures(_, Message::Inspected(_))));
        assert!(bench.app.dialog.is_some(), "{:?}", bench.app.tabs[0].note);
        bench.paint();
        bench.app.make(Action::Dialog(Act::Accept));
        let id = bench.app.tabs[0].id;
        let Some(WindowCommand::Certificate { .. }) = bench.app.handle_event(Event::Signatures(id, Message::SignAnyway)) else { panic!("asks for a certificate") };
    }

    #[test]
    fn an_unsigned_pdf_is_signed_as_it_is() {
        let d = testdir::TempDir::new("pdf-firmar");
        let (p, cert) = (d.path().join("carta.pdf"), d.path().join("yo.p12"));
        std::fs::write(&p, PDF).unwrap();
        std::fs::write(&cert, P12).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert!(report(&b).is_none());
        // From the dialog of its signatures.
        b.app.make(Action::Signing(Op::Show));
        b.app.make(Action::Dialog(Act::Accept));
        assert!(b.app.dialog.is_none());
        b.wait_for(|e| matches!(e, Event::Signatures(_, Message::SignPdf)));
        // Nothing to tell about this PDF: the certificate is asked for once it is looked at.
        b.wait_for(|e| matches!(e, Event::Signatures(_, Message::Inspected(Some((f, _)))) if f.is_empty()));
        assert!(b.app.dialog.is_none());
        let id = b.app.tabs[0].id;
        let Some(WindowCommand::Certificate { .. }) = b.app.handle_event(Event::Signatures(id, Message::SignAnyway)) else { panic!("asks for a certificate") };
        b.app.handle_event(Event::Signatures(id, Message::Certificate(cert.clone())));
        b.paint();
        for c in "prueba".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.app.make(Action::Dialog(Act::Accept));
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        until(&mut b, |a| a.signing.signing.is_none() && !a.tabs[0].is_loading && a.signing.reports.contains_key(&a.tabs[0].id));
        let signed = std::fs::read(&p).unwrap();
        assert!(signed.starts_with(PDF));
        let r = ::signatures::verify(&signed, None, ::signatures::date::now());
        assert_eq!(r.worst(), Some(Status::Valid), "{r:?}");
        assert_eq!(report(&b).and_then(Report::worst), Some(Status::Valid));
        assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.starts_with(&format!("Firmado por {SIGNER}"))), "{:?}", b.app.tabs[0].note);
        // A changed drawing is not signed: the PDF is signed as it is on disk.
        let c = b.app.content;
        b.click(c[0] + c[2] / 2., c[1] + 200.);
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        if b.app.tabs[0].is_modified() {
            assert!(b.app.make(Action::Signing(Op::Sign)).is_none());
            assert_eq!(b.app.tabs[0].note.as_deref(), Some("Deshaz los cambios antes de firmar el PDF: se firma el archivo tal como está"));
        }
    }

    #[test]
    fn any_document_is_exported_as_a_signed_pdf() {
        let d = testdir::TempDir::new("exportar-firmado");
        let (p, cert, out) = (d.path().join("carta.odt"), d.path().join("yo.p12"), d.path().join("carta firmada.pdf"));
        std::fs::write(&p, odt("Hola")).unwrap();
        std::fs::write(&cert, P12).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        b.app.make(Action::Signing(Op::ExportSigned));
        let Some(WindowCommand::SaveAs { id, purpose, pdf: true, .. }) = b.app.key(Key::Enter, Mods::default(), None) else { panic!("asks for the file") };
        assert_eq!(purpose, super::super::SavePurpose::SignedPdf);
        // Without the extension, it gets it.
        let Some(WindowCommand::Certificate { .. }) = b.app.handle_event(purpose.answer(id, Some(d.path().join("carta firmada")))) else { panic!("asks for the certificate") };
        b.app.handle_event(Event::Signatures(id, Message::Certificate(cert.clone())));
        assert!(b.app.dialog.is_some());
        b.paint();
        for c in "prueba".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.app.make(Action::Dialog(Act::Accept));
        until(&mut b, |a| a.tabs[0].note.as_deref().is_some_and(|n| n.starts_with("Exportado")));
        assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.starts_with("Exportado y firmado")), "{:?}", b.app.tabs[0].note);
        let r = ::signatures::verify(&std::fs::read(&out).unwrap(), None, ::signatures::date::now());
        assert_eq!(r.worst(), Some(Status::Valid), "{r:?}");
        assert_eq!(r.signatures[0].signer, SIGNER);
        // A plain export afterwards is not signed.
        b.app.make(Action::ExportPdf);
        let Some(WindowCommand::SaveAs { purpose, .. }) = b.app.key(Key::Enter, Mods::default(), None) else { panic!() };
        assert_eq!(purpose, super::super::SavePurpose::Plain);
    }

    #[test]
    fn the_signatures_that_are_not_valid_come_first() {
        let one = ::signatures::verify(SIGNED, None, ::signatures::date::now()).signatures.remove(0);
        let d = testdir::TempDir::new("firmas-orden");
        let p = d.path().join("carta.odt");
        std::fs::write(&p, SIGNED).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        let mut rows = |bad: usize, good: usize| -> Vec<String> {
            let mut report = Report::default();
            for i in 0..good + bad {
                let status = if i < good { Status::Valid } else if i == good { Status::Unsupported } else { Status::Invalid };
                report.signatures.push(Signature { signer: format!("s{i}"), status, ..one.clone() });
            }
            let c = Signatures { id: 0, title: String::new(), report: Some(report), pdf: false };
            b.app.open_dialog(Box::new(Signatures { id: 0, title: String::new(), report: None, pdf: false }), vec![], 0);
            let d = b.app.dialog.take().unwrap();
            c.rows(&d).into_iter().flatten().filter_map(|c| match c {
                Control::Label(s) | Control::Muted(s) => Some(s.to_string()),
                _ => None,
            }).collect()
        };
        let names = |v: &[String]| v.iter().filter(|s| s.starts_with('s') && s[1..].parse::<usize>().is_ok()).cloned().collect::<Vec<_>>();
        // Two that are not, after the twenty that used to fill the window.
        let v = rows(2, 20);
        assert_eq!(names(&v)[..3], ["s21", "s20", "s0"]);
        assert!(v.contains(&"Y 2 firmas más".to_string()) && !v.iter().any(|s| s.starts_with("De las que no")), "{v:?}");
        let v = rows(21, 5);
        assert!(v.contains(&"Y 6 firmas más".to_string()) && v.contains(&"De las que no se muestran, 1 no es válida o no se sabe comprobar".to_string()));
        assert!(rows(23, 0).contains(&"De las que no se muestran, 3 no son válidas o no se saben comprobar".to_string()));
        assert_eq!(names(&rows(0, 3)), ["s0", "s1", "s2"]);
    }

    #[test]
    fn summaries() {
        let r = Report { problem: Some("x".into()), ..Default::default() };
        assert_eq!(summary(&r), "Las firmas digitales del documento no se pueden leer");
        assert_eq!(short(&"a".repeat(500)).chars().count(), MAX_NAME + 1);
        assert_eq!(when(0, true), "1970-01-01 00:00");
    }
}
