//! Cursor, movimientos y cambios sobre el documento abierto.
use super::*;
use crate::interfaz::{Aspecto, Tecla};
use dibujo::Fuentes;
use documento::edicion::{Cambio, Editor, FormatoC, Recorte, Seleccion, Sitio};
use documento::{Alin, Cont, PropC};
mod maqueta;
pub use maqueta::{BordeColumna, CambiosNav, ObjetoVisto};
pub(super) mod combinar;

mod ecuacion;

/// Lo necesario para editar. Existe desde que se pone el cursor.
pub(super) struct Edita {
    pub(super) ed: Editor,
    estilos: Vec<(String, String)>,
    /// Formato elegido para lo próximo que se escriba.
    pendiente: Vec<FormatoC>,
    /// Columna que se mantiene al subir y bajar.
    columna: Option<f32>,
    hitos: maquetacion::Hitos,
    /// Layout in another thread and changes for the navigator.
    fondo: maqueta::Fondo,
}

/// Distancia del principio del texto a un byte.
pub(super) fn x_de(t: &TextoPag, b: usize) -> f32 {
    if b == 0 {
        0.
    } else if b >= t.forma.texto.len() {
        t.w.max(t.forma.ancho * t.tam)
    } else {
        t.forma.x_de(b) * t.tam
    }
}

