//! Panel to write an equation in LibreOffice Math syntax, with a live preview and a palette.
use super::*;
use documento::ecuaciones::{maquetar, sintaxis, Dibujada, Ecuacion};

const ANCHO: f32 = 600.;
const ALTO: f32 = 344.;
/// Palette: what the button shows and what it writes.
const TROZOS: [(&str, &str); 18] = [
    ("{a} over {b}", "{} over {}"),
    ("sqrt{x}", "sqrt{}"),
    ("nroot{n}{x}", "nroot{}{}"),
    ("x^n", "^{}"),
    ("x_i", "_{}"),
    ("sum", "sum from{} to{} "),
    ("int", "int from{} to{} "),
    ("prod", "prod from{} to{} "),
    ("lim", "lim from{} "),
    ("left( x right)", "left( right)"),
    ("left[ x right]", "left[ right]"),
    ("matrix{a # b ## c # d}", "matrix{ # ## # }"),
    ("vec a", "vec{}"),
    ("%alpha", "%alpha "),
    ("%pi", "%pi "),
    ("infinity", "infinity "),
    ("<=", "<= "),
    ("+-", "+- "),
];
/// Not a palette button: the backdrop, which does nothing.
const FONDO: u8 = u8::MAX;

pub(super) struct PanelEcuacion {
    pestana: u64,
    pub campo: Campo,
    /// The equation being changed, or none to insert one.
    id: Option<u32>,
    original: String,
    bloque: bool,
    /// Last text read, so that it is not read again on every frame.
    leida: Option<(String, Ecuacion)>,
}

