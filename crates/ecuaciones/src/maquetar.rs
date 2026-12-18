//! Maquetación matemática al estilo de TeX con las medidas de la tabla MATH: tamaños de índice,
//! eje, alturas y profundidades, y espacio entre átomos según su clase.
use crate::fuente::{fuente, k, Mat, Parte};
use crate::letras::{clase, estilizar, signo, Clase};
use crate::modelo::*;
use dibujo::fuentes::Glifo;
use dibujo::{Color, Forma, Fuentes, Orden};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Una ecuación lista para dibujar: origen en la línea base, `y` hacia abajo.
#[derive(Debug, Clone, Default)]
pub struct Dibujada {
    pub ancho: f32,
    /// Por encima de la línea base.
    pub alto: f32,
    /// Por debajo.
    pub prof: f32,
    pub ordenes: Vec<Orden>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Nivel {
    D,
    T,
    S,
    SS,
}
/// Estilo de TeX: tamaño y si está apretado (sin subir tanto los superíndices).
#[derive(Clone, Copy, Debug)]
struct Est {
    n: Nivel,
    apretado: bool,
}
impl Est {
    fn indice(self) -> Nivel {
        match self.n {
            Nivel::D | Nivel::T => Nivel::S,
            _ => Nivel::SS,
        }
    }
    fn sup(self) -> Est {
        Est { n: self.indice(), ..self }
    }
    fn sub(self) -> Est {
        Est { n: self.indice(), apretado: true }
    }
    fn num(self) -> Est {
        let n = match self.n {
            Nivel::D => Nivel::T,
            Nivel::T => Nivel::S,
            _ => Nivel::SS,
        };
        Est { n, ..self }
    }
    fn den(self) -> Est {
        Est { apretado: true, ..self.num() }
    }
    fn apretar(self) -> Est {
        Est { apretado: true, ..self }
    }
    fn grande(self) -> bool {
        matches!(self.n, Nivel::D | Nivel::T)
    }
}

#[derive(Clone, Debug, Default)]
struct Caja {
    w: f32,
    h: f32,
    d: f32,
    /// Corrección de cursiva del último glifo.
    ic: f32,
    /// Dónde va un acento, si es un solo glifo que lo dice.
    acento: Option<f32>,
    /// Un solo carácter: los índices no miran su alto.
    simple: bool,
    /// Posición de los `&` de alineación.
    marcas: Vec<f32>,
    /// Starts with an opening delimiter: no space after a function name.
    abre: bool,
    ord: Vec<Orden>,
}
impl Caja {
    fn meter(&mut self, mut o: Caja, dx: f32, dy: f32) {
        for x in &mut o.ord {
            mover(x, dx, dy);
        }
        self.ord.append(&mut o.ord);
    }
}
fn mover(o: &mut Orden, dx: f32, dy: f32) {
    match o {
        Orden::Rect { x, y, .. } | Orden::Velo { x, y, .. } | Orden::Texto { x, y, .. } | Orden::Imagen { x, y, .. } | Orden::Recorte { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
        Orden::Linea { x0, y0, x1, y1, .. } => {
            *x0 += dx;
            *x1 += dx;
            *y0 += dy;
            *y1 += dy;
        }
        Orden::Poligono { puntos, .. } => puntos.iter_mut().for_each(|p| {
            p.0 += dx;
            p.1 += dy;
        }),
        Orden::Figura(g) => g.transformar(&|p| (p.0 + dx, p.1 + dy)),
        Orden::FinRecorte => {}
    }
}

#[derive(Debug)]
enum Atomo {
    Caja(Clase, Caja),
    /// Espacio fijo que no cuenta para las reglas de clase.
    Hueco(f32),
    /// Sin espacio entre lo de antes y lo de después.
    Pegado,
    /// Punto de alineación (`&`).
    Marca,
}

struct M<'a> {
    f: &'a mut Fuentes,
    m: &'a Mat,
    tam: f32,
    color: Color,
    prof: usize,
}

const MAX_PROF: usize = 40;

/// Espacio entre clases, en 1/18 de cuerpo (3 fino, 4 medio, 5 grueso); negativo solo en tamaño grande.
fn espacio(a: Clase, b: Clase) -> i8 {
    use Clase::*;
    let fila = match a {
        Ord => [0, 3, -4, -5, 0, 0, 0, -3],
        Op => [3, 3, 0, -5, 0, 0, 0, -3],
        Bin => [-4, -4, 0, 0, -4, 0, 0, -4],
        Rel => [-5, -5, 0, 0, -5, 0, 0, -5],
        Abre => [0; 8],
        Cierra => [0, 3, -4, -5, 0, 0, 0, -3],
        Punt => [-3, -3, 0, -3, -3, -3, -3, -3],
        Interior => [-3, 3, -4, -5, -3, 0, -3, -3],
    };
    let i = match b {
        Ord => 0,
        Op => 1,
        Bin => 2,
        Rel => 3,
        Abre => 4,
        Cierra => 5,
        Punt => 6,
        Interior => 7,
    };
    fila[i]
}

/// Los acentos en su forma de carácter combinante, que es la que tiene sitio en la tabla MATH.
fn combinante(c: char) -> char {
    match c {
        '^' | 'ˆ' => '\u{302}',
        '~' | '˜' => '\u{303}',
        '¯' | '‾' => '\u{305}',
        '→' => '\u{20D7}',
        '←' => '\u{20D6}',
        '˙' => '\u{307}',
        '¨' => '\u{308}',
        '´' => '\u{301}',
        '`' => '\u{300}',
        '˘' => '\u{306}',
        'ˇ' => '\u{30C}',
        '˚' => '\u{30A}',
        _ => c,
    }
}

impl M<'_> {
    fn tam(&self, e: Est) -> f32 {
        match e.n {
            Nivel::D | Nivel::T => self.tam,
            Nivel::S => self.tam * self.m.k(k::ESCALA_INDICE).clamp(30., 100.) / 100.,
            Nivel::SS => self.tam * self.m.k(k::ESCALA_INDICE2).clamp(25., 100.) / 100.,
        }
    }
    /// De unidades de la fuente a puntos.
    fn u(&self, e: Est) -> f32 {
        self.tam(e) / self.m.upem
    }
    fn c(&self, i: usize, e: Est) -> f32 {
        self.m.k(i) * self.u(e)
    }
    fn eje(&self, e: Est) -> f32 {
        self.c(k::EJE, e)
    }

