//! Insert > Special characters, the same in every app: search by name or by code
//! (`U+20AC`, `20ac`), the recently used ones first (kept between sessions), arrows to move,
//! Enter to insert (it stays open for more), Esc to close.
use super::super::folio::ESPECIALES;
use super::*;

const POR_FILA: usize = 12;
const FILAS: usize = 8;
const MAX_RECIENTES: usize = 24;
const CLAVE: &str = "caracteres_recientes";

#[derive(Default)]
pub(in crate::interfaz) struct Panel {
    busca: Campo,
    /// Position in what is shown.
    elegido: usize,
}

/// The name of a character for the hint: from the table, or its code.
fn nombre(c: char) -> String {
    ESPECIALES.iter().find(|e| e.0 == c).map_or_else(|| format!("U+{:04X}", c as u32), |e| format!("{}  U+{:04X}", crate::idioma::tr(e.1), c as u32))
}
/// A code typed in the search: `U+20AC`, `0x20ac` or `20ac`.
fn por_codigo(s: &str) -> Option<char> {
    let s = s.trim();
    let h = s.strip_prefix("U+").or_else(|| s.strip_prefix("u+")).or_else(|| s.strip_prefix("0x")).unwrap_or(s);
    if !(2..=6).contains(&h.len()) || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(h, 16).ok().and_then(char::from_u32).filter(|c| !c.is_control())
}
/// What the grid shows for a search: recent first, then the table.
fn lista(busca: &str, recientes: &[char]) -> Vec<char> {
    let b = busca.trim().to_lowercase();
    let mut v: Vec<char> = vec![];
    if let Some(c) = por_codigo(&b) {
        v.push(c);
    }
    if b.chars().count() == 1 {
        v.extend(b.chars());
    }
    if b.is_empty() {
        v.extend(recientes);
    }
    for (c, n) in ESPECIALES {
        let tr = crate::idioma::tr(n).to_lowercase();
        if (b.is_empty() || n.contains(&b) || tr.contains(&b)) && !v.contains(c) {
            v.push(*c);
        }
    }
    v
}
/// How a character that does not show is drawn in the grid.
fn ver(c: char) -> String {
    match c {
        '\u{a0}' => "⍽".into(),
        '\u{2011}' | '\u{ad}' => "-".into(),
        '\u{2009}' | '\u{200b}' => "|".into(),
        c => c.to_string(),
    }
}

