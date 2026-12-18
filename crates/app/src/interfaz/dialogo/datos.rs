//! Data and sheet tools: fill series, multi-column sort, remove duplicates, text to
//! columns, and the sheet tab menu (hide, move or copy, tab colour, protection).
use super::*;
use ::hoja::datos::{Serie, Unidad};
use ::hoja::{letras, Hoja, Rango, Tipo as TipoCelda, MAX_COLS, MAX_FILAS};

const TIPOS: [&str; 3] = ["Lineal", "Geométrica", "Fecha"];
const UNIDADES: [(&str, Unidad); 4] = [("Día", Unidad::Dia), ("Día laborable", Unidad::Laborable), ("Mes", Unidad::Mes), ("Año", Unidad::Anio)];
/// At most this many sort keys and duplicate columns in the dialogs.
const CLAVES: usize = 3;
const MAX_COLUMNAS: usize = 16;

mod sort_dialog;

/// The contiguous block of data around a cell, bounded by the used area.
fn region(h: &Hoja, f: u32, c: u32) -> Rango {
    let llena = |f: u32, c: u32| h.celda(f, c).is_some_and(|x| x.tipo != TipoCelda::Vacia || x.formula);
    let (fm, cm) = (h.usadas.0.max(1) - 1, h.usadas.1.max(1) - 1);
    let mut r = Rango::una(f.min(fm), c.min(cm));
    // Grows while the next row or column has something; capped to the used area.
    loop {
        let antes = r;
        if r.f1 < fm && (r.c0..=r.c1).any(|c| llena(r.f1 + 1, c)) {
            r.f1 += 1;
        }
        if r.f0 > 0 && (r.c0..=r.c1).any(|c| llena(r.f0 - 1, c)) {
            r.f0 -= 1;
        }
        if r.c1 < cm && (r.f0..=r.f1.min(r.f0 + 2000)).any(|f| llena(f, r.c1 + 1)) {
            r.c1 += 1;
        }
        if r.c0 > 0 && (r.f0..=r.f1.min(r.f0 + 2000)).any(|f| llena(f, r.c0 - 1)) {
            r.c0 -= 1;
        }
        if r == antes {
            return r;
        }
    }
}
/// The range a data tool works on: the selection, or the block around the cell.
fn rango_datos(h: &Hoja, r: Rango, a: (u32, u32)) -> Rango {
    if r.f0 == r.f1 && r.c0 == r.c1 {
        return region(h, a.0, a.1);
    }
    let (fm, cm) = (h.usadas.0.max(1) - 1, h.usadas.1.max(1) - 1);
    Rango { f1: r.f1.min(fm).max(r.f0), c1: r.c1.min(cm).max(r.c0), ..r }
}
/// A first row of texts over a row that is not all text looks like a header.
fn tiene_encabezado(h: &Hoja, r: Rango) -> bool {
    let texto = |f: u32, c: u32| h.celda(f, c).is_some_and(|x| matches!(x.tipo, TipoCelda::Compartido | TipoCelda::Propio));
    r.f1 > r.f0 && (r.c0..=r.c1).all(|c| texto(r.f0, c)) && (r.c0..=r.c1).any(|c| !texto(r.f0 + 1, c))
}
fn nombres_columnas(l: &::hoja::Libro, h: &Hoja, r: Rango, encabezado: bool) -> Vec<String> {
    (r.c0..=r.c1)
        .take(MAX_COLUMNAS)
        .map(|c| {
            let t = if encabezado { l.visible(h, r.f0, c) } else { String::new() };
            if t.trim().is_empty() { trf!("Columna {}", letras(c)) } else { t.chars().take(30).collect() }
        })
        .collect()
}

/// Sheet tab and data menu commands with no dialog.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum HaceHoja {
    Ocultar(u16),
    Area(bool),
    /// Row (or column) page break at the cursor: put or take away.
    Salto(bool, bool),
}

