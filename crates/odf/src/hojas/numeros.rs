//! Formatos de número: estilos de datos de ODF (`number:*-style`) ↔ códigos de Excel.
use ooxml::arbol::escapar;
use ooxml::xml::Nodo;
use std::collections::HashMap;

/// Idiomas más comunes: (idioma, país, LCID de Windows).
const LOCALES: &[(&str, &str, u32)] = &[
    ("es", "ES", 0x0C0A),
    ("es", "MX", 0x080A),
    ("es", "AR", 0x2C0A),
    ("es", "CO", 0x240A),
    ("es", "CL", 0x340A),
    ("es", "US", 0x540A),
    ("ca", "ES", 0x0403),
    ("gl", "ES", 0x0456),
    ("eu", "ES", 0x042D),
    ("en", "US", 0x0409),
    ("en", "GB", 0x0809),
    ("de", "DE", 0x0407),
    ("fr", "FR", 0x040C),
    ("it", "IT", 0x0410),
    ("pt", "PT", 0x0816),
    ("pt", "BR", 0x0416),
    ("ja", "JP", 0x0411),
    ("zh", "CN", 0x0804),
];

/// Código de Excel para un estilo de datos de ODF; `None` si es el general.
pub fn a_excel(nombre: &str, estilos: &HashMap<String, Nodo>) -> Option<String> {
    let n = estilos.get(nombre)?;
    let mapas: Vec<(String, String)> = n
        .todos("map")
        .filter_map(|m| Some((m.atr("condition")?.replace(' ', ""), m.atr("apply-style-name")?.to_string())))
        .take(3)
        .collect();
    let propia = seccion(n);
    if mapas.is_empty() {
        return propia.filter(|c| c != "General");
    }
    let otra = |k: &str| estilos.get(k).and_then(seccion).unwrap_or_else(|| "General".into());
    let cond = |c: &str| c.strip_prefix("value()").map(String::from);
    let propia = propia.unwrap_or_else(|| "General".into());
    let cs: Vec<String> = mapas.iter().filter_map(|m| cond(&m.0)).collect();
    if cs.len() != mapas.len() {
        return Some(propia);
    }
    let codigo = match cs.iter().map(|s| s.as_str()).collect::<Vec<_>>()[..] {
        // Lo que escribe Calc para «positivo;negativo» y «positivo;negativo;cero».
        [">=0"] | [">0"] => format!("{};{}", otra(&mapas[0].1), propia),
        [">0", "<0"] => format!("{};{};{}", otra(&mapas[0].1), otra(&mapas[1].1), propia),
        _ => {
            let mut v: Vec<String> = mapas.iter().zip(&cs).take(2).map(|(m, c)| format!("[{c}]{}", otra(&m.1))).collect();
            v.push(propia);
            v.join(";")
        }
    };
    Some(codigo)
}

fn color_excel(c: &str) -> Option<&'static str> {
    let c = ooxml::tema::hex(c)?;
    let (r, g, b) = ((c >> 16) as i32, (c >> 8 & 255) as i32, (c & 255) as i32);
    let colores = [
        ("Black", 0, 0, 0),
        ("White", 255, 255, 255),
        ("Red", 255, 0, 0),
        ("Green", 0, 255, 0),
        ("Blue", 0, 0, 255),
        ("Yellow", 255, 255, 0),
        ("Magenta", 255, 0, 255),
        ("Cyan", 0, 255, 255),
    ];
    colores.iter().min_by_key(|x| (x.1 - r).pow(2) + (x.2 - g).pow(2) + (x.3 - b).pow(2)).map(|x| x.0)
}

/// Texto literal en un código de Excel.
fn literal(t: &str, o: &mut String, pct: bool, fecha: bool) {
    for ch in t.chars() {
        match ch {
            '%' if pct => o.push('%'),
            '/' if fecha => o.push('/'),
            ' ' | '-' | '(' | ')' | ':' | '+' | '$' | '€' | '£' | '¥' => o.push(ch),
            '"' => o.push_str("\\\""),
            _ => {
                o.push('"');
                o.push(ch);
                o.push('"');
            }
        }
    }
    // Comillas seguidas: "a""b" se lee como dos trozos; se juntan.
    let junto = o.replace("\"\"", "");
    *o = junto;
}

