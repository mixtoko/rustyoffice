//! Everyday tools that work the same in RustyWriter, RustyCalc, RustyImpress and RustyDraw,
//! as in LibreOffice: find options (match case, whole words, regular expressions) and the
//! list of every result.
use super::*;
use busqueda::{Fallo, Opciones, Patron};

pub(super) mod contraste;
mod enlaces;
pub(super) mod especiales;
pub(super) mod propiedades;
mod teclado;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Hr {
    /// Find option: match case (0), whole words (1) or regular expression (2).
    Opcion(u8),
    /// Shows or hides the list of every result.
    BuscarTodo,
    /// A row of that list.
    Resultado(u32),
    /// File > Properties.
    Propiedades,
    /// A click that does nothing: a panel covers what is under it.
    Nada,
    Especiales,
    Caracter(char),
    /// Closes the open panel.
    CerrarPanel,
    /// Hyperlinks in slides and drawings.
    Enlace,
    AbrirEnlace,
    QuitarEnlace,
}

#[derive(Default)]
pub(super) struct Herramientas {
    pub opciones: Opciones,
    /// Why the regular expression being typed is not valid.
    pub fallo: Option<Fallo>,
    pub lista: Option<Lista>,
    pub especiales: Option<especiales::Panel>,
    /// Special characters used lately (read from the settings when first needed).
    pub recientes: Option<Vec<char>>,
}

/// The list of every result, under the find bar.
#[derive(Default)]
pub(super) struct Lista {
    /// First row in view.
    desde: usize,
}
const FILAS_LISTA: usize = 10;
const ALTO_FILA: f32 = 22.;

pub(super) fn texto_fallo(f: Fallo) -> &'static str {
    match f {
        Fallo::Parentesis => "Falta un paréntesis",
        Fallo::Corchete => "Corchete sin cerrar",
        Fallo::Repeticion => "Repetición sin nada antes",
        Fallo::Escape => "Escape desconocido",
        Fallo::Demasiado => "Expresión demasiado larga",
    }
}

