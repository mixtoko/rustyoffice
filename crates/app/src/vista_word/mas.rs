//! Lo que la interfaz de Folio necesita de la vista: comentarios en el margen, recuento,
//! encabezados editables en su sitio y acceso al editor.
use super::*;
use dibujo::Fuentes;
use documento::edicion::{Cambio, Editor, Seleccion, Sitio};
use documento::{Bloque, Cont, Documento, Parrafo, TipoRev};
use std::collections::HashMap;

/// Ancho de la columna de comentarios a la derecha de las páginas, en puntos.
pub const ANCHO_GLOBOS: f32 = 190.;

/// Comentario visible y dónde está su ancla en la pantalla.
pub struct GloboVisto {
    pub comentario: usize,
    pub datos: std::sync::Arc<documento::Comentario>,
    /// Ancla en el texto, en píxeles lógicos de la ventana.
    pub x: f32,
    pub y: f32,
    pub alto: f32,
    /// Borde derecho de la página.
    pub derecha: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cuenta {
    pub palabras: u32,
    pub letras: u32,
}
impl std::ops::AddAssign for Cuenta {
    fn add_assign(&mut self, o: Cuenta) {
        self.palabras += o.palabras;
        self.letras += o.letras;
    }
}
impl std::ops::SubAssign for Cuenta {
    fn sub_assign(&mut self, o: Cuenta) {
        self.palabras = self.palabras.saturating_sub(o.palabras);
        self.letras = self.letras.saturating_sub(o.letras);
    }
}
/// Palabras y caracteres de un texto.
pub fn contar(t: &str) -> Cuenta {
    Cuenta { palabras: t.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| w.chars().any(char::is_alphanumeric)).count() as u32, letras: t.chars().filter(|c| !c.is_control()).count() as u32 }
}
/// Texto que cuenta de un párrafo entre dos posiciones: sin lo borrado.
fn texto_vivo(p: &Parrafo, desde: u32, hasta: u32) -> String {
    let mut s = String::new();
    let mut q = 0u32;
    for t in &p.trozos {
        let fin = q + t.cont.largo() as u32;
        let (a, b) = (desde.max(q), hasta.min(fin));
        if a < b && !t.prop.cambio.as_ref().is_some_and(|c| c.tipo == TipoRev::Borrado) {
            match &t.cont {
                Cont::Texto(x) => s.push_str(x.get((a - q) as usize..(b - q) as usize).unwrap_or("")),
                Cont::Nota(_) | Cont::Objeto(_) => {}
                _ => s.push(' '),
            }
        }
        q = fin;
    }
    s
}
fn cuenta_parrafo(p: &Parrafo) -> Cuenta {
    contar(&texto_vivo(p, 0, u32::MAX))
}

