//! Vista de un documento de Word: hojas separadas con desplazamiento continuo.
mod edicion;
pub mod mas;
mod papel;
pub mod ortografia;
pub use edicion::{BordeColumna, CambiosNav, ObjetoVisto};
use crate::{Caja, Tema};
use dibujo::{Lienzo, Orden, Pintor};
use maquetacion::{Pagina, TextoPag, Tras};

const HUECO: f32 = 14.;
/// Píxeles por punto al 100 %.
const PPP: f32 = 96. / 72.;

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Default)]
struct Pos {
    pag: usize,
    txt: usize,
    byte: usize,
}
/// Las presentaciones ya tienen vista propia (`interfaz::proyector`).
pub struct Laminas;
#[derive(Default)]
pub struct VistaWord {
    pub paginas: Vec<Pagina>,
    /// Inicio vertical de cada página, en puntos y sin contar los huecos.
    tope: Vec<f64>,
    ancho: f32,
    pub zoom: f32,
    x: f64,
    y: f64,
    area: Caja,
    sel: Option<(Pos, Pos)>,
    pub hallazgos: Vec<(usize, Vec<(usize, usize, usize)>)>,
    pub cual: usize,
    /// Distinguir mayúsculas y solo palabras completas.
    pub busqueda: documento::edicion::Busqueda,
    /// Zoom puesto por el usuario: no se vuelve a ajustar al ancho.
    tocado: bool,
    edita: Option<Box<edicion::Edita>>,
    /// Si es una presentación, lo que no está en las páginas.
    pub laminas: Option<Laminas>,
    /// Por qué no se puede editar.
    pub no_editable: Option<String>,
    /// Mail merge preview.
    previa: Option<Box<edicion::combinar::Previa>>,
    /// Columna de comentarios a la derecha de las páginas, en puntos.
    extra: f32,
    /// Se editan los encabezados y pies, y no el cuerpo.
    en_zona: bool,
    cuenta: mas::Cuentas,
    /// Palabras desconocidas de cada página.
    pub erratas: ortografia::Erratas,
}

impl VistaWord {
    pub fn nueva(p: Vec<Pagina>) -> Self {
        let mut v = VistaWord { zoom: 1., ..Default::default() };
        v.actualizar(p);
        v
    }
    /// Páginas de una lectura nueva del archivo.
    pub fn actualizar(&mut self, p: Vec<Pagina>) {
        (self.edita, self.no_editable, self.previa) = (None, None, None);
        self.poner_paginas(p);
    }
    fn poner_paginas(&mut self, p: Vec<Pagina>) {
        self.tope.clear();
        let mut y = 0f64;
        for g in &p {
            self.tope.push(y);
            y += g.alto as f64;
        }
        self.tope.push(y);
        self.ancho = p.iter().map(|g| g.ancho).fold(0., f32::max);
        self.paginas = p;
        self.sel = None;
        self.hallazgos.clear();
        self.medir_globos();
    }
    fn k(&self) -> f32 {
        self.zoom * PPP
    }
    pub fn poner_zoom(&mut self, z: f32) {
        let z = z.clamp(0.25, 5.);
        // Se mantiene lo que hay en el centro.
        let medio = self.area[3] as f64 / 2.;
        let i = self.pagina_en(self.y + medio);
        let dentro = (self.y + medio - self.arriba(i)) / self.k() as f64;
        self.zoom = z;
        self.tocado = true;
        self.y = self.arriba(i) + dentro * self.k() as f64 - medio;
        self.desplazar(0., 0.);
    }
    pub fn ajustar_ancho(&mut self) {
        if self.ancho > 0. {
            self.poner_zoom((self.area[2] - 2. * HUECO) / ((self.ancho + self.extra) * PPP));
            self.x = 0.;
        }
    }
    /// Borde superior de la página en píxeles lógicos desde el principio.
    fn arriba(&self, i: usize) -> f64 {
        self.tope.get(i).copied().unwrap_or(0.) * self.k() as f64 + HUECO as f64 * (i + 1) as f64
    }
    fn pagina_en(&self, y: f64) -> usize {
        let (mut a, mut b) = (0, self.paginas.len());
        while a + 1 < b {
            let m = (a + b) / 2;
            if self.arriba(m) <= y {
                a = m
            } else {
                b = m
            }
        }
        a
    }
    pub fn pagina_actual(&self) -> usize {
        self.pagina_en(self.y + self.area[3] as f64 * 0.4)
    }
    pub fn barra(&self, vertical: bool) -> (f64, f64, f64) {
        if vertical {
            (self.y, self.area[3] as f64, self.arriba(self.paginas.len()).max(self.area[3] as f64))
        } else {
            (self.x, self.area[2] as f64, (((self.ancho + self.extra) * self.k() + 2. * HUECO) as f64).max(self.area[2] as f64))
        }
    }
    pub fn ir(&mut self, vertical: bool, p: f64) {
        let (_, v, t) = self.barra(vertical);
        let p = p.clamp(0., (t - v).max(0.));
        if vertical {
            self.y = p
        } else {
            self.x = p
        }
    }
    pub fn desplazar(&mut self, dx: f64, dy: f64) {
        self.ir(false, self.x + dx);
        self.ir(true, self.y + dy);
    }
    pub fn pantalla(&mut self, d: f64) {
        self.desplazar(0., d * self.area[3] as f64 * 0.9);
    }
    pub fn ir_a_pagina(&mut self, i: usize) {
        self.ir(true, self.arriba(i.min(self.paginas.len().saturating_sub(1))) - HUECO as f64);
    }
    fn origen(&self, i: usize) -> (f32, f32) {
        let w = self.paginas[i].ancho * self.k();
        let libre = self.area[2] - ((self.ancho + self.extra) * self.k()).max(w);
        let x = self.area[0] + (libre / 2.).max(HUECO) + (self.ancho * self.k() - w) / 2. - self.x as f32;
        (x, self.area[1] + (self.arriba(i) - self.y) as f32)
    }

