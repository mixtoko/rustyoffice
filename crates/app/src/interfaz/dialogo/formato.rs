//! Formato de celdas (Ctrl+1): números, alineación, fuente, bordes, relleno y protección.
use super::*;
use ::hoja::estilos::{AlinH, AlinV};
use ::hoja::{Estilizar, LadoBorde, Rango};
use ooxml::formato::Formato as Codigo;

const PAGINAS: [&str; 6] = ["Números", "Alineación", "Fuente", "Bordes", "Relleno", "Protección"];
const CATEGORIAS: [&str; 11] = ["General", "Número", "Moneda", "Contabilidad", "Fecha", "Hora", "Porcentaje", "Fracción", "Científico", "Texto", "Personalizado"];
const NEGATIVOS: [&str; 4] = ["-1.234,10", "-1.234,10 en rojo", "(1.234,10)", "(1.234,10) en rojo"];
const MONEDAS: [&str; 4] = ["€", "$", "£", "Sin símbolo"];
const FECHAS: [&str; 10] = ["dd/mm/yyyy", "d/m/yy", "dd/mm/yy", "d-mmm-yy", "d-mmm", "mmm-yy", "d \"de\" mmmm \"de\" yyyy", "dddd, d \"de\" mmmm \"de\" yyyy", "yyyy-mm-dd", "dd/mm/yyyy h:mm"];
const FECHAS_US: [&str; 10] = ["m/d/yyyy", "m/d/yy", "mm/dd/yy", "d-mmm-yy", "d-mmm", "mmm-yy", "mmmm d, yyyy", "dddd, mmmm d, yyyy", "yyyy-mm-dd", "m/d/yyyy h:mm"];
const FECHAS_GB: [&str; 10] = ["dd/mm/yyyy", "d/m/yy", "dd/mm/yy", "d-mmm-yy", "d-mmm", "mmm-yy", "d mmmm yyyy", "dddd, d mmmm yyyy", "yyyy-mm-dd", "dd/mm/yyyy hh:mm"];
/// Date formats as the locale writes them.
fn fechas() -> &'static [&'static str; 10] {
    match ::ooxml::regional::actual().regional {
        ::ooxml::regional::Regional::EnUs => &FECHAS_US,
        ::ooxml::regional::Regional::EnGb => &FECHAS_GB,
        _ => &FECHAS,
    }
}
const HORAS: [&str; 8] = ["h:mm", "h:mm:ss", "hh:mm", "h:mm AM/PM", "h:mm:ss AM/PM", "[h]:mm:ss", "mm:ss", "mm:ss.0"];
const FRACCIONES: [&str; 9] = ["# ?/?", "# ??/??", "# ???/???", "# ?/2", "# ?/4", "# ?/8", "# ??/16", "# ?/10", "# ??/100"];
const HORIZONTAL: [(&str, AlinH); 7] = [
    ("General", AlinH::General),
    ("Izquierda", AlinH::Izquierda),
    ("Centro", AlinH::Centro),
    ("Derecha", AlinH::Derecha),
    ("Rellenar", AlinH::Rellenar),
    ("Justificar", AlinH::Justificar),
    ("Centrar en la selección", AlinH::CentroSeleccion),
];
const VERTICAL: [(&str, AlinV); 3] = [("Arriba", AlinV::Arriba), ("Centro", AlinV::Centro), ("Abajo", AlinV::Abajo)];
const TRAZOS: [(&str, Trazo); 6] = [("Fino", Trazo::Fino), ("Medio", Trazo::Medio), ("Grueso", Trazo::Grueso), ("Doble", Trazo::Doble), ("Puntos", Trazo::Puntos), ("Rayas", Trazo::Rayas)];
const LADOS: [&str; 8] = ["Izquierda", "Derecha", "Arriba", "Abajo", "Diagonal ↘", "Diagonal ↗", "Interior horizontal", "Interior vertical"];
const POSICIONES: [&str; 3] = ["Normal", "Superíndice", "Subíndice"];

