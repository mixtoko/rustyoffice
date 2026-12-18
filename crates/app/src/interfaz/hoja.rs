//! Spreadsheet editing: keyboard, mouse and commands.
use super::*;
use ::hoja::edicion::{Editor, Eje2};
use ::hoja::estilos::{AlinH, AlinV};
use ::hoja::{letras, Estilizar, Rango, Tipo, MAX_COLS, MAX_FILAS};

/// Cell being typed.
pub(super) struct EditaCelda {
    pub campo: Campo,
    pub hoja: usize,
    pub pos: (u32, u32),
    /// Editing started by typing: the arrows end the edit.
    directa: bool,
    /// Reference being pointed at: its place in the text, and the starting and current cells.
    pub punta: Option<((usize, usize), (u32, u32), (u32, u32))>,
    /// List of functions and syntax while typing a formula.
    pub ayuda: super::formulas::Ayuda,
}

pub(super) const FORMATOS: [(&str, &str); 10] = [
    ("General", "General"),
    ("Número  1.234,50", "#,##0.00"),
    ("Entero  1.235", "#,##0"),
    ("Euros  1.234,50 €", "#,##0.00\\ \"€\""),
    ("Contabilidad  €", "_-* #,##0.00\\ \"€\"_-;\\-* #,##0.00\\ \"€\"_-;_-* \"-\"??\\ \"€\"_-;_-@_-"),
    ("Porcentaje  12,50 %", "0.00%"),
    ("Fecha  17/12/2026", "dd/mm/yyyy"),
    ("Fecha larga", "d\" de \"mmmm\" de \"yyyy"),
    ("Hora  14:30", "h:mm"),
    ("Texto", "@"),
];
/// Code of the quick format `i`: currency and dates as the locale writes them.
pub(super) fn formato_rapido(i: usize) -> &'static str {
    use ::ooxml::regional::Regional::*;
    let i = i % FORMATOS.len();
    match (i, ::ooxml::regional::actual().regional) {
        (3, EnUs) => "\"$\"#,##0.00",
        (3, EnGb) => "\"£\"#,##0.00",
        (4, EnUs) => "_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)",
        (4, EnGb) => "_-\"£\"* #,##0.00_-;\\-\"£\"* #,##0.00_-;_-\"£\"* \"-\"??_-;_-@_-",
        (6, EnUs) => "m/d/yyyy",
        (7, EnUs) => "mmmm d, yyyy",
        (7, EnGb) => "d mmmm yyyy",
        _ => FORMATOS[i].1,
    }
}
/// Its name in the menu, with a sample drawn in the locale (the Spanish one is the table's).
pub(super) fn rotulo_formato(i: usize) -> String {
    let i = i % FORMATOS.len();
    if !::ooxml::regional::actual().ingles {
        return FORMATOS[i].0.to_string();
    }
    let nombre = if i == 3 { "Moneda" } else { FORMATOS[i].0.split("  ").next().unwrap_or("") };
    let muestra = match i {
        1..=4 => 1234.5,
        5 => 0.125,
        6 | 7 => 46373.,
        8 => 14.5 / 24.,
        _ => return crate::idioma::tr(nombre).to_string(),
    };
    let m = ::ooxml::formato::formatear(muestra, formato_rapido(i), false).texto;
    format!("{}  {}", crate::idioma::tr(nombre), m.trim())
}

