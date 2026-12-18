//! Formatos de número y fecha de Excel, presentados según la configuración regional.
use crate::regional::{actual, Convenciones};
use crate::tema::Color;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Formateado {
    pub texto: String,
    pub color: Option<Color>,
    /// Posición (en bytes) y carácter que rellena el ancho sobrante (`*x`).
    pub relleno: Option<(usize, char)>,
}

#[derive(Clone, Debug, PartialEq)]
enum P {
    Lit(String),
    Dig(char),
    Punto,
    Pct,
    Exp(bool),
    Barra,
    Anio(usize),
    Mes(usize),
    Dia(usize),
    Hora(usize),
    Min(usize),
    Seg(usize),
    SubSeg(usize),
    AmPm,
    TotH(usize),
    TotM(usize),
    TotS(usize),
    Texto,
    General,
    Relleno(char),
}

#[derive(Clone, Debug, Default)]
struct Seccion {
    cond: Option<(&'static str, f64)>,
    color: Option<Color>,
    /// Month and day names fixed by a `[$-409]` tag: 0 locale's, 1 Spanish, 2 English.
    lengua: u8,
    miles: bool,
    escala: i32,
    p: Vec<P>,
}

#[derive(Clone, Debug, Default)]
pub struct Formato {
    s: Vec<Seccion>,
    /// El código tiene algo que no se entiende: se usa General.
    pub desconocido: bool,
    codigo: Box<str>,
    /// Built-in id drawn as the locale writes it (short date, currency…), or 0.
    sistema: u8,
}

/// Formatos integrados, con las variantes españolas.
pub fn integrado(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 => "#,##0 \"€\";-#,##0 \"€\"",
        6 => "#,##0 \"€\";[Red]-#,##0 \"€\"",
        7 => "#,##0.00 \"€\";-#,##0.00 \"€\"",
        8 => "#,##0.00 \"€\";[Red]-#,##0.00 \"€\"",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "dd/mm/yyyy",
        15 => "dd-mmm-yy",
        16 => "dd-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "dd/mm/yyyy h:mm",
        37 => "#,##0;-#,##0",
        38 => "#,##0;[Red]-#,##0",
        39 => "#,##0.00;-#,##0.00",
        40 => "#,##0.00;[Red]-#,##0.00",
        41 => "_-* #,##0_-;-* #,##0_-;_-* \"-\"_-;_-@_-",
        42 => "_-* #,##0 \"€\"_-;-* #,##0 \"€\"_-;_-* \"-\" \"€\"_-;_-@_-",
        43 => "_-* #,##0.00_-;-* #,##0.00_-;_-* \"-\"??_-;_-@_-",
        44 => "_-* #,##0.00 \"€\"_-;-* #,##0.00 \"€\"_-;_-* \"-\"?? \"€\"_-;_-@_-",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    })
}

fn partir(c: &str) -> Vec<String> {
    let (mut v, mut a, mut q, mut esc, mut cor) = (vec![], String::new(), false, false, false);
    for ch in c.chars() {
        if esc {
            esc = false;
        } else if q {
            q = ch != '"';
        } else {
            match ch {
                '\\' => esc = true,
                '"' => q = true,
                '[' => cor = true,
                ']' => cor = false,
                ';' if !cor => {
                    v.push(std::mem::take(&mut a));
                    continue;
                }
                _ => {}
            }
        }
        a.push(ch);
    }
    v.push(a);
    v
}

fn color(n: &str) -> Option<Color> {
    Some(match n.to_ascii_lowercase().as_str() {
        "black" => 0,
        "red" => 0xFF0000,
        "green" => 0x00FF00,
        "blue" => 0x0000FF,
        "yellow" => 0xFFFF00,
        "magenta" => 0xFF00FF,
        "cyan" => 0x00FFFF,
        "white" => 0xFFFFFF,
        l if l.starts_with("color") => match l[5..].trim().parse().ok()? {
            3 => 0xFF0000,
            5 => 0x0000FF,
            10 => 0x008000,
            _ => 0,
        },
        _ => return None,
    })
}

