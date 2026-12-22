//! Digital signatures of the open document (crate `signatures`): checked in the background once
//! it has been read, shown in a dialog, made with a .p12 certificate, and removed, after asking,
//! when a changed document is saved.
use super::dialog::{Content, Control, Dialog};
use super::file::Prompt;
use super::{bar, stamp, Action, App, Event, EventSender, View, WindowCommand};
use ::signatures::{Report, Signature, Status, Trust};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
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
}

#[derive(Default)]
pub(super) struct State {
    reports: HashMap<u64, Report>,
    /// Where the tab was going to be saved when it was asked whether to remove the signatures.
    held: Option<(u64, PathBuf)>,
    /// Tab whose signatures may be removed now.
    agreed: Option<u64>,
    /// A signature is being made for that tab.
    signing: Option<u64>,
}

/// Run by the reader once the file has been shown: an unsigned document only costs reading
/// the list of its entries, and nothing is sent for one that is not a package.
pub(super) fn probe(id: u64, path: &Path, em: &EventSender, closed: &AtomicBool) {
    if closed.load(Relaxed) || !signable(path) || !is_package(path) {
        return;
    }
    let r = guarded(|| if ::signatures::file_is_signed(path) { verify_file(path) } else { Report::default() });
    if !closed.load(Relaxed) {
        em(Event::Signatures(id, Message::Checked(r)));
    }
}

/// The check, and if it ever failed in a way not foreseen, a report that says the signatures
/// could not be read (never one that says "not signed").
fn guarded(f: impl FnOnce() -> Report) -> Report {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Report { problem: Some(String::new()), ..Default::default() })
}

fn is_package(path: &Path) -> bool {
    use std::io::Read;
    let mut b = [0; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut b)).is_ok() && &b == b"PK\x03\x04"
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

/// What could not be signed, in words for the bar.
fn failed(e: ::signatures::Error) -> String {
    let s = match e {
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
    title: String,
    report: Option<Report>,
}
impl Content for Signatures {
    fn title(&self) -> String {
        trf!("Firmas digitales de «{}»", self.title)
    }
    fn width(&self) -> f32 {
        560.
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![];
        let Some(r) = self.report.as_ref().filter(|r| r.is_signed()) else {
            v.push(vec![Control::Label("Este documento no tiene firmas digitales".into())]);
            v.push(vec![Control::Muted("Para firmarlo: Archivo > Firmar digitalmente…".into())]);
            return v;
        };
        if r.problem.is_some() && r.signatures.is_empty() {
            v.push(vec![Control::Label("Las firmas digitales del documento no se pueden leer".into())]);
        }
        let now = ::signatures::date::now();
        for s in r.signatures.iter().take(MAX_SHOWN) {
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
        }
        if r.signatures.len() > MAX_SHOWN {
            v.push(vec![Control::Muted(trf!("Y {} firmas más", r.signatures.len() - MAX_SHOWN))]);
        }
        if r.skipped > 0 {
            v.push(vec![Control::Muted(trf!("Y {} firmas más que no se comprueban", r.skipped))]);
        }
        v.push(vec![Control::Muted("No se comprueba si algún certificado se ha revocado: RustyOffice no se conecta a la red para ello.".into())]);
        v
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}

/// The password of the certificate, and a comment.
struct Sign {
    id: u64,
    certificate: PathBuf,
}
impl Content for Sign {
    fn title(&self) -> String {
        "Firmar digitalmente".into()
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let name = self.certificate.file_name().unwrap_or_default().to_string_lossy();
        vec![
            vec![Control::Muted(trf!("Certificado: {}", short(&name)))],
            vec![Control::Label("Contraseña".into()), Control::Key { id: PASSWORD, width: 300. }],
            vec![Control::Label("Comentario".into()), Control::TextField { id: COMMENT, width: 300. }],
            vec![Control::Muted("La contraseña no se guarda. El documento se guarda firmado en su sitio.".into())],
        ]
    }
    fn button(&self) -> Option<&'static str> {
        Some("Firmar")
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let pw = super::password::take(d, PASSWORD);
        let b = match std::fs::metadata(&self.certificate) {
            Ok(m) if m.len() <= MAX_CERTIFICATE => std::fs::read(&self.certificate).map_err(|e| e.to_string())?,
            Ok(_) => return Err("Ese archivo no es un certificado".into()),
            Err(e) => return Err(e.to_string()),
        };
        let comment = d.text(COMMENT).trim().to_string();
        let path = app.tabs.iter().find(|p| p.id == self.id).map(|p| p.path.clone()).ok_or("La pestaña ya no está abierta")?;
        app.signing.signing = Some(self.id);
        if let Some(p) = app.tabs.iter_mut().find(|p| p.id == self.id) {
            p.note = Some("Firmando el documento…".into());
        }
        let (em, tab, certificate) = (app.sender.clone(), self.id, self.certificate.clone());
        // Opening the certificate may take a second or two (its key derivation): not here.
        std::thread::spawn(move || {
            // Whatever happens in there, the tab must hear back, or signing stays taken.
            let (em2, certificate2) = (em.clone(), certificate.clone());
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || sign_in_thread(b, pw, comment, path, em, tab, certificate))).is_err() {
                em2(Event::Signatures(tab, Message::Signed(Err(crate::lang::tr("RustyOffice no sabe leer ese certificado").to_string()), String::new(), certificate2)));
            }
        });
        Ok(())
    }
    fn cancel(&mut self, _: &mut App, d: &mut Dialog) {
        super::password::wipe(d);
    }
}

