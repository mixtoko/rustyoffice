//! Tablas dinámicas: se calculan desde su origen, en forma tabular, como las de Excel.
use crate::evaluar::Valor;
use crate::{Hoja, Libro, Rango, Tipo};
use ooxml::formato::general;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Funcion {
    Suma,
    Cuenta,
    Promedio,
    Max,
    Min,
    Producto,
    CuentaNum,
    DesvEst,
    DesvEstP,
    Var,
    VarP,
}
use Funcion::*;
const FUNCIONES: [(Funcion, &str, &str); 11] = [
    (Suma, "sum", "Suma"),
    (Cuenta, "count", "Cuenta"),
    (Promedio, "average", "Promedio"),
    (Max, "max", "Máx."),
    (Min, "min", "Mín."),
    (Producto, "product", "Producto"),
    (CuentaNum, "countNums", "Contar números"),
    (DesvEst, "stdDev", "DesvEst"),
    (DesvEstP, "stdDevp", "DesvEstP"),
    (Var, "var", "Var"),
    (VarP, "varp", "VarP"),
];
impl Funcion {
    /// Las que se ofrecen al elegir.
    pub const COMUNES: [Funcion; 5] = [Suma, Cuenta, Promedio, Max, Min];
    pub fn nombre(self) -> &'static str {
        FUNCIONES.iter().find(|f| f.0 == self).map_or("", |f| f.2)
    }
    pub(crate) fn xml(self) -> &'static str {
        FUNCIONES.iter().find(|f| f.0 == self).map_or("sum", |f| f.1)
    }
    pub(crate) fn de_xml(s: &str) -> Option<Funcion> {
        FUNCIONES.iter().find(|f| f.1 == s).map(|f| f.0)
    }
    /// La que sigue en la lista corta, para cambiarla con un clic.
    pub fn siguiente(self) -> Funcion {
        let i = Self::COMUNES.iter().position(|f| *f == self).map_or(0, |i| i + 1);
        Self::COMUNES[i % Self::COMUNES.len()]
    }
}

/// Qué se resume y cómo. Los campos son columnas del origen, contadas desde su primera.
#[derive(Clone, Debug, PartialEq)]
pub struct Definicion {
    pub hoja: usize,
    /// Con la fila de títulos.
    pub origen: Rango,
    pub filas: Vec<usize>,
    pub columnas: Vec<usize>,
    pub valores: Vec<(usize, Funcion)>,
    pub filtros: Vec<usize>,
    /// Elementos que no se cuentan, por campo, con su clave.
    pub ocultos: BTreeMap<usize, BTreeSet<String>>,
    /// Elementos de filas o columnas que se ven sin su detalle.
    pub plegados: BTreeMap<usize, BTreeSet<String>>,
    pub total_filas: bool,
    pub total_columnas: bool,
    pub subtotales: bool,
}
impl Definicion {
    pub fn nueva(hoja: usize, origen: Rango) -> Definicion {
        Definicion { hoja, origen, filas: vec![], columnas: vec![], valores: vec![], filtros: vec![], ocultos: Default::default(), plegados: Default::default(), total_filas: true, total_columnas: true, subtotales: true }
    }
    /// Campos en filas, columnas o filtros: necesitan su lista de elementos.
    fn en_ejes(&self) -> impl Iterator<Item = usize> + '_ {
        self.filas.iter().chain(&self.columnas).chain(&self.filtros).copied()
    }
    /// Quita el campo de donde esté.
    pub fn quitar(&mut self, c: usize) {
        self.filas.retain(|x| *x != c);
        self.columnas.retain(|x| *x != c);
        self.filtros.retain(|x| *x != c);
        self.valores.retain(|x| x.0 != c);
    }
}