impl App {
    /// Opens the panel for the selected equation, or for a new one. With `solo_existente`
    /// (a double click) it only opens on an equation, and says whether it did.
    pub(super) fn abrir_ecuacion(&mut self, solo_existente: bool) -> bool {
        if let Err(e) = self.preparar_word() {
            if !solo_existente {
                self.anotar(e);
            }
            return false;
        }
        let Some(Vista::Word(v)) = self.vista() else { return false };
        let hay = v.ecuacion_elegida(solo_existente);
        if solo_existente && hay.is_none() {
            return false;
        }
        let (id, texto, bloque) = match hay {
            Some((id, e)) => (Some(id), sintaxis::escribir(&e.raiz), e.bloque),
            None => (None, String::new(), false),
        };
        let mut campo = Campo::nuevo(&texto);
        campo.todo();
        self.ecuacion = Some(PanelEcuacion { pestana: self.pestanas[self.actual].id, campo, id, original: texto, bloque, leida: None });
        self.foco = Some(Cual::Ecuacion);
        true
    }
    pub(super) fn cerrar_ecuacion(&mut self, aceptar: bool) {
        self.foco = None;
        let Some(p) = self.ecuacion.take().filter(|p| aceptar && self.pestanas.get(self.actual).is_some_and(|x| x.id == p.pestana)) else { return };
        let t = p.campo.texto.trim();
        // Untouched, the equation stays exactly as it was.
        if p.id.is_some() && t == p.original.trim() {
            return;
        }
        let fila = sintaxis::leer(t);
        match p.id {
            Some(id) => self.editar_word(|e, s| e.cambiar_ecuacion(s, id, &fila)),
            None if !fila.is_empty() => self.editar_word(|e, s| e.insertar_ecuacion(s, &fila)),
            None => {}
        }
    }
    pub(super) fn trozo_ecuacion(&mut self, i: u8) {
        let (Some(p), Some((_, s))) = (&mut self.ecuacion, TROZOS.get(i as usize)) else { return };
        let c = &mut p.campo;
        let ini = c.rango().0;
        c.insertar(s);
        let dentro = s.find("{}").map(|k| k + 1).or_else(|| s.starts_with("left").then(|| s.find(' ').map_or(s.len(), |k| k + 1)));
        if let Some(k) = dentro {
            (c.cur, c.ancla) = (ini + k, ini + k);
        }
        self.foco = Some(Cual::Ecuacion);
    }
    pub(super) fn tecla_ecuacion(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        match k {
            Tecla::Esc => self.cerrar_ecuacion(false),
            Tecla::Intro => self.cerrar_ecuacion(true),
            Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
            _ => {
                if let Some(p) = &mut self.ecuacion {
                    p.campo.tecla(k, m, texto);
                }
            }
        }
        None
    }
    /// Draws `e` with its left end at `x` and its baseline at `y`, no wider than `w` nor taller than `h`.
    #[allow(clippy::too_many_arguments)]
    fn dibujar_ecuacion(&mut self, o: &mut Vec<Orden>, e: &Ecuacion, x: f32, y: f32, w: f32, h: f32, tam: f32, color: u32) -> Arc<Dibujada> {
        let mut d = maquetar(e, tam, color, &mut self.fuentes);
        let alto = d.alto + d.prof;
        if d.ancho > w || alto > h {
            let k = (w / d.ancho.max(1.)).min(h / alto.max(1.)).max(0.2);
            d = maquetar(e, tam * k, color, &mut self.fuentes);
        }
        for p in &d.ordenes {
            let mut p = p.clone();
            maquetacion::mover(&mut p, x, y);
            o.push(p);
        }
        d
    }
    pub(super) fn pintar_ecuacion(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(p) = &mut self.ecuacion else { return };
        if p.leida.as_ref().is_none_or(|l| l.0 != p.campo.texto) {
            let e = Ecuacion::nueva(sintaxis::leer(&p.campo.texto), p.bloque);
            p.leida = Some((p.campo.texto.clone(), e));
        }
        let (campo, nueva, e) = (p.campo.clone(), p.id.is_none(), p.leida.as_ref().map(|l| l.1.clone()).unwrap_or_else(|| Ecuacion::nueva(vec![], false)));
        let (x, y) = (((aw - ANCHO) / 2.).max(2.), ((ah - ALTO) / 3.).max(2.));
        self.zonas.push(([0., 0., aw, ah], Accion::TrozoEcuacion(FONDO)));
        o.push(Orden::Velo { x: x + 2., y: y + 3., w: ANCHO, h: ALTO, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w: ANCHO, h: ALTO, color: t.barra });
        o.extend(dibujo::marco(x, y, ANCHO, ALTO, 1., t.linea));
        self.zonas.push(([x, y, ANCHO, ALTO], Accion::Campo(Cual::Ecuacion)));
        self.rotulo(o, if nueva { "Insertar ecuación" } else { "Cambiar ecuación" }, x + 12., y + 18., TAM, t.texto, false);
        let c = [x + 12., y + 34., ANCHO - 24., 28.];
        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
        o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., t.acento));
        let cara = self.fuentes.buscar("DejaVu Sans Mono", false, false);
        let es = self.pintar_campo(o, &campo, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &cara, 13., t.texto, t);
        self.escritos.push((Cual::Ecuacion, es));
        self.zonas.push((c, Accion::Campo(Cual::Ecuacion)));
        // Palette: two rows of buttons, each showing what it writes.
        let (bw, bh) = ((ANCHO - 24.) / 9., 38.);
        for (i, (muestra, _)) in TROZOS.iter().enumerate() {
            let (bx, by) = (x + 12. + (i % 9) as f32 * bw, y + 72. + (i / 9) as f32 * (bh + 4.));
            let b = [bx + 2., by, bw - 4., bh];
            let encima = dentro(b, self.raton.0, self.raton.1);
            o.push(Orden::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: if encima { t.encima } else { t.campo } });
            o.extend(dibujo::marco(b[0], b[1], b[2], b[3], 1., t.linea));
            let m = Ecuacion::nueva(sintaxis::leer(muestra), false);
            let d = maquetar(&m, 15., t.texto, &mut self.fuentes);
            let k = ((b[2] - 8.) / d.ancho.max(1.)).min((bh - 6.) / (d.alto + d.prof).max(1.)).min(1.);
            let tam = 15. * k;
            let d = maquetar(&m, tam, t.texto, &mut self.fuentes);
            let base = b[1] + (bh + d.alto - d.prof) / 2.;
            self.dibujar_ecuacion(o, &m, b[0] + (b[2] - d.ancho) / 2., base, b[2], bh, tam, t.texto);
            self.zonas.push((b, Accion::TrozoEcuacion(i as u8)));
        }
        // Preview.
        let v = [x + 12., y + 160., ANCHO - 24., ALTO - 210.];
        o.push(Orden::Rect { x: v[0], y: v[1], w: v[2], h: v[3], color: 0xFFFFFF });
        o.extend(dibujo::marco(v[0], v[1], v[2], v[3], 1., t.linea));
        if e.raiz.is_empty() {
            self.rotulo(o, "Escribe, por ejemplo: {a} over {b}, sqrt{x}, x^2, sum from{i=1} to{n} i", v[0] + 10., v[1] + v[3] / 2., 13., t.tenue, false);
        } else {
            let tam = 22.;
            let d = maquetar(&e, tam, 0, &mut self.fuentes);
            let (w, h) = (v[2] - 20., v[3] - 16.);
            let k = (w / d.ancho.max(1.)).min(h / (d.alto + d.prof).max(1.)).min(1.);
            let (aw2, al, pr) = (d.ancho * k, d.alto * k, d.prof * k);
            let base = v[1] + (v[3] + al - pr) / 2.;
            self.dibujar_ecuacion(o, &e, v[0] + (v[2] - aw2) / 2., base, w, h, tam, 0);
        }
        let yb = y + ALTO - 40.;
        let w = self.boton(o, "Aceptar", x + 8., yb, 30., Accion::CerrarEcuacion(true), t);
        self.boton(o, "Cancelar", x + 14. + w, yb, 30., Accion::CerrarEcuacion(false), t);
        self.rotulo(o, "Sintaxis de LibreOffice Math", x + ANCHO - 200., yb + 15., 12., t.tenue, false);
    }
}