    /// Un solo glifo, por su número.
    fn glifo(&mut self, g: u16, texto: &str, tam: f32) -> Caja {
        let s = tam / self.m.upem;
        let av = self.m.avance(g);
        let [_, y0, _, y1] = self.m.caja(g);
        let forma = Arc::new(Forma {
            texto: texto.into(),
            caras: vec![self.m.cara.clone()],
            glifos: vec![Glifo { id: g, x: 0., y: 0., avance: av / self.m.upem, byte: 0, cara: 0 }],
            ancho: av / self.m.upem,
        });
        Caja {
            w: av * s,
            h: y1 * s,
            d: -y0 * s,
            ic: self.m.italico(g) * s,
            acento: self.m.acento(g).map(|a| a * s),
            simple: true,
            marcas: vec![],
            abre: false,
            ord: vec![Orden::Texto { x: 0., y: 0., tam, color: self.color, forma, giro: 0. }],
        }
    }
    /// Texto formado con la fuente matemática (y otras para lo que no tenga).
    fn tirada(&mut self, t: &str, e: Est) -> Caja {
        let tam = self.tam(e);
        let s = tam / self.m.upem;
        let forma = self.f.formar(&self.m.cara, t);
        let (mut h, mut d) = (0f32, 0f32);
        for g in &forma.glifos {
            if g.cara == 0 {
                let [_, y0, _, y1] = self.m.caja(g.id);
                h = h.max(y1 * s + g.y * tam);
                d = d.max(-y0 * s - g.y * tam);
            } else if let Some(c) = forma.caras.get(g.cara as usize) {
                h = h.max(c.ascenso * 0.75 * tam);
                d = d.max(c.descenso * 0.5 * tam);
            }
        }
        let ultimo = forma.glifos.last().filter(|g| g.cara == 0);
        let uno = forma.glifos.len() == 1 && ultimo.is_some();
        Caja {
            w: forma.ancho * tam,
            h,
            d,
            ic: ultimo.map_or(0., |g| self.m.italico(g.id) * s),
            acento: ultimo.filter(|_| uno).and_then(|g| self.m.acento(g.id)).map(|a| a * s),
            simple: t.chars().count() == 1,
            marcas: vec![],
            abre: false,
            ord: vec![Orden::Texto { x: 0., y: 0., tam, color: self.color, forma, giro: 0. }],
        }
    }

    /// Un delimitador u operador al menos tan alto como `alto`.
    fn vertical(&mut self, c: char, alto: f32, e: Est) -> (Caja, bool) {
        let tam = self.tam(e);
        let g = self.m.glifo(c);
        if g == 0 {
            return (self.tirada(&c.to_string(), e), false);
        }
        let t = c.to_string();
        let base = self.glifo(g, &t, tam);
        if base.h + base.d >= alto - 0.01 {
            return (base, false);
        }
        let s = tam / self.m.upem;
        let Some(con) = self.m.vertical(g).cloned() else {
            // Sin variantes: se agranda el glifo entero.
            let k = (alto / (base.h + base.d).max(0.1)).clamp(1., 5.);
            return (self.glifo(g, &t, tam * k), true);
        };
        for (v, a) in &con.variantes {
            if *a as f32 * s >= alto {
                return (self.glifo(*v, &t, tam), true);
            }
        }
        if !con.montaje.is_empty() {
            return (self.montar(&con.montaje, alto / s, &t, tam, true), true);
        }
        let v = con.variantes.last().map_or(g, |x| x.0);
        (self.glifo(v, &t, tam), true)
    }
    /// Un signo al menos tan ancho como `ancho`.
    fn horizontal(&mut self, c: char, ancho: f32, e: Est) -> Caja {
        let tam = self.tam(e);
        let g = self.m.glifo(c);
        if g == 0 {
            return self.tirada(&c.to_string(), e);
        }
        let t = c.to_string();
        let s = tam / self.m.upem;
        let base = self.glifo(g, &t, tam);
        if base.w >= ancho {
            return base;
        }
        let Some(con) = self.m.horizontal(g).cloned() else { return base };
        for (v, a) in &con.variantes {
            if *a as f32 * s >= ancho {
                return self.glifo(*v, &t, tam);
            }
        }
        if !con.montaje.is_empty() {
            return self.montar(&con.montaje, ancho / s, &t, tam, false);
        }
        let v = con.variantes.last().map_or(g, |x| x.0);
        self.glifo(v, &t, tam)
    }
    /// Junta piezas hasta medir `obj` (en unidades de la fuente).
    fn montar(&mut self, partes: &[Parte], obj: f32, texto: &str, tam: f32, vertical: bool) -> Caja {
        let min = self.m.solape as f32;
        let mut lista: Vec<Parte> = vec![];
        let hay_ext = partes.iter().any(|p| p.extensor);
        for rep in 0..=200 {
            lista.clear();
            for p in partes {
                let n = if p.extensor { rep } else { 1 };
                lista.extend(std::iter::repeat_n(*p, n));
            }
            let suma: f32 = lista.iter().map(|p| p.avance as f32).sum();
            let n = lista.len().max(1) as f32;
            if suma - (n - 1.) * min >= obj || !hay_ext {
                break;
            }
        }
        if lista.is_empty() {
            lista.extend(partes.iter().copied());
        }
        let suma: f32 = lista.iter().map(|p| p.avance as f32).sum();
        let n = lista.len();
        let max_solape = lista.windows(2).map(|w| w[0].fin.min(w[1].ini) as f32).fold(f32::INFINITY, f32::min);
        let solape = if n > 1 { ((suma - obj) / (n - 1) as f32).clamp(min, max_solape.max(min)) } else { 0. };
        let s = tam / self.m.upem;
        let mut c = Caja::default();
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut pos = 0.;
        let mut w = 0f32;
        for (i, p) in lista.iter().enumerate() {
            let mut g = self.glifo(p.glifo, if i == 0 { texto } else { "" }, tam);
            let [x0, y0, x1, y1] = self.m.caja(p.glifo);
            if vertical {
                lo = lo.min(pos + y0);
                hi = hi.max(pos + y1);
                w = w.max(g.w);
                c.meter(std::mem::take(&mut g), 0., -pos * s);
            } else {
                lo = lo.min(pos + x0);
                hi = hi.max(pos + x1);
                c.h = c.h.max(g.h);
                c.d = c.d.max(g.d);
                c.meter(std::mem::take(&mut g), pos * s, 0.);
            }
            pos += p.avance as f32 - solape;
        }
        if vertical {
            c.w = w;
            c.h = hi * s;
            c.d = -lo * s;
        } else {
            c.w = (pos + solape).max(hi) * s;
        }
        c
    }