fn sign_in_thread(b: Vec<u8>, pw: encryption::Password, comment: String, path: PathBuf, em: EventSender, tab: u64, certificate: PathBuf) {
    let id = match ::signatures::pkcs12::open(&b, pw.as_str()) {
        Ok(id) => id,
        Err(::signatures::Error::WrongPassword) => return em(Event::Signatures(tab, Message::WrongPassword(certificate))),
        Err(_) => return em(Event::Signatures(tab, Message::Signed(Err(crate::lang::tr("RustyOffice no sabe leer ese certificado").to_string()), String::new(), certificate))),
    };
    drop(pw);
    let now = ::signatures::date::now();
    let signer = id.cert.subject.display();
    let r = if id.cert.valid_at(now) {
        let o = ::signatures::odf::Options { description: (!comment.is_empty()).then_some(comment), now, utc_offset: ooxml::local_utc_offset(now) };
        std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| ::signatures::sign(&b, &id, &o).map_err(failed))
    } else {
        Err(crate::lang::tr("el certificado ha caducado o aún no es válido").to_string())
    };
    // The key goes as soon as it is not needed.
    drop(id);
    em(Event::Signatures(tab, Message::Signed(r, signer, certificate)));
}

impl App {
    /// The entries of the File menu.
    pub(super) fn signing_menu(&self) -> Vec<bar::Choice> {
        let Some(p) = self.tabs.get(self.current).filter(|p| matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_)) && !p.path.as_os_str().is_empty()) else { return vec![] };
        if !signable(&p.path) {
            return vec![];
        }
        vec![bar::op("Firmas digitales…", "", Action::Signing(Op::Show)), bar::op("Firmar digitalmente…", "", Action::Signing(Op::Sign))]
    }

    pub(super) fn signing_action(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::Show => {
                let p = self.tabs.get(self.current)?;
                let d = Signatures { title: p.title.clone(), report: self.signing.reports.get(&p.id).cloned() };
                self.open_dialog(Box::new(d), vec![], 0);
                None
            }
            Op::Sign => self.request_certificate(),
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
        let p = self.tabs.get(self.current)?;
        let refuse = if p.is_loading {
            Some("Espera a que termine de leerse")
        } else if p.is_modified() {
            Some("Guarda los cambios antes de firmar el documento")
        } else if p.password.is_some() {
            Some("Un documento con contraseña no se puede firmar todavía")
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
        let last = crate::settings::current().value(CERTIFICATE_KEY).map(PathBuf::from);
        Some(WindowCommand::Certificate { id: p.id, folder: last.as_deref().and_then(Path::parent).map(Path::to_path_buf) })
    }

    pub(super) fn signing_event(&mut self, id: u64, m: Message) -> Option<WindowCommand> {
        let ids: Vec<u64> = self.tabs.iter().map(|p| p.id).collect();
        self.signing.reports.retain(|k, _| ids.contains(k));
        let i = self.tabs.iter().position(|p| p.id == id)?;
        match m {
            Message::Checked(r) if r.is_signed() => {
                self.tabs[i].note = Some(summary(&r));
                self.signing.reports.insert(id, r);
            }
            Message::Checked(_) => {
                self.signing.reports.remove(&id);
            }
            Message::Certificate(c) => self.ask_password(i, c, false),
            Message::WrongPassword(c) => {
                self.signing.signing = None;
                self.tabs[i].note = None;
                self.ask_password(i, c, true);
            }
            Message::Signed(r, signer, certificate) => {
                self.signing.signing = None;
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
            }
        }
        None
    }

    fn ask_password(&mut self, i: usize, certificate: PathBuf, wrong: bool) {
        let id = self.tabs[i].id;
        self.choose(i);
        self.open_dialog(Box::new(Sign { id, certificate }), vec![(PASSWORD, String::new()), (COMMENT, String::new())], PASSWORD);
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
        let signed = self.signing.reports.get(&p.id).is_some_and(Report::is_signed);
        let ext = |x: &Path| x.extension().map(|e| e.to_string_lossy().to_lowercase());
        // Unchanged in its own format the file is copied as it is (`signing_copy`); in another
        // format the signatures cannot go along either.
        let other_format = ext(path) != ext(&p.path);
        if !signed || !(p.is_modified() || other_format) || self.signing.agreed == Some(p.id) || self.shared.files.copying || !signable(path) {
            return false;
        }
        let detail = if p.is_modified() {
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
        let busy = self.wants_pdf || self.tabs.iter().enumerate().any(|(j, q)| j != i && q.path == path);
        if busy || !self.signing.reports.get(&id).is_some_and(Report::is_signed) || p.is_modified() || p.password.is_some() || ext(path) != ext(&p.path) || stamp(&p.path) != p.stamp {
            return None;
        }
        if path == p.path {
            // Over itself: it already is that file.
            self.tabs[i].note = Some("Guardado".into());
            return Some(None);
        }
        let copying = self.shared.files.copying;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let r = std::fs::read(&p.path).map_err(|e| e.to_string()).and_then(|b| ooxml::save_atomic(path, &b).map_err(|e| e.to_string()));
        let p = &mut self.tabs[i];
        match r {
            Ok(()) if copying => p.note = Some(trf!("Copia guardada en {}", name)),
            Ok(()) => {
                crate::recent::record(path);
                (p.path, p.title, p.stamp) = (path.to_path_buf(), name, stamp(path));
                p.note = Some("Guardado".into());
            }
            Err(e) => p.note = Some(trf!("No se ha guardado: {}", e)),
        }
        Some(None)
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
        assert!(b.app.signing_menu().len() == 2);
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

    #[test]
    fn summaries() {
        let r = Report { problem: Some("x".into()), ..Default::default() };
        assert_eq!(summary(&r), "Las firmas digitales del documento no se pueden leer");
        assert_eq!(short(&"a".repeat(500)).chars().count(), MAX_NAME + 1);
        assert_eq!(when(0, true), "1970-01-01 00:00");
    }
}