impl App {
    pub(super) fn vista_hoja(&mut self) -> Option<&mut VistaHoja> {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) if !v.libro.hojas.is_empty() => Some(v),
            _ => None,
        }
    }
    /// Runs a change on the workbook and refreshes what is shown.
    pub(super) fn editar<T>(&mut self, f: impl FnOnce(&mut Editor, &mut VistaHoja) -> Result<T, String>) -> Option<T> {
        if !self.poder_editar() {
            return None;
        }
        let p = self.pestanas.get_mut(self.actual)?;
        let (Vista::Hoja(v), Some(e)) = (&mut p.vista, &mut p.editor) else { return None };
        let (antes, version) = (v.nombres(), e.version());
        let r = f(e, v);
        if e.version() != version || r.is_ok() {
            v.tras_editar(&antes);
        }
        let r = match r {
            Ok(r) => {
                p.nota = None;
                Some(r)
            }
            Err(e) => {
                p.nota = Some(e);
                None
            }
        };
        // The cut stops being valid if anything changes.
        if self.interno.as_ref().is_some_and(|c| c.1.cortar) {
            self.interno = None;
        }
        self.marcar();
        self.resumen = None;
        if self.busca.is_some() {
            self.rebuscar_aqui();
        }
        r
    }
    /// Lines around what was copied and around the reference being pointed at.
    pub(super) fn marcar(&mut self) {
        let acento = self.tema().acento;
        let Some(p) = self.pestanas.get_mut(self.actual) else { return };
        let Vista::Hoja(v) = &mut p.vista else { return };
        v.marcas.clear();
        if let Some((id, c, hoja)) = self.interno.as_ref().map(|c| (c.0, &c.1, c.2)) {
            if id == p.id && hoja == v.idx {
                v.marcas.push((c.marca, acento));
            }
        }
        if let Some((_, a, b)) = p.celda.as_ref().and_then(|c| c.punta) {
            v.marcas.push((Rango { f0: a.0.min(b.0), c0: a.1.min(b.1), f1: a.0.max(b.0), c1: a.1.max(b.1) }, 0xE8710A));
        }
    }
    pub(super) fn activa(&mut self) -> Option<(usize, Rango, (u32, u32))> {
        let v = self.vista_hoja()?;
        let (r, a) = v.seleccion()?;
        // The cell of a merged one is its corner.
        let a = v.hoja()?.combinada(a.0, a.1).map_or(a, |m| (m.f0, m.c0));
        Some((v.idx, r, a))
    }

    // ---------- Typing into a cell ----------

    /// Starts typing. With no text, what is there is edited.
    pub(super) fn empezar_celda(&mut self, texto: Option<&str>) -> bool {
        if !self.poder_editar() {
            return false;
        }
        let Some((hoja, _, pos)) = self.activa() else { return false };
        let Some(v) = self.vista_hoja() else { return false };
        let Some(h) = v.hoja() else { return false };
        if h.protegida && !v.libro.estilos.estilo(h.estilo(pos.0, pos.1)).libre {
            self.anotar("La hoja está protegida: esta celda no se puede cambiar");
            return false;
        }
        let previo = v.libro.para_editar(&h, pos.0, pos.1);
        if previo.len() > 32_767 * 4 {
            self.anotar("El contenido de esta celda es demasiado largo para editarlo aquí");
            return false;
        }
        v.ir_a_celda(pos.0, pos.1);
        let p = &mut self.pestanas[self.actual];
        p.nota = None;
        p.celda = Some(EditaCelda { campo: Campo::nuevo(texto.unwrap_or(&previo)), hoja, pos, directa: texto.is_some(), punta: None, ayuda: Default::default() });
        self.interno = None;
        self.marcar();
        true
    }
    pub(super) fn editando(&self) -> bool {
        self.pestanas.get(self.actual).is_some_and(|p| p.celda.is_some())
    }
    pub(super) fn cancelar_celda(&mut self) {
        if let Some(c) = self.pestanas.get_mut(self.actual).and_then(|p| p.celda.take()) {
            if let Some(v) = self.vista_hoja() {
                v.ir_a_hoja(c.hoja);
                v.ir_a_celda(c.pos.0, c.pos.1);
            }
        }
        self.marcar();
    }
    /// Ends the edit and moves the cursor. Returns `false` if what was typed is not valid and must be fixed.
    pub(super) fn confirmar_celda(&mut self, df: i64, dc: i64) -> bool {
        let Some(c) = self.pestanas.get_mut(self.actual).and_then(|p| p.celda.take()) else { return true };
        let (f, col) = c.pos;
        let texto = c.campo.texto.clone();
        if let Some(v) = self.vista_hoja() {
            if v.idx != c.hoja {
                v.ir_a_hoja(c.hoja);
            }
            v.ir_a_celda(f, col);
            let igual = v.hoja().is_some_and(|h| v.libro.para_editar(&h, f, col) == texto);
            if !igual && (self.editar(|e, v| e.escribir(&mut v.libro, c.hoja, vec![(f, col, texto)])).is_none() || !self.validar_escrito(c.hoja, f, col)) {
                // Stays open so it can be fixed.
                if let Some(p) = self.pestanas.get_mut(self.actual) {
                    p.celda = Some(EditaCelda { punta: None, directa: false, ..c });
                }
                self.marcar();
                return false;
            }
        }
        self.marcar();
        if df != 0 || dc != 0 {
            if let Some(v) = self.vista_hoja() {
                v.mover(df, dc, false, false);
            }
        }
        true
    }
    /// In a formula, is a reference due where the cursor is?
    pub(super) fn señalando(&self) -> bool {
        let Some(c) = self.pestanas.get(self.actual).and_then(|p| p.celda.as_ref()) else { return false };
        c.campo.texto.starts_with('=')
            && (c.punta.is_some() || c.campo.texto[..c.campo.rango().0].trim_end().ends_with(['=', '+', '-', '*', '/', '^', '&', '(', ';', ':', '<', '>', ',']))
    }
    /// Writes the pointed-at cell or range into the formula.
    fn señalar(&mut self, a: (u32, u32), b: (u32, u32)) {
        let Some(p) = self.pestanas.get_mut(self.actual) else { return };
        let (Vista::Hoja(v), Some(c)) = (&mut p.vista, &mut p.celda) else { return };
        let r = Rango { f0: a.0.min(b.0), c0: a.1.min(b.1), f1: a.0.max(b.0), c1: a.1.max(b.1) };
        let mut t = if r.f0 == 0 && r.f1 == MAX_FILAS - 1 {
            format!("{}:{}", letras(r.c0), letras(r.c1))
        } else if r.c0 == 0 && r.c1 == MAX_COLS - 1 {
            format!("{}:{}", r.f0 + 1, r.f1 + 1)
        } else {
            v.hoja().and_then(|h| h.combinada(r.f0, r.c0)).filter(|m| *m == r).map_or(r, |m| Rango::una(m.f0, m.c0)).a1()
        };
        if v.idx != c.hoja {
            t = format!("{}!{t}", ::hoja::funciones::citar_hoja(&v.libro.hojas[v.idx].nombre));
        }
        let (x, y) = c.punta.map_or(c.campo.rango(), |p| p.0);
        c.campo.texto.replace_range(x..y, &t);
        c.campo.poner(x + t.len(), false);
        c.punta = Some(((x, x + t.len()), a, b));
        self.marcar();
    }
    pub(super) fn tecla_celda(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        if self.tecla_ayuda(k, m) {
            return None;
        }
        let señala = self.señalando();
        let p = self.pestanas.get_mut(self.actual)?;
        let c = p.celda.as_mut()?;
        let flecha = match k {
            Tecla::Izq => Some((0, -1)),
            Tecla::Der => Some((0, 1)),
            Tecla::Arr => Some((-1, 0)),
            Tecla::Aba => Some((1, 0)),
            _ => None,
        };
        match k {
            Tecla::Esc => self.cancelar_celda(),
            Tecla::Intro if m.alt || m.ctrl => c.campo.insertar("\n"),
            Tecla::Intro => {
                self.autocorregir_celda("\n");
                self.confirmar_celda(if m.mayus { -1 } else { 1 }, 0);
            }
            Tecla::Tab => {
                self.autocorregir_celda("\n");
                self.confirmar_celda(0, if m.mayus { -1 } else { 1 });
            }
            Tecla::F2 => c.directa = !c.directa,
            Tecla::F4 => {
                if c.campo.texto.starts_with('=') {
                    let i = c.campo.cur;
                    if let Some((t, a, b)) = fijar(&c.campo.texto, i) {
                        c.campo.texto = t;
                        (c.campo.ancla, c.campo.cur) = (b, b);
                        c.punta = c.punta.map(|p| ((a, b), p.1, p.2));
                    }
                }
            }
            Tecla::Letra('c' | 'x') if m.ctrl => {
                let s = c.campo.elegido().to_string();
                if k == Tecla::Letra('x') {
                    c.campo.insertar("");
                    c.punta = None;
                }
                return (!s.is_empty()).then_some(Orden2::Copiar(s));
            }
            Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
            _ if flecha.is_some() && c.directa => {
                let (df, dc) = flecha.unwrap_or_default();
                if señala {
                    let (ancla, de) = c.punta.map_or((c.pos, c.pos), |p| (p.1, p.2));
                    let n = ((de.0 as i64 + df).clamp(0, MAX_FILAS as i64 - 1) as u32, (de.1 as i64 + dc).clamp(0, MAX_COLS as i64 - 1) as u32);
                    self.señalar(if m.mayus { ancla } else { n }, n);
                } else if !c.campo.texto.starts_with('=') {
                    self.confirmar_celda(df, dc);
                } else {
                    c.campo.tecla(k, m, texto);
                }
            }
            _ => {
                c.punta = None;
                c.campo.tecla(k, m, texto);
                if !m.ctrl && !m.alt {
                    self.autocorregir_celda(texto.unwrap_or(""));
                    self.autoinput_after_key(k, texto);
                }
                self.marcar();
            }
        }
        None
    }
    /// A click on the cells while typing. Returns whether it was for the formula.
    pub(super) fn pulsar_editando(&mut self, x: f32, y: f32) -> bool {
        if !self.señalando() {
            return false;
        }
        let Some((a, b)) = self.vista_hoja().and_then(|v| v.donde(x, y)).and_then(|d| extremos(d)) else { return false };
        self.señalar(a, b);
        true
    }
    pub(super) fn arrastrar_punta(&mut self, x: f32, y: f32) {
        let Some(d) = self.vista_hoja().and_then(|v| v.donde(x, y)).and_then(|d| extremos(d)) else { return };
        if let Some((_, a, _)) = self.pestanas.get(self.actual).and_then(|p| p.celda.as_ref()).and_then(|c| c.punta) {
            self.señalar(a, d.1);
        }
    }

    // ---------- Mouse ----------

    /// Header borders and fill handle. Returns the drag that starts.
    pub(super) fn agarrar(&mut self, x: f32, y: f32, veces: u32) -> Option<Arrastre> {
        let v = self.vista_hoja()?;
        if let Some(rows) = v.split_at(x, y) {
            return Some(Arrastre::Split { rows });
        }
        if let Some((filas, i)) = v.borde_en(x, y) {
            if veces == 2 {
                self.ajustar_tamano(filas, i);
                return Some(Arrastre::No);
            }
            return Some(Arrastre::Borde { filas, i });
        }
        if let Some((i, tam)) = v.objeto_en(x, y) {
            v.elegido = Some(i);
            return Some(Arrastre::Objeto { i, tam });
        }
        if v.en_tirador(x, y) {
            let r = v.seleccion()?.0;
            if veces == 2 {
                self.rellenar_abajo(r);
                return Some(Arrastre::No);
            }
            return Some(Arrastre::Relleno(r));
        }
        None
    }
    pub(super) fn mover_objeto(&mut self, i: usize, tam: bool, d: (f32, f32)) {
        let Some((hoja, ..)) = self.activa() else { return };
        let Some((_, c)) = self.vista_hoja().and_then(|v| v.arrastrar_objeto(i, tam, d)) else { return };
        self.editar(|e, v| e.mover_objeto(&mut v.libro, hoja, i, c));
        if let Some(v) = self.vista_hoja() {
            v.elegido = Some(i);
        }
    }
    /// Double click on a border: just the size the content needs.
    fn ajustar_tamano(&mut self, filas: bool, i: u32) {
        let Some((hoja, r, _)) = self.activa() else { return };
        if filas {
            self.editar(|e, v| {
                let t = v.libro.hojas[hoja].alto.defecto as f32;
                e.alto(&mut v.libro, hoja, i, i, t)
            });
            return;
        }
        // With several columns selected, all of them.
        let (a, b) = if r.f1 - r.f0 == MAX_FILAS - 1 && (r.c0..=r.c1).contains(&i) { (r.c0, r.c1.min(r.c0 + 200)) } else { (i, i) };
        let mut f = std::mem::take(&mut self.fuentes);
        let w: Vec<f32> = self.vista_hoja().map(|v| (a..=b).map(|c| v.ancho_justo(c, &mut f)).collect()).unwrap_or_default();
        self.fuentes = f;
        self.editar(|e, v| (a..=b).zip(w).try_for_each(|(c, w)| e.ancho(&mut v.libro, hoja, c, c, w)));
    }
    fn rellenar_abajo(&mut self, r: Rango) {
        let Some(h) = self.vista_hoja().and_then(|v| v.hoja()) else { return };
        let lleno = |f: u32, c: u32| h.celda(f, c).is_some_and(|x| x.tipo != Tipo::Vacia);
        // As far as the data in the neighbouring column goes.
        let lado = [r.c0.checked_sub(1), Some(r.c1 + 1)].into_iter().flatten().find(|c| lleno(r.f1 + 1, *c));
        let Some(c) = lado else { return };
        let mut f = r.f1;
        while f + 1 < MAX_FILAS && lleno(f + 1, c) {
            f += 1;
        }
        self.rellenar(r, Rango { f1: f, ..r });
    }
    pub(super) fn rellenar(&mut self, de: Rango, hasta: Rango) {
        let Some((hoja, ..)) = self.activa() else { return };
        if de != hasta && self.editar(|e, v| e.rellenar(&mut v.libro, hoja, de, hasta)).is_some() {
            if let Some(v) = self.vista_hoja() {
                v.elegir(hasta);
            }
        }
    }
    /// Range the fill reaches depending on where the mouse is.
    pub(super) fn destino_relleno(&mut self, de: Rango, x: f32, y: f32) -> Option<Rango> {
        let v = self.vista_hoja()?;
        let c = v.cuerpo();
        let (f, c) = match v.donde(x.clamp(c[0], c[0] + c[2] - 2.), y.clamp(c[1], c[1] + c[3] - 2.))? {
            (Some(f), Some(c)) => (f, c),
            _ => return None,
        };
        let fuera = |x: u32, a: u32, b: u32| if x < a { a - x } else { x.saturating_sub(b) };
        let (df, dc) = (fuera(f, de.f0, de.f1), fuera(c, de.c0, de.c1));
        Some(if df == 0 && dc == 0 {
            de
        } else if df >= dc {
            Rango { f0: de.f0.min(f), f1: de.f1.max(f), ..de }
        } else {
            Rango { c0: de.c0.min(c), c1: de.c1.max(c), ..de }
        })
    }
    /// Releases the border of a header: changes the width or the height.
    pub(super) fn soltar_borde(&mut self, filas: bool, i: u32, x: f32, y: f32) {
        let Some((hoja, r, _)) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let b = v.caja(if filas { Rango::una(i, 0) } else { Rango::una(0, i) });
        let t = ((if filas { y - b[1] } else { x - b[0] }) / v.zoom()).max(0.).round();
        if (t - if filas { b[3] } else { b[2] } / v.zoom()).abs() < 1. {
            return;
        }
        self.editar(|e, v| {
            if filas {
                let (a, b) = if r.c1 - r.c0 == MAX_COLS - 1 && (r.f0..=r.f1).contains(&i) { (r.f0, r.f1) } else { (i, i) };
                e.alto(&mut v.libro, hoja, a, b, t)
            } else {
                let (a, b) = if r.f1 - r.f0 == MAX_FILAS - 1 && (r.c0..=r.c1).contains(&i) { (r.c0, r.c1) } else { (i, i) };
                e.ancho(&mut v.libro, hoja, a, b, t)
            }
        });
    }

    // ---------- Commands ----------

    pub(super) fn copiar_hoja(&mut self, cortar: bool) -> Option<Orden2> {
        let (hoja, r, _) = self.activa()?;
        let v = self.vista_hoja()?;
        let s = v.copiar();
        let c = Editor::copiar(&v.libro, hoja, r, s.clone(), cortar);
        self.interno = Some((self.pestanas[self.actual].id, c, hoja));
        self.marcar();
        // An empty cell can be copied too, to paste its format.
        Some(Orden2::Copiar(if s.is_empty() { " ".into() } else { s }))
    }
    pub(super) fn pegar_hoja(&mut self, s: &str, valores: bool) {
        let Some((hoja, r, a)) = self.activa() else { return };
        let limpio = |s: &str| s.replace("\r\n", "\n").trim_end().to_string();
        let id = self.pestanas[self.actual].id;
        let propio = self.interno.take().filter(|c| c.0 == id && limpio(&c.1.texto) == limpio(s));
        // Ctrl+Shift+V with something copied here: paste special.
        if let Some(c) = propio.as_ref().filter(|_| valores).map(|c| c.1.clone()) {
            self.interno = propio;
            return self.abrir_pegado(c);
        }
        let hecho = match &propio {
            Some((_, c, _)) => self.editar(|e, v| e.pegar(&mut v.libro, hoja, r, c, valores)),
            None if s.is_empty() => None,
            None => self.editar(|e, v| e.pegar_texto(&mut v.libro, hoja, a, s)),
        };
        if let (Some(r), Some(v)) = (hecho, self.vista_hoja()) {
            v.elegir(r);
        }
        self.interno = propio.filter(|c| !c.1.cortar);
        self.marcar();
    }
    pub(super) fn deshacer_hoja(&mut self, rehacer: bool) {
        let Some(p) = self.pestanas.get_mut(self.actual).filter(|p| !p.leyendo) else { return };
        let (Vista::Hoja(v), Some(e)) = (&mut p.vista, &mut p.editor) else { return };
        let antes = v.nombres();
        let Some((hoja, r)) = e.deshacer(&mut v.libro, rehacer) else { return };
        v.tras_editar(&antes);
        if v.libro.hojas.get(hoja).is_some_and(|h| !h.oculta) && v.idx != hoja {
            v.ir_a_hoja(hoja);
        }
        v.elegir(r);
        if r.f1 - r.f0 < 100 && r.c1 - r.c0 < 50 {
            v.enfocar();
        }
        p.nota = None;
        self.interno = None;
        self.resumen = None;
        self.marcar();
        if self.busca.is_some() {
            self.rebuscar_aqui();
        }
    }
    fn estilizar(&mut self, que: &dyn Fn(u32, u32) -> Vec<Estilizar>) {
        let Some((hoja, r, _)) = self.activa() else { return };
        self.editar(|e, v| e.estilo(&mut v.libro, hoja, r, que));
    }
    /// Commands from the format bar and the context menu.
    pub(super) fn orden_hoja(&mut self, a: Accion) -> Option<Orden2> {
        if !self.confirmar_celda(0, 0) {
            return None;
        }
        if a == Accion::Imagen {
            return self.pedir_imagen_hoja();
        }
        let (hoja, r, (f, c)) = self.activa()?;
        let v = self.vista_hoja()?;
        let nombres = v.nombres();
        let h = v.hoja()?;
        let est = v.libro.estilos.estilo(h.estilo(f, c)).clone();
        let fu = v.libro.estilos.fuente(&est).clone();
        let que = match a {
            Accion::Negrita => Some(Estilizar::Negrita(!fu.negrita)),
            Accion::Cursiva => Some(Estilizar::Cursiva(!fu.cursiva)),
            Accion::Subrayado => Some(Estilizar::Subrayado(!fu.subrayado)),
            Accion::Tachado => Some(Estilizar::Tachado(!fu.tachado)),
            Accion::Tam(d) => Some(Estilizar::Tam(otro_tam(fu.tam, d))),
            Accion::PonerTam(i) => Some(Estilizar::Tam(TAMANOS[i as usize % TAMANOS.len()])),
            Accion::Fuente(i) => Some(Estilizar::Fuente(FUENTES[i as usize % FUENTES.len()].into())),
            Accion::Color(false, x) => Some(Estilizar::Color(x)),
            Accion::Color(true, x) => Some(Estilizar::Relleno(x)),
            Accion::AlinH(x) => {
                let x = [AlinH::Izquierda, AlinH::Centro, AlinH::Derecha, AlinH::Justificar][x as usize % 4];
                Some(Estilizar::AlinH(if est.h == x { AlinH::General } else { x }))
            }
            Accion::AlinV(x) => Some(Estilizar::AlinV([AlinV::Arriba, AlinV::Centro, AlinV::Abajo][x as usize % 3])),
            Accion::AjustarTexto => Some(Estilizar::Ajustar(!est.ajustar)),
            Accion::Formato(i) => Some(Estilizar::Formato(formato_rapido(i as usize).into())),
            Accion::Decimales(d) => Some(Estilizar::Decimales(d)),
            Accion::QuitarFormato => Some(Estilizar::Limpiar),
            _ => None,
        };
        if let Some(x) = que {
            self.estilizar(&|_, _| vec![x.clone()]);
            return None;
        }
        match a {
            Accion::Bordes(k) => self.estilizar(&|f, c| {
                let (i, d, a, b) = (c == r.c0, c == r.c1, f == r.f0, f == r.f1);
                let si = |x: bool| x.then_some(true);
                vec![Estilizar::Bordes(match k {
                    0 => [Some(true); 4],
                    1 => [si(i), si(d), si(a), si(b)],
                    2 => [None, None, None, si(b)],
                    3 => [None, None, si(a), None],
                    _ => [Some(false); 4],
                })]
            }),
            Accion::Combinar => {
                self.editar(|e, v| e.combinar(&mut v.libro, hoja, r));
            }
            Accion::Borrar => {
                self.editar(|e, v| e.borrar(&mut v.libro, hoja, r));
            }
            Accion::Filas(d) | Accion::Columnas(d) => {
                let filas = matches!(a, Accion::Filas(_));
                let (en, n) = if filas { (r.f0, r.f1 - r.f0 + 1) } else { (r.c0, r.c1 - r.c0 + 1) };
                let max = if filas { MAX_FILAS } else { MAX_COLS };
                if n == max {
                    self.anotar("Selecciona solo las filas o columnas que quieras cambiar");
                    return None;
                }
                let (eje, en) = (if filas { Eje2::Filas } else { Eje2::Columnas }, if d == 2 { en + n } else { en });
                self.interno = None;
                self.editar(|e, v| if filas && d < 0 { e.quitar_filas(&mut v.libro, hoja, en, n) } else { e.insertar(&mut v.libro, hoja, eje, en, n as i64 * d.signum() as i64) });
            }
            Accion::Ocultar(filas, oculta) => {
                self.editar(|e, v| {
                    let h = v.libro.hojas[hoja].clone();
                    if filas {
                        let t = if oculta { 0. } else { h.alto.defecto.max(20.) as f32 };
                        e.alto(&mut v.libro, hoja, r.f0, r.f1.min(h.usadas.0.max(r.f0 + 1000)), t)
                    } else {
                        let t = if oculta { 0. } else { h.ancho.defecto.max(64.) as f32 };
                        e.ancho(&mut v.libro, hoja, r.c0, r.c1, t)
                    }
                });
            }
            Accion::Ordenar(desc) => {
                // With a single cell, the block of data around it.
                let uno = (r.f0, r.c0) == (r.f1, r.c1);
                let t = bloque(&h, f, c);
                let z = if uno { t } else { r };
                // Sorting only some columns would break apart the rows of a table.
                let dentro = r.f0 <= t.f1 && r.f1 >= t.f0;
                if !uno && dentro && (r.c0 > t.c0 || r.c1 < t.c1) {
                    self.pregunta = Some(archivo::Pregunta {
                        de: Some(self.pestanas[self.actual].id),
                        texto: "Hay datos al lado de lo seleccionado".into(),
                        detalle: "Si ordenas solo la selección, sus filas dejarán de casar con el resto.".into(),
                        botones: vec![("Ordenar toda la tabla", Accion::OrdenarYa(desc, true)), ("Solo la selección", Accion::OrdenarYa(desc, false)), ("Cancelar", Accion::Cancelado)],
                    });
                    return None;
                }
                self.editar(|e, v| e.ordenar(&mut v.libro, hoja, z, c, desc));
            }
            Accion::Grafico(tipo) => {
                // With a single cell, all the data around it.
                let z = if (r.f0, r.c0) == (r.f1, r.c1) { bloque_entero(&h, f, c) } else { r };
                let i = self.editar(|e, v| e.insertar_grafico(&mut v.libro, hoja, z, tipo as usize))?;
                let v = self.vista_hoja()?;
                v.ver_objeto(i);
                v.elegido = Some(i);
            }
            Accion::QuitarObjeto => {
                let i = self.vista_hoja()?.elegido?;
                self.editar(|e, v| e.quitar_objeto(&mut v.libro, hoja, i));
            }
            Accion::OrdenarYa(desc, tabla) => {
                let z = if tabla { bloque(&h, f, c) } else { r };
                self.editar(|e, v| e.ordenar(&mut v.libro, hoja, z, c, desc));
            }
            Accion::Pagina(q) => {
                self.editar(|e, v| e.pagina(&mut v.libro, hoja, q));
            }
            Accion::Inmovilizar => {
                let (f, c) = if h.fijas != (0, 0) { (0, 0) } else if (f, c) == (0, 0) { (1, 0) } else { (f, c) };
                self.editar(|e, v| e.inmovilizar(&mut v.libro, hoja, f, c));
            }
            Accion::Suma => self.autosuma(hoja, r, (f, c)),
            Accion::NuevaHoja => {
                if let Some(i) = self.editar(|e, v| e.hoja_nueva(&mut v.libro, v.idx)) {
                    if let Some(v) = self.vista_hoja() {
                        v.ir_a_hoja(i);
                    }
                }
            }
            Accion::QuitarHoja(i) => {
                let n = nombres.get(i)?.clone();
                if self.editar(|e, v| e.quitar_hoja(&mut v.libro, i)).is_some() {
                    self.anotar(trf!("Hoja «{}» eliminada (Ctrl+Z la recupera)", n));
                }
            }
            Accion::RenombrarHoja(i) => {
                let n = nombres.get(i)?.clone();
                if self.poder_editar() {
                    let mut c = Campo::nuevo(&n);
                    c.todo();
                    self.nombre_hoja = Some((i, c));
                }
            }
            _ => {}
        }
        None
    }
    /// Keys specific to a sheet. Returns whether it was one of them.
    pub(super) fn tecla_hoja(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> bool {
        let Some((hoja, r, (_, c))) = self.activa() else { return false };
        if let Some(i) = self.vista_hoja().and_then(|v| v.elegido) {
            let d = match k {
                Tecla::Supr | Tecla::Borrar => {
                    self.orden_hoja(Accion::QuitarObjeto);
                    return true;
                }
                Tecla::Izq => Some((-8., 0.)),
                Tecla::Der => Some((8., 0.)),
                Tecla::Arr => Some((0., -8.)),
                Tecla::Aba => Some((0., 8.)),
                _ => None,
            };
            if let Some(d) = d.filter(|_| !m.ctrl) {
                self.mover_objeto(i, m.mayus, d);
                return true;
            }
            if !m.ctrl {
                if let Some(v) = self.vista_hoja() {
                    v.elegido = None;
                }
                if k == Tecla::Esc {
                    return true;
                }
            }
        }
        match k {
            _ if self.atajo_hoja(k, m) => {}
            Tecla::F2 => {
                self.empezar_celda(None);
            }
            Tecla::Supr => {
                self.orden_hoja(Accion::Borrar);
            }
            Tecla::Borrar => {
                self.empezar_celda(Some(""));
            }
            // Ctrl+Shift++ and Ctrl+- belong to zoom; Alt+= sums.
            Tecla::Letra('=' | '0') if m.alt => {
                self.orden_hoja(Accion::Suma);
            }
            Tecla::Letra('d' | 'j') if m.ctrl => {
                // Copies the first row of the selection downwards.
                if r.f1 > r.f0 {
                    self.rellenar(Rango { f1: r.f0, ..r }, r);
                } else if r.f0 > 0 {
                    self.rellenar(Rango { f0: r.f0 - 1, f1: r.f0 - 1, ..r }, Rango { f0: r.f0 - 1, ..r });
                    if let Some(v) = self.vista_hoja() {
                        v.elegir(r);
                    }
                }
            }
            Tecla::Letra(';' | ',') if m.ctrl => {
                // Today's date.
                let d = ::hoja::evaluar::hoy(false) as i64;
                let hoy = ooxml::formato::formatear(d as f64, ooxml::regional::actual().fecha_corta, false).texto;
                let f = r.f0;
                self.editar(|ed, v| ed.escribir(&mut v.libro, hoja, vec![(f, c, hoy)]));
            }
            Tecla::Intro | Tecla::Tab if (r.f0, r.c0) != (r.f1, r.c1) => return false,
            Tecla::Letra(x) if !m.ctrl && !m.alt => {
                let t: String = texto.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                let t = if t.is_empty() && x == ' ' { " ".into() } else { t };
                if t.is_empty() {
                    return false;
                }
                if self.empezar_celda(Some(&t)) {
                    self.autoinput_after_key(k, Some(&t));
                }
            }
            _ => return false,
        }
        true
    }
    pub(super) fn escribir_en_celda(&mut self, s: &str) {
        if let Some(c) = self.pestanas.get_mut(self.actual).and_then(|p| p.celda.as_mut()) {
            c.campo.insertar(s);
            c.punta = None;
        }
        self.marcar();
    }
    /// The cell being typed, on top of the sheet, and the functions that could be completed.
    pub(super) fn sobre_hoja(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let Some(p) = self.pestanas.get(self.actual) else { return };
        let (Vista::Hoja(v), Some(c)) = (&p.vista, &p.celda) else { return };
        let Some(h) = v.hoja().filter(|_| v.idx == c.hoja) else { return };
        let (f, col) = c.pos;
        let b = v.caja(h.combinada(f, col).unwrap_or(Rango::una(f, col)));
        let z = v.cuerpo();
        if b[0] >= z[0] + z[2] || b[1] >= z[1] + z[3] || b[0] + b[2] <= z[0] || b[1] + b[3] <= z[1] {
            return self.pintar_ayuda_formula(o, t, None);
        }
        let fu = v.libro.estilos.fuente(v.libro.estilos.estilo(h.estilo(f, col))).clone();
        let (tam, campo) = ((fu.tam * 96. / 72. * v.zoom()).clamp(6., 200.), c.campo.clone());
        let cara = self.fuentes.buscar(&fu.nombre, fu.negrita, fu.cursiva);
        let ancho = campo.texto.split('\n').map(|l| self.fuentes.ancho(&cara, l) * tam).fold(0f32, f32::max) + 12.;
        let n = campo.texto.matches('\n').count() + 1;
        let w = b[2].max(ancho).min(z[0] + z[2] - b[0]).max(30.);
        let h = b[3].max(n as f32 * cara.alto() * tam + 4.).min((z[1] + z[3] - b[1]).max(16.));
        o.push(Orden::Recorte { x: z[0] - 2., y: z[1] - 2., w: z[2] + 2., h: z[3] + 2. });
        o.push(Orden::Rect { x: b[0], y: b[1], w, h, color: t.campo });
        let caja = [b[0] + 4., b[1], w - 8., h];
        let e = self.pintar_campo(o, &campo, caja, &cara, tam, t.texto, t);
        self.subrayar_campo(o, &campo.texto, &e, Some(campo.cur), None);
        o.extend(dibujo::marco(b[0] - 1., b[1] - 1., w + 1., h + 1., 2., t.acento));
        o.push(Orden::FinRecorte);
        self.escritos.push((Cual::Celda, e));
        self.zonas.push(([b[0], b[1], w, h], Accion::Campo(Cual::Celda)));
        self.pintar_ayuda_formula(o, t, Some([b[0], b[1], w, h]));
    }
    pub(super) fn aspecto(&mut self) -> Option<barra::Aspecto> {
        if let Some(Vista::Word(v)) = self.vista() {
            return Some(v.aspecto());
        }
        let p = self.pestanas.get(self.actual)?;
        let puede = p.editor.as_ref().map_or((false, false), |e| e.puede());
        let (_, _, (f, c)) = self.activa()?;
        let v = self.vista_hoja()?;
        let h = v.hoja()?;
        let e = v.libro.estilos.estilo(h.estilo(f, c));
        let fu = v.libro.estilos.fuente(e);
        let k = v.libro.estilos.formato(h.estilo(f, c));
        let formato = if k.es_general() {
            "General"
        } else if k.es_texto() {
            "Texto"
        } else if k.es_fecha() {
            if k.codigo().contains(['d', 'y']) { "Fecha" } else { "Hora" }
        } else if k.es_porcentaje() {
            "Porcentaje"
        } else if k.codigo().contains(['€', '$', '£']) {
            "Moneda"
        } else {
            "Número"
        };
        Some(barra::Aspecto {
            fuente: fu.nombre.clone(),
            tam: fu.tam,
            negrita: fu.negrita,
            cursiva: fu.cursiva,
            tachado: fu.tachado,
            subrayado: fu.subrayado,
            color: fu.color,
            relleno: e.relleno,
            alin: match e.h {
                AlinH::Izquierda => 0,
                AlinH::Centro => 1,
                AlinH::Derecha => 2,
                _ => 9,
            },
            ajustar: e.ajustar,
            combinada: h.combinada(f, c).is_some(),
            formato: formato.into(),
            parrafo: None,
            lista: 0,
            puede,
        })
    }
    pub(super) fn menu_contenido(&mut self, x: f32, y: f32) {
        if self.es_presentacion() {
            return self.menu_laminas(x, y);
        }
        let mut v = vec![op("Cortar", "Ctrl+X", Accion::Cortar), op("Copiar", "Ctrl+C", Accion::Copiar), op("Pegar", "Ctrl+V", Accion::Pegar)];
        if let Some(Vista::Word(vw)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            if !vw.en_seleccion(x, y) {
                vw.pulsar(x, y, false, 1);
            }
            let _ = self.preparar_word();
            v.extend([op("Pegar sin formato", "Ctrl+Mayús+V", Accion::PegarValores), raya(), op("Seleccionar todo", "Ctrl+A", Accion::Todo), op("Quitar formato", "", Accion::QuitarFormato), op("Tachado", "Ctrl+5", Accion::Tachado)]);
            if matches!(self.vista(), Some(Vista::Word(v)) if v.en_tabla()) {
                v.extend(super::word::opciones_tabla());
            }
            v.extend(self.contexto_folio());
            return self.abrir_menu(x, y, v);
        }
        let Some(vh) = self.vista_hoja() else { return };
        if let Some((i, _)) = vh.objeto_en(x, y) {
            vh.elegido = Some(i);
            let mut v = self.opciones_objeto(i);
            v.push(op("Eliminar", "Supr", Accion::QuitarObjeto));
            return self.abrir_menu(x, y, v);
        }
        let Some((f, c)) = vh.donde(x, y) else { return };
        let Some((r, _)) = vh.seleccion() else { return };
        // Outside the selection, what was clicked is selected.
        if !r.contiene(f.unwrap_or(r.f0), c.unwrap_or(r.c0)) || f.is_none() && r.f1 - r.f0 < MAX_FILAS - 1 || c.is_none() && r.c1 - r.c0 < MAX_COLS - 1 {
            vh.pulsar(x, y, false);
        }
        let filtrada = vh.hoja().is_some_and(|h| h.filtro.is_some());
        let fijas = vh.hoja().is_some_and(|h| h.fijas != (0, 0));
        v.extend([op("Pegado especial…", "Ctrl+Mayús+V", Accion::PegarValores), op("Borrar contenido", "Supr", Accion::Borrar), op("Formato de celdas…", "Ctrl+1", Accion::Dialogo(super::dialogo::Act::Abrir(super::dialogo::Abre::Formato))), op("Quitar formato", "", Accion::QuitarFormato)]);
        self.opciones_celda(&mut v);
        v.extend(self.opciones_dinamica());
        if c.is_some() || f.is_some() && c.is_none() {
            if f.is_some() {
                v.extend([op("Insertar filas encima", "", Accion::Filas(1)), op("Insertar filas debajo", "", Accion::Filas(2)), op("Eliminar filas", "", Accion::Filas(-1))]);
            }
        }
        if c.is_some() {
            v.extend([op("Insertar columnas a la izquierda", "", Accion::Columnas(1)), op("Insertar columnas a la derecha", "", Accion::Columnas(2)), op("Eliminar columnas", "", Accion::Columnas(-1))]);
        }
        v.push(raya());
        if f.is_none() || c.is_none() {
            let filas = f.is_some();
            v.extend([op("Ocultar", "", Accion::Ocultar(filas, true)), op("Mostrar", "", Accion::Ocultar(filas, false)), raya()]);
        }
        v.extend([
            op("Ordenar de menor a mayor", "", Accion::Ordenar(false)),
            op("Ordenar de mayor a menor", "", Accion::Ordenar(true)),
            op(if filtrada { "Quitar el filtro" } else { "Filtrar" }, "Ctrl+Mayús+L", Accion::Filtro),
            op("Insertar gráfico…", "", Accion::MenuGrafico),
            op("Combinar o separar celdas", "", Accion::Combinar),
            op("Alinear arriba", "", Accion::AlinV(0)),
            op("Centrar en vertical", "", Accion::AlinV(1)),
            op(if fijas { "Movilizar filas y columnas" } else { "Inmovilizar hasta aquí" }, "", Accion::Inmovilizar),
            self.split_menu_entry(),
        ]);
        self.abrir_menu(x, y, v);
    }
    /// Replaces the found text with another.
    pub(super) fn reemplazar(&mut self, todo: bool) {
        let (Some(de), Some(a)) = (self.busca.as_ref().map(|b| b.texto.clone()), self.reemplazo.as_ref().map(|r| r.texto.clone())) else { return };
        if de.is_empty() || self.buscando.is_some() {
            return;
        }
        if matches!(self.vista(), Some(Vista::Word(_))) {
            return self.reemplazar_word(&a, todo);
        }
        if matches!(self.vista(), Some(Vista::Laminas(_))) {
            return self.reemplazar_laminas(&a, todo);
        }
        let Some(patron) = self.patron() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        let hoja = v.idx;
        let sitios: Vec<_> = if todo { v.hallazgos.clone() } else { v.hallazgos.get(v.cual).copied().into_iter().collect() };
        let total = sitios.len();
        let nuevas: Vec<_> = sitios
            .into_iter()
            .filter_map(|(f, c)| {
                let t = v.libro.para_editar(&h, f, c);
                let n = patron.reemplazar(&t, &a).0;
                (n != t).then_some((f, c, n))
            })
            .collect();
        let n = nuevas.len();
        if n > 0 && self.editar(|e, v| e.escribir(&mut v.libro, hoja, nuevas)).is_none() {
            return;
        }
        if n < total {
            self.anotar(trf!("{} de {}: el resto es el resultado de una fórmula o un formato", n, total));
        } else if todo {
            self.anotar(if n == 1 { "1 celda cambiada".into() } else { trf!("{} celdas cambiadas", n) });
        }
        if !todo {
            // The replaced one leaves the list: the next takes its place.
            self.siguiente(if n > 0 { 0 } else { 1 });
        }
    }
    pub(super) fn confirmar_nombre(&mut self) {
        let Some((i, c)) = self.nombre_hoja.take() else { return };
        self.editar(|e, v| e.renombrar(&mut v.libro, i, c.texto.trim()));
    }
    fn autosuma(&mut self, hoja: usize, r: Rango, (f, c): (u32, u32)) {
        let Some(h) = self.vista_hoja().and_then(|v| v.hoja()) else { return };
        let num = |f: u32, c: u32| h.celda(f, c).is_some_and(|x| x.tipo == Tipo::Num);
        if (r.f0, r.c0) != (r.f1, r.c1) && r.f1 < MAX_FILAS - 1 && r.c1 < MAX_COLS - 1 {
            // A total below each selected column.
            let suma = suma_local();
            let v: Vec<_> = (r.c0..=r.c1).map(|c| (r.f1 + 1, c, format!("={suma}({})", Rango { c0: c, c1: c, ..r }.a1()))).collect();
            self.editar(|e, v2| e.escribir(&mut v2.libro, hoja, v));
            return;
        }
        let mut a = f;
        while a > 0 && num(a - 1, c) {
            a -= 1;
        }
        let mut b = c;
        while b > 0 && num(f, b - 1) {
            b -= 1;
        }
        let t = if a < f { Rango { f0: a, c0: c, f1: f - 1, c1: c }.a1() } else if b < c { Rango { f0: f, c0: b, f1: f, c1: c - 1 }.a1() } else { String::new() };
        if self.empezar_celda(Some(&format!("={}({t})", suma_local()))) {
            if let Some(e) = self.pestanas.get_mut(self.actual).and_then(|p| p.celda.as_mut()) {
                let n = e.campo.texto.len() - 1;
                e.campo.poner(n, false);
            }
        }
    }
}

