//! Tablas: anchos, altos y reparto entre páginas.
use crate::paginas::{Motor, Pieza};
use crate::Dibujado;
use dibujo::{Orden, Patron};
use documento::*;

pub(crate) struct CeldaM {
    x: f32,
    w: f32,
    piezas: Vec<Pieza>,
    alto: f32,
    fondo: Option<Color>,
    bordes: Bordes,
    margen: [f32; 4],
    vertical: Vertical,
    union: UnionV,
    /// Filas que abarca si inicia una unión vertical.
    abarca: usize,
}
pub(crate) struct FilaM {
    pub alto: f32,
    exacto: bool,
    pub cabecera: bool,
    pub no_partir: bool,
    celdas: Vec<CeldaM>,
}
pub(crate) struct TablaM {
    pub x: f32,
    pub filas: Vec<FilaM>,
    /// Column edges from `x`, to change their widths, and the first paragraph of the table.
    pub bordes: Vec<f32>,
    pub p: u32,
}

pub(crate) fn lado(o: &mut Vec<Orden>, l: &Option<Lado>, x0: f32, y0: f32, x1: f32, y1: f32) {
    let Some(l) = l else { return };
    let patron = match l.estilo {
        TipoLado::Puntos => Patron::Puntos,
        TipoLado::Rayas => Patron::Rayas,
        _ => Patron::Continuo,
    };
    let mut pon = |d: f32, g: f32| {
        let (dx, dy) = if x0 == x1 { (d, 0.) } else { (0., d) };
        o.push(Orden::Linea { x0: x0 + dx, y0: y0 + dy, x1: x1 + dx, y1: y1 + dy, grosor: g, color: l.color, patron });
    };
    if l.estilo == TipoLado::Doble {
        pon(-l.grosor, l.grosor);
        pon(l.grosor, l.grosor);
    } else {
        pon(0., l.grosor);
    }
}

