//! The first time, once: whether the orders are wanted in menus or in the ribbon. It takes the
//! place of the start banner, which waits for the next time.
use super::*;
use crate::support::{Band, Piece};
use std::sync::atomic::AtomicBool;

const ASKED: &str = "cinta_ofrecida";
pub const BAND: Band = Band {
    lines: ["Las órdenes pueden estar en menús o en una cinta con pestañas y botones.", "Se cambia cuando quieras en el menú Ver."],
    main: "Usar la cinta",
    link: "Seguir con los menús",
};
/// It has to be asked in the next window.
static PENDING: AtomicBool = AtomicBool::new(false);

/// Takes what matters here from the settings read at startup.
pub fn read_settings(a: &crate::settings::Settings) {
    let (how, ask) = at_start(a);
    HOW.store(how, Relaxed);
    PENDING.store(ask, Relaxed);
}
/// Which interface there was, and whether it has to be asked.
pub(super) fn at_start(a: &crate::settings::Settings) -> (u8, bool) {
    (written(a), a.value(KEY).is_none() && a.value(ASKED).is_none())
}
/// For `--screenshot`, which reads no settings.
pub fn show_at_start(on: bool) {
    PENDING.store(on, Relaxed);
}
pub fn pending() -> bool {
    PENDING.load(Relaxed)
}
/// A window that starts asks, if nobody did yet.
pub(in crate::ui) fn take() -> bool {
    pending() && PENDING.swap(false, Relaxed)
}

impl App {
    /// It is in view: no more after this time, whatever is answered.
    pub(in crate::ui) fn offer_seen(&mut self) {
        if self.offer == Some(false) {
            self.offer = Some(true);
            if !cfg!(test) {
                let _ = crate::settings::change(|a| a.set(ASKED, "si"));
            }
        }
    }
    pub(in crate::ui) fn offer_answered(&mut self, p: Piece) {
        self.offer = None;
        if p == Piece::Donate {
            self.ribbon_op(Op::Use(true));
        }
    }
    /// Who chooses the ribbon and has the shortcuts of LibreOffice in Spanish may want the others.
    pub(super) fn offer_keys(&mut self) {
        if crate::lang::lang() == crate::lang::Lang::Es && self.libreoffice_keys() && self.prompt.is_none() {
            self.prompt = Some(crate::ui::file::Prompt {
                de: None,
                text: "¿Cambiar también los atajos de teclado?".into(),
                detail: "Ahora son los de LibreOffice. Los que suelen ir con una cinta son Ctrl+G o Ctrl+S para guardar, Ctrl+N para la negrita y Ctrl+K para la cursiva.".into(),
                buttons: vec![("Cambiarlos", ribbon(Op::OtherKeys)), ("Dejar los que hay", Action::Cancelled)],
            });
        }
    }
    pub(super) fn other_keys(&mut self) {
        self.prompt = None;
        self.libre_keys.set(Some(false));
        if let Err(e) = crate::settings::change(|a| a.remove(keys::KEY)) {
            self.notify(e);
        }
    }
}
