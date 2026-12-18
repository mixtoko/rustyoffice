//! Conditional formatting: the sheet's list of rules and the editor for each one.
use super::*;
use ::hoja::funciones::{a_espanol, a_ingles};
use ::hoja::reglas::{De, Definicion, Formato as Dxf, ReglaNueva, ICONOS};
use ::hoja::Rango;

const TIPOS: [&str; 11] = [
    "Valor de la celda",
    "Texto",
    "Fechas",
    "Duplicados o únicos",
    "Superiores o inferiores",
    "Comparado con la media",
    "Vacías o con errores",
    "Fórmula",
    "Escala de colores",
    "Barra de datos",
    "Conjunto de iconos",
];
const OPERADORES: [(&str, &str); 8] = [
    ("entre", "between"),
    ("no entre", "notBetween"),
    ("igual a", "equal"),
    ("distinto de", "notEqual"),
    ("mayor que", "greaterThan"),
    ("menor que", "lessThan"),
    ("mayor o igual que", "greaterThanOrEqual"),
    ("menor o igual que", "lessThanOrEqual"),
];
const TEXTOS: [(&str, &str); 4] = [("contiene", "containsText"), ("no contiene", "notContainsText"), ("empieza por", "beginsWith"), ("termina en", "endsWith")];
const PERIODOS: [(&str, &str); 10] = [
    ("hoy", "today"),
    ("ayer", "yesterday"),
    ("mañana", "tomorrow"),
    ("últimos 7 días", "last7Days"),
    ("esta semana", "thisWeek"),
    ("la semana pasada", "lastWeek"),
    ("la semana que viene", "nextWeek"),
    ("este mes", "thisMonth"),
    ("el mes pasado", "lastMonth"),
    ("el mes que viene", "nextMonth"),
];
const DUPLICADOS: [(&str, &str); 2] = [("duplicados", "duplicateValues"), ("únicos", "uniqueValues")];
const EXTREMOS: [&str; 2] = ["superiores", "inferiores"];
const MEDIAS: [&str; 4] = ["por encima de la media", "por debajo de la media", "igual o por encima", "igual o por debajo"];
const VACIAS: [(&str, &str); 4] = [("vacías", "containsBlanks"), ("no vacías", "notContainsBlanks"), ("con errores", "containsErrors"), ("sin errores", "notContainsErrors")];
const ESCALAS: [&str; 2] = ["2 colores", "3 colores"];
const NOMBRES_ICONOS: [&str; 17] = [
    "3 flechas",
    "3 flechas grises",
    "3 banderas",
    "3 semáforos",
    "3 semáforos con marco",
    "3 señales",
    "3 símbolos en círculo",
    "3 símbolos",
    "4 flechas",
    "4 flechas grises",
    "4 de rojo a negro",
    "4 barras",
    "4 semáforos",
    "5 flechas",
    "5 flechas grises",
    "5 barras",
    "5 cuartos",
];
const ESTILOS: [(&str, Option<u32>, Option<u32>, bool); 7] = [
    ("Relleno rojo claro y texto rojo oscuro", Some(0xFFC7CE), Some(0x9C0006), false),
    ("Relleno amarillo y texto marrón", Some(0xFFEB9C), Some(0x9C5700), false),
    ("Relleno verde y texto verde oscuro", Some(0xC6EFCE), Some(0x006100), false),
    ("Relleno rojo claro", Some(0xFFC7CE), None, false),
    ("Texto rojo", None, Some(0xC00000), false),
    ("Negrita", None, None, true),
    ("Personalizado", None, None, false),
];

// Fields.
const RANGO: u8 = 1;
const V1: u8 = 2;
const V2: u8 = 3;
const TEXTO: u8 = 4;
const CUANTOS: u8 = 5;
const FORMULA: u8 = 6;

fn tipo_de(d: &Definicion) -> usize {
    match d.tipo.as_str() {
        "cellIs" => 0,
        "containsText" | "notContainsText" | "beginsWith" | "endsWith" => 1,
        "timePeriod" => 2,
        "duplicateValues" | "uniqueValues" => 3,
        "top10" => 4,
        "aboveAverage" => 5,
        "containsBlanks" | "notContainsBlanks" | "containsErrors" | "notContainsErrors" => 6,
        "expression" => 7,
        "colorScale" => 8,
        "dataBar" => 9,
        "iconSet" => 10,
        _ => 7,
    }
}