impl Motor<'_> {
    fn anchos(&mut self, t: &Tabla, disp: f32) -> Vec<f32> {
        let n = t
            .filas
            .iter()
            .map(|f| f.antes + f.celdas.iter().map(|c| c.columnas).sum::<usize>())
            .max()
            .unwrap_or(1)
            .clamp(1, 1000);
        let mut v = t.rejilla.clone();
        v.resize(n.max(v.len()), 0.);
        v.truncate(n);
        if v.iter().any(|w| *w < 1.) {
            // Sin rejilla útil: se usan los anchos de las celdas.
            let mut p = vec![0f32; n];
            for f in &t.filas {
                let mut c = f.antes;
                for k in &f.celdas {
                    if let (1, Some(w)) = (k.columnas, k.ancho) {
                        p[c] = p[c].max(w);
                    }
                    c += k.columnas;
                }
            }
            for (a, b) in v.iter_mut().zip(p) {
                if *a < 1. {
                    *a = b;
                }
            }
            let usado: f32 = v.iter().sum();
            let faltan = v.iter().filter(|w| **w < 1.).count();
            if faltan > 0 {
                let w = ((disp - usado) / faltan as f32).max(20.);
                v.iter_mut().filter(|w| **w < 1.).for_each(|x| *x = w);
            }
        }
        let suma: f32 = v.iter().sum();
        let quiere = match t.ancho {
            AnchoT::Auto => suma,
            AnchoT::Puntos(p) if t.fija || (p - suma).abs() > suma * 0.02 => p,
            AnchoT::Puntos(_) => suma,
            AnchoT::Fraccion(k) => disp * k,
        };
        // Una tabla que se sale mucho de la hoja se encoge para poder leerla entera.
        let quiere = if quiere > disp * 1.35 { disp } else { quiere };
        let k = if suma > 0. { quiere / suma } else { 1. };
        v.iter_mut().for_each(|w| *w *= k);
        v
    }

    pub(crate) fn medir_tabla(&mut self, t: &Tabla, disp: f32) -> TablaM {
        let an = self.anchos(t, disp);
        let total: f32 = an.iter().sum();
        let x = match t.alin {
            Alin::Centro => (disp - total) / 2.,
            Alin::Derecha => disp - total,
            _ => t.sangria,
        };
        let mut filas: Vec<FilaM> = vec![];
        for f in &t.filas {
            let mut c = f.antes;
            let mut cx: f32 = an.iter().take(c).sum();
            let mut m = FilaM { alto: f.alto, exacto: f.exacto && f.alto > 0., cabecera: f.cabecera, no_partir: f.no_partir, celdas: vec![] };
            for k in &f.celdas {
                let w: f32 = an.iter().skip(c).take(k.columnas).sum();
                let piezas = if k.union == UnionV::Sigue {
                    vec![]
                } else {
                    self.en_celda = true;
                    self.apilar(&k.bloques, (w - k.margen[1] - k.margen[3]).max(4.))
                };
                let alto = piezas.iter().map(|p| p.alto).sum::<f32>() + k.margen[0] + k.margen[2];
                if !m.exacto && k.union == UnionV::No {
                    m.alto = m.alto.max(alto);
                }
                m.celdas.push(CeldaM {
                    x: cx,
                    w,
                    piezas,
                    alto,
                    fondo: k.fondo,
                    bordes: k.bordes,
                    margen: k.margen,
                    vertical: k.vertical,
                    union: k.union,
                    abarca: 1,
                });
                cx += w;
                c += k.columnas;
            }
            if !m.exacto {
                m.alto = m.alto.max(2.);
            }
            filas.push(m);
        }
        // Uniones verticales: cuántas filas abarcan y si su texto obliga a crecer a la última.
        for i in 0..filas.len() {
            for j in 0..filas[i].celdas.len() {
                let k = &filas[i].celdas[j];
                if k.union != UnionV::Inicio {
                    continue;
                }
                let (x, alto) = (k.x, k.alto);
                let mut fin = i + 1;
                while fin < filas.len() && filas[fin].celdas.iter().any(|q| q.union == UnionV::Sigue && (q.x - x).abs() < 0.5) {
                    fin += 1;
                }
                let hay: f32 = filas[i..fin].iter().map(|f| f.alto).sum();
                if alto > hay && !filas[fin - 1].exacto {
                    filas[fin - 1].alto += alto - hay;
                }
                let (fondo, ab) = (filas[i].celdas[j].fondo, filas[fin - 1].celdas.iter().find(|q| (q.x - x).abs() < 0.5).map(|q| q.bordes[2]));
                for (n, f) in filas[i + 1..fin].iter_mut().enumerate() {
                    if let Some(q) = f.celdas.iter_mut().find(|q| (q.x - x).abs() < 0.5) {
                        q.fondo = q.fondo.or(fondo);
                        q.bordes[0] = None;
                        if i + 1 + n + 1 < fin {
                            q.bordes[2] = None;
                        }
                    }
                }
                let q = &mut filas[i].celdas[j];
                q.abarca = fin - i;
                if fin > i + 1 {
                    q.bordes[2] = None;
                    let _ = ab;
                }
            }
        }
        let bordes = std::iter::once(0.).chain(an.iter().scan(0., |a, w| {
            *a += w;
            Some(*a)
        })).collect();
        let p = t.filas.first().and_then(|f| f.celdas.first()).and_then(|c| c.bloques.first()).map_or(0, |b| if let Bloque::Parrafo(p) = b { p.id } else { 0 });
        TablaM { x, filas, bordes, p }
    }

    /// Reparte el contenido de las uniones verticales que empiezan en la fila `i`: lo que no cabe en
    /// `hueco` pasa a la primera fila de la página siguiente.
    pub(crate) fn repartir_uniones(t: &mut TablaM, i: usize, hueco: f32) {
        for j in 0..t.filas[i].celdas.len() {
            let (x, abarca, alto) = (t.filas[i].celdas[j].x, t.filas[i].celdas[j].abarca, t.filas[i].celdas[j].alto);
            if abarca < 2 || t.filas[i].exacto {
                continue;
            }
            let fin = (i + abarca).min(t.filas.len());
            let mut n = i;
            let mut hay = 0f32;
            while n < fin && (n == i || hay + t.filas[n].alto <= hueco + 0.1) {
                hay += t.filas[n].alto;
                n += 1;
            }
            let Some(k) = t.filas.get(n).filter(|_| n < fin).and_then(|f| f.celdas.iter().position(|q| (q.x - x).abs() < 0.5)) else { continue };
            let c = &mut t.filas[i].celdas[j];
            c.abarca = n - i;
            if alto <= hay + 0.1 {
                continue;
            }
            let m = c.margen[0] + c.margen[2];
            let mut usado = m;
            let mut caben = 0;
            while caben < c.piezas.len() && usado + c.piezas[caben].alto <= hay + 0.1 {
                usado += c.piezas[caben].alto;
                caben += 1;
            }
            let cola = c.piezas.split_off(caben);
            (c.alto, c.vertical) = (usado, Vertical::Arriba);
            let margen = c.margen;
            let alto = cola.iter().map(|p| p.alto).sum::<f32>() + m;
            let q = &mut t.filas[n].celdas[k];
            (q.piezas, q.alto, q.margen, q.vertical) = (cola, alto, margen, Vertical::Arriba);
            (q.union, q.abarca) = (UnionV::Inicio, fin - n);
            Self::crecer(t, n, k);
        }
    }
    pub(crate) fn ajustar_uniones(t: &mut TablaM, i: usize) {
        for j in 0..t.filas[i].celdas.len() {
            if t.filas[i].celdas[j].abarca > 1 {
                Self::crecer(t, i, j);
            }
        }
    }
    /// La última fila de una unión crece si su contenido no cabe.
    fn crecer(t: &mut TablaM, i: usize, j: usize) {
        let c = &t.filas[i].celdas[j];
        let fin = (i + c.abarca).min(t.filas.len());
        let falta = c.alto - t.filas[i..fin].iter().map(|f| f.alto).sum::<f32>();
        if falta > 0. && !t.filas[fin - 1].exacto {
            t.filas[fin - 1].alto += falta;
        }
    }

    /// Dibuja la fila `i`. Los bordes van aparte para quedar por encima de los fondos.
    pub(crate) fn pintar_fila(&mut self, t: &mut TablaM, i: usize, d: &mut Dibujado, bordes: &mut Vec<Orden>, notas: &mut Vec<usize>, y: f32, repetir: bool) {
        let altos: Vec<f32> = t.filas[i..].iter().take(1000).map(|f| f.alto).collect();
        let f = &mut t.filas[i];
        let h = f.alto;
        for c in &mut f.celdas {
            let x = t.x + c.x;
            // A merge down takes the shading of its first cell, over all its rows.
            if let Some(color) = c.fondo.filter(|_| c.union != UnionV::Sigue) {
                let h = if c.abarca > 1 { altos.iter().take(c.abarca).sum() } else { h };
                d.ord.push(Orden::Rect { x, y, w: c.w, h, color });
            }
            lado(bordes, &c.bordes[0], x, y, x + c.w, y);
            lado(bordes, &c.bordes[2], x, y + h, x + c.w, y + h);
            lado(bordes, &c.bordes[3], x, y, x, y + h);
            lado(bordes, &c.bordes[1], x + c.w, y, x + c.w, y + h);
            let total: f32 = altos.iter().take(c.abarca).sum();
            let libre = (total - c.alto).max(0.);
            let mut cy = y + c.margen[0]
                + match c.vertical {
                    Vertical::Arriba => 0.,
                    Vertical::Centro => libre / 2.,
                    Vertical::Abajo => libre,
                };
            if f.exacto {
                d.ord.push(Orden::Recorte { x, y, w: c.w, h });
            }
            let piezas = if repetir { c.piezas.clone() } else { std::mem::take(&mut c.piezas) };
            for p in piezas {
                notas.extend(&p.notas);
                let a = p.alto;
                d.meter(p.d, x + c.margen[3], cy);
                cy += a;
            }
            if f.exacto {
                d.ord.push(Orden::FinRecorte);
            }
        }
    }

    /// Separa lo que cabe en `hueco`. La fila original queda con el resto. `None` si no cabe nada.
    pub(crate) fn partir_fila(f: &mut FilaM, hueco: f32, obligado: bool) -> Option<FilaM> {
        // Con una unión que sigue más abajo solo se parte si no hay otro remedio.
        let une = f.celdas.iter().any(|c| c.abarca > 1 && !c.piezas.is_empty());
        if f.exacto || (f.no_partir || une) && !obligado {
            return None;
        }
        let mut cabe = vec![];
        for c in &f.celdas {
            let mut h = c.margen[0] + c.margen[2];
            let mut n = 0;
            for p in &c.piezas {
                if h + p.alto > hueco && !(obligado && n == 0) {
                    break;
                }
                h += p.alto;
                n += 1;
            }
            if n == 0 && !c.piezas.is_empty() {
                return None;
            }
            cabe.push((n, h));
        }
        if cabe.iter().zip(&f.celdas).all(|(k, c)| k.0 == c.piezas.len()) {
            return None;
        }
        let alto = cabe.iter().map(|k| k.1).fold(0f32, f32::max).min(hueco.max(1.));
        let mut parte = FilaM { alto, exacto: false, cabecera: false, no_partir: false, celdas: vec![] };
        let mut resto = 0f32;
        for (c, (n, _)) in f.celdas.iter_mut().zip(cabe) {
            let cola = c.piezas.split_off(n);
            let piezas = std::mem::replace(&mut c.piezas, cola);
            let m = c.margen[0] + c.margen[2];
            parte.celdas.push(CeldaM {
                x: c.x,
                w: c.w,
                alto: piezas.iter().map(|p| p.alto).sum::<f32>() + m,
                piezas,
                fondo: c.fondo,
                bordes: [c.bordes[0], c.bordes[1], c.bordes[2].or(c.bordes[0]), c.bordes[3]],
                margen: c.margen,
                vertical: Vertical::Arriba,
                union: c.union,
                abarca: 1,
            });
            c.alto = c.piezas.iter().map(|p| p.alto).sum::<f32>() + m;
            c.vertical = Vertical::Arriba;
            c.bordes[0] = c.bordes[0].or(c.bordes[2]);
            // Lo que queda de una unión dispone también de las filas siguientes.
            if c.abarca == 1 {
                resto = resto.max(c.alto);
            }
        }
        f.alto = resto.max(2.);
        Some(parte)
    }
}
