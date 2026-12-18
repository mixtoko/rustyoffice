//! CSV import choosing separator, quotes, encoding and the type of each column,
//! and the options used when a sheet is saved as CSV.
use super::datos::{Acc, Panel, FILA};
use super::*;
use ::hoja::csv::{self, Opciones, Salida, TipoColumna, CODIFICACIONES};

pub(super) struct PanelCsv {
    pub pestana: u64,
    pub foco: Option<u8>,
    /// Custom separator and first line, as typed.
    pub otro: Campo,
    pub fila: Campo,
    ruta: PathBuf,
    bytes: Vec<u8>,
    o: Opciones,
    /// Start of the file in the chosen encoding, for the preview.
    muestra: String,
    vista: Vec<Vec<String>>,
    columna: usize,
    desde_col: usize,
    /// Only the options to save as CSV.
    salida: bool,
}
const ANCHO: f32 = 720.;
const ALTO: f32 = 500.;
const FILAS_VISTA: usize = 12;
const SEPARADORES: [(u8, &str); 4] = [(b',', "Coma"), (b';', "Punto y coma"), (b'\t', "Tabulador"), (b' ', "Espacio")];

impl PanelCsv {
    pub fn rodar(&mut self, d: f64) {
        let n = self.vista.iter().map(Vec::len).max().unwrap_or(0);
        self.desde_col = (self.desde_col as i64 + d.signum() as i64).clamp(0, n.saturating_sub(1) as i64) as usize;
    }
    fn rehacer(&mut self, decodificar: bool) {
        if decodificar {
            let b = &self.bytes[..self.bytes.len().min(64 * 1024)];
            self.muestra = csv::decodificar_con(b, self.o.codigo);
        }
        if let Some(c) = self.otro.texto.bytes().next().filter(|_| !SEPARADORES.iter().any(|s| s.0 == self.o.sep)) {
            if c.is_ascii() {
                self.o.sep = c;
            }
        }
        self.o.desde = self.fila.texto.trim().parse::<u32>().map_or(0, |n| n.saturating_sub(1));
        self.vista = csv::campos(&self.muestra, &self.o, FILAS_VISTA);
        let n = self.vista.iter().map(Vec::len).max().unwrap_or(0);
        self.columna = self.columna.min(n.saturating_sub(1));
    }
    fn cambiar_tipo(&mut self, c: usize) {
        if self.o.tipos.len() <= c {
            self.o.tipos.resize(c + 1, TipoColumna::Estandar);
        }
        self.o.tipos[c] = self.o.tipos[c].siguiente();
        self.columna = c;
    }
}