impl App {
    /// Extra entries for the sheet tab menu.
    pub(in super::super) fn opciones_hoja(&mut self, i: usize, v: &mut Vec<barra::Opcion>) {
        let Some(vh) = self.vista_hoja() else { return };
        if vh.libro.hojas.get(i).is_none() {
            return;
        }
        let ocultas = vh.libro.hojas.iter().any(|h| h.oculta);
        let i16 = i.min(u16::MAX as usize) as u16;
        let abre = |a: Abre| Accion::Dialogo(Act::Abrir(a));
        let hace = |a: HaceHoja| Accion::Dialogo(Act::HacerHoja(a));
        v.extend([op("Mover o copiar…", "", abre(Abre::MoverHoja(i16))), op("Color de pestaña…", "", abre(Abre::ColorHoja(i16))), op("Ocultar hoja", "", hace(HaceHoja::Ocultar(i16)))]);
        if ocultas {
            v.push(op("Mostrar hojas ocultas…", "", abre(Abre::MostrarHojas)));
        }
        v.extend(self.opcion_proteger(Some(i)));
    }
    /// Entries of the «Datos» menu that belong to this module.
    pub(in super::super) fn opciones_datos(&mut self, v: &mut Vec<barra::Opcion>) {
        let abre = |a: Abre| Accion::Dialogo(Act::Abrir(a));
        let hace = |a: HaceHoja| Accion::Dialogo(Act::HacerHoja(a));
        let area = self.vista_hoja().is_some_and(|v| !v.libro.zona_impresa(v.idx).0.is_empty());
        v.extend([
            raya(),
            op("Ordenar…", "", abre(Abre::Ordenar)),
            op("Rellenar serie…", "", abre(Abre::Serie)),
            op("Quitar duplicados…", "", abre(Abre::Duplicados)),
            op("Texto en columnas…", "", abre(Abre::Columnas)),
            op("Filtro estándar…", "", abre(Abre::Estandar(u16::MAX))),
            op("Gestionar nombres…", "Ctrl+F3", abre(Abre::Nombres)),
            op("Insertar imagen…", "", Accion::Imagen),
            raya(),
            op("Definir área de impresión", "", hace(HaceHoja::Area(true))),
        ]);
        if area {
            v.push(op("Quitar área de impresión", "", hace(HaceHoja::Area(false))));
        }
        v.push(op("Impresión de la hoja…", "", abre(Abre::ImpresionHoja)));
        let saltos = self.opciones_saltos();
        v.extend(saltos);
        let activa = self.vista_hoja().map(|v| v.idx);
        v.push(raya());
        v.extend(self.opcion_proteger(activa));
        v.extend(self.opcion_proteger(None));
    }
    pub(in super::super) fn hacer_hoja(&mut self, a: HaceHoja) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((hoja, r, _)) = self.activa() else { return };
        match a {
            HaceHoja::Ocultar(i) => {
                let i = i as usize;
                if self.editar(|e, v| e.ocultar_hoja(&mut v.libro, i, true)).is_some() {
                    if let Some(v) = self.vista_hoja().filter(|v| v.idx == i) {
                        let j = v.libro.activa;
                        v.ir_a_hoja(j);
                    }
                }
            }
            HaceHoja::Salto(filas, poner) => self.poner_salto(filas, poner),
            HaceHoja::Area(si) => {
                let r = si.then_some(r);
                if self.editar(|e, v| e.area_impresion(&mut v.libro, hoja, r)).is_some() {
                    self.anotar(if si { trf!("Área de impresión: {}", r.map(|r| r.a1()).unwrap_or_default()) } else { "Sin área de impresión: se imprime toda la hoja".into() });
                }
            }
        }
    }
    /// Opens the dialogs of this module.
    pub(in super::super) fn abrir_datos(&mut self, a: Abre) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((hoja, r, celda)) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        let l = &v.libro;
        let protegida = h.protegida && !matches!(a, Abre::MoverHoja(_) | Abre::MostrarHojas);
        if protegida {
            return self.avisar("La hoja está protegida");
        }
        let (que, campos, foco): (Box<dyn Contenido>, Vec<(u8, String)>, u8) = match a {
            Abre::Serie => {
                let en_filas = r.f0 == r.f1 && r.c1 > r.c0;
                let fecha = h.celda(r.f0, r.c0).is_some_and(|x| x.tipo == TipoCelda::Num && l.estilos.formato(x.estilo).es_fecha());
                let d = RellenarSerie { hoja, rango: r, en_filas, tipo: if fecha { 2 } else { 0 }, unidad: 0, f1904: l.f1904 };
                (Box::new(d), vec![(1, "1".into()), (2, String::new())], 1)
            }
            Abre::Ordenar => {
                let r = rango_datos(&h, r, celda);
                let encabezado = tiene_encabezado(&h, r);
                let col = (celda.1.clamp(r.c0, r.c1) - r.c0) as usize;
                let rows = [sort_dialog::row_names(l, &h, r, false), sort_dialog::row_names(l, &h, r, true)];
                let d = Ordenar { hoja, rango: r, encabezado, nombres: [nombres_columnas(l, &h, r, false), nombres_columnas(l, &h, r, true)], claves: [(col + 1, false), (0, false), (0, false)], options: Default::default(), rows };
                (Box::new(d), vec![], 10)
            }
            Abre::Duplicados => {
                let r = rango_datos(&h, r, celda);
                let encabezado = tiene_encabezado(&h, r);
                let n = ((r.c1 - r.c0 + 1) as usize).min(MAX_COLUMNAS);
                let d = Duplicados { hoja, rango: r, encabezado, nombres: [nombres_columnas(l, &h, r, false), nombres_columnas(l, &h, r, true)], marcadas: vec![true; n] };
                (Box::new(d), vec![], 10)
            }
            Abre::Columnas => {
                if r.c0 != r.c1 {
                    return self.avisar("Elige una sola columna para separar su texto");
                }
                let d = TextoColumnas { hoja, rango: r, seps: [false, true, false, false], juntar: false };
                (Box::new(d), vec![(1, String::new())], 11)
            }
            Abre::MoverHoja(i) => {
                let nombres = l.hojas.iter().map(|h| h.nombre.clone()).collect();
                (Box::new(MoverHoja { hoja: i as usize, nombres, destino: (i as usize + 1).min(l.hojas.len()), copiar: false }), vec![], 10)
            }
            Abre::ColorHoja(i) => {
                let color = l.hojas.get(i as usize).and_then(|h| h.color_pestana);
                (Box::new(ColorHoja { hoja: i as usize, color, nombre: l.hojas.get(i as usize).map(|h| h.nombre.clone()).unwrap_or_default() }), vec![], 10)
            }
            Abre::MostrarHojas => {
                let ocultas: Vec<(usize, String)> = l.hojas.iter().enumerate().filter(|x| x.1.oculta).map(|(i, h)| (i, h.nombre.clone())).collect();
                if ocultas.is_empty() {
                    return self.avisar("No hay hojas ocultas");
                }
                (Box::new(MostrarHojas { ocultas, elegida: 0 }), vec![], 10)
            }
            _ => return,
        };
        self.abrir_dialogo(que, campos, foco);
    }
}

