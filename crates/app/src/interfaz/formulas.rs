//! Help while typing formulas, in the cell and in the bar: a list of the functions that
//! start with what has been typed and, inside the parentheses, the syntax with the current
//! argument highlighted. The data comes from `hoja::catalogo`.
//! Names and separators follow the engine's locale; arguments and help, the interface language.
use super::hoja::{palabra, EditaCelda};
use super::*;
use ::hoja::catalogo::{self, Funcion};

/// What the help remembers while a cell is being typed.
#[derive(Clone, Default)]
pub(super) struct Ayuda {
    /// Word for which a choice was made with the arrows, and which one.
    palabra: String,
    elegida: usize,
    /// Text for which the list was closed with Esc: it does not come back until it changes.
    cerrada: Option<String>,
    /// Typing happens in the formula bar and not in the cell.
    barra: bool,
}

const MAX: usize = 8;
const FILA: f32 = 22.;

impl App {
    fn edita(&self) -> Option<&EditaCelda> {
        self.pestanas.get(self.actual).and_then(|p| p.celda.as_ref())
    }
    fn edita_mut(&mut self) -> Option<&mut EditaCelda> {
        self.pestanas.get_mut(self.actual).and_then(|p| p.celda.as_mut())
    }
    /// Word that can be completed, the functions that start with it and the chosen one.
    fn candidatas(&self) -> Option<(Vec<&'static Funcion>, usize)> {
        let c = self.edita()?;
        let t = &c.campo.texto;
        if !t.starts_with('=') || c.campo.cur != c.campo.ancla || c.punta.is_some() || c.ayuda.cerrada.as_deref() == Some(t) {
            return None;
        }
        if t[..c.campo.cur].matches('"').count() % 2 == 1 {
            return None;
        }
        let p = palabra(&t[..c.campo.cur]);
        if p.chars().count() < 2 || t[c.campo.cur..].starts_with(|c: char| c.is_alphanumeric() || c == '(') {
            return None;
        }
        let v = catalogo::sugerencias(p, MAX);
        if v.is_empty() {
            return None;
        }
        let i = if c.ayuda.palabra == p { c.ayuda.elegida.min(v.len() - 1) } else { 0 };
        Some((v, i))
    }
    /// Functions that start with what is being typed.
    pub(super) fn sugeridas(&self) -> Vec<String> {
        self.candidatas().map_or(vec![], |(v, _)| v.iter().map(|f| f.nombre().to_string()).collect())
    }
    pub(super) fn completar(&mut self, f: &str) {
        let Some(c) = self.edita_mut() else { return };
        let n = palabra(&c.campo.texto[..c.campo.cur]).len();
        c.campo.ancla = c.campo.cur - n;
        c.campo.insertar(&format!("{f}("));
        self.marcar();
    }
    /// A click on the cell or on the formula bar while typing.
    pub(super) fn escribir_en_barra(&mut self, barra: bool) {
        if let Some(c) = self.edita_mut() {
            c.ayuda.barra = barra;
        }
    }
    /// Arrows, Tab, Enter and Esc while the list is open. Returns whether they were its own.
    pub(super) fn tecla_ayuda(&mut self, k: Tecla, m: Mods) -> bool {
        if m.ctrl || m.alt || (m.mayus && k != Tecla::Tab) {
            return false;
        }
        let Some((v, i)) = self.candidatas() else { return false };
        let n = v.len();
        match k {
            Tecla::Tab | Tecla::Intro => self.completar(v[i].nombre()),
            Tecla::Arr | Tecla::Aba => {
                let Some(c) = self.edita_mut() else { return false };
                c.ayuda.palabra = palabra(&c.campo.texto[..c.campo.cur]).to_string();
                c.ayuda.elegida = if k == Tecla::Aba { (i + 1) % n } else { (i + n - 1) % n };
            }
            Tecla::Esc => {
                let Some(c) = self.edita_mut() else { return false };
                c.ayuda.cerrada = Some(c.campo.texto.clone());
            }
            _ => return false,
        }
        self.marcar();
        true
    }

    /// Draws the list or the syntax next to what is being typed: under the cell (`celda`,
    /// if visible) or under the formula bar.
    pub(super) fn pintar_ayuda_formula(&mut self, o: &mut Vec<Orden>, t: &Tema, celda: Option<Caja>) {
        let Some(c) = self.edita() else { return };
        if !c.campo.texto.starts_with('=') {
            return;
        }
        let (texto, cur, barra) = (c.campo.texto.clone(), c.campo.cur, c.ayuda.barra);
        let Some(z) = self.vista_hoja().map(|v| v.cuerpo()) else { return };
        let ancla = if barra || celda.is_none() {
            // Below the bar, near the cursor; the bar leaves FORMULA_X px on the left.
            let fx = super::calc_tools::FORMULA_X;
            let antes = &texto[..cur - palabra(&texto[..cur]).len()];
            let ancho = (z[2] - fx - 10.).max(10.);
            let dx = (self.ancho(&texto[..cur], TAM, false) - ancho + 4.).max(0.);
            let x = (fx + self.ancho(antes, TAM, false) - dx).clamp(fx, (z[0] + z[2] - 120.).max(fx));
            [x - 8., z[1] - ALTO_FORMULA - 1., 0., ALTO_FORMULA]
        } else {
            celda.unwrap_or_default()
        };
        if let Some((v, i)) = self.candidatas() {
            self.pintar_lista(o, t, &v, i, ancla, z);
        } else if let Some((f, n)) = texto.get(..cur).and_then(catalogo::abierta) {
            self.pintar_sintaxis(o, t, f, n, ancla, z);
        }
    }

