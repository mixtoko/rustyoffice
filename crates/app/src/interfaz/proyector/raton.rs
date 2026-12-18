//! Mouse and keyboard in the presentation editing view.
use super::pintar::{girar, sitio_cursor};
use super::*;

/// The rotation handle, after the eight sizing ones.
const ASA_GIRO: u8 = 8;
/// Arrow key step, in points: 0.1 inch, or one point with Ctrl or Alt.
const PASO: f32 = 7.2;

impl VistaLaminas {
    pub(in crate::interfaz) fn a_diapo(&self, x: f32, y: f32) -> (f32, f32) {
        let s = self.sitio;
        ((x - s.ox) / s.k, (y - s.oy) / s.k)
    }
    /// Thumbnail under the mouse.
    pub(in crate::interfaz) fn mini_en(&self, x: f32, y: f32) -> Option<usize> {
        let s = self.sitio;
        if !dentro(s.panel, x, y) || s.paso <= 0. {
            return None;
        }
        let q = y - s.panel[1] - 10. + self.desp;
        let i = (q / s.paso).floor();
        (i >= 0. && (i as usize) < self.num() && q - i * s.paso <= s.mini.1 + 4.).then_some(i as usize)
    }
    /// Nearest gap between thumbnails, to drop one.
    fn hueco_en(&self, y: f32) -> usize {
        let s = self.sitio;
        let q = y - s.panel[1] - 10. + self.desp + s.paso / 2.;
        ((q / s.paso).floor().max(0.) as usize).min(self.num())
    }
    /// Topmost shape under a point of the slide.
    pub(in crate::interfaz) fn forma_en(&self, sx: f32, sy: f32) -> Option<u32> {
        let tol = 4. / self.sitio.k.max(0.01);
        self.formas().iter().rev().find(|f| encima(f, sx, sy, tol)).map(|f| f.id)
    }
    /// Handle of the selection under the mouse.
    pub(in crate::interfaz) fn asa_en(&self, x: f32, y: f32) -> Option<(u32, u8)> {
        if self.sel.len() != 1 || self.texto.is_some() {
            return None;
        }
        // Lines are moved by their ends, not by a box.
        let f = self.forma(self.sel[0]).filter(|f| !f.linea)?;
        if self.asa_giro(f).is_some_and(|p| (p.0 - x).abs() <= 7. && (p.1 - y).abs() <= 7.) {
            return Some((f.id, ASA_GIRO));
        }
        let k = self.asas(f).iter().position(|p| (p.0 - x).abs() <= 6. && (p.1 - y).abs() <= 6.)?;
        Some((f.id, k as u8))
    }
    pub fn cursor(&self, x: f32, y: f32) -> Cursor {
        if self.extra.modo == Modo::Outline {
            return Cursor::Texto;
        }
        if !matches!(self.extra.modo, Modo::Normal | Modo::NotesPage) {
            return if self.mini_rejilla(x, y).is_some() { Cursor::Mano } else { Cursor::Flecha };
        }
        if !dentro(self.sitio.lienzo, x, y) {
            return Cursor::Flecha;
        }
        if self.herramienta().is_some() {
            return Cursor::Cruz;
        }
        if self.agarre_en(x, y).is_some() {
            return Cursor::Cruz;
        }
        if let Some((_, a)) = self.asa_en(x, y) {
            return if a == ASA_GIRO { Cursor::Mano } else if a % 4 == 1 { Cursor::Alto } else if a % 4 == 3 { Cursor::Ancho } else { Cursor::Cruz };
        }
        let (sx, sy) = self.a_diapo(x, y);
        if let Some(t) = &self.texto {
            if self.forma(t.forma).is_some_and(|f| encima(f, sx, sy, 0.)) {
                return Cursor::Texto;
            }
        }
        match self.forma_en(sx, sy).and_then(|id| self.forma(id)) {
            Some(f) if !f.pista.is_empty() => Cursor::Texto,
            Some(_) => Cursor::Mano,
            None => Cursor::Flecha,
        }
    }
    /// Text position under a point of the slide.
    pub(in crate::interfaz) fn pos_en(&self, id: u32, sx: f32, sy: f32) -> PosT {
        let Some(f) = self.forma(id) else { return PosT::default() };
        // In a table, the cell being written in, or the one under the point.
        let tv = match self.texto.as_ref().filter(|t| t.forma == id) {
            Some(t) => self.tv_de(id, t.cuerpo),
            None => self.celda_en(id, sx, sy).map(|c| &c.texto).or(f.texto.as_ref()),
        };
        let Some(tv) = tv else { return PosT::default() };
        let (sx, sy) = if f.giro != 0. { girar((sx, sy), f, -f.giro) } else { (sx, sy) };
        let lejos = |h: &presentacion::Hito| if sy < h.y { h.y - sy } else if sy > h.y + h.h { sy - h.y - h.h } else { 0. };
        let Some(m) = tv.hitos.iter().min_by(|a, b| lejos(a).total_cmp(&lejos(b))) else { return PosT::default() };
        let fila: Vec<&presentacion::Hito> = tv.hitos.iter().filter(|h| h.par == m.par && h.linea == m.linea).collect();
        for h in &fila {
            if sx < h.x + h.forma.ancho * h.tam {
                return PosT { p: h.par, i: if sx <= h.x { h.ini } else { h.byte_en(sx - h.x).min(h.fin) } };
            }
        }
        PosT { p: m.par, i: fila.iter().map(|h| h.fin).max().unwrap_or(0) }
    }
    /// Starts typing in a shape.
    pub(in crate::interfaz) fn escribir_en(&mut self, id: u32, pos: Option<PosT>, fin: PosT) {
        let Some(tv) = self.forma(id).and_then(|f| f.texto.clone().or_else(|| f.celdas.first().map(|c| c.texto.clone()))) else { return };
        let p = pos.unwrap_or(fin);
        self.sel = vec![id];
        self.texto = Some(EnTexto { forma: id, cuerpo: tv.cuerpo, cur: p, ancla: p, pendiente: vec![], x: None });
    }
}
/// Whether a point falls inside the shape, taking its rotation into account.
fn encima(f: &FormaVista, sx: f32, sy: f32, tol: f32) -> bool {
    if f.linea {
        // Near the segment, not anywhere in its box.
        let [a, b] = super::trazo::extremos(f);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0. { (((sx - a.0) * dx + (sy - a.1) * dy) / l2).clamp(0., 1.) } else { 0. };
        return (sx - a.0 - t * dx).hypot(sy - a.1 - t * dy) <= tol * 1.5;
    }
    let (x, y) = if f.giro != 0. { girar((sx, sy), f, -f.giro) } else { (sx, sy) };
    let [a, b, w, h] = f.caja;
    let t = if f.linea { tol * 1.5 } else { tol };
    x >= a - t && x <= a + w + t && y >= b - t && y <= b + h + t
}
/// New box when dragging a handle. With Shift, the corners keep the aspect ratio.
fn redimensionar(c: [f32; 4], asa: u8, d: (f32, f32), mayus: bool) -> [f32; 4] {
    let [mut x0, mut y0, w, h] = c;
    let (mut x1, mut y1) = (x0 + w, y0 + h);
    let (izq, der, arr, aba) = (matches!(asa, 0 | 6 | 7), matches!(asa, 2 | 3 | 4), matches!(asa, 0..=2), matches!(asa, 4..=6));
    if izq {
        x0 += d.0;
    }
    if der {
        x1 += d.0;
    }
    if arr {
        y0 += d.1;
    }
    if aba {
        y1 += d.1;
    }
    if mayus && asa % 2 == 0 && w > 0. && h > 0. {
        let (nw, nh) = ((x1 - x0).abs(), (y1 - y0).abs());
        let k = (nw / w).max(nh / h);
        let (nw, nh) = (w * k, h * k);
        if izq {
            x0 = x1 - nw;
        } else {
            x1 = x0 + nw;
        }
        if arr {
            y0 = y1 - nh;
        } else {
            y1 = y0 + nh;
        }
    }
    let (a, b) = (x0.min(x1), y0.min(y1));
    [a, b, (x1 - x0).abs().max(1.), (y1 - y0).abs().max(if h <= 0. { 0. } else { 1. })]
}
/// Neighbouring letter in a text, or the start or end of the word.
fn vecino(t: &str, i: usize, d: i32, palabra: bool) -> usize {
    let letra = |c: char| c.is_alphanumeric() || c == '_';
    let i = i.min(t.len());
    if d < 0 {
        let mut v = t[..i].char_indices().rev().peekable();
        let Some((mut p, _)) = v.next() else { return 0 };
        if palabra {
            let mut dentro = t[p..].starts_with(letra);
            for (q, c) in v {
                if dentro && !letra(c) {
                    break;
                }
                dentro |= letra(c);
                p = q;
            }
        }
        p
    } else {
        let mut v = t[i..].char_indices().map(|(p, c)| (p + i, c));
        let Some((p, c)) = v.next() else { return t.len() };
        if !palabra {
            return p + c.len_utf8();
        }
        let mut fuera = !letra(c);
        for (q, c) in v {
            if fuera && letra(c) {
                return q;
            }
            fuera |= !letra(c);
        }
        t.len()
    }
}

