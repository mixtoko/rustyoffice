//! From a paragraph to lines.
use crate::paginas::Motor;
use crate::{color_autor, mayusculas, Dibujado, EnlacePag, Globo, Sale, TextoPag, Tras};
use dibujo::{Cara, Forma, Orden, Patron};
use documento::*;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(crate) enum Tipo {
    Texto(Arc<Forma>),
    Espacio(Arc<Forma>),
    Tab,
    Objeto(Arc<Objeto>),
    Ecuacion(Arc<ecuaciones::Dibujada>),
    SaltoLinea,
    SaltoPagina,
    SaltoColumna,
    /// No size: it only carries the note or the floating object.
    Ancla,
    /// The hyphen of a word split by hyphenation: drawn only if it ends the line.
    Guion(Arc<Forma>),
}
#[derive(Clone, Debug)]
pub(crate) struct Atomo {
    pub tipo: Tipo,
    pub ancho: f32,
    /// The line can be broken after it.
    pub corte: bool,
    pub prop: Arc<PropC>,
    pub cara: Arc<Cara>,
    pub tam: f32,
    pub sube: f32,
    pub nota: Option<usize>,
    /// Offset when drawing (list markers to the right).
    pub desv: f32,
    pub sale: Sale,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Salto {
    Pagina,
    Columna,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Linea {
    pub alto: f32,
    pub d: Dibujado,
    pub notas: Vec<usize>,
    pub salto: Option<Salto>,
    pub flotantes: Vec<Arc<Objeto>>,
    /// Baseline, from the top of the line.
    pub base: f32,
}

pub(crate) fn espaciar(f: &Arc<Forma>, e: f32) -> Arc<Forma> {
    if e == 0. {
        return f.clone();
    }
    let mut x = 0.;
    let glifos = f
        .glifos
        .iter()
        .map(|g| {
            let mut g = *g;
            g.x += x;
            g.avance += e;
            x += e;
            g
        })
        .collect();
    Arc::new(Forma { texto: f.texto.clone(), caras: f.caras.clone(), glifos, ancho: f.ancho + x })
}

fn ideograma(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFF60 | 0x20000..=0x3FFFF)
}

impl Motor<'_> {
    pub(crate) fn cara_de(&mut self, c: &PropC) -> Arc<Cara> {
        self.f.buscar(&c.fuente, c.negrita, c.cursiva)
    }

