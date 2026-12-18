//! Splits the sheets into pages, for printing or exporting.
use super::*;
use maquetacion::{EnlacePag, Pagina};

/// More makes no sense on paper, and this avoids filling up memory.
const MAX_PAGINAS: usize = 3000;

/// Cuts an axis into pieces that fit, respecting manual page breaks.
fn cortes(e: &Eje, a: u32, b: u32, cabe: f64, saltos: &[u32]) -> Vec<(u32, u32)> {
    let mut v = vec![];
    let mut ini = a;
    while ini <= b && v.len() < MAX_PAGINAS {
        // Hidden rows or columns do not start a page.
        let p = e.pos(ini);
        let mut fin = if e.pos(b + 1) - p <= cabe + 0.5 { b + 1 } else { e.indice(p + cabe + 0.5, b + 1).max(ini + 1).min(b + 1) };
        if let Some(s) = saltos.iter().filter(|s| **s > ini && **s < fin).min() {
            fin = *s;
        }
        if e.pos(fin) > p {
            v.push((ini, fin - 1));
        }
        ini = fin;
    }
    v
}


/// The three parts of a header or footer, with the codes already replaced.
fn cabecera(s: &str, pag: usize, total: usize, hoja: &str, archivo: &str) -> [String; 3] {
    let mut v: [String; 3] = Default::default();
    let mut k = 1;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '&' {
            v[k].push(c);
            continue;
        }
        match it.next() {
            Some('L') => k = 0,
            Some('C') => k = 1,
            Some('R') => k = 2,
            Some('P') => v[k] += &pag.to_string(),
            Some('N') => v[k] += &total.to_string(),
            Some('A') => v[k] += hoja,
            Some('F') => v[k] += archivo,
            Some('&') => v[k].push('&'),
            // Quoted font, colour and size: they are ignored.
            Some('"') => while it.next().is_some_and(|c| c != '"') {},
            Some('K') => {
                it.nth(5);
            }
            Some(d) if d.is_ascii_digit() => while it.peek().is_some_and(char::is_ascii_digit) {
                it.next();
            },
            _ => {}
        }
    }
    v
}

