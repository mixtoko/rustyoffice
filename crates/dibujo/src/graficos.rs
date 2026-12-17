//! Dibujo de gráficos a partir de sus datos guardados.
use crate::{Cara, Color, Fuentes, Orden, Patron};
use ooxml::formato::Formato;
use ooxml::grafico::{Apilado, Grafico, Grupo, Pos, Serie, Tipo};
use ooxml::tema::{mezclar, tintar};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

const GRIS: Color = 0x595959;
const REJA: Color = 0xD9D9D9;

struct D<'a> {
    o: Vec<Orden>,
    f: &'a mut Fuentes,
    c: Arc<Cara>,
    n: Arc<Cara>,
    /// Tamaño de letra normal.
    t: f32,
}
#[derive(Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl D<'_> {
    fn ancho(&mut self, s: &str, t: f32) -> f32 {
        let c = self.c.clone();
        self.f.ancho(&c, s) * t
    }
    /// `ancla`: 0 izquierda, 0.5 centro, 1 derecha.
    fn texto(&mut self, s: &str, x: f32, y: f32, t: f32, ancla: f32, color: Color, negrita: bool) {
        let c = if negrita { self.n.clone() } else { self.c.clone() };
        let forma = self.f.formar(&c, s);
        let x = x - forma.ancho * t * ancla;
        self.o.push(Orden::Texto { x, y, tam: t, color, forma, giro: 0. });
    }
    fn vertical(&mut self, s: &str, x: f32, y: f32, t: f32) {
        let forma = self.f.formar(&self.c.clone(), s);
        let y = y + forma.ancho * t / 2.;
        self.o.push(Orden::Texto { x, y, tam: t, color: GRIS, forma, giro: 90. });
    }
    fn linea(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, g: f32, color: Color) {
        self.o.push(Orden::Linea { x0, y0, x1, y1, grosor: g, color, patron: Patron::Continuo });
    }
    fn recortar(&mut self, s: &str, t: f32, max: f32) -> String {
        if self.ancho(s, t) <= max {
            return s.into();
        }
        let mut v: Vec<char> = s.chars().take(200).collect();
        while v.len() > 1 {
            v.pop();
            let p: String = v.iter().collect::<String>() + "…";
            if self.ancho(&p, t) <= max {
                return p;
            }
        }
        String::new()
    }
}

fn color(g: &Grafico, s: &Serie, i: usize) -> Color {
    s.color.unwrap_or_else(|| ciclo(g, i))
}
fn ciclo(g: &Grafico, i: usize) -> Color {
    let n = g.colores.len().max(1);
    let c = g.colores.get(i % n).copied().unwrap_or(0x4472C4);
    match i / n % 3 {
        0 => c,
        1 => tintar(c, -0.4),
        _ => tintar(c, 0.4),
    }
}

/// Límites y paso redondos para un eje.
pub fn escala(min: f64, max: f64, fijo: (Option<f64>, Option<f64>), marcas: f64) -> (f64, f64, f64) {
    let (mut a, mut b) = (min, max);
    if !(a.is_finite() && b.is_finite()) || a > b {
        (a, b) = (0., 1.);
    }
    // El eje empieza en cero salvo que los datos estén muy concentrados.
    if a > 0. && (b - a) > b * 0.16667 {
        a = 0.;
    }
    if b < 0. && (b - a) > -a * 0.16667 {
        b = 0.;
    }
    a = fijo.0.unwrap_or(a);
    b = fijo.1.unwrap_or(b);
    if b <= a {
        b = a + if a == 0. { 1. } else { a.abs() };
    }
    let bruto = (b - a) / marcas.max(1.);
    let p = 10f64.powf(bruto.log10().floor());
    let paso = [1., 2., 5., 10.].into_iter().map(|k| k * p).find(|k| *k >= bruto * 0.999).unwrap_or(p * 10.);
    let a2 = if fijo.0.is_some() { a } else { (a / paso).floor() * paso };
    let b2 = if fijo.1.is_some() {
        b
    } else {
        let t = (b / paso).ceil() * paso;
        if t - b < paso * 0.05 && b != 0. { t + paso } else { t }
    };
    (a2, b2, paso)
}