// ---------- Fill series ----------

struct RellenarSerie {
    hoja: usize,
    rango: Rango,
    en_filas: bool,
    tipo: usize,
    unidad: usize,
    f1904: bool,
}
impl Contenido for RellenarSerie {
    fn titulo(&self) -> String {
        "Rellenar serie".into()
    }
    fn ancho(&self) -> f32 {
        420.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let rot = |s: &str| Control::Rotulo(s.into());
        let des = |id, v: Vec<String>, e| Control::Desplegable { id, ancho: 180., opciones: v, elegida: e };
        let mut f = vec![
            vec![rot("Dirección    "), des(10, vec!["Hacia abajo".into(), "Hacia la derecha".into()], self.en_filas as usize)],
            vec![rot("Tipo             "), des(11, TIPOS.iter().map(|s| s.to_string()).collect(), self.tipo)],
        ];
        if self.tipo == 2 {
            f.push(vec![rot("Unidad         "), des(12, UNIDADES.iter().map(|x| x.0.to_string()).collect(), self.unidad)]);
        }
        f.push(vec![rot("Incremento  "), Control::Campo { id: 1, ancho: 180. }]);
        f.push(vec![rot("Límite          "), Control::Campo { id: 2, ancho: 180. }]);
        f.push(vec![Control::Tenue("Empieza en la primera celda de lo elegido. Sin límite, llena lo elegido.".into())]);
        f
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(10, i) => self.en_filas = i == 1,
            Act::Elegir(11, i) => self.tipo = i as usize % TIPOS.len(),
            Act::Elegir(12, i) => self.unidad = i as usize % UNIDADES.len(),
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let paso = numero(d.texto(1)).ok_or("El incremento tiene que ser un número")?;
        let lim = d.texto(2).trim();
        let limite = match lim {
            "" => None,
            t => Some(::hoja::entrada::numero(t, ::hoja::evaluar::hoy(self.f1904), self.f1904).map(|x| x.0).ok_or("El límite tiene que ser un número o una fecha")?),
        };
        let tipo = match self.tipo {
            0 => Serie::Lineal,
            1 => Serie::Geometrica,
            _ => Serie::Fecha(UNIDADES[self.unidad].1),
        };
        // Without a limit, a single cell fills nothing: take the rest of the column or row.
        let mut r = self.rango;
        if r.f0 == r.f1 && r.c0 == r.c1 {
            if limite.is_none() {
                return Err("Elige hasta dónde llenar o pon un límite".into());
            }
            if self.en_filas {
                r.c1 = MAX_COLS - 1;
            } else {
                r.f1 = MAX_FILAS - 1;
            }
        }
        let (hoja, en_filas) = (self.hoja, self.en_filas);
        let hecho = app.editar(|e, v| e.rellenar_serie(&mut v.libro, hoja, r, en_filas, tipo, paso, limite)).ok_or_else(|| condicional::nota(app))?;
        if let Some(v) = app.vista_hoja() {
            v.elegir(hecho);
        }
        Ok(())
    }
}