fn seccion(t: &str) -> Option<Seccion> {
    let c: Vec<char> = t.chars().collect();
    let mut s = Seccion::default();
    let lit = |p: &mut Vec<P>, ch: &str| match p.last_mut() {
        Some(P::Lit(l)) => l.push_str(ch),
        _ => p.push(P::Lit(ch.into())),
    };
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        let rep = |x: char| c[i..].iter().take_while(|y| y.eq_ignore_ascii_case(&x)).count();
        let mut n = 1;
        match ch {
            '"' => {
                let f = c[i + 1..].iter().position(|x| *x == '"').unwrap_or(c.len() - i - 1);
                lit(&mut s.p, &c[i + 1..i + 1 + f].iter().collect::<String>());
                n = f + 2;
            }
            '\\' => {
                if let Some(x) = c.get(i + 1) {
                    lit(&mut s.p, &x.to_string());
                }
                n = 2;
            }
            '_' => {
                lit(&mut s.p, " ");
                n = 2;
            }
            '*' => {
                s.p.push(P::Relleno(*c.get(i + 1).unwrap_or(&' ')));
                n = 2;
            }
            '[' => {
                let f = c[i..].iter().position(|x| *x == ']')?;
                let d: String = c[i + 1..i + f].iter().collect();
                n = f + 1;
                let l = d.to_ascii_lowercase();
                if let Some(r) = d.strip_prefix('$') {
                    let (sim, loc) = r.split_once('-').unwrap_or((r, ""));
                    match loc.to_ascii_uppercase().as_str() {
                        "F800" | "X-SYSDATE" => {
                            return seccion("dddd, d \"de\" mmmm \"de\" yyyy");
                        }
                        "F400" | "X-SYSTIME" => return seccion("h:mm:ss"),
                        l => {
                            let id = u32::from_str_radix(l, 16).unwrap_or(0) & 0x3FF;
                            s.lengua = if id == 9 || l.starts_with("EN") {
                                2
                            } else if id == 0x0A || l.starts_with("ES") {
                                1
                            } else {
                                0
                            };
                        }
                    }
                    lit(&mut s.p, sim);
                } else if let Some(x) = color(&d) {
                    s.color = Some(x);
                } else if !l.is_empty() && l.chars().all(|x| x == 'h') {
                    s.p.push(P::TotH(l.len()));
                } else if !l.is_empty() && l.chars().all(|x| x == 'm') {
                    s.p.push(P::TotM(l.len()));
                } else if !l.is_empty() && l.chars().all(|x| x == 's') {
                    s.p.push(P::TotS(l.len()));
                } else {
                    let op = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|o| d.starts_with(o))?;
                    s.cond = Some((op, d[op.len()..].trim().parse().ok()?));
                }
            }
            '0' | '#' | '?' => s.p.push(P::Dig(ch)),
            '.' => {
                let ceros = c[i + 1..].iter().take_while(|x| **x == '0').count();
                if ceros > 0 && matches!(ultimo_fecha(&s.p), Some(P::Seg(_) | P::TotS(_))) {
                    s.p.push(P::SubSeg(ceros));
                    n = 1 + ceros;
                } else {
                    s.p.push(P::Punto);
                }
            }
            ',' => {
                let antes = matches!(s.p.last(), Some(P::Dig(_)));
                let comas = rep(',');
                n = comas;
                let sigue = matches!(c.get(i + comas), Some('0' | '#' | '?'));
                if antes && sigue {
                    s.miles = true;
                } else if antes {
                    s.escala += comas as i32;
                } else {
                    lit(&mut s.p, ",");
                }
            }
            '%' => s.p.push(P::Pct),
            'E' | 'e' if matches!(c.get(i + 1), Some('+' | '-')) => {
                s.p.push(P::Exp(c[i + 1] == '+'));
                n = 2;
            }
            '/' => s.p.push(P::Barra),
            '@' => s.p.push(P::Texto),
            'y' | 'Y' | 'e' => {
                n = rep(ch);
                s.p.push(P::Anio(if ch == 'e' { 4 } else { n }));
            }
            'm' | 'M' => {
                n = rep('m');
                s.p.push(P::Mes(n));
            }
            'd' | 'D' => {
                n = rep('d');
                s.p.push(P::Dia(n));
            }
            'h' | 'H' => {
                n = rep('h');
                s.p.push(P::Hora(n));
            }
            's' | 'S' => {
                n = rep('s');
                s.p.push(P::Seg(n));
            }
            'a' | 'A' => {
                let r: String = c[i..].iter().take(5).collect::<String>().to_ascii_uppercase();
                if r == "AM/PM" {
                    n = 5;
                } else if r.starts_with("A/P") {
                    n = 3;
                } else {
                    return None;
                }
                s.p.push(P::AmPm);
            }
            'G' | 'g' => {
                let r: String = c[i..].iter().take(7).collect();
                if !r.eq_ignore_ascii_case("general") {
                    return None;
                }
                n = 7;
                s.p.push(P::General);
            }
            c if c.is_ascii_alphabetic() => return None,
            c => lit(&mut s.p, &c.to_string()),
        }
        i += n;
    }
    // `m` son minutos tras una hora o antes de los segundos.
    let idx: Vec<usize> = (0..s.p.len()).filter(|i| es_fecha(&s.p[*i])).collect();
    for (k, i) in idx.iter().enumerate() {
        if let P::Mes(n) = s.p[*i] {
            let antes = k > 0 && matches!(s.p[idx[k - 1]], P::Hora(_) | P::TotH(_));
            let despues = idx.get(k + 1).is_some_and(|j| matches!(s.p[*j], P::Seg(_) | P::TotS(_)));
            if n <= 2 && (antes || despues) {
                s.p[*i] = P::Min(n);
            }
        }
    }
    Some(s)
}

