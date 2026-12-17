//! Listas numeradas y con viñetas.
use crate::Alin;
use ooxml::xml::Nodo;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct Nivel {
    inicio: i64,
    formato: String,
    texto: String,
    pub alin: Alin,
    pub tab: bool,
    pub espacio: bool,
    pub ppr: Option<Nodo>,
    pub rpr: Option<Nodo>,
    pub estilo: Option<String>,
    legal: bool,
}
#[derive(Default)]
pub struct Numeracion {
    abstractas: HashMap<i64, HashMap<usize, Nivel>>,
    enlazadas: HashMap<i64, String>,
    nums: HashMap<i64, (i64, HashMap<usize, (Option<i64>, Option<Nivel>)>)>,
    cuentas: HashMap<i64, [Option<i64>; 9]>,
    empezadas: HashSet<(i64, usize)>,
}

fn nivel(n: &Nodo) -> Nivel {
    let v = |k: &str| n.hijo(k).and_then(|x| x.atr("val"));
    Nivel {
        inicio: v("start").and_then(|s| s.parse().ok()).unwrap_or(0),
        formato: v("numFmt").unwrap_or("decimal").into(),
        texto: v("lvlText").unwrap_or("").into(),
        alin: match v("lvlJc") {
            Some("right" | "end") => Alin::Derecha,
            Some("center") => Alin::Centro,
            _ => Alin::Izquierda,
        },
        tab: !matches!(v("suff"), Some("space" | "nothing")),
        espacio: v("suff") == Some("space"),
        ppr: n.hijo("pPr").cloned(),
        rpr: n.hijo("rPr").cloned(),
        estilo: v("pStyle").map(Into::into),
        legal: n.hijo("isLgl").is_some_and(|x| x.activo()),
    }
}