impl VistaHoja {
    /// Pages of the requested sheets. Also returns whether it was cut short for being too long.
    /// `solo` replaces the print area of the first sheet (printing the selection); also returns each sheet's first page.
    #[allow(clippy::too_many_arguments)]
    pub fn paginas_con(libro: Libro, editado: bool, hojas: &[usize], archivo: &str, f: &mut Fuentes, cancelar: &std::sync::atomic::AtomicBool, mut solo: Option<Rango>) -> (Vec<Pagina>, bool, Vec<(usize, usize)>) {
        let mut v = VistaHoja::nueva(libro);
        (v.papel, v.editado) = (true, editado);
        // Thin line of three quarters of a point.
        v.e = 96. / 72.;
        let mut todas = vec![];
        let mut primeras = vec![];
        for i in hojas {
            if cancelar.load(std::sync::atomic::Ordering::Relaxed) || todas.len() >= MAX_PAGINAS {
                break;
            }
            v.ir_a_hoja(*i);
            primeras.push((*i, todas.len()));
            v.una_hoja(archivo, f, &mut todas, cancelar, solo.take());
        }
        let cortado = todas.len() >= MAX_PAGINAS;
        (todas, cortado, primeras)
    }
    fn una_hoja(&mut self, archivo: &str, f: &mut Fuentes, todas: &mut Vec<Pagina>, cancelar: &std::sync::atomic::AtomicBool, solo: Option<Rango>) {
        let Some(h) = self.hoja() else { return };
        let im = h.impresion.clone();
        let (mut zonas, titulos) = self.libro.zona_impresa(self.idx);
        let titulos_c = self.libro.columnas_impresas(self.idx);
        if let Some(r) = solo {
            zonas = vec![r];
        }
        if zonas.is_empty() {
            let Some(r) = self.con_contenido(&h, f) else { return };
            zonas.push(r);
        }
        let util = ((im.papel.0 - im.margen[0] - im.margen[1]).max(50.), (im.papel.1 - im.margen[2] - im.margen[3]).max(50.));
        // Height of the title rows, in sheet pixels.
        let alto_titulo = |r: &Rango| titulos.filter(|t| t.0 < r.f1).map_or(0., |t| h.alto.pos(t.1 + 1) - h.alto.pos(t.0));
        let ancho_titulo = |r: &Rango| titulos_c.filter(|t| t.0 < r.c1).map_or(0., |t| h.ancho.pos(t.1 + 1) - h.ancho.pos(t.0));
        let reparto = |r: &Rango, k: f32| {
            let z = k as f64 * 0.75;
            let cols = cortes(&h.ancho, r.c0, r.c1, (util.0 as f64 / z - ancho_titulo(r)).max(20.), &im.saltos.1);
            let filas = cortes(&h.alto, r.f0, r.f1, (util.1 as f64 / z - alto_titulo(r)).max(20.), &im.saltos.0);
            (filas, cols)
        };
        let mut k = im.escala;
        if let Some((an, al)) = im.ajustar {
            // The largest scale, up to natural size, at which it fits in those pages.
            let cabe = |k: f32| zonas.iter().all(|r| {
                let (f, c) = reparto(r, k);
                (an == 0 || c.len() <= an as usize) && (al == 0 || f.len() <= al as usize)
            });
            k = 1.;
            while k > 0.1 && !cabe(k) {
                k -= 0.01;
            }
        }
        let primera = todas.len();
        for r in &zonas {
            let (filas, cols) = reparto(r, k);
            for (c0, c1) in &cols {
                for (f0, f1) in &filas {
                    if todas.len() >= MAX_PAGINAS || cancelar.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    let t = titulos.filter(|t| t.1 < *f0);
                    let tc = titulos_c.filter(|t| t.1 < *c0);
                    let p = self.en_papel(&h, Rango { f0: *f0, c0: *c0, f1: *f1, c1: *c1 }, (t, tc), k * 0.75, f);
                    // Pages that would be blank are not used.
                    if p.ordenes.iter().any(|o| !matches!(o, Orden::Recorte { .. } | Orden::FinRecorte)) {
                        todas.push(p);
                    }
                }
            }
        }
        let total = todas.len() - primera;
        let cara = f.buscar("Carlito", false, false);
        for (i, p) in todas[primera..].iter_mut().enumerate() {
            for (s, y) in [(&im.cabecera, im.margen[4] + 8.), (&im.pie, im.papel.1 - im.margen[5])] {
                for (k, t) in cabecera(s, i + 1, total, &h.nombre, archivo).iter().enumerate().filter(|t| !t.1.trim().is_empty()) {
                    for (j, l) in t.lines().take(6).enumerate() {
                        let forma = f.formar(&cara, l);
                        let an = forma.ancho * 10.;
                        let x = match k {
                            0 => im.margen[0],
                            1 => (im.papel.0 - an) / 2.,
                            _ => im.papel.0 - im.margen[1] - an,
                        };
                        p.ordenes.push(Orden::Texto { x, y: y + j as f32 * 12., tam: 10., color: 0, forma, giro: 0. });
                    }
                }
            }
        }
    }
    /// Up to where there is something to show, counting what spills out of its cell.
    fn con_contenido(&self, h: &Arc<Hoja>, f: &mut Fuentes) -> Option<Rango> {
        let (mut fi, mut co): (Option<u32>, Option<u32>) = (None, None);
        let mut hasta = |a: u32, b: u32| (fi, co) = (fi.max(Some(a)), co.max(Some(b)));
        let todo = Rango { f0: 0, c0: 0, f1: h.usadas.0.min(MAX_FILAS - 1), c1: h.usadas.1.min(MAX_COLS - 1) };
        let est = &self.libro.estilos;
        for (n, (fila, c)) in h.en_rango(todo).enumerate() {
            let e = est.estilo(c.estilo);
            let b = est.borde(e);
            let pintada = e.relleno.is_some() || b.izq.is_some() || b.der.is_some() || b.arr.is_some() || b.aba.is_some();
            if c.tipo == Tipo::Vacia && !pintada {
                continue;
            }
            hasta(fila, c.col as u32);
            if !matches!(c.tipo, Tipo::Num | Tipo::Vacia) && !e.ajustar && n < 20_000 {
                let fu = est.fuente(e);
                let cara = f.buscar(&fu.nombre, fu.negrita, fu.cursiva);
                let t = self.libro.texto(h, c).formateado.texto;
                let w = t.lines().take(5).map(|s| f.ancho(&cara, s)).fold(0f32, f32::max) * fu.tam * 96. / 72.;
                let fin = h.ancho.indice(h.ancho.pos(c.col as u32) + w as f64, MAX_COLS);
                let libre = (c.col as u32 + 1..=fin.min(c.col as u32 + 60)).take_while(|k| h.celda(fila, *k).is_none_or(|x| x.tipo == Tipo::Vacia)).last();
                hasta(fila, libre.unwrap_or(0));
            }
        }
        for m in &h.combinadas {
            if h.celda(m.f0, m.c0).is_some_and(|c| c.tipo != Tipo::Vacia) {
                hasta(m.f1, m.c1);
            }
        }
        for o in &h.objetos {
            let ((_, x), (_, y)) = (extremos(o.ancla, h, false), extremos(o.ancla, h, true));
            hasta(h.alto.indice((y - 1.).max(0.), MAX_FILAS), h.ancho.indice((x - 1.).max(0.), MAX_COLS));
        }
        Some(Rango { f0: 0, c0: 0, f1: fi?, c1: co? })
    }
    /// One page: the range `r`, with the title rows above it and the title columns at its left.
    fn en_papel(&mut self, h: &Arc<Hoja>, r: Rango, (titulos, titulos_c): (Option<(u32, u32)>, Option<(u32, u32)>), z: f32, f: &mut Fuentes) -> Pagina {
        let im = &h.impresion;
        let mut p = Pagina { ancho: im.papel.0, alto: im.papel.1, ..Default::default() };
        let zd = z as f64;
        let (px, py) = (h.ancho.pos(r.c0), h.alto.pos(r.f0));
        let (w, a) = ((h.ancho.pos(r.c1 + 1) - px) * zd, (h.alto.pos(r.f1 + 1) - py) * zd);
        let at = titulos.map_or(0., |t| (h.alto.pos(t.1 + 1) - h.alto.pos(t.0)) * zd);
        let wt = titulos_c.map_or(0., |t| (h.ancho.pos(t.1 + 1) - h.ancho.pos(t.0)) * zd);
        let libre = |papel: f32, m: f32, n: f32, usa: f64, centra: bool| m as f64 + if centra { ((papel - m - n) as f64 - usa).max(0.) / 2. } else { 0. };
        let x0 = libre(im.papel.0, im.margen[0], im.margen[1], w + wt, im.centrada.0);
        let y0 = libre(im.papel.1, im.margen[2], im.margen[3], a + at, im.centrada.1);
        let columnas: Vec<(u32, f64, f64, Vec<_>)> = titulos_c
            .map(|t| (t.0, t.1, x0))
            .into_iter()
            .chain([(r.c0, r.c1, x0 + wt)])
            .map(|(c0, c1, x)| {
                let (q0, q1) = (h.ancho.pos(c0), h.ancho.pos(c1 + 1));
                (c0, q0, x, visibles(&h.ancho, q0, q1 - q0, c1 + 1))
            })
            .collect();
        for (_, qx, x, vc) in &columnas {
            let (px, x0, w) = (*qx, *x, vc.last().map_or(0., |u| (u.1 + u.2 - *qx) * zd));
            for (desde, hasta, y) in titulos.map(|t| (t.0, t.1, y0)).into_iter().chain([(r.f0, r.f1, y0 + at)]) {
                let (p0, p1) = (h.alto.pos(desde), h.alto.pos(hasta + 1));
                let mut ini = p0;
                // Thousands of very short rows fit: `visibles` gives at most 5000 at a time.
                while ini < p1 {
                    let vf = visibles(&h.alto, ini, p1 - ini, hasta + 1);
                    let Some(u) = vf.last().copied() else { break };
                    if vc.is_empty() {
                        break;
                    }
                    let o = &mut p.ordenes;
                    o.push(Orden::Recorte { x: x0 as f32 - 1., y: (y + (ini - p0) * zd) as f32 - 1., w: w as f32 + 2., h: ((u.1 + u.2 - ini) * zd) as f32 + 2. });
                    self.zona(h, &vf, &vc, &|q| (x0 + (q - px) * zd) as f32, &|q| (y + (q - p0) * zd) as f32, z, f, o, &crate::CLARO);
                    o.push(Orden::FinRecorte);
                    ini = u.1 + u.2;
                }
            }
        }
        let x0 = x0 + wt;
        for e in &h.enlaces {
            let g = e.rango;
            if g.f0 <= r.f1 && g.f1 >= r.f0 && g.c0 <= r.c1 && g.c1 >= r.c0 {
                let (fa, fb, ca, cb) = (g.f0.max(r.f0), g.f1.min(r.f1), g.c0.max(r.c0), g.c1.min(r.c1));
                let (x, y) = (x0 + (h.ancho.pos(ca) - px) * zd, y0 + at + (h.alto.pos(fa) - py) * zd);
                let caja = [x as f32, y as f32, ((h.ancho.pos(cb + 1) - h.ancho.pos(ca)) * zd) as f32, ((h.alto.pos(fb + 1) - h.alto.pos(fa)) * zd) as f32];
                p.enlaces.push(EnlacePag { caja, destino: e.destino.as_str().into() });
            }
        }
        p
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn reparto_en_paginas() {
        let e = Eje::nuevo(20., vec![(5, 6, 0.), (10, 11, 500.)]);
        let v = cortes(&e, 0, 12, 100., &[3]);
        assert_eq!(v, [(0, 2), (3, 8), (9, 9), (10, 10), (11, 12)]);
        assert_eq!(cabecera("&LIzq&C&\"Arial,Bold\"&12Pág. &P de &N&R&A && &F", 2, 5, "H", "f"), ["Izq".to_string(), "Pág. 2 de 5".into(), "H & f".into()]);
    }

    #[test]
    fn columnas_que_se_repiten() {
        let mut q = hoja::nuevo::plantilla("H");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = hoja::edicion::Editor::de_paquete(q).unwrap();
        e.escribir(&mut l, 0, (0..6).map(|c| (0, c, if c == 0 { "Título".to_string() } else { format!("dato{c}") })).collect()).unwrap();
        e.ancho(&mut l, 0, 1, 5, 500.).unwrap();
        e.titulos_impresion(&mut l, 0, None, Some((0, 0))).unwrap();
        let (p, _, _) = VistaHoja::paginas_con(l, true, &[0], "x", &mut Fuentes::default(), &std::sync::atomic::AtomicBool::new(false), None);
        assert!(p.len() >= 3, "{}", p.len());
        let tiene = |pg: &Pagina, t: &str| pg.ordenes.iter().any(|o| matches!(o, Orden::Texto { forma, .. } if &*forma.texto == t));
        assert!(p.iter().all(|pg| tiene(pg, "Título")));
        // Each data column is printed once, after the titles.
        assert_eq!((1..6).filter(|c| p.iter().any(|pg| tiene(pg, &format!("dato{c}")))).count(), 5);
    }
}