    pub fn pintar(&mut self, l: &mut Lienzo, p: &mut Pintor, area: Caja, e: f32, t: &Tema) {
        let nueva = self.area[2] != area[2];
        self.area = area;
        if nueva && !self.tocado && self.ancho * PPP + 2. * HUECO > area[2] {
            // Ventana estrecha: se ajusta al ancho.
            self.ajustar_ancho();
            self.tocado = false;
        }
        self.desplazar(0., 0.);
        let [ax, ay, aw, ah] = area;
        l.meter_recorte(ax * e, ay * e, aw * e, ah * e);
        l.rect(ax * e, ay * e, aw * e, ah * e, t.mesa);
        let k = self.k();
        let mut i = self.pagina_en(self.y);
        let cursor = self.cursor();
        while i < self.paginas.len() {
            let (x, y) = self.origen(i);
            if y > ay + ah {
                break;
            }
            let g = &self.paginas[i];
            let (w, h) = (g.ancho * k, g.alto * k);
            let (dx, dy) = ((x * e).round(), (y * e).round());
            l.rect(dx - 1., dy - 1., w * e + 2., h * e + 2., t.borde_hoja);
            l.rect(dx, dy, w * e, h * e, 0xFFFFFF);
            l.meter_recorte(dx, dy, w * e, h * e);
            p.pintar(l, &g.ordenes, k * e, dx, dy);
            let mut velos: Vec<Orden> = g.comentarios.iter().map(|c| Orden::Velo { x: c.caja[0], y: c.caja[1], w: c.caja[2], h: c.caja[3], color: 0xFFC400, alfa: 0.25 }).collect();
            ortografia::pintar(&mut self.erratas, i, g, self.sel.filter(|s| s.0 == s.1 && self.edita.is_some()).map(|s| s.1), k, &mut velos);
            let mut marca = |t: &TextoPag, a: usize, b: usize, color, alfa| {
                let (xa, xb) = (edicion::x_de(t, a), edicion::x_de(t, b));
                velos.push(Orden::Velo { x: t.x + xa, y: t.y, w: (xb - xa).max(0.), h: t.h, color, alfa });
            };
            let n = self.hallazgos.partition_point(|h| h.0 < i);
            for (j, (_, v)) in self.hallazgos[n..].iter().enumerate().take_while(|(_, h)| h.0 == i) {
                for (q, a, b) in v {
                    marca(&g.textos[*q], *a, *b, if n + j == self.cual { 0xFF8C00 } else { 0xFFE000 }, 0.45);
                }
            }
            if let Some((a, b)) = self.orden_sel() {
                if a.pag <= i && b.pag >= i {
                    let q0 = if a.pag == i { a.txt } else { 0 };
                    let q1 = if b.pag == i { b.txt + 1 } else { g.textos.len() };
                    for q in q0..q1.min(g.textos.len()) {
                        let t2 = &g.textos[q];
                        let ini = if a.pag == i && q == a.txt { a.byte } else { 0 };
                        let fin = if b.pag == i && q == b.txt { b.byte } else { usize::MAX };
                        marca(t2, ini, fin, t.acento, 0.3);
                    }
                }
            }
            if let Some((_, c)) = cursor.filter(|c| c.0 == i) {
                let g = (1.5 / k).max(1. / (k * e));
                velos.push(Orden::Rect { x: c[0] - g / 2., y: c[1], w: g, h: c[3], color: 0x1F2328 });
            }
            p.pintar(l, &velos, k * e, dx, dy);
            l.sacar_recorte();
            i += 1;
        }
        l.sacar_recorte();
    }

