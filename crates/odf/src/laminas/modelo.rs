//! What ODP and PPTX have in common: each format is read into this and written from this.
//!
//! Measurements in EMU (360000 per centimetre), angles in degrees clockwise and colours
//! already resolved (no themes). `None` means "inherited" from its master or style.

pub type Emu = i64;
pub const CM: f64 = 360_000.;
pub const PT: f64 = 12_700.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub rgb: u32,
    /// From 0 (transparent) to 1.
    pub alfa: f32,
}
impl Color {
    pub fn de(rgb: u32) -> Color {
        Color { rgb, alfa: 1. }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Relleno {
    Nada,
    Solido(Color),
    Degradado(Degradado),
    Imagen { medio: usize, mosaico: bool },
    Trama(Hatch),
}

/// Lines of `color` over `background` (none: see-through), `angle` degrees counterclockwise from
/// horizontal, `distance` apart; `lines` 1 single, 2 crossed, 3 crossed with a diagonal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hatch {
    pub color: Color,
    pub background: Option<Color>,
    pub angle: f32,
    pub distance: Emu,
    pub lines: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Degradado {
    /// Position from 0 to 1 and colour.
    pub paradas: Vec<(f32, Color)>,
    /// Direction it advances, as in OOXML: 0 from left to right, 90 from top to bottom.
    pub angulo: f32,
    pub radial: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Guion {
    Solido,
    Punto,
    Raya,
    RayaPunto,
    RayaLarga,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Punta {
    Triangulo,
    Flecha,
    Sigilo,
    Ovalo,
    Rombo,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Linea {
    /// `None`: no line.
    pub color: Option<Color>,
    pub ancho: Emu,
    pub guion: Guion,
    pub ini: Option<Punta>,
    pub fin: Option<Punta>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Caja {
    pub x: Emu,
    pub y: Emu,
    pub w: Emu,
    pub h: Emu,
    pub rot: f64,
    pub fh: bool,
    pub fv: bool,
}
impl Caja {
    /// Point of the unrotated box, in fractions of its width and height.
    fn punto(&self, fx: f64, fy: f64) -> (f64, f64) {
        (self.x as f64 + self.w as f64 * fx, self.y as f64 + self.h as f64 * fy)
    }
    /// Start and end of a line or connector: opposite corners according to the flips, already rotated.
    pub fn extremos(&self) -> ((f64, f64), (f64, f64)) {
        let (mut a, mut b) = (self.punto(0., 0.), self.punto(1., 1.));
        if self.fh {
            std::mem::swap(&mut a.0, &mut b.0);
        }
        if self.fv {
            std::mem::swap(&mut a.1, &mut b.1);
        }
        if self.rot.abs() > 0.01 {
            let (cx, cy) = self.punto(0.5, 0.5);
            let (s, co) = self.rot.to_radians().sin_cos();
            let g = |p: (f64, f64)| (cx + (p.0 - cx) * co - (p.1 - cy) * s, cy + (p.0 - cx) * s + (p.1 - cy) * co);
            (a, b) = (g(a), g(b));
        }
        (a, b)
    }
    /// Connection point `idx` with the OOXML convention for a rectangle: 0 top, 1 left,
    /// 2 bottom, 3 right (middle of the side). With rotation, the point rotates with the shape.
    pub fn conexion(&self, idx: u32) -> Option<(f64, f64)> {
        let (fx, fy) = match idx {
            0 => (0.5, 0.),
            1 => (0., 0.5),
            2 => (0.5, 1.),
            3 => (1., 0.5),
            _ => return None,
        };
        let p = self.punto(fx, fy);
        if self.rot.abs() <= 0.01 {
            return Some(p);
        }
        let (cx, cy) = self.punto(0.5, 0.5);
        let (s, co) = self.rot.to_radians().sin_cos();
        Some((cx + (p.0 - cx) * co - (p.1 - cy) * s, cy + (p.0 - cx) * s + (p.1 - cy) * co))
    }
}

/// Which shapes each end of a connector is glued to: shape id and connection point (OOXML
/// convention, see `Caja::conexion`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Enlace {
    pub ini: Option<(u32, u32)>,
    pub fin: Option<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    M(f64, f64),
    L(f64, f64),
    C([f64; 6]),
    Q([f64; 4]),
    Z,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Camino {
    pub w: f64,
    pub h: f64,
    pub cmds: Vec<Cmd>,
    pub relleno: bool,
    pub linea: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tipo {
    /// OOXML preset shape (`rect`, `ellipse`, `star5`...) with its adjust values.
    Geom { prst: String, aj: Vec<(String, i64)> },
    Caminos(Vec<Camino>),
    /// Crop as fractions of each side: left, top, right, bottom.
    Imagen { medio: usize, recorte: [f64; 4] },
    Tabla(Tabla),
    Grupo(Vec<Forma>),
    /// `line`, `straightConnector1`, `bentConnector3`, `curvedConnector3`.
    Conector(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Titulo,
    TituloCentrado,
    Subtitulo,
    Cuerpo,
    Objeto,
    Notas,
    Fecha,
    Pie,
    Numero,
    Encabezado,
    MiniDiapo,
    Imagen,
    Grafico,
    Tabla,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marcador {
    pub clase: Clase,
    pub idx: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Forma {
    pub nombre: String,
    pub caja: Caja,
    pub tipo: Tipo,
    pub relleno: Option<Relleno>,
    pub linea: Option<Linea>,
    pub texto: Option<Cuerpo>,
    pub marcador: Option<Marcador>,
    /// Placeholder without content of its own: shows the master's prompt text.
    pub vacio: bool,
    pub descripcion: Option<String>,
    /// Identifier of the shape on its slide, only if something can name it (a connector).
    pub id: Option<u32>,
    /// Shapes a connector is glued to.
    pub enlace: Option<Enlace>,
    /// ODF-only attributes carried through PPTX (`extras::KEYS`).
    pub extras: Vec<(String, String)>,
}
impl Forma {
    pub fn nueva(tipo: Tipo) -> Forma {
        Forma { nombre: String::new(), caja: Caja::default(), tipo, relleno: None, linea: None, texto: None, marcador: None, vacio: false, descripcion: None, id: None, enlace: None, extras: vec![] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anclaje {
    Arriba,
    Medio,
    Abajo,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ajuste {
    Nada,
    /// Font shrunk to fit (scale from 0 to 1, or 1 if unknown).
    Encoger(f32),
    /// The shape grows with the text.
    Forma,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cuerpo {
    pub parrafos: Vec<Parrafo>,
    pub anclaje: Option<Anclaje>,
    /// Left, top, right, bottom.
    pub margenes: Option<[Emu; 4]>,
    pub ajuste: Option<Ajuste>,
    pub envolver: Option<bool>,
    /// Text rotated 90 degrees.
    pub vertical: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alin {
    Izq,
    Centro,
    Der,
    Just,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Espacio {
    /// 1 = single.
    Pct(f32),
    Pt(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Vineta {
    Nada,
    Car { c: String, fuente: Option<String>, color: Option<Color>, tam: Option<f32> },
    /// OOXML `buAutoNum` type (`arabicPeriod`, `alphaLcParenR`...).
    Num { tipo: String, inicio: u32 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Letra {
    pub fuente: Option<String>,
    pub tam: Option<f32>,
    pub negrita: Option<bool>,
    pub cursiva: Option<bool>,
    pub subrayado: Option<bool>,
    pub tachado: Option<bool>,
    pub color: Option<Color>,
    /// Vertical offset in percent (positive, superscript).
    pub base: Option<i32>,
    pub enlace: Option<String>,
}
impl Letra {
    /// Fills in what is missing from `o`.
    pub fn sobre(&mut self, o: &Letra) {
        macro_rules! c {
            ($($k:ident),*) => {$( if self.$k.is_none() { self.$k = o.$k.clone(); } )*};
        }
        c!(fuente, tam, negrita, cursiva, subrayado, tachado, color, base, enlace);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Campo {
    Numero,
    Fecha,
    Hora,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tramo {
    Texto(String, Letra),
    Salto(Letra),
    Campo(Campo, String, Letra),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parrafo {
    /// From 0 to 8.
    pub nivel: u8,
    pub alin: Option<Alin>,
    pub vineta: Option<Vineta>,
    pub marg_izq: Option<Emu>,
    /// First-line indent (negative to hang the bullet).
    pub sangria: Option<Emu>,
    pub interlineado: Option<Espacio>,
    pub antes: Option<Espacio>,
    pub despues: Option<Espacio>,
    pub tramos: Vec<Tramo>,
    /// Font at the end of the paragraph (gives empty paragraphs their height).
    pub fin: Letra,
}
impl Parrafo {
    pub fn texto(&self) -> String {
        self.tramos
            .iter()
            .map(|t| match t {
                Tramo::Texto(s, _) | Tramo::Campo(_, s, _) => s.as_str(),
                Tramo::Salto(_) => "\n",
            })
            .collect()
    }
    /// Fills in what is missing from `o` (without text).
    pub fn sobre(&mut self, o: &Parrafo) {
        macro_rules! c {
            ($($k:ident),*) => {$( if self.$k.is_none() { self.$k = o.$k.clone(); } )*};
        }
        c!(alin, vineta, marg_izq, sangria, interlineado, antes, despues);
        self.fin.sobre(&o.fin);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Celda {
    pub cuerpo: Cuerpo,
    pub relleno: Option<Relleno>,
    /// Left, right, top, bottom.
    pub bordes: [Option<Linea>; 4],
    pub cols: u32,
    pub filas: u32,
    /// Covered by another merged cell.
    pub tapada: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tabla {
    pub cols: Vec<Emu>,
    pub filas: Vec<(Emu, Vec<Celda>)>,
    pub primera_fila: bool,
    pub bandas: bool,
}

/// Format of one text level of a master: paragraph without text and its font in `fin`.
pub type Nivel = Parrafo;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patron {
    pub nombre: String,
    pub fondo: Option<Relleno>,
    /// Includes the placeholders (title, body, footer...) with their positions.
    pub formas: Vec<Forma>,
    pub titulo: Nivel,
    pub subtitulo: Nivel,
    /// Nine levels.
    pub cuerpo: Vec<Nivel>,
    pub otro: Nivel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transicion {
    /// Name of the OOXML element: `fade`, `push`, `wipe`, `cover`...
    pub nombre: String,
    /// Attributes of that element (`dir`, `orient`...).
    pub atrs: Vec<(String, String)>,
    pub dur_ms: Option<u32>,
    pub auto_ms: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lamina {
    pub patron: usize,
    pub nombre: Option<String>,
    pub fondo: Option<Relleno>,
    pub formas: Vec<Forma>,
    pub notas: Vec<Parrafo>,
    pub oculta: bool,
    /// Whether the master's shapes are shown.
    pub con_patron: bool,
    pub transicion: Option<Transicion>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Medio {
    /// Path inside the source file.
    pub origen: String,
    /// Lower-case extension (`png`, `jpeg`...).
    pub ext: String,
}

#[derive(Clone, Debug, Default)]
pub struct Pres {
    pub ancho: Emu,
    pub alto: Emu,
    pub patrones: Vec<Patron>,
    pub laminas: Vec<Lamina>,
    pub medios: Vec<Medio>,
    pub titulo: Option<String>,
    pub autor: Option<String>,
    pub avisos: std::collections::BTreeSet<String>,
    /// Layers of a drawing that are not the standard ones with their usual settings.
    pub layers: Vec<Layer>,
}

/// A drawing layer: whether its shapes are shown, printed and can be changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub printable: bool,
    pub locked: bool,
}
impl Pres {
    /// Index of the media item, without repeating it.
    pub fn medio(&mut self, origen: &str) -> usize {
        if let Some(i) = self.medios.iter().position(|m| m.origen == origen) {
            return i;
        }
        let ext = origen.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).filter(|e| e.len() <= 5 && !e.contains('/')).unwrap_or_else(|| "png".into());
        let ext = if ext == "jpg" { "jpeg".into() } else { ext };
        self.medios.push(Medio { origen: origen.into(), ext });
        self.medios.len() - 1
    }
}

/// Removes from a placeholder what its master already says.
pub fn reducir(f: &mut Forma, pat: &Patron) {
    let Some(m) = f.marcador else { return };
    let Some(t) = &mut f.texto else { return };
    for p in &mut t.parrafos {
        let n = match m.clase {
            Clase::Titulo | Clase::TituloCentrado => &pat.titulo,
            Clase::Subtitulo => &pat.subtitulo,
            Clase::Cuerpo | Clase::Objeto => pat.cuerpo.get(p.nivel as usize).unwrap_or(&pat.otro),
            _ => continue,
        };
        macro_rules! q {
            ($o:expr, $b:expr, $($k:ident),*) => {$( if $o.$k.is_some() && $o.$k == $b.$k { $o.$k = None; } )*};
        }
        q!(p, n, alin, vineta, marg_izq, sangria, interlineado, antes, despues);
        q!(p.fin, n.fin, fuente, tam, negrita, cursiva, subrayado, tachado, color, base);
        for tr in &mut p.tramos {
            let (Tramo::Texto(_, l) | Tramo::Salto(l) | Tramo::Campo(_, _, l)) = tr;
            q!(l, n.fin, fuente, tam, negrita, cursiva, subrayado, tachado, color, base);
        }
    }
}

/// The opposite of `reducir`: puts into a placeholder what it inherited from its master, to write it
/// as an ordinary shape (a drawing has no placeholders).
pub fn expandir(f: &mut Forma, pat: &Patron) {
    let Some(m) = f.marcador else { return };
    let Some(t) = &mut f.texto else { return };
    for p in &mut t.parrafos {
        let n = match m.clase {
            Clase::Titulo | Clase::TituloCentrado => &pat.titulo,
            Clase::Subtitulo => &pat.subtitulo,
            Clase::Cuerpo | Clase::Objeto => pat.cuerpo.get(p.nivel as usize).unwrap_or(&pat.otro),
            _ => &pat.otro,
        };
        p.sobre(n);
        for tr in &mut p.tramos {
            let (Tramo::Texto(_, l) | Tramo::Salto(l) | Tramo::Campo(_, _, l)) = tr;
            l.sobre(&n.fin);
        }
    }
}