fn num_cats(g: &Grupo) -> usize {
    g.series.iter().map(|s| s.valores.len().max(s.categorias.len())).max().unwrap_or(0)
}

/// Valores inicial y final de cada punto, ya apilados.
fn apilar(g: &Grupo, n: usize) -> Vec<Vec<Option<(f64, f64)>>> {
    let tot: Vec<f64> = (0..n)
        .map(|i| g.series.iter().filter_map(|s| s.valores.get(i).copied().flatten()).map(f64::abs).sum())
        .collect();
    let (mut pos, mut neg) = (vec![0f64; n], vec![0f64; n]);
    g.series
        .iter()
        .map(|s| {
            (0..n)
                .map(|i| {
                    let mut v = s.valores.get(i).copied().flatten()?;
                    if g.apilado == Apilado::No {
                        return Some((0., v));
                    }
                    if g.apilado == Apilado::Pct {
                        v = if tot[i] > 0. { v / tot[i] } else { 0. };
                    }
                    let b = if v >= 0. || g.tipo == Tipo::Area { &mut pos[i] } else { &mut neg[i] };
                    let a = *b;
                    *b += v;
                    Some((a, *b))
                })
                .collect()
        })
        .collect()
}

pub fn dibujar(g: &Grafico, x: f32, y: f32, w: f32, h: f32, f: &mut Fuentes) -> Vec<Orden> {
    let mut o = dibujar_gris(g, x, y, w, h, f);
    if let Some(c) = g.texto {
        for q in &mut o {
            if let Orden::Texto { color, .. } = q {
                if *color == GRIS {
                    *color = c;
                }
            }
        }
    }
    o
}
fn dibujar_gris(g: &Grafico, x: f32, y: f32, w: f32, h: f32, f: &mut Fuentes) -> Vec<Orden> {
    let (c, n) = (f.buscar("Carlito", false, false), f.buscar("Carlito", true, false));
    let t = (w.min(h) / 22.).clamp(7., 12.);
    let mut d = D { o: vec![], f, c, n, t };
    d.o.push(Orden::Recorte { x, y, w: w + 1., h: h + 1. });
    if !g.transparente {
        d.o.push(Orden::Rect { x, y, w, h, color: 0xFFFFFF });
    }
    if !g.transparente {
        d.o.extend(crate::marco(x, y, w, h, 1., REJA));
    }
    let m = t * 0.8;
    let mut a = Area { x: x + m, y: y + m, w: w - 2. * m, h: h - 2. * m };
    let unico = g.grupos.len() == 1 && g.grupos[0].series.len() == 1;
    let titulo = g.titulo.clone().or_else(|| unico.then(|| g.grupos[0].series[0].nombre.clone())).filter(|t| !t.is_empty());
    if let Some(s) = titulo {
        let tt = t * 1.4;
        for l in s.lines().take(3) {
            let l = d.recortar(l, tt, a.w);
            d.texto(&l, a.x + a.w / 2., a.y + tt, tt, 0.5, GRIS, false);
            a.y += tt * 1.3;
            a.h -= tt * 1.3;
        }
        a.y += t * 0.4;
        a.h -= t * 0.4;
    }
    let circular = g.grupos.iter().find(|q| matches!(q.tipo, Tipo::Circular { .. }));
    if let Some(p) = g.leyenda {
        let mut e: Vec<(String, Color)> = vec![];
        if let Some(q) = circular {
            if let Some(s) = q.series.first() {
                for i in 0..num_cats(q).min(60) {
                    let c = s.colores_punto.iter().find(|k| k.0 == i).map_or_else(|| ciclo(g, i), |k| k.1);
                    e.push((s.categorias.get(i).cloned().unwrap_or_else(|| (i + 1).to_string()), c));
                }
            }
        } else {
            for (i, s) in g.grupos.iter().flat_map(|q| &q.series).enumerate().take(60) {
                let nom = if s.nombre.is_empty() { format!("Serie {}", i + 1) } else { s.nombre.clone() };
                e.push((nom, color(g, s, i)));
            }
        }
        leyenda(&mut d, &mut a, p, &e);
    }
    if a.w > t * 3. && a.h > t * 3. {
        match circular {
            Some(q) => pastel(&mut d, g, q, a),
            None => ejes(&mut d, g, a),
        }
    }
    d.o.push(Orden::FinRecorte);
    d.o
}