    fn texto(&mut self, s: &str, prop: &Arc<PropC>, sale: Sale, v: &mut Vec<Atomo>) {
        let cara = self.cara_de(prop);
        let mut tam = prop.tam;
        let mut sube = prop.elevacion;
        if prop.posicion != 0 {
            sube += tam * if prop.posicion > 0 { 0.34 } else { -0.14 };
            tam *= 0.65;
        }
        let mayus;
        let s = if prop.mayusculas {
            mayus = mayusculas(s);
            &mayus
        } else {
            s
        };
        let mut ini = 0;
        let mut trozos: Vec<(usize, usize, bool, bool)> = vec![];
        let mut it = s.char_indices().peekable();
        let mut esp = None;
        while let Some((i, c)) = it.next() {
            let fin = i + c.len_utf8();
            let es = c == ' ' || c == '\u{2003}' || c == '\u{2002}' || c == '\u{3000}';
            if esp.is_some_and(|e| e != es) && i > ini {
                trozos.push((ini, i, esp == Some(true), esp == Some(true)));
                ini = i;
            }
            esp = Some(es);
            let sig = it.peek().map(|x| x.1);
            let guion = matches!(c, '-' | '–' | '—') && i > ini && sig.is_some_and(|x| x.is_alphabetic());
            if !es && (guion || ideograma(c) || sig.is_some_and(ideograma) || c == '\u{200b}') || fin - ini > 4000 {
                trozos.push((ini, fin, es, true));
                ini = fin;
                esp = None;
            }
        }
        if ini < s.len() {
            trozos.push((ini, s.len(), esp == Some(true), esp == Some(true)));
        }
        for (a, b, es, corte) in trozos {
            let t = &s[a..b];
            if prop.versalitas && !es && t.chars().any(char::is_lowercase) {
                // Lower case as small capitals.
                let mut k = 0;
                while k < t.len() {
                    let min = t[k..].chars().next().is_some_and(char::is_lowercase);
                    let n = t[k..].char_indices().find(|(_, c)| c.is_lowercase() != min).map_or(t.len() - k, |x| x.0);
                    let u = mayusculas(&t[k..k + n]);
                    let s = Sale { ini: sale.ini + if sale.fijo { 0 } else { (a + k) as u32 }, ..sale };
                    k += n;
                    let tt = if min { tam * 0.8 } else { tam };
                    self.poner_texto(&u, false, corte && k >= t.len(), prop, &cara, tt, sube, s, v);
                }
            } else {
                let s = Sale { ini: sale.ini + if sale.fijo { 0 } else { a as u32 }, ..sale };
                self.poner_texto(t, es, corte, prop, &cara, tam, sube, s, v);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn poner_texto(&mut self, t: &str, es: bool, corte: bool, prop: &Arc<PropC>, cara: &Arc<Cara>, tam: f32, sube: f32, sale: Sale, v: &mut Vec<Atomo>) {
        let f = self.f.formar(cara, t);
        let f = espaciar(&f, prop.espaciado / tam);
        v.push(Atomo {
            ancho: f.ancho * tam,
            tipo: if es { Tipo::Espacio(f) } else { Tipo::Texto(f) },
            corte,
            prop: prop.clone(),
            cara: cara.clone(),
            tam,
            sube,
            nota: None,
            desv: 0.,
            sale,
        });
    }

    pub(crate) fn atomos(&mut self, p: &Parrafo) -> Vec<Atomo> {
        let mut v = vec![];
        let suelto = |tipo, prop: &Arc<PropC>, cara: Arc<Cara>, corte| Atomo {
            tipo,
            ancho: 0.,
            corte,
            prop: prop.clone(),
            cara,
            tam: prop.tam,
            sube: 0.,
            nota: None,
            desv: 0.,
            sale: Sale::default(),
        };
        if let Some(m) = &p.marca {
            let n = v.len();
            self.texto(&m.texto, &m.prop, Sale::default(), &mut v);
            let an: f32 = v[n..].iter().map(|a| a.ancho).sum();
            let k = match m.alin {
                Alin::Derecha => 1.,
                Alin::Centro => 0.5,
                _ => 0.,
            };
            for a in &mut v[n..] {
                a.desv = -an * k;
                a.corte = false;
                if k == 1. {
                    a.desv += 0.;
                }
            }
            if k > 0. {
                // The marker is drawn towards the left: it does not take its whole width.
                if let Some(u) = v.last_mut() {
                    u.ancho -= an * k;
                }
            }
            let cara = self.cara_de(&m.prop);
            if m.tab {
                v.push(suelto(Tipo::Tab, &m.prop, cara, false));
            } else if m.espacio {
                self.texto(" ", &m.prop, Sale::default(), &mut v);
            }
        }
        let mut pos = 0;
        for t in &p.trozos {
            let sale = Sale { p: p.id, ini: pos, fijo: !matches!(t.cont, Cont::Texto(_)), idioma: t.prop.idioma };
            pos += t.cont.largo() as u32;
            // As if accepted: what is deleted is not shown, but it still takes its place in the paragraph.
            if !self.doc.ver_cambios && t.prop.cambio.as_ref().is_some_and(|c| c.tipo == TipoRev::Borrado) {
                continue;
            }
            let desde = v.len();
            let cara = |s: &mut Self| s.cara_de(&t.prop);
            match &t.cont {
                Cont::Texto(s) => {
                    // Tabs and stray breaks inside the text count as spaces.
                    if s.contains(['\n', '\r', '\t']) {
                        self.texto(&s.replace(['\n', '\r', '\t'], " "), &t.prop, sale, &mut v)
                    } else {
                        self.texto(s, &t.prop, sale, &mut v)
                    }
                }
                Cont::Tab => {
                    let c = cara(self);
                    v.push(suelto(Tipo::Tab, &t.prop, c, true))
                }
                Cont::SaltoLinea => {
                    let c = cara(self);
                    v.push(suelto(Tipo::SaltoLinea, &t.prop, c, true))
                }
                Cont::SaltoPagina => {
                    let c = cara(self);
                    v.push(suelto(Tipo::SaltoPagina, &t.prop, c, true))
                }
                Cont::SaltoColumna => {
                    let c = cara(self);
                    v.push(suelto(Tipo::SaltoColumna, &t.prop, c, true))
                }
                Cont::NumPagina => {
                    let s = self.num_pagina.clone();
                    self.texto(&s, &t.prop, sale, &mut v)
                }
                Cont::NumPaginas => {
                    self.usa_total |= self.en_cuerpo;
                    let s = self.total.to_string();
                    self.texto(&s, &t.prop, sale, &mut v)
                }
                Cont::Nota(i) => {
                    let mut q = (*t.prop).clone();
                    q.posicion = 1;
                    let n = v.len();
                    let s = self.doc.notas.get(*i).map(|n| n.marca.clone()).unwrap_or_default();
                    let q = Arc::new(q);
                    if s.is_empty() {
                        let c = cara(self);
                        v.push(suelto(Tipo::Ancla, &q, c, false));
                    } else {
                        self.texto(&s, &q, sale, &mut v);
                    }
                    if let Some(a) = v.get_mut(n) {
                        a.nota = Some(*i);
                    }
                }
                Cont::Objeto(o) => {
                    let c = cara(self);
                    let mut a = suelto(Tipo::Objeto(o.clone()), &t.prop, c, true);
                    if o.ancla.is_none() {
                        a.ancho = o.ancho;
                        if let Some(u) = v.last_mut() {
                            u.corte = true;
                        }
                    }
                    v.push(a);
                }
                Cont::Ecuacion(e) => {
                    let c = cara(self);
                    v.push(crate::formula::atomo(self, e, &t.prop, c));
                }
                Cont::Field(c) => {
                    let s = c.value(&self.doc.field_data, &crate::hyphenation::language(t.prop.idioma));
                    self.texto(&s, &t.prop, sale, &mut v)
                }
            }
            for a in &mut v[desde..] {
                if sale.fijo {
                    a.sale = sale;
                }
            }
        }
        // A place for the cursor in a list with no text or after a final line break.
        let salto = matches!(p.trozos.last(), Some(Trozo { cont: Cont::SaltoLinea, .. }));
        if salto || p.trozos.is_empty() && !v.is_empty() {
            let c = self.cara_de(&p.fin);
            let mut a = suelto(Tipo::Ancla, &p.fin, c, false);
            a.sale = Sale { p: p.id, ini: pos, ..Default::default() };
            v.push(a);
        }
        v
    }

    /// Natural height: ascent and descent.
    fn metricas(a: &Atomo) -> (f32, f32) {
        match &a.tipo {
            Tipo::Objeto(o) if o.ancla.is_none() => (o.alto, 0.),
            Tipo::Ecuacion(e) => (e.alto, e.prof),
            Tipo::Objeto(_) | Tipo::Ancla => (0., 0.),
            _ => {
                let t = a.prop.tam;
                let (mut s, mut b) = ((a.cara.ascenso + a.cara.entrelinea) * t, a.cara.descenso * t);
                if a.prop.elevacion > 0. {
                    s += a.prop.elevacion;
                } else {
                    b -= a.prop.elevacion;
                }
                (s, b)
            }
        }
    }

    pub(crate) fn alto_vacio(&mut self, p: &Parrafo) -> f32 {
        let c = self.cara_de(&p.fin);
        altura(&p.prop.interlinea, (c.ascenso + c.entrelinea) * p.fin.tam, c.descenso * p.fin.tam).0
    }

    /// Lays out the line that starts at atom `i`. `x0` and `x1`: limits relative to the column.
    pub(crate) fn linea(&mut self, p: &Parrafo, v: &mut Vec<Atomo>, i: usize, x0: f32, x1: f32, ancho_col: f32) -> (Linea, usize) {
        let pr = &p.prop;
        let primera = i == 0;
        let izq = x0.max(pr.izq);
        let ini = if primera { (pr.izq + pr.primera).max(x0.min(pr.izq + pr.primera)) } else { izq };
        let ini = if x0 > 0. { ini.max(x0) } else { ini };
        let der = (ancho_col - pr.der).min(x1);
        let der = if der - ini < 6. { ini + 6f32.max((x1 - ini).min(36.)) } else { der };
        let mut pos: Vec<f32> = vec![];
        let mut x = ini;
        let mut j = i;
        // Last possible break: next atom.
        let mut corte: Option<usize> = None;
        let mut tras_tab = 0;
        let mut lideres: Vec<(f32, f32, char, usize)> = vec![];
        let mut fin_forzado = false;
        let mut salto = None;
        while j < v.len() {
            let a = &v[j];
            match &a.tipo {
                Tipo::SaltoLinea => {
                    pos.push(x);
                    j += 1;
                    fin_forzado = true;
                    break;
                }
                Tipo::SaltoPagina | Tipo::SaltoColumna => {
                    salto = Some(if matches!(a.tipo, Tipo::SaltoPagina) { Salto::Pagina } else { Salto::Columna });
                    pos.push(x);
                    j += 1;
                    fin_forzado = true;
                    break;
                }
                Tipo::Tab => {
                    let (hasta, lider) = self.tabulador(pr, v, j, x, der);
                    if hasta > der + 0.5 && j > i && x > izq + 1. && corte.is_some() {
                        // Does not fit: moves to the next line.
                        break;
                    }
                    if let Some(l) = lider {
                        lideres.push((x, hasta, l, j));
                    }
                    pos.push(x);
                    x = hasta;
                    j += 1;
                    corte = Some(j);
                    tras_tab = j;
                    continue;
                }
                Tipo::Guion(_) => {
                    // Left by an earlier layout: it only counts if the line ends here.
                    pos.push(x);
                    j += 1;
                    if v.get(j).is_some_and(|n| x + n.ancho <= der + 0.05) {
                        corte = Some(j);
                        continue;
                    }
                    x += v[j - 1].ancho;
                    break;
                }
                _ => {}
            }
            let colgado = matches!(a.tipo, Tipo::Espacio(_));
            if x + a.ancho > der + 0.05 && !colgado && a.ancho > 0. {
                // The word that starts here does not fit: part of it, with a hyphen.
                if (corte == Some(j) || j == i) && self.doc.hyphenation && !pr.no_hyphenation {
                    if let Some([m, g, n]) = self.hyphenate_atom(&v[j], der - x) {
                        pos.push(x);
                        pos.push(x + m.ancho);
                        v[j] = m;
                        v.insert(j + 1, g);
                        v.insert(j + 2, n);
                        j += 2;
                        break;
                    }
                }
                if let Some(c) = corte.filter(|c| *c > i) {
                    j = c;
                    pos.truncate(c - i);
                    break;
                }
                // Nowhere to break: the word is split.
                let solo = j == i || pos.iter().zip(&v[i..]).all(|(_, a)| a.ancho == 0.);
                if let Tipo::Texto(f) = &a.tipo {
                    let f = f.clone();
                    let t = f.texto.to_string();
                    let mut b = f.byte_en(((der - x) / a.tam - 0.3).max(0.)).min(t.len());
                    while b > 0 && !t.is_char_boundary(b) {
                        b -= 1;
                    }
                    if b == 0 && solo {
                        b = t.chars().next().map_or(0, char::len_utf8);
                    }
                    if b > 0 && b < t.len() {
                        let base = v[j].clone();
                        let mut mitad = |s: &str, desde: usize| {
                            let f = self.f.formar(&base.cara, s);
                            let f = espaciar(&f, base.prop.espaciado / base.tam);
                            Atomo { ancho: f.ancho * base.tam, tipo: Tipo::Texto(f), corte: true, sale: Sale { ini: base.sale.ini + if base.sale.fijo { 0 } else { desde as u32 }, ..base.sale }, ..base.clone() }
                        };
                        let (m, mut n) = (mitad(&t[..b], 0), mitad(&t[b..], b));
                        n.corte = base.corte;
                        n.nota = None;
                        v[j] = m;
                        v.insert(j + 1, n);
                        pos.push(x);
                        j += 1;
                        break;
                    }
                }
                if !solo {
                    break;
                }
            }
            pos.push(x);
            x += v[j].ancho;
            j += 1;
            if v[j - 1].corte {
                corte = Some(j);
            }
        }
        if j == i {
            // Always advance.
            pos.push(x);
            j = i + 1;
        }
        pos.truncate(j - i);
        lideres.retain(|l| l.3 < j);
        let ultima = j >= v.len();
        let at = &v[i..j];
        // Usable width, without the trailing spaces.
        let mut util = at.len();
        while util > 0 && (matches!(at[util - 1].tipo, Tipo::Espacio(_) | Tipo::SaltoLinea | Tipo::SaltoPagina | Tipo::SaltoColumna)) {
            util -= 1;
        }
        let fin = if util > 0 { pos[util - 1] + at[util - 1].ancho } else { ini };
        let sobra = der - fin;
        let mut extra = 0.;
        let mut mueve = 0.;
        if lideres.is_empty() && sobra > 0. {
            match pr.alin {
                Alin::Centro => mueve = sobra / 2.,
                Alin::Derecha => mueve = sobra,
                Alin::Justificado if !ultima && !fin_forzado => {
                    let n = at[tras_tab.max(i) - i..util.max(tras_tab.max(i) - i)].iter().filter(|a| matches!(a.tipo, Tipo::Espacio(_))).count();
                    if n > 0 {
                        extra = sobra / n as f32;
                    }
                }
                _ => {}
            }
        }
        let (mut asc, mut desc) = (0f32, 0f32);
        for a in at.iter().filter(|a| !matches!(a.tipo, Tipo::SaltoPagina)) {
            let (s, b) = Self::metricas(a);
            asc = asc.max(s);
            desc = desc.max(b);
        }
        if asc + desc == 0. {
            let c = self.cara_de(&p.fin);
            (asc, desc) = ((c.ascenso + c.entrelinea) * p.fin.tam, c.descenso * p.fin.tam);
        }
        let hay_objeto = at.iter().any(|a| matches!(&a.tipo, Tipo::Objeto(o) if o.ancla.is_none()));
        let (alto, base) = match pr.interlinea {
            // Images are not clipped by an exact line spacing.
            Interlinea::Exacto(e) if hay_objeto && asc > e => (asc + desc, asc),
            // Multiple line spacing only enlarges the text, not the image.
            Interlinea::Multiple(m) if hay_objeto => {
                let c = self.cara_de(&p.fin);
                let extra = (c.alto() * p.fin.tam * (m - 1.)).max(0.);
                (asc + desc + extra, asc + extra)
            }
            _ => altura(&pr.interlinea, asc, desc),
        };
        let mut l = Linea { alto, salto, base, ..Default::default() };
        let mut corre = mueve;
        let mut cambiada = false;
        let nada = {
            let c = self.cara_de(&p.fin);
            self.f.formar(&c, "")
        };
        for (k, (a, x)) in at.iter().zip(&pos).enumerate() {
            let x = x + corre + a.desv;
            let mut w = a.ancho;
            if matches!(a.tipo, Tipo::Tab) {
                w = pos.get(k + 1).map_or(0., |s| s - pos[k]);
            }
            if matches!(a.tipo, Tipo::Guion(_)) && k + 1 < at.len() {
                w = 0.;
            }
            if extra > 0. && k < util && k + i >= tras_tab && matches!(a.tipo, Tipo::Espacio(_)) {
                w += extra;
                corre += extra;
            }
            l.notas.extend(a.nota);
            if let Some(c) = a.prop.fondo.filter(|_| w > 0. && k < util.max(1)) {
                l.d.ord.push(Orden::Rect { x, y: base - asc, w, h: asc + desc, color: c });
            }
            // What is not text also takes a place, for the cursor and for copying.
            let vacio = |l: &mut Linea, w: f32, tras| l.d.textos.push(TextoPag { x, y: 0., w, h: alto, tam: a.tam, forma: nada.clone(), tras, sale: a.sale });
            match &a.tipo {
                Tipo::Texto(f) | Tipo::Espacio(f) => {
                    if k >= util && matches!(a.tipo, Tipo::Espacio(_)) {
                        w = w.min((der - x).max(0.));
                    }
                    if matches!(a.tipo, Tipo::Texto(_)) {
                        l.d.ord.push(Orden::Texto {
                            x,
                            y: base - a.sube,
                            tam: a.tam,
                            color: self.color_cambio(a).or(a.prop.color).unwrap_or_else(|| auto(a.prop.fondo.or(pr.fondo))),
                            forma: f.clone(),
                            giro: 0.,
                        });
                    }
                    l.d.textos.push(TextoPag { x, y: 0., w, h: alto, tam: a.tam, forma: f.clone(), tras: Tras::Nada, sale: a.sale });
                }
                Tipo::Objeto(o) if o.ancla.is_none() => {
                    let d = self.objeto(&o.dibujo, o.ancho, o.alto);
                    l.d.meter(d, x, base - o.alto - a.prop.elevacion);
                    l.d.objetos.push(crate::ObjetoPag { caja: [x, base - o.alto - a.prop.elevacion, o.ancho, o.alto], sale: a.sale, flotante: false });
                    vacio(&mut l, w, Tras::Nada);
                }
                Tipo::Ecuacion(e) => {
                    crate::formula::dibujar(&mut l.d, e, x, base);
                    vacio(&mut l, w, Tras::Nada);
                }
                Tipo::Objeto(o) => {
                    l.flotantes.push(o.clone());
                    vacio(&mut l, 0., Tras::Nada);
                }
                Tipo::Tab => vacio(&mut l, w, Tras::Tab),
                Tipo::Guion(f) => {
                    if k + 1 == at.len() {
                        let color = a.prop.color.unwrap_or_else(|| auto(a.prop.fondo.or(pr.fondo)));
                        l.d.ord.push(Orden::Texto { x, y: base - a.sube, tam: a.tam, color, forma: f.clone(), giro: 0. });
                    }
                }
                Tipo::Ancla | Tipo::SaltoLinea | Tipo::SaltoPagina | Tipo::SaltoColumna => vacio(&mut l, 0., Tras::Nada),
            }
            if k >= util && util > 0 {
                continue;
            }
            let rev = self.color_cambio(a);
            cambiada |= a.prop.cambio.is_some() && self.doc.ver_cambios;
            let color = rev.or(a.prop.color).unwrap_or_else(|| auto(a.prop.fondo.or(pr.fondo)));
            let g = (a.prop.tam / 16.).max(0.5);
            let mut raya = |y: f32, patron| {
                if w > 0. {
                    l.d.ord.push(Orden::Linea { x0: x, y0: y, x1: x + w, y1: y, grosor: g, color, patron });
                }
            };
            if let Some(s) = a.prop.subrayado {
                let y = base + a.prop.tam * 0.12;
                let pt = match s {
                    Subrayado::Puntos => Patron::Puntos,
                    Subrayado::Rayas => Patron::Rayas,
                    _ => Patron::Continuo,
                };
                raya(y, pt);
                if s == Subrayado::Doble {
                    raya(y + g * 2., pt);
                }
            }
            let tipo = a.prop.cambio.as_ref().filter(|_| rev.is_some()).map(|c| c.tipo);
            if tipo == Some(TipoRev::Insertado) && a.prop.subrayado.is_none() {
                raya(base + a.prop.tam * 0.12, Patron::Continuo);
            }
            if a.prop.tachado || tipo == Some(TipoRev::Borrado) {
                raya(base - a.sube - a.tam * 0.26, Patron::Continuo);
            }
            if let Some(d) = a.prop.enlace.as_ref().filter(|_| w > 0.) {
                match l.d.enlaces.last_mut() {
                    Some(e) if e.destino == *d && (e.caja[0] + e.caja[2] - x).abs() < 1. => e.caja[2] = x + w - e.caja[0],
                    _ => l.d.enlaces.push(EnlacePag { caja: [x, 0., w, alto], destino: d.clone() }),
                }
            }
            if let Some(d) = a.prop.comentario.as_ref().filter(|_| w > 0.) {
                match l.d.comentarios.last_mut() {
                    Some(e) if e.destino == *d && (e.caja[0] + e.caja[2] - x).abs() < 1. => e.caja[2] = x + w - e.caja[0],
                    _ => {
                        l.d.comentarios.push(EnlacePag { caja: [x, 0., w, alto], destino: d.clone() });
                        for i in d.split(' ').filter_map(|i| i.parse::<usize>().ok()) {
                            if let Some(c) = self.doc.comentarios.get(i).filter(|_| !l.d.globos.iter().any(|g| g.comentario == i)) {
                                l.d.globos.push(Globo { x, y: 0., h: alto, comentario: i, datos: Arc::new(c.clone()) });
                            }
                        }
                    }
                }
            }
        }
        for (a, b, c, k) in lideres {
            let at = &v[k];
            let f = self.f.formar(&at.cara, &c.to_string());
            let paso = f.ancho * at.tam;
            if paso <= 0. {
                continue;
            }
            // Aligned across lines: positions that are multiples of the step.
            let (ia, ib) = ((a / paso).ceil() as i32 + 1, (b / paso).floor() as i32 - 1);
            let n = (ib - ia).clamp(0, 600) as usize;
            if n > 0 {
                let f = self.f.formar(&at.cara, &c.to_string().repeat(n));
                l.d.ord.push(Orden::Texto {
                    x: ia as f32 * paso + mueve,
                    y: base,
                    tam: at.tam,
                    color: at.prop.color.unwrap_or(0),
                    forma: f,
                    giro: 0.,
                });
            }
        }
        if cambiada || p.cambio_marca.is_some() && self.doc.ver_cambios && ultima {
            // Bar in the margin, like in LibreOffice.
            l.d.ord.push(Orden::Linea { x0: -10., y0: 0., x1: -10., y1: alto, grosor: 1., color: 0x404040, patron: Patron::Continuo });
        }
        if let Some(t) = l.d.textos.last_mut() {
            t.tras = if ultima {
                Tras::Parrafo
            } else if fin_forzado {
                Tras::Linea
            } else {
                Tras::Nada
            };
        }
        (l, j)
    }

    /// Colour of the author of a change, if they are shown.
    fn color_cambio(&self, a: &Atomo) -> Option<u32> {
        let c = a.prop.cambio.as_ref().filter(|c| c.tipo != TipoRev::Formato && self.doc.ver_cambios)?;
        Some(color_autor(&c.autor))
    }

    fn tabulador(&self, p: &PropP, v: &[Atomo], j: usize, x: f32, der: f32) -> (f32, Option<char>) {
        let francesa = (p.primera < 0. && x < p.izq - 0.5).then_some(p.izq);
        let t = p.tabs.iter().find(|t| t.pos > x + 0.5);
        if let Some(i) = francesa.filter(|i| t.is_none_or(|t| t.pos > *i)) {
            return (i, None);
        }
        let Some(t) = t else {
            let d = self.doc.tab_defecto.max(1.);
            return (((x + 0.5) / d).floor() * d + d, None);
        };
        // Some indexes put the tab beyond the margin: it is brought inside so the number shows.
        let pos = if t.pos > der && t.tipo != Alin::Izquierda { der.max(x) } else { t.pos };
        if t.tipo == Alin::Izquierda && !t.decimal {
            return (pos, t.lider);
        }
        let mut w = 0.;
        for a in &v[j + 1..] {
            match &a.tipo {
                Tipo::Tab | Tipo::SaltoLinea | Tipo::SaltoPagina | Tipo::SaltoColumna => break,
                Tipo::Texto(f) if t.decimal => {
                    if let Some(i) = f.texto.find([',', '.']) {
                        w += f.x_de(i) * a.tam;
                        break;
                    }
                    w += a.ancho;
                }
                _ => w += a.ancho,
            }
        }
        let k = if t.tipo == Alin::Centro { 0.5 } else { 1. };
        ((pos - w * k).max(x), t.lider)
    }
}

/// Automatic colour: white on dark backgrounds.
fn auto(fondo: Option<Color>) -> Color {
    match fondo {
        Some(c) if (c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114 < 96_000 => 0xFFFFFF,
        _ => 0,
    }
}

/// Line height and baseline position.
fn altura(i: &Interlinea, asc: f32, desc: f32) -> (f32, f32) {
    let n = asc + desc;
    match i {
        Interlinea::Multiple(m) => {
            let h = n * m;
            (h, if *m >= 1. { h - desc } else { h - desc * m })
        }
        Interlinea::Minimo(v) => (n.max(*v), n.max(*v) - desc),
        Interlinea::Exacto(v) => (*v, v - (desc + (v - n).min(0.) * 0.2).max(v * 0.15)),
    }
}