/// Recuento del cuerpo del documento: por párrafo, para rehacer solo el que cambia.
#[derive(Default)]
pub struct Cuentas {
    por: HashMap<u32, Cuenta>,
    total: Option<Cuenta>,
    sel: Option<((Sitio, Sitio), Cuenta)>,
}
impl Cuentas {
    /// Apunta lo que ha cambiado; lo que no se sabe se recuenta al pedirlo.
    pub fn cambio(&mut self, c: Cambio, d: &Documento) {
        self.sel = None;
        match c {
            Cambio::Nada | Cambio::Comentarios => {}
            Cambio::Parrafo(s, b) => {
                let Some(Bloque::Parrafo(p)) = d.secciones.get(s).and_then(|x| x.bloques.get(b)) else {
                    self.total = None;
                    return;
                };
                let nueva = cuenta_parrafo(p);
                if let (Some(t), Some(vieja)) = (&mut self.total, self.por.insert(p.id, nueva)) {
                    *t -= vieja;
                    *t += nueva;
                } else {
                    self.total = None;
                }
            }
            // The first half keeps the paragraph's id; the second is new.
            Cambio::Partido(s, b) => {
                let bl = d.secciones.get(s).map(|x| &x.bloques[..]).unwrap_or_default();
                let (Some(Bloque::Parrafo(p)), Some(Bloque::Parrafo(q))) = (bl.get(b), bl.get(b + 1)) else {
                    self.total = None;
                    return;
                };
                let (a, n) = (cuenta_parrafo(p), cuenta_parrafo(q));
                match (&mut self.total, self.por.insert(p.id, a)) {
                    (Some(t), Some(vieja)) if self.por.insert(q.id, n).is_none() => {
                        *t -= vieja;
                        *t += a;
                        *t += n;
                    }
                    _ => self.total = None,
                }
            }
            Cambio::Todo => self.total = None,
        }
    }
    fn total(&mut self, d: &Documento) -> Cuenta {
        if let Some(t) = self.total {
            return t;
        }
        self.por.clear();
        let mut t = Cuenta::default();
        for s in &d.secciones {
            documento::parrafos(&s.bloques, &mut |p| {
                let c = cuenta_parrafo(p);
                t += c;
                self.por.insert(p.id, c);
            });
        }
        self.total = Some(t);
        t
    }
}
fn miles(n: u32) -> String {
    let s = n.to_string();
    let mut o = String::new();
    // English groups thousands with a comma, Spanish with a dot.
    let sep = if crate::idioma::ingles() { ',' } else { '.' };
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(sep);
        }
        o.push(c);
    }
    o
}
fn palabras(n: u32) -> String {
    format!("{} {}", miles(n), crate::idioma::tr(if n == 1 { "palabra" } else { "palabras" }))
}

impl VistaWord {
    pub fn editor(&self) -> Option<&Editor> {
        self.edita.as_ref().map(|e| &e.ed)
    }
    pub fn editor_mut(&mut self) -> Option<&mut Editor> {
        self.edita.as_mut().map(|e| &mut e.ed)
    }
    pub fn seleccion_actual(&self) -> Option<Seleccion> {
        self.seleccion().ok()
    }
    /// Vuelve a componer todo, por un cambio de lo que se enseña.
    pub fn recomponer(&mut self, f: &mut Fuentes) {
        let Some(e) = &mut self.edita else { return };
        e.ed.forzar_todo();
        let s = self.seleccion().ok();
        let (x, y) = (self.x, self.y);
        let s = s.unwrap_or_else(|| {
            let i = self.edita.as_ref().map(|e| e.ed.inicio()).unwrap_or_default();
            (i, i)
        });
        let antes = self.sel;
        self.rehacer(f, s);
        if antes.is_none() {
            self.sel = None;
        }
        self.ir(false, x);
        self.ir(true, y);
    }
    /// Pone el cursor en un sitio del documento y lo enseña.
    pub fn ir_a_sitio(&mut self, s: Seleccion) {
        self.cursor_movido();
        self.poner_sel(s);
    }

    /// Lo elegido en HTML, para copiarlo con formato.
    pub fn html_de_seleccion(&self) -> Option<String> {
        let s = self.seleccion().ok().filter(|s| s.0 != s.1)?;
        Some(self.editor()?.html_de(s))
    }
    /// El documento como texto (`txt`), como página web (`html`) o en RTF; `None` con otra extensión.
    pub fn exportar(&self, ext: &str, titulo: &str) -> Option<Result<Vec<u8>, String>> {
        if !matches!(ext, "txt" | "html" | "htm" | "rtf") {
            return None;
        }
        let Some(e) = self.editor() else { return Some(Err("el documento no se puede leer para exportarlo".into())) };
        let t = titulo.rsplit_once('.').map_or(titulo, |x| x.0);
        Some(Ok(match ext {
            "txt" => documento::exportar::texto_plano(&e.doc),
            "rtf" => documento::rtf::rtf(&e.doc),
            _ => documento::exportar::html(&e.doc, t),
        }
        .into_bytes()))
    }

    // ---------- Recuento ----------