/// Value of a comparison as the user types it.
fn de_formula(f: &str) -> String {
    if let Ok(n) = f.trim().parse::<f64>() {
        return crate::regional::decimal(n.to_string());
    }
    if let Some(t) = f.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        return t.replace("\"\"", "\"");
    }
    format!("={}", a_espanol(f))
}
/// And the other way round: number, quoted text or formula in English.
fn a_formula(s: &str) -> Result<String, String> {
    let t = s.trim();
    if t.is_empty() {
        return Err("Falta un valor".into());
    }
    if let Some(f) = t.strip_prefix('=') {
        let f = a_ingles(f)?;
        ::hoja::evaluar::compilar(&f).ok_or("Esa fórmula no se entiende")?;
        return Ok(f);
    }
    if let Some(n) = numero(t) {
        return Ok(n.to_string());
    }
    Ok(format!("\"{}\"", t.replace('"', "\"\"")))
}
pub(super) fn leer_rangos(s: &str) -> Result<Vec<Rango>, String> {
    let t = s.replace(['$'], "").replace([';', ','], " ").to_uppercase();
    let v: Option<Vec<Rango>> = t.split_whitespace().map(Rango::leer).collect();
    v.filter(|v| !v.is_empty() && v.len() <= 1000).ok_or_else(|| "Ese rango no vale: escríbelo como A1:B10".into())
}
pub(super) fn texto_rangos(v: &[Rango]) -> String {
    v.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" ")
}

/// How the rule reads in the list.
fn describir(d: &Definicion) -> String {
    let busca = |v: &[(&str, &str)], k: &str| v.iter().find(|x| x.1 == k).map_or(k.to_string(), |x| crate::idioma::tr(x.0).to_string());
    let f = |i: usize| d.formulas.get(i).map(|x| de_formula(x)).unwrap_or_default();
    match d.tipo.as_str() {
        "cellIs" if matches!(d.operador.as_str(), "between" | "notBetween") => trf!("Valor {} {} y {}", busca(&OPERADORES, &d.operador), f(0), f(1)),
        "cellIs" => trf!("Valor {} {}", busca(&OPERADORES, &d.operador), f(0)),
        "containsText" | "notContainsText" | "beginsWith" | "endsWith" => trf!("Texto que {} «{}»", busca(&TEXTOS, &d.tipo), d.texto),
        "timePeriod" => trf!("Fecha de {}", busca(&PERIODOS, &d.operador)),
        "duplicateValues" => "Valores duplicados".into(),
        "uniqueValues" => "Valores únicos".into(),
        "top10" => format!("{} {}{}", crate::idioma::tr(if d.abajo { "Inferiores" } else { "Superiores" }), d.rango, if d.pct { " %" } else { "" }),
        "aboveAverage" => trf!("{}{} de la media", crate::idioma::tr(if d.igual { "Igual o " } else { "" }), crate::idioma::tr(if d.encima { "por encima" } else { "por debajo" })),
        "containsBlanks" | "notContainsBlanks" | "containsErrors" | "notContainsErrors" => trf!("Celdas {}", busca(&VACIAS, &d.tipo)),
        "expression" => trf!("Fórmula: {}", f(0)),
        "colorScale" => trf!("Escala de {} colores", d.colores.len().max(2)),
        "dataBar" => crate::idioma::tr("Barra de datos").into(),
        "iconSet" => trf!("Iconos: {}", crate::idioma::tr(ICONOS.iter().position(|x| x.0 == d.iconos).map_or(d.iconos.as_str(), |i| NOMBRES_ICONOS[i]))),
        t => trf!("Regla «{}» (se conserva)", t),
    }
}

#[derive(Clone)]
struct Item {
    rangos: Vec<Rango>,
    /// Number in the file, if it is one of the rules that were already there.
    orden: Option<u32>,
    def: Definicion,
    formato: Option<Dxf>,
    /// No longer as it was read.
    cambiada: bool,
}

