//! Passwords in the interface: asking for one to open a protected file, «Guardar con
//! contraseña…» (Save As, then the password, as LibreOffice does) and «Quitar la contraseña».
//! What is typed goes from the masked field to the tab (`Pestana::password`) and the key ring
//! of `crate::encrypted`, and the field is wiped.
use super::archivo::Pregunta;
use super::dialogo::{Contenido, Control, Dialogo};
use super::*;
use crate::encrypted::{Protection, NEEDS_TEXT, WRONG_TEXT};
use encryption::Password;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    /// Type the password of the file in the current tab.
    Prompt,
    /// Save As, and then ask for the password for the new file.
    SaveAs,
    /// Save the file again without a password.
    Remove,
    /// The answer to «this format has no password»: save the copy in the clear anyway.
    SavePlain,
}

/// Passwords waiting for a save, and what protected documents leave behind.
#[derive(Default)]
pub(super) struct State {
    /// Tabs whose next Save As answer asks for a password.
    ask: Vec<u64>,
    /// The password chosen for the next save of a tab.
    pending: Vec<(u64, Password)>,
    /// A copy of a protected tab in a format without encryption, waiting for the answer:
    /// tab, path, and whether it was «Exportar a PDF».
    plain: Option<(u64, PathBuf, bool)>,
    /// That copy was confirmed: the next answer for the tab goes on.
    confirmed: Option<u64>,
    /// PDFs of protected documents made for the viewer, in the cache: removed with their tab
    /// (by its file) or when the application ends.
    printed: Vec<(PathBuf, PathBuf)>,
}

impl Drop for State {
    fn drop(&mut self) {
        for (_, f) in self.printed.drain(..) {
            let _ = std::fs::remove_file(&f);
        }
    }
}

const FIELD: u8 = 1;
const REPEAT: u8 = 2;
/// Room for the typed text, so it is not moved (and left behind) while typing.
const ROOM: usize = 256;

/// Takes what was typed in a password field, leaving zeros behind.
fn take(d: &mut Dialogo, id: u8) -> Password {
    let mut s = d.campos.get_mut(&id).map(|c| std::mem::take(&mut c.texto)).unwrap_or_default();
    let p = Password::take(&mut s);
    if let Some(c) = d.campos.get_mut(&id) {
        c.texto.reserve(ROOM);
        c.cur = 0;
        c.ancla = 0;
    }
    p
}

fn wipe(d: &mut Dialogo) {
    for c in d.campos.values_mut() {
        encryption::wipe(&mut c.texto);
        (c.cur, c.ancla) = (0, 0);
    }
}

/// Asks for the password of a file that has one.
struct Prompt {
    name: String,
    path: PathBuf,
}
impl Contenido for Prompt {
    fn titulo(&self) -> String {
        trf!("Contraseña de «{}»", self.name)
    }
    fn ancho(&self) -> f32 {
        440.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Tenue(NEEDS_TEXT.into())],
            vec![Control::Rotulo("Contraseña".into()), Control::Clave { id: FIELD, ancho: 300. }],
        ]
    }
    fn boton(&self) -> Option<&'static str> {
        Some("Abrir")
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let pw = take(d, FIELD);
        if pw.as_str().is_empty() {
            return Err("Escribe la contraseña".into());
        }
        // For the reader; the tab takes it once the file is read with it.
        crate::encrypted::remember(&self.path, Protection { password: pw, whole: false });
        // Read again with it: a wrong one brings this dialog back with a note.
        let Some(i) = app.pestanas.iter().position(|p| p.ruta == self.path) else { return Ok(()) };
        app.elegir(i);
        app.pestanas[i].vista = Vista::Cargando;
        app.recargar();
        Ok(())
    }
    fn cancelar(&mut self, _: &mut App, d: &mut Dialogo) {
        wipe(d);
    }
}

