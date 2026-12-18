//! Keyboard dialogs (Tab, Enter, Esc): fields, check boxes, lists, colours and buttons.
//! Each dialog, in its submodule, says which controls it shows and what it does when they are touched and on accepting.
use super::*;
use ::hoja::estilos::Trazo;
use std::collections::HashMap;

mod celda;
mod condicional;
mod datos;
mod formato;
mod function_wizard;
mod cell_styles;
mod grafico;
mod filtrar;
mod imagen;
mod nombres;
mod paginas;
#[cfg(test)]
pub(super) use nombres::Hace as HaceNombre;
mod pegado;
mod proteger;
mod validacion;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Act {
    /// A click that does nothing: the dialog covers what is behind it.
    Nada,
    Marcar(u8),
    Elegir(u8, u16),
    Desplegar(u8),
    Paleta(u8),
    Color(u8, Option<u32>),
    Boton(u8),
    Aceptar,
    Cancelar,
    /// Opens a dialog from a menu.
    Abrir(Abre),
    /// The «Datos» menu of sheets.
    MenuDatos,
    /// The arrow of the validation list, and the value chosen from it.
    Lista,
    Valor(u16),
    /// A menu command that does not open a dialog.
    Hacer(celda::Hace),
    HacerHoja(datos::HaceHoja),
    /// The Name Box.
    Nombre(nombres::Hace),
    /// RustyCalc tools of `calc_tools`.
    Calc(super::calc_tools::CalcAct),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Abre {
    Formato,
    Condicional,
    NuevaCondicional,
    Validacion,
    Grafico,
    Nota,
    Enlace,
    Serie,
    Ordenar,
    Duplicados,
    Columnas,
    MoverHoja(u16),
    ColorHoja(u16),
    MostrarHojas,
    /// Protect or unprotect a sheet; `None` is the workbook structure.
    Proteger(Option<u16>),
    Desproteger(Option<u16>),
    /// Manage Names.
    Nombres,
    /// Standard filter on a column; `u16::MAX` is the cursor's.
    Estandar(u16),
    /// Scale, fit to pages and print titles of the sheet.
    ImpresionHoja,
    FunctionWizard,
    NewCellStyle,
}

/// What a dialog draws, row by row.
pub(super) enum Control {
    Rotulo(String),
    /// Grey text that takes the rest of the row.
    Tenue(String),
    Campo { id: u8, ancho: f32 },
    /// A field that shows dots instead of what is typed.
    Clave { id: u8, ancho: f32 },
    Casilla { id: u8, texto: String, si: bool },
    Desplegable { id: u8, ancho: f32, opciones: Vec<String>, elegida: usize },
    Lista { id: u8, ancho: f32, filas: usize, opciones: Vec<String>, elegida: usize },
    Color { id: u8, color: Option<u32> },
    Boton { id: u8, texto: String },
    Pestanas { id: u8, opciones: Vec<&'static str>, elegida: usize },
    Muestra(Box<Muestra>),
    /// Rows inside a column of that width, next to the rest.
    Columna(f32, Vec<Vec<Control>>),
}
/// Preview of a cell with its format.
#[derive(Clone, Default)]
pub(super) struct Muestra {
    pub ancho: f32,
    pub alto: f32,
    pub texto: String,
    pub fuente: String,
    pub tam: f32,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: bool,
    pub tachado: bool,
    pub color: Option<u32>,
    pub relleno: Option<u32>,
    /// 0 left, 1 centre, 2 right.
    pub alin: u8,
    /// Left, right, top, bottom and the two diagonals.
    pub bordes: [Option<(Trazo, u32)>; 6],
    /// Inner horizontal and vertical, when a range is shown.
    pub interior: [Option<(Trazo, u32)>; 2],
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tipo {
    Campo,
    Casilla,
    Opciones,
    Lista,
    Color,
    Boton,
    Pestanas,
}

/// What is specific to each dialog.
pub(super) trait Contenido {
    fn titulo(&self) -> String;
    fn ancho(&self) -> f32 {
        480.
    }
    fn filas(&self, d: &Dialogo) -> Vec<Vec<Control>>;
    /// Label of the accept button; without it, there is only «Cerrar».
    fn boton(&self) -> Option<&'static str> {
        Some("Aceptar")
    }
    fn tocar(&mut self, _app: &mut App, _d: &mut Dialogo, _a: Act) {}
    /// Applies the choice; on error the dialog stays open and says so.
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String>;
    /// When it is cancelled, before closing.
    fn cancelar(&mut self, _app: &mut App, _d: &mut Dialogo) {}
    /// What a dialog opened on top of this one returns when it is accepted.
    fn recibir(&mut self, _app: &mut App, _d: &mut Dialogo, _x: Box<dyn std::any::Any>) {}
}
/// Takes the place of the content while the dialog is lent to it.
struct Vacio;
impl Contenido for Vacio {
    fn titulo(&self) -> String {
        String::new()
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        vec![]
    }
    fn aceptar(&mut self, _: &mut App, _: &mut Dialogo) -> Result<(), String> {
        Ok(())
    }
}

pub(super) struct Dialogo {
    pestana: u64,
    que: Box<dyn Contenido>,
    pub campos: HashMap<u8, Campo>,
    pub foco: u8,
    pub paleta: Option<u8>,
    desde: HashMap<u8, usize>,
    pub nota: Option<String>,
    /// Controls that take focus, in order, with the current choice and how many options they have.
    orden: Vec<(u8, Tipo, usize, usize)>,
    cajas: HashMap<u8, Caja>,
    /// Dialog that was left to open this one; it comes back when this one closes.
    anterior: Option<Box<Dialogo>>,
    /// Requested by a control: open another one on top.
    pub siguiente: Option<Box<Dialogo>>,
    pub cerrar: bool,
    /// For the dialog underneath, on accepting.
    pub devolver: Option<Box<dyn std::any::Any>>,
    /// Only there for the one on top: if this one is cancelled, that one closes too.
    pub solo_encima: bool,
}

pub(super) const COLORES: [u32; 40] = [
    0x000000, 0x404040, 0x7F7F7F, 0xA6A6A6, 0xD9D9D9, 0xF2F2F2, 0xFFFFFF, 0x1F3864, 0x833C0B, 0x385623, //
    0xC00000, 0xFF0000, 0xFFC000, 0xFFFF00, 0x92D050, 0x00B050, 0x00B0F0, 0x0070C0, 0x002060, 0x7030A0, //
    0xF4B6B6, 0xFAD7AC, 0xFFF2CC, 0xFFFFCC, 0xE2EFDA, 0xC6E0B4, 0xDDEBF7, 0xBDD7EE, 0xD9E1F2, 0xE4DFEC, //
    0xE06666, 0xF6B26B, 0xFFD966, 0xFFF176, 0xA9D08E, 0x63BE7B, 0x9BC2E6, 0x5B9BD5, 0x8EA9DB, 0xB4A7D6,
];
const ALTO: f32 = 28.;

impl Dialogo {
    pub fn nuevo(pestana: u64, que: Box<dyn Contenido>, campos: Vec<(u8, String)>, foco: u8) -> Dialogo {
        let campos = campos.into_iter().map(|(i, s)| (i, Campo::nuevo(&s))).collect();
        let mut d = Dialogo { pestana, que, campos, foco, paleta: None, desde: HashMap::new(), nota: None, orden: vec![], cajas: HashMap::new(), anterior: None, siguiente: None, cerrar: false, devolver: None, solo_encima: false };
        if let Some(c) = d.campos.get_mut(&foco) {
            c.todo();
        }
        d
    }
    /// Another dialog on top of this one, from the same tab.
    pub fn encima(&mut self, que: Box<dyn Contenido>, campos: Vec<(u8, String)>, foco: u8) {
        self.siguiente = Some(Box::new(Dialogo::nuevo(self.pestana, que, campos, foco)));
    }
    /// Lends the dialog to its content.
    fn con<T>(&mut self, f: impl FnOnce(&mut dyn Contenido, &mut Dialogo) -> T) -> T {
        let mut q = std::mem::replace(&mut self.que, Box::new(Vacio));
        let r = f(&mut *q, self);
        self.que = q;
        r
    }
    pub fn texto(&self, id: u8) -> &str {
        self.campos.get(&id).map_or("", |c| c.texto.as_str())
    }
    pub fn poner(&mut self, id: u8, s: &str) {
        self.campos.insert(id, Campo::nuevo(s));
    }
}

/// Number typed in a field, with a comma or a dot.
pub(super) fn numero(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite())
}

impl App {
    /// Own entries of the cell menu.
    pub(super) fn opciones_celda(&mut self, v: &mut Vec<barra::Opcion>) {
        // The rest is in the «Datos» menu: this one must not run off the screen.
        v.push(raya());
        self.opciones_nota(v);
        v.push(raya());
    }
    /// «Datos» menu of the bar: what works on ranges and whole sheets.
    fn menu_datos(&mut self) {
        let Some(c) = self.zonas.iter().find(|z| z.1 == Accion::Dialogo(Act::MenuDatos)).map(|z| z.0) else { return };
        let abre = |a: Abre| Accion::Dialogo(Act::Abrir(a));
        let mut v = vec![op("Formato de celdas…", "Ctrl+1", abre(Abre::Formato)), op("Formato condicional…", "", abre(Abre::Condicional)), op("Nueva regla condicional…", "", abre(Abre::NuevaCondicional)), op("Validación de datos…", "", abre(Abre::Validacion))];
        self.opciones_datos(&mut v);
        v.extend(self.entradas_datos());
        self.abrir_menu(c[0], c[1] + c[3] + 1., v);
    }
    pub(super) fn abrir_dialogo(&mut self, que: Box<dyn Contenido>, campos: Vec<(u8, String)>, foco: u8) {
        let Some(p) = self.pestanas.get(self.actual) else { return };
        self.menu = None;
        self.dialogo = Some(Dialogo::nuevo(p.id, que, campos, foco));
    }
    /// Closes the one on top; if it came from another, goes back to it with whatever it returns.
    pub(super) fn cerrar_dialogo(&mut self) {
        let Some(mut d) = self.dialogo.take() else { return };
        if let Some(mut a) = d.anterior.take() {
            let x = d.devolver.take();
            let hubo = x.is_some();
            if let Some(x) = x {
                a.con(|q, a| q.recibir(self, a, x));
            }
            let cerrar = a.cerrar || a.solo_encima && !hubo;
            self.dialogo = Some(*a);
            if cerrar {
                self.cerrar_dialogo();
            }
        }
    }
    /// Applies the choice. If it fails, the dialog stays open with the reason.
    fn aceptar_dialogo(&mut self) {
        let Some(mut d) = self.dialogo.take() else { return };
        let aqui = self.pestanas.get(self.actual).map(|p| p.id);
        if aqui != Some(d.pestana) {
            return;
        }
        d.nota = None;
        let r = d.con(|q, d| q.aceptar(self, d));
        match r {
            Ok(()) => {
                self.dialogo = Some(d);
                self.cerrar_dialogo();
            }
            Err(e) => {
                d.nota = Some(e);
                self.dialogo = Some(d);
            }
        }
    }
    pub(super) fn tocar_dialogo(&mut self, a: Act) {
        match a {
            Act::MenuDatos => return self.menu_datos(),
            Act::Lista => return self.desplegar_lista(),
            Act::Valor(k) => return self.elegir_de_lista(k),
            Act::Hacer(h) => return self.hacer_celda(h),
            Act::HacerHoja(h) => return self.hacer_hoja(h),
            Act::Nombre(h) => return self.hacer_nombre(h),
            Act::Calc(a) => return self.calc_act(a),
            _ => {}
        }
        if let Act::Abrir(x) = a {
            match x {
                Abre::Formato => self.abrir_formato(),
                Abre::Condicional => self.abrir_condicional(false),
                Abre::NuevaCondicional => self.abrir_condicional(true),
                Abre::Validacion => self.abrir_validacion(),
                Abre::Grafico => self.abrir_grafico(),
                Abre::Nota => self.abrir_nota(),
                Abre::Enlace => self.abrir_enlace(),
                Abre::Proteger(i) => self.abrir_proteger(i, true),
                Abre::Desproteger(i) => self.abrir_proteger(i, false),
                Abre::Nombres => self.abrir_nombres(),
                Abre::Estandar(c) => self.abrir_estandar(c),
                Abre::ImpresionHoja => self.abrir_impresion_hoja(),
                Abre::FunctionWizard => self.open_function_wizard(),
                Abre::NewCellStyle => self.open_new_cell_style(),
                x => self.abrir_datos(x),
            }
            return;
        }
        let Some(mut d) = self.dialogo.take() else { return };
        match a {
            Act::Nada | Act::Abrir(_) | Act::MenuDatos | Act::Lista | Act::Valor(_) | Act::Hacer(_) | Act::HacerHoja(_) | Act::Nombre(_) | Act::Calc(_) => {}
            Act::Aceptar => {
                self.dialogo = Some(d);
                return self.aceptar_dialogo();
            }
            Act::Cancelar => {
                if d.paleta.take().is_some() {
                    self.dialogo = Some(d);
                    return;
                }
                d.con(|q, d| q.cancelar(self, d));
                self.dialogo = Some(d);
                return self.cerrar_dialogo();
            }
            Act::Paleta(i) => {
                d.paleta = if d.paleta == Some(i) { None } else { Some(i) };
                d.foco = i;
            }
            Act::Desplegar(i) => {
                d.foco = i;
                let filas = d.que.filas(&d);
                let ops = filas.iter().flatten().find_map(|c| match c {
                    Control::Desplegable { id, opciones, .. } if *id == i => Some(opciones.clone()),
                    _ => None,
                });
                if let (Some(v), Some(c)) = (ops, d.cajas.get(&i).copied()) {
                    let v = v.into_iter().enumerate().map(|(k, s)| op(s, "", Accion::Dialogo(Act::Elegir(i, k as u16)))).collect();
                    self.dialogo = Some(d);
                    let (x, y) = (c[0], c[1] + c[3] + 1.);
                    self.abrir_menu(x, y, v);
                    return;
                }
            }
            Act::Marcar(i) | Act::Elegir(i, _) | Act::Color(i, _) | Act::Boton(i) => {
                d.foco = i;
                d.paleta = None;
                d.nota = None;
                d.con(|q, d| q.tocar(self, d, a));
            }
        }
        if d.cerrar {
            self.dialogo = Some(d);
            return self.cerrar_dialogo();
        }
        match d.siguiente.take() {
            Some(mut s) => {
                s.anterior = Some(Box::new(d));
                self.dialogo = Some(*s);
            }
            None => self.dialogo = Some(d),
        }
    }
    pub(super) fn tecla_dialogo(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        let d = self.dialogo.as_mut()?;
        if d.paleta.is_some() {
            if k == Tecla::Esc {
                d.paleta = None;
            }
            return None;
        }
        let foco = d.orden.iter().find(|x| x.0 == d.foco).copied();
        let tipo = foco.map(|x| x.1);
        let elegir = |d: i64| foco.map(|(id, _, e, n)| Act::Elegir(id, (e as i64 + d).clamp(0, n.max(1) as i64 - 1) as u16));
        let a = match k {
            Tecla::Esc => Some(Act::Cancelar),
            Tecla::Tab if !d.orden.is_empty() => {
                let n = d.orden.len() as i64;
                let i = d.orden.iter().position(|x| x.0 == d.foco).map_or(-1, |i| i as i64);
                let j = (i + if m.mayus { -1 } else { 1 }).rem_euclid(n) as usize;
                d.foco = d.orden[j].0;
                if let Some(c) = d.campos.get_mut(&d.foco).filter(|_| d.orden[j].1 == Tipo::Campo) {
                    c.todo();
                }
                None
            }
            Tecla::Intro if tipo == Some(Tipo::Boton) => foco.map(|f| Act::Boton(f.0)),
            Tecla::Intro => Some(Act::Aceptar),
            Tecla::Letra(' ') if !m.ctrl => match foco {
                Some((id, Tipo::Casilla, ..)) => Some(Act::Marcar(id)),
                Some((id, Tipo::Boton, ..)) => Some(Act::Boton(id)),
                Some((id, Tipo::Color, ..)) => Some(Act::Paleta(id)),
                Some((id, Tipo::Opciones, ..)) => Some(Act::Desplegar(id)),
                Some((id, Tipo::Campo, ..)) => {
                    d.campos.entry(id).or_default().tecla(k, m, texto);
                    None
                }
                _ => None,
            },
            Tecla::Arr | Tecla::Aba if matches!(tipo, Some(Tipo::Opciones | Tipo::Lista)) => elegir(if k == Tecla::Arr { -1 } else { 1 }),
            Tecla::Izq | Tecla::Der if tipo == Some(Tipo::Pestanas) => elegir(if k == Tecla::Izq { -1 } else { 1 }),
            Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
            _ => {
                if let Some((id, Tipo::Campo, ..)) = foco {
                    d.campos.entry(id).or_default().tecla(k, m, texto);
                }
                None
            }
        };
        if let Some(a) = a {
            self.tocar_dialogo(a);
        }
        None
    }
    /// Pastes into the field that has focus.
    pub(super) fn pegar_dialogo(&mut self, s: &str) {
        let Some(d) = self.dialogo.as_mut() else { return };
        if d.orden.iter().any(|x| x.0 == d.foco && x.1 == Tipo::Campo) {
            let s: String = s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(2000).collect();
            d.campos.entry(d.foco).or_default().insertar(&s);
        }
    }
    pub(super) fn rodar_dialogo(&mut self, dy: f64) {
        let raton = self.raton;
        let Some(d) = self.dialogo.as_mut() else { return };
        let listas: Vec<u8> = d.orden.iter().filter(|x| x.1 == Tipo::Lista).map(|x| x.0).collect();
        for id in listas {
            if d.cajas.get(&id).is_some_and(|c| dentro(*c, raton.0, raton.1)) {
                let v = d.desde.entry(id).or_default();
                *v = (*v as i64 + dy.signum() as i64 * 3).max(0) as usize;
            }
        }
    }

