//! A small form: text and number fields, boxes to tick and lists to go through.
use super::*;
use documento::edicion::TipoForma;

pub(super) enum Valor {
    Texto(Campo),
    /// Text that may have several lines (Shift+Enter).
    Lineas(Campo),
    Si(bool),
    Elige(usize, Vec<String>),
}
/// What the dialog is for.
pub(super) enum Para {
    NuevoEstilo,
    ModEstilo(String, bool),
    Alternativo(u32),
    Tam(u32, f32),
    Recorte(u32),
    Borde(u32),
    Relleno(u32),
    TextoForma(u32),
    Forma(TipoForma),
    Ordenar,
    Pagina(Box<documento::edicion::DatosPagina>),
    /// The tab stops the paragraph had.
    Tabulaciones(Vec<documento::Tabulador>),
    EmpezarLista,
    /// A caption, or (true) the table of figures.
    Leyenda(bool),
    BordesPagina,
    MarcaAgua,
    DropCap,
    LineNumbering,
    /// Where the word is, and the synonyms offered.
    Thesaurus(documento::edicion::Seleccion, Vec<String>),
    PictureWatermark,
}
pub(super) struct Dialogo {
    pub titulo: String,
    pub campos: Vec<(String, Valor)>,
    pub foco: usize,
    pub para: Para,
    pub error: Option<String>,
    pub pestana: u64,
}

const ANCHO: f32 = 460.;
const FILA_D: f32 = 30.;
/// Colours to choose from, with their names.
pub(super) const COLORES: [(&str, Option<u32>); 10] = [
    ("Sin color", None),
    ("Negro", Some(0x000000)),
    ("Gris", Some(0x808080)),
    ("Blanco", Some(0xFFFFFF)),
    ("Azul", Some(0x4472C4)),
    ("Azul claro", Some(0xDEEAF6)),
    ("Rojo", Some(0xC00000)),
    ("Verde", Some(0x70AD47)),
    ("Amarillo", Some(0xFFE699)),
    ("Naranja", Some(0xED7D31)),
];
pub(super) fn elige_color(c: Option<u32>) -> Valor {
    let mut v: Vec<String> = COLORES.iter().map(|x| x.0.to_string()).collect();
    let i = match COLORES.iter().position(|x| x.1 == c) {
        Some(i) => i,
        None => {
            v.push(format!("#{:06X}", c.unwrap_or(0)));
            v.len() - 1
        }
    };
    Valor::Elige(i, v)
}
/// The colour chosen in a list made by `elige_color`; `antes` if it is the one it had.
pub(super) fn color_elegido(v: &Valor, antes: Option<u32>) -> Option<u32> {
    match v {
        // The one it had, if not in the list, is written as #RRGGBB.
        Valor::Elige(i, l) => COLORES.get(*i).map_or_else(|| l.get(*i).and_then(|s| u32::from_str_radix(s.trim_start_matches('#'), 16).ok()).or(antes), |x| x.1),
        _ => antes,
    }
}

impl Dialogo {
    pub fn nuevo(titulo: &str, para: Para, campos: Vec<(&str, Valor)>, pestana: u64) -> Dialogo {
        let mut d = Dialogo { titulo: titulo.into(), campos: campos.into_iter().map(|(a, b)| (a.to_string(), b)).collect(), foco: 0, para, error: None, pestana };
        if let Some((_, Valor::Texto(c) | Valor::Lineas(c))) = d.campos.first_mut() {
            c.todo();
        }
        d
    }
    pub fn texto(&self, i: usize) -> String {
        match self.campos.get(i).map(|c| &c.1) {
            Some(Valor::Texto(c) | Valor::Lineas(c)) => c.texto.clone(),
            _ => String::new(),
        }
    }
    pub fn si(&self, i: usize) -> bool {
        matches!(self.campos.get(i).map(|c| &c.1), Some(Valor::Si(true)))
    }
    pub fn elegido(&self, i: usize) -> usize {
        match self.campos.get(i).map(|c| &c.1) {
            Some(Valor::Elige(k, _)) => *k,
            _ => 0,
        }
    }
    pub fn pegar(&mut self, s: &str) {
        match self.campos.get_mut(self.foco).map(|c| &mut c.1) {
            Some(Valor::Texto(c)) => c.insertar(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect::<String>()),
            Some(Valor::Lineas(c)) => c.insertar(&s.replace('\r', "").chars().filter(|c| *c == '\n' || !c.is_control()).take(5000).collect::<String>()),
            _ => {}
        }
    }
    fn cambiar(&mut self, i: usize, d: i8) {
        match self.campos.get_mut(i).map(|c| &mut c.1) {
            Some(Valor::Si(b)) => *b = !*b,
            Some(Valor::Elige(k, v)) if !v.is_empty() => *k = (*k as i64 + d as i64).rem_euclid(v.len() as i64) as usize,
            _ => {}
        }
    }
}

