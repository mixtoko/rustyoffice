//! Drawing of the editing view: thumbnails, slide, selection marks, notes and bar.
use super::*;
use dibujo::Patron;

const TINTA: u32 = 0x1A6FD4;
const TAM_NOTAS: f32 = 14.;

impl VistaLaminas {
    /// Splits the space: thumbnails on the left, the slide and the notes below it.
    fn medir(&mut self, area: Caja) {
        let [x, y, w, h] = area;
        let pw = (w * 0.16).clamp(110., 210.).min(w * 0.45);
        let nh = if self.en_patron() {
            super::patron::ALTO_BARRA_PATRON
        } else if self.sin_notas {
            0.
        } else {
            (h * 0.2).clamp(54., 170.).min(h * 0.4)
        };
        let (sw, sh) = self.medidas();
        let lienzo = [x + pw, y, (w - pw).max(1.), (h - nh).max(1.)];
        let k = ((lienzo[2] - 40.) / sw).min((lienzo[3] - 36.) / sh).max(0.01);
        let mw = (pw - 40.).max(20.);
        let mh = mw * sh / sw.max(1.);
        self.sitio = Sitio {
            panel: [x, y, pw, h],
            lienzo,
            notas: [x + pw, y + h - nh, (w - pw).max(1.), nh],
            ox: (lienzo[0] + (lienzo[2] - sw * k) / 2.).round(),
            oy: (lienzo[1] + (lienzo[3] - sh * k) / 2.).round(),
            k,
            mini: (mw, mh),
            paso: mh + 16.,
        };
        self.colocar(k);
        self.notes_page_layout();
        let total = 10. + self.num() as f32 * self.sitio.paso;
        self.desp = self.desp.min((total - h + 10.).max(0.)).max(0.);
    }
    pub fn pintar(&mut self, l: &mut Lienzo, pintor: &mut Pintor, f: &mut Fuentes, area: Caja, e: f32, t: &Tema) {
        self.asegurar(f);
        if self.extra.modo == Modo::Clasificador {
            return self.pintar_modo(l, pintor, f, area, e, t);
        }
        if self.extra.modo == Modo::Outline {
            return self.paint_outline(l, pintor, f, area, e, t);
        }
        self.medir(area);
        if self.en_patron() {
            self.pintar_panel_patron(l, pintor, f, e, t);
        } else {
            self.pintar_panel(l, pintor, f, e, t);
        }
        // Zoomed in, the slide stays inside its area.
        let lz = self.sitio.lienzo;
        l.meter_recorte(lz[0] * e, lz[1] * e, lz[2] * e, lz[3] * e);
        self.paint_notes_page(l, e, t);
        self.pintar_diapo(l, pintor, e);
        let mut o = vec![];
        self.capa(&mut o, t);
        self.insignias(&mut o, f, t);
        self.media_marks(&mut o);
        self.capa_dibujo(&mut o, t);
        pintor.pintar(l, &o, e, 0., 0.);
        l.sacar_recorte();
    }
    fn pintar_panel(&mut self, l: &mut Lienzo, pintor: &mut Pintor, f: &mut Fuentes, e: f32, t: &Tema) {
        let s = self.sitio;
        let [x, y, w, h] = s.panel;
        l.rect(x * e, y * e, w * e, h * e, t.barra);
        l.rect((x + w) * e - 1., y * e, 1., h * e, t.linea);
        l.meter_recorte(x * e, y * e, w * e, h * e);
        let (mw, mh) = s.mini;
        let (wp, hp) = ((mw * e).round() as usize, (mh * e).round() as usize);
        if self.minis_ancho != (wp, hp) {
            self.minis.clear();
            self.minis_ancho = (wp, hp);
        }
        let n = self.num();
        let cara = f.buscar("Carlito", false, false);
        let mut o = vec![];
        let primero = ((self.desp - 10.) / s.paso).floor().max(0.) as usize;
        for i in primero..n {
            let ty = y + 10. + i as f32 * s.paso - self.desp;
            if ty > y + h {
                break;
            }
            let tx = x + 28.;
            let ver = self.ver(i);
            if !self.minis.contains_key(&ver) {
                if let Some(p) = self.pagina(i, f) {
                    self.minis.insert(ver, Mapa::de(&p, wp, hp, 0xFFFFFF, pintor));
                }
            }
            if i == self.actual {
                l.rect((tx - 3.) * e, (ty - 3.) * e, (mw + 6.) * e, (mh + 6.) * e, t.acento);
            } else {
                l.rect((tx - 1.) * e, (ty - 1.) * e, (mw + 2.) * e, (mh + 2.) * e, t.linea);
            }
            if let Some(m) = self.minis.get(&ver) {
                l.volcar((tx * e).round() as i32, (ty * e).round() as i32, m.w, m.h, &m.px);
            }
            let oculta = self.oculta(i);
            if oculta {
                l.velo(tx * e, ty * e, mw * e, mh * e, t.barra, 0.55);
                o.push(Orden::Linea { x0: tx, y0: ty + mh, x1: tx + mw, y1: ty, grosor: 1., color: t.tenue, patron: Patron::Continuo });
            }
            let num = f.formar(&cara, &(i + 1).to_string());
            let color = if i == self.actual { t.acento } else if oculta { t.tenue } else { t.texto };
            o.push(Orden::Texto { x: x + 22. - num.ancho * 13., y: ty + 12., tam: 13., color, forma: num, giro: 0. });
        }
        if let Gesto::Mini { a, movida: true, .. } = self.gesto {
            let ty = y + 10. + a as f32 * s.paso - self.desp - 8.;
            o.push(Orden::Rect { x: x + 8., y: ty - 1.5, w: w - 16., h: 3., color: t.acento });
        }
        pintor.pintar(l, &o, e, 0., 0.);
        l.sacar_recorte();
        // Thumbnails of versions that no longer exist.
        if self.minis.len() > 2 * n + 64 {
            let vivas: std::collections::HashSet<u64> = (0..n).map(|i| self.ver(i)).collect();
            self.minis.retain(|v, _| vivas.contains(v));
        }
    }
    fn pintar_diapo(&mut self, l: &mut Lienzo, pintor: &mut Pintor, e: f32) {
        let s = self.sitio;
        let (sw, sh) = self.medidas();
        let ke = s.k * e;
        let (x0, y0, w, h) = (s.ox * e, s.oy * e, sw * ke, sh * ke);
        l.velo(x0 + 2. * e, y0 + 3. * e, w, h, 0, 0.2);
        l.meter_recorte(x0, y0, w, h);
        l.rect(x0, y0, w, h, 0xFFFFFF);
        let pag = match &self.hoja {
            Some(hj) => Some(hj.pagina.clone()),
            None => {
                let i = self.actual;
                let ver = self.ver(i);
                (ver >= 1).then(|| self.leidas.get(ver as usize - 1).cloned()).flatten()
            }
        };
        let Some(pag) = pag else {
            l.sacar_recorte();
            return;
        };
        let d = match self.gesto {
            Gesto::Mover { d, .. } if d != (0., 0.) => d,
            _ => (0., 0.),
        };
        let mut movidas: Vec<(usize, usize)> = if d != (0., 0.) { self.formas().iter().filter(|f| self.sel.contains(&f.id)).map(|f| f.ordenes).collect() } else { vec![] };
        movidas.sort();
        let ord = &pag.ordenes;
        let mut a = 0;
        // What is being moved, in its place in the stack and offset.
        for (i0, i1) in movidas {
            let (i0, i1) = (i0.clamp(a, ord.len()), i1.clamp(a, ord.len()));
            pintor.pintar(l, &ord[a..i0], ke, x0, y0);
            pintor.pintar(l, &ord[i0..i1], ke, x0 + d.0 * ke, y0 + d.1 * ke);
            a = i1;
        }
        pintor.pintar(l, &ord[a..], ke, x0, y0);
        // Sample text of empty placeholders, except where text is being typed.
        let escribe = self.texto.as_ref().map(|t| t.forma);
        for fv in self.formas() {
            if !fv.pista.is_empty() && Some(fv.id) != escribe {
                let dd = if self.sel.contains(&fv.id) { d } else { (0., 0.) };
                pintor.pintar(l, &fv.pista, ke, x0 + dd.0 * ke, y0 + dd.1 * ke);
            }
        }
        if d == (0., 0.) {
            let o = self.subrayado(&pag, ke / e);
            pintor.pintar(l, &o, ke, x0, y0);
        }
        l.sacar_recorte();
    }
    /// From the slide to the screen, with the shape's rotation.
    pub(in crate::interfaz) fn a_pantalla(&self, fv: Option<&FormaVista>, p: (f32, f32)) -> (f32, f32) {
        let p = match fv.filter(|f| f.giro != 0.) {
            Some(f) => girar(p, f, f.giro),
            None => p,
        };
        (self.sitio.ox + p.0 * self.sitio.k, self.sitio.oy + p.1 * self.sitio.k)
    }
    /// Marks on the slide: the selection, its handles, the cursor and the text selection.
    fn capa(&self, o: &mut Vec<Orden>, t: &Tema) {
        let s = self.sitio;
        let d = match self.gesto {
            Gesto::Mover { d, .. } => d,
            _ => (0., 0.),
        };
        let linea = |o: &mut Vec<Orden>, a: (f32, f32), b: (f32, f32), color: u32, p: Patron| o.push(Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor: 1.2, color, patron: p });
        for fv in self.formas() {
            let escribe = self.texto.as_ref().is_some_and(|x| x.forma == fv.id);
            if !self.sel.contains(&fv.id) && !escribe {
                continue;
            }
            if fv.linea && !escribe {
                // A line is taken by its ends.
                for (px, py) in self.extremos_pantalla(fv) {
                    let (px, py) = (px + d.0 * s.k, py + d.1 * s.k);
                    o.push(Orden::Rect { x: px - 4., y: py - 4., w: 8., h: 8., color: t.acento });
                    o.push(Orden::Rect { x: px - 3., y: py - 3., w: 6., h: 6., color: 0xFFFFFF });
                }
                continue;
            }
            let [x, y, w, h] = fv.caja;
            let c: Vec<(f32, f32)> = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].iter().map(|p| self.a_pantalla(Some(fv), (p.0 + d.0, p.1 + d.1))).collect();
            let patron = if escribe { Patron::Rayas } else { Patron::Continuo };
            for k in 0..4 {
                linea(o, c[k], c[(k + 1) % 4], t.acento, patron);
            }
            if !escribe && self.gesto == Gesto::Nada || matches!(self.gesto, Gesto::Mover { .. }) && !escribe {
                for (px, py) in self.asas(fv) {
                    let (px, py) = (px + d.0 * s.k, py + d.1 * s.k);
                    o.push(Orden::Rect { x: px - 4., y: py - 4., w: 8., h: 8., color: t.acento });
                    o.push(Orden::Rect { x: px - 3., y: py - 3., w: 6., h: 6., color: 0xFFFFFF });
                }
                if let Some((gx, gy)) = self.asa_giro(fv).filter(|_| self.sel.len() == 1) {
                    let (gx, gy) = (gx + d.0 * s.k, gy + d.1 * s.k);
                    let (ax, ay) = self.asas(fv)[1];
                    linea(o, (ax + d.0 * s.k, ay + d.1 * s.k), (gx, gy), t.acento, Patron::Continuo);
                    o.push(Orden::Poligono { puntos: circulo(gx, gy, 5.), color: t.acento });
                    o.push(Orden::Poligono { puntos: circulo(gx, gy, 3.5), color: 0xFFFFFF });
                }
            }
            if escribe {
                self.marcas_texto(o, fv);
            }
        }
        match self.gesto {
            Gesto::Tam { caja, id, .. } => {
                let fv = self.forma(id);
                let [x, y, w, h] = caja;
                let c: Vec<(f32, f32)> = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].iter().map(|p| self.a_pantalla(fv, *p)).collect();
                for k in 0..4 {
                    linea(o, c[k], c[(k + 1) % 4], t.acento, Patron::Rayas);
                }
            }
            Gesto::Girar { id, g, .. } => {
                if let Some(fv) = self.forma(id) {
                    let [x, y, w, h] = fv.caja;
                    let c: Vec<(f32, f32)> = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].iter().map(|p| girar(*p, fv, g)).map(|p| (s.ox + p.0 * s.k, s.oy + p.1 * s.k)).collect();
                    for k in 0..4 {
                        linea(o, c[k], c[(k + 1) % 4], t.acento, Patron::Rayas);
                    }
                }
            }
            Gesto::Marco { desde, hasta } => {
                let (a, b) = (self.a_pantalla(None, desde), self.a_pantalla(None, hasta));
                let (x, y, w, h) = (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
                o.push(Orden::Velo { x, y, w, h, color: t.acento, alfa: 0.12 });
                o.extend(dibujo::marco(x, y, w, h, 1., t.acento));
            }
            _ => {}
        }
    }
    fn marcas_texto(&self, o: &mut Vec<Orden>, fv: &FormaVista) {
        let (Some(t), Some(tv)) = (&self.texto, self.tv_actual()) else { return };
        let k = self.sitio.k;
        let (a, b) = t.rango();
        if a != b && fv.giro == 0. {
            for h in &tv.hitos {
                if h.par < a.p || h.par > b.p {
                    continue;
                }
                let lo = if h.par == a.p { a.i.max(h.ini) } else { h.ini };
                let hi = if h.par == b.p { b.i.min(h.fin) } else { h.fin };
                let resto = if h.par < b.p && hi == h.fin { h.tam * 0.3 } else { 0. };
                if lo > hi || lo == hi && resto == 0. {
                    continue;
                }
                let x0 = h.x + if lo <= h.ini { 0. } else { h.x_de(lo) };
                let x1 = h.x + h.x_de(hi) + resto;
                let p = self.a_pantalla(None, (x0, h.y));
                o.push(Orden::Velo { x: p.0, y: p.1, w: (x1 - x0) * k, h: h.h * k, color: TINTA, alfa: 0.3 });
            }
        }
        if let Some((x, y, h)) = sitio_cursor(tv, t.cur) {
            let (a, b) = (self.a_pantalla(Some(fv), (x, y)), self.a_pantalla(Some(fv), (x, y + h)));
            o.push(Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor: 1.6, color: TINTA, patron: Patron::Continuo });
        }
    }
    /// Handle to turn a shape, above its top side. Tables do not turn.
    pub(in crate::interfaz) fn asa_giro(&self, fv: &FormaVista) -> Option<(f32, f32)> {
        if !fv.celdas.is_empty() || fv.linea || self.texto.is_some() {
            return None;
        }
        let [x, y, w, _] = fv.caja;
        Some(self.a_pantalla(Some(fv), (x + w / 2., y - 22. / self.sitio.k.max(0.01))))
    }
    /// Order of the effects of each animated shape, as Impress shows them while editing.
    fn insignias(&mut self, o: &mut Vec<Orden>, f: &mut Fuentes, t: &Tema) {
        if self.editor.is_none() {
            return;
        }
        let efectos = self.efectos_vistos().to_vec();
        if efectos.is_empty() {
            return;
        }
        let cara = f.buscar("Carlito", false, false);
        let mut puestas: Vec<(u32, f32)> = vec![];
        for (id, clic, salida) in efectos {
            let Some(fv) = self.forma(id) else { continue };
            let (x, y) = self.a_pantalla(None, (fv.caja[0], fv.caja[1]));
            let dx = puestas.iter().filter(|p| p.0 == id).map(|p| p.1).sum::<f32>();
            let forma = f.formar(&cara, &(clic + 1).to_string());
            let w = forma.ancho * 11. + 8.;
            let (bx, by) = (x - w - 3. - dx, y);
            o.push(Orden::Rect { x: bx, y: by, w, h: 15., color: if salida { 0xC0504D } else { t.acento } });
            o.push(Orden::Texto { x: bx + 4., y: by + 11.5, tam: 11., color: 0xFFFFFF, forma, giro: 0. });
            puestas.push((id, w + 2.));
        }
    }
    /// Handles of a shape, on screen: corners and sides in clockwise order.
    pub(in crate::interfaz) fn asas(&self, fv: &FormaVista) -> [(f32, f32); 8] {
        let [x, y, w, h] = fv.caja;
        let p = [(x, y), (x + w / 2., y), (x + w, y), (x + w, y + h / 2.), (x + w, y + h), (x + w / 2., y + h), (x, y + h), (x, y + h / 2.)];
        p.map(|q| self.a_pantalla(Some(fv), q))
    }
}