fn leyenda(d: &mut D, a: &mut Area, p: Pos, e: &[(String, Color)]) {
    let t = d.t;
    let lado = matches!(p, Pos::Derecha | Pos::Izquierda);
    let max = if lado { a.w * 0.33 } else { a.w };
    let e: Vec<(String, Color, f32)> = e
        .iter()
        .map(|(s, c)| {
            let s = d.recortar(s, t, max - t * 1.6);
            let an = d.ancho(&s, t) + t * 2.2;
            (s, *c, an)
        })
        .collect();
    let muestra = |d: &mut D, x: f32, y: f32, s: &str, c: Color| {
        d.o.push(Orden::Rect { x, y: y - t * 0.6, w: t * 0.6, h: t * 0.6, color: c });
        d.texto(s, x + t, y, t, 0., GRIS, false);
    };
    if lado {
        let an = e.iter().map(|x| x.2).fold(0., f32::max);
        let alto = t * 1.5;
        let caben = ((a.h / alto) as usize).max(1);
        let x = if p == Pos::Derecha { a.x + a.w - an + t } else { a.x };
        let mut y = a.y + (a.h - e.len().min(caben) as f32 * alto) / 2. + t;
        for (s, c, _) in e.iter().take(caben) {
            muestra(d, x, y, s, *c);
            y += alto;
        }
        a.w -= an;
        if p == Pos::Izquierda {
            a.x += an;
        }
    } else {
        let mut filas: Vec<Vec<&(String, Color, f32)>> = vec![vec![]];
        let mut x = 0.;
        for k in &e {
            if x + k.2 > a.w && x > 0. {
                filas.push(vec![]);
                x = 0.;
            }
            x += k.2;
            filas.last_mut().unwrap().push(k);
        }
        filas.truncate(((a.h * 0.3 / (t * 1.5)) as usize).max(1));
        let alto = filas.len() as f32 * t * 1.5 + t * 0.3;
        let mut y = if p == Pos::Abajo { a.y + a.h - alto + t * 1.3 } else { a.y + t };
        for f in filas {
            let mut x = a.x + (a.w - f.iter().map(|k| k.2).sum::<f32>()) / 2.;
            for k in f {
                muestra(d, x, y, &k.0, k.1);
                x += k.2;
            }
            y += t * 1.5;
        }
        a.h -= alto;
        if p == Pos::Arriba {
            a.y += alto;
        }
    }
}

/// Ángulos (en vueltas) de cada porción; suman 1.
pub fn porciones(s: &Serie) -> Vec<f64> {
    let v: Vec<f64> = s.valores.iter().map(|v| v.unwrap_or(0.).abs()).collect();
    let tot: f64 = v.iter().sum();
    if tot > 0. { v.iter().map(|x| x / tot).collect() } else { vec![] }
}