// ---------- Sort ----------

struct Ordenar {
    hoja: usize,
    rango: Rango,
    encabezado: bool,
    /// Column names without and with the header.
    nombres: [Vec<String>; 2],
    /// Column (0 = none) and descending, for each key.
    claves: [(usize, bool); CLAVES],
    /// Options, and the row names for sorting left to right (without and with labels).
    options: ::hoja::sort_options::SortOptions,
    rows: [Vec<String>; 2],
}
impl Contenido for Ordenar {
    fn titulo(&self) -> String {
        trf!("Ordenar {}", self.rango.a1())
    }
    fn ancho(&self) -> f32 {
        460.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut cols = vec!["(ninguna)".to_string()];
        cols.extend(if self.options.columns { &self.rows } else { &self.nombres }[self.encabezado as usize].iter().cloned());
        let header = if self.options.columns { "La primera columna tiene los rótulos" } else { "La primera fila es el encabezado" };
        let mut f = vec![vec![Control::Casilla { id: 9, texto: header.into(), si: self.encabezado }]];
        for (k, (c, desc)) in self.claves.iter().enumerate() {
            let rot = ["Ordenar por  ", "Luego por      ", "Y luego por   "][k];
            let mut opciones = cols.clone();
            if k == 0 {
                opciones.remove(0);
            }
            let elegida = if k == 0 { c.saturating_sub(1) } else { *c };
            f.push(vec![
                Control::Rotulo(rot.into()),
                Control::Desplegable { id: 10 + k as u8 * 2, ancho: 180., opciones, elegida },
                Control::Desplegable { id: 11 + k as u8 * 2, ancho: 130., opciones: vec!["Ascendente".into(), "Descendente".into()], elegida: *desc as usize },
            ]);
        }
        f.extend(sort_dialog::option_rows(&self.options));
        f
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        match a {
            Act::Marcar(9) => self.encabezado = !self.encabezado,
            Act::Elegir(id @ 10..=15, i) => {
                let k = ((id - 10) / 2) as usize;
                if (id - 10) % 2 == 0 {
                    self.claves[k].0 = if k == 0 { i as usize + 1 } else { i as usize };
                } else {
                    self.claves[k].1 = i == 1;
                }
            }
            a => {
                if sort_dialog::touch(&mut self.options, a) {
                    self.claves = [(1, false), (0, false), (0, false)];
                }
            }
        }
    }
    fn aceptar(&mut self, app: &mut App, _: &mut Dialogo) -> Result<(), String> {
        let r = self.rango;
        let first = if self.options.columns { r.f0 } else { r.c0 };
        let claves: Vec<(u32, bool)> = self.claves.iter().filter(|x| x.0 > 0).map(|x| (first + x.0 as u32 - 1, x.1)).collect();
        let (hoja, enc, o) = (self.hoja, self.encabezado, self.options);
        app.editar(|e, v| e.sort_with(&mut v.libro, hoja, r, &claves, enc, o)).ok_or_else(|| condicional::nota(app))?;
        if let Some(v) = app.vista_hoja() {
            v.elegir(r);
        }
        Ok(())
    }
}

// ---------- Remove duplicates ----------