/// A small circle as a polygon.
fn circulo(x: f32, y: f32, r: f32) -> Vec<(f32, f32)> {
    (0..16).map(|k| (k as f32 * std::f32::consts::TAU / 16.).sin_cos()).map(|(s, c)| (x + r * c, y + r * s)).collect()
}
/// Rotates a point around the centre of the shape.
pub(in crate::interfaz) fn girar(p: (f32, f32), f: &FormaVista, grados: f32) -> (f32, f32) {
    let [x, y, w, h] = f.caja;
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let (s, c) = grados.to_radians().sin_cos();
    let (dx, dy) = (p.0 - cx, p.1 - cy);
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}
/// Where the cursor goes: x, top and height, in slide points.
pub(in crate::interfaz) fn sitio_cursor(tv: &presentacion::TextoVista, pos: PosT) -> Option<(f32, f32, f32)> {
    let hs = || tv.hitos.iter().filter(|h| h.par == pos.p);
    let h = hs().find(|h| h.ini <= pos.i && pos.i < h.fin).or_else(|| hs().filter(|h| h.fin <= pos.i).last()).or_else(|| hs().next())?;
    let x = h.x + if pos.i <= h.ini { 0. } else { h.x_de(pos.i) };
    Some((x, h.y, h.h))
}
/// Layout of the notes when not typing in them, the same as the field's.
fn caja_notas(s: &str, n: Caja, cara: &Arc<dibujo::Cara>) -> Caja {
    let paso = cara.alto() * TAM_NOTAS;
    let una = !s.contains('\n');
    [n[0] + 12., n[1] + 8., n[2] - 24., if una { paso } else { (n[3] - 14.).max(paso) }]
}
pub(in crate::interfaz) fn byte_en_notas(s: &str, n: Caja, x: f32, y: f32, f: &mut Fuentes) -> usize {
    let cara = f.buscar("Carlito", false, false);
    let c = caja_notas(s, n, &cara);
    let paso = cara.alto() * TAM_NOTAS;
    let y0 = if s.contains('\n') { c[1] + 1. } else { c[1] };
    let l = ((y - y0) / paso).floor().max(0.) as usize;
    let mut ini = 0;
    let lineas: Vec<&str> = s.split('\n').collect();
    for (k, t) in lineas.iter().enumerate() {
        if k == l.min(lineas.len() - 1) {
            return ini + f.formar(&cara, t).byte_en((x - c[0]) / TAM_NOTAS).min(t.len());
        }
        ini += t.len() + 1;
    }
    s.len()
}

