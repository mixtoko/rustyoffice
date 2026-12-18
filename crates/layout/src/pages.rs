//! Placement on pages: columns, notes, floating objects, headers and footers.
use crate::parrafo::{Atomo, Linea, Salto, Tipo};
use crate::tabla::lado;
use crate::{Dibujado, Pagina, Tras};
use dibujo::{Fuentes, Orden, Patron};
use documento::*;
use std::collections::HashMap;
use std::sync::Arc;

mod drop_cap;
mod line_numbers;

/// Indivisible piece of a content stack.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pieza {
    pub alto: f32,
    pub d: Dibujado,
    pub notas: Vec<usize>,
}
#[derive(Clone, Copy)]
struct Excluida {
    caja: [f32; 4],
    toda: bool,
}
#[derive(Clone, Default)]
struct Pag {
    sec: usize,
    num: i64,
    primera: bool,
    cuerpo: Dibujado,
    detras: Dibujado,
    delante: Dibujado,
    notas: Vec<Pieza>,
    alto_notas: f32,
    excl: Vec<Excluida>,
    /// Body lines to number, and the number of the first one.
    lines: Vec<line_numbers::Numbered>,
    first_line: u32,
}

/// State when starting the first block of a page: layout can continue from here.
#[derive(Clone)]
pub(crate) struct Hito {
    sec: usize,
    bloque: usize,
    /// Open pages, counting the current one.
    pags: usize,
    pag: Pag,
    y: f32,
    y_max: f32,
    techo: f32,
    suelo: f32,
    col: usize,
    vacia: bool,
}
impl Hito {
    /// Whether from here on everything comes out the same as from the other one.
    /// Blocks after `bloque` of section `sec` moved by `d` places.
    pub(crate) fn mover(&mut self, sec: usize, bloque: usize, d: isize) {
        if self.sec == sec && self.bloque > bloque {
            self.bloque = self.bloque.saturating_add_signed(d);
        }
    }
    fn igual(&self, o: &Hito) -> bool {
        let a = |h: &Hito| (h.sec, h.bloque, h.pags, h.y.to_bits(), h.y_max.to_bits(), h.techo.to_bits(), h.suelo.to_bits(), h.col, h.vacia);
        let p = |h: &Hito| (h.pag.sec, h.pag.num, h.pag.primera, h.pag.cuerpo.ord.len(), h.pag.cuerpo.textos.len());
        let t = |(x, y): (&crate::TextoPag, &crate::TextoPag)| (x.x.to_bits(), x.y.to_bits(), x.sale) == (y.x.to_bits(), y.y.to_bits(), y.sale) && x.forma.texto == y.forma.texto;
        a(self) == a(o) && p(self) == p(o) && self.pag.cuerpo.textos.iter().zip(&o.pag.cuerpo.textos).all(t)
    }
}
/// Following blocks that a heading looks at so it is not left alone.
const CADENA: usize = 8;

const SEPARA_NOTAS: f32 = 10.;
const MAX_PAGINAS: usize = 20_000;
const PRIMERAS: usize = 3;

pub(crate) struct Motor<'a> {
    pub doc: &'a Documento,
    pub f: &'a mut Fuentes,
    pub num_pagina: String,
    pub total: usize,
    pub usa_total: bool,
    pub en_cuerpo: bool,
    pags: Vec<Pag>,
    sec: usize,
    /// Vertical limits of the text on the current page and column.
    techo: f32,
    suelo: f32,
    y: f32,
    col: usize,
    /// Nothing has been placed in the column yet.
    vacia: bool,
    y_max: f32,
    limite: Option<f32>,
    resto_notas: Vec<Pieza>,
    altos: HashMap<(usize, usize, bool), f32>,
    prof: usize,
    pub en_celda: bool,
    /// Only recorded if it is going to be edited.
    pub hitos: Option<Vec<Hito>>,
    /// When laying out again: which section and block change, and the earlier milestones.
    busca: Option<((usize, usize), Vec<Hito>)>,
    hallado: Option<usize>,
    /// Stops the body once this many pages are open (a quick look at a few pages).
    hasta: usize,
    /// A drop cap waiting for its paragraph.
    drop: Option<drop_cap::Pending>,
}

/// Boxes relative to which floating objects are placed.
struct Marco {
    pagina: [f32; 4],
    margen: [f32; 4],
    columna: (f32, f32),
    parrafo: f32,
}

fn ubicar(o: &Objeto, a: &Ancla, m: &Marco) -> (f32, f32) {
    let eje = |r: Respecto, d: Donde, pag: (f32, f32), mar: (f32, f32), tex: (f32, f32), t: f32| {
        let (ini, tam) = match r {
            Respecto::Pagina => pag,
            Respecto::Margen => mar,
            Respecto::Texto => tex,
        };
        match d {
            Donde::Desplazado(x) => ini + x,
            Donde::Alineado(k) => ini + (tam - t) * k,
        }
    };
    let (p, g) = (m.pagina, m.margen);
    (
        eje(a.h.0, a.h.1, (p[0], p[2]), (g[0], g[2]), m.columna, o.ancho),
        eje(a.v.0, a.v.1, (p[1], p[3]), (g[1], g[3]), (m.parrafo, 0.), o.alto),
    )
}

