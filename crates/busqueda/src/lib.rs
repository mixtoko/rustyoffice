//! Find and replace the way LibreOffice does it: match case, whole words and regular
//! expressions, the same in every app.
//!
//! Regular expressions run on a small engine of our own: a backtracking machine that never
//! visits the same (instruction, position) twice (RE2's "bit state"), so the time grows with
//! text × pattern and no pattern can hang the window. The pattern has no backreferences;
//! the replacement does (`$1`, `&`). Pure Rust, no dependencies.

#[cfg(test)]
mod pruebas;

/// How to search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Opciones {
    /// Match case.
    pub mayusculas: bool,
    /// Whole words only.
    pub palabra: bool,
    /// Regular expression.
    pub regex: bool,
}

/// Why a regular expression is not valid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallo {
    /// A `(` without `)`, or the other way round.
    Parentesis,
    /// A `[` without `]`, or a bad range.
    Corchete,
    /// `*`, `+`, `?` or `{n,m}` with nothing to repeat, or a bad `{n,m}`.
    Repeticion,
    /// An unknown `\` escape.
    Escape,
    /// Too long or too deeply nested.
    Demasiado,
}

/// No search returns more than this.
pub const MAX_HALLAZGOS: usize = 100_000;
const MAX_PATRON: usize = 2000;
const MAX_INS: usize = 20_000;
const MAX_PROF: usize = 64;
const MAX_CUENTA: u32 = 1000;
/// Above this many (instruction, position) pairs the visited set would be too big: the
/// machine counts steps instead.
const MAX_BITS: usize = 1 << 26;
/// Steps for one search at most, whatever the text.
const MAX_PASOS: u64 = 60_000_000;