/// Elemento de un campo.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Num(f64),
    Txt(String),
    Log(bool),
    Error(u8),
    Vacio,
}
impl Item {
    /// Igual para lo que se agrupa junto: los textos sin mayúsculas.
    pub fn clave(&self) -> String {
        match self {
            Item::Num(v) => general(*v, 15),
            Item::Txt(t) => t.to_lowercase(),
            Item::Log(b) => if *b { "verdadero" } else { "falso" }.into(),
            Item::Error(e) => format!("#{e}"),
            Item::Vacio => String::new(),
        }
    }
    pub fn texto(&self) -> String {
        match self {
            Item::Num(v) => general(*v, 15),
            Item::Txt(t) => t.clone(),
            Item::Log(b) => crate::logico(*b).into(),
            Item::Error(e) => crate::funciones::error_local(*e as usize).into(),
            Item::Vacio => crate::rotulos::rotulo("(vacío)").into(),
        }
    }
    fn clase(&self) -> u8 {
        match self {
            Item::Num(_) => 0,
            Item::Txt(_) => 1,
            Item::Log(_) => 2,
            Item::Error(_) => 3,
            Item::Vacio => 4,
        }
    }
    /// Números, textos, lógicos, errores y vacíos al final, como Excel.
    pub fn comparar(&self, o: &Item) -> Ordering {
        match (self, o) {
            (Item::Num(a), Item::Num(b)) => a.total_cmp(b),
            (Item::Txt(a), Item::Txt(b)) => a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)),
            (Item::Log(a), Item::Log(b)) => a.cmp(b),
            (Item::Error(a), Item::Error(b)) => a.cmp(b),
            _ => self.clase().cmp(&o.clase()),
        }
    }
    fn valor(&self) -> Valor {
        match self {
            Item::Num(v) => Valor::Num(*v),
            Item::Txt(t) => Valor::Txt(t.clone()),
            Item::Log(b) => Valor::Log(*b),
            Item::Error(e) => Valor::Error(*e),
            Item::Vacio => Valor::Txt(crate::rotulos::rotulo("(vacío)").into()),
        }
    }
}
/// Clave para agrupar sin repetir textos.
#[derive(Clone, PartialEq, Eq, Hash)]
enum K {
    N(u64),
    T(String),
    L(bool),
    E(u8),
    V,
}

/// Lo que se va sumando en cada casilla.
#[derive(Clone, Copy, Debug)]
struct Acc {
    llenos: u64,
    n: u64,
    suma: f64,
    media: f64,
    m2: f64,
    prod: f64,
    min: f64,
    max: f64,
}
const ACC: Acc = Acc { llenos: 0, n: 0, suma: 0., media: 0., m2: 0., prod: 1., min: f64::INFINITY, max: f64::NEG_INFINITY };
impl Acc {
    fn poner(&mut self, x: f64, lleno: bool) {
        self.llenos += lleno as u64;
        if x.is_nan() {
            return;
        }
        self.n += 1;
        self.suma += x;
        let d = x - self.media;
        self.media += d / self.n as f64;
        self.m2 += d * (x - self.media);
        self.prod *= x;
        self.min = self.min.min(x);
        self.max = self.max.max(x);
    }
    fn juntar(&mut self, o: &Acc) {
        self.llenos += o.llenos;
        if o.n == 0 {
            return;
        }
        let n = self.n + o.n;
        let d = o.media - self.media;
        self.m2 += o.m2 + d * d * self.n as f64 * o.n as f64 / n as f64;
        self.media += d * o.n as f64 / n as f64;
        self.n = n;
        self.suma += o.suma;
        self.prod *= o.prod;
        self.min = self.min.min(o.min);
        self.max = self.max.max(o.max);
    }
    fn valor(&self, f: Funcion) -> Valor {
        let div0 = Valor::Error(crate::evaluar::DIV0);
        let n = self.n as f64;
        match f {
            Suma => Valor::Num(self.suma),
            Cuenta => Valor::Num(self.llenos as f64),
            CuentaNum => Valor::Num(n),
            Promedio if self.n == 0 => div0,
            Promedio => Valor::Num(self.suma / n),
            Max | Min | Producto if self.n == 0 => Valor::Num(0.),
            Max => Valor::Num(self.max),
            Min => Valor::Num(self.min),
            Producto => Valor::Num(self.prod),
            DesvEst | Var if self.n < 2 => div0,
            DesvEstP | VarP if self.n == 0 => div0,
            Var => Valor::Num(self.m2 / (n - 1.)),
            VarP => Valor::Num(self.m2 / n),
            DesvEst => Valor::Num((self.m2 / (n - 1.)).sqrt()),
            DesvEstP => Valor::Num((self.m2 / n).sqrt()),
        }
    }
}

/// Cómo se pinta una celda de la tabla.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Marca {
    pub negrita: bool,
    /// Lleva el formato de números de ese campo del origen.
    pub formato: Option<usize>,
}
const NORMAL: Marca = Marca { negrita: false, formato: None };
const FUERTE: Marca = Marca { negrita: true, formato: None };