    /// Una secuencia ya convertida en átomos, con sus espacios.
    fn hilera(&mut self, mut v: Vec<Atomo>, e: Est) -> Caja {
        // Un binario sin nada a la izquierda, o antes de una relación, es ordinario.
        let mut prev: Option<usize> = None;
        for i in 0..v.len() {
            let Atomo::Caja(c, _) = &v[i] else { continue };
            let c = *c;
            let pc = prev.and_then(|p| if let Atomo::Caja(x, _) = &v[p] { Some(*x) } else { None });
            if c == Clase::Bin && pc.is_none_or(|p| matches!(p, Clase::Bin | Clase::Op | Clase::Rel | Clase::Abre | Clase::Punt)) {
                if let Atomo::Caja(x, _) = &mut v[i] {
                    *x = Clase::Ord;
                }
            }
            if matches!(c, Clase::Rel | Clase::Cierra | Clase::Punt) && pc == Some(Clase::Bin) {
                if let Some(Atomo::Caja(x, _)) = prev.map(|p| &mut v[p]) {
                    *x = Clase::Ord;
                }
            }
            prev = Some(i);
        }
        if let Some(Atomo::Caja(x, _)) = prev.map(|p| &mut v[p]) {
            if *x == Clase::Bin {
                *x = Clase::Ord;
            }
        }
        let mu = self.tam(e) / 18.;
        let mut r = Caja::default();
        let mut ant: Option<Clase> = None;
        let solo = v.len() == 1;
        let mut pegado = false;
        for a in v {
            match a {
                Atomo::Hueco(w) => r.w += w,
                Atomo::Pegado => pegado = true,
                Atomo::Marca => r.marcas.push(r.w),
                Atomo::Caja(c, b) => {
                    if let Some(p) = ant.filter(|p| !std::mem::take(&mut pegado) && !(*p == Clase::Op && b.abre)) {
                        let s = espacio(p, c);
                        if s > 0 || s < 0 && e.grande() {
                            r.w += s.unsigned_abs() as f32 * mu;
                        }
                    }
                    ant = Some(c);
                    r.h = r.h.max(b.h);
                    r.d = r.d.max(b.d);
                    r.ic = b.ic;
                    if solo {
                        r.acento = b.acento.map(|a| a + r.w);
                        r.simple = b.simple;
                    }
                    let x = r.w;
                    r.w += b.w;
                    r.meter(b, x, 0.);
                }
            }
        }
        r
    }
    fn fila(&mut self, f: &Fila, e: Est) -> Caja {
        let a = self.atomos(f, e);
        self.hilera(a, e)
    }
    fn atomos(&mut self, f: &Fila, e: Est) -> Vec<Atomo> {
        let mut v = vec![];
        self.prof += 1;
        if self.prof <= MAX_PROF {
            for x in f {
                self.elem(x, e, &mut v);
            }
        }
        self.prof -= 1;
        v
    }