impl VistaWord {
    /// Se puede editar. Las páginas son las mismas, y ahora cada texto sabe de dónde sale.
    pub fn poner_editor(&mut self, mut ed: Editor, f: &mut Fuentes) {
        let (p, hitos) = maquetacion::maquetar_editable(&ed.doc, f);
        ed.tomar_cambio();
        let iguales = p.len() == self.paginas.len() && p.iter().zip(&self.paginas).all(|(a, b)| a.textos.len() == b.textos.len());
        let sel = self.sel.filter(|_| iguales);
        let hallazgos = std::mem::take(&mut self.hallazgos);
        self.poner_paginas(p);
        if iguales {
            self.hallazgos = hallazgos;
        }
        let estilos = ed.estilos();
        self.sel = sel;
        self.edita = Some(Box::new(Edita { ed, estilos, pendiente: vec![], columna: None, hitos, fondo: Default::default() }));
    }
    pub fn con_editor(&self) -> bool {
        self.edita.is_some()
    }
    /// The document being edited, whose paragraphs carry ids.
    pub fn documento(&self) -> Option<&documento::Documento> {
        self.edita.as_ref().map(|e| &e.ed.doc)
    }
    pub fn cambiado(&self) -> bool {
        self.edita.as_ref().is_some_and(|e| e.ed.cambiado())
    }
    pub fn marcar_guardado(&mut self) {
        if let Some(e) = &mut self.edita {
            e.ed.marcar_guardado()
        }
    }
    /// Estado del documento, para saber si ha cambiado desde la última copia.
    pub fn version(&self) -> Option<u64> {
        self.edita.as_ref().map(|e| e.ed.version())
    }
    pub fn sin_guardar(&mut self) {
        if let Some(e) = &mut self.edita {
            e.ed.sin_guardar()
        }
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, String> {
        self.edita.as_mut().ok_or("sin cambios")?.ed.bytes()
    }
    pub fn estilos(&self) -> Vec<String> {
        self.edita.iter().flat_map(|e| &e.estilos).map(|e| e.1.clone()).collect()
    }
    pub fn estilo(&self, i: usize) -> Option<String> {
        Some(self.edita.as_ref()?.estilos.get(i)?.0.clone())
    }
    pub fn al_principio(&mut self) {
        if let Some(s) = self.edita.as_ref().map(|e| e.ed.inicio()) {
            self.poner_sel((s, s));
        }
    }

    // ---------- Entre lo que se ve y el documento ----------

    /// Sitio del documento de un punto de la página. En lo que no se edita no hay.
    pub(super) fn sitio(&self, p: Pos) -> Option<Sitio> {
        let v = &self.paginas.get(p.pag)?.textos;
        let t = v.get(p.txt)?;
        if t.sale.p != 0 {
            return Some(Sitio { p: t.sale.p, i: t.sitio(p.byte) });
        }
        // La marca de una lista vale por el principio de su texto.
        v[p.txt..].iter().take_while(|x| (x.y - t.y).abs() < 1.).find(|x| x.sale.p != 0).map(|x| Sitio { p: x.sale.p, i: x.sale.ini })
    }
    /// El texto editable más cercano hacia delante o hacia atrás.
    fn sitio_cerca(&self, p: Pos, atras: bool) -> Option<Sitio> {
        if let Some(s) = self.sitio(p) {
            return Some(s);
        }
        let mut v = self.paginas.iter().enumerate().flat_map(|(i, g)| g.textos.iter().enumerate().map(move |(q, t)| ((i, q), t))).filter(|x| x.1.sale.p != 0);
        if atras {
            v.take_while(|x| x.0 <= (p.pag, p.txt)).last().map(|x| Sitio { p: x.1.sale.p, i: x.1.hasta() })
        } else {
            v.find(|x| x.0 >= (p.pag, p.txt)).map(|x| Sitio { p: x.1.sale.p, i: x.1.sale.ini })
        }
    }
    fn posicion_de(&self, s: Sitio) -> Option<Pos> {
        let mut mejor: Option<(u32, Pos)> = None;
        // Un encabezado sale en muchas páginas: se busca primero en la del cursor.
        let n = self.paginas.len();
        let desde = match &self.edita {
            Some(e) if e.ed.en_zona(s.p) => self.sel.map_or(0, |x| x.1.pag.min(n.saturating_sub(1))),
            _ => 0,
        };
        for pag in (desde..n).chain(0..desde) {
            let g = &self.paginas[pag];
            for (txt, t) in g.textos.iter().enumerate().filter(|x| x.1.sale.p == s.p) {
                let (a, b) = (t.sale.ini, t.hasta());
                let byte = |i: u32| if t.sale.fijo { (i > a) as usize } else { (i - a) as usize };
                if a <= s.i && (s.i < b || a == b && a == s.i) {
                    return Some(Pos { pag, txt, byte: byte(s.i) });
                }
                // Si no, el final de lo último que haya antes.
                if b <= s.i && mejor.is_none_or(|m| m.0 <= b) {
                    mejor = Some((b, Pos { pag, txt, byte: byte(b) }));
                }
                if mejor.is_none() {
                    mejor = Some((0, Pos { pag, txt, byte: 0 }));
                }
            }
        }
        mejor.map(|m| m.1)
    }
    pub(super) fn seleccion(&self) -> Result<Seleccion, String> {
        const M: &str = "Pon el cursor en el texto del documento";
        let (a, b) = self.sel.ok_or(M)?;
        if a == b {
            let s = self.sitio(a).ok_or(M)?;
            return Ok((s, s));
        }
        let (x, y) = (self.sitio_cerca(a, a > b).ok_or(M)?, self.sitio_cerca(b, b > a).ok_or(M)?);
        Ok((x, y))
    }
    pub(super) fn poner_sel(&mut self, s: Seleccion) {
        self.sel = self.posicion_de(s.0).zip(self.posicion_de(s.1));
        self.ver_cursor();
    }
    /// Caja del cursor en la página.
    pub(super) fn cursor(&self) -> Option<(usize, Caja)> {
        let (a, b) = self.sel?;
        let t = self.paginas.get(b.pag)?.textos.get(b.txt)?;
        (a == b && self.edita.is_some() && self.sitio(b).is_some()).then(|| (b.pag, [t.x + x_de(t, b.byte), t.y, 0., t.h]))
    }
    /// Desplaza lo justo para que se vea el cursor.
    pub(super) fn ver_cursor(&mut self) {
        let Some((_, b)) = self.sel.filter(|_| self.area[3] > 0.) else { return };
        let Some(t) = self.paginas.get(b.pag).and_then(|g| g.textos.get(b.txt)) else { return };
        let k = self.k();
        let (y, h) = (self.arriba(b.pag) + (t.y * k) as f64, (t.h * k) as f64);
        let x = self.origen(b.pag).0 + (t.x + x_de(t, b.byte)) * k;
        let alto = self.area[3] as f64;
        if y < self.y + 8. {
            self.ir(true, y - 30.);
        } else if y + h > self.y + alto - 8. {
            self.ir(true, y + h - alto + 30.);
        }
        let [ax, _, aw, _] = self.area;
        if x < ax + 8. {
            self.desplazar((x - ax - 40.) as f64, 0.);
        } else if x > ax + aw - 8. {
            self.desplazar((x - ax - aw + 40.) as f64, 0.);
        }
    }

    // ---------- Cambios ----------

    /// Hace un cambio y vuelve a componer las páginas.
    pub fn editar(&mut self, f: &mut Fuentes, op: impl FnOnce(&mut Editor, Seleccion) -> Result<Seleccion, String>) -> Result<(), String> {
        let s = self.seleccion()?;
        let e = self.edita.as_mut().ok_or("sin editor")?;
        (e.columna, e.pendiente) = (None, vec![]);
        let r = op(&mut e.ed, s)?;
        self.rehacer(f, r);
        Ok(())
    }
    pub(super) fn rehacer(&mut self, f: &mut Fuentes, s: Seleccion) {
        let Some(e) = &mut self.edita else { return };
        let mut p = std::mem::take(&mut self.paginas);
        let c = e.ed.tomar_cambio();
        e.fondo.cambio(c);
        self.cuenta.cambio(c, &e.ed.doc);
        let hecho = match c {
            Cambio::Nada => true,
            Cambio::Parrafo(i, b) => maquetacion::retocar(&e.ed.doc, f, i, b, &mut p, &mut e.hitos),
            Cambio::Partido(i, b) => maquetacion::retocar_partido(&e.ed.doc, f, i, b, &mut p, &mut e.hitos),
            Cambio::Comentarios => {
                maquetacion::refrescar_globos(&e.ed.doc, &mut p);
                true
            }
            Cambio::Todo => false,
        };
        if !hecho {
            (p, e.hitos) = maquetacion::maquetar_editable(&e.ed.doc, f);
        }
        self.poner_paginas(p);
        self.poner_sel(s);
    }
    pub fn escribir(&mut self, f: &mut Fuentes, s: &str) -> Result<(), String> {
        let v = self.edita.as_mut().map(|e| std::mem::take(&mut e.pendiente)).unwrap_or_default();
        self.editar(f, |e, sel| e.escribir(sel, s, &v))
    }
    /// Da formato a lo elegido, o a lo que se escriba a continuación.
    pub fn formatear(&mut self, f: &mut Fuentes, v: FormatoC) -> Result<(), String> {
        let s = self.seleccion()?;
        if s.0 != s.1 {
            return self.editar(f, |e, s| e.formatear(s, &[v]));
        }
        let Some(e) = &mut self.edita else { return Ok(()) };
        if e.ed.largo(s.0.p) == 0 {
            return self.editar(f, |e, s| e.formatear(s, &[v]));
        }
        e.pendiente.retain(|x| std::mem::discriminant(x) != std::mem::discriminant(&v));
        e.pendiente.push(v);
        Ok(())
    }
    pub fn deshacer(&mut self, f: &mut Fuentes, rehacer: bool) -> bool {
        let Some(s) = self.edita.as_mut().and_then(|e| e.ed.deshacer(rehacer)) else { return false };
        self.rehacer(f, s);
        true
    }
    pub fn renovar_estilos(&mut self) {
        if let Some(e) = &mut self.edita {
            e.estilos = e.ed.estilos();
        }
    }
    pub fn recortar(&self) -> Option<Recorte> {
        self.edita.as_ref()?.ed.copiar(self.seleccion().ok()?)
    }
    /// Reemplaza el hallazgo actual o todos. Devuelve cuántos.
    pub fn reemplazar(&mut self, f: &mut Fuentes, de: &str, a: &str, todo: bool) -> Result<usize, String> {
        let solo = if todo {
            None
        } else {
            let Some((i, v)) = self.hallazgos.get(self.cual) else { return Ok(0) };
            let q = v.first().ok_or("sin resultados")?;
            Some(self.sitio(Pos { pag: *i, txt: q.0, byte: q.1 }).ok_or("los encabezados, pies y notas no se editan aquí")?)
        };
        let e = self.edita.as_mut().ok_or("sin editor")?;
        e.ed.busqueda = self.busqueda;
        let s = solo.unwrap_or(e.ed.inicio());
        let (n, s) = e.ed.reemplazar(de, a, solo, (s, s))?;
        let (x, y, sel) = (self.x, self.y, self.sel);
        self.rehacer(f, s);
        if todo {
            self.sel = sel.filter(|s| s.0 == s.1).and_then(|_| None);
        }
        self.ir(false, x);
        self.ir(true, y);
        Ok(n)
    }
    /// Resultados que empiezan en el cursor o después, para seguir reemplazando.
    pub fn siguiente_al_cursor(&mut self) {
        let Some((_, p)) = self.sel else { return };
        self.cual = self.hallazgos.iter().position(|h| h.1.first().is_some_and(|q| (h.0, q.0, q.1) >= (p.pag, p.txt, p.byte))).unwrap_or(0);
        self.siguiente(0);
    }
    pub fn en_tabla(&self) -> bool {
        let Ok(s) = self.seleccion() else { return false };
        self.edita.as_ref().is_some_and(|e| e.ed.en_tabla(s.1.p))
    }
    pub fn en_lista(&self) -> bool {
        self.prop(|p, _| p.prop.num.is_some() && p.marca.is_some()).unwrap_or(false)
    }
    /// En el principio de un párrafo, sin nada elegido.
    pub fn al_inicio(&self) -> bool {
        self.seleccion().is_ok_and(|s| s.0 == s.1 && s.0.i == 0)
    }

    // ---------- Formato de lo elegido ----------

    pub(crate) fn zona(&self, pie: bool) -> Option<(String, bool, bool)> {
        let e = self.edita.as_ref()?;
        Some(e.ed.zona(self.seleccion().ok()?.1.p, pie))
    }
    /// Sección en la que está el cursor.
    pub(crate) fn seccion(&self) -> Option<&documento::Seccion> {
        let e = self.edita.as_ref()?;
        let p = self.seleccion().ok()?.1.p;
        e.ed.doc.secciones.get(e.ed.seccion_de(p))
    }
    fn prop<T>(&self, f: impl FnOnce(&documento::Parrafo, &PropC) -> T) -> Option<T> {
        let e = self.edita.as_ref()?;
        let (a, b) = e.ed.ordenada(self.seleccion().ok()?);
        let p = e.ed.parrafo(a.p)?;
        // Con algo elegido manda su principio; si no, la letra de la izquierda.
        let i = if a != b { a.i + 1 } else { a.i.max(1) };
        let mut q = 0;
        let mut c = None;
        for t in &p.trozos {
            q += t.cont.largo() as u32;
            if matches!(t.cont, Cont::Texto(_)) {
                c = Some(&t.prop);
            }
            if q >= i {
                break;
            }
        }
        Some(f(p, c.unwrap_or(&p.fin)))
    }
    pub(crate) fn aspecto(&self) -> Aspecto {
        let mut a = self
            .prop(|p, c| Aspecto {
                fuente: c.fuente.to_string(),
                tam: c.tam,
                negrita: c.negrita,
                cursiva: c.cursiva,
                subrayado: c.subrayado.is_some(),
                tachado: c.tachado,
                color: c.color,
                relleno: c.fondo,
                alin: match p.prop.alin {
                    Alin::Izquierda => 0,
                    Alin::Centro => 1,
                    Alin::Derecha => 2,
                    Alin::Justificado => 3,
                },
                lista: p.marca.as_ref().filter(|_| p.prop.num.is_some()).map_or(0, |m| if m.texto.chars().any(char::is_alphanumeric) { 2 } else { 1 }),
                parrafo: Some(p.prop.estilo.clone()),
                ..Default::default()
            })
            .unwrap_or_default();
        a.parrafo.get_or_insert_default();
        if let Some(e) = &self.edita {
            a.puede = e.ed.puede();
            let k = a.parrafo.take().unwrap_or_default();
            let nombre = e.estilos.iter().find(|x| x.0 == k).map(|x| x.1.clone());
            a.parrafo = Some(nombre.unwrap_or(if k.is_empty() { "Normal".into() } else { k }));
            for f in &e.pendiente {
                match f {
                    FormatoC::Negrita(b) => a.negrita = *b,
                    FormatoC::Cursiva(b) => a.cursiva = *b,
                    FormatoC::Subrayado(b) => a.subrayado = *b,
                    FormatoC::Tachado(b) => a.tachado = *b,
                    FormatoC::Tam(t) => a.tam = *t,
                    FormatoC::Fuente(s) => a.fuente = s.clone(),
                    FormatoC::Color(c) => a.color = *c,
                    FormatoC::Fondo(c) => a.relleno = *c,
                    FormatoC::Limpiar => {}
                }
            }
        }
        a
    }

    // ---------- Movimientos ----------

    /// Textos editables de la misma línea que una posición.
    fn linea(&self, p: Pos) -> Vec<usize> {
        let v = &self.paginas[p.pag].textos;
        let t = &v[p.txt];
        let m = t.y + t.h / 2.;
        (0..v.len()).filter(|i| v[*i].sale.p == t.sale.p && t.sale.p != 0 && (v[*i].y + v[*i].h / 2. - m).abs() < t.h.min(v[*i].h) / 2.).collect()
    }
    /// Posición más cercana a una columna, en la línea de encima o de debajo.
    fn vertical(&self, p: Pos, x: f32, d: i32) -> Option<Pos> {
        let t = self.paginas.get(p.pag)?.textos.get(p.txt)?;
        let m = t.y + t.h / 2.;
        let mejor = |pag: usize, desde: Option<f32>, mismo: Option<u32>| {
            let v = &self.paginas[pag].textos;
            let c = || v.iter().enumerate().filter(|(_, o)| o.sale.p != 0 && mismo.is_none_or(|q| q == o.sale.p)).map(|(i, o)| (i, o, (o.y + o.h / 2.) * d as f32)).filter(|o| desde.is_none_or(|m| o.2 > m * d as f32 + t.h.min(o.1.h) / 2.));
            let cerca = c().map(|o| o.2).min_by(f32::total_cmp)?;
            let lejos = |o: &TextoPag| if x < o.x { o.x - x } else { (x - o.x - o.w).max(0.) };
            c().filter(|o| o.2 < cerca + 2.).min_by(|a, b| lejos(a.1).total_cmp(&lejos(b.1))).map(|o| o.0)
        };
        let (pag, txt) = mejor(p.pag, Some(m), Some(t.sale.p))
            .or_else(|| mejor(p.pag, Some(m), None))
            .map(|i| (p.pag, i))
            .or_else(|| {
                let mut g = p.pag as i32 + d;
                while let Some(q) = usize::try_from(g).ok().filter(|q| *q < self.paginas.len()) {
                    if let Some(i) = mejor(q, None, None) {
                        return Some((q, i));
                    }
                    g += d;
                }
                None
            })?;
        Some(Pos { pag, txt, byte: self.byte_en(&self.paginas[pag].textos[txt], x) })
    }
    /// Mueve el cursor. Devuelve si la tecla era de movimiento.
    pub fn mover_cursor(&mut self, k: Tecla, ampliar: bool, ctrl: bool) -> bool {
        let Ok(sel) = self.seleccion() else { return false };
        let Some((a, b)) = self.sel else { return false };
        let Some(e) = &self.edita else { return false };
        let col = e.columna;
        let cae = |s: Sitio, d: i32| -> Sitio {
            let t = e.ed.logico(s.p);
            if d < 0 && s.i == 0 {
                return e.ed.vecino(s.p, -1).map_or(s, |p| Sitio { p, i: e.ed.largo(p) });
            }
            if d > 0 && s.i as usize >= t.len() {
                return e.ed.vecino(s.p, 1).map_or(s, |p| Sitio { p, i: 0 });
            }
            Sitio { p: s.p, i: documento::edicion::saltar(&t, s.i as usize, d, ctrl) as u32 }
        };
        let mut nueva_col = None;
        let pos = match k {
            Tecla::Izq | Tecla::Der => {
                let d = if k == Tecla::Izq { -1 } else { 1 };
                // Con algo elegido, se va a su borde.
                let s = if sel.0 != sel.1 && !ampliar {
                    let o = e.ed.ordenada(sel);
                    if d < 0 { o.0 } else { o.1 }
                } else {
                    cae(sel.1, d)
                };
                self.posicion_de(s)
            }
            Tecla::Arr | Tecla::Aba if ctrl => {
                let d = if k == Tecla::Arr { -1 } else { 1 };
                let s = if d < 0 && sel.1.i > 0 { Sitio { i: 0, ..sel.1 } } else { e.ed.vecino(sel.1.p, d).map_or(sel.1, |p| Sitio { p, i: 0 }) };
                self.posicion_de(s)
            }
            Tecla::Arr | Tecla::Aba | Tecla::RePag | Tecla::AvPag => {
                let t = &self.paginas[b.pag].textos[b.txt];
                let x = col.unwrap_or(t.x + x_de(t, b.byte));
                nueva_col = Some(x);
                let d = if matches!(k, Tecla::Arr | Tecla::RePag) { -1 } else { 1 };
                if matches!(k, Tecla::RePag | Tecla::AvPag) {
                    let (_, oy) = self.origen(b.pag);
                    let (ox, _) = self.origen(b.pag);
                    let y = oy + (t.y + t.h / 2.) * self.k() + d as f32 * self.area[3] * 0.9;
                    self.posicion_editable(ox + x * self.k(), y)
                } else {
                    self.vertical(b, x, d)
                }
                .or(Some(b))
            }
            Tecla::Inicio | Tecla::Fin if ctrl => {
                let s = if k == Tecla::Inicio { e.ed.inicio() } else { e.ed.final_() };
                self.posicion_de(s)
            }
            Tecla::Inicio => self.linea(b).first().map(|i| Pos { txt: *i, byte: 0, ..b }),
            Tecla::Fin => {
                let v = &self.paginas[b.pag].textos;
                let l = self.linea(b);
                // Sin el espacio ni el salto con el que acaba la línea.
                let util = l.iter().rev().find(|i| !(v[**i].forma.texto.chars().all(char::is_whitespace) && v[**i].tras != Tras::Tab));
                let ultimo = l.last().copied();
                let fin_parrafo = ultimo.is_some_and(|i| v[i].tras == Tras::Parrafo && !(v[i].sale.fijo && v[i].forma.texto.is_empty()));
                (if fin_parrafo { ultimo } else { util.copied().or(ultimo.filter(|i| !v[*i].sale.fijo)).or(Some(b.txt)) }).map(|i| Pos { txt: i, byte: if v[i].sale.fijo { 1 } else { v[i].forma.texto.len() }, ..b })
            }
            _ => return false,
        };
        let Some(p) = pos else { return true };
        self.sel = Some((if ampliar { a } else { p }, p));
        if let Some(e) = &mut self.edita {
            (e.columna, e.pendiente) = (nueva_col, vec![]);
            e.ed.cerrar_grupo();
        }
        self.ver_cursor();
        true
    }
    /// Olvida lo que dependía de dónde estaba el cursor.
    pub(super) fn cursor_movido(&mut self) {
        if let Some(e) = &mut self.edita {
            (e.columna, e.pendiente) = (None, vec![]);
            e.ed.cerrar_grupo();
        }
    }
}