impl<'a> Motor<'a> {
    pub fn nuevo(doc: &'a Documento, f: &'a mut Fuentes, total: Option<usize>) -> Motor<'a> {
        Motor {
            doc,
            f,
            num_pagina: "1".into(),
            total: total.unwrap_or(1),
            usa_total: false,
            en_cuerpo: false,
            pags: vec![],
            sec: 0,
            techo: 0.,
            suelo: 0.,
            y: 0.,
            col: 0,
            vacia: true,
            y_max: 0.,
            limite: None,
            resto_notas: vec![],
            altos: HashMap::new(),
            prof: 0,
            en_celda: false,
            hitos: None,
            busca: None,
            hallado: None,
            hasta: MAX_PAGINAS,
            drop: None,
        }
    }

    fn s(&self) -> &'a Seccion {
        &self.doc.secciones[self.sec]
    }
    fn ancho_col(&self) -> f32 {
        let s = self.s();
        documento::typography::column_box(&s.column_widths, s.columnas, s.entre_columnas, s.ancho - s.margen[1] - s.margen[3], self.col).1
    }
    fn x_col(&self) -> f32 {
        let s = self.s();
        s.margen[3] + documento::typography::column_box(&s.column_widths, s.columnas, s.entre_columnas, s.ancho - s.margen[1] - s.margen[3], self.col).0
    }
    fn pag(&mut self) -> &mut Pag {
        self.pags.last_mut().expect("siempre hay una página abierta")
    }
    fn fondo(&self) -> f32 {
        let p = self.pags.last().expect("siempre hay una página abierta");
        let n = if p.alto_notas > 0. { p.alto_notas + SEPARA_NOTAS } else { 0. };
        let b = self.suelo - n;
        self.limite.map_or(b, |l| b.min(l))
    }

    fn zona(&self, pie: bool, p: &Pag) -> Option<Arc<Vec<Bloque>>> {
        let s = &self.doc.secciones[p.sec];
        let z = if pie { &s.pies } else { &s.cabeceras };
        let i = if s.primera_distinta && p.primera {
            1
        } else if self.doc.pares_impares && p.num % 2 == 0 {
            2
        } else {
            0
        };
        z[i].clone()
    }
    fn alto_zona(&mut self, pie: bool) -> f32 {
        let p = self.pags.last().cloned().unwrap_or_default();
        let Some(z) = self.zona(pie, &p) else { return 0. };
        let k = (Arc::as_ptr(&z) as usize, p.sec, pie);
        if let Some(h) = self.altos.get(&k) {
            return *h;
        }
        let s = &self.doc.secciones[p.sec];
        let h = self.apilar(&z, s.ancho - s.margen[1] - s.margen[3]).iter().map(|p| p.alto).sum();
        self.altos.insert(k, h);
        h
    }

    fn nueva_pagina(&mut self) {
        let (num, primera) = match self.pags.last() {
            None => (self.s().num_inicial.unwrap_or(1), true),
            Some(p) if p.sec != self.sec => (self.s().num_inicial.unwrap_or(p.num + 1), true),
            Some(p) => (p.num + 1, false),
        };
        let first_line = self.first_line_number();
        self.pags.push(Pag { sec: self.sec, num, primera, first_line, ..Default::default() });
        self.num_pagina = numero(num, &self.s().num_formato);
        let en = std::mem::replace(&mut self.en_cuerpo, false);
        let (hc, hp) = (self.alto_zona(false), self.alto_zona(true));
        self.en_cuerpo = en;
        let s = self.s();
        self.techo = if hc > 0. { s.margen[0].max(s.dist_cabecera + hc) } else { s.margen[0] };
        self.suelo = s.alto - if hp > 0. { s.margen[2].max(s.dist_pie + hp) } else { s.margen[2] };
        if self.suelo - self.techo < 30. {
            // Oversized header: the text wins.
            self.techo = s.margen[0].min(s.alto * 0.4);
            self.suelo = s.alto - s.margen[2].min(s.alto * 0.4);
        }
        self.y = self.techo;
        self.y_max = self.techo;
        self.col = 0;
        self.vacia = true;
        self.limite = None;
        let resto = std::mem::take(&mut self.resto_notas);
        self.poner_notas(resto);
    }

    fn siguiente_columna(&mut self) {
        self.y_max = self.y_max.max(self.y);
        if self.col + 1 < self.s().columnas {
            self.col += 1;
            self.y = self.techo;
            self.vacia = true;
        } else {
            self.nueva_pagina();
        }
    }

    fn poner_notas(&mut self, v: Vec<Pieza>) {
        for p in v {
            let cabe = self.pag().alto_notas + p.alto <= (self.suelo - self.techo) * 0.8;
            if self.resto_notas.is_empty() && (cabe || self.pag().notas.is_empty()) {
                let g = self.pag();
                g.alto_notas += p.alto;
                g.notas.push(p);
            } else {
                self.resto_notas.push(p);
            }
        }
    }
    fn medir_notas(&mut self, v: &[usize]) -> Vec<Pieza> {
        let s = self.s();
        let w = s.ancho - s.margen[1] - s.margen[3];
        v.iter()
            .filter_map(|i| self.doc.notas.get(*i))
            .filter(|n| !n.final_)
            .flat_map(|n| self.apilar(&n.bloques, w))
            .collect()
    }

    // ---------- Unpaginated stacks: cells, boxes, headers and notes ----------

    pub(crate) fn apilar(&mut self, b: &[Bloque], w: f32) -> Vec<Pieza> {
        self.prof += 1;
        let celda = std::mem::take(&mut self.en_celda);
        let mut v: Vec<Pieza> = vec![];
        if self.prof < 60 {
            let en = std::mem::replace(&mut self.en_cuerpo, false);
            let mut ant: Option<&Parrafo> = None;
            for (i, x) in b.iter().enumerate() {
                match x {
                    Bloque::Parrafo(p) => {
                        let sig = b.get(i + 1);
                        // Word requires an empty paragraph after a table at the end of a cell: it is not shown.
                        let sobra = celda && i + 1 == b.len() && i > 0 && p.trozos.is_empty() && matches!(b[i - 1], Bloque::Tabla(_));
                        if !sobra {
                            self.apilar_parrafo(p, ant, sig, w, &mut v);
                        }
                        ant = Some(p);
                    }
                    Bloque::Tabla(t) => {
                        let mut t = self.medir_tabla(t, w);
                        let mut bordes = vec![];
                        let n = t.filas.len();
                        for i in 0..n {
                            let mut z = Pieza { alto: t.filas[i].alto, ..Default::default() };
                            let mut notas = vec![];
                            self.pintar_fila(&mut t, i, &mut z.d, &mut bordes, &mut notas, 0., false);
                            z.d.ord.append(&mut bordes);
                            z.notas = notas;
                            v.push(z);
                        }
                        ant = None;
                    }
                }
            }
            self.en_cuerpo = en;
        }
        self.prof -= 1;
        v
    }

    fn apilar_parrafo(&mut self, p: &Parrafo, ant: Option<&Parrafo>, sig: Option<&Bloque>, w: f32, v: &mut Vec<Pieza>) {
        let (antes, despues) = espacios(p, ant, sig);
        let mut at = self.atomos(p);
        let mut i = 0;
        let mut ls: Vec<Linea> = vec![];
        loop {
            let (l, j) = if at.is_empty() { (self.linea_vacia(p, w), 1) } else { self.linea(p, &mut at, i, 0., w, w) };
            ls.push(l);
            i = j;
            if i >= at.len() {
                break;
            }
        }
        let n = ls.len();
        let (su, sd) = bordes_visibles(p, ant, sig);
        for (k, l) in ls.into_iter().enumerate() {
            let (a, d) = (if k == 0 { antes } else { 0. }, if k + 1 == n { despues } else { 0. });
            let mut z = Pieza { alto: a + l.alto + d, notas: l.notas, ..Default::default() };
            adornos(p, &mut z.d.ord, 0., a, w, l.alto, k == 0 && su, k + 1 == n && sd);
            z.d.meter(l.d, 0., a);
            for o in &l.flotantes {
                let Some(an) = &o.ancla else { continue };
                let dib = self.objeto(&o.dibujo, o.ancho, o.alto);
                if an.ajuste == Ajuste::Ninguno {
                    let m = Marco { pagina: [0., 0., w, 0.], margen: [0., 0., w, 0.], columna: (0., w), parrafo: a };
                    let (x, y) = ubicar(o, an, &m);
                    if an.detras {
                        let resto = std::mem::take(&mut z.d);
                        z.d.meter(dib, x, y);
                        z.d.meter(resto, 0., 0.);
                    } else {
                        z.d.meter(dib, x, y);
                    }
                } else {
                    // In a cell, the object takes its own space.
                    let x = match an.h.1 {
                        Donde::Alineado(k) => (w - o.ancho) * k,
                        Donde::Desplazado(x) => x.clamp(0., (w - o.ancho).max(0.)),
                    };
                    let mut q = Pieza { alto: o.alto + 4., ..Default::default() };
                    q.d.meter(dib, x, 2.);
                    v.push(q);
                }
            }
            v.push(z);
        }
    }

    fn linea_vacia(&mut self, p: &Parrafo, w: f32) -> Linea {
        let alto = self.alto_vacio(p);
        let mut l = Linea { alto, ..Default::default() };
        let c = self.cara_de(&p.fin);
        l.base = (alto - c.descenso * p.fin.tam).max(0.);
        let forma = self.f.formar(&c, "");
        let ini = p.prop.izq + p.prop.primera;
        let libre = (w - p.prop.der - ini).max(0.);
        let x = ini
            + match p.prop.alin {
                Alin::Centro => libre / 2.,
                Alin::Derecha => libre,
                _ => 0.,
            };
        let sale = crate::Sale { p: p.id, ..Default::default() };
        l.d.textos.push(crate::TextoPag { x, y: 0., w: 0., h: alto, tam: p.fin.tam, forma, tras: Tras::Parrafo, sale });
        l
    }

    pub(crate) fn objeto(&mut self, d: &Dibujo, w: f32, h: f32) -> Dibujado {
        let mut r = Dibujado::default();
        self.prof += 1;
        match d {
            _ if self.prof > 60 => {}
            Dibujo::Imagen { datos, recorte } => {
                r.ord.push(Orden::Imagen { x: 0., y: 0., w, h, datos: datos.clone(), recorte: *recorte })
            }
            Dibujo::Grafico(g) => r.ord = dibujo::graficos::dibujar(g, 0., 0., w, h, self.f),
            Dibujo::Hueco(s) => dibujo::hueco(&mut r.ord, self.f, 0., 0., w, h, s),
            Dibujo::Washout(d) => {
                r = self.objeto(d, w, h);
                r.ord.push(Orden::Velo { x: 0., y: 0., w, h, color: 0xFFFFFF, alfa: documento::watermark::WASHOUT });
            }
            Dibujo::Rotulo(t) => rotulo(&mut r.ord, self.f, t, w, h),
            Dibujo::Linea { grosor, color, sube } => {
                let (y0, y1) = if *sube { (h, 0.) } else { (0., h) };
                r.ord.push(Orden::Linea { x0: 0., y0, x1: w, y1, grosor: *grosor, color: *color, patron: Patron::Continuo });
            }
            Dibujo::Grupo(v) => {
                for (c, x) in v {
                    let q = self.objeto(x, c[2], c[3]);
                    r.meter(q, c[0], c[1]);
                }
            }
            Dibujo::Figura { geometria, fondo, borde, dentro } => {
                let v = dibujo::geometria::prefijada(geometria, &|_| None, w, h).or_else(|| dibujo::geometria::prefijada("rect", &|_| None, w, h)).unwrap_or_default();
                let figuras: Vec<dibujo::Figura> = v
                    .into_iter()
                    .map(|t| dibujo::Figura {
                        relleno: fondo.filter(|_| t.relleno).map(|c| dibujo::Pintura::Liso(c, 1.)),
                        trazo: borde.filter(|_| t.linea).map(|(g, c)| dibujo::Trazo { grosor: g, color: c, alfa: 1., patron: Patron::Continuo }),
                        contornos: t.contornos,
                    })
                    .collect();
                // Fill first, then what goes inside, then the outline on top.
                for f in &figuras {
                    if f.relleno.is_some() {
                        r.ord.push(Orden::Figura(dibujo::Figura { trazo: None, ..f.clone() }.into()));
                    }
                }
                if let Some(d) = dentro {
                    let q = self.objeto(d, w, h);
                    r.meter(q, 0., 0.);
                }
                for f in figuras {
                    if f.trazo.is_some() {
                        r.ord.push(Orden::Figura(dibujo::Figura { relleno: None, ..f }.into()));
                    }
                }
            }
            Dibujo::Caja { bloques, fondo, borde, margen, vertical, elipse } => {
                if *elipse {
                    let p = |k: f32| {
                        (0..48)
                            .map(|i| {
                                let t = i as f32 / 48. * std::f32::consts::TAU;
                                (w / 2. + (w / 2. - k) * t.cos(), h / 2. + (h / 2. - k) * t.sin())
                            })
                            .collect::<Vec<_>>()
                    };
                    if let Some((_, c)) = borde {
                        r.ord.push(Orden::Poligono { puntos: p(0.), color: *c });
                    }
                    if fondo.is_some() || borde.is_some() {
                        r.ord.push(Orden::Poligono { puntos: p(borde.map_or(0., |b| b.0)), color: fondo.unwrap_or(0xFFFFFF) });
                    }
                } else {
                    if let Some(c) = fondo {
                        r.ord.push(Orden::Rect { x: 0., y: 0., w, h, color: *c });
                    }
                    if let Some((g, c)) = borde {
                        r.ord.extend(dibujo::marco(0., 0., w, h, *g, *c));
                    }
                }
                let ps = self.apilar(bloques, (w - margen[1] - margen[3]).max(4.));
                let alto: f32 = ps.iter().map(|p| p.alto).sum();
                let libre = (h - margen[0] - margen[2] - alto).max(0.);
                let mut y = margen[0]
                    + match vertical {
                        Vertical::Arriba => 0.,
                        Vertical::Centro => libre / 2.,
                        Vertical::Abajo => libre,
                    };
                for p in ps {
                    r.meter(p.d, margen[3], y);
                    y += p.alto;
                }
            }
        }
        self.prof -= 1;
        r
    }

    // ---------- Body ----------

    /// First free gap from `y`: (y, x0, x1) relative to the column.
    fn franja(&self, mut y: f32, alto: f32) -> (f32, f32, f32) {
        let (cx, w) = (self.x_col(), self.ancho_col());
        let excl = &self.pags.last().expect("hay página").excl;
        for _ in 0..200 {
            let (mut a, mut b) = (0f32, w);
            let mut baja: Option<f32> = None;
            for e in excl {
                let c = e.caja;
                if c[1] >= y + alto || c[1] + c[3] <= y + 0.01 || c[0] >= cx + b || c[0] + c[2] <= cx + a {
                    continue;
                }
                let fin = c[1] + c[3];
                let (izq, der) = (c[0] - cx - a, cx + b - c[0] - c[2]);
                if e.toda || izq.max(der) < 40. {
                    baja = Some(baja.map_or(fin, |v| v.max(fin)));
                } else if izq >= der {
                    b = c[0] - cx;
                } else {
                    a = c[0] + c[2] - cx;
                }
            }
            match baja {
                Some(f) if f > y => y = f,
                _ => return (y, a, b),
            }
        }
        (y, 0., w)
    }

    /// Places the floating objects of the paragraph that starts at `y`.
    fn flotantes(&mut self, at: &[Atomo], y: f32) {
        for a in at {
            let Tipo::Objeto(o) = &a.tipo else { continue };
            let Some(an) = &o.ancla else { continue };
            let s = self.s();
            let (x_col, w_col) = (self.x_col(), self.ancho_col());
            let m = Marco {
                pagina: [0., 0., s.ancho, s.alto],
                margen: [s.margen[3], s.margen[0], s.ancho - s.margen[1] - s.margen[3], s.alto - s.margen[0] - s.margen[2]],
                columna: (x_col, w_col),
                parrafo: y,
            };
            let (x, mut y) = ubicar(o, an, &m);
            // It is not allowed off the bottom of the page. If it is in line with the text and pushes it
            // aside, not off the margin either, like LibreOffice: it would cover the footer.
            let cuerpo = self.suelo - self.techo;
            if an.v.0 == Respecto::Texto && an.ajuste != Ajuste::Ninguno && o.alto <= cuerpo {
                y = y.min(self.suelo - o.alto);
            }
            if y + o.alto > s.alto {
                y = (s.alto - o.alto).max(0.);
            }
            let d = self.objeto(&o.dibujo, o.ancho, o.alto);
            let g = self.pag();
            if an.detras { &mut g.detras } else { &mut g.delante }.meter(d, x, y);
            g.delante.objetos.push(crate::ObjetoPag { caja: [x, y, o.ancho, o.alto], sale: a.sale, flotante: true });
            if an.ajuste != Ajuste::Ninguno {
                let k = an.distancia;
                g.excl.push(Excluida {
                    caja: [x - k[3], y - k[0], o.ancho + k[1] + k[3], o.alto + k[0] + k[2]],
                    toda: an.ajuste == Ajuste::ArribaAbajo,
                });
            }
        }
    }

    fn parrafo(&mut self, p: &'a Parrafo, ant: Option<&'a Parrafo>, resto: &'a [Bloque]) {
        let sig = resto.first();
        if let Some(Bloque::Parrafo(q)) = sig.filter(|_| p.prop.drop_cap.is_some()) {
            if self.prepare_drop_cap(p, q) {
                return;
            }
        }
        if p.prop.salto_antes && !self.vacia {
            self.nueva_pagina();
        }
        let (mut antes, despues) = espacios(p, ant, sig);
        let mut at = self.atomos(p);
        if p.prop.con_siguiente && !self.vacia {
            let h = self.alto_cadena(p, resto) + antes;
            if self.y + h > self.fondo() && h < (self.suelo - self.techo) * 0.9 {
                self.siguiente_columna();
            }
        }
        if self.vacia && self.pags.len() > 1 && self.col == 0 && !self.pag().primera {
            antes = 0.;
        }
        let hay_flotantes = at.iter().any(|a| matches!(&a.tipo, Tipo::Objeto(o) if o.ancla.is_some()));
        if hay_flotantes {
            // If the paragraph does not fit here, its objects go with it.
            if !self.vacia && self.y + antes + self.alto_vacio(p) > self.fondo() {
                self.siguiente_columna();
                antes = 0.;
            }
            self.flotantes(&at, self.y + antes);
        }
        let (su, sd) = bordes_visibles(p, ant, sig);
        let mut w;
        let mut i = 0;
        let mut comienzo = true;
        let mut y = self.y + antes;
        loop {
            // Unequal columns: each one has its width.
            w = self.ancho_col();
            // With objects around, line by line; without them, the whole paragraph at once.
            let libre = !self.pag().excl.iter().any(|e| e.caja[1] + e.caja[3] > y);
            let mut ls: Vec<(Linea, f32, usize)> = vec![];
            if at.is_empty() {
                let l = self.linea_vacia(p, w);
                let (yy, ..) = self.franja(y, l.alto);
                ls.push((l, yy, 1));
            } else if libre {
                let mut k = i;
                let mut yy = y;
                let tope = self.s().alto;
                loop {
                    let x0 = self.drop_cap_left(p, ls.len());
                    let (l, j) = self.linea(p, &mut at, k, x0, w, w);
                    let h = l.alto;
                    let corta = l.salto.is_some();
                    ls.push((l, yy, j));
                    yy += h;
                    k = j;
                    // A few extra lines are enough to decide widows.
                    if k >= at.len() || corta || yy > tope + 3. * h {
                        break;
                    }
                }
            } else {
                let mut k = i;
                let mut yy = y;
                let guia = self.alto_vacio(p);
                loop {
                    let (y2, a, b) = self.franja(yy, guia);
                    let a = a.max(self.drop_cap_left(p, ls.len()));
                    let (l, j) = self.linea(p, &mut at, k, a, b, w);
                    let h = l.alto;
                    let corta = l.salto.is_some();
                    ls.push((l, y2, j));
                    yy = y2 + h;
                    k = j;
                    if k >= at.len() || corta || yy > self.suelo + 3. * h {
                        break;
                    }
                }
            }
            let completo = ls.last().is_some_and(|l| l.2 >= at.len().max(1) || l.0.salto.is_some());
            let total = ls.len();
            // How many fit, counting the notes they drag along.
            let mut n = 0;
            let mut notas: Vec<Pieza> = vec![];
            let mut alto_notas = 0.;
            for (l, yy, _) in &ls {
                let nuevas = if l.notas.is_empty() { vec![] } else { self.medir_notas(&l.notas) };
                let mut h: f32 = nuevas.iter().map(|q| q.alto).sum();
                if h > 0. && alto_notas == 0. && self.pag().alto_notas == 0. {
                    h += SEPARA_NOTAS;
                }
                // A huge note may continue on the next page.
                let cuenta = h.min((self.suelo - self.techo) * 0.5);
                if yy + l.alto > self.fondo() - alto_notas - cuenta + 0.1 {
                    break;
                }
                alto_notas += cuenta;
                notas.extend(nuevas);
                n += 1;
            }
            if n < total || !completo {
                if p.prop.lineas_juntas && comienzo && !self.vacia && completo {
                    n = 0;
                }
                if p.prop.viudas && n > 0 {
                    if completo && total - n == 1 && n > 1 {
                        n -= 1;
                    }
                    if comienzo && n == 1 && total > 1 && !self.vacia {
                        n = 0;
                    }
                }
                if n == 0 && self.vacia {
                    n = 1;
                }
                notas = (0..n).flat_map(|k| ls[k].0.notas.clone()).collect::<Vec<_>>().pipe(|v| self.medir_notas(&v));
            }
            let fin_parrafo = completo && n == total && ls.last().is_some_and(|l| l.2 >= at.len());
            if n > 0 {
                let (y0, y1) = (ls[0].1, ls[n - 1].1 + ls[n - 1].0.alto);
                let x = self.x_col();
                let mut ord = vec![];
                adornos(p, &mut ord, x, y0, w, y1 - y0, comienzo && su, fin_parrafo && sd);
                self.pag().cuerpo.ord.append(&mut ord);
                let fondo_letra = if self.drop.is_some() {
                    let v: Vec<(f32, f32)> = ls.iter().map(|(l, yy, _)| (*yy, yy + l.base)).collect();
                    self.place_drop_cap(p, x, &v)
                } else {
                    None
                };
                let bases: Vec<f32> = ls[..n].iter().map(|(l, yy, _)| yy + l.base).collect();
                self.number_lines(p, x, &bases);
                let g = self.pag();
                i = ls[n - 1].2;
                let salto = ls[n - 1].0.salto;
                for (l, yy, _) in ls.into_iter().take(n) {
                    g.cuerpo.meter(l.d, x, yy);
                }
                // A paragraph shorter than its drop cap does not let the next one under the letter.
                let y1 = if i >= at.len() { fondo_letra.map_or(y1, |f| y1.max(f)) } else { y1 };
                self.poner_notas(notas);
                self.y = y1;
                self.vacia = false;
                comienzo = false;
                if i >= at.len() {
                    self.y += despues;
                    self.y_max = self.y_max.max(self.y);
                    match salto {
                        Some(Salto::Pagina) => self.nueva_pagina(),
                        Some(Salto::Columna) => self.siguiente_columna(),
                        None => {}
                    }
                    return;
                }
                match salto {
                    Some(Salto::Pagina) => {
                        self.nueva_pagina();
                        y = self.y;
                        continue;
                    }
                    Some(Salto::Columna) => {
                        self.siguiente_columna();
                        y = self.y;
                        continue;
                    }
                    None => {}
                }
            }
            if self.pags.len() >= MAX_PAGINAS {
                return;
            }
            self.siguiente_columna();
            y = self.y;
        }
    }

    /// Height of a heading and of what must stay with it.
    fn alto_cadena(&mut self, p: &Parrafo, resto: &[Bloque]) -> f32 {
        let w = self.ancho_col();
        let mut h = 0.;
        let mut actual = p;
        for (k, b) in std::iter::once(None).chain(resto.iter().map(Some)).take(8).enumerate() {
            match b {
                Some(Bloque::Tabla(t)) => {
                    let mut t = t.clone();
                    t.filas.truncate(1);
                    return h + self.medir_tabla(&t, w).filas.first().map_or(0., |f| f.alto.min(60.));
                }
                Some(Bloque::Parrafo(q)) => actual = q,
                None => {}
            }
            let mut v = vec![];
            self.apilar_parrafo(actual, None, None, w, &mut v);
            if k > 0 && !actual.prop.con_siguiente {
                return h + v.iter().take(2).map(|z| z.alto).sum::<f32>();
            }
            h += v.iter().map(|z| z.alto).sum::<f32>();
        }
        h
    }

    fn tabla(&mut self, t: &Tabla) {
        let w = self.ancho_col();
        let mut t = self.medir_tabla(t, w);
        let (y, ..) = self.franja(self.y, t.filas.first().map_or(10., |f| f.alto));
        self.y = y;
        let cab = t.filas.iter().take_while(|f| f.cabecera).count();
        let cab = if cab < t.filas.len() { cab } else { 0 };
        let alto_cab: f32 = t.filas[..cab].iter().map(|f| f.alto).sum();
        let repite = cab > 0 && alto_cab < (self.suelo - self.techo) * 0.5;
        let mut bordes: Vec<Orden> = vec![];
        let mut i = 0;
        // Safety net: each new page places at least something.
        while i < t.filas.len() {
            let hueco = self.fondo() - self.y;
            let mut alto = t.filas[i].alto;
            if i < cab {
                // The heading is not left alone at the bottom.
                alto = alto_cab + t.filas.get(cab).map_or(0., |f| f.alto.min(40.));
            }
            if alto <= hueco + 0.1 {
                if i >= cab {
                    Motor::repartir_uniones(&mut t, i, hueco);
                }
                self.fila(&mut t, i, &mut bordes, i < cab && repite);
                i += 1;
                continue;
            }
            let obligado = self.vacia;
            if i >= cab || obligado {
                if let Some(parte) = Motor::partir_fila(&mut t.filas[i], hueco, obligado) {
                    t.filas.insert(i, parte);
                    self.fila(&mut t, i, &mut bordes, false);
                    t.filas.remove(i);
                    Motor::ajustar_uniones(&mut t, i);
                } else if obligado {
                    self.fila(&mut t, i, &mut bordes, i < cab && repite);
                    i += 1;
                    if i >= t.filas.len() {
                        break;
                    }
                }
            }
            self.pag().cuerpo.ord.append(&mut bordes);
            if self.pags.len() >= MAX_PAGINAS {
                return;
            }
            self.siguiente_columna();
            if repite && i >= cab {
                for k in 0..cab {
                    self.fila(&mut t, k, &mut bordes, true);
                }
                self.vacia = true;
            }
        }
        self.pag().cuerpo.ord.append(&mut bordes);
        self.y_max = self.y_max.max(self.y);
    }

    fn fila(&mut self, t: &mut crate::tabla::TablaM, i: usize, bordes: &mut Vec<Orden>, repetir: bool) {
        let mut d = Dibujado::default();
        let (mut b, mut notas) = (vec![], vec![]);
        self.pintar_fila(t, i, &mut d, &mut b, &mut notas, 0., repetir);
        if t.p != 0 {
            let w = t.bordes.last().copied().unwrap_or(0.);
            d.tablas.push(crate::TablaPag { caja: [t.x, 0., w, t.filas[i].alto], bordes: t.bordes.clone(), p: t.p });
        }
        let (x, y) = (self.x_col(), self.y);
        b.iter_mut().for_each(|o| crate::mover(o, x, y));
        bordes.append(&mut b);
        self.pag().cuerpo.meter(d, x, y);
        if !notas.is_empty() {
            let v = self.medir_notas(&notas);
            self.poner_notas(v);
        }
        self.y += t.filas[i].alto;
        self.vacia = false;
    }

    /// Records a milestone if this is the first block of the page. `true` if it can already stop.
    fn apuntar(&mut self, bloque: usize) -> bool {
        let Some(v) = &self.hitos else { return false };
        let n = self.pags.len();
        if v.last().is_some_and(|h| h.pags == n) || !self.resto_notas.is_empty() || self.limite.is_some() || self.drop.is_some() {
            return false;
        }
        let Some(p) = self.pags.last().filter(|p| p.notas.is_empty() && p.excl.is_empty() && p.detras.ord.is_empty() && p.delante.ord.is_empty()) else { return false };
        let h = Hito { sec: self.sec, bloque, pags: n, pag: p.clone(), y: self.y, y_max: self.y_max, techo: self.techo, suelo: self.suelo, col: self.col, vacia: self.vacia };
        if let Some(((sec, tocado), viejos)) = &self.busca {
            // The previous and the next block affect spacing and borders.
            if self.sec > *sec || bloque > tocado + 1 {
                self.hallado = viejos.binary_search_by_key(&n, |v| v.pags).ok().filter(|i| viejos[*i].igual(&h));
                if self.hallado.is_some() {
                    return true;
                }
            }
        }
        self.hitos.as_mut().expect("hay hitos").push(h);
        false
    }
    fn cuerpo(&mut self, b: &'a [Bloque]) {
        self.cuerpo_desde(b, 0, false);
    }
    fn cuerpo_desde(&mut self, b: &'a [Bloque], desde: usize, apunta: bool) {
        let mut ant: Option<&Parrafo> = match desde.checked_sub(1).map(|i| &b[i]) {
            Some(Bloque::Parrafo(p)) => Some(p),
            _ => None,
        };
        for (i, x) in b.iter().enumerate().skip(desde) {
            if self.pags.len() >= self.hasta || apunta && self.apuntar(i) {
                return;
            }
            match x {
                Bloque::Parrafo(p) => {
                    self.parrafo(p, ant, &b[i + 1..]);
                    ant = Some(p);
                }
                Bloque::Tabla(t) => {
                    self.tabla(t);
                    ant = None;
                }
            }
        }
    }

    fn seccion(&mut self, i: usize) {
        let s = &self.doc.secciones[i];
        let ant = self.pags.last().map(|p| &self.doc.secciones[p.sec]);
        let sigue = s.inicio == Inicio::Continua && ant.is_some_and(|a| a.ancho == s.ancho && a.alto == s.alto);
        self.sec = i;
        if sigue {
            // Continues on the same page, below what came before.
            self.y = self.y.max(self.y_max);
            self.techo = self.y;
            self.y_max = self.y;
            self.col = 0;
            if let Some(n) = s.num_inicial.filter(|_| self.vacia) {
                self.pag().num = n;
            }
        } else {
            self.nueva_pagina();
            let n = self.pag().num;
            if s.num_inicial.is_none() && self.pags.len() > 1 && (s.inicio == Inicio::Par && n % 2 != 0 || s.inicio == Inicio::Impar && n % 2 == 0) {
                self.nueva_pagina();
                self.pag().primera = true;
            }
        }
        let equilibra = s.columnas > 1 && self.doc.secciones.get(i + 1).is_some_and(|q| q.inicio == Inicio::Continua);
        if !equilibra {
            self.cuerpo_desde(&s.bloques, 0, true);
            return;
        }
        // Balanced columns: look for the smallest height at which everything fits.
        let foto = (self.pags.len(), self.pags.last().cloned(), self.y, self.techo, self.suelo, self.vacia);
        let volver = |m: &mut Self| {
            m.pags.truncate(foto.0);
            if let (Some(u), Some(f)) = (m.pags.last_mut(), &foto.1) {
                *u = f.clone();
            }
            (m.y, m.techo, m.suelo, m.vacia, m.col, m.y_max) = (foto.2, foto.3, foto.4, foto.5, 0, foto.2);
            m.limite = None;
            m.resto_notas.clear();
        };
        self.cuerpo(&s.bloques);
        if self.pags.len() > foto.0 {
            return;
        }
        let (mut a, mut b) = (foto.2, self.fondo());
        for _ in 0..9 {
            volver(self);
            let m = (a + b) / 2.;
            self.limite = Some(m);
            self.cuerpo(&s.bloques);
            if self.pags.len() > foto.0 || self.y_max > m + 20. {
                a = m;
            } else {
                b = m;
            }
        }
        volver(self);
        self.limite = Some(b);
        self.cuerpo(&s.bloques);
        self.limite = None;
    }

    /// Lays out again only the pages affected by the change of one paragraph. If the rest cannot be
    /// reused, returns `false` without touching anything.
    pub fn retocar(mut self, sec: usize, bloque: usize, paginas: &mut [Pagina], hitos: &mut Vec<Hito>) -> bool {
        // A new paragraph can change what the earlier headings decide.
        let Some(k) = hitos.iter().rposition(|h| h.sec == sec && h.bloque + CADENA <= bloque || h.sec == sec && h.bloque == 0) else { return false };
        let h = hitos[k].clone();
        let s = &self.doc.secciones[sec];
        let base = h.pags - 1;
        // The earlier ones are not used: they only count for numbering.
        self.pags = vec![Pag::default(); base];
        self.pags.push(h.pag);
        self.sec = sec;
        (self.y, self.y_max, self.techo, self.suelo, self.col, self.vacia) = (h.y, h.y_max, h.techo, h.suelo, h.col, h.vacia);
        self.num_pagina = numero(self.pag().num, &s.num_formato);
        // Header and footer heights, needed to place the notes.
        self.alto_zona(false);
        self.alto_zona(true);
        self.en_cuerpo = true;
        let viejos = std::mem::take(hitos);
        self.hitos = Some(viejos[..k].to_vec());
        self.busca = Some(((sec, bloque), viejos));
        self.cuerpo_desde(&s.bloques, h.bloque, true);
        for i in sec + 1..self.doc.secciones.len() {
            if self.hallado.is_some() {
                break;
            }
            self.seccion(i);
        }
        let viejos = self.busca.take().map(|b| b.1).unwrap_or_default();
        // A milestone that has not changed is reached, or the end with the same pages.
        let fin = match self.hallado {
            Some(j) => viejos[j].pags - 1,
            None => self.pags.len(),
        };
        let entero = self.hallado.is_some() || fin == paginas.len() && self.resto_notas.is_empty() && !self.doc.notas.iter().any(|n| n.final_);
        if self.usa_total || !entero {
            *hitos = viejos;
            return false;
        }
        self.total = paginas.len();
        let nuevas: Vec<Pag> = self.pags.drain(base..fin).collect();
        for (i, p) in nuevas.into_iter().enumerate() {
            paginas[base + i] = self.cerrar(p, false);
        }
        *hitos = self.hitos.take().unwrap_or_default();
        if let Some(j) = self.hallado {
            hitos.extend(viejos.into_iter().skip(j));
        }
        true
    }

    /// Lays out only `n` pages from page `desde`, starting at the closest earlier milestone.
    /// They are an approximation (numbers and fields that count pages may be off), to show
    /// the visible pages at once while the whole document is laid out elsewhere.
    pub fn vistazo(mut self, desde: usize, n: usize, hitos: &[Hito]) -> Option<(usize, Vec<Pagina>)> {
        let h = hitos.iter().rfind(|h| h.pags <= desde + 1)?.clone();
        let sec = h.sec;
        let s = self.doc.secciones.get(sec)?;
        let base = h.pags - 1;
        self.pags = vec![Pag::default(); base];
        self.pags.push(h.pag);
        self.sec = sec;
        (self.y, self.y_max, self.techo, self.suelo, self.col, self.vacia) = (h.y, h.y_max, h.techo, h.suelo, h.col, h.vacia);
        self.num_pagina = numero(self.pag().num, &s.num_formato);
        self.alto_zona(false);
        self.alto_zona(true);
        self.en_cuerpo = true;
        // One more page, so that the last one shown is complete.
        self.hasta = (desde + n + 1).min(MAX_PAGINAS);
        self.cuerpo_desde(&s.bloques, h.bloque.min(s.bloques.len()), false);
        for i in sec + 1..self.doc.secciones.len() {
            if self.pags.len() >= self.hasta {
                break;
            }
            self.seccion(i);
        }
        self.total = self.total.max(self.pags.len());
        let fin = self.pags.len().min(desde + n).max(desde);
        let v: Vec<Pag> = self.pags.drain(desde.min(self.pags.len())..fin.min(self.pags.len())).collect();
        Some((desde, v.into_iter().map(|p| self.cerrar(p, true)).collect()))
    }

    pub fn todo(self, avance: &mut dyn FnMut(Vec<Pagina>)) -> (Vec<Pagina>, bool) {
        let (p, u, _) = self.todo_con(avance);
        (p, u)
    }
    pub fn todo_con(mut self, avance: &mut dyn FnMut(Vec<Pagina>)) -> (Vec<Pagina>, bool, Vec<Hito>) {
        if self.doc.secciones.is_empty() {
            return (vec![], false, vec![]);
        }
        self.en_cuerpo = true;
        let mut avisado = false;
        for i in 0..self.doc.secciones.len() {
            self.seccion(i);
            if !avisado && self.pags.len() > PRIMERAS {
                avisado = true;
                let v = self.pags[..PRIMERAS].to_vec();
                let v = v.into_iter().map(|p| self.cerrar(p, true)).collect();
                avance(v);
            }
        }
        let finales: Vec<&Nota> = self.doc.notas.iter().filter(|n| n.final_).collect();
        if !finales.is_empty() {
            self.y += 8.;
            let (x, y) = (self.x_col(), self.y);
            self.pag().cuerpo.ord.push(Orden::Linea { x0: x, y0: y, x1: x + 144., y1: y, grosor: 0.5, color: 0, patron: Patron::Continuo });
            self.y += 6.;
            for n in finales {
                self.cuerpo(&n.bloques);
            }
        }
        while !self.resto_notas.is_empty() && self.pags.len() < MAX_PAGINAS {
            self.nueva_pagina();
        }
        self.total = self.pags.len();
        let pags = std::mem::take(&mut self.pags);
        let usa = self.usa_total;
        let hitos = self.hitos.take().unwrap_or_default();
        (pags.into_iter().map(|p| self.cerrar(p, false)).collect(), usa, hitos)
    }

    /// Joins the layers of a page and adds header, footer and notes.
    fn cerrar(&mut self, p: Pag, provisional: bool) -> Pagina {
        self.en_cuerpo = false;
        let s = &self.doc.secciones[p.sec];
        self.num_pagina = numero(p.num, &s.num_formato);
        let w = s.ancho - s.margen[1] - s.margen[3];
        let mut d = Dibujado::default();
        if let Some(color) = self.doc.fondo.filter(|c| *c != 0xFFFFFF) {
            d.ord.push(Orden::Rect { x: 0., y: 0., w: s.ancho, h: s.alto, color });
        }
        // Like Word and LibreOffice, the border goes round the header and the footer too.
        let zonas = [false, true].map(|pie| self.zona(pie, &p).is_some_and(|z| !z.is_empty()));
        bordes_pagina(&mut d.ord, s, zonas);
        if s.linea_columnas && s.columnas > 1 {
            lineas_columnas(&mut d.ord, s, &p.cuerpo.textos);
        }
        let (mut sobre, mut textos) = (Dibujado::default(), Dibujado::default());
        for pie in [false, true] {
            let Some(z) = self.zona(pie, &p) else { continue };
            if provisional && z.is_empty() {
                continue;
            }
            let (capa, alto) = self.zona_pintada(&z, s, pie, w, &mut d);
            let y = if pie { s.alto - s.dist_pie - alto } else { s.dist_cabecera };
            textos.meter(capa, s.margen[3], y);
        }
        d.meter(textos, 0., 0.);
        d.meter(p.detras, 0., 0.);
        // Vertical margin of the section: only for single pages, such as covers.
        let mut baja = 0.;
        if s.vertical != Vertical::Arriba && p.notas.is_empty() && p.delante.ord.is_empty() {
            let fin = p.cuerpo.textos.iter().map(|t| t.y + t.h).fold(0f32, f32::max);
            let libre = (s.alto - s.margen[2] - fin).max(0.);
            baja = if s.vertical == Vertical::Centro { libre / 2. } else { libre };
        }
        let mut numeros = Dibujado::default();
        self.line_number_marks(p.sec, p.first_line, &p.lines, &mut numeros.ord);
        d.meter(numeros, 0., baja);
        d.meter(p.cuerpo, 0., baja);
        if !p.notas.is_empty() {
            let hp = self.zona(true, &Pag { sec: p.sec, num: p.num, primera: p.primera, ..Default::default() })
                .map_or(0., |z| self.altos.get(&(Arc::as_ptr(&z) as usize, p.sec, true)).copied().unwrap_or(0.));
            let suelo = s.alto - if hp > 0. { s.margen[2].max(s.dist_pie + hp) } else { s.margen[2] };
            let x = s.margen[3];
            let mut y = suelo - p.alto_notas;
            d.ord.push(Orden::Linea { x0: x, y0: y - 5., x1: x + 144f32.min(w), y1: y - 5., grosor: 0.5, color: 0, patron: Patron::Continuo });
            for n in p.notas {
                sobre.meter(n.d, x, y);
                y += n.alto;
            }
            d.meter(sobre, 0., 0.);
        }
        d.meter(p.delante, 0., 0.);
        d.ord.shrink_to_fit();
        d.textos.shrink_to_fit();
        // One balloon per comment, in the order they appear.
        let mut vistos = std::collections::HashSet::new();
        d.globos.sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap_or(std::cmp::Ordering::Equal));
        d.globos.retain(|g| vistos.insert(g.comentario));
        Pagina { ancho: s.ancho, alto: s.alto, ordenes: d.ord, textos: d.textos, enlaces: d.enlaces, comentarios: d.comentarios, globos: d.globos, objetos: d.objetos, tablas: d.tablas }
    }

    /// Header or footer. Its floating objects are placed relative to the page, in `fondo`.
    fn zona_pintada(&mut self, z: &[Bloque], s: &Seccion, pie: bool, w: f32, fondo: &mut Dibujado) -> (Dibujado, f32) {
        let mut limpio = z.to_vec();
        let mut flot: Vec<(usize, Arc<Objeto>)> = vec![];
        for (i, b) in limpio.iter_mut().enumerate() {
            let Bloque::Parrafo(p) = b else { continue };
            p.trozos.retain(|t| match &t.cont {
                Cont::Objeto(o) if o.ancla.is_some() => {
                    flot.push((i, o.clone()));
                    false
                }
                _ => true,
            });
        }
        let mut d = Dibujado::default();
        let mut y = 0.;
        let mut inicios = vec![];
        for (i, _) in limpio.iter().enumerate() {
            inicios.push(y);
            y += self.apilar(&limpio[i..i + 1], w).iter().map(|p| p.alto).sum::<f32>();
        }
        let mut yy = 0.;
        for p in self.apilar(&limpio, w) {
            d.meter(p.d, 0., yy);
            yy += p.alto;
        }
        let base = if pie { s.alto - s.dist_pie - yy } else { s.dist_cabecera };
        for (i, o) in flot {
            let Some(a) = &o.ancla else { continue };
            let m = Marco {
                pagina: [0., 0., s.ancho, s.alto],
                margen: [s.margen[3], s.margen[0], w, s.alto - s.margen[0] - s.margen[2]],
                columna: (s.margen[3], w),
                parrafo: base + inicios[i],
            };
            let (x, y) = ubicar(&o, a, &m);
            let q = self.objeto(&o.dibujo, o.ancho, o.alto);
            fondo.meter(q, x, y);
        }
        (d, yy)
    }
}