/// La tabla calculada. Las posiciones cuentan desde la esquina de los filtros.
#[derive(Clone, Debug, Default)]
pub struct Calculo {
    pub celdas: Vec<(u32, u32, Valor, Marca)>,
    /// Filas de los filtros, con la vacía que los separa.
    pub pag: u32,
    /// Filas y columnas de la tabla, sin los filtros.
    pub alto: u32,
    pub ancho: u32,
    /// Primera fila de cabecera, primera de datos y primera columna de datos.
    pub cab: (u32, u32, u32),
    /// Elementos ordenados de cada campo en un eje.
    pub items: BTreeMap<usize, Vec<Item>>,
    /// Elemento que hay en cada celda de etiqueta, para plegarlo.
    pub etiquetas: HashMap<(u32, u32), (usize, String)>,
}

/// Lo que se ve de un eje: camino de elementos y hasta dónde llega en las hojas del árbol.
#[derive(Clone, Debug)]
enum Nodo {
    Hoja(usize),
    /// Subtotal o elemento plegado: nivel y primera hoja y fin.
    Grupo { nivel: usize, de: usize, a: usize, plegado: bool },
    General,
}

const MAX_SALIDA: u64 = 4_000_000;
pub(crate) const MAX_CAMPOS: u32 = 1000;

/// Nombres de los campos, de la fila de títulos.
pub fn campos(l: &Libro, d: &Definicion) -> Vec<String> {
    let h = &l.hojas[d.hoja];
    (d.origen.c0..=d.origen.c1.min(d.origen.c0 + MAX_CAMPOS - 1)).map(|c| l.visible(h, d.origen.f0, c).trim().to_string()).collect()
}

/// Lo que hay en la celda, como elemento.
fn item(l: &Libro, h: &Hoja, c: Option<&crate::Celda>) -> (K, Item) {
    let Some(c) = c else { return (K::V, Item::Vacio) };
    match c.tipo {
        Tipo::Vacia => (K::V, Item::Vacio),
        Tipo::Num => {
            let v = f64::from_bits(c.dato) + 0.;
            (K::N(v.to_bits()), Item::Num(v))
        }
        Tipo::Logico => (K::L(c.dato != 0), Item::Log(c.dato != 0)),
        Tipo::Error => (K::E(c.dato as u8), Item::Error(c.dato as u8)),
        _ => {
            let t = l.crudo(h, c);
            if t.is_empty() {
                (K::V, Item::Vacio)
            } else {
                (K::T(t.to_lowercase()), Item::Txt(t.to_string()))
            }
        }
    }
}

/// Filas de datos que de verdad tienen algo.
fn filas_datos(h: &Hoja, o: Rango) -> (u32, u32) {
    (o.f0 + 1, o.f1.min(h.usadas.0.saturating_sub(1)))
}

/// Elementos distintos de un campo, ordenados. Para elegir qué se ve.
pub fn elementos(l: &Libro, d: &Definicion, campo: usize) -> Vec<Item> {
    let h = &l.hojas[d.hoja];
    let c = d.origen.c0 + campo as u32;
    let (a, b) = filas_datos(h, d.origen);
    let mut vistos: HashMap<K, Item> = HashMap::new();
    for f in a..=b {
        let (k, i) = item(l, h, h.celda(f, c));
        vistos.entry(k).or_insert(i);
        if vistos.len() >= 10_000 {
            break;
        }
    }
    let mut v: Vec<Item> = vistos.into_values().collect();
    v.sort_by(Item::comparar);
    v
}