fn es_fecha(p: &P) -> bool {
    use P::*;
    matches!(
        p,
        Anio(_) | Mes(_) | Dia(_) | Hora(_) | Min(_) | Seg(_) | SubSeg(_) | AmPm | TotH(_) | TotM(_) | TotS(_)
    )
}
fn ultimo_fecha(p: &[P]) -> Option<&P> {
    p.iter().rev().find(|x| es_fecha(x))
}

/// Dígitos decimales redondeados al alza en el medio, como Excel (15 cifras significativas).
fn redondear(v: f64, dec: usize) -> (String, String) {
    let s = format!("{:.14e}", v.abs());
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let e: i32 = e.parse().unwrap_or(0);
    let mut d: Vec<u8> = m.bytes().filter(|b| *b != b'.').map(|b| b - b'0').collect();
    let mut punto = e + 1;
    if punto < 0 {
        let mut z = vec![0; (-punto) as usize];
        z.append(&mut d);
        d = z;
        punto = 0;
    }
    let mut ent = punto as usize;
    let corte = ent + dec;
    if d.len() > corte {
        let sube = d[corte] >= 5;
        d.truncate(corte);
        if sube {
            let mut i = corte;
            loop {
                if i == 0 {
                    d.insert(0, 1);
                    ent += 1;
                    break;
                }
                i -= 1;
                if d[i] == 9 {
                    d[i] = 0;
                } else {
                    d[i] += 1;
                    break;
                }
            }
        }
    }
    d.resize(ent + dec, 0);
    let t: String = d.iter().map(|x| (x + b'0') as char).collect();
    let (a, b) = t.split_at(ent);
    (a.trim_start_matches('0').to_string(), b.to_string())
}

/// Formato General con un máximo de cifras.
pub fn general(v: f64, max: usize) -> String {
    if !v.is_finite() {
        return "#¡NUM!".into();
    }
    if v == 0. {
        return "0".into();
    }
    let max = max.max(1);
    let a = v.abs();
    let signo = if v < 0. { "-" } else { "" };
    let ent = if a < 1. { 1 } else { a.log10().floor() as usize + 1 };
    // En una celda cuentan los huecos; en la barra de fórmulas, las cifras significativas.
    let barra = max >= 15;
    if ent > max || a < 1e-9 {
        let s = format!("{:.*e}", if barra { 14 } else { max.saturating_sub(6).min(5) }, a);
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
        let e: i32 = e.parse().unwrap_or(0);
        let g = if e < 0 { '-' } else { '+' };
        return format!("{signo}{}E{g}{:02}", m.replace('.', actual().decimal.encode_utf8(&mut [0; 4])), e.abs());
    }
    let dec = if barra {
        (max as i32 - 1 - a.log10().floor() as i32).clamp(0, 24) as usize
    } else {
        max.saturating_sub(ent).min(9)
    };
    let (e, f) = redondear(v, dec);
    let f = f.trim_end_matches('0');
    let e = if e.is_empty() { "0" } else { &e };
    if f.is_empty() {
        if e == "0" { "0".into() } else { format!("{signo}{e}") }
    } else {
        format!("{signo}{e}{}{f}", actual().decimal)
    }
}