/// Page borders, measured from the edge of the paper or from the text.
fn bordes_pagina(o: &mut Vec<Orden>, s: &Seccion, [cabecera, pie]: [bool; 2]) {
    if s.bordes.iter().all(Option::is_none) {
        return;
    }
    let e = |i: usize| s.bordes[i].map_or(0., |b| b.espacio + b.grosor / 2.);
    let (x0, y0, x1, y1) = if s.bordes_texto {
        let arriba = if cabecera { s.margen[0].min(s.dist_cabecera) } else { s.margen[0] };
        let abajo = if pie { s.margen[2].min(s.dist_pie) } else { s.margen[2] };
        (s.margen[3] - e(3), arriba - e(0), s.ancho - s.margen[1] + e(1), s.alto - abajo + e(2))
    } else {
        (e(3), e(0), s.ancho - e(1), s.alto - e(2))
    };
    // Never off the paper.
    let (x0, y0, x1, y1) = (x0.max(0.), y0.max(0.), x1.min(s.ancho), y1.min(s.alto));
    lado(o, &s.bordes[0], x0, y0, x1, y0);
    lado(o, &s.bordes[2], x0, y1, x1, y1);
    lado(o, &s.bordes[3], x0, y0, x0, y1);
    lado(o, &s.bordes[1], x1, y0, x1, y1);
}