pub(in super::super) struct Gestor {
    hoja: usize,
    items: Vec<Item>,
    elegida: usize,
    cambiado: bool,
    /// What was selected on opening, for new rules.
    seleccion: Rango,
    /// Opened only to create one: it is applied as soon as it returns.
    directo: bool,
}

fn formato_de(d: &::hoja::estilos::Diferencial) -> Dxf {
    Dxf { relleno: d.relleno, color: d.color, negrita: d.negrita == Some(true), cursiva: d.cursiva == Some(true), subrayado: d.subrayado, tachado: d.tachado }
}

impl App {
    /// The sheet's list of rules, with the first one that touches the selection chosen.
    pub(in super::super) fn abrir_condicional(&mut self, nueva: bool) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((hoja, rango, _)) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        if h.protegida {
            self.avisar("La hoja está protegida");
            return;
        }
        let dif = &v.libro.estilos.dif;
        let items: Vec<Item> = h
            .condicional
            .iter()
            .map(|r| Item { rangos: r.rangos.clone(), orden: Some(r.orden), def: r.def.clone(), formato: r.dif.and_then(|i| dif.get(i)).map(formato_de), cambiada: false })
            .collect();
        let toca = |r: &Rango| r.f0 <= rango.f1 && r.f1 >= rango.f0 && r.c0 <= rango.c1 && r.c1 >= rango.c0;
        let elegida = items.iter().position(|x| x.rangos.iter().any(toca)).unwrap_or(0);
        let g = Gestor { hoja, items, elegida, cambiado: false, seleccion: rango, directo: nueva };
        self.abrir_dialogo(Box::new(g), vec![], 1);
        if nueva {
            if let Some(d) = &mut self.dialogo {
                d.solo_encima = true;
            }
            self.tocar_dialogo(Act::Boton(2));
        }
    }
    pub(in super::super) fn avisar(&mut self, s: &str) {
        if let Some(p) = self.pestanas.get_mut(self.actual) {
            p.nota = Some(s.into());
        }
    }
}

impl Contenido for Gestor {
    fn titulo(&self) -> String {
        "Formato condicional".into()
    }
    fn ancho(&self) -> f32 {
        600.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let ops: Vec<String> = self.items.iter().map(|x| format!("{}  —  {}", describir(&x.def), texto_rangos(&x.rangos))).collect();
        let mut f = vec![];
        if ops.is_empty() {
            f.push(vec![Control::Tenue("Esta hoja no tiene reglas. Pulsa «Nueva» para crear una.".into())]);
        } else {
            f.push(vec![Control::Lista { id: 1, ancho: 568., filas: 8, opciones: ops, elegida: self.elegida }]);
            f.push(vec![Control::Tenue("Se aplican de arriba abajo; la primera manda si dos dan el mismo formato.".into())]);
        }
        let b = |id: u8, s: &str| Control::Boton { id, texto: s.into() };
        let mut v = vec![b(2, "Nueva…")];
        if !self.items.is_empty() {
            v.extend([b(3, "Editar…"), b(4, "Borrar"), b(5, "Subir"), b(6, "Bajar")]);
        }
        f.push(v);
        f
    }
    fn tocar(&mut self, _: &mut App, d: &mut Dialogo, a: Act) {
        let n = self.items.len();
        match a {
            Act::Elegir(1, i) => self.elegida = (i as usize).min(n.saturating_sub(1)),
            Act::Boton(2) => {
                let (r, c) = Regla::nueva(self.seleccion);
                d.encima(Box::new(r), c, V1);
            }
            Act::Boton(3) if n > 0 => {
                let x = self.items[self.elegida].clone();
                let (r, c) = Regla::editar(self.elegida, x);
                d.encima(Box::new(r), c, RANGO);
            }
            Act::Boton(4) if n > 0 => {
                self.items.remove(self.elegida);
                self.elegida = self.elegida.min(self.items.len().saturating_sub(1));
                self.cambiado = true;
            }
            Act::Boton(5) if self.elegida > 0 => {
                self.items.swap(self.elegida, self.elegida - 1);
                self.elegida -= 1;
                self.cambiado = true;
            }
            Act::Boton(6) if self.elegida + 1 < n => {
                self.items.swap(self.elegida, self.elegida + 1);
                self.elegida += 1;
                self.cambiado = true;
            }
            _ => {}
        }
    }
    fn recibir(&mut self, app: &mut App, d: &mut Dialogo, x: Box<dyn std::any::Any>) {
        let Ok(x) = x.downcast::<(Option<usize>, Item)>() else { return };
        let (i, item) = *x;
        match i {
            Some(i) if i < self.items.len() => {
                self.items[i] = item;
                self.elegida = i;
            }
            // New ones go first: they take precedence over the existing ones.
            _ => {
                self.items.insert(0, item);
                self.elegida = 0;
            }
        }
        self.cambiado = true;
        if self.directo {
            match self.aceptar(app, d) {
                Ok(()) => d.cerrar = true,
                Err(e) => d.nota = Some(e),
            }
        }
    }
    fn aceptar(&mut self, app: &mut App, _: &mut Dialogo) -> Result<(), String> {
        if !self.cambiado {
            return Ok(());
        }
        let v: Vec<ReglaNueva> = self
            .items
            .iter()
            .map(|x| ReglaNueva {
                rangos: x.rangos.clone(),
                de: match x.orden {
                    Some(o) if !x.cambiada => De::Igual(o),
                    _ => De::Nueva(x.def.clone(), x.formato.clone()),
                },
            })
            .collect();
        let hoja = self.hoja;
        app.editar(|e, w| e.condicional(&mut w.libro, hoja, v)).map(|_| ()).ok_or_else(|| nota(app))
    }
}

