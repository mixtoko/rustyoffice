//! Layout and structure in RustyWriter: the styles panel (F11), the navigator (Ctrl+F5),
//! floating objects and shapes, and the small dialogs they need.
use super::*;
use crate::vista_word::ObjetoVisto;
use documento::edicion::{Editor, Seleccion};

mod dialogo;
mod estilos;
mod navegador;
mod objetos;
mod pagina;
pub(super) mod parrafo_mas;
mod tablas;
mod typography_ui;
pub(super) use typography_ui::MORE_FIELDS;
#[cfg(test)]
mod pruebas;
#[cfg(test)]
mod pruebas_pagina;
#[cfg(test)]
mod tests_typography;

/// Width of the side panels.
const ANCHO_PANEL: f32 = 260.;
const FILA: f32 = 24.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Am {
    Nada,
    MenuVer,
    Navegador,
    Estilos,
    // Styles panel.
    Aplicar(u16),
    Modificar(u16),
    Borrar(u16),
    NuevoEstilo,
    Otros,
    // Navigator.
    Ir(u32),
    Plegar(u8),
    Capitulo(bool),
    // Objects.
    MenuAjuste,
    Envolver(u8),
    Girar(bool),
    Tam,
    Recortar,
    Borde,
    Relleno,
    Alternativo,
    TextoForma,
    BorrarObjeto,
    MenuFormas,
    Forma(u8),
    // Tables.
    TablaAntes(bool),
    Combinar,
    Dividir,
    MenuCeldas,
    Celdas(u8, u8),
    Ordenar,
    TablaTexto,
    TextoTabla,
    // Page.
    Columnas(u8),
    MenuColorPagina,
    ColorPagina(u8),
    LineaColumnas,
    ParesImpares,
    PaginaDe,
    FormatoPagina,
    BordesPagina,
    MarcaAgua,
    Tabulaciones,
    /// Restart the list at 1, go on from the previous one, or ask where to start.
    ReiniciarLista,
    SeguirLista,
    EmpezarLista,
    Leyenda,
    IndiceIlustraciones,
    // Typography.
    DropCap,
    Hyphenation,
    ParagraphHyphenation,
    LineNumbering,
    ParagraphLineNumbers,
    Thesaurus,
    PictureWatermark,
    // Dialog.
    Foco(u8),
    Cambiar(u8, i8),
    Aceptar,
    Cancelar,
}

#[derive(Default)]
pub(super) struct Maqueta {
    estilos: Option<estilos::Panel>,
    nav: Option<navegador::Nav>,
    dialogo: Option<dialogo::Dialogo>,
    objeto: Option<objetos::Elegido>,
    tirar: Option<objetos::Tirar>,
    columna: Option<tablas::Columna>,
}