    // ---------- Selección ----------

    fn orden_sel(&self) -> Option<(Pos, Pos)> {
        self.sel.map(|(a, b)| if a <= b { (a, b) } else { (b, a) }).filter(|(a, b)| a != b)
    }
    fn en_pagina(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        if self.paginas.is_empty() {
            return None;
        }
        let i = self.pagina_en(self.y + (y - self.area[1]) as f64);
        let (ox, oy) = self.origen(i);
        Some((i, (x - ox) / self.k(), (y - oy) / self.k()))
    }
    fn byte_en(&self, t: &TextoPag, x: f32) -> usize {
        if t.sale.fijo {
            return (x > t.x + t.w / 2.) as usize * t.forma.texto.len().max(1);
        }
        if x >= t.x + t.w { t.forma.texto.len() } else { t.forma.byte_en((x - t.x) / t.tam.max(0.1)) }
    }
    fn posicion(&self, x: f32, y: f32) -> Option<Pos> {
        self.posicion_con(x, y, false)
    }
    fn posicion_editable(&self, x: f32, y: f32) -> Option<Pos> {
        self.posicion_con(x, y, true)
    }
    fn posicion_con(&self, x: f32, y: f32, editable: bool) -> Option<Pos> {
        let (pag, x, y) = self.en_pagina(x, y)?;
        let lejos = |p: f32, a: f32, t: f32| if p < a { a - p } else { (p - a - t).max(0.) };
        let (txt, t) = self.paginas[pag]
            .textos
            .iter()
            .enumerate()
            .filter(|t| (!editable || t.1.sale.p != 0) && self.admite(t.1.sale.p))
            .min_by(|(_, a), (_, b)| {
                let d = |t: &TextoPag| lejos(y, t.y, t.h) * 100. + lejos(x, t.x, t.w);
                d(a).total_cmp(&d(b))
            })?;
        Some(Pos { pag, txt, byte: self.byte_en(t, x) })
    }
    pub fn pulsar(&mut self, x: f32, y: f32, ampliar: bool, veces: u32) {
        self.salir_previa();
        self.tocar_zona(x, y, veces);
        let Some(p) = self.posicion(x, y) else { return };
        self.cursor_movido();
        self.sel = Some(match (ampliar, self.sel) {
            (true, Some((a, _))) => (a, p),
            _ => (p, p),
        });
        if veces >= 2 {
            self.ensanchar(p, veces >= 3);
        }
    }
    /// Selecciona la palabra o el párrafo.
    fn ensanchar(&mut self, p: Pos, parrafo: bool) {
        let v = &self.paginas[p.pag].textos;
        let (mut a, mut b) = (p.txt, p.txt);
        let es = |t: &TextoPag| t.forma.texto.chars().all(|c| c.is_whitespace());
        if parrafo {
            while a > 0 && v[a - 1].tras != Tras::Parrafo {
                a -= 1;
            }
            while b + 1 < v.len() && v[b].tras != Tras::Parrafo {
                b += 1;
            }
        } else {
            while a > 0 && v[a - 1].tras == Tras::Nada && !es(&v[a - 1]) && !es(&v[a]) {
                a -= 1;
            }
            while b + 1 < v.len() && v[b].tras == Tras::Nada && !es(&v[b + 1]) && !es(&v[b]) {
                b += 1;
            }
        }
        self.sel = Some((Pos { txt: a, byte: 0, ..p }, Pos { txt: b, byte: v[b].forma.texto.len(), ..p }));
    }
    pub fn arrastrar(&mut self, x: f32, y: f32) {
        let a = self.area;
        if y < a[1] {
            self.desplazar(0., (y - a[1]) as f64 * 0.6);
        } else if y > a[1] + a[3] {
            self.desplazar(0., (y - a[1] - a[3]) as f64 * 0.6);
        }
        if let (Some(p), Some(s)) = (self.posicion(x, y), &mut self.sel) {
            s.1 = p;
        }
    }
    pub fn con_cursor(&self) -> bool {
        self.sel.is_some()
    }
    /// Si el punto cae en lo que ya está elegido.
    pub fn en_seleccion(&self, x: f32, y: f32) -> bool {
        self.orden_sel().zip(self.posicion(x, y)).is_some_and(|((a, b), p)| a <= p && p <= b)
    }
    pub fn hay_seleccion(&self) -> bool {
        self.orden_sel().is_some()
    }
    pub fn todo(&mut self) {
        let Some((pag, t)) = self.paginas.iter().enumerate().rev().find_map(|(i, p)| p.textos.last().map(|t| (i, t))) else { return };
        let fin = Pos { pag, txt: self.paginas[pag].textos.len() - 1, byte: t.forma.texto.len() };
        self.sel = Some((Pos::default(), fin));
    }
    pub fn copiar(&self) -> String {
        let Some((a, b)) = self.orden_sel() else { return String::new() };
        let mut s = String::new();
        for i in a.pag..=b.pag {
            for (q, t) in self.paginas[i].textos.iter().enumerate() {
                let (ini, fin) = ((a.pag == i && q <= a.txt).then_some(a), (b.pag == i && q >= b.txt).then_some(b));
                if ini.is_some_and(|a| q < a.txt) || fin.is_some_and(|b| q > b.txt) {
                    continue;
                }
                let x = &t.forma.texto;
                let (d, h) = (ini.map_or(0, |a| a.byte), fin.map_or(x.len(), |b| b.byte));
                s += x.get(d..h.max(d)).unwrap_or("");
                if fin.is_none() {
                    match t.tras {
                        Tras::Nada => {}
                        Tras::Tab => s.push('\t'),
                        Tras::Linea | Tras::Parrafo => s.push('\n'),
                    }
                }
            }
        }
        s
    }
    pub fn comentario_en(&self, x: f32, y: f32) -> Option<String> {
        let (i, x, y) = self.en_pagina(x, y)?;
        self.paginas[i].comentarios.iter().find(|e| crate::dentro(e.caja, x, y)).map(|e| e.destino.to_string())
    }
    pub fn enlace_en(&self, x: f32, y: f32) -> Option<String> {
        let (i, x, y) = self.en_pagina(x, y)?;
        self.paginas[i].enlaces.iter().find(|e| crate::dentro(e.caja, x, y)).map(|e| e.destino.to_string())
    }
    pub fn sobre_texto(&self, x: f32, y: f32) -> bool {
        self.en_pagina(x, y).is_some_and(|(i, x, y)| self.paginas[i].textos.iter().any(|t| crate::dentro([t.x, t.y, t.w, t.h], x, y)))
    }

