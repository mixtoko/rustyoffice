//! Passwords in the interface: asking for one to open a protected file, «Guardar con
//! contraseña…» (Save As, then the password, as LibreOffice does) and «Quitar la contraseña».
//! What is typed goes from the masked field to `crate::encrypted`, and the field is wiped.
use super::dialogo::{Contenido, Control, Dialogo};
use super::*;
use encryption::Password;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    /// Type the password of the file in the current tab.
    Prompt,
    /// Save As, and then ask for the password for the new file.
    SaveAs,
    /// Save the file again without a password.
    Remove,
}

/// Passwords of each tab still waiting for a save.
#[derive(Default)]
pub(super) struct State {
    /// Tabs whose next Save As answer asks for a password.
    ask: Vec<u64>,
    /// The password chosen for the next save of a tab.
    pending: Vec<(u64, Password)>,
}

const FIELD: u8 = 1;
const REPEAT: u8 = 2;

/// Takes what was typed in a password field, leaving zeros behind.
fn take(d: &mut Dialogo, id: u8) -> Password {
    let mut s = d.campos.get_mut(&id).map(|c| std::mem::take(&mut c.texto)).unwrap_or_default();
    let p = Password::take(&mut s);
    if let Some(c) = d.campos.get_mut(&id) {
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
        crate::encrypted::remember(&self.path, pw);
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

use crate::encrypted::NEEDS_TEXT;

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
        }
    }
    /// File menu entries.
    pub(super) fn password_menu(&self) -> Vec<barra::Opcion> {
        let Some(p) = self.pestanas.get(self.actual).filter(|p| matches!(p.vista, Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_))) else { return vec![] };
        let mut v = vec![barra::op("Guardar con contraseña…", "", Accion::Password(Op::SaveAs))];
        if crate::encrypted::is_protected(&p.ruta) {
            v.push(barra::op("Quitar la contraseña", "", Accion::Password(Op::Remove)));
        }
        v
    }
    /// The button of the «protected» view.
    pub(super) fn password_button(&self) -> Option<(&'static str, Accion)> {
        match self.vista() {
            Some(Vista::Error(e)) if e == NEEDS_TEXT || e == crate::encrypted::WRONG_TEXT => Some(("Escribir la contraseña…", Accion::Password(Op::Prompt))),
            _ => None,
        }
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
        if let (Some(d), true) = (self.dialogo.as_mut(), wrong) {
            d.nota = Some(crate::encrypted::WRONG_TEXT.into());
        }
    }
    /// Answer of the Save As dialog: after «Guardar con contraseña…», the password first.
    /// `None`: nothing to do here, the save goes on as usual.
    pub(super) fn password_save_as(&mut self, id: u64, path: &Path) -> Option<Option<Orden2>> {
        let k = self.password.ask.iter().position(|x| *x == id)?;
        self.password.ask.remove(k);
        let i = self.pestanas.iter().position(|p| p.id == id)?;
        self.elegir(i);
        self.abrir_dialogo(Box::new(SetPassword { tab: id, path: path.to_path_buf() }), vec![(FIELD, String::new()), (REPEAT, String::new())], FIELD);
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
        let locked = matches!(&p.vista, Vista::Error(e) if e == NEEDS_TEXT || e == crate::encrypted::WRONG_TEXT);
        if !locked && !crate::encrypted::is_protected(&p.ruta) {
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
        let ruta = self.pestanas.get(self.actual)?.ruta.clone();
        let was = crate::encrypted::take(&ruta)?;
        let r = self.escribir_en(ruta.clone());
        if crate::encrypted::is_encrypted_file(&ruta) {
            // Not saved: it keeps its password.
            crate::encrypted::restore(&ruta, was);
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

    fn folder(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rustyoffice-password-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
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
        assert!(!crate::encrypted::is_protected(&p));
        type_in(&mut b, "buena");
        enter(&mut b);
        b.esperar();
        assert!(matches!(b.app.vista(), Some(Vista::Word(_))), "{:?}", b.app.pestanas[0].nota);
        assert!(b.app.dialogo.is_none());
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
        assert!(!crate::encrypted::is_protected(&p));
        std::fs::remove_dir_all(&d).unwrap();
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
        std::fs::remove_dir_all(&d).unwrap();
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
        assert!(!crate::encrypted::is_protected(&p));
        assert!(documento::Documento::abrir(&p).is_ok());
        std::fs::remove_dir_all(&d).unwrap();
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
        assert!(crate::encrypted::is_protected(&docx));
        // Saved again in place: it stays encrypted.
        append(&mut b, "!");
        b.app.hacer(Accion::Guardar);
        assert!(office::decrypt(&std::fs::read(&docx).unwrap(), "uno").is_ok(), "{:?}", b.app.pestanas[0].nota);
        b.app.cerrar(0);
        std::fs::remove_dir_all(&d).unwrap();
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
        std::fs::remove_dir_all(&d).unwrap();
    }
}
