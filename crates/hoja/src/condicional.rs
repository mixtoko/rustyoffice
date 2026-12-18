//! Conditional formatting.
use crate::estilos::Diferencial;
use crate::analizar::Expr;
use crate::evaluar::{comparar, compilar, hoy, valor_celda, Ctx, Valor};
use crate::reglas::Definicion;
use crate::{Hoja, Libro, Rango, Tipo};
use ooxml::tema::{mezclar, Color};
use ooxml::xml::Nodo;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Debug)]
enum Umbral {
    Min,
    Max,
    Num(f64),
    Pct(f64),
    Percentil(f64),
    Formula(Expr),
}
#[derive(Clone, Debug)]
enum Clase {
    Comparar(String, Vec<Expr>),
    Expresion(Expr),
    /// Operation and text in lower case.
    Texto(String, String),
    Blancos(bool),
    Errores(bool),
    Duplicados(bool),
    Extremos { n: f64, pct: bool, abajo: bool },
    Media { encima: bool, igual: bool },
    Periodo(String),
    Escala(Vec<(Umbral, Color)>),
    Barra(Umbral, Umbral, Color),
    /// Set (in `reglas::ICONOS`), thresholds with whether equal values count, reversed and without the value.
    Iconos { conjunto: u8, umbrales: Vec<(Umbral, bool)>, invertir: bool, solo: bool },
}
#[derive(Debug, Default)]
struct Resumen {
    ordenados: Vec<f64>,
    repetidos: HashMap<String, u32>,
}
#[derive(Clone, Debug)]
pub struct Regla {
    pub rangos: Vec<Rango>,
    /// Without a kind, the rule is not understood: it is kept but not applied.
    clase: Option<Clase>,
    pub dif: Option<usize>,
    prioridad: i64,
    parar: bool,
    /// Number of the rule in the sheet XML, to copy it as it is when saving.
    pub orden: u32,
    pub def: Definicion,
    resumen: Arc<OnceLock<Resumen>>,
}
#[derive(Clone, Debug, Default)]
pub struct Efecto {
    pub dif: Diferencial,
    /// Fraction of the width, and color.
    pub barra: Option<(f32, Color)>,
    /// Icon set and which icon, from the lowest to the highest.
    pub icono: Option<(u8, u8)>,
    /// Only the icon, without the value.
    pub sin_valor: bool,
}

fn clave(v: &Valor) -> Option<String> {
    match v {
        Valor::Num(n) => Some(format!("n{n}")),
        Valor::Txt(t) => Some(format!("t{}", t.to_lowercase())),
        Valor::Log(b) => Some(format!("l{b}")),
        _ => None,
    }
}

