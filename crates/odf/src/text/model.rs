//! Neutral text document, between ODT and DOCX.
//!
//! Each format is read into this model and written from it: that way each format's rules live in
//! a single place and the round trip can be checked. Measurements in points; colours as `RRGGBB`.
//! Tab positions count from the page margin, as in Word.
pub use super::typography::{DropCap, LineNumbering};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sub {
    No,
    Simple,
    Doble,
    Grueso,
    Puntos,
    Rayas,
    Onda,
    Palabras,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Vert {
    Normal,
    Super,
    Sub,
}

/// Character formatting. `None` means inherit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropC {
    pub fuente: Option<String>,
    pub fuente_asia: Option<String>,
    pub fuente_cs: Option<String>,
    pub tam: Option<f32>,
    pub negrita: Option<bool>,
    pub cursiva: Option<bool>,
    pub subrayado: Option<Sub>,
    /// 0 no strikethrough, 1 single, 2 double.
    pub tachado: Option<u8>,
    pub vertical: Option<Vert>,
    /// `RRGGBB` or `auto`.
    pub color: Option<String>,
    /// Background colour of the text (highlight).
    pub resaltado: Option<String>,
    pub versalitas: Option<bool>,
    pub mayusculas: Option<bool>,
    pub oculto: Option<bool>,
    pub espaciado: Option<f32>,
    /// Horizontal scale in %.
    pub escala: Option<u16>,
    /// `es-ES`.
    pub idioma: Option<String>,
    pub contorno: Option<bool>,
    pub sombra: Option<bool>,
}
impl PropC {
    /// Overlays what `o` defines.
    pub fn encima(&mut self, o: &PropC) {
        macro_rules! m { ($($c:ident),*) => { $( if o.$c.is_some() { self.$c = o.$c.clone(); } )* } }
        m!(fuente, fuente_asia, fuente_cs, tam, negrita, cursiva, subrayado, tachado, vertical, color, resaltado, versalitas, mayusculas, oculto, espaciado, escala, idioma, contorno, sombra);
    }
    pub fn vacio(&self) -> bool {
        *self == PropC::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alin {
    Izq,
    Centro,
    Der,
    Just,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Interl {
    /// Multiple of single line spacing.
    Prop(f32),
    Exacto(f32),
    Minimo(f32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TipoTab {
    Izq,
    Centro,
    Der,
    Decimal,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub pos: f32,
    pub tipo: TipoTab,
    pub relleno: Option<char>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EstiloBorde {
    Simple,
    Doble,
    Puntos,
    Rayas,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Borde {
    pub ancho: f32,
    pub estilo: EstiloBorde,
    pub color: String,
    /// Spacing from the text.
    pub espacio: f32,
}
/// Top, bottom, left, right. `Some(None)` is an explicit "no border".
pub type Bordes = [Option<Option<Borde>>; 4];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropP {
    pub alin: Option<Alin>,
    pub izq: Option<f32>,
    pub der: Option<f32>,
    /// First-line indent; negative is a hanging indent.
    pub primera: Option<f32>,
    pub antes: Option<f32>,
    pub despues: Option<f32>,
    pub interlineado: Option<Interl>,
    pub tabs: Option<Vec<Tab>>,
    pub con_siguiente: Option<bool>,
    pub juntas: Option<bool>,
    pub viudas: Option<bool>,
    pub salto_antes: Option<bool>,
    pub fondo: Option<String>,
    pub bordes: Option<Bordes>,
    /// Outline level, 1 to 9.
    pub esquema: Option<u8>,
    pub dcha_izq: Option<bool>,
    pub drop_cap: Option<DropCap>,
    pub hyphenate: Option<bool>,
    pub line_numbers: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TipoEstilo {
    Parrafo,
    Caracter,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Estilo {
    /// Internal name in the source format (`Heading_20_1`, `Heading1`…).
    pub id: String,
    /// Name the user sees.
    pub nombre: String,
    pub tipo: TipoEstilo,
    pub padre: Option<String>,
    pub siguiente: Option<String>,
    pub pp: PropP,
    pub pc: PropC,
    /// List and level set by the style (numbered headings).
    pub lista: Option<(usize, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FormatoNum {
    Decimal,
    CeroDecimal,
    LetraMin,
    LetraMay,
    RomanoMin,
    RomanoMay,
    Vineta,
    Ninguno,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sigue {
    Tab,
    Espacio,
    Nada,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Nivel {
    pub formato: FormatoNum,
    /// As in Word: `%1.%2.`; for bullets, the character.
    pub texto: String,
    pub inicio: u32,
    pub izq: f32,
    /// Hanging indent (positive).
    pub sangria: f32,
    pub tab: Option<f32>,
    pub sigue: Sigue,
    pub alin: Alin,
    pub pc: PropC,
}
impl Default for Nivel {
    fn default() -> Nivel {
        Nivel { formato: FormatoNum::Decimal, texto: "%1.".into(), inicio: 1, izq: 36., sangria: 18., tab: None, sigue: Sigue::Tab, alin: Alin::Izq, pc: PropC::default() }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lista {
    /// Name of the ODF list style, if it had one.
    pub nombre: Option<String>,
    pub niveles: Vec<Nivel>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnLista {
    pub lista: usize,
    /// Numberings that continue the count share an instance.
    pub instancia: u32,
    pub nivel: u8,
    /// Restarts the count here at this number.
    pub reinicio: Option<u32>,
    /// Paragraph inside the list but without a number (`list-header`).
    pub sin_numero: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Salto {
    Linea,
    Pagina,
    Columna,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Campo {
    Pagina,
    Paginas,
    Fecha,
    Hora,
    Titulo,
    Asunto,
    Autor,
    Archivo,
    Palabras,
    /// A numbered sequence (captions): `SEQ name`, `text:sequence`.
    Secuencia(String),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RelH {
    Pagina,
    Margen,
    Columna,
    Caracter,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RelV {
    Pagina,
    Margen,
    Parrafo,
    Linea,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlinH {
    Izq,
    Centro,
    Der,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlinV {
    Arriba,
    Centro,
    Abajo,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ajuste {
    Cuadrado,
    ArribaAbajo,
    Detras,
    Delante,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Ancla {
    pub x: f32,
    pub y: f32,
    pub rel_h: RelH,
    pub rel_v: RelV,
    pub alin_h: Option<AlinH>,
    pub alin_v: Option<AlinV>,
    pub ajuste: Ajuste,
    /// Spacing from the surrounding text.
    pub margen: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Imagen {
    /// Index into `Doc::medios`.
    pub medio: usize,
    pub ancho: f32,
    pub alto: f32,
    /// `None` sits inline with the text.
    pub ancla: Option<Ancla>,
    pub descr: String,
    /// Washed out, as a picture watermark.
    pub washout: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cuadro {
    pub ancho: f32,
    pub alto: f32,
    pub ancla: Option<Ancla>,
    pub fondo: Option<String>,
    pub borde: Option<Borde>,
    pub bloques: Vec<Bloque>,
}
/// Text drawn as a shape (watermarks, WordArt): stretched to its box and turned.
#[derive(Clone, Debug, PartialEq)]
pub struct Rotulo {
    pub texto: String,
    pub fuente: String,
    /// `RRGGBB`.
    pub color: String,
    /// 1 is opaque.
    pub opacidad: f32,
    /// Degrees, anticlockwise.
    pub giro: f32,
    pub ancho: f32,
    pub alto: f32,
    pub ancla: Option<Ancla>,
    /// Made as the page watermark (Word's `PowerPlusWaterMarkObject`).
    pub marca_agua: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TipoCambio {
    Insercion,
    Borrado,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ins {
    Texto { t: String, estilo: Option<String>, pc: PropC },
    Tab { pc: PropC },
    Salto(Salto),
    Campo { campo: Campo, texto: String, pc: PropC },
    /// Target: address or `#bookmark`.
    EnlaceIni(String),
    EnlaceFin,
    MarcaIni(String),
    MarcaFin(String),
    Nota { final_: bool, cuerpo: Vec<Bloque>, pc: PropC },
    Imagen(Imagen),
    Cuadro(Box<Cuadro>),
    Rotulo(Box<Rotulo>),
    /// Index into `Doc::comentarios`.
    ComentIni(usize),
    ComentFin(usize),
    CambioIni { id: usize, tipo: TipoCambio, autor: String, fecha: String },
    CambioFin(usize),
    /// An equation (MathML in ODF, OMML in Word).
    Formula(Box<ecuaciones::Ecuacion>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parrafo {
    pub estilo: Option<String>,
    pub pp: PropP,
    /// Formatting of the end-of-paragraph mark.
    pub pc: PropC,
    pub lista: Option<EnLista>,
    pub ins: Vec<Ins>,
}
impl Parrafo {
    pub fn texto(&self) -> String {
        let mut o = String::new();
        for i in &self.ins {
            match i {
                Ins::Texto { t, .. } => o.push_str(t),
                Ins::Tab { .. } => o.push('\t'),
                Ins::Salto(Salto::Linea) => o.push('\n'),
                _ => {}
            }
        }
        o
    }
}

impl Parrafo {
    /// The paragraph split at its page and column breaks, which in ODF go between paragraphs:
    /// break before, content and break after. Empty pieces are removed.
    pub fn trozos(&self) -> Vec<(Option<Salto>, &[Ins], Option<Salto>)> {
        let es = |i: &Ins| matches!(i, Ins::Salto(Salto::Pagina | Salto::Columna));
        if !self.ins.iter().any(es) {
            return vec![(None, &self.ins[..], None)];
        }
        let mut v: Vec<(Option<Salto>, &[Ins], Option<Salto>)> = vec![];
        let mut antes = None;
        let mut ini = 0;
        for (k, i) in self.ins.iter().enumerate() {
            if let Ins::Salto(s @ (Salto::Pagina | Salto::Columna)) = i {
                if k > ini {
                    v.push((antes.take(), &self.ins[ini..k], None));
                }
                antes = Some(*s);
                ini = k + 1;
            }
        }
        if ini < self.ins.len() {
            v.push((antes.take(), &self.ins[ini..], None));
        }
        if let Some(s) = antes {
            match v.last_mut() {
                Some(u) => u.2 = Some(s),
                None => v.push((None, &[], Some(s))),
            }
        }
        v
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VMerge {
    No,
    Inicio,
    Sigue,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VAlin {
    Arriba,
    Centro,
    Abajo,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Celda {
    pub span: u32,
    pub vmerge: VMerge,
    pub fondo: Option<String>,
    pub bordes: Bordes,
    /// Top, bottom, left, right.
    pub relleno: Option<[f32; 4]>,
    pub valign: Option<VAlin>,
    pub bloques: Vec<Bloque>,
}
impl Default for Celda {
    fn default() -> Celda {
        Celda { span: 1, vmerge: VMerge::No, fondo: None, bordes: Default::default(), relleno: None, valign: None, bloques: vec![] }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fila {
    /// Height and whether it is exact (otherwise, minimum).
    pub alto: Option<(f32, bool)>,
    pub cabecera: bool,
    pub no_partir: bool,
    pub celdas: Vec<Celda>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tabla {
    pub ancho: Option<f32>,
    pub alin: Option<Alin>,
    pub sangria: Option<f32>,
    pub columnas: Vec<f32>,
    pub filas: Vec<Fila>,
    pub fondo: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Bloque {
    P(Parrafo),
    T(Tabla),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cabeceras {
    pub normal: Option<Vec<Bloque>>,
    /// `Some` if the first page is different (even if it is empty).
    pub primera: Option<Vec<Bloque>>,
    pub pares: Option<Vec<Bloque>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Pagina {
    pub ancho: f32,
    pub alto: f32,
    pub horizontal: bool,
    /// Top, right, bottom, left; as in Word: up to the body text.
    pub margen: [f32; 4],
    /// From the edge of the paper to the header and to the footer.
    pub dist_cab: f32,
    pub dist_pie: f32,
    pub cab: Cabeceras,
    pub pie: Cabeceras,
    pub inicio_num: Option<u32>,
    pub columnas: u32,
    pub espacio_col: f32,
    /// A line between the columns.
    pub linea_col: bool,
    pub fondo: Option<String>,
    /// Page number format as Word names it (`lowerRoman`…); `None` is 1, 2, 3.
    pub num_formato: Option<String>,
    /// Page borders, top, bottom, left, right; `espacio` is the gap to the text.
    pub bordes: [Option<Borde>; 4],
    /// Width of each column and the gap after it, when they differ.
    pub col_widths: Vec<(f32, f32)>,
}
impl Default for Pagina {
    fn default() -> Pagina {
        // A4 with LibreOffice's margins.
        Pagina {
            ancho: 595.3,
            alto: 841.9,
            horizontal: false,
            margen: [56.7; 4],
            dist_cab: 35.4,
            dist_pie: 35.4,
            cab: Default::default(),
            pie: Default::default(),
            inicio_num: None,
            columnas: 1,
            espacio_col: 36.,
            linea_col: false,
            fondo: None,
            num_formato: None,
            bordes: Default::default(),
            col_widths: vec![],
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seccion {
    pub pagina: Pagina,
    /// Continues on the same page as the previous one (only the columns change).
    pub continua: bool,
    pub bloques: Vec<Bloque>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comentario {
    pub autor: String,
    pub iniciales: String,
    pub fecha: String,
    pub bloques: Vec<Bloque>,
}

#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub estilos: Vec<Estilo>,
    pub defecto_p: PropP,
    pub defecto_c: PropC,
    pub listas: Vec<Lista>,
    pub secciones: Vec<Seccion>,
    pub comentarios: Vec<Comentario>,
    /// Name (with extension) and contents.
    pub medios: Vec<(String, Vec<u8>)>,
    pub titulo: Option<String>,
    pub autor: Option<String>,
    pub tab_defecto: Option<f32>,
    pub avisos: Vec<String>,
    pub hyphenation: bool,
    pub line_numbering: Option<LineNumbering>,
}
impl Doc {
    pub fn avisar(&mut self, s: &str) {
        if !self.avisos.iter().any(|a| a == s) {
            self.avisos.push(s.to_string());
        }
    }
    pub fn estilo(&self, id: &str) -> Option<&Estilo> {
        self.estilos.iter().find(|e| e.id == id)
    }
    /// Text of all the body paragraphs, to check conversions.
    pub fn textos(&self) -> Vec<String> {
        let mut v = vec![];
        for s in &self.secciones {
            textos(&s.bloques, &mut v);
        }
        v
    }
}
fn textos(b: &[Bloque], v: &mut Vec<String>) {
    for x in b {
        match x {
            Bloque::P(p) => {
                for (_, ins, _) in p.trozos() {
                    v.push(Parrafo { ins: ins.to_vec(), ..Default::default() }.texto());
                }
            }
            // The contents of a cell merged with the one above are not visible.
            Bloque::T(t) => t.filas.iter().flat_map(|f| &f.celdas).filter(|c| c.vmerge != VMerge::Sigue).for_each(|c| textos(&c.bloques, v)),
        }
    }
}

/// ODF length (`2.5cm`, `12pt`, `0.5in`…) in points.
pub fn medida(s: &str) -> Option<f32> {
    let s = s.trim();
    let i = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
    let v: f32 = s[..i].trim().parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    let k = match &s[i..] {
        "pt" | "" => 1.,
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "in" | "inch" => 72.,
        "pc" => 12.,
        "px" => 0.75,
        "twip" => 0.05,
        _ => return None,
    };
    Some((v * k).clamp(-1e6, 1e6))
}
/// Points written for ODF.
pub fn pt(v: f32) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}pt", if s == "-0" { "0" } else { s })
}