impl App {
    /// The search being typed, ready with the options; `None` if there is none or it is not
    /// a valid regular expression (and then the bar says why).
    pub(super) fn patron(&mut self) -> Option<Patron> {
        let s = self.busca.as_ref()?.texto.clone();
        self.patron_de(&s)
    }
    pub(super) fn patron_de(&mut self, s: &str) -> Option<Patron> {
        match Patron::nuevo(s, self.herr.opciones) {
            Ok(p) => {
                self.herr.fallo = None;
                Some(p)
            }
            Err(f) => {
                self.herr.fallo = Some(f);
                None
            }
        }
    }
    /// Text documents keep their own copy of the options, which replacing uses.
    pub(super) fn pasar_opciones(&mut self) {
        let o = self.herr.opciones;
        if let Some(Vista::Word(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            v.busqueda = o;
        }
    }
    pub(super) fn hacer_herr(&mut self, h: Hr) -> Option<Orden2> {
        match h {
            Hr::Opcion(i) => {
                let o = &mut self.herr.opciones;
                match i {
                    0 => o.mayusculas = !o.mayusculas,
                    1 => o.palabra = !o.palabra,
                    _ => o.regex = !o.regex,
                }
                self.rebuscar();
            }
            Hr::BuscarTodo => {
                self.herr.lista = match self.herr.lista.take() {
                    Some(_) => None,
                    None => Some(Lista::default()),
                };
                if self.busca.is_none() {
                    self.hacer(Accion::Buscar);
                }
            }
            Hr::Resultado(k) => self.ir_a_resultado(k as usize),
            Hr::Propiedades => self.abrir_propiedades(),
            Hr::Nada => {}
            Hr::Especiales => self.abrir_especiales(),
            Hr::Caracter(c) => self.insertar_caracter(c),
            Hr::CerrarPanel => self.herr.especiales = None,
            Hr::Enlace => self.abrir_enlace_lamina(),
            Hr::AbrirEnlace => return self.ir_a_enlace_lamina(),
            Hr::QuitarEnlace => self.quitar_enlace_lamina(),
        }
        None
    }
    fn ir_a_resultado(&mut self, k: usize) {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) if k < v.hallazgos.len() => v.cual = k,
            Some(Vista::Word(v)) if k < v.hallazgos.len() => v.cual = k,
            Some(Vista::Laminas(v)) if k < v.extra.hallazgos.len() => v.extra.cual = k,
            _ => return,
        }
        self.siguiente(0);
        if let Some(l) = &mut self.herr.lista {
            // The chosen row stays in view.
            if k < l.desde {
                l.desde = k;
            } else if k >= l.desde + FILAS_LISTA {
                l.desde = k + 1 - FILAS_LISTA;
            }
        }
    }
    /// Entries of the File menu for every app.
    pub(super) fn archivo_herr(&self) -> Vec<barra::Opcion> {
        let doc = self.pestanas.get(self.actual).is_some_and(|p| !p.leyendo && matches!(p.vista, Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_)));
        if !doc {
            return vec![];
        }
        vec![barra::op("Propiedades…", "", Accion::Herr(Hr::Propiedades))]
    }
    /// Entries of the Tools menu for every app.
    pub(super) fn herramientas_herr(&self, marca: &dyn Fn(bool, &str) -> String) -> Vec<barra::Opcion> {
        if !matches!(self.vista(), Some(Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_))) {
            return vec![];
        }
        let mut v = vec![barra::op(marca(false, "Caracteres especiales…"), "", Accion::Herr(Hr::Especiales))];
        v.extend(self.typography_tools(marca));
        v
    }
    /// Panels of this module that take every key, before anything else.
    pub(super) fn tecla_panel_herr(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Option<Orden2>> {
        self.tecla_barra(k, m).or_else(|| self.tecla_especiales(k, m, texto)).or_else(|| self.tecla_enlace(k, m))
    }
    pub(super) fn pintar_herr(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        self.pintar_especiales(o, aw, ah, t);
    }
    /// Results and the current one, in any kind of document.
    pub(super) fn cuantos_hallazgos(&self) -> (usize, usize) {
        match self.vista() {
            Some(Vista::Hoja(v)) => (v.hallazgos.len(), v.cual),
            Some(Vista::Word(v)) => (v.hallazgos.len(), v.cual),
            Some(Vista::Laminas(v)) => (v.extra.hallazgos.len(), v.extra.cual),
            _ => (0, 0),
        }
    }
    /// Keys for the find bar's options and its list, before the bar's own keys.
    pub(super) fn tecla_herr(&mut self, k: Tecla, m: Mods) -> Option<Option<Orden2>> {
        self.busca.as_ref()?;
        if m.alt && !m.ctrl {
            let a = match k {
                Tecla::Letra('c') => Hr::Opcion(0),
                Tecla::Letra('w') => Hr::Opcion(1),
                Tecla::Letra('r') => Hr::Opcion(2),
                Tecla::Intro => Hr::BuscarTodo,
                _ => return None,
            };
            return Some(self.hacer_herr(a));
        }
        self.herr.lista.as_ref()?;
        let (n, c) = self.cuantos_hallazgos();
        match k {
            Tecla::Esc => self.herr.lista = None,
            Tecla::Arr | Tecla::Aba if n > 0 => {
                let d = if k == Tecla::Arr { n - 1 } else { 1 };
                self.ir_a_resultado((c + d) % n);
            }
            Tecla::RePag | Tecla::AvPag if n > 0 => {
                let k2 = if k == Tecla::RePag { c.saturating_sub(FILAS_LISTA) } else { (c + FILAS_LISTA).min(n - 1) };
                self.ir_a_resultado(k2);
            }
            _ => return None,
        }
        Some(None)
    }
    /// Wheel over the list scrolls it.
    pub(super) fn rueda_herr(&mut self, dy: f64) -> bool {
        let Some(c) = self.zonas.iter().find(|z| z.1 == Accion::Herr(Hr::BuscarTodo) && z.0[3] > 40.).map(|z| z.0) else { return false };
        if !dentro(c, self.raton.0, self.raton.1) {
            return false;
        }
        let n = self.cuantos_hallazgos().0;
        if let Some(l) = &mut self.herr.lista {
            l.desde = (l.desde as i64 + dy.signum() as i64 * 3).clamp(0, n.saturating_sub(FILAS_LISTA) as i64) as usize;
        }
        true
    }

    // ---------- Drawing ----------

    /// The option toggles, ending at `der`. Returns the width they take.
    pub(super) fn botones_opciones(&mut self, o: &mut Vec<Orden>, der: f32, y: f32, t: &Tema) -> f32 {
        let b = self.herr.opciones;
        let botones = [("Aa", b.mayusculas, "Distinguir mayúsculas (Alt+C)"), ("«ab»", b.palabra, "Solo palabras completas (Alt+W)"), (".*", b.regex, "Expresiones regulares (Alt+R)")];
        let anchos: Vec<f32> = botones.iter().map(|x| self.ancho_crudo(x.0, 13., false) + 12.).collect();
        let total: f32 = anchos.iter().sum::<f32>() + 2. * anchos.len() as f32;
        let mut bx = der - total;
        for (i, ((s, si, ayuda), w)) in botones.into_iter().zip(anchos).enumerate() {
            let c = [bx, y, w, 26.];
            let encima = dentro(c, self.raton.0, self.raton.1);
            if si || encima {
                o.push(Orden::Rect { x: c[0], y: c[1], w, h: 26., color: t.encima });
            }
            if si {
                o.extend(dibujo::marco(c[0], c[1], w, 26., 1., t.acento));
            }
            if encima {
                self.ayuda = Some((ayuda, self.raton.0, self.raton.1));
            }
            self.rotulo_crudo(o, s, bx + 6., y + 13., 13., t.texto, false);
            self.zonas.push((c, Accion::Herr(Hr::Opcion(i as u8))));
            bx += w + 2.;
        }
        total
    }
    /// The list of every result, under the find bar at `x, y` and `w` wide.
    pub(super) fn pintar_resultados(&mut self, o: &mut Vec<Orden>, x: f32, y: f32, w: f32, t: &Tema) {
        let Some(desde) = self.herr.lista.as_ref().map(|l| l.desde) else { return };
        let (n, cual) = self.cuantos_hallazgos();
        let filas = n.clamp(1, FILAS_LISTA.max(1));
        let h = 28. + filas as f32 * ALTO_FILA + 6.;
        o.push(Orden::Velo { x: x + 2., y: y + 3., w, h, color: 0, alfa: 0.15 });
        o.push(Orden::Rect { x, y, w, h, color: t.barra });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        // Covers what is under it; the wheel scrolls it.
        self.zonas.push(([x, y, w, h], Accion::Herr(Hr::BuscarTodo)));
        let titulo = match n {
            0 => crate::idioma::tr("Sin resultados").to_string(),
            1 => crate::idioma::tr("1 resultado").to_string(),
            n => trf!("{} resultados", n),
        };
        self.rotulo_crudo(o, &titulo, x + 10., y + 14., 13., t.tenue, false);
        let desde = desde.min(n.saturating_sub(FILAS_LISTA));
        let mut yy = y + 28.;
        for k in desde..(desde + FILAS_LISTA).min(n) {
            let (sitio, texto) = self.fila_resultado(k);
            let c = [x + 3., yy, w - 6., ALTO_FILA];
            if k == cual {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.cabecera_activa });
            } else if dentro(c, self.raton.0, self.raton.1) {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.encima });
            }
            self.recortado_crudo(o, &sitio, x + 10., yy + ALTO_FILA / 2., 90., 13., t.tenue);
            self.recortado_crudo(o, &texto, x + 104., yy + ALTO_FILA / 2., w - 116., 13., t.texto);
            self.zonas.push((c, Accion::Herr(Hr::Resultado(k as u32))));
            yy += ALTO_FILA;
        }
    }
    /// Where result `k` is and its text around it.
    fn fila_resultado(&mut self, k: usize) -> (String, String) {
        let fuera = (String::new(), String::new());
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => {
                let Some(&(f, c)) = v.hallazgos.get(k) else { return fuera };
                let Some(h) = v.hoja() else { return fuera };
                (format!("{}{}", ::hoja::letras(c), f + 1), v.libro.visible(&h, f, c))
            }
            Some(Vista::Word(v)) => {
                let Some((i, r)) = v.hallazgos.get(k) else { return fuera };
                let (Some(&(q0, a, _)), Some(&(q1, _, b))) = (r.first(), r.last()) else { return fuera };
                let Some(p) = v.paginas.get(*i) else { return fuera };
                // The pieces of the page around it, as one line.
                let (mut t, mut desde, mut hasta) = (String::new(), 0, 0);
                for (q, x) in p.textos.iter().enumerate().take(q1 + 8).skip(q0.saturating_sub(8)) {
                    if q == q0 {
                        desde = t.len() + a;
                    }
                    if q == q1 {
                        hasta = t.len() + b;
                    }
                    t += &x.forma.texto;
                    if x.tras == maquetacion::Tras::Parrafo && q >= q1 {
                        break;
                    } else if x.tras == maquetacion::Tras::Parrafo && q < q0 {
                        // Only the paragraph of the result.
                        t.clear();
                    } else if x.tras != maquetacion::Tras::Nada {
                        t.push(' ');
                    }
                }
                (trf!("Página {}", i + 1), contexto(&t, desde, hasta))
            }
            Some(Vista::Laminas(v)) => {
                let dibujo = v.es_dibujo();
                let Some(h) = v.extra.hallazgos.get(k).cloned() else { return fuera };
                let t = v.editor.as_mut().map(|e| e.logico(h.diapo, h.cuerpo, h.desde.p)).unwrap_or_default();
                let sitio = if dibujo { trf!("Página {}", h.diapo + 1) } else { trf!("Diapositiva {}", h.diapo + 1) };
                (sitio, contexto(&t, h.desde.i, if h.hasta.p == h.desde.p { h.hasta.i } else { t.len() }))
            }
            _ => fuera,
        }
    }
}