/// Letter, digit or underscore: what joins a word.
pub fn de_palabra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// One character without case, the same width as the original (one character).
fn plegar(c: char, mayus: bool) -> char {
    let c = if c == '\u{a0}' { ' ' } else { c };
    if mayus {
        c
    } else if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tipo {
    Digito,
    Palabra,
    Espacio,
}
impl Tipo {
    fn es(self, c: char) -> bool {
        match self {
            Tipo::Digito => c.is_numeric(),
            Tipo::Palabra => de_palabra(c),
            Tipo::Espacio => c.is_whitespace(),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Clase {
    neg: bool,
    rangos: Vec<(char, char)>,
    /// `\d`, `\w`, `\s`, and whether negated (`\D`…).
    tipos: Vec<(Tipo, bool)>,
}
impl Clase {
    fn de(c: char) -> bool {
        c != '\n'
    }
    fn tiene(&self, c: char) -> bool {
        self.rangos.iter().any(|r| r.0 <= c && c <= r.1) || self.tipos.iter().any(|(t, n)| t.es(c) != *n)
    }
    /// `c` is the original character; without case both of its forms count.
    fn contiene(&self, c: char, mayus: bool) -> bool {
        let si = self.tiene(c) || !mayus && (c.to_lowercase().any(|x| self.tiene(x)) || c.to_uppercase().any(|x| self.tiene(x)));
        si != self.neg
    }
}

#[derive(Clone, Debug)]
enum Nodo {
    Letra(char),
    Punto,
    Clase(Clase),
    Inicio,
    Fin,
    Borde(bool),
    Grupo(Box<Nodo>, Option<usize>),
    Serie(Vec<Nodo>),
    Alt(Vec<Nodo>),
    /// What, at least, at most (`None`: no limit), greedy.
    Rep(Box<Nodo>, u32, Option<u32>, bool),
}

#[derive(Clone, Copy, Debug)]
enum Ins {
    Letra(char),
    Punto,
    Clase(usize),
    /// Try the first, then the second.
    Rama(usize, usize),
    Salto(usize),
    Marca(usize),
    Inicio,
    Fin,
    Borde(bool),
    Hecho,
}

struct Lector {
    v: Vec<char>,
    i: usize,
    grupos: usize,
}
impl Lector {
    fn ver(&self) -> Option<char> {
        self.v.get(self.i).copied()
    }
    fn alt(&mut self, prof: usize) -> Result<Nodo, Fallo> {
        if prof > MAX_PROF {
            return Err(Fallo::Demasiado);
        }
        let mut v = vec![self.serie(prof)?];
        while self.ver() == Some('|') {
            self.i += 1;
            v.push(self.serie(prof)?);
        }
        Ok(if v.len() == 1 { v.pop().unwrap_or(Nodo::Serie(vec![])) } else { Nodo::Alt(v) })
    }
    fn serie(&mut self, prof: usize) -> Result<Nodo, Fallo> {
        let mut v = vec![];
        while let Some(c) = self.ver() {
            if c == '|' || c == ')' {
                break;
            }
            let a = self.atomo(prof)?;
            let a = self.cuantos(a)?;
            v.push(a);
        }
        Ok(Nodo::Serie(v))
    }
    fn numero(&mut self) -> Option<u32> {
        let ini = self.i;
        while self.ver().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i == ini {
            return None;
        }
        self.v[ini..self.i].iter().collect::<String>().parse().ok()
    }
    fn cuantos(&mut self, a: Nodo) -> Result<Nodo, Fallo> {
        let (min, max) = match self.ver() {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some('{') => {
                self.i += 1;
                let min = self.numero().ok_or(Fallo::Repeticion)?;
                let max = if self.ver() == Some(',') {
                    self.i += 1;
                    self.numero()
                } else {
                    Some(min)
                };
                if self.ver() != Some('}') || max.is_some_and(|m| m < min) || min > MAX_CUENTA || max.unwrap_or(0) > MAX_CUENTA {
                    return Err(Fallo::Repeticion);
                }
                (min, max)
            }
            _ => return Ok(a),
        };
        self.i += 1;
        if matches!(a, Nodo::Inicio | Nodo::Fin | Nodo::Borde(_)) {
            return Err(Fallo::Repeticion);
        }
        let codicioso = if self.ver() == Some('?') {
            self.i += 1;
            false
        } else {
            true
        };
        if matches!(self.ver(), Some('*' | '+' | '?' | '{')) {
            return Err(Fallo::Repeticion);
        }
        Ok(Nodo::Rep(Box::new(a), min, max, codicioso))
    }
    fn atomo(&mut self, prof: usize) -> Result<Nodo, Fallo> {
        let c = self.ver().ok_or(Fallo::Repeticion)?;
        self.i += 1;
        Ok(match c {
            '(' => {
                let num = if self.v.get(self.i..self.i + 2) == Some(&['?', ':']) {
                    self.i += 2;
                    None
                } else {
                    self.grupos += 1;
                    Some(self.grupos)
                };
                let n = self.alt(prof + 1)?;
                if self.ver() != Some(')') {
                    return Err(Fallo::Parentesis);
                }
                self.i += 1;
                Nodo::Grupo(Box::new(n), num)
            }
            ')' => return Err(Fallo::Parentesis),
            '*' | '+' | '?' => return Err(Fallo::Repeticion),
            '[' => Nodo::Clase(self.clase()?),
            '.' => Nodo::Punto,
            '^' => Nodo::Inicio,
            '$' => Nodo::Fin,
            '\\' => match self.ver().ok_or(Fallo::Escape)? {
                'b' | 'B' => {
                    self.i += 1;
                    Nodo::Borde(self.v[self.i - 1] == 'b')
                }
                _ => match self.escape()? {
                    Ok(c) => Nodo::Letra(c),
                    Err(t) => Nodo::Clase(Clase { tipos: vec![t], ..Default::default() }),
                },
            },
            c => Nodo::Letra(c),
        })
    }
    /// After a `\`: a character, or a kind of character.
    fn escape(&mut self) -> Result<Result<char, (Tipo, bool)>, Fallo> {
        let c = self.ver().ok_or(Fallo::Escape)?;
        self.i += 1;
        let hex = |l: &mut Self, n: usize| -> Result<char, Fallo> {
            let s: String = l.v.get(l.i..l.i + n).ok_or(Fallo::Escape)?.iter().collect();
            l.i += n;
            u32::from_str_radix(&s, 16).ok().and_then(char::from_u32).ok_or(Fallo::Escape)
        };
        Ok(match c {
            'd' | 'D' => Err((Tipo::Digito, c == 'D')),
            'w' | 'W' => Err((Tipo::Palabra, c == 'W')),
            's' | 'S' => Err((Tipo::Espacio, c == 'S')),
            'n' => Ok('\n'),
            't' => Ok('\t'),
            'r' => Ok('\r'),
            'x' => Ok(hex(self, 2)?),
            'u' => Ok(hex(self, 4)?),
            c if c.is_alphanumeric() => return Err(Fallo::Escape),
            c => Ok(c),
        })
    }
    fn clase(&mut self) -> Result<Clase, Fallo> {
        let mut k = Clase::default();
        if self.ver() == Some('^') {
            self.i += 1;
            k.neg = true;
        }
        let mut primero = true;
        loop {
            let c = self.ver().ok_or(Fallo::Corchete)?;
            self.i += 1;
            if c == ']' && !primero {
                return Ok(k);
            }
            primero = false;
            let desde = match c {
                '\\' => match self.escape()? {
                    Ok(c) => c,
                    Err(t) => {
                        k.tipos.push(t);
                        continue;
                    }
                },
                c => c,
            };
            if self.ver() == Some('-') && self.v.get(self.i + 1).is_some_and(|c| *c != ']') {
                self.i += 1;
                let h = self.ver().ok_or(Fallo::Corchete)?;
                self.i += 1;
                let hasta = if h == '\\' {
                    self.escape()?.map_err(|_| Fallo::Corchete)?
                } else {
                    h
                };
                if hasta < desde {
                    return Err(Fallo::Corchete);
                }
                k.rangos.push((desde, hasta));
            } else {
                k.rangos.push((desde, desde));
            }
        }
    }
}

/// A search ready to run on any number of texts.
#[derive(Clone, Debug)]
pub struct Patron {
    o: Opciones,
    /// Without regular expressions: the characters to find, without case if so.
    literal: Vec<char>,
    prog: Vec<Ins>,
    clases: Vec<Clase>,
    /// Capture groups, the whole match included.
    grupos: usize,
}

impl Patron {
    pub fn nuevo(que: &str, o: Opciones) -> Result<Patron, Fallo> {
        let mut p = Patron { o, literal: vec![], prog: vec![], clases: vec![], grupos: 1 };
        if !o.regex {
            p.literal = que.chars().map(|c| plegar(c, o.mayusculas)).collect();
            return Ok(p);
        }
        if que.chars().count() > MAX_PATRON {
            return Err(Fallo::Demasiado);
        }
        let mut l = Lector { v: que.chars().collect(), i: 0, grupos: 0 };
        let n = l.alt(0)?;
        if l.i < l.v.len() {
            return Err(Fallo::Parentesis);
        }
        p.grupos = l.grupos + 1;
        p.prog.push(Ins::Marca(0));
        p.emitir(&n)?;
        p.prog.push(Ins::Marca(1));
        p.prog.push(Ins::Hecho);
        Ok(p)
    }
    /// Finds nothing.
    pub fn nada() -> Patron {
        Patron { o: Opciones::default(), literal: vec![], prog: vec![], clases: vec![], grupos: 1 }
    }
    pub fn opciones(&self) -> Opciones {
        self.o
    }
    /// Nothing to find.
    pub fn vacio(&self) -> bool {
        if self.o.regex { self.prog.len() <= 3 } else { self.literal.is_empty() }
    }
    fn poner(&mut self, i: Ins) -> Result<usize, Fallo> {
        if self.prog.len() >= MAX_INS {
            return Err(Fallo::Demasiado);
        }
        self.prog.push(i);
        Ok(self.prog.len() - 1)
    }
    fn emitir(&mut self, n: &Nodo) -> Result<(), Fallo> {
        match n {
            Nodo::Letra(c) => {
                self.poner(Ins::Letra(plegar(*c, self.o.mayusculas)))?;
            }
            Nodo::Punto => {
                self.poner(Ins::Punto)?;
            }
            Nodo::Clase(k) => {
                self.clases.push(k.clone());
                self.poner(Ins::Clase(self.clases.len() - 1))?;
            }
            Nodo::Inicio => {
                self.poner(Ins::Inicio)?;
            }
            Nodo::Fin => {
                self.poner(Ins::Fin)?;
            }
            Nodo::Borde(b) => {
                self.poner(Ins::Borde(*b))?;
            }
            Nodo::Grupo(n, num) => {
                if let Some(k) = num {
                    self.poner(Ins::Marca(2 * k))?;
                }
                self.emitir(n)?;
                if let Some(k) = num {
                    self.poner(Ins::Marca(2 * k + 1))?;
                }
            }
            Nodo::Serie(v) => {
                for n in v {
                    self.emitir(n)?;
                }
            }
            Nodo::Alt(v) => {
                let mut saltos = vec![];
                for (i, n) in v.iter().enumerate() {
                    if i + 1 == v.len() {
                        self.emitir(n)?;
                        break;
                    }
                    let r = self.poner(Ins::Rama(0, 0))?;
                    self.emitir(n)?;
                    saltos.push(self.poner(Ins::Salto(0))?);
                    self.prog[r] = Ins::Rama(r + 1, self.prog.len());
                }
                let fin = self.prog.len();
                for s in saltos {
                    self.prog[s] = Ins::Salto(fin);
                }
            }
            Nodo::Rep(n, min, max, codicioso) => {
                for _ in 0..*min {
                    self.emitir(n)?;
                }
                let rama = |a: usize, b: usize| if *codicioso { Ins::Rama(a, b) } else { Ins::Rama(b, a) };
                match max {
                    None => {
                        let r = self.poner(Ins::Rama(0, 0))?;
                        self.emitir(n)?;
                        self.poner(Ins::Salto(r))?;
                        self.prog[r] = rama(r + 1, self.prog.len());
                    }
                    Some(m) => {
                        let mut ramas = vec![];
                        for _ in *min..*m {
                            ramas.push(self.poner(Ins::Rama(0, 0))?);
                            self.emitir(n)?;
                        }
                        let fin = self.prog.len();
                        for r in ramas {
                            self.prog[r] = rama(r + 1, fin);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Byte ranges of the matches, in order and not overlapping.
    pub fn hallar(&self, t: &str) -> Vec<(usize, usize)> {
        self.hallar_hasta(t, MAX_HALLAZGOS)
    }
    pub fn hallar_hasta(&self, t: &str, max: usize) -> Vec<(usize, usize)> {
        self.recorrer(t, max).into_iter().map(|g| (g[0].unwrap_or(0), g[1].unwrap_or(0))).collect()
    }
    /// Whether there is at least one match.
    pub fn hay(&self, t: &str) -> bool {
        !self.recorrer(t, 1).is_empty()
    }
    /// Each match with the text that replaces it (`$1`, `&`… expanded with regular expressions).
    pub fn reemplazos(&self, t: &str, por: &str) -> Vec<(usize, usize, String)> {
        self.recorrer(t, MAX_HALLAZGOS).into_iter().map(|g| (g[0].unwrap_or(0), g[1].unwrap_or(0), self.expandir(t, &g, por))).collect()
    }
    /// The text with every match replaced, and how many there were.
    pub fn reemplazar(&self, t: &str, por: &str) -> (String, usize) {
        let v = self.reemplazos(t, por);
        let mut s = String::with_capacity(t.len());
        let mut fin = 0;
        for (a, b, x) in &v {
            s += &t[fin..*a];
            s += x;
            fin = *b;
        }
        s += &t[fin..];
        (s, v.len())
    }
    /// What replaces the match at bytes `a..b` of `t` (the place must be one `hallar` gave).
    pub fn sustituto(&self, t: &str, (a, b): (usize, usize), por: &str) -> String {
        if !self.o.regex {
            return por.to_string();
        }
        let x = Texto::nuevo(t, self.o.mayusculas);
        let Some(i) = x.b.iter().position(|p| *p == a) else { return por.to_string() };
        let mut m = Maquina::nueva(self, &x);
        match m.probar(self, &x, i) {
            Some(_) if m.byte(&x, 1) == Some(b) => {
                let g: Vec<Option<usize>> = (0..m.caps.len()).map(|k| m.byte(&x, k)).collect();
                self.expandir(t, &g, por)
            }
            _ => self.expandir(t, &[Some(a), Some(b)], por),
        }
    }
    /// `&` and `$0` the whole match, `$1`…`$9` a group, `\n` and `\t`, `\\`, `\&`, `\$`.
    fn expandir(&self, t: &str, g: &[Option<usize>], por: &str) -> String {
        if !self.o.regex {
            return por.to_string();
        }
        let grupo = |k: usize| match (g.get(2 * k).copied().flatten(), g.get(2 * k + 1).copied().flatten()) {
            (Some(a), Some(b)) if a <= b && b <= t.len() => t.get(a..b).unwrap_or(""),
            _ => "",
        };
        let mut s = String::new();
        let mut c = por.chars().peekable();
        while let Some(x) = c.next() {
            match x {
                '\\' => match c.next() {
                    Some('n') => s.push('\n'),
                    Some('t') => s.push('\t'),
                    Some(o) => s.push(o),
                    None => s.push('\\'),
                },
                '&' => s += grupo(0),
                '$' => match c.peek().and_then(|d| d.to_digit(10)) {
                    Some(d) => {
                        c.next();
                        s += grupo(d as usize);
                    }
                    None => s.push('$'),
                },
                o => s.push(o),
            }
        }
        s
    }
    /// Groups (as byte places) of each match.
    fn recorrer(&self, t: &str, max: usize) -> Vec<Vec<Option<usize>>> {
        let mut r = vec![];
        if self.vacio() || max == 0 {
            return r;
        }
        if !self.o.regex {
            // Without copying the text: this runs on every cell of a sheet at each key.
            let (a, m) = (&self.literal, self.o.mayusculas);
            let (mut antes, mut desde) = (None, 0);
            for (i, c) in t.char_indices() {
                if i >= desde && plegar(c, m) == a[0] {
                    let mut fin = i;
                    let mut k = 0;
                    for (j, d) in t[i..].char_indices() {
                        if k == a.len() || plegar(d, m) != a[k] {
                            break;
                        }
                        k += 1;
                        fin = i + j + d.len_utf8();
                    }
                    let suelta = !self.o.palabra || (!antes.is_some_and(de_palabra) && !t[fin..].chars().next().is_some_and(de_palabra));
                    if k == a.len() && suelta {
                        r.push(vec![Some(i), Some(fin)]);
                        if r.len() >= max {
                            break;
                        }
                        desde = fin;
                    }
                }
                antes = Some(c);
            }
            return r;
        }
        let x = Texto::nuevo(t, self.o.mayusculas);
        let n = x.c.len();
        let mut m = Maquina::nueva(self, &x);
        let mut desde = 0;
        'fuera: while desde <= n && r.len() < max {
            let inicio = desde;
            for s in inicio..=n {
                let fin = m.probar(self, &x, s);
                if m.agotada() {
                    break 'fuera;
                }
                let Some(e) = fin else { continue };
                if e > s && self.suelta(&x, s, e) {
                    r.push((0..m.caps.len()).map(|k| m.byte(&x, k)).collect());
                    desde = e;
                    m.limpiar();
                    continue 'fuera;
                }
                // Empty or not a whole word: what it visited is not a failure, forget it.
                m.limpiar();
            }
            break;
        }
        r
    }
    fn suelta(&self, x: &Texto, a: usize, b: usize) -> bool {
        !self.o.palabra || ((a == 0 || !de_palabra(x.o[a - 1])) && (b >= x.o.len() || !de_palabra(x.o[b])))
    }
}

/// The text character by character: without case, original, and byte where it starts.
struct Texto {
    c: Vec<char>,
    o: Vec<char>,
    b: Vec<usize>,
    fin: usize,
}
impl Texto {
    fn nuevo(t: &str, mayus: bool) -> Texto {
        let mut x = Texto { c: vec![], o: vec![], b: vec![], fin: t.len() };
        for (i, c) in t.char_indices() {
            x.c.push(plegar(c, mayus));
            x.o.push(c);
            x.b.push(i);
        }
        x
    }
    fn byte(&self, i: usize) -> usize {
        self.b.get(i).copied().unwrap_or(self.fin)
    }
}

enum Paso {
    Ir(usize, usize),
    Volver(usize, Option<usize>),
}

struct Maquina {
    bits: Vec<u64>,
    tocados: Vec<usize>,
    /// Without a visited set (too big): steps are counted instead.
    contar: bool,
    pasos: u64,
    ancho: usize,
    /// Character positions of each group mark.
    caps: Vec<Option<usize>>,
    pila: Vec<Paso>,
}
impl Maquina {
    fn nueva(p: &Patron, x: &Texto) -> Maquina {
        let ancho = x.c.len() + 1;
        let total = p.prog.len().saturating_mul(ancho);
        let contar = total > MAX_BITS;
        Maquina { bits: if contar { vec![] } else { vec![0; total.div_ceil(64)] }, tocados: vec![], contar, pasos: 0, ancho, caps: vec![None; 2 * p.grupos], pila: vec![] }
    }
    fn agotada(&self) -> bool {
        self.pasos > MAX_PASOS
    }
    fn limpiar(&mut self) {
        for i in self.tocados.drain(..) {
            self.bits[i] = 0;
        }
    }
    fn byte(&self, x: &Texto, k: usize) -> Option<usize> {
        self.caps.get(k).copied().flatten().map(|i| x.byte(i))
    }
    /// Already been here; if not, now it has.
    fn visto(&mut self, pc: usize, pos: usize) -> bool {
        self.pasos += 1;
        if self.contar {
            return false;
        }
        let k = pc * self.ancho + pos;
        let (w, b) = (k / 64, 1u64 << (k % 64));
        if self.bits[w] & b != 0 {
            return true;
        }
        if self.bits[w] == 0 {
            self.tocados.push(w);
        }
        self.bits[w] |= b;
        false
    }
    /// The end of the best match that starts at `inicio`, if any.
    fn probar(&mut self, p: &Patron, x: &Texto, inicio: usize) -> Option<usize> {
        let n = x.c.len();
        self.caps.iter_mut().for_each(|c| *c = None);
        self.pila.clear();
        self.pila.push(Paso::Ir(0, inicio));
        while let Some(paso) = self.pila.pop() {
            let (mut pc, mut pos) = match paso {
                Paso::Volver(k, v) => {
                    self.caps[k] = v;
                    continue;
                }
                Paso::Ir(pc, pos) => (pc, pos),
            };
            loop {
                if self.visto(pc, pos) || self.agotada() {
                    break;
                }
                let sigue = match p.prog[pc] {
                    Ins::Letra(c) => pos < n && x.c[pos] == c,
                    Ins::Punto => pos < n && Clase::de(x.o[pos]),
                    Ins::Clase(k) => pos < n && p.clases[k].contiene(x.o[pos], p.o.mayusculas),
                    Ins::Rama(a, b) => {
                        self.pila.push(Paso::Ir(b, pos));
                        pc = a;
                        continue;
                    }
                    Ins::Salto(a) => {
                        pc = a;
                        continue;
                    }
                    Ins::Marca(k) => {
                        self.pila.push(Paso::Volver(k, self.caps[k]));
                        self.caps[k] = Some(pos);
                        pc += 1;
                        continue;
                    }
                    Ins::Inicio => {
                        if pos == 0 || x.o[pos - 1] == '\n' {
                            pc += 1;
                            continue;
                        }
                        false
                    }
                    Ins::Fin => {
                        if pos == n || x.o[pos] == '\n' {
                            pc += 1;
                            continue;
                        }
                        false
                    }
                    Ins::Borde(b) => {
                        let antes = pos > 0 && de_palabra(x.o[pos - 1]);
                        let despues = pos < n && de_palabra(x.o[pos]);
                        if (antes != despues) == b {
                            pc += 1;
                            continue;
                        }
                        false
                    }
                    Ins::Hecho => return Some(pos),
                };
                if !sigue {
                    break;
                }
                pc += 1;
                pos += 1;
            }
        }
        None
    }
}
