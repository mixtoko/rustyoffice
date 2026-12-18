//! Modelo de un documento de Word con todas las propiedades ya resueltas. Medidas en puntos.
mod estilos;
mod formulas;
pub mod combinar;
pub mod idioma;
mod lector;
pub mod edicion;
mod numeracion;
pub mod nuevo;
pub mod exportar;
pub mod rtf;
pub mod html;
#[cfg(test)]
mod edicion_pruebas;
#[cfg(test)]
mod maqueta_pruebas;
#[cfg(test)]
mod disposicion_pruebas;

pub use ecuaciones;
pub use ooxml::grafico::Grafico;
pub use ooxml::tema::Color;
pub use ooxml::Error;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Subrayado {
    Simple,
    Doble,
    Puntos,
    Rayas,
}
/// Propiedades de carácter.
#[derive(Clone, Debug, PartialEq)]
pub struct PropC {
    pub fuente: Arc<str>,
    pub tam: f32,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: Option<Subrayado>,
    pub tachado: bool,
    pub color: Option<Color>,
    pub fondo: Option<Color>,
    /// 1 superíndice, -1 subíndice.
    pub posicion: i8,
    pub elevacion: f32,
    pub mayusculas: bool,
    pub versalitas: bool,
    pub oculto: bool,
    pub espaciado: f32,
    pub enlace: Option<Arc<str>>,
    /// Comentarios que abarcan este texto: sus posiciones en `Documento::comentarios`, separadas por espacios.
    pub comentario: Option<Arc<str>>,
    /// Cambio registrado del que forma parte.
    pub cambio: Option<Arc<Revision>>,
    /// Idioma para la ortografía: ver `idioma`.
    pub idioma: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoRev {
    Insertado,
    Borrado,
    Formato,
}
/// Cambio registrado: quién y cuándo.
#[derive(Clone, Debug, PartialEq)]
pub struct Revision {
    pub tipo: TipoRev,
    pub autor: Arc<str>,
    pub fecha: Arc<str>,
}
/// Comentario con su texto ya leído.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comentario {
    pub id: String,
    pub autor: String,
    pub iniciales: String,
    pub fecha: String,
    pub texto: String,
    /// Posición del comentario al que responde.
    pub padre: Option<usize>,
    pub resuelto: bool,
}
impl Default for PropC {
    fn default() -> Self {
        PropC {
            fuente: "Times New Roman".into(),
            tam: 10.,
            negrita: false,
            cursiva: false,
            subrayado: None,
            tachado: false,
            color: None,
            fondo: None,
            posicion: 0,
            elevacion: 0.,
            mayusculas: false,
            versalitas: false,
            oculto: false,
            espaciado: 0.,
            enlace: None,
            comentario: None,
            cambio: None,
            idioma: idioma::SIN_INDICAR,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Alin {
    #[default]
    Izquierda,
    Centro,
    Derecha,
    Justificado,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Interlinea {
    /// Múltiplo de la altura natural.
    Multiple(f32),
    Minimo(f32),
    Exacto(f32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lado {
    pub grosor: f32,
    pub color: Color,
    pub estilo: TipoLado,
    pub espacio: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TipoLado {
    Simple,
    Doble,
    Puntos,
    Rayas,
}
/// Arriba, derecha, abajo, izquierda.
pub type Bordes = [Option<Lado>; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tabulador {
    pub pos: f32,
    pub tipo: Alin,
    pub decimal: bool,
    pub lider: Option<char>,
}
/// Propiedades de párrafo.
#[derive(Clone, Debug, PartialEq)]
pub struct PropP {
    pub estilo: String,
    pub alin: Alin,
    pub izq: f32,
    pub der: f32,
    /// Sangría de la primera línea; negativa si es francesa.
    pub primera: f32,
    pub antes: f32,
    pub despues: f32,
    pub contextual: bool,
    pub interlinea: Interlinea,
    pub con_siguiente: bool,
    pub lineas_juntas: bool,
    pub salto_antes: bool,
    pub viudas: bool,
    pub tabs: Vec<Tabulador>,
    pub bordes: Bordes,
    pub fondo: Option<Color>,
    pub num: Option<(i64, usize)>,
    /// Nivel de esquema (0 es el de los títulos principales), para el índice.
    pub esquema: Option<u8>,
}
impl Default for PropP {
    fn default() -> Self {
        PropP {
            estilo: String::new(),
            alin: Alin::Izquierda,
            izq: 0.,
            der: 0.,
            primera: 0.,
            antes: 0.,
            despues: 0.,
            contextual: false,
            interlinea: Interlinea::Multiple(1.),
            con_siguiente: false,
            lineas_juntas: false,
            salto_antes: false,
            viudas: true,
            tabs: vec![],
            bordes: [None; 4],
            fondo: None,
            num: None,
            esquema: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Cont {
    Texto(String),
    Tab,
    SaltoLinea,
    SaltoPagina,
    SaltoColumna,
    NumPagina,
    NumPaginas,
    /// Llamada a una nota: índice en `Documento::notas`.
    Nota(usize),
    Objeto(Arc<Objeto>),
    Ecuacion(Arc<ecuaciones::Ecuacion>),
}
#[derive(Clone, Debug)]
pub struct Trozo {
    pub prop: Arc<PropC>,
    pub cont: Cont,
}
#[derive(Clone, Debug)]
pub struct Marca {
    pub texto: String,
    pub prop: Arc<PropC>,
    pub alin: Alin,
    /// Tras la marca: tabulador, o espacio, o nada.
    pub tab: bool,
    pub espacio: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Parrafo {
    pub prop: PropP,
    pub trozos: Vec<Trozo>,
    /// Propiedades de la marca de párrafo: dan la altura si está vacío.
    pub fin: Arc<PropC>,
    pub marca: Option<Marca>,
    /// Elemento del que sale, o cero si no se puede editar.
    pub id: u32,
    /// De dónde sale cada parte de `logico()`, en orden y sin huecos.
    pub fuentes: Vec<Fuente>,
    /// La marca de párrafo es un cambio registrado.
    pub cambio_marca: Option<Arc<Revision>>,
}
/// Trozo del texto de un párrafo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fuente {
    /// Elemento del que sale, o cero si no se puede cambiar.
    pub id: u32,
    pub largo: u32,
    /// Es texto tal cual, y no un elemento que vale por un carácter.
    pub texto: bool,
    /// Texto borrado con el control de cambios: se ve, pero no se escribe en él.
    pub borrado: bool,
}
impl Cont {
    /// Lo que ocupa en `Parrafo::logico`.
    pub fn largo(&self) -> usize {
        if let Cont::Texto(s) = self { s.len() } else { 1 }
    }
}
impl Parrafo {
    /// Todo el contenido: lo que no es texto ocupa un carácter de control.
    pub fn logico(&self) -> String {
        self.trozos
            .iter()
            .map(|t| match &t.cont {
                Cont::Texto(s) => s.as_str(),
                Cont::Tab => "\t",
                Cont::SaltoLinea => "\n",
                Cont::SaltoPagina => "\u{c}",
                _ => "\u{1}",
            })
            .collect()
    }
    pub fn texto(&self) -> String {
        self.trozos
            .iter()
            .map(|t| match &t.cont {
                Cont::Texto(s) => s.as_str(),
                Cont::Tab => "\t",
                Cont::SaltoLinea => "\n",
                _ => "",
            })
            .collect()
    }
}
#[derive(Clone, Debug)]
pub enum Bloque {
    Parrafo(Parrafo),
    Tabla(Tabla),
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Vertical {
    #[default]
    Arriba,
    Centro,
    Abajo,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnionV {
    No,
    Inicio,
    Sigue,
}
#[derive(Clone, Debug)]
pub struct Celda {
    pub columnas: usize,
    pub union: UnionV,
    pub bloques: Vec<Bloque>,
    pub fondo: Option<Color>,
    pub bordes: Bordes,
    /// Arriba, derecha, abajo, izquierda.
    pub margen: [f32; 4],
    pub vertical: Vertical,
    pub ancho: Option<f32>,
}
#[derive(Clone, Debug, Default)]
pub struct Fila {
    /// Columnas de la rejilla saltadas al principio.
    pub antes: usize,
    pub celdas: Vec<Celda>,
    pub alto: f32,
    pub exacto: bool,
    pub cabecera: bool,
    pub no_partir: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnchoT {
    Auto,
    Puntos(f32),
    Fraccion(f32),
}
#[derive(Clone, Debug)]
pub struct Tabla {
    pub rejilla: Vec<f32>,
    pub filas: Vec<Fila>,
    pub alin: Alin,
    pub sangria: f32,
    pub ancho: AnchoT,
    pub fija: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Respecto {
    Pagina,
    Margen,
    /// Columna en horizontal, párrafo en vertical.
    Texto,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Donde {
    Desplazado(f32),
    /// 0 principio, 0.5 centro, 1 final.
    Alineado(f32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ajuste {
    /// El texto no se aparta.
    Ninguno,
    Cuadrado,
    ArribaAbajo,
}
#[derive(Clone, Debug)]
pub struct Ancla {
    pub h: (Respecto, Donde),
    pub v: (Respecto, Donde),
    pub ajuste: Ajuste,
    pub detras: bool,
    /// Arriba, derecha, abajo, izquierda.
    pub distancia: [f32; 4],
}
#[derive(Clone, Debug)]
pub struct Objeto {
    pub ancho: f32,
    pub alto: f32,
    /// `None` si va en la línea de texto.
    pub ancla: Option<Ancla>,
    pub dibujo: Dibujo,
}
#[derive(Clone, Debug)]
pub enum Dibujo {
    Imagen { datos: Arc<Vec<u8>>, recorte: [f32; 4] },
    Grafico(Box<Grafico>),
    Caja { bloques: Vec<Bloque>, fondo: Option<Color>, borde: Option<(f32, Color)>, margen: [f32; 4], vertical: Vertical, elipse: bool },
    Linea { grosor: f32, color: Color, sube: bool },
    /// Piezas con su posición (x, y, ancho, alto) dentro del grupo.
    Grupo(Vec<([f32; 4], Dibujo)>),
    /// Forma con su contorno (el `prst` de DrawingML) y, encima, lo que lleve: texto o imagen.
    Figura { geometria: Arc<str>, fondo: Option<Color>, borde: Option<(f32, Color)>, dentro: Option<Box<Dibujo>> },
    /// Text stretched to the box and turned `giro` degrees anticlockwise: watermarks and WordArt.
    Rotulo(Arc<Rotulo>),
    Hueco(String),
}

/// Text drawn as a shape: a watermark or WordArt.
#[derive(Clone, Debug, PartialEq)]
pub struct Rotulo {
    pub texto: String,
    pub fuente: Arc<str>,
    pub color: Color,
    /// 1 is opaque.
    pub opacidad: f32,
    /// Degrees, anticlockwise.
    pub giro: f32,
    /// Made by Word or LibreOffice as the page watermark.
    pub marca_agua: bool,
}
#[derive(Clone, Debug)]
pub struct Nota {
    pub marca: String,
    pub bloques: Vec<Bloque>,
    /// Va al final del documento y no al pie.
    pub final_: bool,
    /// Identificador en su parte.
    pub id: String,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inicio {
    Continua,
    Pagina,
    Par,
    Impar,
}
pub type Zona = Option<Arc<Vec<Bloque>>>;
#[derive(Clone, Debug)]
pub struct Seccion {
    pub inicio: Inicio,
    pub ancho: f32,
    pub alto: f32,
    /// Arriba, derecha, abajo, izquierda.
    pub margen: [f32; 4],
    pub dist_cabecera: f32,
    pub dist_pie: f32,
    pub columnas: usize,
    pub entre_columnas: f32,
    /// Normal, primera página, páginas pares.
    pub cabeceras: [Zona; 3],
    pub pies: [Zona; 3],
    pub primera_distinta: bool,
    pub num_inicial: Option<i64>,
    pub num_formato: String,
    pub vertical: Vertical,
    /// Page borders: top, right, bottom, left.
    pub bordes: Bordes,
    /// The borders' distance (`Lado::espacio`) counts from the text and not from the edge.
    pub bordes_texto: bool,
    /// A line between the columns.
    pub linea_columnas: bool,
    pub bloques: Vec<Bloque>,
}
impl Default for Seccion {
    fn default() -> Self {
        Seccion {
            inicio: Inicio::Pagina,
            ancho: 595.3,
            alto: 841.9,
            margen: [72.; 4],
            dist_cabecera: 36.,
            dist_pie: 36.,
            columnas: 1,
            entre_columnas: 36.,
            cabeceras: [None, None, None],
            pies: [None, None, None],
            primera_distinta: false,
            num_inicial: None,
            num_formato: "decimal".into(),
            vertical: Vertical::Arriba,
            bordes: [None; 4],
            bordes_texto: false,
            linea_columnas: false,
            bloques: vec![],
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Documento {
    pub secciones: Vec<Seccion>,
    pub notas: Vec<Nota>,
    pub pares_impares: bool,
    pub tab_defecto: f32,
    pub avisos: Vec<String>,
    pub comentarios: Vec<Comentario>,
    /// Hay cambios registrados.
    pub hay_cambios: bool,
    /// Se enseñan los cambios (insertado subrayado, borrado tachado); si no, como aceptados.
    pub ver_cambios: bool,
    /// Lo que se escriba queda registrado como cambio.
    pub registrar: bool,
    /// Colour of the pages (`w:background`).
    pub fondo: Option<Color>,
}
impl Documento {
    /// Texto de unos comentarios para enseñarlo al pasar por encima.
    pub fn texto_comentarios(&self, ids: &str) -> String {
        let v: Vec<String> = ids
            .split(' ')
            .filter_map(|i| self.comentarios.get(i.parse::<usize>().ok()?))
            .map(|c| if c.autor.is_empty() { c.texto.clone() } else { format!("{}: {}", c.autor, c.texto) })
            .collect();
        v.join("\n\n")
    }
}

pub use lector::{Imagenes, Partes};
pub use numeracion::{numero, simbolo};

/// Recorre todos los párrafos del documento: cuerpo, notas, encabezados y pies.
pub fn todos_los_parrafos<'a>(d: &'a Documento, f: &mut dyn FnMut(&'a Parrafo)) {
    for s in &d.secciones {
        parrafos(&s.bloques, f);
    }
    for n in &d.notas {
        parrafos(&n.bloques, f);
    }
    let mut vistas = std::collections::HashSet::new();
    for s in &d.secciones {
        for z in s.cabeceras.iter().chain(&s.pies).flatten() {
            if vistas.insert(Arc::as_ptr(z)) {
                parrafos(z, f);
            }
        }
    }
}

/// Recorre todos los párrafos de unos bloques, también dentro de tablas y cajas.
pub fn parrafos<'a>(b: &'a [Bloque], f: &mut dyn FnMut(&'a Parrafo)) {
    fn dibujo<'a>(d: &'a Dibujo, f: &mut dyn FnMut(&'a Parrafo)) {
        match d {
            Dibujo::Caja { bloques, .. } => parrafos(bloques, f),
            Dibujo::Grupo(v) => v.iter().for_each(|x| dibujo(&x.1, f)),
            Dibujo::Figura { dentro: Some(d), .. } => dibujo(d, f),
            _ => {}
        }
    }
    for x in b {
        match x {
            Bloque::Parrafo(p) => {
                f(p);
                for t in &p.trozos {
                    if let Cont::Objeto(o) = &t.cont {
                        dibujo(&o.dibujo, f);
                    }
                }
            }
            Bloque::Tabla(t) => t.filas.iter().flat_map(|f| &f.celdas).for_each(|c| parrafos(&c.bloques, f)),
        }
    }
}