/// Número de serie de una fecha válida.
pub fn serie(y: i64, m: u32, d: u32, f1904: bool) -> Option<f64> {
    let bisiesto = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let dias = [31, if bisiesto || y == 1900 && !f1904 { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1900..=9999).contains(&y) || !(1..=12).contains(&m) || d == 0 || d > dias[m as usize - 1] {
        return None;
    }
    if y == 1900 && m == 2 && d == 29 {
        return Some(60.);
    }
    let (y2, m2) = if m <= 2 { (y - 1, m as i64 + 9) } else { (y, m as i64 - 3) };
    let (era, yoe) = (y2.div_euclid(400), y2.rem_euclid(400));
    let n = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + d as i64 - 1 - 719468;
    // Excel cree que 1900 fue bisiesto.
    let s = n + if f1904 { 24107 } else if n + 25569 < 61 { 25568 } else { 25569 };
    (s >= 0).then_some(s as f64)
}

/// (año, mes, día, día de la semana con 0 = domingo)
pub fn fecha(serie: i64, f1904: bool) -> (i64, u32, u32, usize) {
    if !f1904 && serie == 60 {
        return (1900, 2, 29, 3);
    }
    // Días desde 1970-01-01
    let d = if f1904 {
        serie - 24107
    } else if serie < 60 {
        serie - 25568
    } else {
        serie - 25569
    };
    let z = d + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let anio = yoe + era * 400 + (mes <= 2) as i64;
    // Excel arrastra el error de 1900 también al día de la semana.
    let sem = if f1904 { (serie + 5).rem_euclid(7) } else { (serie + 6).rem_euclid(7) };
    (anio, mes, dia, sem as usize)
}

impl Formato {
    pub fn analizar(c: &str) -> Formato {
        let c = if c.is_empty() { "General" } else { c };
        match partir(c).iter().take(4).map(|s| seccion(s)).collect::<Option<Vec<_>>>() {
            Some(s) => Formato { s, desconocido: false, codigo: c.into(), sistema: 0 },
            None => Formato { s: vec![seccion("General").unwrap_or_default()], desconocido: true, codigo: c.into(), sistema: 0 },
        }
    }
    /// A built-in format by its id; the ones that depend on the locale are drawn as it says,
    /// as Excel and LibreOffice do with the system short date or currency.
    pub fn integrado(id: u32) -> Formato {
        let mut f = Formato::analizar(integrado(id).unwrap_or("General"));
        if crate::regional::depende(id) {
            f.sistema = id as u8;
        }
        f
    }
    /// The same format as the current locale writes it, if it depends on the locale.
    fn local(&self) -> Option<&'static Formato> {
        if self.sistema == 0 {
            return None;
        }
        let r = actual().regional;
        crate::regional::integrado_local(self.sistema as u32, r)?;
        Some(&locales(r)[self.sistema as usize])
    }
    /// The code to show for editing: the locale's own for a built-in that depends on it.
    pub fn codigo_local(&self) -> &str {
        match self.sistema {
            0 => &self.codigo,
            id => crate::regional::integrado_local(id as u32, actual().regional).unwrap_or(&self.codigo),
        }
    }

    pub fn es_fecha(&self) -> bool {
        self.s.first().is_some_and(|s| s.p.iter().any(es_fecha))
    }

    /// `@`: lo escrito es siempre texto.
    pub fn es_texto(&self) -> bool {
        self.codigo.trim() == "@"
    }
    pub fn es_porcentaje(&self) -> bool {
        let mut q = false;
        self.codigo.chars().any(|c| {
            q ^= c == '"';
            c == '%' && !q
        })
    }
    pub fn codigo(&self) -> &str {
        &self.codigo
    }
    pub fn es_general(&self) -> bool {
        self.s.len() == 1 && self.s[0].p == [P::General]
    }

    pub fn texto(&self, t: &str) -> Formateado {
        if let Some(f) = self.local() {
            return f.texto(t);
        }
        let s = if self.s.len() >= 4 {
            Some(&self.s[3])
        } else {
            self.s.last().filter(|s| s.p.contains(&P::Texto))
        };
        let Some(s) = s else { return Formateado { texto: t.into(), ..Default::default() } };
        let mut o = Formateado { color: s.color, ..Default::default() };
        for p in &s.p {
            match p {
                P::Lit(l) => o.texto.push_str(l),
                P::Texto => o.texto.push_str(t),
                P::Relleno(c) => o.relleno = Some((o.texto.len(), *c)),
                _ => {}
            }
        }
        o
    }

    pub fn numero(&self, v: f64, f1904: bool) -> Formateado {
        if let Some(f) = self.local() {
            return f.numero(v, f1904);
        }
        // La sección de texto no cuenta para los números.
        let mut n = self.s.len().min(3);
        if n > 1 && n == self.s.len() && self.s[n - 1].p.contains(&P::Texto) {
            n -= 1;
        }
        if n == 0 {
            return Formateado { texto: general(v, 11), ..Default::default() };
        }
        let solo_neg = |c: &Option<(&str, f64)>| matches!(c, Some((op, x)) if *op == "<" && *x <= 0. || matches!(*op, "<=" | "=") && *x < 0.);
        let con = self.s[..n].iter().any(|s| s.cond.is_some());
        let (i, abs) = if con {
            let i = self.s[..n].iter().position(|s| match s.cond {
                Some((op, x)) => match op {
                    "<" => v < x,
                    ">" => v > x,
                    "<=" => v <= x,
                    ">=" => v >= x,
                    "=" => v == x,
                    _ => v != x,
                },
                None => true,
            });
            match i {
                Some(i) => {
                    let tras_pos = i == 1 && self.s[1].cond.is_none() && matches!(self.s[0].cond, Some((">" | ">=", x)) if x == 0.);
                    (i, solo_neg(&self.s[i].cond) || tras_pos)
                }
                None => return Formateado { texto: "########".into(), ..Default::default() },
            }
        } else if v < 0. && n >= 2 {
            (1, true)
        } else if v == 0. && n >= 3 {
            (2, true)
        } else {
            (0, false)
        };
        let s = &self.s[i];
        let mut o = Formateado { color: s.color, ..Default::default() };
        if s.p.iter().any(es_fecha) {
            s.fecha(v, f1904, &mut o, !abs);
        } else if s.p.iter().any(|p| *p == P::Barra) && s.p.iter().any(|p| matches!(p, P::Dig(_))) {
            s.fraccion(v, &mut o, !abs);
        } else {
            s.num(v, &mut o, !abs);
        }
        o
    }
}