impl App {
    pub(in crate::interfaz) fn abrir_especiales(&mut self) {
        if self.pestanas.get(self.actual).is_none_or(|p| !matches!(p.vista, Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_))) {
            return;
        }
        if self.herr.recientes.is_none() {
            let a = crate::ajustes::actuales();
            self.herr.recientes = Some(a.valor(CLAVE).unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\u{a0}').take(MAX_RECIENTES).collect());
        }
        self.menu = None;
        self.herr.especiales = Some(Panel::default());
    }
    fn mostrados(&self) -> Vec<char> {
        let b = self.herr.especiales.as_ref().map_or("", |p| p.busca.texto.as_str());
        lista(b, self.herr.recientes.as_deref().unwrap_or(&[]))
    }
    /// Writes the character where the cursor is, in any app.
    pub(in crate::interfaz) fn insertar_caracter(&mut self, c: char) {
        let s = c.to_string();
        let panel = self.herr.especiales.take();
        match self.vista() {
            Some(Vista::Word(_)) => {
                self.en_word(|v, f| v.escribir(f, &s));
            }
            // As if typed: a cell starts or goes on being written, a shape's text too.
            Some(Vista::Hoja(_)) => {
                self.tecla(Tecla::Letra(c), Mods::default(), Some(&s));
            }
            Some(Vista::Laminas(v)) => {
                if v.texto.is_none() {
                    self.anotar("Para insertar un carácter, escribe dentro de un cuadro de texto o una forma");
                } else {
                    self.tecla(Tecla::Letra(c), Mods::default(), Some(&s));
                }
            }
            _ => {}
        }
        self.herr.especiales = panel;
        let r = self.herr.recientes.get_or_insert_default();
        r.retain(|x| *x != c);
        r.insert(0, c);
        r.truncate(MAX_RECIENTES);
        // Not from captures or tests: only a real window keeps settings.
        if crate::EN_ESCRITORIO.load(Relaxed) {
            let v: String = r.iter().collect();
            let _ = crate::ajustes::cambiar(|a| a.poner(CLAVE, v));
        }
    }
    /// Keys while the panel is open: it takes them all.
    pub(in crate::interfaz) fn tecla_especiales(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Option<Orden2>> {
        self.herr.especiales.as_ref()?;
        let n = self.mostrados().len();
        let p = self.herr.especiales.as_mut()?;
        let mover = |p: &mut Panel, d: i64| p.elegido = (p.elegido as i64 + d).clamp(0, n.saturating_sub(1) as i64) as usize;
        match k {
            Tecla::Esc => self.herr.especiales = None,
            Tecla::Izq if p.busca.texto.is_empty() || m.ctrl => mover(p, -1),
            Tecla::Der if p.busca.texto.is_empty() || m.ctrl => mover(p, 1),
            Tecla::Arr => mover(p, -(POR_FILA as i64)),
            Tecla::Aba => mover(p, POR_FILA as i64),
            Tecla::Inicio if m.ctrl => p.elegido = 0,
            Tecla::Fin if m.ctrl => p.elegido = n.saturating_sub(1),
            Tecla::Intro => {
                let e = p.elegido;
                if let Some(c) = self.mostrados().get(e).copied() {
                    self.insertar_caracter(c);
                }
            }
            Tecla::Letra('v') if m.ctrl => return Some(Some(Orden2::Pegar)),
            _ => {
                let antes = p.busca.texto.clone();
                p.busca.tecla(k, m, texto);
                if p.busca.texto != antes {
                    p.elegido = 0;
                }
            }
        }
        Some(None)
    }
    pub(in crate::interfaz) fn pegar_especiales(&mut self, s: &str) -> bool {
        let Some(p) = &mut self.herr.especiales else { return false };
        p.busca.insertar(&s.chars().filter(|c| !c.is_control()).take(40).collect::<String>());
        p.elegido = 0;
        true
    }
    pub(in crate::interfaz) fn pintar_especiales(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(p) = &self.herr.especiales else { return };
        let (busca, elegido) = (p.busca.clone(), p.elegido);
        let v = self.mostrados();
        let ancho = 500f32.min(aw - 8.);
        let lado = ((ancho - 24.) / POR_FILA as f32).floor();
        let alto = 44. + 34. + FILAS as f32 * 36. + 30. + 44.;
        let (x, y) = (((aw - ancho) / 2.).max(2.), ((ah - alto) / 3.).max(2.));
        // Modal: clicks outside do nothing.
        self.zonas.push(([0., 0., aw, ah], Accion::Herr(Hr::Nada)));
        o.push(Orden::Velo { x: x + 2., y: y + 3., w: ancho, h: alto, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w: ancho, h: alto, color: t.barra });
        o.extend(dibujo::marco(x, y, ancho, alto, 1., t.linea));
        self.rotulo(o, "Caracteres especiales", x + 12., y + 20., TAM + 1., t.texto, false);
        let mut yy = y + 40.;
        let caja = [x + 12., yy, ancho - 24., 28.];
        o.push(Orden::Rect { x: caja[0], y: caja[1], w: caja[2], h: caja[3], color: t.campo });
        o.extend(dibujo::marco(caja[0], caja[1], caja[2], caja[3], 2., t.acento));
        if busca.texto.is_empty() {
            self.rotulo(o, "Buscar por nombre o código (U+20AC)", caja[0] + 8., caja[1] + 14., TAM, t.tenue, false);
        }
        let cara = self.fuentes.buscar("Carlito", false, false);
        let e = self.pintar_campo(o, &busca, [caja[0] + 6., caja[1] + 3., caja[2] - 12., caja[3] - 6.], &cara, TAM, t.texto, t);
        self.escritos.push((Cual::Comun, e));
        yy += 34.;
        let cara_texto = self.fuentes.buscar("DejaVu Sans", false, false);
        let desde = (elegido / POR_FILA).saturating_sub(FILAS - 1) * POR_FILA;
        let mut pista = None;
        for (k, c) in v.iter().enumerate().skip(desde).take(POR_FILA * FILAS) {
            let i = k - desde;
            let q = [x + 12. + (i % POR_FILA) as f32 * lado, yy + (i / POR_FILA) as f32 * 36., lado - 2., 34.];
            let encima = dentro(q, self.raton.0, self.raton.1);
            if encima {
                pista = Some(*c);
            }
            o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: if k == elegido { t.cabecera_activa } else if encima { t.encima } else { t.campo } });
            o.extend(dibujo::marco(q[0], q[1], q[2], q[3], if k == elegido { 2. } else { 1. }, if k == elegido { t.acento } else { t.linea }));
            let forma = self.fuentes.formar(&cara_texto, &ver(*c));
            o.push(Orden::Texto { x: q[0] + (q[2] - forma.ancho * 18.) / 2., y: q[1] + 24., tam: 18., color: t.texto, forma, giro: 0. });
            self.zonas.push((q, Accion::Herr(Hr::Caracter(*c))));
        }
        yy += FILAS as f32 * 36. + 4.;
        let recientes = busca.texto.is_empty() && self.herr.recientes.as_ref().is_some_and(|r| !r.is_empty());
        let s = match pista.or_else(|| v.get(elegido).copied()) {
            Some(c) => nombre(c),
            None => crate::idioma::tr("No hay ninguno con ese nombre").to_string(),
        };
        self.recortado_crudo(o, &s, x + 12., yy + 12., ancho - 24., 13., t.tenue);
        let yb = y + alto - 38.;
        let w = self.boton(o, "Cerrar", x + ancho - 90., yb, 30., Accion::Herr(Hr::CerrarPanel), t);
        let _ = w;
        let ayuda = if recientes { "Los primeros son los últimos usados. Intro inserta; Esc cierra." } else { "Flechas para elegir, Intro inserta y Esc cierra." };
        self.recortado(o, ayuda, x + 12., yb + 15., ancho - 120., 12., t.tenue);
    }
}