fn entero(min: usize, grupos: bool) -> String {
    if !grupos {
        return if min == 0 { "#".into() } else { "0".repeat(min) };
    }
    let mut s = "#".repeat(4usize.saturating_sub(min)) + &"0".repeat(min);
    let k = s.len() - 3;
    s.insert(k, ',');
    s
}

fn seccion(n: &Nodo) -> Option<String> {
    let tipo = &*n.nombre;
    if tipo == "boolean-style" {
        return Some("General".into());
    }
    let mut o = String::new();
    if let Some(c) = n.hijo("text-properties").and_then(|t| t.atr("color")).and_then(color_excel) {
        o.push_str(&format!("[{c}]"));
    }
    let pct = tipo == "percentage-style";
    let fecha = tipo == "date-style" || tipo == "time-style";
    let sin_tope = n.atr("truncate-on-overflow") == Some("false");
    let mut horas_vistas = false;
    let mut algo = false;
    for h in &n.hijos {
        let num = |k: &str| h.num::<usize>(k);
        let largo = h.atr("style") == Some("long");
        match &*h.nombre {
            "number" => {
                let d = num("decimal-places").unwrap_or(0).min(30);
                let m = num("min-decimal-places").unwrap_or(d).min(d);
                let mut e = entero(num("min-integer-digits").unwrap_or(1).min(30), h.atr("grouping") == Some("true"));
                // Texto metido entre las cifras (`number:embedded-text`).
                let mut incrustado: Vec<(usize, String)> =
                    h.todos("embedded-text").filter_map(|t| Some((t.num::<usize>("position")?, t.texto.clone()))).collect();
                incrustado.sort_by_key(|x| std::cmp::Reverse(x.0));
                for (p, t) in incrustado {
                    let cifras = e.chars().filter(|c| matches!(c, '0' | '#')).count();
                    if p <= cifras {
                        // Posición contando cifras desde la derecha.
                        let mut vistas = 0;
                        let mut corte = 0;
                        for (i, c) in e.char_indices().rev() {
                            if matches!(c, '0' | '#') {
                                vistas += 1;
                            }
                            if vistas == p {
                                corte = i;
                                break;
                            }
                        }
                        let mut l = String::new();
                        literal(&t, &mut l, false, false);
                        e.insert_str(corte, &l);
                    }
                }
                o.push_str(&e);
                if d > 0 {
                    o.push('.');
                    o.push_str(&"0".repeat(m));
                    o.push_str(&"#".repeat(d - m));
                }
                match h.num::<f64>("display-factor") {
                    Some(f) if (f - 1000.).abs() < 0.5 => o.push(','),
                    Some(f) if (f - 1e6).abs() < 0.5 => o.push_str(",,"),
                    _ => {}
                }
                algo = true;
            }
            "scientific-number" => {
                let d = num("decimal-places").unwrap_or(0).min(30);
                o.push_str(&"0".repeat(num("min-integer-digits").unwrap_or(1).clamp(1, 30)));
                if d > 0 {
                    o.push('.');
                    o.push_str(&"0".repeat(d));
                }
                o.push_str("E+");
                o.push_str(&"0".repeat(num("min-exponent-digits").unwrap_or(2).clamp(1, 5)));
                algo = true;
            }
            "fraction" => {
                if let Some(e) = num("min-integer-digits") {
                    o.push_str(if e == 0 { "#" } else { "0" });
                    o.push(' ');
                }
                o.push_str(&"?".repeat(num("min-numerator-digits").unwrap_or(1).clamp(1, 5)));
                o.push('/');
                match num("denominator-value") {
                    Some(v) if v > 0 => o.push_str(&v.to_string()),
                    _ => o.push_str(&"?".repeat(num("min-denominator-digits").unwrap_or(1).clamp(1, 5))),
                }
                algo = true;
            }
            "text" => literal(&h.texto, &mut o, pct, fecha),
            "currency-symbol" => {
                let s = h.texto.trim();
                let lcid = LOCALES
                    .iter()
                    .find(|l| Some(l.0) == h.atr("language") && Some(l.1) == h.atr("country"))
                    .map(|l| format!("-{:X}", l.2))
                    .unwrap_or_default();
                if s.is_empty() && lcid.is_empty() {
                    continue;
                }
                o.push_str(&format!("[${}{lcid}]", s.replace(']', "")));
            }
            "text-content" => {
                o.push('@');
                algo = true;
            }
            "fill-character" => {
                if let Some(c) = h.texto.chars().next() {
                    o.push('*');
                    o.push(c);
                }
            }
            "day" => o.push_str(if largo { "dd" } else { "d" }),
            "month" => o.push_str(match (h.atr("textual") == Some("true"), largo) {
                (true, true) => "mmmm",
                (true, false) => "mmm",
                (false, true) => "mm",
                (false, false) => "m",
            }),
            "year" => o.push_str(if largo { "yyyy" } else { "yy" }),
            "day-of-week" => o.push_str(if largo { "dddd" } else { "ddd" }),
            "hours" => {
                let t = if largo { "hh" } else { "h" };
                if sin_tope && !horas_vistas {
                    o.push_str(&format!("[{t}]"));
                } else {
                    o.push_str(t);
                }
                horas_vistas = true;
            }
            "minutes" => {
                let t = if largo { "mm" } else { "m" };
                if sin_tope && !horas_vistas {
                    o.push_str(&format!("[{t}]"));
                    horas_vistas = true;
                } else {
                    o.push_str(t);
                }
            }
            "seconds" => {
                o.push_str(if largo { "ss" } else { "s" });
                let d = num("decimal-places").unwrap_or(0).min(3);
                if d > 0 {
                    o.push('.');
                    o.push_str(&"0".repeat(d));
                }
            }
            "am-pm" => o.push_str("AM/PM"),
            _ => {}
        }
        if fecha {
            algo = true;
        }
    }
    if !algo {
        // Solo texto, o vacío: Excel necesita algo que enseñar.
        if o.is_empty() {
            return None;
        }
        if tipo == "number-style" || tipo == "currency-style" {
            o.push_str("General");
        }
    }
    Some(o)
}