impl App {
    fn vw_maq(&mut self) -> Option<&mut VistaWord> {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) if v.laminas.is_none() => Some(v),
            _ => None,
        }
    }
    fn es_word_maq(&self) -> bool {
        matches!(self.vista(), Some(Vista::Word(v)) if v.laminas.is_none())
    }
    fn pestana_maq(&self) -> u64 {
        self.pestanas.get(self.actual).map_or(0, |p| p.id)
    }

    /// Before laying out the window: the side panels take their room from the document.
    pub(super) fn reservar_maq(&mut self) {
        if !self.es_word_maq() {
            return;
        }
        let c = &mut self.contenido;
        if self.maq.nav.is_some() && c[2] > ANCHO_PANEL + 200. {
            c[0] += ANCHO_PANEL;
            c[2] -= ANCHO_PANEL;
        }
        if self.maq.estilos.is_some() && c[2] > ANCHO_PANEL + 200. {
            c[2] -= ANCHO_PANEL;
        }
    }
    /// Box of a side panel (`derecha` is the styles one).
    fn caja_panel(&self, derecha: bool, ah: f32) -> Caja {
        let c = self.contenido;
        let alto = (ah - ALTO_PIE - c[1]).max(1.);
        if derecha { [c[0] + c[2] + ANCHO_DESP, c[1], ANCHO_PANEL, alto] } else { [0., c[1], ANCHO_PANEL, alto] }
    }
    pub(super) fn pintar_maq(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        if !self.es_word_maq() {
            self.maq.objeto = None;
            return;
        }
        self.pintar_objeto(o, t);
        self.pintar_columna(o, t);
        if self.maq.nav.is_some() && self.contenido[0] > 0. {
            self.pintar_nav(o, self.caja_panel(false, ah), t);
        }
        if self.maq.estilos.is_some() && self.contenido[0] + self.contenido[2] + ANCHO_DESP < aw - 1. {
            self.pintar_estilos(o, self.caja_panel(true, ah), t);
        }
        self.pintar_dlg_maq(o, aw, ah, t);
    }
    /// Header of a side panel, with its close button.
    fn cabecera_panel(&mut self, o: &mut Vec<Orden>, c: Caja, titulo: &str, cerrar: Am, t: &Tema) {
        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.barra });
        let borde = if c[0] > 0. { c[0] } else { c[0] + c[2] - 1. / self.e };
        o.push(Orden::Rect { x: borde, y: c[1], w: 1. / self.e, h: c[3], color: t.linea });
        self.zonas.push((c, Accion::Maq(Am::Nada)));
        self.rotulo(o, titulo, c[0] + 12., c[1] + 16., TAM, t.texto, false);
        let q = [c[0] + c[2] - 28., c[1] + 5., 22., 22.];
        if dentro(q, self.raton.0, self.raton.1) {
            o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.linea });
        }
        Self::aspa(o, q[0] + 11., q[1] + 11., 4., t.tenue);
        self.zonas.push((q, Accion::Maq(cerrar)));
    }

    pub(super) fn orden_maq(&mut self, a: Am) -> Option<Orden2> {
        match a {
            Am::Nada => {}
            Am::MenuVer => {
                let c = self.zonas.iter().find(|z| z.1 == Accion::Maq(Am::MenuVer)).map(|z| z.0).unwrap_or([self.pos_menu.0, self.pos_menu.1, 0., 0.]);
                self.pos_menu = (c[0], c[1] + c[3] + 1.);
                let marca = |si: bool, s: &str| format!("{}{s}", if si { "✓ " } else { "     " });
                let v = vec![op(marca(self.maq.nav.is_some(), "Navegador"), "Ctrl+F5", Accion::Maq(Am::Navegador)), op(marca(self.maq.estilos.is_some(), "Estilos"), "F11", Accion::Maq(Am::Estilos))];
                self.abrir_menu(self.pos_menu.0, self.pos_menu.1, v);
            }
            Am::Navegador => self.alternar_nav(),
            Am::Estilos => self.alternar_estilos(),
            Am::Aplicar(_) | Am::Modificar(_) | Am::Borrar(_) | Am::NuevoEstilo | Am::Otros => self.orden_estilos(a),
            Am::Ir(_) | Am::Plegar(_) | Am::Capitulo(_) => self.orden_nav(a),
            Am::Foco(_) | Am::Cambiar(..) | Am::Aceptar | Am::Cancelar => self.orden_dialogo(a),
            Am::TablaAntes(_) | Am::Combinar | Am::Dividir | Am::MenuCeldas | Am::Celdas(..) | Am::Ordenar | Am::TablaTexto | Am::TextoTabla => self.orden_tabla_maq(a),
            Am::Columnas(_) | Am::MenuColorPagina | Am::ColorPagina(_) | Am::LineaColumnas | Am::ParesImpares | Am::PaginaDe | Am::FormatoPagina | Am::BordesPagina | Am::MarcaAgua => self.orden_pagina_maq(a),
            Am::Tabulaciones => self.dialogo_tabuladores(),
            Am::ReiniciarLista | Am::SeguirLista | Am::EmpezarLista => self.orden_lista(a),
            Am::Leyenda | Am::IndiceIlustraciones => self.dialogo_leyenda(a == Am::IndiceIlustraciones),
            Am::DropCap | Am::Hyphenation | Am::ParagraphHyphenation | Am::LineNumbering | Am::ParagraphLineNumbers | Am::Thesaurus | Am::PictureWatermark => self.typography_order(a),
            _ => self.orden_objeto(a),
        }
        None
    }
    /// Keys for the panels, the dialog and the chosen object. `Some` if they were theirs.
    pub(super) fn tecla_maq(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Option<Orden2>> {
        if self.maq.dialogo.is_some() {
            return Some(self.tecla_dlg_maq(k, m, texto));
        }
        if !self.es_word_maq() {
            return None;
        }
        match k {
            Tecla::F11 if !m.mayus => self.alternar_estilos(),
            Tecla::F5 if m.ctrl => self.alternar_nav(),
            Tecla::F7 if m.ctrl => self.typography_order(Am::Thesaurus),
            Tecla::Supr | Tecla::Borrar if self.objeto_elegido() => self.orden_objeto(Am::BorrarObjeto),
            Tecla::Esc if self.objeto_elegido() => self.maq.objeto = None,
            _ => {
                // Typing goes back to the text.
                if !m.ctrl {
                    self.maq.objeto = None;
                }
                return None;
            }
        }
        Some(None)
    }
    /// The wheel over a side panel moves its list.
    pub(super) fn rueda_maq(&mut self, dy: f64) -> bool {
        if !self.es_word_maq() || self.maq.dialogo.is_some() {
            return self.maq.dialogo.is_some();
        }
        let (x, y) = self.raton;
        let n = (dy.signum() * (dy.abs() / 20.).ceil().max(1.)) as i32;
        let alto = self.contenido[1] + self.contenido[3] + 200.;
        if self.maq.nav.is_some() && dentro(self.caja_panel(false, alto), x, y) && self.contenido[0] > 0. {
            if let Some(p) = &mut self.maq.nav {
                p.desde = (p.desde as i32 + n).max(0) as usize;
            }
            return true;
        }
        if self.maq.estilos.is_some() && dentro(self.caja_panel(true, alto), x, y) {
            if let Some(p) = &mut self.maq.estilos {
                p.desde = (p.desde as i32 + n).max(0) as usize;
            }
            return true;
        }
        false
    }
    pub(super) fn pegar_maq(&mut self, s: &str) -> bool {
        let Some(d) = &mut self.maq.dialogo else { return false };
        d.pegar(s);
        true
    }
    /// The whole layout made in another thread is ready.
    pub(super) fn maqueta_lista(&mut self, id: u64) {
        if let Some(p) = self.pestanas.iter_mut().find(|p| p.id == id) {
            if let Vista::Word(v) = &mut p.vista {
                v.recibir_fondo();
            }
        }
    }
    /// A change that may touch the whole document: the visible pages at once, the rest after.
    fn editar_en_fondo(&mut self, op: impl FnOnce(&mut Editor, Seleccion) -> Result<Seleccion, String>) -> bool {
        if let Err(e) = self.preparar_word() {
            self.anotar(e);
            return false;
        }
        let em = self.emisor.clone();
        let Some(p) = self.pestanas.get_mut(self.actual) else { return false };
        let id = p.id;
        let Vista::Word(v) = &mut p.vista else { return false };
        match v.editar_fondo(&mut self.fuentes, op, move || em(Evento::Maqueta(id))) {
            Ok(()) => {
                v.renovar_estilos();
                p.nota = None;
                true
            }
            Err(e) => {
                p.nota = Some(e);
                false
            }
        }
    }
}

/// Points in a centimetre, for the dialogs.
const CM: f32 = 72. / 2.54;
fn cm(v: f32) -> String {
    let s = format!("{:.2}", v / CM);
    let s = s.trim_end_matches('0').trim_end_matches(['.', ',']);
    s.replace('.', ",")
}
fn numero(s: &str) -> Option<f32> {
    s.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite())
}