impl App {
    /// Speaker notes below the slide.
    pub(in crate::interfaz) fn sobre_laminas(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let Some(v) = self.laminas() else { return };
        if v.en_patron() {
            return self.barra_patron(o, t);
        }
        let n = v.sitio.notas;
        if n[3] < 10. {
            return;
        }
        let i = v.actual;
        let campo = v.notas_campo.clone();
        let texto = match &campo {
            Some(c) => c.texto.clone(),
            None => v.notas_de(i),
        };
        o.push(Orden::Rect { x: n[0], y: n[1], w: n[2], h: n[3], color: t.campo });
        o.push(Orden::Rect { x: n[0], y: n[1], w: n[2], h: 1., color: t.linea });
        let cara = self.fuentes.buscar("Carlito", false, false);
        let c = caja_notas(&texto, n, &cara);
        match campo {
            Some(k) => {
                o.extend(dibujo::marco(n[0] + 2., n[1] + 2., n[2] - 4., n[3] - 4., 1.5, t.acento));
                let e = self.pintar_campo(o, &k, c, &cara, TAM_NOTAS, t.texto, t);
                self.subrayar_campo(o, &k.texto, &e, Some(k.cur), Some(i));
                self.escritos.push((Cual::Notas, e));
                self.zonas.push((n, Accion::Campo(Cual::Notas)));
            }
            None => {
                if texto.is_empty() {
                    self.rotulo(o, "Haga clic para añadir notas", c[0], c[1] + c[3].min(cara.alto() * TAM_NOTAS) / 2., TAM_NOTAS, t.tenue, false);
                } else {
                    let paso = cara.alto() * TAM_NOTAS;
                    let y0 = if texto.contains('\n') { c[1] + 1. } else { c[1] };
                    o.push(Orden::Recorte { x: n[0], y: n[1] + 1., w: n[2], h: n[3] - 1. });
                    for (l, s) in texto.split('\n').enumerate() {
                        let base = y0 + l as f32 * paso + (cara.ascenso + cara.entrelinea) * TAM_NOTAS;
                        if base > n[1] + n[3] + paso {
                            break;
                        }
                        let forma = self.fuentes.formar(&cara, s);
                        o.push(Orden::Texto { x: c[0], y: base, tam: TAM_NOTAS, color: t.texto, forma, giro: 0. });
                    }
                    let e = barra::Escrito { caja: [c[0], n[1] + 1., n[2], n[3] - 1.], dx: 0., y0, paso, tam: TAM_NOTAS, cara: cara.clone() };
                    self.subrayar_campo(o, &texto, &e, None, Some(i));
                    o.push(Orden::FinRecorte);
                }
                self.zonas.push((n, Accion::Proyector(Op::Notas)));
            }
        }
    }
    /// Format bar of presentations.
    pub(in crate::interfaz) fn barra_laminas(&mut self, o: &mut Vec<Orden>, aw: f32, t: &Tema) {
        use barra::Icono;
        let y = ALTO_PEST + ALTO_BARRA;
        let alto = barra::ALTO_FORMATO;
        o.push(Orden::Rect { x: 0., y, w: aw, h: alto, color: t.barra });
        o.push(Orden::Rect { x: 0., y: y + alto - 1. / self.e, w: aw, h: 1. / self.e, color: t.linea });
        let Some(v) = self.laminas() else { return };
        let e = v.aspecto();
        let m = y + alto / 2.;
        enum B {
            I(Icono, bool, Accion),
            T(&'static str, bool, Accion),
            L(String, f32, Accion),
            Raya,
        }
        use B::*;
        let p = Accion::Proyector;
        let tam = if e.tam > 0. { format!("{}", (e.tam * 10.).round() / 10.).replace('.', ",") } else { String::new() };
        let v = vec![
            I(Icono::Deshacer, false, Accion::Deshacer),
            I(Icono::Rehacer, false, Accion::Rehacer),
            Raya,
            L("Nueva".into(), 66., p(Op::MenuNueva)),
            L("Insertar".into(), 78., p(Op::MenuInsertar)),
            Raya,
            L(e.fuente.clone(), 112., Accion::MenuFuentes),
            T("−", false, Accion::Tam(-1)),
            L(tam, 44., Accion::MenuTam),
            T("+", false, Accion::Tam(1)),
            Raya,
            T("N", e.negrita, Accion::Negrita),
            T("K", e.cursiva, Accion::Cursiva),
            T("S", e.subrayado, Accion::Subrayado),
            I(Icono::Letra(e.color), false, Accion::MenuColor(false)),
            I(Icono::Relleno(None), false, Accion::MenuColor(true)),
            L("Contorno".into(), 86., p(Op::MenuContorno)),
            Raya,
            I(Icono::Izquierda, e.alin == 0, Accion::AlinH(0)),
            I(Icono::Centro, e.alin == 1, Accion::AlinH(1)),
            I(Icono::Derecha, e.alin == 2, Accion::AlinH(2)),
            I(Icono::Justificar, e.alin == 3, Accion::AlinH(3)),
            Raya,
            I(Icono::Vinetas, e.lista == 1, Accion::ListaTexto(false)),
            I(Icono::Numeros, e.lista == 2, Accion::ListaTexto(true)),
            I(Icono::Sangria(false), false, Accion::Sangria(-1)),
            I(Icono::Sangria(true), false, Accion::Sangria(1)),
            Raya,
            L("Organizar".into(), 90., p(Op::MenuOrden)),
            L("Diseño".into(), 72., p(Op::MenuDiseno)),
            L("Animación".into(), 94., p(Op::MenuAnimacion)),
            L("Transición".into(), 94., p(Op::MenuTransicion)),
            L("Presentación".into(), 108., p(Op::Extra(super::OpX::MenuShow))),
            L(trf!("Ver {}%", (v.zoom() * 100.).round()), 86., p(Op::MenuVer)),
        ];
        // The menus at the end that do not fit go into a "»" menu.
        let fin = v.len() - super::patron::MENUS_FIN.len();
        let anchos: Vec<f32> = v[fin..].iter().map(|b| if let L(_, w, _) = b { *w + 2. } else { 0. }).collect();
        let mut x = 6.;
        for (k, b) in v.into_iter().enumerate() {
            if k >= fin {
                let quedan: f32 = anchos[k - fin..].iter().sum();
                if x + quedan > aw - 6. && x + anchos[k - fin] + 34. > aw - 6. {
                    let a = p(Op::Patron(super::OpP::Mas((anchos.len() - (k - fin)) as u8)));
                    let c = self.casilla(o, x, 30., false, a, t);
                    self.rotulo(o, "»", c[0] + 15., m, 16., t.texto, true);
                    break;
                }
            }
            if x > aw - 30. {
                break;
            }
            let (c, a) = match b {
                Raya => {
                    o.push(Orden::Rect { x: x + 3., y: y + 8., w: 1. / self.e, h: alto - 16., color: t.linea });
                    x += 7.;
                    continue;
                }
                I(i, activo, a) => {
                    let c = self.casilla(o, x, 28., activo, a, t);
                    let gris = a == Accion::Deshacer && !e.puede.0 || a == Accion::Rehacer && !e.puede.1;
                    self.icono(o, i, c[0] + 14., m, if gris { t.linea } else { t.texto }, t);
                    x += 29.;
                    (c, a)
                }
                T(s, activo, a) => {
                    let s = super::super::barra::letra_de_formato(s, a);
                    let w = (self.ancho(s, TAM, false) + 14.).max(26.);
                    let c = self.casilla(o, x, w, activo, a, t);
                    if matches!(a, Accion::Negrita | Accion::Cursiva) {
                        let cara = self.fuentes.buscar("Carlito", a == Accion::Negrita, a == Accion::Cursiva);
                        let forma = self.fuentes.formar(&cara, s);
                        o.push(Orden::Texto { x: c[0] + (w - forma.ancho * 15.) / 2., y: m + 5., tam: 15., color: t.texto, forma, giro: 0. });
                    } else {
                        self.rotulo(o, s, c[0] + w / 2., m, 15., t.texto, true);
                        if a == Accion::Subrayado {
                            o.push(Orden::Linea { x0: c[0] + w / 2. - 5., y0: m + 8., x1: c[0] + w / 2. + 5., y1: m + 8., grosor: 1.3, color: t.texto, patron: Patron::Continuo });
                        }
                    }
                    x += w + 1.;
                    (c, a)
                }
                L(s, w, a) => {
                    let c = self.casilla(o, x, w, false, a, t);
                    o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1. / self.e, t.linea));
                    if super::super::barra::de_documento(Some(a)) {
                        self.recortado_crudo(o, &s, x + 6., m, w - 20., TAM, t.texto);
                    } else {
                        self.recortado(o, &s, x + 6., m, w - 20., TAM, t.texto);
                    }
                    let fx = x + w - 9.;
                    for (a0, b0) in [((fx - 3., m - 1.5), (fx, m + 1.5)), ((fx, m + 1.5), (fx + 3., m - 1.5))] {
                        o.push(Orden::Linea { x0: a0.0, y0: a0.1, x1: b0.0, y1: b0.1, grosor: 1.3, color: t.tenue, patron: Patron::Continuo });
                    }
                    x += w + 2.;
                    (c, a)
                }
            };
            if let Accion::Proyector(op) = a {
                if dentro(c, self.raton.0, self.raton.1) {
                    self.ayuda = Some((ayuda_op(op), c[0], c[1] + c[3]));
                }
            }
        }
    }
}