    // ---------- Drawing ----------

    fn alto_control(c: &Control) -> f32 {
        match c {
            Control::Lista { filas, .. } => *filas as f32 * 22. + 4.,
            Control::Muestra(m) => m.alto,
            Control::Tenue(_) => 20.,
            Control::Pestanas { .. } => 30.,
            Control::Columna(_, v) => v.iter().map(Self::alto_fila).sum::<f32>() - 8.,
            _ => ALTO,
        }
    }
    fn alto_fila(f: &Vec<Control>) -> f32 {
        f.iter().map(Self::alto_control).fold(0f32, f32::max) + 8.
    }
    pub(super) fn pintar_dialogo(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(mut d) = self.dialogo.take() else { return };
        let filas = d.que.filas(&d);
        let w = d.que.ancho().min(aw - 8.).max(200.);
        let cuerpo: f32 = filas.iter().map(Self::alto_fila).sum();
        let h = 46. + cuerpo + if d.nota.is_some() { 24. } else { 0. } + 50.;
        // Fixed top: it does not jump when the page changes.
        let (x, y) = (((aw - w) / 2.).max(4.), (ah * 0.14).min(ah - h).max(4.));
        self.zonas.push(([0., 0., aw, ah], Accion::Dialogo(Act::Nada)));
        o.push(Orden::Velo { x: 0., y: 0., w: aw, h: ah, color: 0, alfa: 0.12 });
        o.push(Orden::Velo { x: x + 2., y: y + 3., w, h, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w, h, color: t.barra });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        self.rotulo(o, &d.que.titulo(), x + 16., y + 22., 16., t.texto, false);
        d.orden.clear();
        d.cajas.clear();
        let yy = self.filas_dialogo(o, &mut d, filas, x + 16., y + 46., [x, w], t);
        if let Some(n) = &d.nota {
            self.recortado(o, n, x + 16., yy + 10., w - 32., TAM, 0xC0392B);
        }
        // Buttons at the bottom right: the first one is the accept button.
        let yb = y + h - 42.;
        let mut bx = x + w - 16.;
        let botones: Vec<(&str, Act)> = match d.que.boton() {
            Some(s) => vec![(s, Act::Aceptar), ("Cancelar", Act::Cancelar)],
            None => vec![("Cerrar", Act::Cancelar)],
        };
        for (i, (s, a)) in botones.iter().enumerate().rev() {
            let bw = self.ancho(s, TAM, false) + 32.;
            bx -= bw;
            let c = [bx, yb, bw, 30.];
            let encima = dentro(c, self.raton.0, self.raton.1);
            let color = if i == 0 { t.acento } else if encima { t.encima } else { t.campo };
            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color });
            o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if encima { t.texto } else { t.linea }));
            self.rotulo(o, s, bx + bw / 2., yb + 15., TAM, if i == 0 { 0xFFFFFF } else { t.texto }, true);
            self.zonas.push((c, Accion::Dialogo(*a)));
            bx -= 8.;
        }
        if let Some((id, c)) = d.paleta.and_then(|i| d.cajas.get(&i).map(|c| (i, *c))) {
            self.zonas.push(([x, y, w, h], Accion::Dialogo(Act::Paleta(id))));
            let q = [c[0].min(x + w - 238.), c[1] + c[3] + 2., 234., 4. * 22. + 44.];
            o.push(Orden::Velo { x: q[0] + 2., y: q[1] + 3., w: q[2], h: q[3], color: 0, alfa: 0.18 });
            o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.barra });
            o.extend(dibujo::marco(q[0], q[1], q[2], q[3], 1., t.linea));
            self.boton(o, "Sin color", q[0] + 5., q[1] + 5., 26., Accion::Dialogo(Act::Color(id, None)), t);
            for (i, k) in COLORES.iter().enumerate() {
                let s = [q[0] + 8. + (i % 10) as f32 * 22., q[1] + 36. + (i / 10) as f32 * 22., 19., 19.];
                o.push(Orden::Rect { x: s[0], y: s[1], w: s[2], h: s[3], color: *k });
                let encima = dentro(s, self.raton.0, self.raton.1);
                o.extend(dibujo::marco(s[0], s[1], s[2], s[3], if encima { 2. } else { 1. }, if encima { t.acento } else { t.linea }));
                self.zonas.push((s, Accion::Dialogo(Act::Color(id, Some(*k)))));
            }
        }
        self.dialogo = Some(d);
    }
    /// Draws rows of controls from (x, y). Returns where they end.
    fn filas_dialogo(&mut self, o: &mut Vec<Orden>, d: &mut Dialogo, filas: Vec<Vec<Control>>, x0: f32, mut yy: f32, marco: [f32; 2], t: &Tema) -> f32 {
        for fila in filas {
            let hf = Self::alto_fila(&fila);
            let mut xx = x0;
            for c in fila {
                xx += self.control(o, d, c, xx, yy, marco, t);
            }
            yy += hf;
        }
        yy
    }
    /// Draws one control and returns how far it advances to the right.
    fn control(&mut self, o: &mut Vec<Orden>, d: &mut Dialogo, c: Control, xx: f32, yy: f32, [x, w]: [f32; 2], t: &Tema) -> f32 {
        let ch = Self::alto_control(&c);
        match c {
            Control::Rotulo(s) => self.rotulo(o, &s, xx, yy + ch / 2., TAM, t.texto, false) + 8.,
            Control::Tenue(s) => {
                self.recortado(o, &s, xx, yy + 10., (x + w - xx - 16.).max(10.), 13., t.tenue);
                0.
            }
            Control::Columna(a, v) => {
                self.filas_dialogo(o, d, v, xx, yy, [x, w], t);
                a
            }
            Control::Campo { id, ancho } => {
                let c = [xx, yy, ancho, ch];
                let foco = d.foco == id;
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
                o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if foco { t.acento } else { t.linea }));
                let campo = d.campos.get(&id).cloned().unwrap_or_default();
                let caja = [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.];
                if foco {
                    let cara = self.fuentes.buscar("Carlito", false, false);
                    let e = self.pintar_campo(o, &campo, caja, &cara, TAM, t.texto, t);
                    self.escritos.push((Cual::Dialogo(id), e));
                } else {
                    self.recortado_crudo(o, &campo.texto, caja[0], c[1] + ch / 2., caja[2], TAM, t.texto);
                }
                self.zonas.push((c, Accion::Campo(Cual::Dialogo(id))));
                d.orden.push((id, Tipo::Campo, 0, 0));
                d.cajas.insert(id, c);
                ancho + 8.
            }
            Control::Clave { id, ancho } => {
                let c = [xx, yy, ancho, ch];
                let foco = d.foco == id;
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
                o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if foco { t.acento } else { t.linea }));
                let campo = d.campos.get(&id).cloned().unwrap_or_default();
                // Dots, one per character; the cursor keeps its place among them.
                let puntos = |i: usize| campo.texto.get(..i).map_or(0, |s| s.chars().count()) * '•'.len_utf8();
                let oculto = Campo { texto: "•".repeat(campo.texto.chars().count()), cur: puntos(campo.cur), ancla: puntos(campo.ancla) };
                let caja = [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.];
                if foco {
                    let cara = self.fuentes.buscar("Carlito", false, false);
                    // Not in `escritos`: a click places no cursor in the hidden text.
                    self.pintar_campo(o, &oculto, caja, &cara, TAM, t.texto, t);
                } else {
                    self.recortado_crudo(o, &oculto.texto, caja[0], c[1] + ch / 2., caja[2], TAM, t.texto);
                }
                self.zonas.push((c, Accion::Campo(Cual::Dialogo(id))));
                d.orden.push((id, Tipo::Campo, 0, 0));
                d.cajas.insert(id, c);
                ancho + 8.
            }
            Control::Casilla { id, texto, si } => {
                let q = [xx, yy + (ch - 14.) / 2., 14., 14.];
                self.pintar_marca(o, q, si, t);
                let tw = self.rotulo(o, &texto, xx + 22., yy + ch / 2., TAM, t.texto, false);
                let c = [xx - 3., yy + 2., tw + 28., ch - 4.];
                if d.foco == id {
                    o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., t.acento));
                }
                self.zonas.push((c, Accion::Dialogo(Act::Marcar(id))));
                d.orden.push((id, Tipo::Casilla, si as usize, 2));
                d.cajas.insert(id, c);
                tw + 36.
            }
            Control::Desplegable { id, ancho, opciones, elegida } => {
                let c = [xx, yy, ancho, ch];
                let encima = dentro(c, self.raton.0, self.raton.1);
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if encima { t.encima } else { t.campo } });
                o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if d.foco == id { t.acento } else { t.linea }));
                let s = opciones.get(elegida).cloned().unwrap_or_default();
                self.recortado(o, &s, xx + 8., yy + ch / 2., ancho - 28., TAM, t.texto);
                flecha(o, xx + ancho - 12., yy + ch / 2., t.tenue);
                self.zonas.push((c, Accion::Dialogo(Act::Desplegar(id))));
                d.orden.push((id, Tipo::Opciones, elegida, opciones.len()));
                d.cajas.insert(id, c);
                ancho + 8.
            }
            Control::Lista { id, ancho, filas, opciones, elegida } => {
                let c = [xx, yy, ancho, ch];
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
                o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if d.foco == id { t.acento } else { t.linea }));
                let n = opciones.len();
                let max = n.saturating_sub(filas);
                let mut desde = d.desde.get(&id).copied().unwrap_or(0).min(max);
                if d.foco == id || !d.desde.contains_key(&id) {
                    if elegida < desde {
                        desde = elegida;
                    } else if elegida >= desde + filas {
                        desde = elegida + 1 - filas;
                    }
                }
                d.desde.insert(id, desde);
                for (k, s) in opciones.iter().enumerate().skip(desde).take(filas) {
                    let q = [xx + 2., yy + 2. + (k - desde) as f32 * 22., ancho - 4., 22.];
                    if k == elegida {
                        o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.cabecera_activa });
                    } else if dentro(q, self.raton.0, self.raton.1) {
                        o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.encima });
                    }
                    self.recortado(o, s, q[0] + 6., q[1] + 11., q[2] - 14., TAM, t.texto);
                    self.zonas.push((q, Accion::Dialogo(Act::Elegir(id, k as u16))));
                }
                if n > filas {
                    let g = (c[3] * filas as f32 / n as f32).max(12.);
                    let p = (c[3] - g) * desde as f32 / max.max(1) as f32;
                    o.push(Orden::Rect { x: c[0] + c[2] - 5., y: c[1] + p, w: 3., h: g, color: t.tenue });
                }
                d.orden.push((id, Tipo::Lista, elegida, n));
                d.cajas.insert(id, c);
                ancho + 8.
            }
            Control::Color { id, color } => {
                let c = [xx, yy, 64., ch];
                let encima = dentro(c, self.raton.0, self.raton.1);
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if encima { t.encima } else { t.campo } });
                o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if d.foco == id { t.acento } else { t.linea }));
                let q = [xx + 6., yy + 6., 32., ch - 12.];
                match color {
                    Some(k) => o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: k }),
                    None => o.push(Orden::Linea { x0: q[0], y0: q[1] + q[3], x1: q[0] + q[2], y1: q[1], grosor: 1.2, color: 0xD03030, patron: dibujo::Patron::Continuo }),
                }
                o.extend(dibujo::marco(q[0], q[1], q[2], q[3], 1., t.linea));
                flecha(o, xx + 52., yy + ch / 2., t.tenue);
                self.zonas.push((c, Accion::Dialogo(Act::Paleta(id))));
                d.orden.push((id, Tipo::Color, 0, 0));
                d.cajas.insert(id, c);
                72.
            }
            Control::Boton { id, texto } => {
                let bw = self.ancho(&texto, TAM, false) + 20.;
                let c = [xx, yy, bw, ch];
                o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if d.foco == id { t.acento } else { t.linea }));
                self.boton(o, &texto, xx, yy, ch, Accion::Dialogo(Act::Boton(id)), t);
                d.orden.push((id, Tipo::Boton, 0, 0));
                d.cajas.insert(id, c);
                bw + 8.
            }
            Control::Pestanas { id, opciones, elegida } => {
                let n = opciones.len();
                let mut px = xx;
                for (k, s) in opciones.iter().enumerate() {
                    let tw = self.ancho(s, TAM, false) + 22.;
                    let c = [px, yy, tw, ch - 2.];
                    if k == elegida {
                        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
                        o.push(Orden::Rect { x: c[0], y: c[1] + c[3] - 2., w: c[2], h: 2., color: t.acento });
                    } else if dentro(c, self.raton.0, self.raton.1) {
                        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.encima });
                    }
                    self.rotulo(o, s, px + 11., yy + c[3] / 2., TAM, t.texto, false);
                    self.zonas.push((c, Accion::Dialogo(Act::Elegir(id, k as u16))));
                    px += tw;
                }
                o.push(Orden::Rect { x: x + 12., y: yy + ch - 1., w: w - 24., h: 1. / self.e, color: t.linea });
                if d.foco == id {
                    o.extend(dibujo::marco(xx - 2., yy, px - xx + 4., ch - 2., 1., t.acento));
                }
                d.orden.push((id, Tipo::Pestanas, elegida, n));
                px - xx
            }
            Control::Muestra(m) => {
                self.pintar_muestra(o, [xx, yy, m.ancho, m.alto], &m, t);
                m.ancho + 8.
            }
        }
    }
    pub(super) fn pintar_muestra(&mut self, o: &mut Vec<Orden>, c: Caja, m: &Muestra, t: &Tema) {
        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: m.relleno.unwrap_or(0xFFFFFF) });
        o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., t.linea));
        let (x0, y0, x1, y1) = (c[0] + 10., c[1] + 8., c[0] + c[2] - 10., c[1] + c[3] - 8.);
        let (xm, ym) = ((x0 + x1) / 2., (y0 + y1) / 2.);
        let lados = [((x0, y0), (x0, y1)), ((x1, y0), (x1, y1)), ((x0, y0), (x1, y0)), ((x0, y1), (x1, y1)), ((x0, y0), (x1, y1)), ((x0, y1), (x1, y0)), ((x0, ym), (x1, ym)), ((xm, y0), (xm, y1))];
        for (b, (a, z)) in m.bordes.iter().chain(&m.interior).zip(lados) {
            let Some((k, color)) = b else { continue };
            let (grosor, patron) = match k {
                Trazo::Medio => (2., dibujo::Patron::Continuo),
                Trazo::Grueso => (3., dibujo::Patron::Continuo),
                Trazo::Puntos => (1., dibujo::Patron::Puntos),
                Trazo::Rayas => (1., dibujo::Patron::Rayas),
                _ => (1., dibujo::Patron::Continuo),
            };
            o.push(Orden::Linea { x0: a.0, y0: a.1, x1: z.0, y1: z.1, grosor, color: *color, patron });
            if *k == Trazo::Doble {
                let (dx, dy) = if a.0 == z.0 { (3., 0.) } else { (0., 3.) };
                o.push(Orden::Linea { x0: a.0 + dx, y0: a.1 + dy, x1: z.0 + dx, y1: z.1 + dy, grosor: 1., color: *color, patron });
            }
        }
        if m.texto.is_empty() {
            return;
        }
        let cara = self.fuentes.buscar(if m.fuente.is_empty() { "Carlito" } else { &m.fuente }, m.negrita, m.cursiva);
        let tam = (m.tam * 96. / 72.).clamp(6., (c[3] - 8.).max(6.));
        let forma = self.fuentes.formar(&cara, &m.texto);
        let tw = forma.ancho * tam;
        let tx = match m.alin {
            1 => c[0] + (c[2] - tw) / 2.,
            2 => c[0] + c[2] - tw - 16.,
            _ => c[0] + 16.,
        };
        let base = c[1] + c[3] / 2. + cara.altura_x * tam * 0.6;
        let color = m.color.unwrap_or(0);
        o.push(Orden::Recorte { x: c[0] + 2., y: c[1] + 2., w: c[2] - 4., h: c[3] - 4. });
        o.push(Orden::Texto { x: tx, y: base, tam, color, forma, giro: 0. });
        if m.subrayado {
            o.push(Orden::Rect { x: tx, y: base + tam * 0.12, w: tw, h: (tam / 16.).max(1.), color });
        }
        if m.tachado {
            o.push(Orden::Rect { x: tx, y: base - cara.altura_x * tam * 0.5, w: tw, h: (tam / 16.).max(1.), color });
        }
        o.push(Orden::FinRecorte);
    }
}

/// Tip of a drop-down.
fn flecha(o: &mut Vec<Orden>, x: f32, y: f32, color: u32) {
    o.push(Orden::Poligono { puntos: vec![(x - 4., y - 2.), (x + 4., y - 2.), (x, y + 3.)], color });
}