/// Calcula la tabla.
pub fn calcular(l: &Libro, d: &Definicion) -> Result<Calculo, String> {
    let h = &l.hojas[d.hoja];
    let o = d.origen;
    let n = (o.c1 - o.c0 + 1).min(MAX_CAMPOS) as usize;
    if d.en_ejes().chain(d.valores.iter().map(|v| v.0)).any(|c| c >= n) {
        return Err("La tabla dinámica usa un campo que ya no está en el origen".into());
    }
    let nombres = campos(l, d);
    let (r, cn, kn) = (d.filas.len(), d.columnas.len(), d.valores.len());
    // Campos que hay que leer como elementos: los de los ejes y los que tienen ocultos.
    let mut usados: Vec<usize> = d.en_ejes().chain(d.ocultos.iter().filter(|x| !x.1.is_empty()).map(|x| *x.0)).collect();
    usados.sort_unstable();
    usados.dedup();
    let pos_usado = |c: usize| usados.binary_search(&c).unwrap_or(0);
    let (fa, fb) = filas_datos(h, o);
    let total = (fb + 1).saturating_sub(fa) as usize;
    let mu = usados.len();
    let mut codigos: Vec<u32> = Vec::with_capacity(total * mu);
    let mut internos: Vec<HashMap<K, u32>> = vec![HashMap::new(); mu];
    let mut lista: Vec<Vec<Item>> = vec![vec![]; mu];
    let mut nums: Vec<f64> = Vec::with_capacity(total * kn);
    let mut llenos: Vec<bool> = Vec::with_capacity(total * kn);
    let mut cols: Vec<(u32, usize, bool)> = usados.iter().enumerate().map(|(j, c)| (o.c0 + *c as u32, j, false)).chain(d.valores.iter().enumerate().map(|(k, v)| (o.c0 + v.0 as u32, k, true))).collect();
    cols.sort_by_key(|x| x.0);
    let mut fila_u = vec![0u32; mu];
    let mut fila_v = vec![(f64::NAN, false); kn];
    for f in fa..=fb {
        let celdas = h.fila(f);
        for (c, j, valor) in &cols {
            let x = celdas.binary_search_by_key(c, |x| x.col as u32).ok().map(|i| &celdas[i]);
            if *valor {
                fila_v[*j] = match x {
                    Some(x) if x.tipo == Tipo::Num => (f64::from_bits(x.dato), true),
                    Some(x) => (f64::NAN, x.tipo != Tipo::Vacia && !(matches!(x.tipo, Tipo::Propio | Tipo::Compartido) && l.crudo(h, x).is_empty())),
                    None => (f64::NAN, false),
                };
            } else {
                let (k, i) = item(l, h, x);
                let m = &mut internos[*j];
                let sig = m.len() as u32;
                fila_u[*j] = *m.entry(k).or_insert_with(|| {
                    lista[*j].push(i);
                    sig
                });
            }
        }
        codigos.extend_from_slice(&fila_u);
        for (x, b) in &fila_v {
            nums.push(*x);
            llenos.push(*b);
        }
    }
    // Orden de cada elemento dentro de su campo.
    let mut rango: Vec<Vec<u32>> = Vec::with_capacity(mu);
    let mut items: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
    for (j, v) in lista.iter().enumerate() {
        let mut idx: Vec<usize> = (0..v.len()).collect();
        idx.sort_by(|a, b| v[*a].comparar(&v[*b]));
        let mut rk = vec![0u32; v.len()];
        for (p, i) in idx.iter().enumerate() {
            rk[*i] = p as u32;
        }
        rango.push(rk);
        items.insert(usados[j], idx.iter().map(|i| v[*i].clone()).collect());
    }
    let ocultos: Vec<Vec<bool>> = usados
        .iter()
        .map(|c| {
            let s = d.ocultos.get(c);
            items[c].iter().map(|i| s.is_some_and(|s| s.contains(&i.clave()))).collect()
        })
        .collect();
    // Hojas del árbol de filas y de columnas, y la casilla de cada fila de datos.
    let jf: Vec<usize> = d.filas.iter().map(|c| pos_usado(*c)).collect();
    let jc: Vec<usize> = d.columnas.iter().map(|c| pos_usado(*c)).collect();
    let mut hojas_f: HashMap<Box<[u32]>, u32> = HashMap::new();
    let mut hojas_c: HashMap<Box<[u32]>, u32> = HashMap::new();
    let mut pares: HashMap<(u32, u32), usize> = HashMap::new();
    let mut accs: Vec<Acc> = vec![];
    let (mut bf, mut bc) = (Vec::with_capacity(r), Vec::with_capacity(cn));
    'filas: for i in 0..total {
        let cod = &codigos[i * mu..(i + 1) * mu];
        for j in 0..mu {
            if ocultos[j][rango[j][cod[j] as usize] as usize] {
                continue 'filas;
            }
        }
        bf.clear();
        bf.extend(jf.iter().map(|j| rango[*j][cod[*j] as usize]));
        bc.clear();
        bc.extend(jc.iter().map(|j| rango[*j][cod[*j] as usize]));
        let sig = hojas_f.len() as u32;
        let a = match hojas_f.get(&bf[..]) {
            Some(x) => *x,
            None => *hojas_f.entry(bf.clone().into_boxed_slice()).or_insert(sig),
        };
        let sig = hojas_c.len() as u32;
        let b = match hojas_c.get(&bc[..]) {
            Some(x) => *x,
            None => *hojas_c.entry(bc.clone().into_boxed_slice()).or_insert(sig),
        };
        let sig = accs.len();
        let k = *pares.entry((a, b)).or_insert(sig);
        if k == sig {
            accs.extend(std::iter::repeat_n(ACC, kn));
        }
        for v in 0..kn {
            accs[k + v].poner(nums[i * kn + v], llenos[i * kn + v]);
        }
    }
    // Las hojas, en orden.
    let ordenar = |m: HashMap<Box<[u32]>, u32>| {
        let mut v: Vec<(Box<[u32]>, u32)> = m.into_iter().collect();
        v.sort();
        let mut nuevo = vec![0u32; v.len()];
        for (p, x) in v.iter().enumerate() {
            nuevo[x.1 as usize] = p as u32;
        }
        (v.into_iter().map(|x| x.0).collect::<Vec<_>>(), nuevo)
    };
    let (caminos_f, nf) = ordenar(hojas_f);
    let (caminos_c, nc) = ordenar(hojas_c);
    // Datos de cada hoja de filas, por hoja de columnas.
    let mut por_fila: Vec<Vec<(u32, usize)>> = vec![vec![]; caminos_f.len()];
    for ((a, b), k) in pares {
        por_fila[nf[a as usize] as usize].push((nc[b as usize], k));
    }
    let item_de = |campo: usize, rk: u32| &items[&campo][rk as usize];
    let plegado = |campo: usize, rk: u32| d.plegados.get(&campo).is_some_and(|s| s.contains(&item_de(campo, rk).clave()));
    let arbol = |caminos: &[Box<[u32]>], campos: &[usize], total: bool| -> Vec<Nodo> {
        let mut v = vec![];
        fn bajar(v: &mut Vec<Nodo>, cam: &[Box<[u32]>], campos: &[usize], de: usize, a: usize, nivel: usize, sub: bool, plegado: &dyn Fn(usize, u32) -> bool) {
            if nivel == campos.len() {
                v.extend((de..a).map(Nodo::Hoja));
                return;
            }
            let mut i = de;
            while i < a {
                let x = cam[i][nivel];
                let j = i + cam[i..a].partition_point(|c| c[nivel] == x);
                let ultimo = nivel + 1 == campos.len();
                if !ultimo && plegado(campos[nivel], x) {
                    v.push(Nodo::Grupo { nivel, de: i, a: j, plegado: true });
                } else {
                    bajar(v, cam, campos, i, j, nivel + 1, sub, plegado);
                    if sub && !ultimo {
                        v.push(Nodo::Grupo { nivel, de: i, a: j, plegado: false });
                    }
                }
                i = j;
            }
        }
        bajar(&mut v, caminos, campos, 0, caminos.len(), 0, d.subtotales, &plegado);
        if total && !campos.is_empty() && !caminos.is_empty() {
            v.push(Nodo::General);
        }
        v
    };
    let vf = arbol(&caminos_f, &d.filas, d.total_filas);
    let vc = arbol(&caminos_c, &d.columnas, d.total_columnas);
    let lado = |n: &Nodo, total: usize| match n {
        Nodo::Hoja(i) => (*i, *i + 1),
        Nodo::Grupo { de, a, .. } => (*de, *a),
        Nodo::General => (0, total),
    };
    let niveles_col = cn + (kn > 1) as usize;
    let eje_col = niveles_col > 0;
    let lab = if r > 0 { r } else { eje_col as usize };
    let ancho_datos = vc.len().max(1) * kn.max(1);
    let alto_datos = vf.len().max(1);
    if (lab + ancho_datos) as u64 * (alto_datos + niveles_col + 1) as u64 > MAX_SALIDA || lab + ancho_datos > crate::MAX_COLS as usize {
        return Err("La tabla dinámica saldría demasiado grande: pon menos campos en filas o columnas".into());
    }
    let mut c = Calculo { items: items.clone(), ..Default::default() };
    let p = d.filtros.len() as u32;
    c.pag = if p > 0 { p + 1 } else { 0 };
    let cab = if eje_col { niveles_col as u32 } else { 0 };
    c.cab = (1, 1 + cab, lab as u32);
    c.alto = 1 + cab + if kn > 0 || r > 0 { vf.len().max((r == 0) as usize) as u32 } else { 0 };
    c.ancho = (lab + if kn > 0 { vc.len().max(1) * kn } else { 0 }) as u32;
    let y0 = c.pag;
    let mut pon = |f: u32, col: u32, v: Valor, m: Marca| c.celdas.push((f, col, v, m));
    // Filtros.
    for (i, campo) in d.filtros.iter().enumerate() {
        pon(i as u32, 0, Valor::Txt(nombres[*campo].clone()), FUERTE);
        let todos = &items[campo];
        let vistos: Vec<&Item> = todos.iter().filter(|x| !d.ocultos.get(campo).is_some_and(|s| s.contains(&x.clave()))).collect();
        let t = match vistos.len() {
            _ if vistos.len() == todos.len() => crate::rotulos::rotulo("(Todo)").into(),
            1 => vistos[0].texto(),
            _ => crate::rotulos::rotulo("(Varios elementos)").into(),
        };
        pon(i as u32, 1, Valor::Txt(t), NORMAL);
    }
    let titulo = |k: usize| {
        let (campo, f) = d.valores[k];
        crate::rotulos::de(f.nombre(), &nombres[campo])
    };
    // Cabeceras.
    if kn == 1 {
        // Sin eje de columnas, el título del valor va encima de su columna.
        pon(y0, if eje_col { 0 } else { lab as u32 }, Valor::Txt(titulo(0)), FUERTE);
    }
    if eje_col {
        for j in 0..niveles_col {
            let t = if j < cn { nombres[d.columnas[j]].clone() } else { crate::rotulos::rotulo("Valores").into() };
            pon(y0, (lab + j) as u32, Valor::Txt(t), FUERTE);
        }
    }
    let fila_nombres = y0 + cab;
    for (j, campo) in d.filas.iter().enumerate() {
        pon(fila_nombres, j as u32, Valor::Txt(nombres[*campo].clone()), FUERTE);
    }
    let fmt_item = |campo: usize, rk: u32| {
        let i = item_de(campo, rk);
        (i.valor(), Marca { negrita: false, formato: matches!(i, Item::Num(_)).then_some(campo) })
    };
    // Columnas: cada nodo por cada valor.
    let mut columnas: Vec<(usize, usize)> = vec![];
    if kn > 0 {
        for (ni, _) in vc.iter().enumerate() {
            for k in 0..kn {
                columnas.push((ni, k));
            }
        }
        if vc.is_empty() {
            columnas.extend((0..kn).map(|k| (usize::MAX, k)));
        }
    }
    if eje_col {
        let mut antes: Option<&[u32]> = None;
        for (x, (ni, k)) in columnas.iter().enumerate() {
            let col = (lab + x) as u32;
            let nodo = vc.get(*ni);
            match nodo {
                Some(Nodo::Hoja(i)) => {
                    let cam = &caminos_c[*i];
                    let comun = antes.map_or(0, |a| a.iter().zip(cam.iter()).take_while(|(a, b)| a == b).count());
                    for j in (if *k == 0 { comun } else { cn })..cn {
                        let (v, m) = fmt_item(d.columnas[j], cam[j]);
                        pon(y0 + 1 + j as u32, col, v, m);
                        c.etiquetas.insert((y0 + 1 + j as u32, col), (d.columnas[j], item_de(d.columnas[j], cam[j]).clave()));
                    }
                    antes = Some(cam);
                }
                Some(Nodo::Grupo { nivel, de, plegado, .. }) => {
                    let cam = &caminos_c[*de];
                    let comun = antes.map_or(0, |a| a.iter().zip(cam.iter()).take_while(|(a, b)| a == b).count());
                    let it = item_de(d.columnas[*nivel], cam[*nivel]);
                    if *plegado {
                        for j in (if *k == 0 { comun.min(*nivel) } else { cn })..=*nivel {
                            let (v, m) = fmt_item(d.columnas[j], cam[j]);
                            pon(y0 + 1 + j as u32, col, v, m);
                            c.etiquetas.insert((y0 + 1 + j as u32, col), (d.columnas[j], item_de(d.columnas[j], cam[j]).clave()));
                        }
                        antes = Some(&cam[..=*nivel]);
                    } else if *k == 0 {
                        let t = if kn > 1 { format!("{} {}", it.texto(), titulo(*k)) } else { format!("{} Total", it.texto()) };
                        pon(y0 + 1 + *nivel as u32, col, Valor::Txt(t), FUERTE);
                        antes = None;
                    } else {
                        pon(y0 + 1 + *nivel as u32, col, Valor::Txt(format!("{} {}", it.texto(), titulo(*k))), FUERTE);
                    }
                }
                Some(Nodo::General) => {
                    let t = if kn > 1 { format!("Total {}", titulo(*k)) } else { crate::rotulos::rotulo("Total general").into() };
                    pon(y0 + 1, col, Valor::Txt(t), FUERTE);
                }
                None => {}
            }
            if kn > 1 && !matches!(nodo, Some(Nodo::General) | Some(Nodo::Grupo { plegado: false, .. })) {
                pon(y0 + 1 + cn as u32, col, Valor::Txt(titulo(*k)), FUERTE);
            }
        }
    }
    // Filas.
    let y1 = y0 + 1 + cab;
    let nfilas = if vf.is_empty() && r == 0 { 1 } else { vf.len() };
    let mut antes: Option<Vec<u32>> = None;
    let mut fila_acc: Vec<Acc> = vec![ACC; caminos_c.len().max(1) * kn];
    for y in 0..nfilas {
        let fila = y1 + y as u32;
        let nodo = vf.get(y);
        let (fa, fb) = nodo.map_or((0, caminos_f.len()), |n| lado(n, caminos_f.len()));
        let negrita = matches!(nodo, Some(Nodo::General) | Some(Nodo::Grupo { plegado: false, .. }));
        match nodo {
            Some(Nodo::Hoja(i)) => {
                let cam = caminos_f[*i].to_vec();
                let comun = antes.as_ref().map_or(0, |a| a.iter().zip(cam.iter()).take_while(|(a, b)| a == b).count());
                for j in comun..r {
                    let (v, m) = fmt_item(d.filas[j], cam[j]);
                    pon(fila, j as u32, v, m);
                    c.etiquetas.insert((fila, j as u32), (d.filas[j], item_de(d.filas[j], cam[j]).clave()));
                }
                antes = Some(cam);
            }
            Some(Nodo::Grupo { nivel, de, plegado: true, .. }) => {
                let cam = caminos_f[*de][..=*nivel].to_vec();
                let comun = antes.as_ref().map_or(0, |a| a.iter().zip(cam.iter()).take_while(|(a, b)| a == b).count());
                for j in comun.min(*nivel)..=*nivel {
                    let (v, m) = fmt_item(d.filas[j], cam[j]);
                    pon(fila, j as u32, v, m);
                    c.etiquetas.insert((fila, j as u32), (d.filas[j], item_de(d.filas[j], cam[j]).clave()));
                }
                antes = Some(cam);
            }
            Some(Nodo::Grupo { nivel, de, .. }) => {
                let it = item_de(d.filas[*nivel], caminos_f[*de][*nivel]);
                pon(fila, *nivel as u32, Valor::Txt(format!("{} Total", it.texto())), FUERTE);
                antes = None;
            }
            Some(Nodo::General) => pon(fila, 0, Valor::Txt(crate::rotulos::rotulo("Total general").into()), FUERTE),
            None if lab > 0 => pon(fila, 0, Valor::Txt(if kn == 1 { titulo(0) } else { "Total".into() }), FUERTE),
            None => {}
        }
        if kn == 0 {
            continue;
        }
        // Lo de estas filas, por columna hoja.
        fila_acc.iter_mut().for_each(|a| *a = ACC);
        let mut hay = vec![false; caminos_c.len().max(1)];
        for hf in fa..fb {
            for (hc, k) in &por_fila[hf] {
                hay[*hc as usize] = true;
                for v in 0..kn {
                    fila_acc[*hc as usize * kn + v].juntar(&accs[k + v]);
                }
            }
        }
        for (x, (ni, k)) in columnas.iter().enumerate() {
            let (ca, cb) = vc.get(*ni).map_or((0, caminos_c.len().max(1)), |n| lado(n, caminos_c.len()));
            if !hay[ca..cb].contains(&true) {
                continue;
            }
            let mut a = ACC;
            for hc in ca..cb {
                a.juntar(&fila_acc[hc * kn + k]);
            }
            let f = d.valores[*k].1;
            let v = a.valor(f);
            if f == Cuenta && a.llenos == 0 {
                continue;
            }
            let fuerte = negrita || matches!(vc.get(*ni), Some(Nodo::General) | Some(Nodo::Grupo { plegado: false, .. }));
            let fmt = (!matches!(f, Cuenta | CuentaNum)).then_some(d.valores[*k].0);
            pon(fila, (lab + x) as u32, v, Marca { negrita: fuerte, formato: fmt });
        }
    }
    // Las etiquetas también cuentan desde la esquina de los filtros.
    Ok(c)
}