/// Espacio del ancho de una cifra, para `?`.
const HUECO: char = '\u{2007}';

impl Seccion {
    fn num(&self, v: f64, o: &mut Formateado, signo: bool) {
        let cv = actual();
        let pct = self.p.iter().filter(|p| **p == P::Pct).count() as i32;
        let mut a = v.abs() * 100f64.powi(pct) / 1000f64.powi(self.escala);
        let punto = self.p.iter().position(|p| *p == P::Punto).unwrap_or(usize::MAX);
        let exp = self.p.iter().position(|p| matches!(p, P::Exp(_))).unwrap_or(usize::MAX);
        let dig = |r: &dyn Fn(usize) -> bool| {
            self.p.iter().enumerate().filter(|(i, p)| matches!(p, P::Dig(_)) && r(*i)).count()
        };
        let ne = dig(&|i| i < punto.min(exp));
        let nd = dig(&|i| i > punto && i < exp);
        let mut e = 0i32;
        if exp != usize::MAX && a != 0. {
            let paso = ne.max(1) as i32;
            e = a.log10().floor() as i32;
            e = e.div_euclid(paso) * paso;
            let m = a / 10f64.powi(e);
            let (x, _) = redondear(m, nd);
            if x.len() > paso as usize {
                e += paso;
            }
            a /= 10f64.powi(e);
        }
        let (ent, dec) = redondear(a, nd);
        let cero = ent.is_empty() && dec.bytes().all(|b| b == b'0');
        let hay_dig = ne + nd > 0;
        if signo && v < 0. && (!cero && hay_dig || self.p.contains(&P::General) || self.p.contains(&P::Texto)) {
            o.texto.push('-');
        }
        let ent = ent.as_bytes();
        let dec = dec.as_bytes();
        let sig = dec.iter().rposition(|b| *b != b'0').map_or(0, |i| i + 1);
        let (mut ie, mut id) = (0, 0);
        let exp_dig = dig(&|i| i > exp);
        let mut exp_hecho = false;
        for (i, p) in self.p.iter().enumerate() {
            match p {
                P::Lit(l) => o.texto.push_str(l),
                P::Dig(c) if i < punto.min(exp) => {
                    let der = ne - ie - 1;
                    let mut pon = |pos: usize, por: char| {
                        if pos < ent.len() {
                            o.texto.push(ent[ent.len() - 1 - pos] as char);
                        } else {
                            match por {
                                '0' => o.texto.push('0'),
                                '?' => o.texto.push(HUECO),
                                _ => return,
                            }
                        }
                        if self.miles && pos > 0 && pos % 3 == 0 && (pos < ent.len() || por == '0') {
                            o.texto.push(cv.miles);
                        }
                    };
                    if ie == 0 {
                        for pos in (ne..ent.len()).rev() {
                            pon(pos, '#');
                        }
                    }
                    pon(der, *c);
                    ie += 1;
                }
                P::Dig(c) if i > punto && i < exp => {
                    if id < sig || *c == '0' {
                        o.texto.push(dec[id] as char);
                    } else if *c == '?' {
                        o.texto.push(HUECO);
                    }
                    id += 1;
                }
                P::Dig(_) => {
                    if !exp_hecho {
                        exp_hecho = true;
                        o.texto.push_str(&format!("{:0w$}", e.abs(), w = exp_dig));
                    }
                }
                P::Punto => {
                    if ne == 0 && !ent.is_empty() {
                        o.texto.push_str(&String::from_utf8_lossy(ent));
                    }
                    o.texto.push(cv.decimal)
                }
                P::Pct => o.texto.push('%'),
                P::Exp(mas) => {
                    o.texto.push('E');
                    if e < 0 {
                        o.texto.push('-');
                    } else if *mas {
                        o.texto.push('+');
                    }
                }
                P::Barra => o.texto.push('/'),
                P::Texto | P::General => o.texto.push_str(&general(v.abs(), 11)),
                P::Relleno(c) => o.relleno = Some((o.texto.len(), *c)),
                _ => {}
            }
        }
    }