    // ---------- Búsqueda ----------

    pub fn buscar(&mut self, que: &str) {
        self.hallar(que);
        let aqui = self.pagina_en(self.y);
        self.cual = self.hallazgos.iter().position(|h| h.0 >= aqui).unwrap_or(0);
        self.mostrar();
    }
    /// Busca otra vez tras un cambio, sin mover la vista.
    pub fn rebuscar(&mut self, que: &str) {
        let antes = self.cual;
        self.hallar(que);
        self.cual = antes.min(self.hallazgos.len().saturating_sub(1));
    }
    fn hallar(&mut self, que: &str) {
        self.hallazgos.clear();
        self.cual = 0;
        let o = self.busqueda;
        let baja = |c: char| -> Vec<char> { if o.mayusculas { vec![c] } else { c.to_lowercase().collect() } };
        let aguja: Vec<char> = que.chars().flat_map(baja).collect();
        if aguja.is_empty() {
            return;
        }
        let suelta = |v: &[(char, usize, usize, usize)], k: usize, n: usize| {
            let borde = |c: Option<&(char, usize, usize, usize)>| c.is_none_or(|c| !documento::edicion::de_palabra(c.0));
            !o.palabra || borde(k.checked_sub(1).and_then(|k| v.get(k))) && borde(v.get(k + n))
        };
        for (i, p) in self.paginas.iter().enumerate() {
            // Cada carácter en minúscula con el sitio del que procede.
            let mut v: Vec<(char, usize, usize, usize)> = vec![];
            for (q, t) in p.textos.iter().enumerate() {
                for (b, c) in t.forma.texto.char_indices() {
                    let c = if c == '\u{a0}' { ' ' } else { c };
                    v.extend(baja(c).into_iter().map(|m| (m, q, b, b + c.len_utf8())));
                }
                if t.tras != Tras::Nada {
                    v.push(('\n', q, usize::MAX, 0));
                }
            }
            let mut k = 0;
            while k + aguja.len() <= v.len() && self.hallazgos.len() < 100_000 {
                if !aguja.iter().zip(&v[k..]).all(|(a, b)| *a == b.0) || !suelta(&v, k, aguja.len()) {
                    k += 1;
                    continue;
                }
                let mut r: Vec<(usize, usize, usize)> = vec![];
                for (_, q, a, b) in &v[k..k + aguja.len()] {
                    match r.last_mut() {
                        Some(u) if u.0 == *q => u.2 = u.2.max(*b),
                        _ => r.push((*q, *a, *b)),
                    }
                }
                self.hallazgos.push((i, r));
                k += aguja.len();
            }
        }
    }
    pub fn siguiente(&mut self, d: i32) {
        let n = self.hallazgos.len() as i32;
        if n > 0 {
            self.cual = (self.cual as i32 + d).rem_euclid(n) as usize;
            self.mostrar();
        }
    }
    fn mostrar(&mut self) {
        let Some((i, v)) = self.hallazgos.get(self.cual) else { return };
        let Some(t) = v.first().and_then(|q| self.paginas[*i].textos.get(q.0)) else { return };
        let y = self.arriba(*i) + (t.y * self.k()) as f64;
        let alto = self.area[3] as f64;
        if y < self.y + 20. || y + (t.h * self.k()) as f64 > self.y + alto - 20. {
            self.ir(true, y - alto / 3.);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::Arc;
    fn vista() -> VistaWord {
        let mut f = dibujo::Fuentes::default();
        let c = f.buscar("Carlito", false, false);
        let mut p = Pagina { ancho: 200., alto: 100., ..Default::default() };
        for (i, (s, tras)) in [("Hola", Tras::Nada), (" ", Tras::Nada), ("MUN", Tras::Nada), ("do", Tras::Parrafo), ("fin", Tras::Parrafo)].iter().enumerate() {
            let forma = f.formar(&c, s);
            p.textos.push(TextoPag { x: 20. * i as f32, y: 10., w: forma.ancho * 10., h: 12., tam: 10., forma: Arc::clone(&forma), tras: *tras, sale: Default::default() });
        }
        let mut v = VistaWord::nueva(vec![p.clone(), p]);
        v.area = [0., 0., 600., 400.];
        v
    }
    #[test]
    fn busca_entre_trozos_y_copia() {
        let mut v = vista();
        v.buscar("la mundo");
        assert_eq!(v.hallazgos.len(), 2);
        assert_eq!(v.hallazgos[0].1, [(0, 2, 4), (1, 0, 1), (2, 0, 3), (3, 0, 2)]);
        v.buscar("dofin");
        assert!(v.hallazgos.is_empty());
        v.todo();
        assert_eq!(v.copiar(), "Hola MUNdo\nfin\nHola MUNdo\nfin");
        v.ensanchar(Pos { pag: 0, txt: 3, byte: 1 }, false);
        assert_eq!(v.copiar(), "MUNdo");
        v.ensanchar(Pos { pag: 1, txt: 1, byte: 0 }, true);
        assert_eq!(v.copiar(), "Hola MUNdo");
    }
}