#[cfg(test)]
pub(crate) mod pruebas {
    use super::*;
    use crate::edicion::Editor;

    pub(crate) fn libro(filas: &[&str]) -> (Libro, Editor) {
        let b = crate::nuevo::plantilla("Datos").escribir().unwrap();
        let mut l = Libro::de_paquete(&mut ooxml::Paquete::de_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::nuevo(b, false).unwrap();
        let mut v = vec![];
        for (f, t) in filas.iter().enumerate() {
            for (c, x) in t.split(';').enumerate() {
                v.push((f as u32, c as u32, x.to_string()));
            }
        }
        e.escribir(&mut l, 0, v).unwrap();
        (l, e)
    }
    pub(crate) const VENTAS: &[&str] = &["Región;Producto;Ventas;Unidades", "Norte;Peras;10;1", "Sur;Peras;20;2", "norte;Uvas;5;3", "Este;Uvas;7;", "Sur;Kiwis;3;4", "Norte;Peras;1;5"];
    fn rejilla(c: &Calculo) -> Vec<Vec<String>> {
        let mut v = vec![vec![String::new(); c.ancho as usize]; (c.pag + c.alto) as usize];
        for (f, col, x, _) in &c.celdas {
            v[*f as usize][*col as usize] = match x {
                Valor::Num(n) => general(*n, 10),
                Valor::Txt(t) => t.clone(),
                o => format!("{o:?}"),
            };
        }
        v
    }
    #[test]
    fn suma_por_filas() {
        let (l, _) = libro(VENTAS);
        let mut d = Definicion::nueva(0, Rango::leer("A1:D7").unwrap());
        d.filas = vec![0];
        d.valores = vec![(2, Suma)];
        let c = calcular(&l, &d).unwrap();
        assert_eq!(rejilla(&c), [["Región", "Suma de Ventas"], ["Este", "7"], ["Norte", "16"], ["Sur", "23"], ["Total general", "46"]]);
        assert_eq!(c.cab, (1, 1, 1));
        d.ocultos.insert(0, ["sur".to_string()].into());
        let c = calcular(&l, &d).unwrap();
        assert_eq!(rejilla(&c).last().unwrap(), &["Total general", "23"]);
    }
    #[test]
    fn filas_columnas_y_subtotales() {
        let (l, _) = libro(VENTAS);
        let mut d = Definicion::nueva(0, Rango::leer("A1:D7").unwrap());
        d.filas = vec![0, 1];
        d.columnas = vec![];
        d.valores = vec![(2, Suma), (3, Cuenta)];
        let c = calcular(&l, &d).unwrap();
        let g = rejilla(&c);
        assert_eq!(g[0], ["", "", "Valores", ""]);
        assert_eq!(g[1], ["Región", "Producto", "Suma de Ventas", "Cuenta de Unidades"]);
        assert_eq!(g[2], ["Este", "Uvas", "7", ""]);
        assert_eq!(g[3], ["Este Total", "", "7", ""]);
        assert_eq!(g[4], ["Norte", "Peras", "11", "2"]);
        assert_eq!(g[5], ["", "Uvas", "5", "1"]);
        assert_eq!(g.last().unwrap(), &["Total general", "", "46", "5"]);
        d.plegados.insert(0, ["norte".to_string()].into());
        let g = rejilla(&calcular(&l, &d).unwrap());
        assert_eq!(g[4], ["Norte", "", "16", "3"]);
        assert_eq!(g[5], ["Sur", "Kiwis", "3", "1"]);
    }
    #[test]
    fn columnas_y_filtros() {
        let (l, _) = libro(VENTAS);
        let mut d = Definicion::nueva(0, Rango::leer("A1:D7").unwrap());
        d.filas = vec![1];
        d.columnas = vec![0];
        d.filtros = vec![3];
        d.valores = vec![(2, Promedio)];
        let c = calcular(&l, &d).unwrap();
        let g = rejilla(&c);
        assert_eq!(c.pag, 2);
        assert_eq!(g[0][..2], ["Unidades", "(Todo)"]);
        assert_eq!(g[2], ["Promedio de Ventas", "Región", "", "", ""]);
        assert_eq!(g[3], ["Producto", "Este", "Norte", "Sur", "Total general"]);
        assert_eq!(g[4], ["Kiwis", "", "", "3", "3"]);
        assert_eq!(g[5], ["Peras", "", "5,5", "20", "10,33333333"]);
        assert_eq!(c.alto, 6);
        assert_eq!(c.cab, (1, 2, 1));
        d.ocultos.insert(3, ["".to_string(), "4".to_string()].into());
        let g = rejilla(&calcular(&l, &d).unwrap());
        assert_eq!(g[0][..2], ["Unidades", "(Varios elementos)"]);
    }
    #[test]
    fn solo_valores_y_vacio() {
        let (l, _) = libro(VENTAS);
        let mut d = Definicion::nueva(0, Rango::leer("A1:D7").unwrap());
        d.valores = vec![(2, Max)];
        assert_eq!(rejilla(&calcular(&l, &d).unwrap()), [["Máx de Ventas"], ["20"]]);
        d.valores = vec![];
        d.filas = vec![1];
        assert_eq!(rejilla(&calcular(&l, &d).unwrap()), [["Producto"], ["Kiwis"], ["Peras"], ["Uvas"], ["Total general"]]);
        d.filas = vec![9];
        assert!(calcular(&l, &d).is_err());
    }
}