    fn fraccion(&self, v: f64, o: &mut Formateado, signo: bool) {
        let b = self.p.iter().position(|p| *p == P::Barra).unwrap_or(0);
        let mut grupos = 0;
        let mut dentro = false;
        for p in &self.p[..b] {
            let d = matches!(p, P::Dig(_));
            if d && !dentro {
                grupos += 1;
            }
            dentro = d;
        }
        let nd = self.p[b..].iter().filter(|p| matches!(p, P::Dig(_))).count();
        // Denominador fijo, y dónde empieza lo que va detrás de la fracción.
        let mut fijo = None;
        let mut tras = self.p.iter().rposition(|p| matches!(p, P::Dig(_))).map_or(b, |i| i.max(b)) + 1;
        let mut resto = "";
        if nd == 0 {
            if let Some((i, P::Lit(l))) = self.p.iter().enumerate().skip(b + 1).find(|(_, p)| matches!(p, P::Lit(l) if !l.trim().is_empty())) {
                let t = l.trim_start();
                let k = t.bytes().take_while(u8::is_ascii_digit).count();
                fijo = t[..k].parse::<u64>().ok();
                (tras, resto) = (i + 1, &t[k..]);
            }
        }
        let a = v.abs();
        let con_ent = grupos > 1;
        let mut ent = if con_ent { a.floor() } else { 0. };
        let f = a - ent;
        let (mut num, den) = match fijo.filter(|d| *d > 0) {
            Some(d) => ((f * d as f64).round(), d),
            None => {
                let max = 10u64.pow(nd.clamp(1, 4) as u32) - 1;
                let mut mejor = (f.round(), 1, (f - f.round()).abs());
                for d in 2..=max {
                    let n = (f * d as f64).round();
                    let err = (f - n / d as f64).abs();
                    if err < mejor.2 - 1e-12 {
                        mejor = (n, d, err);
                    }
                }
                (mejor.0, mejor.1)
            }
        };
        if con_ent && num == den as f64 {
            ent += 1.;
            num = 0.;
        }
        if signo && v < 0. && (ent > 0. || num > 0.) {
            o.texto.push('-');
        }
        for p in self.p.iter().take_while(|p| !matches!(p, P::Dig(_) | P::Barra)) {
            if let P::Lit(l) = p {
                o.texto.push_str(l);
            }
        }
        if con_ent && num == 0. {
            o.texto.push_str(&format!("{ent:.0}"));
        } else if con_ent && ent > 0. {
            o.texto.push_str(&format!("{ent:.0} {num:.0}/{den}"));
        } else {
            o.texto.push_str(&format!("{num:.0}/{den}"));
        }
        o.texto.push_str(resto);
        for p in self.p.iter().skip(tras) {
            match p {
                P::Lit(l) => o.texto.push_str(l),
                P::Relleno(c) => o.relleno = Some((o.texto.len(), *c)),
                _ => {}
            }
        }
    }

    fn fecha(&self, v: f64, f1904: bool, o: &mut Formateado, signo: bool) {
        let total = self.p.iter().any(|p| matches!(p, P::TotH(_) | P::TotM(_) | P::TotS(_)));
        if !(0. ..2958466.).contains(&v) && !total || v.abs() > 1e9 {
            o.texto = "########".into();
            return;
        }
        if signo && v < 0. {
            o.texto.push('-');
        }
        let sub = self.p.iter().find_map(|p| if let P::SubSeg(n) = p { Some((*n).min(3)) } else { None });
        let unidad = 10i64.pow(3 - sub.unwrap_or(0) as u32);
        let mut ms = (v.abs() * 86_400_000.).round() as i64;
        if self.p.iter().any(|p| matches!(p, P::Seg(_) | P::TotS(_))) {
            ms = (ms + unidad / 2) / unidad * unidad;
        } else {
            ms = (ms + 500) / 1000 * 1000;
        }
        let dia = ms / 86_400_000;
        let seg = ms / 1000;
        let (h, mi, s) = (seg / 3600 % 24, seg / 60 % 60, seg % 60);
        let (a, me, d, sem) = fecha(dia, f1904);
        let ap = self.p.contains(&P::AmPm);
        let w = |o: &mut Formateado, x: i64, n: usize| o.texto.push_str(&format!("{x:0n$}"));
        let cv: &Convenciones = match self.lengua {
            1 => &crate::regional::ES_ES,
            2 => &crate::regional::EN_US,
            _ => actual(),
        };
        let (meses, dias) = (&cv.meses, &cv.dias);
        let corto = |s: &str| s.chars().take(3).collect::<String>();
        for p in &self.p {
            match p {
                P::Lit(l) => o.texto.push_str(l),
                P::Anio(n) if *n <= 2 => w(o, a % 100, 2),
                P::Anio(_) => w(o, a, 4),
                P::Mes(n) => match n {
                    1 | 2 => w(o, me as i64, *n),
                    3 => o.texto.push_str(&corto(meses[me as usize - 1])),
                    5 => o.texto.push_str(&meses[me as usize - 1][..1].to_uppercase()),
                    _ => o.texto.push_str(meses[me as usize - 1]),
                },
                P::Dia(n) => match n {
                    1 | 2 => w(o, d as i64, *n),
                    3 => o.texto.push_str(&corto(dias[sem])),
                    _ => o.texto.push_str(dias[sem]),
                },
                P::Hora(n) => w(o, if ap { (h + 11) % 12 + 1 } else { h }, (*n).min(2)),
                P::Min(n) => w(o, mi, (*n).min(2)),
                P::Seg(n) => w(o, s, (*n).min(2)),
                P::SubSeg(n) => {
                    let f = format!("{:03}", ms % 1000);
                    o.texto.push(actual().decimal);
                    o.texto.push_str(&f[..(*n).min(3)]);
                }
                P::TotH(n) => w(o, seg / 3600, (*n).min(9)),
                P::TotM(n) => w(o, seg / 60, (*n).min(9)),
                P::TotS(n) => w(o, seg, (*n).min(9)),
                P::AmPm => o.texto.push_str(if h < 12 { "AM" } else { "PM" }),
                P::Barra => o.texto.push('/'),
                P::Punto => o.texto.push('.'),
                P::Dig(c) => o.texto.push(if *c == '0' { '0' } else { ' ' }),
                P::Relleno(c) => o.relleno = Some((o.texto.len(), *c)),
                _ => {}
            }
        }
    }
}

