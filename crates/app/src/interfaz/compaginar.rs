//! Which pages come out and how: ranges, notes pages, slide handouts and several pages per sheet.
use dibujo::{Fuentes, Orden};
use maquetacion::{EnlacePag, Pagina};

/// A4 portrait, in points.
pub const A4: (f32, f32) = (595.3, 841.9);

/// Pages of a range like "1-3, 5, 8-" (from 1), in the written order.
pub fn intervalo(s: &str, total: usize) -> Result<Vec<usize>, String> {
    if total == 0 {
        return Err("no hay páginas".into());
    }
    let mut v = vec![];
    let num = |x: &str| x.trim().parse::<usize>().map_err(|_| format!("«{}» no es un número de página", x.trim()));
    for parte in s.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match parte.split_once(['-', '–']) {
            Some((a, b)) => (if a.trim().is_empty() { 1 } else { num(a)? }, if b.trim().is_empty() { total } else { num(b)? }),
            None => (num(parte)?, num(parte)?),
        };
        if a == 0 || b == 0 {
            return Err("las páginas empiezan en 1".into());
        }
        // Pages past the end are skipped, like LibreOffice does.
        if a > total && b > total {
            continue;
        }
        let (a, b) = (a.min(total.max(1)), b.min(total));
        if a <= b {
            v.extend(a - 1..b);
        } else {
            v.extend((b.max(1) - 1..a).rev());
        }
        if v.len() > 100_000 {
            break;
        }
    }
    if v.is_empty() {
        return Err(if total == 0 { "no hay páginas".into() } else { format!("escribe páginas entre 1 y {total}, como 1-3, 5") });
    }
    Ok(v)
}

/// What is printed from a presentation.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Contenido {
    #[default]
    Paginas,
    /// Each slide with its notes below.
    Notas,
    /// Several slides per page: 3 (with lines to write on) or 6.
    Folleto(u8),
}
impl Contenido {
    pub fn por_pagina(self) -> usize {
        match self {
            Contenido::Folleto(n) => n.clamp(1, 9) as usize,
            _ => 1,
        }
    }
    /// Output pages for that many chosen ones.
    pub fn cuantas(self, elegidas: usize) -> usize {
        elegidas.div_ceil(self.por_pagina())
    }
    /// Output page where chosen page number `i` ends up.
    pub fn donde(self, i: usize) -> usize {
        i / self.por_pagina()
    }
}

/// Moves and scales a drawing order: new point = point · k + offset.
pub fn escalar(o: &mut Orden, k: f32, dx: f32, dy: f32) {
    let p = |x: &mut f32, y: &mut f32| (*x, *y) = (*x * k + dx, *y * k + dy);
    match o {
        Orden::Rect { x, y, w, h, .. } | Orden::Velo { x, y, w, h, .. } | Orden::Imagen { x, y, w, h, .. } | Orden::Recorte { x, y, w, h } => {
            p(x, y);
            (*w, *h) = (*w * k, *h * k);
        }
        Orden::Linea { x0, y0, x1, y1, grosor, .. } => {
            p(x0, y0);
            p(x1, y1);
            *grosor *= k;
        }
        Orden::Poligono { puntos, .. } => puntos.iter_mut().for_each(|q| p(&mut q.0, &mut q.1)),
        Orden::Figura(g) => {
            g.transformar(&|q| (q.0 * k + dx, q.1 * k + dy));
            if let Some(t) = &mut g.trazo {
                t.grosor *= k;
            }
        }
        Orden::Texto { x, y, tam, .. } => {
            p(x, y);
            *tam *= k;
        }
        Orden::FinRecorte => {}
    }
}

/// Puts a whole page, scaled, inside another.
pub fn meter(destino: &mut Pagina, p: &Pagina, k: f32, dx: f32, dy: f32) {
    destino.ordenes.push(Orden::Recorte { x: dx, y: dy, w: p.ancho * k, h: p.alto * k });
    destino.ordenes.extend(p.ordenes.iter().cloned().map(|mut o| {
        escalar(&mut o, k, dx, dy);
        o
    }));
    destino.ordenes.push(Orden::FinRecorte);
    let mover = |e: &EnlacePag| EnlacePag { caja: [e.caja[0] * k + dx, e.caja[1] * k + dy, e.caja[2] * k, e.caja[3] * k], destino: e.destino.clone() };
    destino.enlaces.extend(p.enlaces.iter().map(mover));
    destino.comentarios.extend(p.comentarios.iter().map(mover));
}