fn letra(n: i64) -> String {
    // Word repite la letra: a..z, aa, bb...
    if n < 1 {
        return String::new();
    }
    let c = (b'a' + ((n - 1) % 26) as u8) as char;
    c.to_string().repeat((((n - 1) / 26) + 1).min(20) as usize)
}
fn romano(mut n: i64) -> String {
    if !(1..=3999).contains(&n) {
        return n.to_string();
    }
    let mut s = String::new();
    for (v, t) in [
        (1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"),
        (9, "ix"), (5, "v"), (4, "iv"), (1, "i"),
    ] {
        while n >= v {
            s.push_str(t);
            n -= v;
        }
    }
    s
}
pub fn numero(n: i64, f: &str) -> String {
    match f {
        "lowerLetter" => letra(n),
        "upperLetter" => letra(n).to_uppercase(),
        "lowerRoman" => romano(n),
        "upperRoman" => romano(n).to_uppercase(),
        "decimalZero" => format!("{n:02}"),
        "ordinal" => format!("{n}.º"),
        "numberInDash" => format!("- {n} -"),
        "none" => String::new(),
        "chicago" => ["*", "†", "‡", "§"][(n - 1).rem_euclid(4) as usize].repeat(((n - 1) / 4 + 1).clamp(1, 9) as usize),
        _ => n.to_string(),
    }
}

/// Símbolos de Symbol y Wingdings en Unicode.
pub fn simbolo(c: char) -> char {
    let k = c as u32;
    if !(0xF000..=0xF0FF).contains(&k) {
        return c;
    }
    match k & 0xFF {
        0xB7 | 0x6C | 0x9F => '•',
        0xA7 | 0x6E => '▪',
        0xA8 | 0x6F | 0x71 | 0x72 => '☐',
        0xD8 => '➢',
        0xFC => '✓',
        0xFE => '☑',
        0xFB => '✗',
        0xE0 | 0xE8 => '→',
        0x76 => '❖',
        0x77 | 0x75 => '◆',
        0x2D => '–',
        0x20 => ' ',
        x @ 0x21..=0x7E => x as u8 as char,
        _ => '•',
    }
}

impl Numeracion {
    pub fn leer(n: &Nodo) -> Numeracion {
        let mut s = Numeracion::default();
        for a in n.todos("abstractNum") {
            let Some(id) = a.num("abstractNumId") else { continue };
            let v = a.todos("lvl").filter_map(|l| Some((l.num::<usize>("ilvl").filter(|i| *i < 9)?, nivel(l)))).collect();
            s.abstractas.insert(id, v);
            if let Some(e) = a.hijo("numStyleLink").and_then(|x| x.atr("val")) {
                s.enlazadas.insert(id, e.into());
            }
        }
        for x in n.todos("num") {
            let (Some(id), Some(a)) = (x.num("numId"), x.hijo("abstractNumId").and_then(|a| a.num("val"))) else { continue };
            let o = x
                .todos("lvlOverride")
                .filter_map(|o| {
                    Some((
                        o.num::<usize>("ilvl").filter(|i| *i < 9)?,
                        (o.hijo("startOverride").and_then(|s| s.num("val")), o.hijo("lvl").map(nivel)),
                    ))
                })
                .collect();
            s.nums.insert(id, (a, o));
        }
        s
    }
    /// Sigue los enlaces a estilos de lista.
    pub fn enlazar(&mut self, num_de_estilo: &dyn Fn(&str) -> Option<i64>) {
        for (a, e) in std::mem::take(&mut self.enlazadas) {
            let otra = num_de_estilo(&e).and_then(|n| self.nums.get(&n)).map(|n| n.0);
            if let Some(v) = otra.and_then(|o| self.abstractas.get(&o)).cloned() {
                self.abstractas.insert(a, v);
            }
        }
    }
    pub fn nivel(&self, num: i64, l: usize) -> Option<&Nivel> {
        let (a, o) = self.nums.get(&num)?;
        o.get(&l).and_then(|x| x.1.as_ref()).or_else(|| self.abstractas.get(a)?.get(&l))
    }
    /// Nivel que la lista asigna a un estilo de párrafo.
    pub fn nivel_de_estilo(&self, num: i64, estilo: &str) -> Option<usize> {
        (0..9).find(|l| self.nivel(num, *l).is_some_and(|n| n.estilo.as_deref() == Some(estilo)))
    }
    /// Avanza la cuenta y devuelve la marca del párrafo.
    pub fn siguiente(&mut self, num: i64, l: usize) -> Option<String> {
        let l = l.min(8);
        let abs = self.nums.get(&num)?.0;
        let forzado = self.nums.get(&num)?.1.get(&l).and_then(|o| o.0);
        let inicio = |s: &Self, i: usize| s.nivel(num, i).map_or(1, |n| n.inicio);
        let n0 = inicio(self, l);
        let mut c = self.cuentas.get(&abs).copied().unwrap_or([None; 9]);
        if forzado.is_some() && self.empezadas.insert((num, l)) {
            c[l] = forzado;
        } else {
            c[l] = Some(c[l].map_or(n0, |x| x.saturating_add(1)));
        }
        c[l + 1..].fill(None);
        for (i, x) in c.iter_mut().enumerate().take(l) {
            if x.is_none() {
                *x = Some(inicio(self, i));
            }
        }
        self.cuentas.insert(abs, c);
        let nv = self.nivel(num, l)?;
        if nv.formato == "bullet" {
            return Some(nv.texto.chars().map(simbolo).collect());
        }
        if nv.formato == "none" && !nv.texto.contains('%') {
            return Some(nv.texto.clone());
        }
        let mut o = String::new();
        let mut it = nv.texto.chars().peekable();
        while let Some(ch) = it.next() {
            match it.peek().and_then(|d| d.to_digit(10)) {
                Some(d @ 1..=9) if ch == '%' => {
                    it.next();
                    let i = d as usize - 1;
                    let f = self.nivel(num, i).map_or("decimal", |n| n.formato.as_str());
                    let f = if nv.legal && i < l { "decimal" } else { f };
                    o.push_str(&numero(c[i].unwrap_or(1), f));
                }
                _ => o.push(ch),
            }
        }
        Some(o)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn multinivel() {
        let x = "<n><abstractNum abstractNumId='0'><lvl ilvl='0'><start val='1'/><numFmt val='decimal'/><lvlText val='%1.'/></lvl><lvl ilvl='1'><start val='1'/><numFmt val='lowerLetter'/><lvlText val='%1.%2.'/></lvl></abstractNum><num numId='1'><abstractNumId val='0'/></num><num numId='2'><abstractNumId val='0'/><lvlOverride ilvl='0'><startOverride val='5'/></lvlOverride></num></n>";
        let mut n = Numeracion::leer(&Nodo::leer(x.as_bytes()).unwrap());
        let mut s = |i, l| n.siguiente(i, l).unwrap();
        assert_eq!([s(1, 0), s(1, 1), s(1, 1), s(1, 0), s(1, 1), s(2, 0), s(2, 0)], ["1.", "1.a.", "1.b.", "2.", "2.a.", "5.", "6."]);
        assert_eq!(n.siguiente(9, 0), None);
    }
    #[test]
    fn formatos() {
        assert_eq!((numero(28, "lowerLetter"), numero(1994, "upperRoman"), numero(0, "lowerLetter")), ("bb".into(), "MCMXCIV".into(), "".into()));
        numero(0, "chicago");
        numero(i64::MAX, "lowerLetter");
        assert_eq!(simbolo('\u{F0B7}'), '•');
    }
}