impl App {
    fn vista_laminas(&mut self) -> Option<(&mut VistaLaminas, &mut Fuentes)> {
        let f = &mut self.fuentes;
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Laminas(v)) => Some((v, f)),
            _ => None,
        }
    }
    pub(in crate::interfaz) fn pulsar_laminas(&mut self, x: f32, y: f32, m: Mods, veces: u32) -> Option<Orden2> {
        if self.pulsar_modo(x, y, veces).is_some() {
            return None;
        }
        let (v, _) = self.vista_laminas()?;
        let s = v.sitio;
        if let Err(e) = v.dejar_notas() {
            self.anotar(e);
        }
        let (v, _) = self.vista_laminas()?;
        if dentro(s.panel, x, y) {
            v.foco_panel = true;
            if let Some(i) = v.mini_en(x, y) {
                if let Err(e) = v.ir(i) {
                    self.anotar(e);
                }
                let (v, _) = self.vista_laminas()?;
                v.gesto = Gesto::Mini { de: i, a: i, movida: false };
                self.arrastre = Arrastre::Proyector;
            }
            return None;
        }
        v.foco_panel = false;
        if !dentro(s.lienzo, x, y) {
            return None;
        }
        if let Err(e) = self.preparar_laminas() {
            self.anotar(e);
            return None;
        }
        self.arrastre = Arrastre::Proyector;
        let (v, f) = self.vista_laminas()?;
        v.asegurar(f);
        let (sx, sy) = v.a_diapo(x, y);
        // While typing: the cursor is placed or text is selected.
        if let Some(t) = v.texto.clone() {
            // Another cell of the same table.
            if let Some(c) = v.celda_en(t.forma, sx, sy).filter(|c| c.texto.cuerpo != t.cuerpo && v.forma(t.forma).is_some_and(|f| encima(f, sx, sy, 2.))).map(|c| c.texto.cuerpo) {
                if let Some(e) = &mut v.editor {
                    e.cerrar_grupo();
                }
                v.escribir_celda(t.forma, c, PosT::default());
            }
            let t = v.texto.clone()?;
            if v.forma(t.forma).is_some_and(|f| encima(f, sx, sy, 2.)) {
                let pos = v.pos_en(t.forma, sx, sy);
                let i = v.actual;
                if let Some(e) = &mut v.editor {
                    e.cerrar_grupo();
                }
                let par = if veces >= 2 { v.editor.as_mut().map(|e| e.logico(i, t.cuerpo, pos.p)) } else { None };
                if let Some(x) = &mut v.texto {
                    x.pendiente.clear();
                    x.x = None;
                    match par {
                        Some(s) if veces == 2 => {
                            let a = vecino(&s, (pos.i + 1).min(s.len()), -1, true);
                            let b = vecino(&s, pos.i, 1, true);
                            let b = s[..b].trim_end().len().max(a);
                            (x.ancla, x.cur) = (PosT { p: pos.p, i: a }, PosT { p: pos.p, i: b });
                        }
                        Some(s) => (x.ancla, x.cur) = (PosT { p: pos.p, i: 0 }, PosT { p: pos.p, i: s.len() }),
                        None => {
                            x.cur = pos;
                            if !m.mayus {
                                x.ancla = pos;
                            }
                        }
                    }
                }
                v.gesto = Gesto::Texto;
                return None;
            }
            v.dejar_texto();
        }
        if v.herramienta().is_some() {
            self.pulsar_herramienta(sx, sy);
            return None;
        }
        if let Some(g) = v.agarre_en(x, y) {
            v.gesto = g;
            return None;
        }
        if let Some((id, asa)) = v.asa_en(x, y) {
            if asa == ASA_GIRO {
                let g = v.forma(id).map_or(0., |f| f.giro);
                v.gesto = Gesto::Girar { id, g0: g, g, mayus: m.mayus };
                return None;
            }
            let c = v.forma(id).map_or([0.; 4], |f| f.caja);
            v.gesto = Gesto::Tam { id, asa, caja0: c, caja: c, desde: (sx, sy), mayus: m.mayus };
            return None;
        }
        match v.forma_en(sx, sy) {
            Some(id) => {
                if m.mayus {
                    match v.sel.iter().position(|x| *x == id) {
                        Some(k) => {
                            v.sel.remove(k);
                        }
                        None => v.sel.push(id),
                    }
                    v.gesto = Gesto::Nada;
                    return None;
                }
                let f = v.forma(id)?;
                let vacio = !f.pista.is_empty();
                let ya = v.sel == [id];
                let celda = v.celda_en(id, sx, sy).map(|c| c.texto.cuerpo);
                if let Some(c) = celda.filter(|_| ya || veces >= 2) {
                    v.escribir_celda(id, c, PosT::default());
                    let pos = v.pos_en(id, sx, sy);
                    v.escribir_celda(id, c, pos);
                    v.gesto = Gesto::Texto;
                    return None;
                }
                if f.texto.is_some() && (vacio || veces >= 2) {
                    let pos = v.pos_en(id, sx, sy);
                    v.escribir_en(id, Some(pos), pos);
                    v.gesto = Gesto::Texto;
                    return None;
                }
                let escribir = (ya && f.texto.is_some()).then_some(id);
                if !v.sel.contains(&id) {
                    v.sel = vec![id];
                }
                v.gesto = Gesto::Mover { desde: (sx, sy), d: (0., 0.), mayus: false, escribir };
            }
            None => {
                v.sel.clear();
                v.gesto = Gesto::Marco { desde: (sx, sy), hasta: (sx, sy) };
            }
        }
        None
    }
    pub(in crate::interfaz) fn arrastrar_laminas(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        if let Some(r) = self.arrastrar_modo(x, y) {
            return r;
        }
        let quieto = (x - self.pulsado.0).abs() < 3. && (y - self.pulsado.1).abs() < 3.;
        let Some((v, _)) = self.vista_laminas() else { return (false, Cursor::Flecha) };
        let (sx, sy) = v.a_diapo(x, y);
        let c = match v.gesto.clone() {
            Gesto::Mover { desde, mayus, escribir, .. } => {
                let d = if quieto { (0., 0.) } else { (sx - desde.0, sy - desde.1) };
                // With Shift, only horizontally or vertically.
                let d = if mayus { if d.0.abs() > d.1.abs() { (d.0, 0.) } else { (0., d.1) } } else { d };
                let d = v.ajustar_delta(v.sel.first().and_then(|id| v.forma(*id)).map(|f| f.caja), d);
                v.gesto = Gesto::Mover { desde, d, mayus, escribir };
                Cursor::Mano
            }
            Gesto::Tam { id, asa, caja0, desde, mayus, .. } => {
                let caja = v.ajustar_caja(redimensionar(caja0, asa, (sx - desde.0, sy - desde.1), mayus), asa);
                v.gesto = Gesto::Tam { id, asa, caja0, caja, desde, mayus };
                Cursor::Cruz
            }
            Gesto::Marco { desde, .. } => {
                v.gesto = Gesto::Marco { desde, hasta: (sx, sy) };
                Cursor::Flecha
            }
            Gesto::Texto => {
                if let Some(id) = v.texto.as_ref().map(|t| t.forma) {
                    let p = v.pos_en(id, sx, sy);
                    if let Some(t) = &mut v.texto {
                        t.cur = p;
                    }
                }
                Cursor::Texto
            }
            Gesto::Mini { de, movida, .. } => {
                let a = v.hueco_en(y);
                v.gesto = Gesto::Mini { de, a, movida: movida || !quieto };
                Cursor::Mano
            }
            Gesto::Girar { id, g0, mayus, .. } => {
                if let Some(f) = v.forma(id) {
                    let [fx, fy, fw, fh] = f.caja;
                    let (cx, cy) = (fx + fw / 2., fy + fh / 2.);
                    // Clockwise from straight up, as PowerPoint counts it.
                    let mut g = (sx - cx).atan2(cy - sy).to_degrees().rem_euclid(360.);
                    // Shift, or the grid of a drawing, turns in steps of 15 degrees.
                    let quince = mayus || v.rejilla();
                    let paso = if quince { 15. } else { 1. };
                    g = (g / paso).round() * paso;
                    if !quince {
                        // Square angles hold a little.
                        let r = (g / 90.).round() * 90.;
                        if (g - r).abs() <= 3. {
                            g = r;
                        }
                    }
                    v.gesto = Gesto::Girar { id, g0, g: g.rem_euclid(360.), mayus };
                }
                Cursor::Mano
            }
            Gesto::Nada => Cursor::Flecha,
            Gesto::Crear { .. } | Gesto::Libre { .. } | Gesto::Extremo { .. } => self.arrastrar_dibujo(sx, sy),
        };
        (true, c)
    }
    pub(in crate::interfaz) fn soltar_laminas(&mut self, _x: f32, _y: f32) -> Option<Orden2> {
        let (v, _) = self.vista_laminas()?;
        let g = std::mem::take(&mut v.gesto);
        match g {
            Gesto::Mover { d: (0., 0.), escribir: Some(id), desde, .. } => {
                // Second click on a selected shape: the cursor goes where it was clicked.
                let pos = v.pos_en(id, desde.0, desde.1);
                v.escribir_en(id, Some(pos), pos);
            }
            Gesto::Mover { d, .. } if d != (0., 0.) => {
                let cajas: Vec<(u32, [f32; 4])> = v.sel.iter().filter_map(|id| v.forma(*id)).map(|f| (f.id, [f.caja[0] + d.0, f.caja[1] + d.1, f.caja[2], f.caja[3]])).collect();
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_cajas(v.actual, &cajas));
            }
            Gesto::Girar { id, g0, g, .. } if (g - g0).abs() > 0.01 => {
                let caja = v.forma(id).map_or([0.; 4], |f| f.caja);
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.girar_formas(v.actual, &[(id, caja, g)]));
            }
            Gesto::Tam { id, caja, caja0, .. } if caja != caja0 => {
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_cajas(v.actual, &[(id, caja)]));
            }
            Gesto::Marco { desde, hasta } => {
                let (x0, y0, x1, y1) = (desde.0.min(hasta.0), desde.1.min(hasta.1), desde.0.max(hasta.0), desde.1.max(hasta.1));
                if x1 - x0 > 2. || y1 - y0 > 2. {
                    v.sel = v.formas().iter().filter(|f| f.caja[0] >= x0 && f.caja[1] >= y0 && f.caja[0] + f.caja[2] <= x1 && f.caja[1] + f.caja[3] <= y1).map(|f| f.id).collect();
                }
            }
            Gesto::Mini { de, a, movida: true } if a != de && a != de + 1 => {
                let destino = if a > de { a - 1 } else { a };
                self.en_laminas(|v, _| {
                    v.editor.as_mut().ok_or("no se puede editar")?.mover_diapositiva(de, destino)?;
                    v.actual = destino;
                    Ok(())
                });
            }
            g @ (Gesto::Crear { .. } | Gesto::Libre { .. } | Gesto::Extremo { .. }) => self.soltar_dibujo(g),
            _ => {}
        }
        None
    }
    pub(in crate::interfaz) fn rueda_laminas(&mut self, dx: f64, dy: f64) {
        if self.rueda_modo(dx, dy).is_some() {
            return;
        }
        let (x, y) = self.raton;
        let Some((v, _)) = self.vista_laminas() else { return };
        if dentro(v.sitio.lienzo, x, y) && v.rodar_zoom(dx as f32, dy as f32) {
            return;
        }
        if dentro(v.sitio.panel, x, y) {
            v.desp = (v.desp + dy as f32).max(0.);
        } else if dentro(v.sitio.lienzo, x, y) && dy.abs() > 0. {
            // The wheel moves between slides, as on the Impress canvas.
            let i = v.actual as i64 + dy.signum() as i64;
            if i >= 0 {
                if let Err(e) = v.ir(i as usize) {
                    self.anotar(e);
                }
            }
        }
    }
    /// Layout for a new slide after the current one: after the title slide, the content one.
    fn diseno_siguiente(&mut self) -> u8 {
        let Some((v, _)) = self.vista_laminas() else { return 0 };
        let i = v.actual;
        let Some(e) = &mut v.editor else { return 1 };
        match e.diseno_de(i) {
            Some(0) | None if e.disenos().len() > 1 => 1,
            Some(k) => k as u8,
            None => 0,
        }
    }
    pub(in crate::interfaz) fn tecla_laminas(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> bool {
        if let Some(r) = self.outline_key(k, m, texto).filter(|r| *r || !m.ctrl) {
            return r;
        }
        // In the sorter, Ctrl shortcuts (new slide, duplicate) still work.
        if let Some(r) = self.tecla_modo(k) {
            if r || !m.ctrl {
                return r;
            }
        }
        let Some((v, _)) = self.vista_laminas() else { return false };
        if let Some(c) = &mut v.notas_campo {
            match k {
                Tecla::Esc => {
                    if let Err(e) = v.dejar_notas() {
                        self.anotar(e);
                    }
                }
                Tecla::Intro => c.insertar("\n"),
                Tecla::Tab => c.insertar("\t"),
                _ => {
                    c.tecla(k, m, texto);
                    if !m.ctrl && !m.alt {
                        self.autocorregir_notas(texto.unwrap_or(""));
                    }
                }
            }
            return true;
        }
        if m.ctrl {
            match k {
                Tecla::Letra('m') => {
                    if self.preparar_laminas().is_ok() {
                        let d = self.diseno_siguiente();
                        self.op_proyector(Op::Nueva(d));
                    }
                    return true;
                }
                Tecla::Letra('d') => {
                    let (v, _) = self.vista_laminas().expect("vista");
                    if v.sel.is_empty() || v.texto.is_some() {
                        self.op_proyector(Op::Duplicar);
                    } else if let Some(Orden2::Copiar(s)) = self.copiar_laminas_d() {
                        self.pegar_laminas(&s);
                    }
                    return true;
                }
                _ => {}
            }
        }
        let (v, _) = self.vista_laminas().expect("vista");
        if v.texto.is_some() {
            return self.tecla_texto(k, m, texto);
        }
        if !v.sel.is_empty() {
            let paso = if m.ctrl || m.alt { 1. } else { PASO };
            let d = match k {
                Tecla::Izq => Some((-paso, 0.)),
                Tecla::Der => Some((paso, 0.)),
                Tecla::Arr => Some((0., -paso)),
                Tecla::Aba => Some((0., paso)),
                _ => None,
            };
            if let Some(d) = d {
                let cajas: Vec<(u32, [f32; 4])> = v.sel.iter().filter_map(|id| v.forma(*id)).map(|f| (f.id, [f.caja[0] + d.0, f.caja[1] + d.1, f.caja[2], f.caja[3]])).collect();
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_cajas(v.actual, &cajas));
                return true;
            }
            match k {
                Tecla::Supr | Tecla::Borrar => {
                    self.op_proyector(Op::BorrarFormas);
                }
                Tecla::Esc => v.sel.clear(),
                Tecla::Tab => {
                    let f = v.formas();
                    if !f.is_empty() {
                        let k = f.iter().position(|x| Some(&x.id) == v.sel.last()).map_or(0, |k| k as i64 + if m.mayus { -1 } else { 1 });
                        let id = f[k.rem_euclid(f.len() as i64) as usize].id;
                        v.sel = vec![id];
                    }
                }
                Tecla::Intro | Tecla::F2 => {
                    let Some(id) = v.sel.first().copied() else { return true };
                    let i = v.actual;
                    let Some(tv) = v.forma(id).and_then(|f| f.texto.clone().or_else(|| f.celdas.first().map(|c| c.texto.clone()))) else { return true };
                    let fin = v.editor.as_mut().map(|e| e.fin_texto(i, tv.cuerpo)).unwrap_or_default();
                    v.escribir_en(id, None, fin);
                    // Enter selects all the text, as in PowerPoint.
                    if k == Tecla::Intro {
                        if let Some(t) = &mut v.texto {
                            t.ancla = PosT::default();
                        }
                    }
                }
                Tecla::Letra(_) if !m.ctrl && !m.alt => {
                    let Some(id) = v.sel.first().copied().filter(|_| v.sel.len() == 1) else { return true };
                    let i = v.actual;
                    let Some(tv) = v.forma(id).and_then(|f| f.texto.clone()) else { return true };
                    let fin = v.editor.as_mut().map(|e| e.fin_texto(i, tv.cuerpo)).unwrap_or_default();
                    v.escribir_en(id, None, fin);
                    return self.tecla_texto(k, m, texto);
                }
                _ => return false,
            }
            return true;
        }
        let n = v.num();
        let i = v.actual;
        let ir = match k {
            Tecla::RePag | Tecla::Arr | Tecla::Izq => Some(i.saturating_sub(1)),
            Tecla::AvPag | Tecla::Aba | Tecla::Der => Some((i + 1).min(n.saturating_sub(1))),
            Tecla::Inicio => Some(0),
            Tecla::Fin => Some(n.saturating_sub(1)),
            _ => None,
        };
        if let Some(j) = ir {
            if let Err(e) = v.ir(j) {
                self.anotar(e);
            }
            return true;
        }
        match k {
            Tecla::Supr | Tecla::Borrar if v.foco_panel => {
                self.op_proyector(Op::Eliminar);
            }
            Tecla::Intro if v.foco_panel => {
                if self.preparar_laminas().is_ok() {
                    let d = self.diseno_siguiente();
                    self.op_proyector(Op::Nueva(d));
                }
            }
            Tecla::Tab => {
                let f = &mut self.fuentes;
                let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return false };
                v.asegurar(f);
                let fs = v.formas();
                if let Some(x) = if m.mayus { fs.last() } else { fs.first() } {
                    v.sel = vec![x.id];
                }
            }
            _ => return false,
        }
        true
    }
    /// Copies the selection to duplicate it with Ctrl+D.
    fn copiar_laminas_d(&mut self) -> Option<Orden2> {
        self.orden_laminas(Accion::Copiar)
    }
    fn tecla_texto(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> bool {
        let f = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return false };
        v.asegurar(f);
        let Some(t) = v.texto.clone() else { return false };
        let i = v.actual;
        let (a, b) = t.rango();
        if k == Tecla::Tab && !m.ctrl && self.tab_en_tabla(m.mayus) {
            return true;
        }
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return false };
        let mueve = matches!(k, Tecla::Izq | Tecla::Der | Tecla::Arr | Tecla::Aba | Tecla::Inicio | Tecla::Fin);
        if mueve {
            let Some(e) = v.editor.as_mut() else { return false };
            e.cerrar_grupo();
            let largos = e.largos(i, t.cuerpo);
            let tv = v.tv_actual().cloned().unwrap_or_default();
            let c = t.cur;
            let nueva = match k {
                Tecla::Izq | Tecla::Der if a != b && !m.mayus => {
                    if k == Tecla::Izq {
                        a
                    } else {
                        b
                    }
                }
                Tecla::Izq if c.i > 0 => {
                    let s = v.editor.as_mut().map(|e| e.logico(i, t.cuerpo, c.p)).unwrap_or_default();
                    PosT { p: c.p, i: vecino(&s, c.i, -1, m.ctrl) }
                }
                Tecla::Izq if c.p > 0 => PosT { p: c.p - 1, i: largos.get(c.p - 1).copied().unwrap_or(0) },
                Tecla::Der if c.i < largos.get(c.p).copied().unwrap_or(0) => {
                    let s = v.editor.as_mut().map(|e| e.logico(i, t.cuerpo, c.p)).unwrap_or_default();
                    PosT { p: c.p, i: vecino(&s, c.i, 1, m.ctrl) }
                }
                Tecla::Der if c.p + 1 < largos.len() => PosT { p: c.p + 1, i: 0 },
                Tecla::Inicio | Tecla::Fin if m.ctrl => {
                    if k == Tecla::Inicio {
                        PosT::default()
                    } else {
                        PosT { p: largos.len().saturating_sub(1), i: largos.last().copied().unwrap_or(0) }
                    }
                }
                Tecla::Inicio | Tecla::Fin => {
                    let linea = tv.hitos.iter().find(|h| h.par == c.p && h.ini <= c.i && c.i <= h.fin).map(|h| h.linea);
                    let fila = tv.hitos.iter().filter(|h| h.par == c.p && Some(h.linea) == linea);
                    let x = if k == Tecla::Inicio { fila.map(|h| h.ini).min() } else { fila.map(|h| h.fin).max() };
                    PosT { p: c.p, i: x.unwrap_or(c.i) }
                }
                Tecla::Arr | Tecla::Aba => {
                    let Some((x, y, h)) = sitio_cursor(&tv, c) else { return true };
                    let xd = t.x.unwrap_or(x);
                    let ty = if k == Tecla::Arr { y - h * 0.5 } else { y + h * 1.5 };
                    let dentro = tv.hitos.iter().any(|q| ty >= q.y && ty <= q.y + q.h);
                    let p = if dentro {
                        // In points of the unrotated shape.
                        let f = v.forma(t.forma).cloned();
                        let q = match &f {
                            Some(f) if f.giro != 0. => girar((xd, ty), f, f.giro),
                            _ => (xd, ty),
                        };
                        v.pos_en(t.forma, q.0, q.1)
                    } else if k == Tecla::Arr {
                        PosT::default()
                    } else {
                        PosT { p: largos.len().saturating_sub(1), i: largos.last().copied().unwrap_or(0) }
                    };
                    if let Some(x) = &mut v.texto {
                        x.cur = p;
                        if !m.mayus {
                            x.ancla = p;
                        }
                        x.x = Some(xd);
                        x.pendiente.clear();
                    }
                    return true;
                }
                _ => c,
            };
            if let Some(x) = &mut v.texto {
                x.cur = nueva;
                if !m.mayus {
                    x.ancla = nueva;
                }
                x.x = None;
                x.pendiente.clear();
            }
            return true;
        }
        match k {
            Tecla::Esc => {
                v.dejar_texto();
                v.sel = vec![t.forma];
            }
            Tecla::Borrar | Tecla::Supr => {
                let (d, h) = if a != b {
                    (a, b)
                } else {
                    let e = v.editor.as_mut().expect("editor");
                    let largos = e.largos(i, t.cuerpo);
                    let s = e.logico(i, t.cuerpo, a.p);
                    if k == Tecla::Borrar {
                        if a.i > 0 {
                            (PosT { p: a.p, i: vecino(&s, a.i, -1, m.ctrl) }, a)
                        } else if a.p > 0 {
                            (PosT { p: a.p - 1, i: largos.get(a.p - 1).copied().unwrap_or(0) }, a)
                        } else {
                            return true;
                        }
                    } else if a.i < s.len() {
                        (a, PosT { p: a.p, i: vecino(&s, a.i, 1, m.ctrl) })
                    } else if a.p + 1 < largos.len() {
                        (a, PosT { p: a.p + 1, i: 0 })
                    } else {
                        return true;
                    }
                };
                self.en_texto(|e, i, t| e.borrar_texto(i, t.forma, t.cuerpo, d, h));
            }
            Tecla::Intro => self.en_texto(|e, i, t| {
                let (a, b) = t.rango();
                e.partir(i, t.forma, t.cuerpo, a, b)
            }),
            Tecla::Tab => {
                let vin = v.tv_actual().and_then(|tv| tv.parrafos.get(a.p)).is_some_and(|p| p.vineta > 0);
                if a.p != b.p || a.i == 0 && b.i == 0 || vin || m.mayus {
                    self.hacer(Accion::Sangria(if m.mayus { -1 } else { 1 }));
                } else {
                    self.en_texto(|e, i, t| {
                        let (a, b) = t.rango();
                        e.escribir(i, t.forma, t.cuerpo, a, b, "\t", &t.pendiente)
                    });
                }
            }
            Tecla::Letra(_) if !m.ctrl && !m.alt => {
                let s: String = texto.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if s.is_empty() {
                    return false;
                }
                self.en_texto(|e, i, t| {
                    let (a, b) = t.rango();
                    e.escribir(i, t.forma, t.cuerpo, a, b, &s, &t.pendiente)
                });
                self.autocorregir_laminas(&s);
            }
            _ => return false,
        }
        true
    }
}