// Campos.
const DECIMALES: u8 = 1;
const CODIGO: u8 = 2;
const SANGRIA: u8 = 3;
const GIRO: u8 = 4;
const TAMANO: u8 = 5;

/// Todo lo que el diálogo deja elegir. Se compara con cómo estaba para cambiar solo lo tocado.
#[derive(Clone, PartialEq)]
struct Valores {
    categoria: usize,
    miles: bool,
    negativos: usize,
    moneda: usize,
    fecha: usize,
    hora: usize,
    fraccion: usize,
    alin_h: usize,
    alin_v: usize,
    ajustar: bool,
    reducir: bool,
    apilado: bool,
    fuente: usize,
    negrita: bool,
    cursiva: bool,
    subrayado: bool,
    tachado: bool,
    posicion: usize,
    color: Option<u32>,
    lados: [Option<(Trazo, u32)>; 8],
    relleno: Option<u32>,
    bloqueada: bool,
    oculta: bool,
}

pub(in super::super) struct Formato {
    hoja: usize,
    rango: Rango,
    pagina: usize,
    v: Valores,
    antes: Valores,
    /// Campos como estaban al abrir.
    campos0: Vec<(u8, String)>,
    tocados: [bool; 8],
    trazo: usize,
    color_borde: u32,
    fuentes: Vec<String>,
    codigo0: String,
    /// Valor de la celda para la vista previa.
    valor: Option<f64>,
    texto: String,
    f1904: bool,
}

/// Código del formato con esas opciones.
fn generar(v: &Valores, dec: usize, propio: &str) -> String {
    let d = if dec > 0 { format!(".{}", "0".repeat(dec.min(15))) } else { String::new() };
    let num = format!("{}{d}", if v.miles { "#,##0" } else { "0" });
    let negativos = |p: &str| match v.negativos {
        1 => format!("{p};[Red]\\-{p}"),
        2 => format!("{p}_);\\({p}\\)"),
        3 => format!("{p}_);[Red]\\({p}\\)"),
        _ => p.to_string(),
    };
    match v.categoria {
        1 => negativos(&num),
        2 => {
            let p = format!("#,##0{d}");
            let p = match v.moneda {
                0 => format!("{p}\\ \"€\""),
                1 => format!("\"$\"{p}"),
                2 => format!("\"£\"{p}"),
                _ => p,
            };
            if v.negativos % 2 == 1 { format!("{p};[Red]\\-{p}") } else { p }
        }
        3 => {
            let q = "?".repeat(dec.min(15));
            let (a, b) = match v.moneda {
                0 => ("", "\\ \"€\""),
                1 => ("\"$\"", ""),
                2 => ("\"£\"", ""),
                _ => ("", ""),
            };
            let cero = if dec > 0 { format!("\"-\"{q}") } else { "\"-\"".into() };
            format!("_-{a}* #,##0{d}{b}_-;\\-{a}* #,##0{d}{b}_-;_-{a}* {cero}{b}_-;_-@_-")
        }
        4 => fechas()[v.fecha % FECHAS.len()].into(),
        5 => HORAS[v.hora % HORAS.len()].into(),
        6 => format!("0{d}%"),
        7 => FRACCIONES[v.fraccion % FRACCIONES.len()].into(),
        8 => format!("0{d}E+00"),
        9 => "@".into(),
        10 => propio.to_string(),
        _ => "General".into(),
    }
}