    fn texto(&mut self, t: &str, est: Estilo, e: Est, v: &mut Vec<Atomo>) {
        if est.normal {
            let c = self.tirada(t, e);
            v.push(Atomo::Caja(Clase::Ord, c));
            return;
        }
        // An upright function name is an operator: thin space before its argument.
        if est.letra == Letra::Recta && crate::sintaxis::es_funcion(t) {
            let c = self.tirada(t, e);
            v.push(Atomo::Caja(Clase::Op, c));
            return;
        }
        let cs: Vec<char> = t.chars().collect();
        let mut i = 0;
        while i < cs.len() {
            let c = cs[i];
            if c == '&' {
                v.push(Atomo::Marca);
                i += 1;
                continue;
            }
            if c == ' ' || c == '\u{2009}' || c == '\u{a0}' {
                v.push(Atomo::Hueco(self.tam(e) * if c == '\u{2009}' { 1. / 6. } else { 0.25 }));
                i += 1;
                continue;
            }
            let mut k = clase(c);
            // La coma entre cifras es decimal.
            if c == ',' && i > 0 && cs[i - 1].is_ascii_digit() && cs.get(i + 1).is_some_and(char::is_ascii_digit) {
                k = Clase::Ord;
            }
            let mut j = i + 1;
            if k == Clase::Ord {
                while j < cs.len() && clase(cs[j]) == Clase::Ord && !matches!(cs[j], ' ' | '\u{2009}' | '\u{a0}' | '&') || j < cs.len() && cs[j] == ',' && cs[j - 1].is_ascii_digit() && cs.get(j + 1).is_some_and(char::is_ascii_digit) {
                    j += 1;
                }
            }
            let s: String = cs[i..j].iter().map(|c| estilizar(signo(*c), est.letra, est.familia)).collect();
            let caja = if k == Clase::Op && e.n == Nivel::D { self.grande(s.chars().next().unwrap_or('∑'), e) } else { self.tirada(&s, e) };
            v.push(Atomo::Caja(k, caja));
            i = j;
        }
    }
    /// Operador grande de una fórmula de párrafo, centrado en el eje.
    fn grande(&mut self, c: char, e: Est) -> Caja {
        let min = if e.n == Nivel::D { self.c(k::OPERADOR_GRANDE_MIN, e) } else { 0. };
        let (mut b, _) = self.vertical(c, min, e);
        {
            let sube = (b.h - b.d) / 2. - self.eje(e);
            for o in &mut b.ord {
                mover(o, 0., sube);
            }
            b.h -= sube;
            b.d += sube;
        }
        b.simple = false;
        b
    }
    fn elem(&mut self, x: &Elem, e: Est, v: &mut Vec<Atomo>) {
        match x {
            Elem::Texto(t, est) => self.texto(t, *est, e, v),
            Elem::Frac { num, den, tipo } => {
                if *tipo == TipoFrac::Lineal {
                    let a = self.fila(num, e);
                    v.push(Atomo::Caja(Clase::Ord, a));
                    let b = self.tirada("/", e);
                    v.push(Atomo::Caja(Clase::Ord, b));
                    let c = self.fila(den, e);
                    v.push(Atomo::Caja(Clase::Ord, c));
                    return;
                }
                let c = self.fraccion(num, den, *tipo, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Indices { base, sub, sup } => {
                let mut a = self.atomos(base, e);
                let (k, b) = match (a.len(), a.pop()) {
                    (1, Some(Atomo::Caja(k, b))) => (k, b),
                    (_, x) => {
                        a.extend(x);
                        let mut b = self.hilera(a, e);
                        b.simple = false;
                        (Clase::Ord, b)
                    }
                };
                let c = self.indices(b, sub.as_ref(), sup.as_ref(), e, false);
                v.push(Atomo::Caja(k, c));
            }
            Elem::Previos { base, sub, sup } => {
                let c = self.previos(base, sub, sup, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Raiz { grado, base } => {
                let c = self.raiz(grado.as_ref(), base, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Nario { op, sub, sup, base, limites, .. } => {
                let o = self.grande(*op, e);
                let debajo = *limites == Limites::Debajo && e.n == Nivel::D;
                let c = if debajo { self.limites(o, sub.as_ref(), sup.as_ref(), e) } else { self.indices(o, sub.as_ref(), sup.as_ref(), e, true) };
                v.push(Atomo::Caja(Clase::Op, c));
                v.extend(self.atomos(base, e));
            }
            Elem::Delim { abre, cierra, sep, partes, crece } => {
                let c = self.delim(abre, cierra, sep, partes, *crece, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Matriz(m) => {
                let c = self.matriz(m, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Ecuaciones(f) => {
                let c = self.ecuaciones(f, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Funcion { nombre, arg } => {
                let n = self.fila(nombre, e);
                v.push(Atomo::Caja(Clase::Op, n));
                let a = self.atomos(arg, e);
                // `sen(x)` va pegado; `sen x`, con un espacio fino.
                if matches!(arg.first(), Some(Elem::Delim { .. })) {
                    v.push(Atomo::Pegado);
                }
                v.extend(a);
            }
            Elem::Acento { chr, base } => {
                let c = self.acento(*chr, base, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Barra { arriba, base } => {
                let b = self.fila(base, e.apretar());
                let c = self.barra(b, *arriba, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Llave { chr, arriba, base } => {
                let c = self.llave(*chr, *arriba, base, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Limite { base, lim, abajo } => {
                let b = self.fila(base, e);
                let (sub, sup) = if *abajo { (Some(lim), None) } else { (None, Some(lim)) };
                let c = self.limites(b, sub, sup, e);
                v.push(Atomo::Caja(Clase::Ord, c));
            }
            Elem::Caja { base, borde } => {
                let mut b = self.fila(base, e);
                if *borde {
                    let p = self.tam(e) * 0.15;
                    let g = self.c(k::RAYA_FRACCION, e).max(0.3);
                    let mut c = Caja { w: b.w + 2. * p, h: b.h + p, d: b.d + p, ..Default::default() };
                    let (x0, y0, x1, y1) = (g / 2., -(b.h + p) + g / 2., b.w + 2. * p - g / 2., b.d + p - g / 2.);
                    c.ord.extend(dibujo::marco(x0, y0, x1 - x0, y1 - y0, g, self.color));
                    c.meter(std::mem::take(&mut b), p, 0.);
                    b = c;
                }
                v.push(Atomo::Caja(Clase::Ord, b));
            }
            Elem::Fantasma(base) => {
                let mut b = self.fila(base, e);
                b.ord.clear();
                v.push(Atomo::Caja(Clase::Ord, b));
            }
        }
    }

    fn fraccion(&mut self, num: &Fila, den: &Fila, tipo: TipoFrac, e: Est) -> Caja {
        let d_ = e.n == Nivel::D;
        let n = self.fila(num, e.num());
        let d = self.fila(den, e.den());
        let eje = self.eje(e);
        if tipo == TipoFrac::Sesgada {
            let hg = self.c(k::SESGADA_HUECO_H, e);
            let vg = self.c(k::SESGADA_HUECO_V, e);
            let (raya, _) = self.vertical('⁄', 0., e);
            let sube = eje + vg / 2. + n.d;
            let baja = d.h - eje + vg / 2.;
            let mut c = Caja { w: n.w + hg + d.w, h: (sube + n.h).max(raya.h), d: (baja + d.d).max(raya.d), ..Default::default() };
            let rw = raya.w;
            c.meter(n.clone(), 0., -sube);
            c.meter(raya, n.w + (hg - rw) / 2., 0.);
            c.meter(d, n.w + hg, baja);
            return c;
        }
        let (mut sube, mut baja);
        let mut raya = 0.;
        if tipo == TipoFrac::Barra {
            raya = self.c(k::RAYA_FRACCION, e).max(0.25);
            sube = self.c(if d_ { k::NUM_SUBE_D } else { k::NUM_SUBE }, e);
            baja = self.c(if d_ { k::DEN_BAJA_D } else { k::DEN_BAJA }, e);
            let gn = self.c(if d_ { k::NUM_HUECO_D } else { k::NUM_HUECO }, e);
            let gd = self.c(if d_ { k::DEN_HUECO_D } else { k::DEN_HUECO }, e);
            sube = sube.max(eje + raya / 2. + gn + n.d);
            baja = baja.max(gd + raya / 2. - eje + d.h);
        } else {
            sube = self.c(if d_ { k::PILA_ARRIBA_D } else { k::PILA_ARRIBA }, e);
            baja = self.c(if d_ { k::PILA_ABAJO_D } else { k::PILA_ABAJO }, e);
            let g = self.c(if d_ { k::PILA_HUECO_D } else { k::PILA_HUECO }, e);
            let hay = (sube - n.d) - (d.h - baja);
            if hay < g {
                sube += (g - hay) / 2.;
                baja += (g - hay) / 2.;
            }
        }
        let margen = self.tam(e) * 0.1;
        let w = n.w.max(d.w) + 2. * margen;
        let mut c = Caja { w, h: sube + n.h, d: baja + d.d, ..Default::default() };
        if raya > 0. {
            c.ord.push(Orden::Rect { x: margen * 0.6, y: -(eje + raya / 2.), w: w - 1.2 * margen, h: raya, color: self.color });
        }
        let (nw, dw) = (n.w, d.w);
        c.meter(n, (w - nw) / 2., -sube);
        c.meter(d, (w - dw) / 2., baja);
        c
    }

    /// Índices a la derecha de `b`. `op`: la base es un operador grande.
    fn indices(&mut self, b: Caja, sub: Option<&Fila>, sup: Option<&Fila>, e: Est, op: bool) -> Caja {
        if sub.is_none() && sup.is_none() {
            return b;
        }
        let sp = sup.map(|f| self.fila(f, e.sup()));
        let sb = sub.map(|f| self.fila(f, e.sub()));
        let (mut u, mut v) = (0f32, 0f32);
        if let Some(p) = &sp {
            u = self.c(if e.apretado { k::SUP_SUBE_APRETADO } else { k::SUP_SUBE }, e).max(p.d + self.c(k::SUP_FONDO_MIN, e));
            if !b.simple {
                u = u.max(b.h - self.c(k::SUP_CAIDA_MAX, e.sup()));
            }
        }
        if let Some(s) = &sb {
            v = self.c(k::SUB_BAJA, e).max(s.h - self.c(k::SUB_TOPE_MAX, e));
            if !b.simple {
                v = v.max(b.d + self.c(k::SUB_CAIDA_MIN, e.sub()));
            }
        }
        if let (Some(p), Some(s)) = (&sp, &sb) {
            let hueco = (u - p.d) - (s.h - v);
            let min = self.c(k::SUBSUP_HUECO_MIN, e);
            if hueco < min {
                v += min - hueco;
                let k = self.c(k::SUP_FONDO_MAX_CON_SUB, e) - (u - p.d);
                if k > 0. {
                    u += k;
                    v -= k;
                }
            }
        }
        let (xp, xs) = if op { (b.w, b.w - b.ic) } else { (b.w + b.ic, b.w) };
        let tras = self.c(k::ESPACIO_TRAS_INDICE, e);
        let mut c = Caja { w: b.w, h: b.h, d: b.d, ..Default::default() };
        if let Some(p) = sp {
            c.w = c.w.max(xp + p.w);
            c.h = c.h.max(u + p.h);
            c.meter(p, xp, -u);
        }
        if let Some(s) = sb {
            c.w = c.w.max(xs + s.w);
            c.d = c.d.max(v + s.d);
            c.meter(s, xs, v);
        }
        c.w += tras;
        c.meter(b, 0., 0.);
        c
    }
    fn previos(&mut self, base: &Fila, sub: &Fila, sup: &Fila, e: Est) -> Caja {
        let b = self.fila(base, e);
        let p = self.fila(sup, e.sup());
        let s = self.fila(sub, e.sub());
        let u = self.c(if e.apretado { k::SUP_SUBE_APRETADO } else { k::SUP_SUBE }, e).max(p.d + self.c(k::SUP_FONDO_MIN, e));
        let mut v = self.c(k::SUB_BAJA, e).max(s.h - self.c(k::SUB_TOPE_MAX, e));
        let hueco = (u - p.d) - (s.h - v);
        let min = self.c(k::SUBSUP_HUECO_MIN, e);
        if hueco < min && !sup.is_empty() && !sub.is_empty() {
            v += min - hueco;
        }
        let ancho = p.w.max(s.w) + self.c(k::ESPACIO_TRAS_INDICE, e);
        let mut c = Caja { w: ancho + b.w, h: b.h.max(u + p.h), d: b.d.max(v + s.d), ..Default::default() };
        let (pw, sw) = (p.w, s.w);
        c.meter(p, ancho - pw, -u);
        c.meter(s, ancho - sw, v);
        c.meter(b, ancho, 0.);
        c
    }
    /// Límites encima y debajo, centrados.
    fn limites(&mut self, b: Caja, sub: Option<&Fila>, sup: Option<&Fila>, e: Est) -> Caja {
        let sp = sup.map(|f| self.fila(f, e.sup()));
        let sb = sub.map(|f| self.fila(f, e.sub()));
        let w = b.w.max(sp.as_ref().map_or(0., |x| x.w)).max(sb.as_ref().map_or(0., |x| x.w));
        let mut c = Caja { w, h: b.h, d: b.d, ..Default::default() };
        let ic = b.ic;
        if let Some(p) = sp {
            let u = b.h + self.c(k::LIM_ARRIBA_SUBE, e).max(self.c(k::LIM_ARRIBA_HUECO, e) + p.d);
            c.h = u + p.h;
            let pw = p.w;
            c.meter(p, (w - pw) / 2. + ic / 2., -u);
        }
        if let Some(s) = sb {
            let v = b.d + self.c(k::LIM_ABAJO_BAJA, e).max(self.c(k::LIM_ABAJO_HUECO, e) + s.h);
            c.d = v + s.d;
            let sw = s.w;
            c.meter(s, (w - sw) / 2. - ic / 2., v);
        }
        let bw = b.w;
        c.meter(b, (w - bw) / 2., 0.);
        c
    }
    fn raiz(&mut self, grado: Option<&Fila>, base: &Fila, e: Est) -> Caja {
        let b = self.fila(base, e.apretar());
        let raya = self.c(k::RAIZ_RAYA, e).max(0.25);
        let mut hueco = self.c(if e.n == Nivel::D { k::RAIZ_HUECO_D } else { k::RAIZ_HUECO }, e);
        let extra = self.c(k::RAIZ_EXTRA, e);
        let obj = b.h + b.d + hueco + raya;
        let (mut r, _) = self.vertical('√', obj, e);
        let alto = r.h + r.d;
        if alto > obj {
            hueco += (alto - obj) / 2.;
        }
        let tope = b.h + hueco + raya;
        // El signo se sube hasta que su punta toque la raya.
        let sube = tope - r.h;
        for o in &mut r.ord {
            mover(o, 0., -sube);
        }
        let fondo = alto - tope;
        let mut x = 0.;
        let mut c = Caja::default();
        if let Some(g) = grado.filter(|g| !g.is_empty()) {
            let dg = self.fila(g, Est { n: Nivel::SS, apretado: true });
            let antes = self.c(k::RAIZ_ANTES_GRADO, e);
            let tras = self.c(k::RAIZ_TRAS_GRADO, e);
            let sube_g = self.m.k(k::RAIZ_SUBE_GRADO) / 100. * alto - fondo;
            c.h = c.h.max(sube_g + dg.h);
            let w = dg.w;
            c.meter(dg, antes, -sube_g);
            x = (antes + w + tras).max(0.);
        }
        let rw = r.w;
        c.meter(r, x, 0.);
        x += rw;
        c.ord.push(Orden::Rect { x: x - raya * 0.1, y: -tope, w: b.w + raya * 0.1, h: raya, color: self.color });
        c.w = x + b.w;
        c.h = c.h.max(tope + extra);
        c.d = b.d.max(fondo);
        c.meter(b, x, 0.);
        c
    }
    fn delim(&mut self, abre: &str, cierra: &str, sep: &str, partes: &[Fila], crece: bool, e: Est) -> Caja {
        let cajas: Vec<Caja> = partes.iter().map(|p| self.fila(p, e)).collect();
        let (h, d) = cajas.iter().fold((0f32, 0f32), |a, c| (a.0.max(c.h), a.1.max(c.d)));
        let eje = self.eje(e);
        let obj = if crece {
            let delta = (h - eje).max(d + eje);
            (2. * delta * 0.901).max(2. * delta - 0.5 * self.tam(e))
        } else {
            0.
        };
        let signo = |s: &str, m: &mut Self| -> Option<Caja> {
            let c = s.chars().next()?;
            let (mut g, crecido) = m.vertical(c, obj, e);
            if crecido {
                let baja = (g.h - g.d) / 2. - eje;
                for o in &mut g.ord {
                    mover(o, 0., baja);
                }
                g.h -= baja;
                g.d += baja;
            }
            Some(g)
        };
        let mut r = Caja::default();
        let vacio = self.tam(e) * 0.12;
        let poner = |r: &mut Caja, g: Option<Caja>, w_vacio: f32| match g {
            Some(g) => {
                r.h = r.h.max(g.h);
                r.d = r.d.max(g.d);
                let x = r.w;
                r.w += g.w;
                r.meter(g, x, 0.);
            }
            None => r.w += w_vacio,
        };
        let a = signo(abre, self);
        poner(&mut r, a, vacio);
        let n = cajas.len();
        for (i, c) in cajas.into_iter().enumerate() {
            if i > 0 {
                let s = signo(sep, self);
                poner(&mut r, s, 0.);
            }
            poner(&mut r, Some(c), 0.);
        }
        if n == 0 {
            r.w += vacio;
        }
        let z = signo(cierra, self);
        poner(&mut r, z, vacio);
        r.abre = !abre.is_empty();
        r
    }
    fn matriz(&mut self, m: &[Vec<Fila>], e: Est) -> Caja {
        let est = if e.n == Nivel::D { Est { n: Nivel::T, ..e } } else { e };
        let celdas: Vec<Vec<Caja>> = m.iter().take(200).map(|f| f.iter().take(100).map(|c| self.fila(c, est)).collect()).collect();
        let t = self.tam(e);
        let cols = celdas.iter().map(Vec::len).max().unwrap_or(0);
        let mut anchos = vec![0f32; cols];
        for f in &celdas {
            for (i, c) in f.iter().enumerate() {
                anchos[i] = anchos[i].max(c.w);
            }
        }
        let filas: Vec<(f32, f32)> = celdas.iter().map(|f| f.iter().fold((0.7 * t, 0.3 * t), |a, c| (a.0.max(c.h), a.1.max(c.d)))).collect();
        let entre_f = 0.2 * t;
        let entre_c = 0.8 * t;
        let alto: f32 = filas.iter().map(|f| f.0 + f.1).sum::<f32>() + entre_f * filas.len().saturating_sub(1) as f32;
        let ancho: f32 = anchos.iter().sum::<f32>() + entre_c * cols.saturating_sub(1) as f32;
        let eje = self.eje(e);
        let arriba = alto / 2. + eje;
        let mut r = Caja { w: ancho, h: arriba, d: alto - arriba, ..Default::default() };
        let mut y = -arriba;
        for (f, (fh, fd)) in celdas.into_iter().zip(&filas) {
            y += fh;
            let mut x = 0.;
            for (i, c) in f.into_iter().enumerate() {
                let w = c.w;
                r.meter(c, x + (anchos[i] - w) / 2., y);
                x += anchos[i] + entre_c;
            }
            y += fd + entre_f;
        }
        r
    }
    fn ecuaciones(&mut self, v: &[Fila], e: Est) -> Caja {
        // Las filas se alinean en su primer `&`; las que no tienen, centradas.
        let filas: Vec<Caja> = v.iter().take(500).map(|f| self.fila(f, e)).collect();
        let izq = filas.iter().filter_map(|c| c.marcas.first().copied()).fold(0f32, f32::max);
        let der = filas.iter().filter_map(|c| c.marcas.first().map(|m| c.w - m)).fold(0f32, f32::max);
        let ancho = filas.iter().map(|c| c.w).fold(izq + der, f32::max);
        let t = self.tam(e);
        let entre = 0.25 * t;
        let medidas: Vec<(f32, f32)> = filas.iter().map(|c| (c.h.max(0.75 * t), c.d.max(0.3 * t))).collect();
        let alto: f32 = medidas.iter().map(|f| f.0 + f.1).sum::<f32>() + entre * medidas.len().saturating_sub(1) as f32;
        let arriba = alto / 2. + self.eje(e);
        let mut r = Caja { w: ancho, h: arriba, d: alto - arriba, ..Default::default() };
        let mut y = -arriba;
        for (c, (fh, fd)) in filas.into_iter().zip(&medidas) {
            y += fh;
            let x = match c.marcas.first() {
                Some(m) => izq - m,
                None => (ancho - c.w) / 2.,
            };
            r.meter(c, x, y);
            y += fd + entre;
        }
        r
    }
    fn acento(&mut self, chr: char, base: &Fila, e: Est) -> Caja {
        let b = self.fila(base, e.apretar());
        let c = combinante(chr);
        let g = self.m.glifo(c);
        if g == 0 {
            // Sin el acento en la fuente: una raya, que es lo más corriente.
            return self.barra(b, true, e);
        }
        let s = self.u(e);
        let ancho_glifo = {
            let [x0, _, x1, _] = self.m.caja(g);
            (x1 - x0) * s
        };
        let mut a = if b.w > ancho_glifo * 1.4 && !b.simple { self.horizontal(c, b.w, e) } else { self.glifo(g, &c.to_string(), self.tam(e)) };
        // El acento se apoya donde dice la fuente; si no, en el centro.
        let id = match a.ord.first() {
            Some(Orden::Texto { forma, .. }) => forma.glifos.first().map_or(g, |x| x.id),
            _ => g,
        };
        let [x0, _, x1, y1] = self.m.caja(id);
        let punto_a = self.m.acento(id).map_or((x0 + x1) / 2. * s, |v| v * s);
        let punto_a = if a.ord.len() > 1 { a.w / 2. } else { punto_a };
        let punto_b = b.acento.unwrap_or(b.w / 2. + if b.simple { b.ic / 2. } else { 0. });
        let sube = (b.h - self.c(k::ALTO_BASE_ACENTO, e)).max(0.);
        let alto = if a.ord.len() > 1 { a.h } else { y1 * s };
        let mut r = Caja { w: b.w, h: b.h.max(sube + alto), d: b.d, ic: b.ic, simple: false, ..Default::default() };
        for o in &mut a.ord {
            mover(o, punto_b - punto_a, -sube);
        }
        r.ord.append(&mut a.ord);
        r.meter(b, 0., 0.);
        r
    }
    fn barra(&mut self, b: Caja, arriba: bool, e: Est) -> Caja {
        let mut c = Caja { w: b.w, h: b.h, d: b.d, ic: b.ic, ..Default::default() };
        if arriba {
            let hueco = self.c(k::SOBRE_HUECO, e);
            let g = self.c(k::SOBRE_RAYA, e).max(0.25);
            c.ord.push(Orden::Rect { x: 0., y: -(b.h + hueco + g), w: b.w, h: g, color: self.color });
            c.h = b.h + hueco + g + self.c(k::SOBRE_EXTRA, e);
        } else {
            let hueco = self.c(k::BAJO_HUECO, e);
            let g = self.c(k::BAJO_RAYA, e).max(0.25);
            c.ord.push(Orden::Rect { x: 0., y: b.d + hueco, w: b.w, h: g, color: self.color });
            c.d = b.d + hueco + g + self.c(k::BAJO_EXTRA, e);
        }
        c.meter(b, 0., 0.);
        c
    }
    fn llave(&mut self, chr: char, arriba: bool, base: &Fila, e: Est) -> Caja {
        let b = self.fila(base, e);
        let l = self.horizontal(chr, b.w, e);
        let hueco = self.tam(e) * 0.1;
        let mut c = Caja { w: b.w.max(l.w), h: b.h, d: b.d, ..Default::default() };
        let (bw, lw) = (b.w, l.w);
        let w = c.w;
        if arriba {
            let y = b.h + hueco + l.d;
            c.h = y + l.h;
            c.meter(l, (w - lw) / 2., -y);
        } else {
            let y = b.d + hueco + l.h;
            c.d = y + l.d;
            c.meter(l, (w - lw) / 2., y);
        }
        c.meter(b, (w - bw) / 2., 0.);
        c
    }
}

type Clave = (u64, u32, u32, bool);
static HECHAS: Mutex<Option<HashMap<Clave, Arc<Dibujada>>>> = Mutex::new(None);

/// Maqueta una ecuación con letra de `tam` puntos. Lo ya hecho se guarda: solo se rehace si cambia.
pub fn maquetar(ec: &Ecuacion, tam: f32, color: Color, f: &mut Fuentes) -> Arc<Dibujada> {
    let tam = match ec.medios_puntos {
        Some(m) => m as f32 / 2.,
        None => tam,
    }
    .clamp(1., 400.);
    let clave = (ec.clave(), tam.to_bits(), color, ec.bloque);
    if let Some(d) = HECHAS.lock().ok().and_then(|m| m.as_ref()?.get(&clave).cloned()) {
        return d;
    }
    let m = fuente(f);
    let mut mq = M { f, m: &m, tam, color, prof: 0 };
    let e = Est { n: if ec.bloque { Nivel::D } else { Nivel::T }, apretado: false };
    let c = mq.fila(&ec.raiz, e);
    let d = Arc::new(Dibujada { ancho: c.w.max(0.), alto: c.h.max(0.), prof: c.d.max(0.), ordenes: c.ord });
    if let Ok(mut g) = HECHAS.lock() {
        let m = g.get_or_insert_with(HashMap::new);
        if m.len() > 5000 {
            m.clear();
        }
        m.insert(clave, d.clone());
    }
    d
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::sintaxis;

    fn hacer(s: &str, bloque: bool) -> Arc<Dibujada> {
        let mut f = Fuentes::default();
        maquetar(&Ecuacion::nueva(sintaxis::leer(s), bloque), 12., 0, &mut f)
    }
    #[test]
    fn medidas_razonables() {
        let x = hacer("x", false);
        assert!(x.ancho > 3. && x.ancho < 12., "{x:?}");
        let fr = hacer("{a} over {b}", false);
        assert!(fr.alto > x.alto && fr.prof > x.prof);
        // En párrafo, más grande.
        let fd = hacer("{a} over {b}", true);
        assert!(fd.alto > fr.alto);
        let s = hacer("sum from{i=1} to{n} i", true);
        assert!(s.alto > 15. && s.prof > 8., "{} {}", s.alto, s.prof);
        let p = hacer("left( {a} over {b} right)", true);
        assert!(p.alto >= fd.alto, "{} {}", p.alto, fd.alto);
        let r = hacer("sqrt{x^2 + 1}", false);
        assert!(r.alto > x.alto);
        // Espacio alrededor del igual.
        let a = hacer("a=b", false);
        let b = hacer("ab", false);
        assert!(a.ancho > b.ancho + 3.);
    }
    #[test]
    fn todo_lo_que_se_lee_se_dibuja() {
        for s in [
            "matrix{a # b ## c # d}",
            "stack{x &= 1 # y + 2 &= 3}",
            "nroot{3}{x}",
            "hat a + widehat{abc} + vec v + overline{z} + underline w",
            "{a + b} overbrace {n} + {c} underbrace {m}",
            "lim from{n toward infinity} x_n",
            "x lsub 1 lsup 2",
            "binom n k + a wideslash b",
            "int from 0 to 1 f(x) dx + iint + lint",
            "left lbrace matrix{1 # x ## 0 # y} right none",
            "abs{x} + norm{v} + left langle a mline b right rangle",
            "\"texto\" bold x font sans y setR phantom{q}",
            "sin x + cos(x) + func max {a, b}",
        ] {
            let d = hacer(s, true);
            assert!(d.ancho > 0. && !d.ordenes.is_empty(), "{s}");
            assert!(d.ordenes.iter().all(|o| match o {
                Orden::Texto { x, y, .. } => x.is_finite() && y.is_finite(),
                Orden::Rect { x, y, w, h, .. } => x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite(),
                _ => true,
            }), "{s}");
        }
    }
    #[test]
    fn la_cache_devuelve_lo_mismo() {
        let a = hacer("x^2 + y^2", false);
        let b = hacer("x^2 + y^2", false);
        assert!(Arc::ptr_eq(&a, &b));
    }
    #[test]
    fn crece_lo_que_hace_falta() {
        // Un paréntesis alrededor de una matriz alta se monta por piezas.
        let d = hacer("left( matrix{1 ## 2 ## 3 ## 4 ## 5 ## 6} right)", true);
        assert!(d.alto + d.prof > 60., "{} {}", d.alto, d.prof);
    }
}