/// The locale-dependent built-ins of one locale, parsed once.
fn locales(r: crate::regional::Regional) -> &'static [Formato] {
    use std::sync::OnceLock;
    static T: [OnceLock<Vec<Formato>>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    T[r as usize].get_or_init(|| (0..50).map(|id| Formato::analizar(crate::regional::integrado_local(id, r).unwrap_or("General"))).collect())
}

pub fn formatear(v: f64, codigo: &str, f1904: bool) -> Formateado {
    Formato::analizar(codigo).numero(v, f1904)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn t(v: f64, c: &str) -> String {
        formatear(v, c, false).texto.replace(HUECO, " ")
    }
    #[test]
    fn numeros() {
        assert_eq!(t(1234.5, "#,##0.00"), "1.234,50");
        assert_eq!(t(0.256, "0%"), "26%");
        assert_eq!(t(1234567., "#,##0"), "1.234.567");
        assert_eq!(t(-1234567.891, "#,##0.0"), "-1.234.567,9");
        assert_eq!(t(1.005, "0.00"), "1,01");
        assert_eq!(t(999.995, "0.00"), "1000,00");
        assert_eq!(t(5., "000"), "005");
        assert_eq!(t(0., "#"), "");
        assert_eq!(t(0.5, "#.##"), ",5");
        assert_eq!(t(12345., "0,"), "12");
        assert_eq!(t(12345678., "0.0,,\"M\""), "12,3M");
        assert_eq!(t(5., "0,000"), "0.005");
        assert_eq!(t(42.1, "#,##0.00 [$€-C0A]"), "42,10 €");
        assert_eq!(t(123456789., "000-000-000"), "123-456-789");
        assert_eq!(t(-0.001, "0.00"), "0,00");
    }
    #[test]
    fn secciones() {
        let f = formatear(-5., "0;[Red](0)", false);
        assert_eq!((f.texto.as_str(), f.color), ("(5)", Some(0xFF0000)));
        assert_eq!(t(0., "0;-0;\"cero\""), "cero");
        assert_eq!(t(150., "[>100]\"alto\";\"bajo\""), "alto");
        assert_eq!(t(50., "[>100]\"alto\";\"bajo\""), "bajo");
        assert_eq!(Formato::analizar("0;0;0;\"<\"@\">\"").texto("a").texto, "<a>");
        let c = formatear(3., integrado(44).unwrap(), false);
        assert_eq!((c.texto.as_str(), c.relleno), (" 3,00 € ", Some((1, ' '))));
    }
    #[test]
    fn signos() {
        assert_eq!(t(-1234.56, "#,##0.00 \"€\";@"), "-1.234,56 €");
        assert_eq!(t(-5., "0.00;@"), "-5,00");
        assert_eq!(t(-5., "@"), "-5");
        assert_eq!(t(-5., "0;(0);0;@"), "(5)");
        assert_eq!(t(0., "0.0;-0.0;@"), "0,0");
        assert_eq!(t(-0.0625, "[h]:mm;-[h]:mm"), "-1:30");
        assert_eq!(t(-0.0625, "[h]:mm"), "-1:30");
        assert_eq!(t(-0.06, "[<0]-0.00;0.00"), "-0,06");
        assert_eq!(t(-5., "[>=1000]0,\"K\";0"), "-5");
        assert_eq!(t(-5., "[>=0]0;(0)"), "(5)");
        assert_eq!(Formato::analizar("0.00;@").texto("a").texto, "a");
        assert_eq!(t(1.25, "# ?/?\" kg\""), "1 1/4 kg");
        assert_eq!(t(-0.5, "\"x \"# ?/8"), "-x 4/8");
        assert_eq!(general(0.123456789012, 15), "0,123456789012");
        assert_eq!(general(0.1 + 0.2, 15), "0,3");
        assert_eq!(general(1234567.891, 15), "1234567,891");
        assert_eq!(general(123456789012345678., 15), "1,23456789012346E+17");
    }
    #[test]
    fn fechas() {
        assert_eq!(t(45000., "dd/mm/yyyy"), "15/03/2023");
        assert_eq!(t(60., "dd/mm/yyyy"), "29/02/1900");
        assert_eq!(t(1., "dd/mm/yyyy"), "01/01/1900");
        assert_eq!(t(61., "dd/mm/yyyy"), "01/03/1900");
        assert_eq!(formatear(0., "dd/mm/yyyy", true).texto, "01/01/1904");
        assert_eq!(t(45000., "dddd d \"de\" mmmm"), "miércoles 15 de marzo");
        assert_eq!(t(45000., "[$-409]ddd mmm"), "Wed Mar");
        assert_eq!(t(45000.5, "dd/mm/yy h:mm"), "15/03/23 12:00");
        assert_eq!(t(0.75, "h:mm AM/PM"), "6:00 PM");
        assert_eq!(t(1.5, "[h]:mm:ss"), "36:00:00");
        assert_eq!(t(0.999999999, "h:mm:ss"), "0:00:00");
        assert_eq!(t(0.0000144, "mm:ss.0"), "00:01,2");
        assert_eq!(t(-1., "dd/mm/yyyy"), "########");
    }
    #[test]
    fn fracciones_y_cientifico() {
        assert_eq!(t(0.5, "# ?/?"), "1/2");
        assert_eq!(t(2.25, "# ?/?"), "2 1/4");
        assert_eq!(t(3., "# ?/?"), "3");
        assert_eq!(t(12345., "0.00E+00"), "1,23E+04");
        assert_eq!(t(0.00012, "0.0E+0"), "1,2E-4");
        assert_eq!(t(9.999, "0.00E+00"), "1,00E+01");
        assert_eq!(t(12345., "##0.0E+0"), "12,3E+3");
    }
    #[test]
    fn segun_la_configuracion_regional() {
        use crate::regional::{con, Regional::*};
        con(EnUs, || {
            assert_eq!(t(1234.5, "#,##0.00"), "1,234.50");
            assert_eq!(t(-1234567.891, "#,##0.0"), "-1,234,567.9");
            assert_eq!(t(0.256, "0.0%"), "25.6%");
            assert_eq!((t(1.1, "General"), general(1234567.891, 15), t(12345., "0.00E+00")), ("1.1".into(), "1234567.891".into(), "1.23E+04".into()));
            assert_eq!(t(45000., "dddd d mmmm"), "Wednesday 15 March");
            // A tag fixes the names; the separators follow the locale, as in Excel.
            assert_eq!(t(45000., "[$-C0A]mmmm"), "marzo");
            assert_eq!(t(0.0000144, "mm:ss.0"), "00:01.2");
            // Built-ins that depend on the locale: short date and currency.
            let (fecha, moneda) = (Formato::integrado(14), Formato::integrado(7));
            assert_eq!((fecha.numero(46387., false).texto, moneda.numero(-1200.5, false).texto), ("12/31/2026".into(), "($1,200.50)".into()));
            assert_eq!(fecha.codigo_local(), "m/d/yyyy");
            // A code written in the file is not a built-in: kept as it is.
            assert_eq!(t(46387., "dd/mm/yyyy"), "31/12/2026");
        });
        con(EnGb, || assert_eq!((Formato::integrado(14).numero(46387., false).texto, Formato::integrado(8).numero(3., false).texto), ("31/12/2026".into(), "£3.00".into())));
        let fecha = Formato::integrado(14);
        assert_eq!((fecha.numero(46387., false).texto, fecha.codigo_local(), fecha.codigo()), ("31/12/2026".into(), "dd/mm/yyyy", "dd/mm/yyyy"));
        assert_eq!(Formato::integrado(4).numero(1234.5, false).texto, "1.234,50");
    }
    #[test]
    fn general_y_raros() {
        assert_eq!(t(1.1, "General"), "1,1");
        assert_eq!(t(-3., "General"), "-3");
        assert_eq!(t(0.1 + 0.2, "General"), "0,3");
        assert_eq!(t(123456789012., "General"), "1,23457E+11");
        assert_eq!(t(1. / 3., "General"), "0,333333333");
        assert!(Formato::analizar("xyz").desconocido);
        for c in ["", "[", "\"", "\\", "*", "_", ";;;", "[$", "[h", "E+", "/", "0/0", "?/", "[<]0", ".", ",", "0E+", "#.#E+#"] {
            for v in [0., -1.5, 1e300, -1e300, 1e-300, f64::NAN, f64::INFINITY] {
                let f = Formato::analizar(c);
                f.numero(v, false);
                f.texto("ñ");
            }
        }
    }
}