fn pastel(d: &mut D, g: &Grafico, q: &Grupo, a: Area) {
    let Some(s) = q.series.first() else { return };
    let hueco = q.tipo == Tipo::Circular { hueco: true };
    let r = a.w.min(a.h) / 2. * 0.92;
    let (cx, cy) = (a.x + a.w / 2., a.y + a.h / 2.);
    let ri = if hueco { r * 0.55 } else { 0. };
    let mut ini = -PI / 2.;
    for (i, k) in porciones(s).into_iter().enumerate() {
        let ang = k as f32 * TAU;
        if ang <= 0. {
            continue;
        }
        let fin = ini + ang;
        let n = ((ang * r / 4.).ceil() as usize).clamp(2, 200);
        let punto = |t: f32, r: f32| (cx + r * t.cos(), cy + r * t.sin());
        let mut p: Vec<_> = (0..=n).map(|j| punto(ini + ang * j as f32 / n as f32, r)).collect();
        if hueco {
            p.extend((0..=n).rev().map(|j| punto(ini + ang * j as f32 / n as f32, ri)));
        } else {
            p.push((cx, cy));
        }
        let c = s.colores_punto.iter().find(|x| x.0 == i).map_or_else(|| ciclo(g, i), |x| x.1);
        d.o.push(Orden::Poligono { puntos: p, color: c });
        let (b1, b2) = (punto(ini, r), punto(ini, ri));
        d.linea(b2.0, b2.1, b1.0, b1.1, 1., 0xFFFFFF);
        if s.etiquetas && k > 0.03 {
            let m = punto(ini + ang / 2., if hueco { (r + ri) / 2. } else { r * 0.68 });
            d.texto(&format!("{:.0} %", k * 100.), m.0, m.1 + d.t * 0.35, d.t, 0.5, contraste(c), true);
        }
        ini = fin;
    }
}