/// The password for the file being saved.
struct SetPassword {
    tab: u64,
    path: PathBuf,
}
impl Contenido for SetPassword {
    fn titulo(&self) -> String {
        "Guardar con contraseña".into()
    }
    fn ancho(&self) -> f32 {
        480.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let rot = |s: &str| vec![Control::Rotulo(s.into())];
        vec![
            vec![
                Control::Columna(170., vec![rot("Contraseña"), rot("Repetir contraseña")]),
                Control::Columna(270., vec![vec![Control::Clave { id: FIELD, ancho: 270. }], vec![Control::Clave { id: REPEAT, ancho: 270. }]]),
            ],
            vec![Control::Tenue("Si la olvidas, no hay forma de recuperar el archivo.".into())],
        ]
    }
    fn boton(&self) -> Option<&'static str> {
        Some("Guardar")
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let (pw, again) = (take(d, FIELD), take(d, REPEAT));
        if pw.as_str().is_empty() {
            d.foco = FIELD;
            return Err("Escribe la contraseña".into());
        }
        if pw.as_str() != again.as_str() {
            d.foco = FIELD;
            return Err("Las contraseñas no coinciden".into());
        }
        app.password.pending.retain(|p| p.0 != self.tab);
        app.password.pending.push((self.tab, pw));
        let o = app.guardar_en(self.tab, self.path.clone());
        // If that save did not happen, the password does not wait for another one.
        app.password.pending.retain(|p| p.0 != self.tab);
        debug_assert!(o.is_none() || matches!(o, Some(Orden2::Salir)));
        Ok(())
    }
    fn cancelar(&mut self, _: &mut App, d: &mut Dialogo) {
        wipe(d);
    }
}