#[cfg(test)]
mod pruebas {
    use super::super::super::pruebas::Banco;
    use super::*;

    #[test]
    fn busqueda_y_codigos() {
        assert_eq!(por_codigo("U+20AC"), Some('€'));
        assert_eq!(por_codigo("20ac"), Some('€'));
        assert_eq!(por_codigo("zz"), None);
        assert_eq!(por_codigo("0x0"), None);
        assert_eq!(lista("euro", &[]), vec!['€']);
        let l = lista("", &['Ω', 'é']);
        assert_eq!(&l[..2], &['Ω', 'é']);
        assert_eq!(l.iter().filter(|c| **c == 'é').count(), 1, "a recent one is not repeated");
        assert_eq!(lista("ñ", &[])[0], 'ñ');
    }

    fn escribir(b: &mut Banco, s: &str) {
        for c in s.chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
        b.pintar();
    }

    #[test]
    fn en_hoja_y_texto() {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        b.app.hacer(Accion::Herr(Hr::Especiales));
        b.pintar();
        escribir(&mut b, "euro");
        b.app.tecla(Tecla::Intro, Mods::default(), None);
        escribir(&mut b, "x");
        b.app.tecla(Tecla::Esc, Mods::default(), None);
        assert!(b.app.herr.especiales.is_none());
        b.app.tecla(Tecla::Intro, Mods::default(), None);
        let Some(Vista::Hoja(v)) = b.app.vista() else { panic!() };
        assert_eq!(v.libro.visible(&v.hoja().unwrap(), 0, 0), "€");
        // The last one used comes first next time.
        b.app.hacer(Accion::Herr(Hr::Especiales));
        assert_eq!(b.app.mostrados()[0], '€');
        // In a text document, by code and with arrows.
        b.app.tecla(Tecla::Esc, Mods::default(), None);
        b.app.hacer(Accion::NuevoWord);
        b.app.hacer(Accion::Herr(Hr::Especiales));
        escribir(&mut b, "U+3A9");
        b.app.tecla(Tecla::Intro, Mods::default(), None);
        b.app.hacer(Accion::Herr(Hr::CerrarPanel));
        let Some(Vista::Word(v)) = b.app.vista() else { panic!() };
        let mut t = vec![];
        documento::parrafos(&v.editor().unwrap().doc.secciones[0].bloques, &mut |p| t.push(p.texto()));
        assert_eq!(t, ["Ω"]);
    }
}