/// Reads a `conditionalFormatting` block; whatever is not understood goes to `avisos`.
pub fn leer(n: &Nodo, color: &dyn Fn(&Nodo) -> Option<Color>, avisos: &mut Vec<String>, orden: &mut u32) -> Vec<Regla> {
    let rangos = Rango::lista(n.atr("sqref").unwrap_or(""));
    let mut v = vec![];
    if rangos.is_empty() {
        return v;
    }
    for r in n.todos("cfRule") {
        *orden += 1;
        let formulas: Vec<&str> = r.todos("formula").map(|f| f.texto.trim()).collect();
        let si = |k: &str, d: bool| r.atr(k).map_or(d, |x| x == "1" || x == "true");
        let umbral = |c: &Nodo| {
            let t = c.atr("val").unwrap_or("0");
            let num = t.parse::<f64>();
            Some(match c.atr("type")? {
                "min" | "autoMin" => Umbral::Min,
                "max" | "autoMax" => Umbral::Max,
                "percent" => Umbral::Pct(num.ok()?),
                "percentile" => Umbral::Percentil(num.ok()?),
                _ => match num {
                    Ok(x) => Umbral::Num(x),
                    Err(_) => Umbral::Formula(compilar(t)?),
                },
            })
        };
        let tipo = r.atr("type").unwrap_or("");
        let clase = (|| {
            Some(match tipo {
                "cellIs" => Clase::Comparar(
                    r.atr("operator")?.into(),
                    formulas.iter().map(|f| compilar(f)).collect::<Option<Vec<_>>>().filter(|v| !v.is_empty())?,
                ),
                "expression" => Clase::Expresion(compilar(formulas.first()?)?),
                "containsText" | "notContainsText" | "beginsWith" | "endsWith" => match r.atr("text") {
                    Some(t) => Clase::Texto(tipo.into(), t.to_lowercase()),
                    None => Clase::Expresion(compilar(formulas.first()?)?),
                },
                "containsBlanks" => Clase::Blancos(true),
                "notContainsBlanks" => Clase::Blancos(false),
                "containsErrors" => Clase::Errores(true),
                "notContainsErrors" => Clase::Errores(false),
                "duplicateValues" => Clase::Duplicados(true),
                "uniqueValues" => Clase::Duplicados(false),
                "top10" => Clase::Extremos {
                    n: r.num("rank").unwrap_or(10.),
                    pct: si("percent", false),
                    abajo: si("bottom", false),
                },
                "aboveAverage" if r.atr("stdDev").is_none() => {
                    Clase::Media { encima: si("aboveAverage", true), igual: si("equalAverage", false) }
                }
                "timePeriod" => Clase::Periodo(r.atr("timePeriod")?.into()),
                "colorScale" => {
                    let e = r.hijo("colorScale")?;
                    let u: Vec<_> = e.todos("cfvo").map(umbral).collect::<Option<_>>()?;
                    let c: Vec<_> = e.todos("color").map(color).collect::<Option<_>>()?;
                    if u.len() < 2 || u.len() != c.len() {
                        return None;
                    }
                    Clase::Escala(u.into_iter().zip(c).collect())
                }
                "dataBar" => {
                    let e = r.hijo("dataBar")?;
                    let mut u = e.todos("cfvo").map(umbral);
                    Clase::Barra(u.next()??, u.next()??, color(e.hijo("color")?)?)
                }
                "iconSet" => {
                let e = r.hijo("iconSet")?;
                let nombre = e.atr("iconSet").unwrap_or("3TrafficLights1");
                let conjunto = crate::reglas::ICONOS.iter().position(|x| x.0 == nombre)? as u8;
                let umbrales: Vec<_> = e.todos("cfvo").map(|c| Some((umbral(c)?, c.atr("gte").is_none_or(|g| g == "1" || g == "true")))).collect::<Option<_>>()?;
                if umbrales.len() != crate::reglas::ICONOS[conjunto as usize].1 as usize {
                    return None;
                }
                let no = |k: &str| e.atr(k).is_some_and(|x| x == "0" || x == "false");
                Clase::Iconos { conjunto, umbrales, invertir: !no("reverse") && e.atr("reverse").is_some(), solo: no("showValue") }
            }
            _ => return None,
            })
        })();
        if clase.is_none() {
            avisos.push("regla de formato condicional no compatible".into());
        }
        v.push(Regla {
            rangos: rangos.clone(),
            clase,
            orden: *orden - 1,
            def: Definicion::leer(r, color),
            dif: r.num("dxfId"),
            prioridad: r.num("priority").unwrap_or(i64::MAX),
            parar: si("stopIfTrue", false),
            resumen: Default::default(),
        });
    }
    v
}

pub fn ordenar(v: &mut [Regla]) {
    v.sort_by_key(|r| r.prioridad);
}