/// Reconoce un código entre los que el diálogo sabe hacer. Devuelve las opciones y los decimales.
fn reconocer(codigo: &str, base: &Valores) -> Option<(Valores, usize)> {
    let mut v = base.clone();
    for cat in 0..10 {
        v.categoria = cat;
        let (decs, otros): (std::ops::RangeInclusive<usize>, usize) = match cat {
            1 => (0..=10, 8),
            2 => (0..=10, 8),
            3 => (0..=10, 4),
            4 => (0..=0, FECHAS.len()),
            5 => (0..=0, HORAS.len()),
            6 | 8 => (0..=10, 1),
            7 => (0..=0, FRACCIONES.len()),
            _ => (0..=0, 1),
        };
        for d in decs {
            for k in 0..otros {
                match cat {
                    1 => (v.miles, v.negativos) = (k / 4 == 1, k % 4),
                    2 => (v.moneda, v.negativos) = (k / 2, k % 2),
                    3 => v.moneda = k,
                    4 => v.fecha = k,
                    5 => v.hora = k,
                    7 => v.fraccion = k,
                    _ => {}
                }
                if generar(&v, d, "").eq_ignore_ascii_case(codigo) {
                    return Some((v, d));
                }
            }
        }
    }
    None
}

impl Formato {
    fn codigo(&self, c: &HashMap<u8, Campo>) -> String {
        let dec = c.get(&DECIMALES).and_then(|x| numero(&x.texto)).unwrap_or(0.).clamp(0., 15.) as usize;
        generar(&self.v, dec, c.get(&CODIGO).map_or("", |x| x.texto.as_str()))
    }
    fn muestra(&self, c: &HashMap<u8, Campo>, texto: Option<String>) -> Box<Muestra> {
        let v = &self.v;
        let tam = c.get(&TAMANO).and_then(|x| numero(&x.texto)).unwrap_or(11.).clamp(1., 409.) as f32;
        Box::new(Muestra {
            ancho: 300.,
            alto: 64.,
            texto: texto.unwrap_or_else(|| if self.texto.is_empty() { "AaBbYyZz".into() } else { self.texto.clone() }),
            fuente: self.fuentes.get(v.fuente).cloned().unwrap_or_default(),
            tam,
            negrita: v.negrita,
            cursiva: v.cursiva,
            subrayado: v.subrayado,
            tachado: v.tachado,
            color: v.color,
            relleno: v.relleno,
            alin: match HORIZONTAL[v.alin_h % 7].1 {
                AlinH::Centro | AlinH::CentroSeleccion => 1,
                AlinH::Derecha => 2,
                _ => 0,
            },
            bordes: [v.lados[0], v.lados[1], v.lados[2], v.lados[3], v.lados[4], v.lados[5]],
            interior: [v.lados[6], v.lados[7]],
        })
    }
    fn multiple(&self) -> bool {
        (self.rango.f0, self.rango.c0) != (self.rango.f1, self.rango.c1)
    }
    fn vista_previa(&self, c: &HashMap<u8, Campo>) -> String {
        let k = Codigo::analizar(&self.codigo(c));
        let v = match (self.valor, self.v.categoria) {
            (Some(x), _) => x,
            (None, 4 | 5) => ::hoja::evaluar::hoy(self.f1904) + 0.5625,
            (None, 7) => 1.25,
            (None, 6) => 0.1234,
            (None, _) if !self.texto.is_empty() => return k.texto(&self.texto).texto,
            _ => -1234.5678,
        };
        k.numero(v, self.f1904).texto
    }
    fn filas_de(&self, c: &HashMap<u8, Campo>) -> Vec<Vec<Control>> {
        let v = &self.v;
        let mut f = vec![vec![Control::Pestanas { id: 0, opciones: PAGINAS.to_vec(), elegida: self.pagina }]];
        let rot = |s: &str| Control::Rotulo(s.into());
        let caja = |id: u8, s: &str, si: bool| Control::Casilla { id, texto: s.into(), si };
        let lista = |id: u8, ancho: f32, v: &[&str], e: usize| Control::Desplegable { id, ancho, opciones: v.iter().map(|s| s.to_string()).collect(), elegida: e };
        match self.pagina {
            0 => {
                let mut der: Vec<Vec<Control>> = vec![];
                let dec = || vec![rot("Decimales"), Control::Campo { id: DECIMALES, ancho: 60. }];
                match v.categoria {
                    1 => {
                        der.push(dec());
                        der.push(vec![caja(11, "Separador de miles", v.miles)]);
                        der.push(vec![rot("Negativos"), lista(12, 170., &NEGATIVOS, v.negativos)]);
                    }
                    2 => {
                        der.push(dec());
                        der.push(vec![rot("Símbolo"), lista(13, 120., &MONEDAS, v.moneda)]);
                        der.push(vec![caja(11, "Negativos en rojo", v.negativos % 2 == 1)]);
                    }
                    3 => {
                        der.push(dec());
                        der.push(vec![rot("Símbolo"), lista(13, 120., &MONEDAS, v.moneda)]);
                    }
                    4 | 5 | 7 => {
                        let (id, lv, e): (u8, &[&str], usize) = match v.categoria {
                            4 => (14, fechas(), v.fecha),
                            5 => (15, &HORAS, v.hora),
                            _ => (16, &FRACCIONES, v.fraccion),
                        };
                        let x = if v.categoria == 7 { 1.25 } else { self.valor.filter(|x| *x >= 0.).unwrap_or_else(|| ::hoja::evaluar::hoy(self.f1904) + 0.5625) };
                        let ops = lv.iter().map(|k| Codigo::analizar(k).numero(x, self.f1904).texto).collect();
                        der.push(vec![Control::Lista { id, ancho: 300., filas: 7, opciones: ops, elegida: e }]);
                    }
                    6 | 8 => der.push(dec()),
                    10 => {
                        der.push(vec![rot("Código")]);
                        der.push(vec![Control::Campo { id: CODIGO, ancho: 300. }]);
                    }
                    _ => {}
                }
                let previa = self.vista_previa(c);
                der.insert(0, vec![Control::Muestra(Box::new(Muestra { ancho: 340., alto: 44., texto: previa, fuente: "Carlito".into(), tam: 11., alin: 2, ..Default::default() }))]);
                f.push(vec![Control::Lista { id: 10, ancho: 160., filas: 11, opciones: CATEGORIAS.iter().map(|s| s.to_string()).collect(), elegida: v.categoria }, Control::Columna(340., der)]);
                if v.categoria != 10 {
                    f.push(vec![Control::Tenue(trf!("Código: {}", self.codigo(c)))]);
                }
            }
            1 => {
                f.push(vec![rot("Horizontal"), lista(20, 210., &HORIZONTAL.map(|x| x.0), v.alin_h), rot("Sangría"), Control::Campo { id: SANGRIA, ancho: 50. }]);
                f.push(vec![rot("Vertical    "), lista(21, 210., &VERTICAL.map(|x| x.0), v.alin_v)]);
                f.push(vec![caja(22, "Ajustar texto", v.ajustar), caja(23, "Reducir hasta ajustar", v.reducir)]);
                f.push(vec![rot("Girar (grados, de -90 a 90)"), Control::Campo { id: GIRO, ancho: 60. }, caja(24, "Texto apilado", v.apilado)]);
                f.push(vec![Control::Muestra(self.muestra(c, None))]);
            }
            2 => {
                let nombres: Vec<&str> = self.fuentes.iter().map(|s| s.as_str()).collect();
                f.push(vec![rot("Fuente"), lista(30, 220., &nombres, v.fuente), rot("Tamaño"), Control::Campo { id: TAMANO, ancho: 60. }]);
                f.push(vec![caja(31, "Negrita", v.negrita), caja(32, "Cursiva", v.cursiva), caja(33, "Subrayado", v.subrayado), caja(34, "Tachado", v.tachado)]);
                f.push(vec![rot("Posición"), lista(35, 150., &POSICIONES, v.posicion), rot("Color"), Control::Color { id: 36, color: v.color }]);
                f.push(vec![Control::Muestra(self.muestra(c, None))]);
            }
            3 => {
                let mut b = vec![Control::Boton { id: 50, texto: "Ninguno".into() }, Control::Boton { id: 51, texto: "Contorno".into() }];
                if self.multiple() {
                    b.push(Control::Boton { id: 52, texto: "Interior".into() });
                }
                b.push(Control::Boton { id: 53, texto: "Todos".into() });
                f.push(b);
                let n = if self.multiple() { 8 } else { 6 };
                for par in (0..n).collect::<Vec<_>>().chunks(2) {
                    f.push(par.iter().map(|i| caja(40 + *i as u8, LADOS[*i], v.lados[*i].is_some())).collect());
                }
                f.push(vec![rot("Línea"), lista(48, 130., &TRAZOS.map(|x| x.0), self.trazo), rot("Color"), Control::Color { id: 49, color: Some(self.color_borde) }]);
                f.push(vec![Control::Muestra(self.muestra(c, Some(String::new())))]);
            }
            4 => {
                f.push(vec![rot("Color de fondo"), Control::Color { id: 60, color: v.relleno }]);
                f.push(vec![Control::Muestra(self.muestra(c, None))]);
            }
            _ => {
                f.push(vec![caja(70, "Bloqueada", v.bloqueada)]);
                f.push(vec![caja(71, "Ocultar la fórmula", v.oculta)]);
                f.push(vec![Control::Tenue("Solo tiene efecto cuando la hoja está protegida.".into())]);
            }
        }
        f
    }
}

