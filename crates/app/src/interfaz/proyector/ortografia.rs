//! Spelling on the slides: the words of each page as the Writer checker sees them, and the
//! way back from a page position to the shape and paragraph that hold it.
use super::*;
use crate::vista_word::ortografia::{pintar_en, tramos_errata, Errata};
use presentacion::edicion::PosT;

impl VistaLaminas {
    /// Page position of a place in a shape's text: text index and byte.
    fn en_pagina(&self, pag: &Pagina, id: u32, p: PosT) -> Option<(usize, usize)> {
        let tv = self.forma(id)?.texto.as_ref()?;
        let h = tv.hitos.iter().filter(|h| h.par == p.p && h.ini <= p.i && p.i <= h.fin).last()?;
        if h.log.len() != h.forma.texto.len() {
            return None;
        }
        let q = pag.textos.iter().position(|t| Arc::ptr_eq(&t.forma, &h.forma))?;
        Some((q, p.i - h.ini))
    }
    /// Shape, text body and paragraph positions of a page position.
    fn en_forma(&self, pag: &Pagina, q: usize, byte: usize) -> Option<(u32, u32, PosT)> {
        let t = pag.textos.get(q)?;
        for f in self.formas() {
            let Some(tv) = &f.texto else { continue };
            if let Some(h) = tv.hitos.iter().find(|h| Arc::ptr_eq(&h.forma, &t.forma)) {
                if h.log.len() != h.forma.texto.len() {
                    return None;
                }
                return Some((f.id, tv.cuerpo, PosT { p: h.par, i: h.ini + byte }));
            }
        }
        None
    }
    /// The page of the slide being edited, drawn for editing (with its shapes known).
    pub(in crate::interfaz) fn pagina_editada(&mut self, f: &mut Fuentes) -> Option<Arc<Pagina>> {
        self.asegurar(f);
        self.hoja.as_ref().filter(|h| h.i == self.actual).map(|h| h.pagina.clone())
    }
    /// Shape, text body and range of a misspelled word on the current slide.
    pub(in crate::interfaz) fn ubicar(&mut self, e: &Errata, f: &mut Fuentes) -> Option<(u32, u32, PosT, PosT)> {
        let pag = self.pagina_editada(f)?;
        let (ida, cuerpo, a) = self.en_forma(&pag, e.a.0, e.a.1)?;
        let (idb, _, b) = self.en_forma(&pag, e.b.0, e.b.1)?;
        (ida == idb && a.p == b.p).then_some((ida, cuerpo, a, b))
    }
    /// Misspelled word under a point of the screen, on the current slide.
    pub(in crate::interfaz) fn errata_en(&mut self, x: f32, y: f32, f: &mut Fuentes) -> Option<Errata> {
        if self.actual >= presentacion::edicion::PATRON {
            return None;
        }
        let pag = self.pagina_editada(f).or_else(|| self.pagina(self.actual, f))?;
        let s = self.sitio;
        if s.k <= 0. {
            return None;
        }
        let (px, py) = ((x - s.ox) / s.k, (y - s.oy) / s.k);
        let v = self.erratas.de_pagina(self.actual, &pag)?;
        v.iter().find(|e| tramos_errata(&pag, e).iter().any(|&(q, x0, x1)| crate::dentro([x0, pag.textos[q].y, x1 - x0, pag.textos[q].h], px, py))).cloned()
    }
    /// Red wavy lines under the unknown words of the slide, in page units.
    pub(in crate::interfaz) fn subrayado(&mut self, pag: &Pagina, ke: f32) -> Vec<Orden> {
        let mut o = vec![];
        // Masters are not checked (and their index would not fit the per-slide list).
        if self.erratas.rev.is_none() || self.actual >= presentacion::edicion::PATRON {
            return o;
        }
        // The word that ends at the cursor is still being typed.
        let fin = self.texto.as_ref().filter(|t| t.cur == t.ancla).and_then(|t| self.en_pagina(pag, t.forma, t.cur));
        let i = self.actual;
        pintar_en(&mut self.erratas, i, pag, &|e| Some(e.b) == fin, ke, &mut o);
        o
    }
    /// Notes of a slide with a word changed; while they are being written, in the field.
    pub(in crate::interfaz) fn cambiar_notas(&mut self, i: usize, a: usize, b: usize, w: &str, nueva: &str) -> Result<(), String> {
        if i != self.actual {
            self.ir(i)?;
        }
        if let Some(c) = &mut self.notas_campo {
            if c.texto.get(a..b) != Some(w) {
                return Err("las notas han cambiado".into());
            }
            c.texto.replace_range(a..b, nueva);
            c.poner(a + nueva.len(), false);
            return Ok(());
        }
        let mut s = self.notas_de(i);
        if s.get(a..b) != Some(w) {
            return Err("las notas han cambiado".into());
        }
        s.replace_range(a..b, nueva);
        self.editor.as_mut().ok_or("no se puede editar")?.poner_notas(i, &s)?;
        self.notas_vistas = None;
        Ok(())
    }
}

/// After one shape was laid out again: its texts on the page, for the spell checker.
pub(super) fn cambiar_textos(p: &mut Pagina, antes: Option<&presentacion::TextoVista>, nuevos: Vec<maquetacion::TextoPag>) {
    let viejas: Vec<&Arc<dibujo::Forma>> = antes.map(|t| t.hitos.iter().map(|h| &h.forma).collect()).unwrap_or_default();
    let es_vieja = |t: &maquetacion::TextoPag| viejas.iter().any(|v| Arc::ptr_eq(v, &t.forma));
    let sitio = p.textos.iter().position(es_vieja).unwrap_or(p.textos.len());
    p.textos.retain(|t| !es_vieja(t));
    let sitio = sitio.min(p.textos.len());
    p.textos.splice(sitio..sitio, nuevos);
}