/// Lo que se sabe de un código de Excel para elegir el tipo de valor en ODF.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Clase {
    Numero,
    Porcentaje,
    Moneda,
    Fecha,
    Hora,
    Texto,
}

/// Un trozo de una sección de un código de Excel.
#[derive(Clone, Debug, PartialEq)]
enum Pieza {
    Lit(String),
    Cifras { ent: usize, grupos: bool, dec: usize, min_dec: usize, factor: u32 },
    Cientifico { ent: usize, dec: usize, exp: usize },
    Fraccion { ent: Option<usize>, num: usize, den: Result<u32, usize> },
    Moneda(String, Option<u32>),
    Fecha(&'static str, bool),
    Segundos(usize),
    AmPm,
    Arroba,
    Relleno(char),
}

struct Seccion {
    color: Option<&'static str>,
    cond: Option<String>,
    piezas: Vec<Pieza>,
    pct: bool,
    horas_sin_tope: bool,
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

fn leer_seccion(s: &str) -> Seccion {
    let mut x = Seccion { color: None, cond: None, piezas: vec![], pct: false, horas_sin_tope: false };
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut lit = String::new();
    let fin_lit = |lit: &mut String, p: &mut Vec<Pieza>| {
        if !lit.is_empty() {
            p.push(Pieza::Lit(std::mem::take(lit)));
        }
    };
    // Para distinguir minutos de meses.
    let mut tras_hora = false;
    while i < c.len() {
        let ch = c[i];
        match ch {
            '"' => {
                let mut j = i + 1;
                while j < c.len() && c[j] != '"' {
                    lit.push(c[j]);
                    j += 1;
                }
                i = j + 1;
                continue;
            }
            '\\' => {
                if let Some(n) = c.get(i + 1) {
                    lit.push(*n);
                }
                i += 2;
                continue;
            }
            '_' => {
                lit.push(' ');
                i += 2;
                continue;
            }
            '*' => {
                fin_lit(&mut lit, &mut x.piezas);
                if let Some(n) = c.get(i + 1) {
                    x.piezas.push(Pieza::Relleno(*n));
                }
                i += 2;
                continue;
            }
            '[' => {
                let j = c[i..].iter().position(|&k| k == ']').map_or(c.len(), |p| i + p);
                let dentro: String = c[i + 1..j.min(c.len())].iter().collect();
                let l = dentro.to_ascii_lowercase();
                if let Some(m) = dentro.strip_prefix('$') {
                    let (sim, loc) = m.split_once('-').unwrap_or((m, ""));
                    let lcid = u32::from_str_radix(loc.trim(), 16).ok().map(|v| v & 0xFFFF);
                    if !sim.is_empty() {
                        fin_lit(&mut lit, &mut x.piezas);
                        x.piezas.push(Pieza::Moneda(sim.into(), lcid));
                    }
                } else if matches!(l.as_str(), "h" | "hh" | "m" | "mm" | "s" | "ss") {
                    fin_lit(&mut lit, &mut x.piezas);
                    x.horas_sin_tope = true;
                    let t = match &l[..1] {
                        "h" => ("hh", "h"),
                        "m" => ("mm", "m"),
                        _ => ("ss", "s"),
                    };
                    if t.0 == "ss" {
                        x.piezas.push(Pieza::Segundos(0));
                    } else {
                        x.piezas.push(Pieza::Fecha(if l.len() > 1 { t.0 } else { t.1 }, true));
                    }
                    tras_hora = true;
                } else if l.starts_with(['<', '>', '=']) {
                    x.cond = Some(dentro.clone());
                } else if let Some(k) = ["black", "white", "red", "green", "blue", "yellow", "magenta", "cyan"].iter().position(|k| *k == l) {
                    x.color = Some(["Black", "White", "Red", "Green", "Blue", "Yellow", "Magenta", "Cyan"][k]);
                } else if let Some(n) = l.strip_prefix("color") {
                    x.color = match n.trim() {
                        "3" => Some("Red"),
                        "5" => Some("Blue"),
                        "10" => Some("Green"),
                        _ => Some("Black"),
                    };
                }
                i = j + 1;
                continue;
            }
            '@' => {
                fin_lit(&mut lit, &mut x.piezas);
                x.piezas.push(Pieza::Arroba);
            }
            '%' => {
                x.pct = true;
                lit.push('%');
            }
            '0' | '#' | '?' | '.' | ',' => {
                // Un bloque de cifras: entero, decimales, exponente o fracción.
                let ini = i;
                let mut j = i;
                while j < c.len() && matches!(c[j], '0' | '#' | '?' | '.' | ',' | '/' | 'E' | 'e' | '+' | '-' | ' ' | '1'..='9') {
                    if matches!(c[j], 'E' | 'e') && !matches!(c.get(j + 1), Some('+' | '-')) {
                        break;
                    }
                    if matches!(c[j], '+' | '-') && !matches!(c.get(j.wrapping_sub(1)), Some('E' | 'e')) {
                        break;
                    }
                    if c[j] == ' ' && !(c[j + 1..].iter().take_while(|k| matches!(k, '#' | '0' | '?' | '1'..='9')).count() > 0 && c[j + 1..].contains(&'/')) {
                        break;
                    }
                    j += 1;
                }
                if c[ini..j].iter().all(|k| matches!(k, '.' | ',')) {
                    lit.extend(&c[ini..j]);
                    i = j;
                    continue;
                }
                fin_lit(&mut lit, &mut x.piezas);
                let b: String = c[ini..j].iter().collect();
                x.piezas.push(bloque(&b));
                i = j;
                continue;
            }
            _ => {
                let l = ch.to_ascii_lowercase();
                if matches!(l, 'y' | 'd' | 'h' | 's' | 'm' | 'e' | 'b' | 'g') || (l == 'a' && (c[i..].starts_with(&['A', 'M']) || c[i..].starts_with(&['a', 'm']) || c[i..].starts_with(&['A', '/']) || c[i..].starts_with(&['a', '/']))) {
                    let rep = c[i..].iter().take_while(|k| k.to_ascii_lowercase() == l).count();
                    if l == 'g' && c[i..].iter().collect::<String>().to_ascii_lowercase().starts_with("general") {
                        fin_lit(&mut lit, &mut x.piezas);
                        x.piezas.push(Pieza::Cifras { ent: 1, grupos: false, dec: 0, min_dec: 0, factor: 0 });
                        i += 7;
                        continue;
                    }
                    if l == 'a' {
                        fin_lit(&mut lit, &mut x.piezas);
                        x.piezas.push(Pieza::AmPm);
                        let s: String = c[i..].iter().take(5).collect();
                        i += if s.to_ascii_uppercase() == "AM/PM" { 5 } else { 3 };
                        continue;
                    }
                    if matches!(l, 'b' | 'g') {
                        lit.push(ch);
                        i += 1;
                        continue;
                    }
                    fin_lit(&mut lit, &mut x.piezas);
                    let p = match l {
                        'y' | 'e' => Pieza::Fecha(if rep > 2 { "yyyy" } else { "yy" }, false),
                        'd' => Pieza::Fecha(["d", "dd", "ddd", "dddd"][rep.clamp(1, 4) - 1], false),
                        'h' => {
                            tras_hora = true;
                            Pieza::Fecha(if rep > 1 { "hh" } else { "h" }, false)
                        }
                        's' => {
                            // Décimas: `ss.00`.
                            let mut d = 0;
                            if c.get(i + rep) == Some(&'.') {
                                d = c[i + rep + 1..].iter().take_while(|k| **k == '0').count();
                            }
                            x.piezas.push(Pieza::Segundos(d));
                            i += rep + if d > 0 { d + 1 } else { 0 };
                            continue;
                        }
                        _ => {
                            if tras_hora || c[i + rep..].iter().find(|k| k.is_ascii_alphabetic()).is_some_and(|k| k.eq_ignore_ascii_case(&'s')) {
                                Pieza::Fecha(if rep > 1 { "min2" } else { "min1" }, false)
                            } else {
                                Pieza::Fecha(["m", "mm", "mmm", "mmmm", "mmmmm"][rep.clamp(1, 5) - 1], false)
                            }
                        }
                    };
                    if !matches!(l, 'h' | 'm') {
                        tras_hora = false;
                    }
                    x.piezas.push(p);
                    i += rep;
                    continue;
                }
                lit.push(ch);
            }
        }
        i += 1;
    }
    fin_lit(&mut lit, &mut x.piezas);
    x
}

fn bloque(b: &str) -> Pieza {
    let cuenta = |s: &str| s.chars().filter(|k| matches!(k, '0' | '#' | '?')).count();
    let ceros = |s: &str| s.chars().filter(|k| *k == '0').count();
    if let Some(p) = b.find(['E', 'e']) {
        let (m, e) = (&b[..p], &b[p + 2..]);
        let (ent, dec) = m.split_once('.').unwrap_or((m, ""));
        return Pieza::Cientifico { ent: ceros(ent).max(1), dec: cuenta(dec), exp: cuenta(e).max(1) };
    }
    if let Some((izq, den)) = b.split_once('/') {
        let (ent, num) = match izq.trim().rsplit_once(' ') {
            Some((e, n)) => (Some(ceros(e)), n),
            None => (None, izq.trim()),
        };
        let den = den.trim();
        let den = match den.parse::<u32>() {
            Ok(v) if v > 0 => Ok(v),
            _ => Err(cuenta(den).max(1)),
        };
        return Pieza::Fraccion { ent, num: cuenta(num).max(1), den };
    }
    let factor = b.len() - b.trim_end_matches(',').len();
    let b = b.trim_end_matches(',');
    let (ent, dec) = b.split_once('.').unwrap_or((b, ""));
    Pieza::Cifras { ent: ceros(ent), grupos: ent.contains(','), dec: cuenta(dec), min_dec: ceros(dec), factor: factor as u32 }
}

impl Seccion {
    fn clase(&self) -> Clase {
        let mut fecha = false;
        let mut hora = false;
        for p in &self.piezas {
            match p {
                Pieza::Fecha(t, _) => {
                    if t.starts_with('h') || t.starts_with("min") {
                        hora = true;
                    } else {
                        fecha = true;
                    }
                }
                Pieza::Segundos(_) | Pieza::AmPm => hora = true,
                Pieza::Arroba => return Clase::Texto,
                Pieza::Moneda(..) => return Clase::Moneda,
                _ => {}
            }
        }
        if fecha {
            Clase::Fecha
        } else if hora {
            Clase::Hora
        } else if self.pct {
            Clase::Porcentaje
        } else if self.piezas.iter().any(|p| matches!(p, Pieza::Lit(l) if l.contains(['€', '$', '£', '¥']))) {
            Clase::Moneda
        } else {
            Clase::Numero
        }
    }
}

/// Clase de valor de un código de Excel (para elegir el `office:value-type`).
pub fn clase(codigo: &str) -> Clase {
    let s = partir(codigo);
    leer_seccion(s.first().map_or("", |s| s.as_str())).clase()
}

/// Estilo de datos de ODF para un código de Excel: el XML de uno o varios elementos, el principal
/// con `nombre`. `None` si es el general.
pub fn a_odf(nombre: &str, codigo: &str) -> Option<String> {
    let codigo = codigo.trim();
    if codigo.is_empty() || codigo.eq_ignore_ascii_case("general") {
        return None;
    }
    let mut secs: Vec<Seccion> = partir(codigo).iter().map(|s| leer_seccion(s)).collect();
    // La cuarta sección es para el texto: ODF no la tiene.
    secs.truncate(3);
    let explicitas = secs.iter().any(|s| s.cond.is_some());
    let mut o = String::new();
    let n = secs.len();
    if n == 1 {
        escribir_estilo(&mut o, nombre, &secs[0], &[]);
        return Some(o);
    }
    // Las primeras secciones van aparte, y la última es la principal y las enlaza.
    let mut mapas = vec![];
    for (k, s) in secs[..n - 1].iter().enumerate() {
        let sub = format!("{nombre}P{k}");
        let cond = match (&s.cond, k, n, explicitas) {
            (Some(c), ..) => format!("value(){c}"),
            (None, 0, 2, _) => "value()>=0".into(),
            (None, 0, _, _) => "value()>0".into(),
            (None, 1, _, _) => "value()<0".into(),
            _ => continue,
        };
        // Excel enseña el valor absoluto en la sección de los negativos.
        escribir_estilo(&mut o, &sub, s, &[]);
        mapas.push((cond, sub));
    }
    let ultimo = &secs[n - 1];
    escribir_estilo(&mut o, nombre, ultimo, &mapas);
    Some(o)
}

fn idioma(lcid: u32) -> Option<(&'static str, &'static str)> {
    LOCALES.iter().find(|l| l.2 == lcid).map(|l| (l.0, l.1))
}

fn escribir_estilo(o: &mut String, nombre: &str, s: &Seccion, mapas: &[(String, String)]) {
    let clase = s.clase();
    let tag = match clase {
        Clase::Fecha => "date-style",
        Clase::Hora => "time-style",
        Clase::Porcentaje => "percentage-style",
        Clase::Moneda => "currency-style",
        Clase::Texto => "text-style",
        Clase::Numero => "number-style",
    };
    o.push_str(&format!("<number:{tag} style:name=\"{}\"", escapar(nombre)));
    if s.horas_sin_tope {
        o.push_str(" number:truncate-on-overflow=\"false\"");
    }
    o.push('>');
    if let Some(c) = s.color {
        let hex = match c {
            "Black" => "#000000",
            "White" => "#ffffff",
            "Red" => "#ff0000",
            "Green" => "#00ff00",
            "Blue" => "#0000ff",
            "Yellow" => "#ffff00",
            "Magenta" => "#ff00ff",
            _ => "#00ffff",
        };
        o.push_str(&format!("<style:text-properties fo:color=\"{hex}\"/>"));
    }
    let mut texto = String::new();
    let cerrar = |o: &mut String, t: &mut String| {
        if !t.is_empty() {
            o.push_str(&format!("<number:text>{}</number:text>", escapar(t)));
            t.clear();
        }
    };
    let mut ya_numero = false;
    for p in &s.piezas {
        match p {
            Pieza::Lit(l) => texto.push_str(l),
            Pieza::Relleno(c) => {
                cerrar(o, &mut texto);
                o.push_str(&format!("<number:fill-character>{}</number:fill-character>", escapar(&c.to_string())));
            }
            Pieza::Cifras { ent, grupos, dec, min_dec, factor } if !ya_numero && !matches!(clase, Clase::Fecha | Clase::Hora | Clase::Texto) => {
                cerrar(o, &mut texto);
                o.push_str(&format!("<number:number number:decimal-places=\"{dec}\" number:min-decimal-places=\"{min_dec}\" number:min-integer-digits=\"{ent}\""));
                if *grupos {
                    o.push_str(" number:grouping=\"true\"");
                }
                if *factor > 0 {
                    o.push_str(&format!(" number:display-factor=\"{}\"", 1000u64.pow((*factor).min(3))));
                }
                o.push_str("/>");
                ya_numero = true;
            }
            Pieza::Cientifico { ent, dec, exp } if !ya_numero => {
                cerrar(o, &mut texto);
                o.push_str(&format!("<number:scientific-number number:decimal-places=\"{dec}\" number:min-integer-digits=\"{ent}\" number:min-exponent-digits=\"{exp}\"/>"));
                ya_numero = true;
            }
            Pieza::Fraccion { ent, num, den } if !ya_numero => {
                cerrar(o, &mut texto);
                o.push_str("<number:fraction");
                if let Some(e) = ent {
                    o.push_str(&format!(" number:min-integer-digits=\"{e}\""));
                }
                o.push_str(&format!(" number:min-numerator-digits=\"{num}\""));
                match den {
                    Ok(v) => o.push_str(&format!(" number:denominator-value=\"{v}\" number:min-denominator-digits=\"{}\"", v.to_string().len())),
                    Err(d) => o.push_str(&format!(" number:min-denominator-digits=\"{d}\"")),
                }
                o.push_str("/>");
                ya_numero = true;
            }
            Pieza::Moneda(sim, lcid) => {
                cerrar(o, &mut texto);
                o.push_str("<number:currency-symbol");
                if let Some((l, p)) = lcid.and_then(idioma) {
                    o.push_str(&format!(" number:language=\"{l}\" number:country=\"{p}\""));
                }
                o.push_str(&format!(">{}</number:currency-symbol>", escapar(sim)));
            }
            Pieza::Arroba => {
                cerrar(o, &mut texto);
                o.push_str("<number:text-content/>");
            }
            Pieza::Fecha(t, _) => {
                cerrar(o, &mut texto);
                let largo = |b: bool| if b { " number:style=\"long\"" } else { "" };
                let e = match *t {
                    "d" | "dd" => format!("<number:day{}/>", largo(*t == "dd")),
                    "ddd" | "dddd" => format!("<number:day-of-week{}/>", largo(*t == "dddd")),
                    "m" | "mm" => format!("<number:month{}/>", largo(*t == "mm")),
                    "mmm" | "mmmm" | "mmmmm" => format!("<number:month number:textual=\"true\"{}/>", largo(*t != "mmm")),
                    "yy" | "yyyy" => format!("<number:year{}/>", largo(*t == "yyyy")),
                    "h" | "hh" => format!("<number:hours{}/>", largo(*t == "hh")),
                    "min1" | "min2" => format!("<number:minutes{}/>", largo(*t != "min1")),
                    _ => String::new(),
                };
                // En una hora, `mm` son minutos.
                let e = if clase == Clase::Hora && e.starts_with("<number:month") && !e.contains("textual") {
                    e.replace("number:month", "number:minutes")
                } else {
                    e
                };
                o.push_str(&e);
            }
            Pieza::Segundos(d) => {
                cerrar(o, &mut texto);
                o.push_str(&format!("<number:seconds number:style=\"long\" number:decimal-places=\"{d}\"/>"));
            }
            Pieza::AmPm => {
                cerrar(o, &mut texto);
                o.push_str("<number:am-pm/>");
            }
            _ => {}
        }
    }
    cerrar(o, &mut texto);
    for (c, a) in mapas {
        o.push_str(&format!("<style:map style:condition=\"{}\" style:apply-style-name=\"{}\"/>", escapar(c), escapar(a)));
    }
    o.push_str(&format!("</number:{tag}>"));
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn estilos(xml: &str) -> HashMap<String, Nodo> {
        let n = Nodo::leer(format!("<r>{xml}</r>").as_bytes()).unwrap();
        n.hijos.into_iter().map(|h| (h.atr("name").unwrap().to_string(), h)).collect()
    }
    fn ida(xml: &str) -> String {
        let e = estilos(xml);
        a_excel("N", &e).unwrap_or_default()
    }
    #[test]
    fn de_odf_a_excel() {
        assert_eq!(ida("<number:number-style style:name='N'><number:number number:decimal-places='2' number:min-decimal-places='2' number:min-integer-digits='1' number:grouping='true'/></number:number-style>"), "#,##0.00");
        assert_eq!(ida("<number:percentage-style style:name='N'><number:number number:decimal-places='1' number:min-integer-digits='1'/><number:text>%</number:text></number:percentage-style>"), "0.0%");
        assert_eq!(ida("<number:date-style style:name='N'><number:day number:style='long'/><number:text>/</number:text><number:month number:style='long'/><number:text>/</number:text><number:year number:style='long'/></number:date-style>"), "dd/mm/yyyy");
        assert_eq!(ida("<number:time-style style:name='N' number:truncate-on-overflow='false'><number:hours/><number:text>:</number:text><number:minutes number:style='long'/></number:time-style>"), "[h]:mm");
        assert_eq!(ida("<number:number-style style:name='N'><number:scientific-number number:decimal-places='2' number:min-integer-digits='1' number:min-exponent-digits='2'/></number:number-style>"), "0.00E+00");
        assert_eq!(ida("<number:number-style style:name='N'><number:fraction number:min-integer-digits='0' number:min-numerator-digits='1' number:min-denominator-digits='1' number:denominator-value='4'/></number:number-style>"), "# ?/4");
        assert_eq!(ida("<number:text-style style:name='N'><number:text>(</number:text><number:text-content/><number:text>)</number:text></number:text-style>"), "(@)");
        let m = "<number:currency-style style:name='NP0'><number:number number:decimal-places='2' number:min-integer-digits='1' number:grouping='true'/><number:text> </number:text><number:currency-symbol number:language='es' number:country='ES'>€</number:currency-symbol></number:currency-style>\
            <number:currency-style style:name='N'><style:text-properties fo:color='#ff0000'/><number:text>-</number:text><number:number number:decimal-places='2' number:min-integer-digits='1' number:grouping='true'/><number:text> </number:text><number:currency-symbol number:language='es' number:country='ES'>€</number:currency-symbol><style:map style:condition='value()&gt;=0' style:apply-style-name='NP0'/></number:currency-style>";
        assert_eq!(ida(m), "#,##0.00 [$€-C0A];[Red]-#,##0.00 [$€-C0A]");
    }
    #[test]
    fn de_excel_a_odf_y_vuelta() {
        for c in ["0.00", "#,##0", "0%", "0.00E+00", "# ?/?", "@", "#,##0.00 [$€-C0A];[Red]-#,##0.00 [$€-C0A]", "[h]:mm:ss", "yyyy-mm-dd hh:mm", "dddd, d mmmm yyyy", "0.0,", "[>=100]0;[<0]-0.0;0.00"] {
            let x = a_odf("N", c).unwrap();
            let n = Nodo::leer(format!("<r>{x}</r>").as_bytes()).unwrap_or_else(|e| panic!("{c}: {e} {x}"));
            let e: HashMap<String, Nodo> = n.hijos.into_iter().map(|h| (h.atr("name").unwrap().to_string(), h)).collect();
            let v = a_excel("N", &e).unwrap();
            // Los literales salen entre comillas: se comparan sin ellas.
            assert_eq!(v.replace('"', ""), c, "{x}");
        }
        assert_eq!(clase("dd/mm/yyyy"), Clase::Fecha);
        assert_eq!(clase("h:mm"), Clase::Hora);
        assert_eq!(clase("0.00%"), Clase::Porcentaje);
        assert_eq!(clase("#,##0 \"€\""), Clase::Moneda);
        assert_eq!(clase("#,##0.00"), Clase::Numero);
        assert!(a_odf("N", "General").is_none());
    }
}