pub(super) const TAMANOS: [f32; 18] = [6., 8., 9., 10., 11., 12., 14., 16., 18., 20., 22., 24., 28., 32., 36., 48., 60., 72.];
pub(super) const FUENTES: [&str; 12] = ["Calibri", "Cambria", "Arial", "Times New Roman", "Courier New", "Georgia", "Verdana", "Tahoma", "Trebuchet MS", "Garamond", "Consolas", "Comic Sans MS"];
pub(super) fn otro_tam(t: f32, d: i32) -> f32 {
    if d > 0 { TAMANOS.iter().copied().find(|x| *x > t + 0.01).unwrap_or(t + 8.) } else { TAMANOS.iter().rev().copied().find(|x| *x < t - 0.01).unwrap_or(t) }
}
/// Name being typed right at the end of the text.
pub(super) fn palabra(t: &str) -> &str {
    let i = t.char_indices().rev().take_while(|(_, c)| c.is_alphabetic() || *c == '.').last().map_or(t.len(), |x| x.0);
    // After a digit or a `$` it is a reference.
    if t[..i].ends_with(|c: char| c.is_ascii_digit() || c == '$' || c == '!') { "" } else { &t[i..] }
}
fn extremos(d: (Option<u32>, Option<u32>)) -> Option<((u32, u32), (u32, u32))> {
    match d {
        (Some(f), Some(c)) => Some(((f, c), (f, c))),
        (None, Some(c)) => Some(((0, c), (MAX_FILAS - 1, c))),
        (Some(f), None) => Some(((f, 0), (f, MAX_COLS - 1))),
        _ => None,
    }
}
/// F4: the reference next to the cursor cycles through `A1`, `$A$1`, `A$1` and `$A1`.
fn fijar(t: &str, cur: usize) -> Option<(String, usize, usize)> {
    let es = |c: char| c.is_ascii_alphanumeric() || c == '$';
    let a = t[..cur].char_indices().rev().take_while(|x| es(x.1)).last().map_or(cur, |x| x.0);
    let b = t[cur..].char_indices().find(|x| !es(x.1)).map_or(t.len(), |x| cur + x.0);
    let r = &t[a..b];
    let (f, c) = ::hoja::referencia(r)?;
    let (pc, pf) = (r.starts_with('$'), r[1..].contains('$'));
    let (x, y) = match (pc, pf) {
        (false, false) => ("$", "$"),
        (true, true) => ("", "$"),
        (false, true) => ("$", ""),
        (true, false) => ("", ""),
    };
    let n = format!("{x}{}{y}{}", letras(c), f + 1);
    Some((format!("{}{n}{}", &t[..a], &t[b..]), a, a + n.len()))
}
/// Block of cells with data around one, without its header if it seems to have one.
pub(super) fn bloque_entero(h: &::hoja::Hoja, f: u32, c: u32) -> Rango {
    let mut r = Rango::una(f, c);
    let hay = |r: Rango| h.en_rango(r).any(|x| x.1.tipo != Tipo::Vacia);
    // The rows in one go: looking at a column costs as much as there are rows.
    loop {
        let a = r;
        while r.f0 > 0 && hay(Rango { f0: r.f0 - 1, f1: r.f0 - 1, ..r }) {
            r.f0 -= 1;
        }
        while r.f1 + 1 < MAX_FILAS && hay(Rango { f0: r.f1 + 1, f1: r.f1 + 1, ..r }) {
            r.f1 += 1;
        }
        if r.c0 > 0 && hay(Rango { c0: r.c0 - 1, c1: r.c0 - 1, ..r }) {
            r.c0 -= 1;
        }
        if r.c1 + 1 < MAX_COLS && hay(Rango { c0: r.c1 + 1, c1: r.c1 + 1, ..r }) {
            r.c1 += 1;
        }
        if a == r {
            break;
        }
    }
    r
}
/// The same without the title row.
fn bloque(h: &::hoja::Hoja, f: u32, c: u32) -> Rango {
    let r = bloque_entero(h, f, c);
    let tipo = |f: u32, c: u32| h.celda(f, c).map_or(Tipo::Vacia, |x| x.tipo);
    let texto = |t: Tipo| matches!(t, Tipo::Compartido | Tipo::Propio);
    let cabecera = r.f1 > r.f0 && (r.c0..=r.c1).all(|c| texto(tipo(r.f0, c))) && (r.c0..=r.c1).any(|c| !texto(tipo(r.f0 + 1, c)));
    Rango { f0: r.f0 + cabecera as u32, ..r }
}
/// Replaces case-insensitively, the way the box searches.
#[cfg(test)]
pub(super) fn cambiar(t: &str, de: &str, a: &str) -> String {
    let aguja: Vec<char> = de.chars().flat_map(char::to_lowercase).collect();
    // Each character in lower case with the piece it comes from.
    let v: Vec<(char, usize, usize)> = t.char_indices().flat_map(|(i, c)| c.to_lowercase().map(move |m| (m, i, i + c.len_utf8()))).collect();
    let (mut o, mut i, mut fin) = (String::new(), 0, 0);
    while i < v.len() {
        if !aguja.is_empty() && i + aguja.len() <= v.len() && aguja.iter().zip(&v[i..]).all(|(a, b)| *a == b.0) && v[i].1 >= fin {
            o += &t[fin..v[i].1];
            o += a;
            fin = v[i + aguja.len() - 1].2;
            i += aguja.len();
        } else {
            i += 1;
        }
    }
    o + &t[fin..]
}
/// SUM as the locale writes it, for AutoSum.
fn suma_local() -> &'static str {
    ::hoja::catalogo::por_ingles("SUM").map_or("SUM", |f| f.nombre())
}
#[cfg(test)]
mod pruebas_texto {
    use super::*;
    #[test]
    fn referencias_fijas_y_palabras() {
        let mut t = "=SUMA(B12;C3)".to_string();
        let mut v = vec![];
        for _ in 0..4 {
            let (n, _, _) = fijar(&t, 8).unwrap();
            v.push(n[6..n.find(';').unwrap()].to_string());
            t = n;
        }
        assert_eq!(v, ["$B$12", "B$12", "$B12", "B12"]);
        assert_eq!((palabra("=A1+PROM"), palabra("=B$SU"), palabra("=A1")), ("PROM", "", ""));
        assert_eq!(cambiar("Año año AÑOS", "AÑO", "x"), "x x xS");
        assert_eq!((otro_tam(11., 1), otro_tam(11., -1), otro_tam(6., -1)), (12., 10., 6.));
    }
}