pub fn contraste(c: Color) -> Color {
    let l = (c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114;
    if l > 150_000 { 0x262626 } else { 0xFFFFFF }
}

fn ejes(d: &mut D, g: &Grafico, mut a: Area) {
    let t = d.t;
    if g.grupos.is_empty() {
        d.texto("Gráfico no compatible", a.x + a.w / 2., a.y + a.h / 2., t, 0.5, GRIS, false);
        return;
    }
    let horizontal = g.grupos.iter().any(|q| q.tipo == Tipo::Barras { horizontal: true });
    let dispersion = g.grupos.iter().all(|q| q.tipo == Tipo::Dispersion);
    let n = g.grupos.iter().map(num_cats).max().unwrap_or(0).max(1);
    let datos: Vec<_> = g.grupos.iter().map(|q| apilar(q, n)).collect();
    let (mut mn, mut mx) = (f64::MAX, f64::MIN);
    for (q, v) in g.grupos.iter().zip(&datos) {
        for p in v.iter().flatten().flatten() {
            mn = mn.min(p.1);
            mx = mx.max(p.1);
        }
        if !matches!(q.tipo, Tipo::Lineas | Tipo::Dispersion) {
            mn = mn.min(0.);
            mx = mx.max(0.);
        }
    }
    let pct = g.grupos.iter().any(|q| q.apilado == Apilado::Pct);
    let largo = if horizontal { a.w } else { a.h };
    let marcas = (largo / (t * if horizontal { 5. } else { 2.6 })).clamp(2., 10.) as f64;
    let fijo = if pct { (g.min.or((mn >= 0.).then_some(0.)), g.max.or(Some(1.))) } else { (g.min, g.max) };
    let (v0, v1, paso) = escala(mn, mx, fijo, marcas);
    let fmt = match &g.formato_val {
        Some(c) if !c.eq_ignore_ascii_case("general") => Formato::analizar(c),
        _ if pct => Formato::analizar("0%"),
        _ => Formato::analizar("General"),
    };
    let num_marcas = (((v1 - v0) / paso + 1e-6).floor() as usize).min(100);
    let marca = |i: usize| v0 + paso * i as f64;
    let etiq: Vec<String> = (0..=num_marcas)
        .map(|i| {
            let v = marca(i);
            fmt.numero(if v.abs() < paso * 1e-9 { 0. } else { v }, false).texto.trim().to_string()
        })
        .collect();
    if let Some(s) = &g.titulo_cat {
        let s = d.recortar(s, t, if horizontal { a.h } else { a.w });
        if horizontal {
            d.vertical(&s, a.x + t, a.y + a.h / 2., t);
            a.x += t * 1.6;
            a.w -= t * 1.6;
        } else {
            d.texto(&s, a.x + a.w / 2., a.y + a.h - t * 0.2, t, 0.5, GRIS, false);
            a.h -= t * 1.6;
        }
    }
    if let Some(s) = &g.titulo_val {
        let s = d.recortar(s, t, if horizontal { a.w } else { a.h });
        if horizontal {
            d.texto(&s, a.x + a.w / 2., a.y + a.h - t * 0.2, t, 0.5, GRIS, false);
            a.h -= t * 1.6;
        } else {
            d.vertical(&s, a.x + t, a.y + a.h / 2., t);
            a.x += t * 1.6;
            a.w -= t * 1.6;
        }
    }
    let cats: Vec<String> = (0..n)
        .map(|i| {
            g.grupos
                .iter()
                .flat_map(|q| &q.series)
                .find_map(|s| s.categorias.get(i).filter(|c| !c.is_empty()).cloned())
                .unwrap_or_else(|| (i + 1).to_string())
        })
        .collect();
    let (mut x0v, mut x1v, mut xpaso) = (0., 1., 1.);
    if dispersion {
        let xs = || g.grupos.iter().flat_map(|q| &q.series).flat_map(|s| {
            (0..s.valores.len()).map(|i| s.xs.get(i).copied().unwrap_or(i as f64 + 1.))
        });
        let (p, q) = xs().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
        (x0v, x1v, xpaso) = escala(p, q, (None, None), (a.w / (t * 5.)).clamp(2., 10.) as f64);
    }
    let an_val = etiq.iter().map(|s| d.ancho(s, t)).fold(0., f32::max) + t * 0.6;
    let an_cat = if horizontal { cats.iter().take(200).map(|s| d.ancho(s, t)).fold(0., f32::max).min(a.w * 0.35) + t * 0.6 } else { 0. };
    let izq = if horizontal { an_cat } else { an_val };
    let r = Area { x: a.x + izq, y: a.y + t * 0.5, w: a.w - izq - t * 0.5, h: a.h - t * 2. };
    if r.w <= t || r.h <= t {
        return;
    }
    let pos = |v: f64| {
        let k = ((v - v0) / (v1 - v0)).clamp(0., 1.) as f32;
        if horizontal { r.x + k * r.w } else { r.y + r.h - k * r.h }
    };
    for (i, s) in etiq.iter().enumerate() {
        let p = pos(marca(i));
        if horizontal {
            d.linea(p, r.y, p, r.y + r.h, 1., REJA);
            d.texto(s, p, r.y + r.h + t * 1.2, t, 0.5, GRIS, false);
        } else {
            d.linea(r.x, p, r.x + r.w, p, 1., REJA);
            d.texto(s, r.x - t * 0.4, p + t * 0.35, t, 1., GRIS, false);
        }
    }
    let xpos = |v: f64| r.x + ((v - x0v) / (x1v - x0v)).clamp(0., 1.) as f32 * r.w;
    let banda = if horizontal { r.h } else { r.w } / n as f32;
    let centro = |i: usize| (i as f32 + 0.5) * banda;
    if dispersion {
        let mut v = x0v;
        for _ in 0..=100 {
            if v > x1v + xpaso * 1e-6 {
                break;
            }
            let s = ooxml::formato::general(if v.abs() < xpaso * 1e-9 { 0. } else { v }, 8);
            d.texto(&s, xpos(v), r.y + r.h + t * 1.2, t, 0.5, GRIS, false);
            v += xpaso;
        }
    } else if horizontal {
        let salto = ((t * 1.1 / banda).ceil() as usize).max(1);
        for i in (0..n).step_by(salto) {
            let s = d.recortar(&cats[i], t, an_cat - t * 0.4);
            d.texto(&s, r.x - t * 0.4, r.y + r.h - centro(i) + t * 0.35, t, 1., GRIS, false);
        }
    } else {
        let max = cats.iter().take(500).map(|s| d.ancho(s, t)).fold(0., f32::max) + t * 0.6;
        let salto = ((max.min(t * 9.) / banda).ceil() as usize).max(1);
        for i in (0..n).step_by(salto) {
            let s = d.recortar(&cats[i], t, banda * salto as f32 * 0.98);
            d.texto(&s, r.x + centro(i), r.y + r.h + t * 1.2, t, 0.5, GRIS, false);
        }
    }
    let cero = pos(0f64.clamp(v0, v1));
    let num_barras: usize = g
        .grupos
        .iter()
        .filter(|q| matches!(q.tipo, Tipo::Barras { .. }))
        .map(|q| if q.apilado == Apilado::No { q.series.len() } else { 1 })
        .sum::<usize>()
        .max(1);
    let (mut idx, mut barra) = (0, 0);
    // Las líneas se pintan encima de barras y áreas.
    let mut orden: Vec<usize> = (0..g.grupos.len()).collect();
    let base: Vec<usize> = g
        .grupos
        .iter()
        .map(|q| {
            let b = idx;
            idx += q.series.len();
            b
        })
        .collect();
    orden.sort_by_key(|i| match g.grupos[*i].tipo {
        Tipo::Area => 0,
        Tipo::Barras { .. } => 1,
        _ => 2,
    });
    for gi in orden {
        let q = &g.grupos[gi];
        for (si, s) in q.series.iter().enumerate() {
            let c = color(g, s, base[gi] + si);
            let v = &datos[gi][si];
            match q.tipo {
                Tipo::Barras { .. } => {
                    let grueso = banda * 0.72 / num_barras as f32;
                    let k = if q.apilado == Apilado::No { barra + si } else { barra };
                    for (i, p) in v.iter().enumerate() {
                        let Some((u, w)) = p else { continue };
                        let col = s.colores_punto.iter().find(|x| x.0 == i).map_or(c, |x| x.1);
                        let ini = centro(i) - banda * 0.36 + k as f32 * grueso;
                        let (p0, p1) = (if *u == 0. { cero } else { pos(*u) }, pos(*w));
                        let (lo, hi) = (p0.min(p1), p0.max(p1));
                        let an = (grueso * 0.96).max(0.6);
                        if horizontal {
                            d.o.push(Orden::Rect { x: lo, y: r.y + r.h - ini - an, w: hi - lo, h: an, color: col });
                        } else {
                            d.o.push(Orden::Rect { x: r.x + ini, y: lo, w: an, h: hi - lo, color: col });
                        }
                        if s.etiquetas && n * num_barras <= 60 {
                            let x = fmt.numero(s.valores[i].unwrap_or(0.), false).texto;
                            let medio = q.apilado != Apilado::No;
                            let cc = if medio { contraste(col) } else { GRIS };
                            if horizontal {
                                let (px, an) = if medio { ((lo + hi) / 2., 0.5) } else { (hi + t * 0.3, 0.) };
                                d.texto(x.trim(), px, r.y + r.h - ini - grueso / 2. + t * 0.35, t, an, cc, false);
                            } else {
                                let py = if medio { (lo + hi) / 2. + t * 0.35 } else { lo - t * 0.3 };
                                d.texto(x.trim(), r.x + ini + grueso / 2., py, t, 0.5, cc, false);
                            }
                        }
                    }
                }
                Tipo::Area => {
                    let p: Vec<(usize, f64, f64)> = v.iter().enumerate().filter_map(|(i, p)| p.map(|p| (i, p.0, p.1))).collect();
                    if p.len() > 1 {
                        let px = |i: usize| r.x + i as f32 / (n - 1) as f32 * r.w;
                        let mut pts: Vec<_> = p.iter().map(|k| (px(k.0), pos(k.2))).collect();
                        pts.extend(p.iter().rev().map(|k| (px(k.0), pos(k.1.clamp(v0.min(0.), v1)))));
                        let c = if q.apilado == Apilado::No && q.series.len() > 1 { mezclar(0xFFFFFF, c, 0.8) } else { c };
                        d.o.push(Orden::Poligono { puntos: pts, color: c });
                    }
                }
                _ => {
                    let mut ant: Option<(f32, f32)> = None;
                    let g = (t * 0.18).max(1.2);
                    let puntos = q.tipo == Tipo::Dispersion;
                    for (i, p) in v.iter().enumerate() {
                        let Some((_, w)) = p else {
                            ant = None;
                            continue;
                        };
                        let px = if puntos {
                            xpos(s.xs.get(i).copied().unwrap_or(i as f64 + 1.))
                        } else {
                            r.x + centro(i)
                        };
                        let py = pos(*w);
                        if let Some(a) = ant.filter(|_| s.linea) {
                            d.linea(a.0, a.1, px, py, g, c);
                        }
                        if puntos || n <= 1 {
                            let k = t * 0.28;
                            let pts = (0..12).map(|j| (px + k * (j as f32 * TAU / 12.).cos(), py + k * (j as f32 * TAU / 12.).sin()));
                            d.o.push(Orden::Poligono { puntos: pts.collect(), color: c });
                        }
                        if s.etiquetas && n <= 40 {
                            let x = fmt.numero(*w, false).texto;
                            d.texto(x.trim(), px, py - t * 0.5, t, 0.5, GRIS, false);
                        }
                        ant = Some((px, py));
                    }
                }
            }
        }
        if matches!(q.tipo, Tipo::Barras { .. }) {
            barra += if q.apilado == Apilado::No { q.series.len() } else { 1 };
        }
    }
    if horizontal {
        d.linea(cero, r.y, cero, r.y + r.h, 1., 0xBFBFBF);
    } else {
        d.linea(r.x, cero, r.x + r.w, cero, 1., 0xBFBFBF);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn escalas() {
        assert_eq!(escala(0., 9.5, (None, None), 5.), (0., 10., 2.));
        assert_eq!(escala(3., 95., (None, None), 5.), (0., 100., 20.));
        assert_eq!(escala(0., 1., (Some(0.), Some(1.)), 5.), (0., 1., 0.2));
        for (a, b) in [(f64::NAN, 1.), (f64::MAX, f64::MIN), (0., 0.), (5., 5.), (-3., -3.), (1e300, 1e300)] {
            let (x, y, p) = escala(a, b, (None, None), 5.);
            assert!(x < y && p > 0., "{a} {b} {x} {y} {p}");
        }
    }
    #[test]
    fn circular_suma_una_vuelta() {
        let s = Serie { valores: vec![Some(1.), None, Some(2.), Some(-1.)], ..Default::default() };
        assert!((porciones(&s).iter().sum::<f64>() - 1.).abs() < 1e-12);
        assert!(porciones(&Serie::default()).is_empty());
    }
    #[test]
    fn todos_los_tipos() {
        let mut f = Fuentes::default();
        for tipo in [Tipo::Barras { horizontal: true }, Tipo::Barras { horizontal: false }, Tipo::Lineas, Tipo::Area, Tipo::Circular { hueco: true }, Tipo::Dispersion] {
            for ap in [Apilado::No, Apilado::Si, Apilado::Pct] {
                for v in [vec![], vec![Some(1.)], vec![Some(1.), None, Some(-3.)], vec![Some(0.); 3]] {
                    let s = Serie { nombre: "S".into(), valores: v, etiquetas: true, linea: true, ..Default::default() };
                    let g = Grafico {
                        grupos: vec![Grupo { tipo, apilado: ap, series: vec![s.clone(), s] }],
                        leyenda: Some(Pos::Abajo),
                        titulo_cat: Some("x".into()),
                        titulo_val: Some("y".into()),
                        ..Default::default()
                    };
                    for (w, h) in [(400., 300.), (20., 10.), (0., 0.)] {
                        dibujar(&g, 0., 0., w, h, &mut f);
                    }
                }
            }
        }
    }
}