impl Regla {
    /// The data has changed: what was summarized is no longer valid.
    pub(crate) fn olvidar(&mut self) {
        self.resumen = Default::default();
    }
    fn resumen(&self, l: &Libro, h: &Hoja) -> &Resumen {
        self.resumen.get_or_init(|| {
            let mut r = Resumen::default();
            let dup = matches!(self.clase, Some(Clase::Duplicados(_)));
            for g in &self.rangos {
                for (f, c) in h.en_rango(*g) {
                    if dup {
                        if let Some(k) = clave(&valor_celda(l, h, f, c.col as u32)) {
                            *r.repetidos.entry(k).or_default() += 1;
                        }
                    } else if c.tipo == Tipo::Num {
                        r.ordenados.push(f64::from_bits(c.dato));
                    }
                }
            }
            r.ordenados.sort_by(f64::total_cmp);
            r
        })
    }
    fn umbral(&self, u: &Umbral, r: &Resumen, x: &Ctx) -> f64 {
        let o = &r.ordenados;
        let (a, b) = (o.first().copied().unwrap_or(0.), o.last().copied().unwrap_or(0.));
        match u {
            Umbral::Min => a,
            Umbral::Max => b,
            Umbral::Num(n) => *n,
            Umbral::Pct(p) => a + (b - a) * p / 100.,
            Umbral::Percentil(p) => {
                let k = (p / 100.).clamp(0., 1.) * o.len().saturating_sub(1) as f64;
                let (i, f) = (k.floor() as usize, k.fract());
                let y = |i: usize| o.get(i).or(o.last()).copied().unwrap_or(0.);
                y(i) + (y(i + 1) - y(i)) * f
            }
            Umbral::Formula(e) => x.eval(e).num().unwrap_or(0.),
        }
    }
}