impl App {
    pub(super) fn abrir_dlg_maq(&mut self, d: Dialogo) {
        self.menu = None;
        self.maq.dialogo = Some(d);
    }
    pub(in crate::interfaz) fn orden_dialogo(&mut self, a: Am) {
        let Some(d) = &mut self.maq.dialogo else { return };
        match a {
            Am::Foco(i) => {
                d.foco = i as usize;
                if let Some((_, Valor::Elige(..) | Valor::Si(_))) = d.campos.get(i as usize) {
                    d.cambiar(i as usize, 1);
                }
            }
            Am::Cambiar(i, k) => {
                d.foco = i as usize;
                d.cambiar(i as usize, k);
            }
            Am::Cancelar => self.maq.dialogo = None,
            Am::Aceptar => self.aceptar_dlg_maq(),
            _ => {}
        }
    }
    pub(in crate::interfaz) fn tecla_dlg_maq(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        let d = self.maq.dialogo.as_mut()?;
        let n = d.campos.len().max(1);
        match k {
            Tecla::Esc => self.maq.dialogo = None,
            Tecla::Intro if m.mayus && matches!(d.campos.get(d.foco), Some((_, Valor::Lineas(_)))) => {
                if let Some((_, Valor::Lineas(c))) = d.campos.get_mut(d.foco) {
                    c.insertar("\n");
                }
            }
            Tecla::Intro => self.aceptar_dlg_maq(),
            Tecla::Tab => {
                d.foco = (d.foco + if m.mayus { n - 1 } else { 1 }) % n;
                if let Some((_, Valor::Texto(c) | Valor::Lineas(c))) = d.campos.get_mut(d.foco) {
                    c.todo();
                }
            }
            Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
            _ => {
                let i = d.foco;
                match d.campos.get_mut(i).map(|c| &mut c.1) {
                    Some(Valor::Texto(c) | Valor::Lineas(c)) => {
                        c.tecla(k, m, texto);
                    }
                    Some(Valor::Elige(..)) if matches!(k, Tecla::Izq | Tecla::Der | Tecla::Arr | Tecla::Aba) => d.cambiar(i, if matches!(k, Tecla::Izq | Tecla::Arr) { -1 } else { 1 }),
                    Some(Valor::Si(_)) if k == Tecla::Letra(' ') => d.cambiar(i, 1),
                    _ => {}
                }
            }
        }
        None
    }
    pub(in crate::interfaz) fn pintar_dlg_maq(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(d) = self.maq.dialogo.take() else { return };
        let alto_campos: f32 = d.campos.iter().map(|c| if matches!(c.1, Valor::Lineas(_)) { FILA_D * 3. } else { FILA_D }).sum();
        let alto = 52. + alto_campos + if d.error.is_some() { 24. } else { 0. } + 46.;
        let (x, y) = (((aw - ANCHO) / 2.).max(2.), ((ah - alto) / 3.).max(2.));
        // Nothing else can be touched while it is open.
        self.zonas.push(([0., 0., aw, ah], Accion::Maq(Am::Nada)));
        o.push(Orden::Velo { x: x + 2., y: y + 3., w: ANCHO, h: alto, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w: ANCHO, h: alto, color: t.barra });
        o.extend(dibujo::marco(x, y, ANCHO, alto, 1., t.linea));
        self.rotulo(o, &d.titulo, x + 14., y + 20., TAM + 1., t.texto, false);
        let mut yy = y + 44.;
        let cx = x + 190.;
        let cw = ANCHO - 190. - 14.;
        let cara = self.fuentes.buscar("Carlito", false, false);
        for (i, (etiqueta, v)) in d.campos.iter().enumerate() {
            let h = if matches!(v, Valor::Lineas(_)) { FILA_D * 3. } else { FILA_D };
            self.recortado(o, etiqueta, x + 14., yy + 14., 170., TAM, t.texto);
            let foco = i == d.foco;
            let c = [cx, yy + 2., cw, h - 6.];
            match v {
                Valor::Texto(k) | Valor::Lineas(k) => {
                    o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
                    o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if foco { t.acento } else { t.linea }));
                    if foco {
                        let _ = self.pintar_campo(o, k, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &cara, TAM, t.texto, t);
                    } else {
                        // Without the cursor: only the focused one has it.
                        for (j, l) in k.texto.split('\n').take((c[3] / 20.).max(1.) as usize).enumerate() {
                            self.recortado(o, l, c[0] + 6., c[1] + 14. + j as f32 * 20., c[2] - 12., TAM, t.texto);
                        }
                    }
                    self.zonas.push((c, Accion::Maq(Am::Foco(i as u8))));
                }
                Valor::Si(b) => {
                    let q = [c[0], c[1] + (c[3] - 16.) / 2., 16., 16.];
                    self.pintar_marca(o, q, *b, t);
                    if foco {
                        o.extend(dibujo::marco(q[0] - 2., q[1] - 2., 20., 20., 1., t.acento));
                    }
                    self.zonas.push(([c[0], c[1], 40., c[3]], Accion::Maq(Am::Foco(i as u8))));
                }
                Valor::Elige(k, lista) => {
                    o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
                    o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if foco { t.acento } else { t.linea }));
                    let s = lista.get(*k).cloned().unwrap_or_default();
                    self.recortado(o, &s, c[0] + 24., c[1] + c[3] / 2., c[2] - 48., TAM, t.texto);
                    for (lado, dx, sig) in [(0, 0., -1i8), (1, c[2] - 22., 1)] {
                        let b = [c[0] + dx, c[1], 22., c[3]];
                        if dentro(b, self.raton.0, self.raton.1) {
                            o.push(Orden::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.encima });
                        }
                        self.rotulo(o, if lado == 0 { "‹" } else { "›" }, b[0] + 11., b[1] + b[3] / 2., TAM + 2., t.tenue, true);
                        self.zonas.push((b, Accion::Maq(Am::Cambiar(i as u8, sig))));
                    }
                    self.zonas.push(([c[0] + 22., c[1], c[2] - 44., c[3]], Accion::Maq(Am::Foco(i as u8))));
                }
            }
            yy += h;
        }
        if let Some(e) = &d.error {
            self.recortado(o, e, x + 14., yy + 12., ANCHO - 28., TAM, 0xC42B1C);
            yy += 24.;
        }
        let w = self.ancho("Cancelar", TAM, false) + 20.;
        self.boton(o, "Cancelar", x + ANCHO - w - 14., yy + 10., 28., Accion::Maq(Am::Cancelar), t);
        let w2 = self.ancho("Aceptar", TAM, false) + 20.;
        self.boton(o, "Aceptar", x + ANCHO - w - w2 - 20., yy + 10., 28., Accion::Maq(Am::Aceptar), t);
        self.maq.dialogo = Some(d);
    }
    /// Does what the dialog is for; if something is wrong it stays open with the reason.
    fn aceptar_dlg_maq(&mut self) {
        let Some(d) = self.maq.dialogo.take() else { return };
        if d.pestana != self.pestana_maq() {
            return;
        }
        let r = match &d.para {
            Para::NuevoEstilo | Para::ModEstilo(..) => self.aceptar_estilo(&d),
            Para::Ordenar => self.aceptar_tabla(&d),
            Para::Pagina(_) | Para::BordesPagina | Para::MarcaAgua => self.aceptar_pagina(&d),
            Para::Tabulaciones(_) => self.aceptar_tabuladores(&d),
            Para::EmpezarLista => self.aceptar_empezar_lista(&d),
            Para::Leyenda(indice) => self.aceptar_leyenda(&d, *indice),
            Para::DropCap | Para::LineNumbering | Para::Thesaurus(..) | Para::PictureWatermark => self.accept_typography(&d),
            _ => self.aceptar_objeto(&d),
        };
        if let Err(e) = r {
            self.maq.dialogo = Some(Dialogo { error: Some(e), ..d });
        }
    }
}