/// The line between columns, as tall as the text of the columns after the first one.
fn lineas_columnas(o: &mut Vec<Orden>, s: &Seccion, textos: &[crate::TextoPag]) {
    let caja = |k: usize| documento::typography::column_box(&s.column_widths, s.columnas, s.entre_columnas, s.ancho - s.margen[1] - s.margen[3], k);
    // Halfway between the end of a column and the start of the next.
    let entre = |k: usize| s.margen[3] + (caja(k - 1).0 + caja(k - 1).1 + caja(k).0) / 2.;
    let segunda = entre(1);
    let (mut y0, mut y1) = (f32::MAX, f32::MIN);
    for t in textos.iter().filter(|t| t.x >= segunda) {
        y0 = y0.min(t.y);
        y1 = y1.max(t.y + t.h);
    }
    if y1 <= y0 {
        return;
    }
    for k in 1..s.columnas {
        let x = entre(k);
        o.push(Orden::Linea { x0: x, y0, x1: x, y1, grosor: 0.5, color: 0, patron: Patron::Continuo });
    }
}

/// Text stretched across its box and turned about the centre (watermarks, WordArt).
fn rotulo(o: &mut Vec<Orden>, f: &mut dibujo::Fuentes, t: &Rotulo, w: f32, h: f32) {
    if t.texto.trim().is_empty() || w <= 0. || h <= 0. {
        return;
    }
    let cara = f.buscar(&t.fuente, false, false);
    let forma = f.formar(&cara, &t.texto);
    if forma.ancho <= 0. {
        return;
    }
    let tam = (w / forma.ancho).min(h).clamp(1., 1000.);
    // No transparency in text orders: the colour is mixed with the white paper.
    let a = t.opacidad.clamp(0., 1.);
    let mezcla = |k: u32| ((((t.color >> k) & 0xFF) as f32) * a + 255. * (1. - a)).round() as u32;
    let color = (mezcla(16) << 16) | (mezcla(8) << 8) | mezcla(0);
    let (cx, cy) = (w / 2., h / 2.);
    let (dx, dy) = (-forma.ancho * tam / 2., tam * 0.35);
    let (sn, cs) = t.giro.to_radians().sin_cos();
    let (x, y) = (cx + dx * cs + dy * sn, cy - dx * sn + dy * cs);
    o.push(Orden::Texto { x, y, tam, color, forma, giro: t.giro });
}

trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> Pipe for Vec<T> {}

fn espacios(p: &Parrafo, ant: Option<&Parrafo>, sig: Option<&Bloque>) -> (f32, f32) {
    let igual = |q: &Parrafo| p.prop.contextual && q.prop.estilo == p.prop.estilo;
    let antes = if ant.is_some_and(igual) { 0. } else { p.prop.antes };
    let despues = match sig {
        Some(Bloque::Parrafo(q)) if igual(q) => 0.,
        _ => p.prop.despues,
    };
    (antes, despues)
}

/// Consecutive paragraphs with the same borders form a single box.
fn bordes_visibles(p: &Parrafo, ant: Option<&Parrafo>, sig: Option<&Bloque>) -> (bool, bool) {
    let igual = |q: &Parrafo| q.prop.bordes == p.prop.bordes && q.prop.izq == p.prop.izq;
    (!ant.is_some_and(igual), !matches!(sig, Some(Bloque::Parrafo(q)) if igual(q)))
}

#[allow(clippy::too_many_arguments)]
fn adornos(p: &Parrafo, o: &mut Vec<Orden>, x: f32, y: f32, w: f32, h: f32, arriba: bool, abajo: bool) {
    let pr = &p.prop;
    if pr.fondo.is_none() && pr.bordes.iter().all(Option::is_none) {
        return;
    }
    let e = |i: usize| pr.bordes[i].map_or(0., |b| b.espacio);
    let (x0, x1) = (x + pr.izq + pr.primera.min(0.) - e(3), x + w - pr.der + e(1));
    let (y0, y1) = (y - if arriba { e(0) } else { 0. }, y + h + if abajo { e(2) } else { 0. });
    if let Some(color) = pr.fondo {
        o.push(Orden::Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0, color });
    }
    if arriba {
        lado(o, &pr.bordes[0], x0, y0, x1, y0);
    }
    if abajo {
        lado(o, &pr.bordes[2], x0, y1, x1, y1);
    }
    lado(o, &pr.bordes[1], x1, y0, x1, y1);
    lado(o, &pr.bordes[3], x0, y0, x0, y1);
}