    /// Palabras y caracteres del documento y de lo elegido, para la barra de abajo.
    pub fn recuento(&mut self) -> Option<String> {
        let sel = self.seleccion().ok();
        let e = self.edita.as_ref()?;
        let total = self.cuenta.total(&e.ed.doc);
        let elegido = match sel.filter(|s| s.0 != s.1) {
            Some(s) => {
                let s = e.ed.ordenada(s);
                match self.cuenta.sel {
                    Some((k, c)) if k == s => Some(c),
                    _ => {
                        let mut c = Cuenta::default();
                        let mut p = Some(s.0.p);
                        let mut n = 0;
                        while let Some(q) = p {
                            if let Some(par) = e.ed.parrafo(q) {
                                let (d, h) = (if q == s.0.p { s.0.i } else { 0 }, if q == s.1.p { s.1.i } else { u32::MAX });
                                c += contar(&texto_vivo(par, d, h));
                            }
                            n += 1;
                            if q == s.1.p || n > 200_000 {
                                break;
                            }
                            p = e.ed.vecino(q, 1);
                        }
                        self.cuenta.sel = Some((s, c));
                        Some(c)
                    }
                }
            }
            None => None,
        };
        Some(match elegido {
            Some(c) => trf!("{} y {} caracteres elegidos, de {}", palabras(c.palabras), miles(c.letras), palabras(total.palabras)),
            None => trf!("{}, {} caracteres", palabras(total.palabras), miles(total.letras)),
        })
    }

    // ---------- Comentarios en el margen ----------

    /// Columna de comentarios a la derecha, si alguna página los tiene.
    pub(super) fn medir_globos(&mut self) {
        self.extra = if self.paginas.iter().any(|g| !g.globos.is_empty()) { ANCHO_GLOBOS } else { 0. };
    }
    /// Comentarios de las páginas que se ven, con su ancla en la pantalla.
    pub fn globos(&self) -> Vec<GloboVisto> {
        let mut v = vec![];
        if self.extra == 0. || self.paginas.is_empty() {
            return v;
        }
        let k = self.k();
        let [_, ay, _, ah] = self.area;
        let mut i = self.pagina_en(self.y);
        while i < self.paginas.len() {
            let (x, y) = self.origen(i);
            if y > ay + ah {
                break;
            }
            let g = &self.paginas[i];
            for b in &g.globos {
                v.push(GloboVisto { comentario: b.comentario, datos: b.datos.clone(), x: x + b.x * k, y: y + b.y * k, alto: b.h * k, derecha: x + g.ancho * k });
            }
            i += 1;
        }
        v
    }
    pub fn zoom_real(&self) -> f32 {
        self.k()
    }

    // ---------- Encabezados y pies en su sitio ----------