struct Duplicados {
    hoja: usize,
    rango: Rango,
    encabezado: bool,
    nombres: [Vec<String>; 2],
    marcadas: Vec<bool>,
}
impl Contenido for Duplicados {
    fn titulo(&self) -> String {
        trf!("Quitar duplicados de {}", self.rango.a1())
    }
    fn ancho(&self) -> f32 {
        460.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut f = vec![
            vec![Control::Casilla { id: 9, texto: "La primera fila es el encabezado".into(), si: self.encabezado }],
            vec![Control::Tenue("Una fila se repite si coincide en estas columnas:".into())],
        ];
        let n = &self.nombres[self.encabezado as usize];
        for par in self.marcadas.chunks(2).enumerate() {
            let fila = par.1.iter().enumerate().map(|(j, si)| {
                let k = par.0 * 2 + j;
                let t: String = n.get(k).cloned().unwrap_or_default();
                Control::Casilla { id: 20 + k as u8, texto: format!("{t:<28}"), si: *si }
            });
            f.push(fila.collect());
        }
        f
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        match a {
            Act::Marcar(9) => self.encabezado = !self.encabezado,
            Act::Marcar(k @ 20..=60) => {
                if let Some(x) = self.marcadas.get_mut((k - 20) as usize) {
                    *x = !*x;
                }
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, _: &mut Dialogo) -> Result<(), String> {
        let r = self.rango;
        let cols: Vec<u32> = self.marcadas.iter().enumerate().filter(|x| *x.1).map(|(k, _)| r.c0 + k as u32).collect();
        let (hoja, enc) = (self.hoja, self.encabezado);
        let n = app.editar(|e, v| e.quitar_duplicados(&mut v.libro, hoja, r, &cols, enc)).ok_or_else(|| condicional::nota(app))?;
        app.anotar(match n {
            0 => "No había filas repetidas".to_string(),
            1 => "Quitada 1 fila repetida".to_string(),
            n => trf!("Quitadas {} filas repetidas", n),
        });
        Ok(())
    }
}

// ---------- Text to columns ----------

struct TextoColumnas {
    hoja: usize,
    rango: Rango,
    /// Tab, semicolon, comma, space.
    seps: [bool; 4],
    juntar: bool,
}
impl Contenido for TextoColumnas {
    fn titulo(&self) -> String {
        "Texto en columnas".into()
    }
    fn ancho(&self) -> f32 {
        440.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let caja = |id: u8, t: &str, si: bool| Control::Casilla { id, texto: t.into(), si };
        vec![
            vec![Control::Tenue("Separar por:".into())],
            vec![caja(10, "Tabulación", self.seps[0]), caja(11, "Punto y coma", self.seps[1]), caja(12, "Coma", self.seps[2]), caja(13, "Espacio", self.seps[3])],
            vec![Control::Rotulo("Otro ".into()), Control::Campo { id: 1, ancho: 60. }],
            vec![caja(14, "Juntar los separadores seguidos", self.juntar)],
            vec![Control::Tenue("Lo de la derecha de la columna se sobrescribe.".into())],
        ]
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        match a {
            Act::Marcar(k @ 10..=13) => self.seps[(k - 10) as usize] = !self.seps[(k - 10) as usize],
            Act::Marcar(14) => self.juntar = !self.juntar,
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let mut seps: Vec<char> = ['\t', ';', ',', ' '].iter().zip(self.seps).filter(|x| x.1).map(|x| *x.0).collect();
        seps.extend(d.texto(1).chars().filter(|c| !c.is_control()).take(4));
        if seps.is_empty() {
            return Err("Elige un separador".into());
        }
        let (hoja, r, juntar) = (self.hoja, self.rango, self.juntar);
        let hecho = app.editar(|e, v| e.texto_en_columnas(&mut v.libro, hoja, r, &seps, juntar)).ok_or_else(|| condicional::nota(app))?;
        if let Some(v) = app.vista_hoja() {
            v.elegir(hecho);
        }
        Ok(())
    }
}

// ---------- Sheets ----------

struct MoverHoja {
    hoja: usize,
    nombres: Vec<String>,
    /// Position before which it goes; the last one is «al final».
    destino: usize,
    copiar: bool,
}
impl Contenido for MoverHoja {
    fn titulo(&self) -> String {
        trf!("Mover o copiar «{}»", self.nombres.get(self.hoja).cloned().unwrap_or_default())
    }
    fn ancho(&self) -> f32 {
        380.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut v = self.nombres.clone();
        v.push("(al final)".into());
        vec![
            vec![Control::Tenue("Delante de:".into())],
            vec![Control::Lista { id: 10, ancho: 340., filas: 7, opciones: v, elegida: self.destino }],
            vec![Control::Casilla { id: 11, texto: "Hacer una copia".into(), si: self.copiar }],
        ]
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(10, i) => self.destino = (i as usize).min(self.nombres.len()),
            Act::Marcar(11) => self.copiar = !self.copiar,
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, _: &mut Dialogo) -> Result<(), String> {
        let i = self.hoja;
        let ir = if self.copiar {
            let (k, perdido) = app.editar(|e, v| e.copiar_hoja(&mut v.libro, i)).ok_or_else(|| condicional::nota(app))?;
            // The copy is born right after the original; then it goes where asked.
            let (d, n) = (self.destino, self.nombres.len());
            let p = if d >= n { n + 1 } else if d <= i { d } else { d + 1 };
            let a = if p > k { p - 1 } else { p };
            if a != k {
                app.editar(|e, v| e.mover_hoja(&mut v.libro, k, a)).ok_or_else(|| condicional::nota(app))?;
            }
            if perdido {
                app.anotar("La copia no lleva gráficos, imágenes, comentarios ni tablas");
            }
            a
        } else {
            let a = if self.destino > i { self.destino - 1 } else { self.destino };
            let a = a.min(self.nombres.len() - 1);
            app.editar(|e, v| e.mover_hoja(&mut v.libro, i, a)).ok_or_else(|| condicional::nota(app))?;
            a
        };
        if let Some(v) = app.vista_hoja() {
            v.ir_a_hoja(ir);
        }
        Ok(())
    }
}

struct ColorHoja {
    hoja: usize,
    nombre: String,
    color: Option<u32>,
}
impl Contenido for ColorHoja {
    fn titulo(&self) -> String {
        trf!("Color de la pestaña «{}»", self.nombre)
    }
    fn ancho(&self) -> f32 {
        340.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        vec![vec![Control::Rotulo("Color ".into()), Control::Color { id: 10, color: self.color }]]
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        if let Act::Color(10, c) = a {
            self.color = c;
        }
    }
    fn aceptar(&mut self, app: &mut App, _: &mut Dialogo) -> Result<(), String> {
        let (i, c) = (self.hoja, self.color);
        app.editar(|e, v| e.color_pestana(&mut v.libro, i, c)).map(|_| ()).ok_or_else(|| condicional::nota(app))
    }
}

struct MostrarHojas {
    ocultas: Vec<(usize, String)>,
    elegida: usize,
}
impl Contenido for MostrarHojas {
    fn titulo(&self) -> String {
        "Mostrar hoja oculta".into()
    }
    fn ancho(&self) -> f32 {
        340.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        vec![vec![Control::Lista { id: 10, ancho: 300., filas: 6, opciones: self.ocultas.iter().map(|x| x.1.clone()).collect(), elegida: self.elegida }]]
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        if let Act::Elegir(10, i) = a {
            self.elegida = (i as usize).min(self.ocultas.len() - 1);
        }
    }
    fn aceptar(&mut self, app: &mut App, _: &mut Dialogo) -> Result<(), String> {
        let i = self.ocultas[self.elegida].0;
        app.editar(|e, v| e.ocultar_hoja(&mut v.libro, i, false)).ok_or_else(|| condicional::nota(app))?;
        if let Some(v) = app.vista_hoja() {
            v.ir_a_hoja(i);
        }
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn region_y_encabezado() {
        let mut q = ::hoja::nuevo::plantilla("H");
        let mut l = ::hoja::Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = ::hoja::edicion::Editor::de_paquete(q).unwrap();
        let v = [(1, 1, "Nombre"), (1, 2, "Edad"), (2, 1, "Ana"), (2, 2, "3"), (3, 1, "Eva"), (3, 2, "4"), (6, 6, "lejos")];
        e.escribir(&mut l, 0, v.iter().map(|x| (x.0, x.1, x.2.to_string())).collect()).unwrap();
        let h = l.hojas[0].clone();
        let r = region(&h, 2, 2);
        assert_eq!(r, Rango::leer("B2:C4").unwrap());
        assert!(tiene_encabezado(&h, r));
        assert_eq!(nombres_columnas(&l, &h, r, true), ["Nombre", "Edad"]);
        assert_eq!(rango_datos(&h, Rango { f0: 0, c0: 1, f1: MAX_FILAS - 1, c1: 1 }, (0, 1)), Rango::leer("B1:B7").unwrap());
    }
}