impl App {
    /// Abre el diálogo con el formato de la celda activa.
    pub(in super::super) fn abrir_formato(&mut self) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((hoja, rango, (f, c))) = self.activa() else { return };
        let Some(vh) = self.vista_hoja() else { return };
        let Some(h) = vh.hoja() else { return };
        let l = &vh.libro;
        let est = l.estilos.estilo(h.estilo(f, c)).clone();
        let fu = l.estilos.fuente(&est).clone();
        let b = l.estilos.borde(&est).clone();
        let codigo0 = l.estilos.formato(h.estilo(f, c)).codigo_local().to_string();
        // A file without a styles part has no code at all: that is General.
        let codigo0 = if codigo0.trim().is_empty() { "General".to_string() } else { codigo0 };
        let (valor, texto) = match h.celda(f, c) {
            Some(x) if x.tipo == ::hoja::Tipo::Num => (l.numero(x), String::new()),
            Some(x) if matches!(x.tipo, ::hoja::Tipo::Compartido | ::hoja::Tipo::Propio) => (None, l.crudo(&h, x).chars().take(60).collect()),
            _ => (None, String::new()),
        };
        let mut fuentes: Vec<String> = super::super::hoja::FUENTES.iter().map(|s| s.to_string()).collect();
        if !fuentes.contains(&fu.nombre) {
            fuentes.insert(0, fu.nombre.clone());
        }
        let multiple = (rango.f0, rango.c0) != (rango.f1, rango.c1);
        let mut v = Valores {
            categoria: 0,
            miles: true,
            negativos: 0,
            moneda: 0,
            fecha: 0,
            hora: 0,
            fraccion: 0,
            alin_h: HORIZONTAL.iter().position(|x| x.1 == est.h).unwrap_or(0),
            alin_v: VERTICAL.iter().position(|x| x.1 == est.v).unwrap_or(2),
            ajustar: est.ajustar,
            reducir: est.reducir,
            apilado: est.giro == 255,
            fuente: fuentes.iter().position(|x| *x == fu.nombre).unwrap_or(0),
            negrita: fu.negrita,
            cursiva: fu.cursiva,
            subrayado: fu.subrayado,
            tachado: fu.tachado,
            posicion: match fu.posicion {
                1 => 1,
                -1 => 2,
                _ => 0,
            },
            color: fu.color,
            lados: [b.izq, b.der, b.arr, b.aba, b.diag.filter(|_| b.diag_baja), b.diag.filter(|_| b.diag_sube), None, None],
            relleno: est.relleno,
            bloqueada: !est.libre,
            oculta: est.oculta,
        };
        if multiple {
            // Las interiores, como las ve la celda activa por abajo y por la derecha.
            v.lados[6] = b.aba;
            v.lados[7] = b.der;
        }
        let mut dec = 2;
        match reconocer(&codigo0, &v) {
            Some((x, d)) => {
                v = x;
                dec = d.max(if v.categoria == 0 { 2 } else { 0 });
            }
            None => v.categoria = 10,
        }
        let giro = if est.giro == 255 { 0 } else { est.giro };
        let campos = vec![
            (DECIMALES, dec.to_string()),
            (CODIGO, codigo0.clone()),
            (SANGRIA, est.sangria.to_string()),
            (GIRO, giro.to_string()),
            (TAMANO, format!("{}", fu.tam).replace('.', ",")),
        ];
        let trazo = v.lados.iter().flatten().next().map_or(0, |x| TRAZOS.iter().position(|t| t.1 == x.0).unwrap_or(0));
        let color_borde = v.lados.iter().flatten().next().map_or(0, |x| x.1);
        let fmt = Formato { hoja, rango, pagina: 0, antes: v.clone(), v, campos0: campos.clone(), tocados: [false; 8], trazo, color_borde, fuentes, codigo0, valor, texto, f1904: l.f1904 };
        self.abrir_dialogo(Box::new(fmt), campos, 10);
    }
}