/// The reason for the last failure, or a general one.
pub(super) fn nota(app: &App) -> String {
    app.pestanas.get(app.actual).and_then(|p| p.nota.clone()).unwrap_or_else(|| "No se ha podido hacer".into())
}

/// Editor for one rule.
struct Regla {
    /// The rule being edited; without it, the rule is new.
    indice: Option<usize>,
    orden: Option<u32>,
    tipo: usize,
    op: usize,
    pct: bool,
    colores: [u32; 3],
    iconos: usize,
    invertir: bool,
    solo: bool,
    parar: bool,
    estilo: usize,
    formato: Dxf,
    /// As it was on opening, so a rule that does not change is not rewritten.
    inicial: Option<(Definicion, Option<Dxf>)>,
}

impl Regla {
    fn base() -> Regla {
        Regla {
            indice: None,
            orden: None,
            tipo: 0,
            op: 4,
            pct: false,
            colores: [0xF8696B, 0xFFEB84, 0x63BE7B],
            iconos: 0,
            invertir: false,
            solo: false,
            parar: false,
            estilo: 0,
            formato: Dxf { relleno: ESTILOS[0].1, color: ESTILOS[0].2, ..Default::default() },
            inicial: None,
        }
    }
    fn nueva(r: Rango) -> (Regla, Vec<(u8, String)>) {
        (Regla::base(), vec![(RANGO, r.a1()), (CUANTOS, "10".into())])
    }
    fn editar(i: usize, x: Item) -> (Regla, Vec<(u8, String)>) {
        let d = &x.def;
        let mut r = Regla::base();
        r.indice = Some(i);
        r.orden = x.orden;
        r.tipo = tipo_de(d);
        let pos = |v: &[(&str, &str)], k: &str| v.iter().position(|x| x.1 == k).unwrap_or(0);
        r.op = match r.tipo {
            0 => pos(&OPERADORES, &d.operador),
            1 => pos(&TEXTOS, &d.tipo),
            2 => pos(&PERIODOS, &d.operador),
            3 => pos(&DUPLICADOS, &d.tipo),
            4 => d.abajo as usize,
            5 => (!d.encima) as usize + 2 * d.igual as usize,
            6 => pos(&VACIAS, &d.tipo),
            8 => (d.colores.len() >= 3) as usize,
            _ => 0,
        };
        r.pct = d.pct;
        match (r.tipo, &d.colores[..]) {
            (8, [a, b, c, ..]) => r.colores = [*a, *b, *c],
            (8, [a, c]) => (r.colores[0], r.colores[2]) = (*a, *c),
            (9, [a, ..]) => r.colores[0] = *a,
            _ => {}
        }
        if r.tipo == 9 && d.colores.is_empty() {
            r.colores[0] = 0x638EC6;
        }
        r.iconos = ICONOS.iter().position(|x| x.0 == d.iconos).unwrap_or(0);
        (r.invertir, r.solo, r.parar) = (d.invertir, d.solo_icono, d.parar);
        r.formato = x.formato.clone().unwrap_or_default();
        r.estilo = ESTILOS.iter().position(|e| e.1 == r.formato.relleno && e.2 == r.formato.color && e.3 == r.formato.negrita && !r.formato.cursiva && !r.formato.subrayado && !r.formato.tachado).unwrap_or(ESTILOS.len() - 1);
        let f = |k: usize| d.formulas.get(k).map(|x| de_formula(x)).unwrap_or_default();
        let campos = vec![
            (RANGO, texto_rangos(&x.rangos)),
            (V1, if r.tipo == 0 { f(0) } else { String::new() }),
            (V2, if r.tipo == 0 { f(1) } else { String::new() }),
            (TEXTO, d.texto.clone()),
            (CUANTOS, crate::regional::decimal(d.rango.to_string())),
            (FORMULA, if r.tipo == 7 { f(0) } else { String::new() }),
        ];
        // What would come out without touching anything: if it is the same on accepting, the original is copied.
        let c: HashMap<u8, Campo> = campos.iter().map(|(k, s)| (*k, Campo::nuevo(s))).collect();
        r.inicial = r.definicion(&c).ok().map(|d| (d, r.con_formato()));
        if x.cambiada {
            r.inicial = None;
        }
        (r, campos)
    }
    fn con_formato(&self) -> Option<Dxf> {
        (self.tipo < 8).then(|| self.formato.clone())
    }
    fn definicion(&self, c: &HashMap<u8, Campo>) -> Result<Definicion, String> {
        let t = |k: u8| c.get(&k).map_or("", |x| x.texto.as_str());
        let mut d = Definicion { parar: self.parar, ..Default::default() };
        match self.tipo {
            0 => {
                let (_, op) = OPERADORES[self.op % OPERADORES.len()];
                d.tipo = "cellIs".into();
                d.operador = op.into();
                d.formulas.push(a_formula(t(V1))?);
                if self.op < 2 {
                    d.formulas.push(a_formula(t(V2))?);
                }
            }
            1 => {
                if t(TEXTO).is_empty() {
                    return Err("Escribe el texto que se busca".into());
                }
                d.tipo = TEXTOS[self.op % 4].1.into();
                d.texto = t(TEXTO).into();
            }
            2 => {
                d.tipo = "timePeriod".into();
                d.operador = PERIODOS[self.op % PERIODOS.len()].1.into();
            }
            3 => d.tipo = DUPLICADOS[self.op % 2].1.into(),
            4 => {
                d.tipo = "top10".into();
                let n = numero(t(CUANTOS)).filter(|n| *n >= 1. && *n <= if self.pct { 100. } else { 1000. }).ok_or("Escribe cuántos, de 1 a 1000 (o a 100 %)")?;
                (d.rango, d.pct, d.abajo) = (n.round(), self.pct, self.op % 2 == 1);
            }
            5 => {
                d.tipo = "aboveAverage".into();
                (d.encima, d.igual) = (self.op % 2 == 0, self.op >= 2);
            }
            6 => d.tipo = VACIAS[self.op % 4].1.into(),
            7 => {
                d.tipo = "expression".into();
                let f = t(FORMULA).trim();
                if f.is_empty() {
                    return Err("Escribe una fórmula que dé VERDADERO o FALSO".into());
                }
                let f = a_ingles(f.trim_start_matches('='))?;
                ::hoja::evaluar::compilar(&f).ok_or("Esa fórmula no se entiende")?;
                d.formulas.push(f);
            }
            8 => {
                d.tipo = "colorScale".into();
                d.colores = if self.op % 2 == 1 { self.colores.to_vec() } else { vec![self.colores[0], self.colores[2]] };
            }
            9 => {
                d.tipo = "dataBar".into();
                d.colores = vec![self.colores[0]];
            }
            _ => {
                d.tipo = "iconSet".into();
                d.iconos = ICONOS[self.iconos % ICONOS.len()].0.into();
                (d.invertir, d.solo_icono) = (self.invertir, self.solo);
            }
        }
        Ok(d)
    }
}