/// Scale and position so a page fits centred in a box.
pub fn encajar(p: (f32, f32), c: [f32; 4]) -> (f32, f32, f32) {
    let k = (c[2] / p.0.max(1.)).min(c[3] / p.1.max(1.)).max(0.);
    (k, c[0] + (c[2] - p.0 * k) / 2., c[1] + (c[3] - p.1 * k) / 2.)
}

/// Output page `i` for the `elegidas` slides.
pub fn salida(fuente: &[Pagina], notas: &[String], elegidas: &[usize], c: Contenido, i: usize, f: &mut Fuentes) -> Option<Pagina> {
    let n = c.por_pagina();
    let trozo: Vec<&Pagina> = elegidas.iter().skip(i * n).take(n).filter_map(|j| fuente.get(*j)).collect();
    if trozo.is_empty() {
        return None;
    }
    if c == Contenido::Paginas {
        return Some(trozo[0].clone());
    }
    let (w, h) = A4;
    let mut p = Pagina { ancho: w, alto: h, ..Default::default() };
    let marco = |p: &mut Pagina, k: f32, x: f32, y: f32, d: &Pagina| p.ordenes.extend(dibujo::marco(x, y, d.ancho * k, d.alto * k, 0.5, 0x808080));
    match c {
        Contenido::Notas => {
            let d = trozo[0];
            let (k, x, _) = encajar((d.ancho, d.alto), [54., 54., w - 108., h * 0.42]);
            meter(&mut p, d, k, x, 54.);
            marco(&mut p, k, x, 54., d);
            let texto = notas.get(elegidas[i]).map(String::as_str).unwrap_or("").trim();
            if !texto.is_empty() {
                let cara = f.buscar("Carlito", false, false);
                let tr = [crate::texto::Tramo { texto: texto.chars().take(20_000).collect(), cara, tam: 12., color: 0x202020, subrayado: false, tachado: false, sube: 0. }];
                let arriba = 54. + d.alto * k + 28.;
                let ls = crate::texto::componer(&tr, Some(w - 108.), h - arriba - 54., f);
                let mut yy = arriba;
                for l in ls {
                    if yy + l.alto() > h - 40. {
                        break;
                    }
                    l.pintar(&tr, 54., yy + l.asc, &mut p.ordenes);
                    yy += l.alto();
                }
            }
        }
        Contenido::Folleto(_) => {
            // Three: one column with lines beside to write on. Six: two columns.
            let (cols, filas) = if n <= 3 { (1, n) } else { (2, n.div_ceil(2)) };
            let (x0, y0, aw, ah) = (40., 48., w - 80., h - 96.);
            let (cw, ch) = (if cols == 1 { aw * 0.5 } else { aw / 2. }, ah / filas as f32);
            for (j, d) in trozo.iter().enumerate() {
                let (cx, cy) = (x0 + (j % cols) as f32 * cw, y0 + (j / cols) as f32 * ch);
                let (k, x, y) = encajar((d.ancho, d.alto), [cx + 8., cy + 8., cw - 16., ch - 16.]);
                meter(&mut p, d, k, x, y);
                marco(&mut p, k, x, y, d);
                if cols == 1 {
                    let mut ly = y + 18.;
                    while ly < y + d.alto * k {
                        p.ordenes.push(Orden::Linea { x0: x0 + aw * 0.55, y0: ly, x1: x0 + aw, y1: ly, grosor: 0.5, color: 0xA0A0A0, patron: dibujo::Patron::Continuo });
                        ly += 22.;
                    }
                }
            }
        }
        Contenido::Paginas => {}
    }
    Some(p)
}