impl Contenido for Formato {
    fn titulo(&self) -> String {
        "Formato de celdas".into()
    }
    fn ancho(&self) -> f32 {
        560.
    }
    fn filas(&self, d: &Dialogo) -> Vec<Vec<Control>> {
        self.filas_de(&d.campos)
    }
    fn tocar(&mut self, _: &mut App, d: &mut Dialogo, a: Act) {
        let (antes_cat, cat, codigo) = self.cambiar(d, a);
        if cat != antes_cat {
            if cat == 10 {
                // Lo que había, para retocarlo.
                d.poner(CODIGO, &codigo);
            }
            if matches!(cat, 1 | 2 | 3 | 6 | 8) && d.texto(DECIMALES).trim().is_empty() {
                d.poner(DECIMALES, "2");
            }
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        aceptar(app, self, d)
    }
}
impl Formato {
/// Devuelve la categoría de antes y la de ahora, y el código que había.
fn cambiar(&mut self, d: &mut Dialogo, a: Act) -> (usize, usize, String) {
    let f = self;
    let antes_cat = f.v.categoria;
    let codigo = f.codigo(&d.campos);
    let v = &mut f.v;
    match a {
        Act::Elegir(0, i) => f.pagina = i as usize % PAGINAS.len(),
        Act::Elegir(10, i) => v.categoria = i as usize % CATEGORIAS.len(),
        Act::Marcar(11) if v.categoria == 2 => v.negativos = if v.negativos % 2 == 1 { 0 } else { 1 },
        Act::Marcar(11) => v.miles = !v.miles,
        Act::Elegir(12, i) => v.negativos = i as usize,
        Act::Elegir(13, i) => v.moneda = i as usize,
        Act::Elegir(14, i) => v.fecha = i as usize,
        Act::Elegir(15, i) => v.hora = i as usize,
        Act::Elegir(16, i) => v.fraccion = i as usize,
        Act::Elegir(20, i) => v.alin_h = i as usize % HORIZONTAL.len(),
        Act::Elegir(21, i) => v.alin_v = i as usize % VERTICAL.len(),
        Act::Marcar(22) => v.ajustar = !v.ajustar,
        Act::Marcar(23) => v.reducir = !v.reducir,
        Act::Marcar(24) => v.apilado = !v.apilado,
        Act::Elegir(30, i) => v.fuente = i as usize,
        Act::Marcar(31) => v.negrita = !v.negrita,
        Act::Marcar(32) => v.cursiva = !v.cursiva,
        Act::Marcar(33) => v.subrayado = !v.subrayado,
        Act::Marcar(34) => v.tachado = !v.tachado,
        Act::Elegir(35, i) => v.posicion = i as usize % 3,
        Act::Color(36, c) => v.color = c,
        Act::Marcar(k @ 40..=47) => {
            let i = (k - 40) as usize;
            v.lados[i] = if v.lados[i].is_some() { None } else { Some((TRAZOS[f.trazo].1, f.color_borde)) };
            f.tocados[i] = true;
        }
        Act::Elegir(48, _) | Act::Color(49, Some(_)) => {
            if let Act::Elegir(_, i) = a {
                f.trazo = i as usize % TRAZOS.len();
            }
            if let Act::Color(_, Some(c)) = a {
                f.color_borde = c;
            }
            // Las líneas puestas toman el trazo y el color nuevos.
            let t = (TRAZOS[f.trazo].1, f.color_borde);
            for (i, l) in v.lados.iter_mut().enumerate() {
                if l.is_some() {
                    *l = Some(t);
                    f.tocados[i] = true;
                }
            }
        }
        Act::Boton(k @ 50..=53) => {
            let t = Some((TRAZOS[f.trazo].1, f.color_borde));
            let multiple = (f.rango.f0, f.rango.c0) != (f.rango.f1, f.rango.c1);
            for i in 0..8 {
                let interior = i >= 6;
                if interior && !multiple {
                    continue;
                }
                let poner = match k {
                    50 => Some(false),
                    51 => (i < 4).then_some(true),
                    52 => interior.then_some(true),
                    _ => (i < 4 || interior).then_some(true),
                };
                if let Some(p) = poner {
                    v.lados[i] = if p { t } else { None };
                    f.tocados[i] = true;
                }
            }
        }
        Act::Color(60, c) => v.relleno = c,
        Act::Marcar(70) => v.bloqueada = !v.bloqueada,
        Act::Marcar(71) => v.oculta = !v.oculta,
        _ => {}
    }
    (antes_cat, f.v.categoria, codigo)
}
}

fn aceptar(app: &mut App, f: &Formato, d: &Dialogo) -> Result<(), String> {
    let (v, a) = (&f.v, &f.antes);
    let mut x: Vec<Estilizar> = vec![];
    let campo = |id: u8| d.texto(id).trim().to_string();
    let cambiado = |id: u8| f.campos0.iter().find(|c| c.0 == id).is_none_or(|c| c.1.trim() != campo(id));
    let codigo = f.codigo(&d.campos);
    if v.categoria == 10 && codigo.trim().is_empty() {
        return Err("Escribe un código de formato".into());
    }
    if Codigo::analizar(&codigo).desconocido {
        return Err("Ese código de formato no se entiende".into());
    }
    if codigo != f.codigo0 && (v.categoria != a.categoria || cambiado(DECIMALES) || cambiado(CODIGO) || v != a) {
        x.push(Estilizar::Formato(codigo));
    }
    if v.alin_h != a.alin_h {
        x.push(Estilizar::AlinH(HORIZONTAL[v.alin_h % 7].1));
    }
    if v.alin_v != a.alin_v {
        x.push(Estilizar::AlinV(VERTICAL[v.alin_v % 3].1));
    }
    if cambiado(SANGRIA) {
        let n = numero(&campo(SANGRIA)).filter(|n| (0. ..=250.).contains(n)).ok_or("La sangría va de 0 a 250")?;
        x.push(Estilizar::Sangria(n as u32));
    }
    if v.ajustar != a.ajustar {
        x.push(Estilizar::Ajustar(v.ajustar));
    }
    if v.reducir != a.reducir {
        x.push(Estilizar::Reducir(v.reducir));
    }
    if v.apilado != a.apilado || cambiado(GIRO) {
        let g = numero(&campo(GIRO)).filter(|n| (-90. ..=90.).contains(n)).ok_or("El giro va de -90 a 90 grados")?;
        x.push(Estilizar::Giro(if v.apilado { 255 } else { g.round() as i16 }));
    }
    if v.fuente != a.fuente {
        x.push(Estilizar::Fuente(f.fuentes[v.fuente % f.fuentes.len()].clone()));
    }
    if cambiado(TAMANO) {
        let t = numero(&campo(TAMANO)).filter(|n| (1. ..=409.).contains(n)).ok_or("El tamaño va de 1 a 409 puntos")?;
        x.push(Estilizar::Tam(t as f32));
    }
    for (s, b, k) in [(v.negrita, a.negrita, Estilizar::Negrita as fn(bool) -> Estilizar), (v.cursiva, a.cursiva, Estilizar::Cursiva), (v.subrayado, a.subrayado, Estilizar::Subrayado), (v.tachado, a.tachado, Estilizar::Tachado)] {
        if s != b {
            x.push(k(s));
        }
    }
    if v.posicion != a.posicion {
        x.push(Estilizar::Posicion([0, 1, -1][v.posicion % 3]));
    }
    if v.color != a.color {
        x.push(Estilizar::Color(v.color));
    }
    if v.relleno != a.relleno {
        x.push(Estilizar::Relleno(v.relleno));
    }
    if v.bloqueada != a.bloqueada {
        x.push(Estilizar::Bloqueada(v.bloqueada));
    }
    if v.oculta != a.oculta {
        x.push(Estilizar::OcultarFormula(v.oculta));
    }
    let (r, lados, tocados) = (f.rango, v.lados, f.tocados);
    if x.is_empty() && !tocados.contains(&true) {
        return Ok(());
    }
    let que = move |fi: u32, c: u32| {
        let mut y = x.clone();
        // Cada lado de la celda es el del contorno o el interior, según dónde esté.
        let lado = |borde: bool, ext: usize, int: usize| if borde { tocados[ext].then_some(lados[ext]) } else { tocados[int].then_some(lados[int]) };
        for (l, k) in [
            (LadoBorde::Izq, lado(c == r.c0, 0, 7)),
            (LadoBorde::Der, lado(c == r.c1, 1, 7)),
            (LadoBorde::Arr, lado(fi == r.f0, 2, 6)),
            (LadoBorde::Aba, lado(fi == r.f1, 3, 6)),
            (LadoBorde::DiagBaja, tocados[4].then_some(lados[4])),
            (LadoBorde::DiagSube, tocados[5].then_some(lados[5])),
        ] {
            if let Some(k) = k {
                y.push(Estilizar::Borde(l, k));
            }
        }
        y
    };
    let hoja = f.hoja;
    app.editar(|e, w| e.estilo(&mut w.libro, hoja, r, &que)).ok_or_else(|| app.pestanas.get(app.actual).and_then(|p| p.nota.clone()).unwrap_or_else(|| "No se ha podido aplicar".into()))?;
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn codigos_que_se_reconocen() {
        let base = Valores {
            categoria: 0,
            miles: false,
            negativos: 0,
            moneda: 0,
            fecha: 0,
            hora: 0,
            fraccion: 0,
            alin_h: 0,
            alin_v: 2,
            ajustar: false,
            reducir: false,
            apilado: false,
            fuente: 0,
            negrita: false,
            cursiva: false,
            subrayado: false,
            tachado: false,
            posicion: 0,
            color: None,
            lados: [None; 8],
            relleno: None,
            bloqueada: true,
            oculta: false,
        };
        // Los de la barra de formato salen con su categoría.
        for (k, cat) in [("General", 0), ("#,##0.00", 1), ("#,##0", 1), ("#,##0.00\\ \"€\"", 2), ("0.00%", 6), ("dd/mm/yyyy", 4), ("h:mm", 5), ("@", 9), ("0.00E+00", 8), ("# ?/?", 7)] {
            assert_eq!(reconocer(k, &base).map(|x| x.0.categoria), Some(cat), "{k}");
        }
        let c = super::super::super::hoja::FORMATOS[4].1;
        let (v, d) = reconocer(c, &base).unwrap();
        assert_eq!((v.categoria, d, v.moneda), (3, 2, 0));
        assert!(reconocer("0.0\" kg\"", &base).is_none());
        let mut v = base.clone();
        (v.categoria, v.miles, v.negativos) = (1, true, 1);
        assert_eq!(generar(&v, 1, ""), "#,##0.0;[Red]\\-#,##0.0");
    }
}