impl App {
    pub(super) fn password_action(&mut self, o: Op) -> Option<Orden2> {
        match o {
            Op::Prompt => {
                self.password_prompt(false);
                None
            }
            Op::SaveAs => {
                let r = self.guardar_como();
                if let Some(Orden2::GuardarComo { id, .. }) = &r {
                    self.password.ask.retain(|x| x != id);
                    self.password.ask.push(*id);
                }
                r
            }
            Op::Remove => self.remove_password(),
            Op::SavePlain => {
                let (id, path, pdf) = self.password.plain.take()?;
                self.password.confirmed = Some(id);
                self.pide_pdf = pdf;
                let r = self.guardar_en(id, path);
                self.password.confirmed = None;
                r
            }
        }
    }
    /// File menu entries.
    pub(super) fn password_menu(&self) -> Vec<barra::Opcion> {
        let Some(p) = self.pestanas.get(self.actual).filter(|p| matches!(p.vista, Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_))) else { return vec![] };
        let mut v = vec![barra::op("Guardar con contraseña…", "", Accion::Password(Op::SaveAs))];
        if p.password.is_some() {
            v.push(barra::op("Quitar la contraseña", "", Accion::Password(Op::Remove)));
        }
        v
    }
    /// The button of the «protected» view.
    pub(super) fn password_button(&self) -> Option<(&'static str, Accion)> {
        match self.vista() {
            Some(Vista::Error(e)) if e == NEEDS_TEXT || e == WRONG_TEXT => Some(("Escribir la contraseña…", Accion::Password(Op::Prompt))),
            _ => None,
        }
    }
    /// A tab was read: if a password opened it, the tab is protected from now on, and the
    /// properties of its ODF package wait in it (saving would otherwise decrypt it again).
    pub(super) fn password_read(&mut self, i: usize) {
        let Some(p) = self.pestanas.get_mut(i) else { return };
        let Some((k, props)) = crate::encrypted::opened(&p.ruta) else { return };
        p.password = Some(k);
        if let (Some(x), None) = (props, &p.props) {
            p.props = Some(Box::new((x, false)));
        }
    }
    /// A tab is closed: its password leaves the key ring, and its PDFs for the viewer go.
    pub(super) fn password_closed(&mut self, p: &Pestana) {
        crate::encrypted::forget(&p.ruta);
        if p.password.is_some() {
            self.password.printed.retain(|(of, f)| of != &p.ruta || std::fs::remove_file(f).is_err() && f.exists());
        }
    }
    /// A PDF for the viewer was made in the cache: if the document is protected, it is
    /// removed with the tab instead of staying there until the cache is cleaned.
    pub(super) fn password_printed(&mut self, id: u64, f: &Path) {
        let Some(p) = self.pestanas.iter().find(|p| p.id == id && p.password.is_some()) else { return };
        self.password.printed.push((p.ruta.clone(), f.to_path_buf()));
    }
    /// A tab could not be read for lack of the right password: it says so and asks for it.
    /// `false` if the failure was something else.
    pub(super) fn password_failed(&mut self, i: usize, e: &str) -> bool {
        let Some((text, wrong)) = crate::encrypted::prompt(e) else { return false };
        let p = &mut self.pestanas[i];
        p.vista = Vista::Error(text.into());
        p.nota = None;
        if i == self.actual && self.dialogo.is_none() {
            self.password_prompt(wrong);
        }
        true
    }
    fn password_prompt(&mut self, wrong: bool) {
        let Some(p) = self.pestanas.get(self.actual).filter(|p| !p.leyendo) else { return };
        let d = Prompt { name: p.titulo.clone(), path: p.ruta.clone() };
        self.abrir_dialogo(Box::new(d), vec![(FIELD, String::new())], FIELD);
        if let Some(d) = self.dialogo.as_mut() {
            d.campos.values_mut().for_each(|c| c.texto.reserve(ROOM));
            if wrong {
                d.nota = Some(WRONG_TEXT.into());
            }
        }
    }
    /// Answer of the Save As dialog: after «Guardar con contraseña…», the password first.
    /// `None`: nothing to do here, the save goes on as usual.
    pub(super) fn password_save_as(&mut self, id: u64, path: &Path) -> Option<Option<Orden2>> {
        let k = self.password.ask.iter().position(|x| *x == id)?;
        self.password.ask.remove(k);
        let i = self.pestanas.iter().position(|p| p.id == id)?;
        self.elegir(i);
        if crate::encrypted::is_plain_format(path) {
            self.anotar(crate::encrypted::NO_ENCRYPTION);
            return Some(None);
        }
        self.abrir_dialogo(Box::new(SetPassword { tab: id, path: path.to_path_buf() }), vec![(FIELD, String::new()), (REPEAT, String::new())], FIELD);
        if let Some(d) = self.dialogo.as_mut() {
            d.campos.values_mut().for_each(|c| c.texto.reserve(ROOM));
        }
        Some(None)
    }
    /// Answer of the Save As dialog for a protected tab: a copy in a format without
    /// encryption (text, web page, CSV, PDF, image) is only made once confirmed.
    pub(super) fn password_plain_copy(&mut self, id: u64, path: &Path) -> Option<Option<Orden2>> {
        if self.password.confirmed == Some(id) {
            return None;
        }
        let p = self.pestanas.iter().find(|p| p.id == id && p.password.is_some())?;
        if !(self.pide_pdf || crate::encrypted::is_plain_format(path)) {
            return None;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.password.plain = Some((id, path.to_path_buf(), std::mem::take(&mut self.pide_pdf)));
        self.pregunta = Some(Pregunta {
            de: Some(p.id),
            texto: trf!("«{}» se guardará sin contraseña", name),
            detalle: "Ese formato no se puede cifrar: cualquiera podrá leer la copia.".into(),
            botones: vec![("Guardar sin contraseña", Accion::Password(Op::SavePlain)), ("Cancelar", Accion::Cancelado)],
        });
        Some(None)
    }
    /// The Save As dialog was cancelled.
    pub(super) fn password_cancelled(&mut self, id: u64) {
        self.password.ask.retain(|x| *x != id);
    }
    /// The password chosen for this save of the current tab, if any.
    pub(super) fn take_pending_password(&mut self) -> Option<Password> {
        let id = self.pestanas.get(self.actual)?.id;
        let k = self.password.pending.iter().position(|p| p.0 == id)?;
        Some(self.password.pending.remove(k).1)
    }
    /// «Ver con LibreOffice» converts in the background through a file in the cache: a
    /// protected document would leave a copy in the clear there, so it is not done.
    pub(super) fn password_blocks_conversion(&mut self) -> bool {
        let Some(p) = self.pestanas.get(self.actual) else { return false };
        let locked = matches!(&p.vista, Vista::Error(e) if e == NEEDS_TEXT || e == WRONG_TEXT);
        if !locked && p.password.is_none() {
            return false;
        }
        self.anotar("Los archivos con contraseña no se pasan a LibreOffice: ábrelo allí directamente");
        true
    }
    /// Saves the file again in place, without its password.
    fn remove_password(&mut self) -> Option<Orden2> {
        // Prepared for editing while the password is still known: it reads the file again.
        if !self.poder_editar() {
            return None;
        }
        let p = self.pestanas.get_mut(self.actual)?;
        let (id, ruta) = (p.id, p.ruta.clone());
        let was = p.password.take()?;
        let r = self.escribir_en(ruta.clone());
        let p = self.pestanas.iter_mut().find(|p| p.id == id)?;
        if crate::encrypted::is_encrypted_file(&ruta) {
            // Not saved: it keeps its password.
            p.password = Some(was);
        } else {
            self.anotar("Guardado sin contraseña");
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::super::pruebas::Banco;
    use super::*;
    use encryption::{odf as eodf, office};

    const STANDARD_DOCX: &[u8] = include_bytes!("../../../encryption/tests/fixtures/standard_libreoffice.docx");
    const WHOLE_ODT: &[u8] = include_bytes!("../../../encryption/tests/fixtures/whole_package_libreoffice.odt");

    /// A folder reached through a link, as /home on Silverblue or /var on macOS: the key
    /// ring must find files by either name. Removed with `done`.
    fn folder(n: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("rustyoffice-password-{n}-{}", std::process::id()));
        let real = base.with_extension("real");
        std::fs::create_dir_all(&real).unwrap();
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&base);
            std::os::unix::fs::symlink(&real, &base).unwrap();
            base
        }
        #[cfg(not(unix))]
        real
    }
    fn done(d: &Path) {
        let _ = std::fs::remove_dir_all(d.with_extension("real"));
        let _ = std::fs::remove_file(d);
        let _ = std::fs::remove_dir_all(d);
    }
    fn odt(text: &str) -> Vec<u8> {
        let mut e = documento::edicion::Editor::en_blanco();
        let s = e.inicio();
        e.escribir((s, s), text, &[]).unwrap();
        odf::texto::de_docx(&e.bytes().unwrap()).unwrap().bytes
    }
    fn odt_text(b: &[u8]) -> String {
        let docx = odf::texto::a_docx(b).unwrap().bytes;
        let f = documento::edicion::Editor::nuevo(docx).unwrap();
        f.logico(f.inicio().p)
    }
    fn type_in(b: &mut Banco, s: &str) {
        // A frame first, as the window always draws one: it lays out the dialog's fields.
        b.pintar();
        for c in s.chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
    }
    fn enter(b: &mut Banco) {
        b.app.tecla(Tecla::Intro, Mods::default(), None);
    }
    fn append(b: &mut Banco, s: &str) {
        let c = b.app.contenido;
        b.clic(c[0] + c[2] / 2., c[1] + 200.);
        b.app.tecla(Tecla::Fin, Mods::default(), None);
        b.app.tecla(Tecla::Letra('x'), Mods::default(), Some(s));
        b.pintar();
    }
    fn open(b: &mut Banco, p: &Path) {
        b.app.abrir(p.to_path_buf());
        b.esperar();
    }

    #[test]
    fn asks_retries_and_saves_encrypted() {
        let d = folder("odt");
        let p = d.join("secreto.odt");
        std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
        let mut b = Banco::nuevo();
        open(&mut b, &p);
        assert!(matches!(b.app.vista(), Some(Vista::Error(e)) if e == crate::encrypted::NEEDS_TEXT));
        assert!(b.app.dialogo.is_some());
        // A wrong one: read again, and the dialog comes back saying so.
        type_in(&mut b, "mala");
        enter(&mut b);
        b.esperar();
        assert_eq!(b.app.dialogo.as_ref().and_then(|d| d.nota.clone()).as_deref(), Some(crate::encrypted::WRONG_TEXT));
        assert!(b.app.pestanas[0].password.is_none());
        type_in(&mut b, "buena");
        enter(&mut b);
        b.esperar();
        assert!(matches!(b.app.vista(), Some(Vista::Word(_))), "{:?}", b.app.pestanas[0].nota);
        assert!(b.app.dialogo.is_none());
        assert!(b.app.pestanas[0].password.is_some());
        // Its properties were read when it was decrypted: saving does not decrypt it again.
        assert!(b.app.pestanas[0].props.as_ref().is_some_and(|x| !x.1));
        // Edited and saved: still encrypted, with the same password and the edit inside.
        append(&mut b, " y adiós");
        b.app.hacer(Accion::Guardar);
        assert!(!b.app.pestanas[0].cambiado(), "{:?}", b.app.pestanas[0].nota);
        let f = std::fs::read(&p).unwrap();
        assert!(eodf::is_encrypted(&f));
        assert_eq!(odt_text(&eodf::decrypt(&f, "buena").unwrap().bytes), "Hola y adiós");
        // The File menu offers to remove it; closing the tab forgets it.
        assert!(b.app.password_menu().iter().any(|o| o.orden == Some(Accion::Password(Op::Remove))));
        b.app.cerrar(0);
        assert!(crate::encrypted::opened(&p).is_none());
        done(&d);
    }

    #[test]
    fn cancel_leaves_the_tab_protected() {
        let d = folder("cancel");
        let p = d.join("x.docx");
        std::fs::write(&p, STANDARD_DOCX).unwrap();
        let mut b = Banco::nuevo();
        open(&mut b, &p);
        b.app.tecla(Tecla::Esc, Mods::default(), None);
        assert!(b.app.dialogo.is_none());
        b.pintar();
        // The view keeps a button to type it later.
        assert!(b.app.zonas.iter().any(|z| z.1 == Accion::Password(Op::Prompt)));
        b.app.hacer(Accion::Password(Op::Prompt));
        type_in(&mut b, "secret");
        enter(&mut b);
        b.esperar();
        assert!(matches!(b.app.vista(), Some(Vista::Word(_))), "{:?}", b.app.vista().map(|_| ()));
        done(&d);
    }

    #[test]
    fn remove_the_password() {
        let d = folder("remove");
        let p = d.join("informe.docx");
        std::fs::write(&p, STANDARD_DOCX).unwrap();
        let mut b = Banco::nuevo();
        open(&mut b, &p);
        type_in(&mut b, "secret");
        enter(&mut b);
        b.esperar();
        assert!(matches!(b.app.vista(), Some(Vista::Word(_))));
        b.app.hacer(Accion::Libreoffice);
        assert!(b.app.pestanas[0].nota.as_deref().is_some_and(|n| n.contains("LibreOffice")), "{:?}", b.app.pestanas[0].nota);
        b.app.hacer(Accion::Password(Op::Remove));
        let f = std::fs::read(&p).unwrap();
        assert!(f.starts_with(b"PK"), "{:?}", b.app.pestanas[0].nota);
        assert!(b.app.pestanas[0].password.is_none() && crate::encrypted::opened(&p).is_none());
        assert!(b.app.password_menu().iter().all(|o| o.orden != Some(Accion::Password(Op::Remove))));
        assert!(documento::Documento::abrir(&p).is_ok());
        done(&d);
    }

    #[test]
    fn save_as_with_a_password() {
        let d = folder("saveas");
        let p = d.join("carta.odt");
        std::fs::write(&p, odt("Hola")).unwrap();
        let mut b = Banco::nuevo();
        open(&mut b, &p);
        let id = b.app.pestanas[0].id;
        // A cancelled Save As does not leave the next one asking.
        assert!(matches!(b.app.hacer(Accion::Password(Op::SaveAs)), Some(Orden2::GuardarComo { .. })));
        b.app.evento(Evento::Guardar(id, None));
        assert!(b.app.password.ask.is_empty());
        assert!(matches!(b.app.hacer(Accion::Password(Op::SaveAs)), Some(Orden2::GuardarComo { .. })));
        let docx = d.join("carta.docx");
        b.app.evento(Evento::Guardar(id, Some(docx.clone())));
        assert!(b.app.dialogo.is_some() && !docx.exists());
        type_in(&mut b, "uno");
        b.app.tecla(Tecla::Tab, Mods::default(), None);
        type_in(&mut b, "dos");
        enter(&mut b);
        assert_eq!(b.app.dialogo.as_ref().and_then(|d| d.nota.clone()).as_deref(), Some("Las contraseñas no coinciden"));
        assert!(!docx.exists());
        type_in(&mut b, "uno");
        b.app.tecla(Tecla::Tab, Mods::default(), None);
        type_in(&mut b, "uno");
        enter(&mut b);
        assert!(b.app.dialogo.is_none());
        let f = std::fs::read(&docx).unwrap();
        assert!(office::is_encrypted_package(&f), "{:?}", b.app.pestanas[0].nota);
        assert!(office::decrypt(&f, "uno").is_ok());
        assert_eq!(b.app.pestanas[0].ruta, docx);
        assert!(b.app.pestanas[0].password.is_some());
        // Saved again in place: it stays encrypted.
        append(&mut b, "!");
        b.app.hacer(Accion::Guardar);
        assert!(office::decrypt(&std::fs::read(&docx).unwrap(), "uno").is_ok(), "{:?}", b.app.pestanas[0].nota);
        // Saved as yet another file: still encrypted, and the old name is not kept.
        let again = d.join("copia.docx");
        b.app.guardar_en(id, again.clone());
        assert!(office::decrypt(&std::fs::read(&again).unwrap(), "uno").is_ok(), "{:?}", b.app.pestanas[0].nota);
        assert!(crate::encrypted::opened(&docx).is_none());
        append(&mut b, "?");
        b.app.hacer(Accion::Guardar);
        assert!(office::decrypt(&std::fs::read(&again).unwrap(), "uno").is_ok(), "{:?}", b.app.pestanas[0].nota);
        b.app.cerrar(0);
        done(&d);
    }

    #[test]
    fn whole_package_odt_keeps_its_scheme() {
        let d = folder("whole");
        let p = d.join("w.odt");
        std::fs::write(&p, WHOLE_ODT).unwrap();
        let mut b = Banco::nuevo();
        open(&mut b, &p);
        type_in(&mut b, "secret");
        enter(&mut b);
        b.esperar();
        assert!(matches!(b.app.vista(), Some(Vista::Word(_))));
        append(&mut b, " más");
        b.app.hacer(Accion::Guardar);
        let f = std::fs::read(&p).unwrap();
        let dec = eodf::decrypt(&f, "secret").unwrap();
        assert_eq!(dec.scheme, eodf::Scheme::WholePackage, "{:?}", b.app.pestanas[0].nota);
        let mut q = ooxml::Paquete::de_bytes(dec.bytes).unwrap();
        assert!(String::from_utf8(q.parte("content.xml").unwrap()).unwrap().contains("más"));
        b.app.cerrar(0);
        done(&d);
    }

    #[test]
    fn another_password_on_disk_keeps_the_tab_protected() {
        let d = folder("other");
        let p = d.join("doc.odt");
        std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
        let mut b = Banco::nuevo();
        open(&mut b, &p);
        type_in(&mut b, "buena");
        enter(&mut b);
        b.esperar();
        assert!(matches!(b.app.vista(), Some(Vista::Word(_))));
        // Another program saves it with another password; the tab reads it again and fails,
        // and keeps showing the version it had, still protected.
        let other = |text: &str| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            std::fs::write(&p, eodf::encrypt(&odt(text), "otra", eodf::Scheme::PerEntry).unwrap()).unwrap();
        };
        other("Otro");
        b.app.comprobar();
        b.esperar();
        assert!(b.app.pestanas[0].password.is_some());
        assert!(matches!(b.app.vista(), Some(Vista::Word(_))));
        assert!(b.app.password_menu().iter().any(|o| o.orden == Some(Accion::Password(Op::Remove))));
        b.app.hacer(Accion::Guardar);
        assert_eq!(odt_text(&eodf::decrypt(&std::fs::read(&p).unwrap(), "otra").unwrap().bytes), "Otro");
        b.app.cerrar(0);
        // With changes of its own when that happens, overwriting keeps its password.
        std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
        open(&mut b, &p);
        type_in(&mut b, "buena");
        enter(&mut b);
        b.esperar();
        append(&mut b, " más");
        other("Otro");
        b.app.comprobar();
        b.app.hacer(Accion::Guardar);
        assert!(b.app.pregunta.as_ref().is_some_and(|q| q.botones.iter().any(|x| x.1 == Accion::Sobrescribir)));
        b.app.responder(Accion::Sobrescribir);
        let f = std::fs::read(&p).unwrap();
        assert!(eodf::is_encrypted(&f), "{:?}", b.app.pestanas[0].nota);
        assert_eq!(odt_text(&eodf::decrypt(&f, "buena").unwrap().bytes), "Hola más");
        b.app.cerrar(0);
        done(&d);
    }

    #[test]
    fn formats_without_encryption() {
        let d = folder("plain");
        let p = d.join("carta.odt");
        std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
        let mut b = Banco::nuevo();
        open(&mut b, &p);
        type_in(&mut b, "buena");
        enter(&mut b);
        b.esperar();
        let id = b.app.pestanas[0].id;
        // «Guardar con contraseña…» as text is refused before asking for one.
        b.app.hacer(Accion::Password(Op::SaveAs));
        let txt = d.join("carta.txt");
        b.app.evento(Evento::Guardar(id, Some(txt.clone())));
        assert!(b.app.dialogo.is_none() && !txt.exists());
        assert_eq!(b.app.pestanas[0].nota.as_deref(), Some(crate::encrypted::NO_ENCRYPTION));
        // A plain copy of the protected document is asked about first, and can be cancelled.
        b.app.evento(Evento::Guardar(id, Some(txt.clone())));
        assert!(b.app.pregunta.is_some() && !txt.exists());
        b.app.tecla(Tecla::Esc, Mods::default(), None);
        assert!(b.app.pregunta.is_none() && !txt.exists());
        b.app.evento(Evento::Guardar(id, Some(txt.clone())));
        b.app.hacer(Accion::Password(Op::SavePlain));
        assert_eq!(std::fs::read_to_string(&txt).unwrap().trim(), "Hola");
        // The document itself is still the protected one.
        assert_eq!(b.app.pestanas[0].ruta, p);
        assert!(b.app.pestanas[0].password.is_some());
        // The PDF for the viewer goes with the tab.
        let pdf = d.join("vista.pdf");
        std::fs::write(&pdf, b"%PDF").unwrap();
        b.app.password_printed(b.app.pestanas[0].id, &pdf);
        b.app.cerrar(0);
        assert!(!pdf.exists());
        done(&d);
    }
}