impl Contenido for Regla {
    fn titulo(&self) -> String {
        if self.indice.is_some() { "Editar regla" } else { "Nueva regla" }.into()
    }
    fn ancho(&self) -> f32 {
        560.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let lista = |id: u8, ancho: f32, v: Vec<&str>, e: usize| Control::Desplegable { id, ancho, opciones: v.into_iter().map(String::from).collect(), elegida: e };
        let nombres = |v: &[(&'static str, &'static str)]| v.iter().map(|x| x.0).collect::<Vec<_>>();
        let rot = |s: &str| Control::Rotulo(s.into());
        let campo = |id: u8, ancho: f32| Control::Campo { id, ancho };
        let mut f = vec![
            vec![rot("Se aplica a"), campo(RANGO, 200.), Control::Casilla { id: 19, texto: "Detener si se cumple".into(), si: self.parar }],
            vec![rot("Dar formato a las celdas con"), lista(10, 250., TIPOS.to_vec(), self.tipo)],
        ];
        let op = self.op;
        match self.tipo {
            0 => {
                let mut v = vec![rot("Valor"), lista(11, 170., nombres(&OPERADORES), op % 8), campo(V1, 110.)];
                if op < 2 {
                    v.extend([rot("y"), campo(V2, 110.)]);
                }
                f.push(v);
                f.push(vec![Control::Tenue("Un número, un texto o una fórmula que empiece por =".into())]);
            }
            1 => f.push(vec![rot("Texto que"), lista(11, 150., nombres(&TEXTOS), op % 4), campo(TEXTO, 220.)]),
            2 => f.push(vec![rot("Fecha de"), lista(11, 210., nombres(&PERIODOS), op % 10)]),
            3 => f.push(vec![rot("Valores"), lista(11, 150., nombres(&DUPLICADOS), op % 2)]),
            4 => f.push(vec![lista(11, 130., EXTREMOS.to_vec(), op % 2), campo(CUANTOS, 70.), Control::Casilla { id: 12, texto: "en %".into(), si: self.pct }]),
            5 => f.push(vec![rot("Valores"), lista(11, 220., MEDIAS.to_vec(), op % 4)]),
            6 => f.push(vec![rot("Celdas"), lista(11, 150., nombres(&VACIAS), op % 4)]),
            7 => {
                f.push(vec![rot("Fórmula"), campo(FORMULA, 420.)]);
                f.push(vec![Control::Tenue("Como si fuera la de la primera celda del rango, p. ej. =$B2>100".into())]);
            }
            8 => {
                let mut v = vec![lista(11, 120., ESCALAS.to_vec(), op % 2), rot("Mínimo"), Control::Color { id: 13, color: Some(self.colores[0]) }];
                if op % 2 == 1 {
                    v.extend([rot("Medio"), Control::Color { id: 14, color: Some(self.colores[1]) }]);
                }
                v.extend([rot("Máximo"), Control::Color { id: 15, color: Some(self.colores[2]) }]);
                f.push(v);
            }
            9 => f.push(vec![rot("Color de la barra"), Control::Color { id: 13, color: Some(self.colores[0]) }]),
            _ => {
                f.push(vec![rot("Iconos"), lista(16, 220., NOMBRES_ICONOS.to_vec(), self.iconos)]);
                f.push(vec![Control::Casilla { id: 17, texto: "Al revés".into(), si: self.invertir }, Control::Casilla { id: 18, texto: "Solo el icono".into(), si: self.solo }]);
                f.push(vec![Control::Tenue("Por tramos iguales entre el mínimo y el máximo del rango".into())]);
            }
        }
        if self.tipo < 8 {
            let x = &self.formato;
            f.push(vec![rot("Formato"), lista(30, 330., ESTILOS.iter().map(|e| e.0).collect(), self.estilo)]);
            f.push(vec![
                rot("Relleno"),
                Control::Color { id: 31, color: x.relleno },
                rot("Texto"),
                Control::Color { id: 32, color: x.color },
                Control::Casilla { id: 33, texto: "N".into(), si: x.negrita },
                Control::Casilla { id: 34, texto: "K".into(), si: x.cursiva },
                Control::Casilla { id: 35, texto: "S".into(), si: x.subrayado },
            ]);
            f.push(vec![Control::Muestra(Box::new(Muestra {
                ancho: 260.,
                alto: 36.,
                texto: "AaBbCc 123".into(),
                fuente: "Carlito".into(),
                tam: 11.,
                negrita: x.negrita,
                cursiva: x.cursiva,
                subrayado: x.subrayado,
                tachado: x.tachado,
                color: x.color,
                relleno: x.relleno,
                alin: 1,
                ..Default::default()
            }))]);
        }
        f
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        let personal = |r: &mut Regla| r.estilo = ESTILOS.len() - 1;
        match a {
            Act::Elegir(10, i) => {
                self.tipo = i as usize % TIPOS.len();
                self.op = match self.tipo {
                    0 => 4,
                    _ => 0,
                };
            }
            Act::Elegir(11, i) => self.op = i as usize,
            Act::Marcar(12) => self.pct = !self.pct,
            Act::Color(k @ 13..=15, Some(c)) => self.colores[(k - 13) as usize] = c,
            Act::Elegir(16, i) => self.iconos = i as usize % ICONOS.len(),
            Act::Marcar(17) => self.invertir = !self.invertir,
            Act::Marcar(18) => self.solo = !self.solo,
            Act::Marcar(19) => self.parar = !self.parar,
            Act::Elegir(30, i) => {
                self.estilo = i as usize % ESTILOS.len();
                let e = ESTILOS[self.estilo];
                if self.estilo + 1 < ESTILOS.len() {
                    self.formato = Dxf { relleno: e.1, color: e.2, negrita: e.3, ..Default::default() };
                }
            }
            Act::Color(31, c) => {
                self.formato.relleno = c;
                personal(self);
            }
            Act::Color(32, c) => {
                self.formato.color = c;
                personal(self);
            }
            Act::Marcar(33) => {
                self.formato.negrita = !self.formato.negrita;
                personal(self);
            }
            Act::Marcar(34) => {
                self.formato.cursiva = !self.formato.cursiva;
                personal(self);
            }
            Act::Marcar(35) => {
                self.formato.subrayado = !self.formato.subrayado;
                personal(self);
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, _: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let rangos = leer_rangos(d.texto(RANGO))?;
        let def = self.definicion(&d.campos)?;
        let formato = self.con_formato();
        let igual = self.inicial.as_ref().is_some_and(|(a, b)| *a == def && *b == formato);
        let item = Item { rangos, orden: self.orden, def, formato, cambiada: !igual || self.orden.is_none() };
        d.devolver = Some(Box::new((self.indice, item)));
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn valores_y_rangos() {
        assert_eq!(a_formula("1,5").unwrap(), "1.5");
        assert_eq!(a_formula("hola").unwrap(), "\"hola\"");
        assert_eq!(a_formula("=SUMA(A1:A3)").unwrap(), "SUM(A1:A3)");
        assert!(a_formula("").is_err());
        assert_eq!(de_formula("1.5"), "1,5");
        assert_eq!(de_formula("\"hola\""), "hola");
        assert_eq!(de_formula("SUM(A1:A3)"), "=SUMA(A1:A3)");
        assert_eq!(leer_rangos("a1:b2; $C$3").unwrap().len(), 2);
        assert!(leer_rangos("hola").is_err());
    }
    #[test]
    fn la_regla_que_no_cambia_se_copia() {
        let item = Item {
            rangos: vec![Rango::leer("A1:A5").unwrap()],
            orden: Some(3),
            def: Definicion { tipo: "cellIs".into(), operador: "greaterThan".into(), formulas: vec!["5".into()], encima: true, rango: 10., ..Default::default() },
            formato: Some(Dxf { relleno: Some(0xFFC7CE), color: Some(0x9C0006), ..Default::default() }),
            cambiada: false,
        };
        let (r, c) = Regla::editar(0, item);
        let c: HashMap<u8, Campo> = c.into_iter().map(|(k, s)| (k, Campo::nuevo(&s))).collect();
        assert_eq!(r.estilo, 0);
        assert_eq!(r.inicial.as_ref().map(|x| &x.0), r.definicion(&c).ok().as_ref());
    }
}