    fn pintar_lista(&mut self, o: &mut Vec<Orden>, t: &Tema, v: &[&'static Funcion], elegida: usize, b: Caja, z: Caja) {
        let w = v.iter().map(|f| self.ancho_crudo(f.nombre(), TAM, false)).fold(0f32, f32::max) + 70.;
        let alto = v.len() as f32 * FILA + 4.;
        let x = b[0].min(z[0] + z[2] - w - 2.).max(z[0]);
        let abajo = b[1] + b[3] + alto + 4. < z[1] + z[3];
        let y = if abajo { b[1] + b[3] + 3. } else { (b[1] - alto - 3.).max(z[1]) };
        o.push(Orden::Rect { x, y, w, h: alto, color: t.barra });
        o.extend(dibujo::marco(x, y, w, alto, 1., t.linea));
        for (i, f) in v.iter().enumerate() {
            let c = [x + 1., y + 2. + i as f32 * FILA, w - 2., FILA];
            if i == elegida || dentro(c, self.raton.0, self.raton.1) {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.encima });
            }
            self.rotulo_crudo(o, f.nombre(), c[0] + 8., c[1] + FILA / 2., TAM, t.texto, false);
            if i == elegida {
                self.rotulo(o, "Tab", c[0] + w - 34., c[1] + FILA / 2., 12., t.tenue, false);
            }
            self.zonas.push((c, Accion::Completar(i as u8)));
        }
        // Beside it, what the chosen one does.
        let f = v[elegida];
        let ancho = 300f32.min(z[0] + z[2] - x - w - 12.);
        let (cx, ancho) = if ancho >= 160. { (x + w + 4., ancho) } else { (x, w.max(220.).min(z[2] - 4.)) };
        let cy = if ancho >= 160. && cx > x { y } else if abajo { y + alto + 3. } else { y - 3. };
        self.pintar_ficha(o, t, f, None, [cx, cy, ancho, 0.], !(cx == x && !abajo), z);
    }

    fn pintar_sintaxis(&mut self, o: &mut Vec<Orden>, t: &Tema, f: &'static Funcion, n: usize, b: Caja, z: Caja) {
        let ancho = 420f32.min(z[2] - 4.);
        let x = b[0].min(z[0] + z[2] - ancho - 2.).max(z[0]);
        let abajo = b[1] + b[3] + 90. < z[1] + z[3];
        let y = if abajo { b[1] + b[3] + 3. } else { b[1] - 3. };
        self.pintar_ficha(o, t, f, Some(n), [x, y, ancho, 0.], abajo, z);
    }

    /// Box with the syntax (argument `n` highlighted) and what the function does.
    /// `c[1]` is the top edge if `abajo` and the bottom edge otherwise.
    #[allow(clippy::too_many_arguments)]
    fn pintar_ficha(&mut self, o: &mut Vec<Orden>, t: &Tema, f: &'static Funcion, n: Option<usize>, c: Caja, abajo: bool, z: Caja) {
        let ingles = crate::idioma::ingles();
        let sintaxis = if ingles { f.sintaxis_en } else { f.sintaxis };
        let args: Vec<&str> = if sintaxis.is_empty() { vec![] } else { sintaxis.split(';').collect() };
        let actual = n.and_then(|n| f.argumento_actual(n));
        let separador = format!("{} ", ::ooxml::regional::actual().separador);
        let normal = self.fuentes.buscar("Carlito", false, false);
        let negrita = self.fuentes.buscar("Carlito", true, false);
        // Pieces of the syntax and where to break the line if it does not fit.
        let mut trozos: Vec<(String, bool)> = vec![(format!("{}(", f.nombre()), false)];
        for (i, a) in args.iter().enumerate() {
            trozos.push((a.to_string(), Some(i) == actual));
            if i + 1 < args.len() {
                trozos.push((separador.clone(), false));
            }
        }
        trozos.push((")".into(), false));
        let mut lineas: Vec<Vec<(String, bool)>> = vec![vec![]];
        let mut x = 0.;
        for (s, r) in trozos {
            let w = self.fuentes.ancho(if r { &negrita } else { &normal }, &s) * TAM;
            if x + w > c[2] - 16. && x > 0. {
                lineas.push(vec![]);
                x = 0.;
            }
            x += w;
            if let Some(l) = lineas.last_mut() {
                l.push((s, r));
            }
        }
        let texto = self.lineas(if ingles { f.ayuda_en } else { f.ayuda }, c[2] - 16., 13., 4);
        let alto = lineas.len() as f32 * 19. + texto.len() as f32 * 17. + 14.;
        let y = if abajo { c[1] } else { (c[1] - alto).max(z[1]) };
        o.push(Orden::Rect { x: c[0], y, w: c[2], h: alto, color: t.campo });
        o.extend(dibujo::marco(c[0], y, c[2], alto, 1., t.linea));
        let mut yy = y + 7. + 19. / 2.;
        for l in lineas {
            let mut xx = c[0] + 8.;
            for (s, r) in l {
                let cara = if r { &negrita } else { &normal };
                let forma = self.fuentes.formar(cara, &s);
                let w = forma.ancho * TAM;
                o.push(Orden::Texto { x: xx, y: yy + cara.altura_x * TAM * 0.62, tam: TAM, color: if r { t.acento } else { t.texto }, forma, giro: 0. });
                xx += w;
            }
            yy += 19.;
        }
        yy += 17. / 2. - 19. / 2. + 2.;
        for l in texto {
            self.rotulo_crudo(o, &l, c[0] + 8., yy, 13., t.tenue, false);
            yy += 17.;
        }
    }
}