    /// Si un texto de la página se puede tocar ahora: los encabezados y pies solo al editarlos.
    pub(super) fn admite(&self, p: u32) -> bool {
        match &self.edita {
            Some(e) if p != 0 => e.ed.en_zona(p) == self.en_zona,
            _ => true,
        }
    }
    /// Doble clic en un encabezado o pie lo edita; un clic en el texto vuelve al cuerpo.
    pub(super) fn tocar_zona(&mut self, x: f32, y: f32, veces: u32) {
        let Some(e) = &self.edita else { return };
        let Some((pag, px, py)) = self.en_pagina(x, y) else { return };
        let lejos = |p: f32, a: f32, t: f32| if p < a { a - p } else { (p - a - t).max(0.) };
        let cerca = self.paginas[pag].textos.iter().filter(|t| t.sale.p != 0).min_by(|a, b| {
            let d = |t: &TextoPag| lejos(py, t.y, t.h) * 100. + lejos(px, t.x, t.w);
            d(a).total_cmp(&d(b))
        });
        let Some(t) = cerca else { return };
        let zona = e.ed.en_zona(t.sale.p);
        let dentro = lejos(py, t.y, t.h) < 4.;
        if zona && veces >= 2 && dentro {
            self.en_zona = true;
        } else if !zona && self.en_zona && dentro {
            self.en_zona = false;
        }
    }
    /// Doble clic en el hueco de arriba o de abajo de una página: encabezado (`false`) o pie (`true`).
    pub fn hueco_de_zona(&self, x: f32, y: f32) -> Option<bool> {
        let e = self.edita.as_ref()?;
        let (pag, px, py) = self.en_pagina(x, y)?;
        let g = &self.paginas[pag];
        if px < 0. || px > g.ancho || py < 0. || py > g.alto {
            return None;
        }
        // La sección de la página: la del primer texto del cuerpo que tenga.
        let p = g.textos.iter().find(|t| t.sale.p != 0 && e.ed.en_cuerpo(t.sale.p))?.sale.p;
        let s = e.ed.doc.secciones.get(e.ed.seccion_de(p))?;
        if py < s.margen[0] {
            Some(false)
        } else if py > s.alto - s.margen[2] {
            Some(true)
        } else {
            None
        }
    }
    pub fn editando_zona(&self) -> bool {
        self.en_zona
    }
    pub fn salir_de_zona(&mut self) {
        self.en_zona = false;
    }
    pub fn entrar_en_zona(&mut self) {
        self.en_zona = true;
    }
    /// Caja en la pantalla de los encabezados y pies de las páginas que se ven, para marcarlos.
    pub fn cajas_de_zona(&self) -> Vec<(Caja, bool)> {
        let mut v = vec![];
        let Some(e) = self.edita.as_ref().filter(|_| self.en_zona) else { return v };
        let k = self.k();
        let [_, ay, _, ah] = self.area;
        let mut i = self.pagina_en(self.y);
        while i < self.paginas.len() {
            let (x, y) = self.origen(i);
            if y > ay + ah {
                break;
            }
            let g = &self.paginas[i];
            let medio = g.alto / 2.;
            for pie in [false, true] {
                let ts: Vec<&TextoPag> = g.textos.iter().filter(|t| t.sale.p != 0 && e.ed.en_zona(t.sale.p) && (t.y > medio) == pie).collect();
                if ts.is_empty() {
                    continue;
                }
                let y0 = ts.iter().map(|t| t.y).fold(f32::MAX, f32::min);
                let y1 = ts.iter().map(|t| t.y + t.h).fold(0., f32::max);
                v.push(([x, y + y0 * k - 3., g.ancho * k, (y1 - y0) * k + 6.], pie));
            }
            i += 1;
        }
        v
    }
    /// Página de cada párrafo del cuerpo (la primera en la que sale), contando desde 1.
    pub fn paginas_de_parrafos(&self) -> HashMap<u32, usize> {
        let mut m = HashMap::new();
        for (i, g) in self.paginas.iter().enumerate() {
            for t in &g.textos {
                if t.sale.p != 0 {
                    m.entry(t.sale.p).or_insert(i + 1);
                }
            }
        }
        m
    }
    /// Página del cursor, contando desde 1.
    pub fn pagina_del_cursor(&self) -> usize {
        self.sel.map_or(self.pagina_actual(), |s| s.1.pag) + 1
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn cuenta_palabras_y_letras() {
        assert_eq!(contar("Hola, mundo  bonito"), Cuenta { palabras: 3, letras: 19 });
        assert_eq!(contar(" — ¿y? "), Cuenta { palabras: 1, letras: 7 });
        assert_eq!(contar(""), Cuenta::default());
        assert_eq!(miles(1234567), "1.234.567");
    }
    #[test]
    fn miles_en_ingles() {
        crate::idioma::fijar(crate::idioma::Idioma::En);
        assert_eq!(miles(1695), "1,695");
        assert_eq!(miles(999), "999");
        crate::idioma::fijar(crate::idioma::Idioma::Es);
        assert_eq!(miles(1695), "1.695");
    }
}