/// Combined effect of all the rules on a cell.
pub fn efecto(l: &Libro, h: &Hoja, f: u32, c: u32) -> Option<Efecto> {
    let mut sal: Option<Efecto> = None;
    for r in &h.condicional {
        let Some(clase) = &r.clase else { continue };
        if !r.rangos.iter().any(|g| g.contiene(f, c)) {
            continue;
        }
        let base = (
            r.rangos.iter().map(|g| g.f0).min().unwrap_or(0),
            r.rangos.iter().map(|g| g.c0).min().unwrap_or(0),
        );
        let x = Ctx::nuevo(l, h, (f, c), base);
        let v = valor_celda(l, h, f, c);
        let num = if let Valor::Num(n) = v { Some(n) } else { None };
        let cumple = match clase {
            Clase::Comparar(op, e) => {
                use std::cmp::Ordering::*;
                let a = x.eval(&e[0]);
                let ca = comparar(&v, &a);
                let vacia = v == Valor::Vacio;
                match op.as_str() {
                    "equal" => ca == Some(Equal),
                    "notEqual" => ca.is_some_and(|o| o != Equal),
                    _ if vacia => false,
                    "lessThan" => ca == Some(Less),
                    "lessThanOrEqual" => matches!(ca, Some(Less | Equal)),
                    "greaterThan" => ca == Some(Greater),
                    "greaterThanOrEqual" => matches!(ca, Some(Greater | Equal)),
                    "between" | "notBetween" if e.len() > 1 => {
                        let cb = comparar(&v, &x.eval(&e[1]));
                        let dentro = matches!(ca, Some(Greater | Equal)) && matches!(cb, Some(Less | Equal));
                        dentro == (op == "between") && ca.is_some()
                    }
                    _ => false,
                }
            }
            Clase::Expresion(e) => x.eval(e).verdad(),
            Clase::Texto(op, t) => {
                let y = h.celda(f, c).map(|k| l.texto(h, k).formateado.texto.to_lowercase()).unwrap_or_default();
                match op.as_str() {
                    "containsText" => y.contains(t),
                    "notContainsText" => !y.contains(t),
                    "beginsWith" => y.starts_with(t),
                    _ => y.ends_with(t),
                }
            }
            Clase::Blancos(b) => {
                let vacia = match &v {
                    Valor::Vacio => true,
                    Valor::Txt(t) => t.trim().is_empty(),
                    _ => false,
                };
                vacia == *b
            }
            Clase::Errores(b) => v.es_error() == *b,
            Clase::Duplicados(b) => {
                clave(&v).is_some_and(|k| (r.resumen(l, h).repetidos.get(&k).copied().unwrap_or(0) > 1) == *b)
            }
            Clase::Extremos { n, pct, abajo } => num.is_some_and(|y| {
                let o = &r.resumen(l, h).ordenados;
                let k = if *pct { (o.len() as f64 * n / 100.).floor() } else { *n }.max(1.) as usize;
                let k = k.min(o.len());
                k > 0 && if *abajo { y <= o[k - 1] } else { y >= o[o.len() - k] }
            }),
            Clase::Media { encima, igual } => num.is_some_and(|y| {
                let o = &r.resumen(l, h).ordenados;
                let m = o.iter().sum::<f64>() / o.len() as f64;
                *igual && y == m || if *encima { y > m } else { y < m }
            }),
            Clase::Periodo(p) => num.is_some_and(|y| {
                let d = y.floor() - hoy(l.f1904);
                match p.as_str() {
                    "today" => d == 0.,
                    "yesterday" => d == -1.,
                    "tomorrow" => d == 1.,
                    "last7Days" => (-6. ..=0.).contains(&d),
                    "thisMonth" | "lastMonth" | "nextMonth" => {
                        let m = |s: f64| {
                            let z = ooxml::formato::fecha(s.clamp(0., 3e6) as i64, l.f1904);
                            z.0 * 12 + z.1 as i64
                        };
                        let k = m(y.floor()) - m(hoy(l.f1904));
                        k == match p.as_str() {
                            "thisMonth" => 0,
                            "lastMonth" => -1,
                            _ => 1,
                        }
                    }
                    "thisWeek" | "lastWeek" | "nextWeek" => {
                        // Week from Monday to Sunday
                        let s = |s: f64| ((s + if l.f1904 { 4. } else { 5. }) / 7.).floor();
                        let k = s(y.floor()) - s(hoy(l.f1904));
                        k == match p.as_str() {
                            "thisWeek" => 0.,
                            "lastWeek" => -1.,
                            _ => 1.,
                        }
                    }
                    _ => false,
                }
            }),
            Clase::Escala(p) => {
                if let Some(y) = num {
                    let s = r.resumen(l, h);
                    let u: Vec<f64> = p.iter().map(|q| r.umbral(&q.0, s, &x)).collect();
                    let k = (1..u.len()).find(|k| y <= u[*k]).unwrap_or(u.len() - 1);
                    let d = u[k] - u[k - 1];
                    let t = if d == 0. { (y >= u[k]) as u8 as f64 } else { (y - u[k - 1]) / d };
                    let e = sal.get_or_insert_with(Default::default);
                    e.dif.relleno.get_or_insert(mezclar(p[k - 1].1, p[k].1, t));
                }
                continue;
            }
            Clase::Barra(a, b, col) => {
                if let Some(y) = num {
                    let s = r.resumen(l, h);
                    let mut a0 = r.umbral(a, s, &x);
                    if matches!(a, Umbral::Min) {
                        a0 = a0.min(0.);
                    }
                    let b0 = r.umbral(b, s, &x);
                    let t = if b0 > a0 { ((y - a0) / (b0 - a0)).clamp(0., 1.) } else { 0. };
                    sal.get_or_insert_with(Default::default).barra.get_or_insert((t as f32, *col));
                }
                continue;
            }
            Clase::Iconos { conjunto, umbrales, invertir, solo } => {
                if let Some(y) = num {
                    let s = r.resumen(l, h);
                    // The first threshold does not count: the icon is that of the last one passed.
                    let k = umbrales.iter().skip(1).take_while(|(u, igual)| {
                        let t = r.umbral(u, s, &x);
                        if *igual { y >= t } else { y > t }
                    });
                    let k = k.count() as u8;
                    let n = umbrales.len() as u8;
                    let e = sal.get_or_insert_with(Default::default);
                    if e.icono.is_none() {
                        e.icono = Some((*conjunto, if *invertir { n - 1 - k } else { k }));
                        e.sin_valor = *solo;
                    }
                }
                continue;
            }
        };
        if !cumple {
            continue;
        }
        if let Some(d) = r.dif.and_then(|i| l.estilos.dif.get(i)) {
            let e = &mut sal.get_or_insert_with(Default::default).dif;
            e.relleno = e.relleno.or(d.relleno);
            e.color = e.color.or(d.color);
            e.negrita = e.negrita.or(d.negrita);
            e.cursiva = e.cursiva.or(d.cursiva);
            e.subrayado |= d.subrayado;
            e.tachado |= d.tachado;
            if e.borde.is_none() {
                e.borde = d.borde.clone();
            }
        }
        if r.parar {
            break;
        }
    }
    sal
}
