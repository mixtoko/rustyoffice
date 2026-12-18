//! Lo que tienen en común ODP y PPTX: cada formato se lee a esto y se escribe desde esto.
//!
//! Medidas en EMU (360000 por centímetro), ángulos en grados en el sentido de las agujas del
//! reloj y colores ya resueltos (sin temas). `None` es «heredado» de su patrón o estilo.

pub type Emu = i64;
pub const CM: f64 = 360_000.;
pub const PT: f64 = 12_700.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub rgb: u32,
    /// De 0 (transparente) a 1.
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
}

#[derive(Clone, Debug, PartialEq)]
pub struct Degradado {
    /// Posición de 0 a 1 y color.
    pub paradas: Vec<(f32, Color)>,
    /// Hacia dónde avanza, como en OOXML: 0 de izquierda a derecha, 90 de arriba abajo.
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
    /// `None`: sin línea.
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
    /// Forma prefijada de OOXML (`rect`, `ellipse`, `star5`...) con sus ajustes.
    Geom { prst: String, aj: Vec<(String, i64)> },
    Caminos(Vec<Camino>),
    /// Recorte en fracciones de cada lado: izquierda, arriba, derecha, abajo.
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
    /// Marcador sin contenido propio: enseña el texto de ayuda del patrón.
    pub vacio: bool,
    pub descripcion: Option<String>,
}
impl Forma {
    pub fn nueva(tipo: Tipo) -> Forma {
        Forma { nombre: String::new(), caja: Caja::default(), tipo, relleno: None, linea: None, texto: None, marcador: None, vacio: false, descripcion: None }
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
    /// Letra encogida para que quepa (escala de 0 a 1, o 1 si no se sabe).
    Encoger(f32),
    /// La forma crece con el texto.
    Forma,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cuerpo {
    pub parrafos: Vec<Parrafo>,
    pub anclaje: Option<Anclaje>,
    /// Izquierda, arriba, derecha, abajo.
    pub margenes: Option<[Emu; 4]>,
    pub ajuste: Option<Ajuste>,
    pub envolver: Option<bool>,
    /// Texto girado 90 grados.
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
    /// 1 = sencillo.
    Pct(f32),
    Pt(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Vineta {
    Nada,
    Car { c: String, fuente: Option<String>, color: Option<Color>, tam: Option<f32> },
    /// Tipo de `buAutoNum` de OOXML (`arabicPeriod`, `alphaLcParenR`...).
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
    /// Desplazamiento vertical en porcentaje (positivo, superíndice).
    pub base: Option<i32>,
    pub enlace: Option<String>,
}
impl Letra {
    /// Completa lo que falta con `o`.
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
    /// De 0 a 8.
    pub nivel: u8,
    pub alin: Option<Alin>,
    pub vineta: Option<Vineta>,
    pub marg_izq: Option<Emu>,
    /// Sangría de la primera línea (negativa para colgar la viñeta).
    pub sangria: Option<Emu>,
    pub interlineado: Option<Espacio>,
    pub antes: Option<Espacio>,
    pub despues: Option<Espacio>,
    pub tramos: Vec<Tramo>,
    /// Letra del final del párrafo (da la altura de los vacíos).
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
    /// Completa lo que falta con `o` (sin texto).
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
    /// Izquierda, derecha, arriba, abajo.
    pub bordes: [Option<Linea>; 4],
    pub cols: u32,
    pub filas: u32,
    /// Tapada por otra combinada.
    pub tapada: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tabla {
    pub cols: Vec<Emu>,
    pub filas: Vec<(Emu, Vec<Celda>)>,
    pub primera_fila: bool,
    pub bandas: bool,
}

/// Formato de un nivel de texto de un patrón: párrafo sin texto y su letra en `fin`.
pub type Nivel = Parrafo;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patron {
    pub nombre: String,
    pub fondo: Option<Relleno>,
    /// Incluye los marcadores (título, cuerpo, pie...) con su sitio.
    pub formas: Vec<Forma>,
    pub titulo: Nivel,
    pub subtitulo: Nivel,
    /// Nueve niveles.
    pub cuerpo: Vec<Nivel>,
    pub otro: Nivel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transicion {
    /// Nombre del elemento de OOXML: `fade`, `push`, `wipe`, `cover`...
    pub nombre: String,
    /// Atributos de ese elemento (`dir`, `orient`...).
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
    /// Si se ven las formas del patrón.
    pub con_patron: bool,
    pub transicion: Option<Transicion>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Medio {
    /// Ruta dentro del archivo de origen.
    pub origen: String,
    /// Extensión en minúsculas (`png`, `jpeg`...).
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
}
impl Pres {
    /// Índice del medio, sin repetirlo.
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

/// Quita a un marcador lo que ya dice su patrón.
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