impl App {
    /// Data > Import CSV: the next file chosen opens with the dialog.
    pub(super) fn pedir_csv(&mut self) -> Option<Orden2> {
        self.datos.importar = true;
        Some(Orden2::Dialogo)
    }
    /// A CSV that is going to be opened: with the dialog if it was asked for or the guess is doubtful.
    pub(super) fn abrir_csv(&mut self, ruta: &Path) -> bool {
        let pedido = std::mem::take(&mut self.datos.importar);
        if clase(ruta) != Clase::Csv {
            return false;
        }
        let ya = self.pestanas.iter().any(|p| p.ruta == ruta);
        if ya && !pedido {
            return false;
        }
        let Ok(m) = std::fs::metadata(ruta) else { return false };
        if m.len() > 512 << 20 {
            return false;
        }
        let duda = || {
            use std::io::Read;
            let mut b = vec![];
            let ok = std::fs::File::open(ruta).and_then(|f| f.take(64 * 1024).read_to_end(&mut b)).is_ok();
            ok && csv::detectar(&b).1
        };
        if !pedido && !duda() {
            return false;
        }
        let Ok(bytes) = std::fs::read(ruta) else { return false };
        let (o, _) = csv::detectar(&bytes);
        let otro = Campo::nuevo(&if SEPARADORES.iter().any(|x| x.0 == o.sep) { String::new() } else { (o.sep as char).to_string() });
        let fila = Campo::nuevo(&(o.desde + 1).to_string());
        let mut p = PanelCsv { pestana: self.pestana_actual(), foco: None, otro, fila, ruta: ruta.to_path_buf(), bytes, o, muestra: String::new(), vista: vec![], columna: 0, desde_col: 0, salida: false };
        p.rehacer(true);
        self.datos.panel = Some(Panel::Csv(Box::new(p)));
        true
    }
    /// Data > CSV options: how sheets are written when saved as CSV.
    pub(super) fn opciones_salida(&mut self) {
        let s = self.datos.salida.clone();
        let o = Opciones { sep: s.sep, comillas: Some(b'"'), codigo: s.codigo, desde: 0, punto: s.comillas_siempre, juntar: false, tipos: vec![] };
        let propio = if SEPARADORES.iter().any(|x| x.0 == s.sep) { String::new() } else { (s.sep as char).to_string() };
        let otro = Campo::nuevo(&propio);
        let p = PanelCsv { pestana: self.pestana_actual(), foco: None, otro, fila: Campo::nuevo("1"), ruta: PathBuf::new(), bytes: vec![], o, muestra: String::new(), vista: vec![], columna: 0, desde_col: 0, salida: true };
        self.datos.panel = Some(Panel::Csv(Box::new(p)));
    }
    pub(super) fn accion_csv(&mut self, a: Acc) {
        let Some(Panel::Csv(p)) = &mut self.datos.panel else { return };
        p.foco = None;
        let mut decodificar = false;
        match a {
            Acc::CsvSep(i) => match SEPARADORES.get(i as usize) {
                Some(s) => p.o.sep = s.0,
                None => {
                    p.o.sep = 0;
                    p.foco = Some(0);
                    p.otro.todo();
                }
            },
            Acc::CsvOpcion(0) => p.o.juntar = !p.o.juntar,
            Acc::CsvOpcion(1) => {
                p.o.comillas = match p.o.comillas {
                    Some(b'"') => Some(b'\''),
                    Some(_) => None,
                    None => Some(b'"'),
                }
            }
            // For the save options, the same box means quoting every text.
            Acc::CsvOpcion(_) => p.o.punto = !p.o.punto,
            Acc::CsvCodigo => {
                let i = CODIFICACIONES.iter().position(|c| c.0 == p.o.codigo).unwrap_or(0);
                p.o.codigo = CODIFICACIONES[(i + 1) % CODIFICACIONES.len()].0;
                decodificar = true;
            }
            Acc::CsvTipo(c) => p.cambiar_tipo(c as usize),
            _ => {}
        }
        if !p.salida {
            p.rehacer(decodificar);
        }
    }
    pub(super) fn aceptar_csv(&mut self) {
        let Some(Panel::Csv(p)) = &mut self.datos.panel else { return };
        if !p.salida {
            p.rehacer(false);
        }
        let sep_otro = p.otro.texto.bytes().next();
        if p.o.sep == 0 {
            match sep_otro.filter(u8::is_ascii) {
                Some(c) => p.o.sep = c,
                None => return self.anotar("Escribe el separador, un solo carácter"),
            }
        }
        let Some(Panel::Csv(p)) = self.datos.panel.take() else { return };
        if p.salida {
            self.datos.salida = Salida { sep: p.o.sep, codigo: p.o.codigo, comillas_siempre: p.o.punto };
            return self.anotar("Las hojas se guardarán así como CSV");
        }
        let nombre = p.ruta.file_stem().map_or("Datos".into(), |n| n.to_string_lossy().into_owned());
        match csv::importar(&p.bytes, &p.o, &nombre) {
            Ok((l, e)) => {
                let titulo = p.ruta.file_name().map_or(nombre.clone(), |n| n.to_string_lossy().into_owned());
                self.anadir_nueva(titulo, Vista::Hoja(Box::new(VistaHoja::nueva(l))));
                if let Some(t) = self.pestanas.last_mut() {
                    t.editor = Some(e);
                }
            }
            Err(e) => self.anotar(e),
        }
    }
    pub(super) fn tecla_csv(&mut self, k: Tecla, m: Mods, texto: Option<&str>) {
        let Some(Panel::Csv(p)) = &mut self.datos.panel else { return };
        if let Some(i) = p.foco.filter(|_| !matches!(k, Tecla::Intro | Tecla::Esc | Tecla::Tab)) {
            let c = if i == 0 { &mut p.otro } else { &mut p.fila };
            c.tecla(k, m, texto);
            if !p.salida {
                p.rehacer(false);
            }
            return;
        }
        match k {
            Tecla::Esc if p.foco.is_some() => p.foco = None,
            Tecla::Esc => self.datos.panel = None,
            Tecla::Intro => self.aceptar_csv(),
            Tecla::Tab => {
                p.foco = match p.foco {
                    None if !p.salida => Some(1),
                    _ => None,
                }
            }
            Tecla::Izq => p.columna = p.columna.saturating_sub(1),
            Tecla::Der => p.columna += 1,
            Tecla::Letra(' ') if !p.salida => {
                let c = p.columna;
                p.cambiar_tipo(c);
            }
            _ => {}
        }
        if let Some(Panel::Csv(p)) = &mut self.datos.panel {
            let n = p.vista.iter().map(Vec::len).max().unwrap_or(1);
            p.columna = p.columna.min(n.saturating_sub(1));
            if p.columna < p.desde_col {
                p.desde_col = p.columna;
            }
        }
    }
    pub(super) fn pintar_csv(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(Panel::Csv(p)) = &self.datos.panel else { return };
        let (op, salida, foco, otro, fila, vista, columna, desde_col) = (p.o.clone(), p.salida, p.foco, p.otro.clone(), p.fila.clone(), p.vista.clone(), p.columna, p.desde_col);
        let titulo = if salida { "Opciones al guardar como CSV".to_string() } else { format!("Importar {}", p.ruta.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())) };
        let alto = if salida { 170. } else { ALTO };
        let ancho = if salida { 560. } else { ANCHO };
        let (x, y) = self.marco_panel(o, aw, ah, ancho, alto, &titulo, t);
        let mut yy = y + 36.;
        // Separators.
        let mut xx = x + 12.;
        xx += self.rotulo(o, "Separador:", xx, yy + 11., TAM, t.tenue, false) + 10.;
        let otro_sep = !SEPARADORES.iter().any(|s| s.0 == op.sep);
        for (i, (c, s)) in SEPARADORES.iter().enumerate() {
            xx += self.opcion_panel(o, xx, yy, s, op.sep == *c, Accion::Datos(Acc::CsvSep(i as u8)), t);
        }
        xx += self.opcion_panel(o, xx, yy, "Otro", otro_sep, Accion::Datos(Acc::CsvSep(9)), t);
        self.campo_panel(o, &otro, [xx, yy - 1., 34., 24.], 0, foco == Some(0), t);
        yy += 30.;
        // Encoding and quotes.
        let mut xx = x + 12.;
        xx += self.rotulo(o, "Codificación:", xx, yy + 11., TAM, t.tenue, false) + 8.;
        let cod = CODIFICACIONES.iter().find(|c| c.0 == op.codigo).map_or("UTF-8", |c| c.1);
        xx += self.boton(o, &format!("{cod} ▸"), xx, yy - 1., 24., Accion::Datos(Acc::CsvCodigo), t) + 16.;
        if salida {
            self.casilla_panel(o, xx, yy, "Comillas en todos los textos", op.punto, Accion::Datos(Acc::CsvOpcion(2)), t);
        } else {
            xx += self.rotulo(o, "Comillas:", xx, yy + 11., TAM, t.tenue, false) + 8.;
            let q = match op.comillas {
                Some(b'"') => "Dobles \"",
                Some(_) => "Simples '",
                None => "Ninguna",
            };
            xx += self.boton(o, &format!("{q} ▸"), xx, yy - 1., 24., Accion::Datos(Acc::CsvOpcion(1)), t) + 16.;
            xx += self.rotulo(o, "Desde la fila:", xx, yy + 11., TAM, t.tenue, false) + 8.;
            self.campo_panel(o, &fila, [xx, yy - 1., 60., 24.], 1, foco == Some(1), t);
            yy += 30.;
            let mut xx = x + 12.;
            xx += self.casilla_panel(o, xx, yy, "Juntar separadores", op.juntar, Accion::Datos(Acc::CsvOpcion(0)), t);
            self.casilla_panel(o, xx, yy, "Decimales con punto (1.5)", op.punto, Accion::Datos(Acc::CsvOpcion(2)), t);
            yy += 30.;
            self.vista_csv(o, x + 12., yy, ANCHO - 24., &op, &vista, columna, desde_col, t);
            self.rotulo(o, "Pulsa el título de una columna, o Espacio, para cambiar su tipo. ← → eligen columna.", x + 12., y + alto - 52., 12., t.tenue, false);
        }
        let w = self.boton(o, "Aceptar", x + 8., y + alto - 38., 30., Accion::Datos(Acc::Aceptar), t);
        self.boton(o, "Cancelar", x + 14. + w, y + alto - 38., 30., Accion::Datos(Acc::Cancelar), t);
    }
    /// Preview of the first lines, with the type of each column on top.
    #[allow(clippy::too_many_arguments)]
    fn vista_csv(&mut self, o: &mut Vec<Orden>, x: f32, y: f32, w: f32, op: &Opciones, vista: &[Vec<String>], columna: usize, desde: usize, t: &Tema) {
        let h = (FILAS_VISTA + 1) as f32 * FILA + 4.;
        o.push(Orden::Rect { x, y, w, h, color: t.campo });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        let n = vista.iter().map(Vec::len).max().unwrap_or(0);
        let tipo = |c: usize| op.tipos.get(c).copied().unwrap_or(TipoColumna::Estandar);
        o.push(Orden::Recorte { x, y, w, h });
        let mut cx = x + 2.;
        for c in desde..n {
            if cx > x + w {
                break;
            }
            // Width from the longest of the first lines.
            let largo = vista.iter().filter_map(|f| f.get(c)).map(|s| s.chars().count()).max().unwrap_or(0);
            let cw = (largo as f32 * 7. + 14.).clamp(70., 220.);
            let k = tipo(c);
            let cab = [cx, y + 2., cw - 2., FILA];
            o.push(Orden::Rect { x: cab[0], y: cab[1], w: cab[2], h: cab[3], color: if c == columna { t.cabecera_activa } else { t.barra } });
            self.recortado(o, &format!("{} · {}", ::hoja::letras(c as u32), k.nombre()), cab[0] + 4., cab[1] + 11., cw - 10., 12., t.texto);
            self.zonas.push((cab, Accion::Datos(Acc::CsvTipo(c as u16))));
            for (i, f) in vista.iter().enumerate() {
                let fy = y + 2. + (i + 1) as f32 * FILA;
                let s = f.get(c).map_or("", String::as_str).replace(['\n', '\r'], " ");
                let color = if k == TipoColumna::Ocultar { t.tenue } else { t.texto };
                self.recortado(o, &s, cx + 4., fy + 11., cw - 8., 12., color);
            }
            o.push(Orden::Rect { x: cx + cw - 1., y: y + 2., w: 1., h: h - 4., color: t.linea });
            cx += cw;
        }
        if vista.is_empty() {
            self.rotulo(o, "No hay nada que leer con estas opciones", x + 8., y + 14., TAM, t.tenue, false);
        }
        o.push(Orden::FinRecorte);
    }
}

/// Bytes of a sheet saved as CSV with the chosen options.
pub(super) fn exportar(l: &::hoja::Libro, i: usize, s: &Salida) -> Vec<u8> {
    csv::exportar_con(l, i, s)
}
