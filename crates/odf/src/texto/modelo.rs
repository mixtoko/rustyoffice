//! Documento de texto neutro, entre ODT y DOCX.
//!
//! Cada formato se lee a este modelo y se escribe desde él: así las reglas de cada uno viven en
//! un solo sitio y la ida y vuelta se puede comprobar. Medidas en puntos; colores en `RRGGBB`.
//! Las posiciones de tabulación cuentan desde el margen de la página, como en Word.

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

/// Formato de carácter. `None` es heredar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropC {
    pub fuente: Option<String>,
    pub fuente_asia: Option<String>,
    pub fuente_cs: Option<String>,
    pub tam: Option<f32>,
    pub negrita: Option<bool>,
    pub cursiva: Option<bool>,
    pub subrayado: Option<Sub>,
    /// 0 sin tachar, 1 simple, 2 doble.
    pub tachado: Option<u8>,
    pub vertical: Option<Vert>,
    /// `RRGGBB` o `auto`.
    pub color: Option<String>,
    /// Color de fondo del texto (resaltado).
    pub resaltado: Option<String>,
    pub versalitas: Option<bool>,
    pub mayusculas: Option<bool>,
    pub oculto: Option<bool>,
    pub espaciado: Option<f32>,
    /// Escala horizontal en %.
    pub escala: Option<u16>,
    /// `es-ES`.
    pub idioma: Option<String>,
    pub contorno: Option<bool>,
    pub sombra: Option<bool>,
}
impl PropC {
    /// Pone encima lo que `o` define.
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
    /// Múltiplo de la línea sencilla.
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
    /// Separación del texto.
    pub espacio: f32,
}
/// Arriba, abajo, izquierda, derecha. `Some(None)` es «sin borde» explícito.
pub type Bordes = [Option<Option<Borde>>; 4];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropP {
    pub alin: Option<Alin>,
    pub izq: Option<f32>,
    pub der: Option<f32>,
    /// Sangría de primera línea; negativa es francesa.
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
    /// Nivel de esquema, 1 a 9.
    pub esquema: Option<u8>,
    pub dcha_izq: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TipoEstilo {
    Parrafo,
    Caracter,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Estilo {
    /// Nombre interno del formato de origen (`Heading_20_1`, `Heading1`…).
    pub id: String,
    /// Nombre que ve el usuario.
    pub nombre: String,
    pub tipo: TipoEstilo,
    pub padre: Option<String>,
    pub siguiente: Option<String>,
    pub pp: PropP,
    pub pc: PropC,
    /// Lista y nivel que pone el estilo (títulos numerados).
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
    /// Como en Word: `%1.%2.`; en viñetas, el carácter.
    pub texto: String,
    pub inicio: u32,
    pub izq: f32,
    /// Sangría francesa (positiva).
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
    /// Nombre del estilo de lista de ODF, si lo tenía.
    pub nombre: Option<String>,
    pub niveles: Vec<Nivel>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnLista {
    pub lista: usize,
    /// Numeraciones que siguen la cuenta comparten instancia.
    pub instancia: u32,
    pub nivel: u8,
    /// Empieza a contar de nuevo aquí en este número.
    pub reinicio: Option<u32>,
    /// Párrafo dentro de la lista pero sin número (`list-header`).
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
    /// Separación del texto alrededor.
    pub margen: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Imagen {
    /// Índice en `Doc::medios`.
    pub medio: usize,
    pub ancho: f32,
    pub alto: f32,
    /// `None` va en línea con el texto.
    pub ancla: Option<Ancla>,
    pub descr: String,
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
    /// Destino: dirección o `#marcador`.
    EnlaceIni(String),
    EnlaceFin,
    MarcaIni(String),
    MarcaFin(String),
    Nota { final_: bool, cuerpo: Vec<Bloque>, pc: PropC },
    Imagen(Imagen),
    Cuadro(Box<Cuadro>),
    Rotulo(Box<Rotulo>),
    /// Índice en `Doc::comentarios`.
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
    /// Formato de la marca de fin de párrafo.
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
    /// El párrafo partido por sus saltos de página y de columna, que en ODF van entre párrafos:
    /// salto de antes, contenido y salto de después. Los trozos vacíos se quitan.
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
    /// Arriba, abajo, izquierda, derecha.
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
    /// Alto y si es exacto (si no, mínimo).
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
    /// `Some` si la primera página es distinta (aunque vaya vacía).
    pub primera: Option<Vec<Bloque>>,
    pub pares: Option<Vec<Bloque>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Pagina {
    pub ancho: f32,
    pub alto: f32,
    pub horizontal: bool,
    /// Arriba, derecha, abajo, izquierda; como en Word: hasta el cuerpo del texto.
    pub margen: [f32; 4],
    /// Del borde del papel al encabezado y al pie.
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
}
impl Default for Pagina {
    fn default() -> Pagina {
        // A4 con los márgenes de LibreOffice.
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
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seccion {
    pub pagina: Pagina,
    /// Sigue en la misma página que la anterior (cambia solo las columnas).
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
    /// Nombre (con extensión) y contenido.
    pub medios: Vec<(String, Vec<u8>)>,
    pub titulo: Option<String>,
    pub autor: Option<String>,
    pub tab_defecto: Option<f32>,
    pub avisos: Vec<String>,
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
    /// Texto de todos los párrafos del cuerpo, para comprobar conversiones.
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
            // Lo de dentro de una celda combinada con la de arriba no se ve.
            Bloque::T(t) => t.filas.iter().flat_map(|f| &f.celdas).filter(|c| c.vmerge != VMerge::Sigue).for_each(|c| textos(&c.bloques, v)),
        }
    }
}

/// Longitud de ODF (`2.5cm`, `12pt`, `0.5in`…) en puntos.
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
/// Puntos escritos para ODF.
pub fn pt(v: f32) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}pt", if s == "-0" { "0" } else { s })
}