/// A short piece of `t` around bytes `a..b`, on one line.
fn contexto(t: &str, a: usize, b: usize) -> String {
    let (a, b) = (a.min(t.len()), b.min(t.len()).max(a.min(t.len())));
    if !t.is_char_boundary(a) || !t.is_char_boundary(b) {
        return t.chars().take(80).collect();
    }
    let antes: Vec<char> = t[..a].chars().rev().take(24).collect();
    let mut s: String = antes.into_iter().rev().collect();
    if s.len() < a {
        s.insert(0, '…');
    }
    s += &t[a..b];
    s.extend(t[b..].chars().take(60));
    s.replace(['\n', '\t'], " ")
}

#[cfg(test)]
mod pruebas {
    use super::super::pruebas::Banco;
    use super::*;

    fn escribir(b: &mut Banco, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            let k = if c == '\n' { Tecla::Intro } else { Tecla::Letra(c.to_lowercase().next().unwrap_or(c)) };
            b.app.tecla(k, Mods::default(), Some(&t));
        }
        b.pintar();
    }
    fn alt(b: &mut Banco, k: Tecla) {
        b.app.tecla(k, Mods { alt: true, ..Default::default() }, None);
        b.pintar();
    }
    fn buscar(b: &mut Banco, s: &str) {
        b.tecla(Tecla::Letra('f'), true);
        if let Some(c) = &mut b.app.busca {
            c.todo();
            c.insertar("");
        }
        escribir(b, s);
    }

    #[test]
    fn contexto_corto() {
        assert_eq!(contexto("hola mundo", 5, 10), "hola mundo");
        let t = format!("{}clave{}", "x".repeat(40), "y".repeat(100));
        let c = contexto(&t, 40, 45);
        assert!(c.starts_with('…') && c.contains("clave") && c.chars().count() < 100, "{c}");
        assert_eq!(contexto("ñ", 1, 1), "ñ");
    }

    #[test]
    fn hoja_con_opciones_y_expresiones() {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        escribir(&mut b, "Dos\ndos y tres\nadosado\n23\n");
        buscar(&mut b, "dos");
        assert_eq!(b.app.cuantos_hallazgos().0, 3);
        alt(&mut b, Tecla::Letra('w'));
        assert_eq!(b.app.cuantos_hallazgos().0, 2, "solo palabras completas");
        alt(&mut b, Tecla::Letra('c'));
        assert_eq!(b.app.cuantos_hallazgos().0, 1, "y con mayúsculas");
        alt(&mut b, Tecla::Letra('c'));
        alt(&mut b, Tecla::Letra('w'));
        // A regular expression: numbers of two digits.
        alt(&mut b, Tecla::Letra('r'));
        buscar(&mut b, "^\\d\\d$");
        assert_eq!(b.app.cuantos_hallazgos().0, 1);
        // Not valid: no results, and the bar says why.
        buscar(&mut b, "(\\d");
        assert_eq!((b.app.cuantos_hallazgos().0, b.app.herr.fallo), (0, Some(Fallo::Parentesis)));
        // Replace every match with a group.
        buscar(&mut b, "(\\w+) y (\\w+)");
        b.app.hacer(Accion::Reemplazo);
        escribir(&mut b, "$2 o $1");
        b.app.hacer(Accion::Reemplazar(true));
        let Some(Vista::Hoja(v)) = b.app.vista() else { panic!() };
        let h = v.hoja().unwrap();
        assert_eq!(v.libro.visible(&h, 1, 0), "tres o dos");
    }

    #[test]
    fn lista_de_resultados() {
        let mut b = Banco::nuevo();
        let filas: String = (0..30).map(|i| format!("fila {i};x\n")).collect();
        b.abrir("l.csv", filas.as_bytes());
        buscar(&mut b, "fila");
        assert_eq!(b.app.cuantos_hallazgos().0, 30);
        alt(&mut b, Tecla::Intro);
        assert!(b.app.herr.lista.is_some());
        // Ten rows in view, each a place and its text.
        let filas: Vec<_> = b.app.zonas.iter().filter(|z| matches!(z.1, Accion::Herr(Hr::Resultado(_)))).collect();
        assert_eq!(filas.len(), FILAS_LISTA);
        assert_eq!(b.app.fila_resultado(2), ("A3".to_string(), "fila 2".to_string()));
        b.accion(Accion::Herr(Hr::Resultado(4)));
        assert_eq!(b.app.cuantos_hallazgos().1, 4);
        // Arrows move along it, also past the rows in view.
        for _ in 0..8 {
            b.tecla(Tecla::Aba, false);
        }
        assert_eq!(b.app.cuantos_hallazgos().1, 12);
        assert_eq!(b.app.herr.lista.as_ref().map(|l| l.desde), Some(3));
        b.tecla(Tecla::Esc, false);
        assert!(b.app.herr.lista.is_none() && b.app.busca.is_some(), "Esc closes the list first");
        b.tecla(Tecla::Esc, false);
        assert!(b.app.busca.is_none());
    }

    #[test]
    fn texto_con_expresiones() {
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        escribir(&mut b, "uno 12 dos 345\ntres 6");
        b.tecla(Tecla::Letra('h'), true);
        alt(&mut b, Tecla::Letra('r'));
        escribir(&mut b, "\\d+");
        assert_eq!(b.app.cuantos_hallazgos().0, 3);
        alt(&mut b, Tecla::Intro);
        assert_eq!(b.app.fila_resultado(1).1, "uno 12 dos 345");
        b.app.foco = Some(Cual::Reemplazo);
        escribir(&mut b, "[&]");
        b.app.hacer(Accion::Reemplazar(true));
        let Some(Vista::Word(v)) = b.app.vista() else { panic!() };
        let mut t = vec![];
        documento::parrafos(&v.editor().unwrap().doc.secciones[0].bloques, &mut |p| t.push(p.texto()));
        assert_eq!(t, ["uno [12] dos [345]", "tres [6]"]);
    }

    #[test]
    fn texto_a_rtf_es_una_copia() {
        let d = std::env::temp_dir().join(format!("oficina-rtf-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Banco::nuevo();
        b.accion(Accion::NuevoWord);
        for c in "Año {1}".chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
        let id = b.app.pestanas[b.app.actual].id;
        b.app.guardar_en(id, d.join("a.rtf"));
        let r = std::fs::read_to_string(d.join("a.rtf")).unwrap();
        assert!(r.starts_with("{\\rtf1") && r.contains("A\\u241?o \\{1\\}"), "{r}");
        assert!(b.app.pestanas[b.app.actual].cambiado(), "the document is still the unsaved one");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
