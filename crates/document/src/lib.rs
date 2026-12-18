//! Model of a Word document with all properties already resolved. Measurements in points.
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
pub mod fields;
pub mod watermark;
pub mod typography;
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
/// Character properties.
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
    /// 1 superscript, -1 subscript.
    pub posicion: i8,
    pub elevacion: f32,
    pub mayusculas: bool,
    pub versalitas: bool,
    pub oculto: bool,
    pub espaciado: f32,
    pub enlace: Option<Arc<str>>,
    /// Comments that span this text: their positions in `Documento::comentarios`, separated by spaces.
    pub comentario: Option<Arc<str>>,
    /// Tracked change it is part of.
    pub cambio: Option<Arc<Revision>>,
    /// Language for spell checking: see `idioma`.
    pub idioma: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoRev {
    Insertado,
    Borrado,
    Formato,
}
/// Tracked change: who and when.
#[derive(Clone, Debug, PartialEq)]
pub struct Revision {
    pub tipo: TipoRev,
    pub autor: Arc<str>,
    pub fecha: Arc<str>,
}
/// Comment with its text already read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comentario {
    pub id: String,
    pub autor: String,
    pub iniciales: String,
    pub fecha: String,
    pub texto: String,
    /// Position of the comment it replies to.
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
    /// Multiple of the natural height.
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
/// Top, right, bottom, left.
pub type Bordes = [Option<Lado>; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tabulador {
    pub pos: f32,
    pub tipo: Alin,
    pub decimal: bool,
    pub lider: Option<char>,
}
/// Paragraph properties.
#[derive(Clone, Debug, PartialEq)]
pub struct PropP {
    pub estilo: String,
    pub alin: Alin,
    pub izq: f32,
    pub der: f32,
    /// First line indent; negative if it is hanging.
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
    /// Outline level (0 is that of the main headings), for the table of contents.
    pub esquema: Option<u8>,
    /// This paragraph is the frame of a drop cap for the next one.
    pub drop_cap: Option<typography::DropCap>,
    /// `w:suppressAutoHyphens`: never hyphenated.
    pub no_hyphenation: bool,
    /// `w:suppressLineNumbers`: its lines are not numbered.
    pub no_line_numbers: bool,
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
            drop_cap: None,
            no_hyphenation: false,
            no_line_numbers: false,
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
    /// Note reference: index in `Documento::notas`.
    Nota(usize),
    Objeto(Arc<Objeto>),
    Ecuacion(Arc<ecuaciones::Ecuacion>),
    /// Date, time, author, title… worked out when it is laid out.
    Field(Arc<fields::Field>),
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
    /// After the marker: tab, or space, or nothing.
    pub tab: bool,
    pub espacio: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Parrafo {
    pub prop: PropP,
    pub trozos: Vec<Trozo>,
    /// Properties of the paragraph mark: they give the height if it is empty.
    pub fin: Arc<PropC>,
    pub marca: Option<Marca>,
    /// Element it comes from, or zero if it cannot be edited.
    pub id: u32,
    /// Where each part of `logico()` comes from, in order and without gaps.
    pub fuentes: Vec<Fuente>,
    /// The paragraph mark is a tracked change.
    pub cambio_marca: Option<Arc<Revision>>,
}
/// Piece of the text of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fuente {
    /// Element it comes from, or zero if it cannot be changed.
    pub id: u32,
    pub largo: u32,
    /// It is literal text, and not an element that counts as one character.
    pub texto: bool,
    /// Text deleted with track changes: it is shown, but it is not typed into.
    pub borrado: bool,
}
impl Cont {
    /// What it takes in `Parrafo::logico`.
    pub fn largo(&self) -> usize {
        if let Cont::Texto(s) = self { s.len() } else { 1 }
    }
}
impl Parrafo {
    /// All the content: what is not text takes one control character.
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
    /// Top, right, bottom, left.
    pub margen: [f32; 4],
    pub vertical: Vertical,
    pub ancho: Option<f32>,
}
#[derive(Clone, Debug, Default)]
pub struct Fila {
    /// Grid columns skipped at the start.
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
    /// Column horizontally, paragraph vertically.
    Texto,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Donde {
    Desplazado(f32),
    /// 0 start, 0.5 centre, 1 end.
    Alineado(f32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ajuste {
    /// The text is not pushed aside.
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
    /// Top, right, bottom, left.
    pub distancia: [f32; 4],
}
#[derive(Clone, Debug)]
pub struct Objeto {
    pub ancho: f32,
    pub alto: f32,
    /// `None` if it goes in the line of text.
    pub ancla: Option<Ancla>,
    pub dibujo: Dibujo,
}
#[derive(Clone, Debug)]
pub enum Dibujo {
    Imagen { datos: Arc<Vec<u8>>, recorte: [f32; 4] },
    Grafico(Box<Grafico>),
    Caja { bloques: Vec<Bloque>, fondo: Option<Color>, borde: Option<(f32, Color)>, margen: [f32; 4], vertical: Vertical, elipse: bool },
    Linea { grosor: f32, color: Color, sube: bool },
    /// Pieces with their position (x, y, width, height) inside the group.
    Grupo(Vec<([f32; 4], Dibujo)>),
    /// Shape with its outline (the DrawingML `prst`) and, on top, what it carries: text or image.
    Figura { geometria: Arc<str>, fondo: Option<Color>, borde: Option<(f32, Color)>, dentro: Option<Box<Dibujo>> },
    /// Text stretched to the box and turned `giro` degrees anticlockwise: watermarks and WordArt.
    Rotulo(Arc<Rotulo>),
    Hueco(String),
    /// Washed out, as Word's picture watermark (VML `gain`, DrawingML `a:lum`).
    Washout(Box<Dibujo>),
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
    /// Goes at the end of the document and not at the foot of the page.
    pub final_: bool,
    /// Identifier in its part.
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
    /// Top, right, bottom, left.
    pub margen: [f32; 4],
    pub dist_cabecera: f32,
    pub dist_pie: f32,
    pub columnas: usize,
    pub entre_columnas: f32,
    /// Default, first page, even pages.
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
    /// Widths and gaps of unequal columns; empty if they are equal.
    pub column_widths: Vec<(f32, f32)>,
    pub line_numbers: Option<typography::LineNumbers>,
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
            column_widths: vec![],
            line_numbers: None,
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
    /// There are tracked changes.
    pub hay_cambios: bool,
    /// Changes are shown (inserted underlined, deleted struck through); otherwise, as accepted.
    pub ver_cambios: bool,
    /// What is typed is recorded as a change.
    pub registrar: bool,
    /// Colour of the pages (`w:background`).
    pub fondo: Option<Color>,
    /// Automatic hyphenation (`w:autoHyphenation`).
    pub hyphenation: bool,
    /// Title, author… and file name, for the fields that show them.
    pub field_data: fields::FieldData,
}
impl Documento {
    /// Text of some comments to show it on hover.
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

/// Walks all the paragraphs of the document: body, notes, headers and footers.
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

/// Walks all the paragraphs of some blocks, also inside tables and boxes.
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
#[cfg(test)]
mod tests_typography;