/// Place of each page on a sheet holding `n` pages, as fractions of the sheet.
/// With two, the sheet is turned and they go side by side, as CUPS does.
pub fn reparto(n: u8) -> Vec<[f32; 4]> {
    match n {
        2 => vec![[0., 0., 0.5, 1.], [0.5, 0., 0.5, 1.]],
        4 => vec![[0., 0., 0.5, 0.5], [0.5, 0., 0.5, 0.5], [0., 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]],
        _ => vec![[0., 0., 1., 1.]],
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn intervalos() {
        assert_eq!(intervalo("1-3, 5", 10).unwrap(), [0, 1, 2, 4]);
        assert_eq!(intervalo(" 8- ", 10).unwrap(), [7, 8, 9]);
        assert_eq!(intervalo("-2;10", 10).unwrap(), [0, 1, 9]);
        assert_eq!(intervalo("3-1", 10).unwrap(), [2, 1, 0]);
        assert_eq!(intervalo("2-99", 4).unwrap(), [1, 2, 3]);
        assert!(intervalo("0", 4).is_err());
        assert!(intervalo("a-b", 4).is_err());
        assert!(intervalo("  ", 4).is_err());
        assert!(intervalo("9", 4).unwrap_err().contains("entre 1 y 4"));
        assert_eq!(intervalo("1-", 0).unwrap_err(), "no hay páginas");
    }

    fn diapositiva(n: u32) -> Pagina {
        let mut p = Pagina { ancho: 720., alto: 405., ..Default::default() };
        p.ordenes.push(Orden::Rect { x: 10., y: 10., w: 100., h: 50., color: n });
        p.enlaces.push(EnlacePag { caja: [0., 0., 720., 405.], destino: "https://a.b".into() });
        p
    }

    #[test]
    fn notas_y_folletos() {
        let d: Vec<Pagina> = (0..7).map(diapositiva).collect();
        let notas: Vec<String> = (0..7).map(|i| format!("Nota {i} ").repeat(40)).collect();
        let mut f = Fuentes::default();
        let elegidas: Vec<usize> = (0..7).collect();
        assert_eq!(salida(&d, &notas, &elegidas, Contenido::Paginas, 2, &mut f).unwrap().ordenes.len(), 1);
        let p = salida(&d, &notas, &elegidas, Contenido::Notas, 3, &mut f).unwrap();
        assert_eq!((p.ancho, p.alto), A4);
        // The slide fits on top, whole and scaled, with its link in place.
        let Some(Orden::Rect { w, color: 3, .. }) = p.ordenes.iter().find(|o| matches!(o, Orden::Rect { .. })) else { panic!() };
        assert!((w - 100. * (A4.0 - 108.) / 720.).abs() < 0.1);
        assert!((p.enlaces[0].caja[2] - (A4.0 - 108.)).abs() < 0.1);
        let textos = p.ordenes.iter().filter(|o| matches!(o, Orden::Texto { .. })).count();
        assert!(textos > 3, "las notas van debajo, en varias líneas");
        // Six per page: 7 give 2 pages, the second with a single slide.
        let c = Contenido::Folleto(6);
        assert_eq!((c.cuantas(7), c.donde(6)), (2, 1));
        let p = salida(&d, &notas, &elegidas, c, 1, &mut f).unwrap();
        assert_eq!(p.ordenes.iter().filter(|o| matches!(o, Orden::Rect { .. })).count(), 1);
        assert!(salida(&d, &notas, &elegidas, c, 2, &mut f).is_none());
        // Three per page come with lines to write on.
        let p = salida(&d, &notas, &elegidas, Contenido::Folleto(3), 0, &mut f).unwrap();
        assert!(p.ordenes.iter().filter(|o| matches!(o, Orden::Linea { grosor, .. } if *grosor == 0.5)).count() > 12);
    }

    #[test]
    fn escala_todo() {
        let mut g = dibujo::Figura { contornos: vec![(vec![(1., 1.), (2., 2.)], false)], trazo: Some(dibujo::Trazo { grosor: 2., color: 0, alfa: 1., patron: dibujo::Patron::Continuo }), ..Default::default() };
        let mut o = Orden::Figura(Box::new(g.clone()));
        escalar(&mut o, 0.5, 10., 20.);
        g.transformar(&|q| (q.0 * 0.5 + 10., q.1 * 0.5 + 20.));
        let Orden::Figura(h) = o else { panic!() };
        assert_eq!(h.contornos, g.contornos);
        assert_eq!(h.trazo.unwrap().grosor, 1.);
        assert_eq!(encajar((200., 100.), [0., 0., 100., 100.]), (0.5, 0., 25.));
    }
}
