//! State of the application and its interface, independent of the window.
mod archivo;
mod ayuda;
mod barra;
mod comun;
mod galeria;
mod preferencias;
mod recuperar;
mod compaginar;
mod dialogo;
mod esquema;
mod imprenta;
mod imprimir;
mod datos;
mod dinamica;
mod agrupar;
mod importar;
mod objetivo;
mod filtro;
mod folio;
mod formulas;
mod zona;
mod ecuacion;
mod hoja;
mod consola;
mod laminas;
mod autocorreccion;
mod maqueta;
mod ortografia;
mod papel;
mod password;
mod proyector;
pub(crate) mod suite;
mod word;
mod correspondencia;
/// Find options and results, and the other tools every app shares.
mod herramientas;
pub(crate) use herramientas::contraste::tema as tema_de;
pub(crate) use correspondencia::dialogo as dialogo_combinar;
use crate::campo::Campo;
use crate::vista_hoja::VistaHoja;
use crate::vista_word::VistaWord;
use crate::{dentro, libreoffice, Caja, Tema, OSCURO};
use dibujo::{Fuentes, Lienzo, Orden, Pintor};
use ::hoja::Libro;
use maquetacion::Pagina;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use archivo::Tras;
pub(crate) use barra::Aspecto;
use barra::{op, raya};

pub enum Evento {
    Abrir(Vec<PathBuf>),
    Libro(u64, Libro),
    Word(u64, Vec<Pagina>),
    Laminas(u64, presentacion::Presentacion),
    /// Reading finished, with its warnings.
    Listo(u64, Vec<String>),
    Fallo(u64, String),
    Convertido(u64, Result<PathBuf, String>),
    /// PDF made here, whether it was cut short, and whether it is for printing.
    Pdf(u64, Result<(PathBuf, bool), String>, bool),
    /// Answer from the save dialog.
    Guardar(u64, Option<PathBuf>),
    Imagen(u64, PathBuf),
    /// Result of search number so-and-so.
    Hallado(u64, Vec<(u32, u32)>),
    Oscuro(bool),
    Arrastrando(bool),
    Combinar(correspondencia::Mensaje),
    /// Printers, print preview and print jobs.
    Imprenta(imprimir::Aviso),
    /// Which recent files are still in place, for the launcher.
    Existen(Vec<bool>),
    /// xdg-activation token of whoever asked to open something here.
    Activar(String),
    /// Dictionary loaded or suggestions ready.
    Ortografia,
    /// Time for the recovery copy (or autosave).
    Recuperar,
    /// Whole layout of a document made in another thread.
    Maqueta(u64),
}
pub type Emisor = Arc<dyn Fn(Evento) + Send + Sync>;

/// What the window must do after an input.
#[derive(Debug, PartialEq)]
pub enum Orden2 {
    Dialogo,
    Copiar(String),
    Pegar,
    Fuera(String),
    GuardarComo { id: u64, nombre: String, carpeta: Option<PathBuf>, pdf: bool },
    /// Choose an image for the tab.
    Imagen(u64),
    /// Enter or leave full screen.
    Completa(bool),
    /// Mail merge dialog.
    Combinar(correspondencia::Pide),
    Salir,
    /// Ask for an activation token for the window that is about to open.
    Testigo,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tecla {
    Izq,
    Der,
    Arr,
    Aba,
    RePag,
    AvPag,
    Inicio,
    Fin,
    Intro,
    Esc,
    Borrar,
    Supr,
    Tab,
    F2,
    F3,
    F4,
    F5,
    F7,
    /// Opens the menus from the keyboard.
    F10,
    F11,
    Letra(char),
}
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Mods {
    pub ctrl: bool,
    pub mayus: bool,
    pub alt: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor {
    Flecha,
    Mano,
    Texto,
    Celda,
    Ancho,
    Alto,
    Cruz,
}

pub enum Vista {
    Cargando,
    Error(String),
    /// Format without a view of its own.
    Ajena(String),
    Hoja(Box<VistaHoja>),
    Word(Box<VistaWord>),
    Laminas(Box<proyector::VistaLaminas>),
}
pub struct Pestana {
    id: u64,
    pub ruta: PathBuf,
    titulo: String,
    pub vista: Vista,
    pub avisos: Vec<String>,
    leyendo: bool,
    conversion: Option<Arc<AtomicBool>>,
    nota: Option<String>,
    cerrada: Arc<AtomicBool>,
    /// Date and size of the file when it was read.
    sello: Option<Sello>,
    /// That of a later version that could not be read.
    ilegible: Option<Sello>,
    /// It is being read again, and the previous version is still shown.
    recargando: bool,
    /// Stamp of that version.
    anterior: Option<Sello>,
    /// Changes to a spreadsheet. Created with the first edit.
    editor: Option<::hoja::edicion::Editor>,
    celda: Option<hoja::EditaCelda>,
    /// The conversion in progress is our own, not LibreOffice's.
    pdf: bool,
    /// Document properties once edited (the engines do not keep them), and whether that
    /// edit is still unsaved.
    props: Option<Box<(ooxml::propiedades::Propiedades, bool)>>,
    /// The document has a password: it is never saved in the clear (see `crate::encrypted`).
    password: Option<crate::encrypted::Protection>,
}
type Sello = (std::time::SystemTime, u64);
fn sello(p: &Path) -> Option<Sello> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Accion {
    Pestana(usize),
    Cerrar(usize),
    Abrir,
    Buscar,
    Libreoffice,
    Cancelar,
    Tema,
    Hoja(usize),
    RuedaHojas(i32),
    Zoom(i32),
    Ajustar,
    Avisos,
    Siguiente(i32),
    CerrarBusqueda,
    Barra(bool),
    /// Text field on screen.
    Campo(Cual),
    Completar(u8),
    // File.
    Nuevo,
    NuevoWord,
    Guardar,
    GuardarComo,
    GuardarY(Tras),
    NoGuardar(Tras),
    Presentar,
    PresentarAqui,
    Notas,
    Sobrescribir,
    Cancelado,
    ExportarPdf,
    Imprimir,
    CerrarActual,
    // Menus.
    MenuArchivo,
    MenuEstilos,
    MenuFuentes,
    MenuTam,
    MenuColor(bool),
    MenuBordes,
    MenuGrafico,
    Grafico(u8),
    QuitarObjeto,
    MenuFormato,
    CerrarMenu,
    // Editing.
    Deshacer,
    Rehacer,
    Copiar,
    Cortar,
    Pegar,
    PegarValores,
    Todo,
    /// Shows or hides the replace line.
    Reemplazo,
    /// One or all.
    Reemplazar(bool),
    Negrita,
    Cursiva,
    Subrayado,
    Tachado,
    Tam(i32),
    PonerTam(u8),
    Fuente(u8),
    /// Font or fill.
    Color(bool, Option<u32>),
    AlinH(u8),
    AlinV(u8),
    QuitarFormato,
    // Spreadsheets only.
    AjustarTexto,
    Formato(u8),
    Decimales(i32),
    Bordes(u8),
    Combinar,
    Borrar,
    /// Insert before (1), after (2) or remove (-1).
    Filas(i8),
    Columnas(i8),
    Ocultar(bool, bool),
    Ordenar(bool),
    /// Already answered: the whole table or only the selection.
    OrdenarYa(bool, bool),
    /// Turns the filter on or off.
    Filtro,
    MenuFiltro(u32),
    FiltroMarca(Option<usize>),
    FiltroOrdenar(bool),
    FiltroAceptar,
    /// Header, or footer, of the pages.
    AbrirZona(bool),
    ZonaNumero,
    /// Closes the panel, accepting or not.
    Zona(bool),
    FiltroCerrar,
    Inmovilizar,
    Suma,
    NuevaHoja,
    QuitarHoja(usize),
    RenombrarHoja(usize),
    // Word only.
    Estilo(u8),
    ListaTexto(bool),
    Sangria(i8),
    MenuInterlinea,
    Interlinea(u8),
    MenuInsertar,
    MenuTabla,
    MenuPagina,
    Pagina(ooxml::papel::Pagina),
    /// In the print or export dialog.
    Impresion(imprimir::Pulsa),
    Tabla(u8, u8),
    /// Rows or columns; insert after or remove.
    CeldasTabla(bool, bool),
    QuitarTabla,
    Imagen,
    SaltoPagina,
    /// Equation panel: open it, close it (accepting or not), palette button.
    Ecuacion,
    CerrarEcuacion(bool),
    TrozoEcuacion(u8),
    Correspondencia(correspondencia::Oc),
    /// What RustyWriter adds: review, comments, notes, table of contents, links…
    Folio(folio::Mas),
    Proyector(proyector::Op),
    /// Dialog controls.
    Dialogo(dialogo::Act),
    // Components.
    NuevoPropio,
    /// From the button of the empty window, or from the menu.
    MenuRecientes(bool),
    Reciente(u8),
    Orto(ortografia::Oo),
    /// Preferences, recovery and templates.
    Comun(comun::Op),
    /// Passwords of protected files.
    Password(password::Op),
    Maq(maqueta::Am),
    Ayuda(ayuda::Ay),
    /// RustyCalc's Data menu and its panels.
    Datos(datos::Acc),
    /// Tools shared by every app (find options and results…).
    Herr(herramientas::Hr),
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Cual {
    Zona,
    Ecuacion,
    Celda,
    Formula,
    Busca,
    Reemplazo,
    NombreHoja,
    Filtro,
    Comun,
    Combinar,
    /// Fields of the print dialog.
    Impresion(u8),
    Datos(u8),
    /// Field of a RustyWriter dialog.
    Folio(u8),
    Notas,
    Dialogo(u8),
    /// The Name Box, left of the formula bar.
    Caja,
}
#[derive(Clone, Copy, PartialEq)]
enum Arrastre {
    No,
    Seleccion,
    Barra { vertical: bool, agarre: f32 },
    /// Edge of a header.
    Borde { filas: bool, i: u32 },
    Relleno(::hoja::Rango),
    /// An image or a chart, whole or by its corner.
    Objeto { i: usize, tam: bool },
    /// A range is being pointed at for a formula.
    Punta,
    Campo(Cual),
    /// Moving or resizing an object of a document.
    Maq,
    Proyector,
}

pub struct App {
    pub pestanas: Vec<Pestana>,
    pub actual: usize,
    fuentes: Fuentes,
    pintor: Pintor,
    emisor: Emisor,
    sig: u64,
    pub oscuro: bool,
    zonas: Vec<(Caja, Accion)>,
    contenido: Caja,
    raton: (f32, f32),
    arrastre: Arrastre,
    pulsado: (f32, f32),
    /// With Ctrl: in spreadsheets, this is the only way to open a link.
    pulsado_ctrl: bool,
    busca: Option<Campo>,
    /// Replacement text, if replacing.
    reemplazo: Option<Campo>,
    /// Who receives what is typed while the find box is open.
    foco: Option<Cual>,
    escritos: Vec<(Cual, barra::Escrito)>,
    nombre_hoja: Option<(usize, Campo)>,
    menu: Option<barra::Menu>,
    filtro: Option<filtro::Panel>,
    zona_papel: Option<zona::PanelZona>,
    ecuacion: Option<ecuacion::PanelEcuacion>,
    combinar: Option<Box<correspondencia::Panel>>,
    dialogo: Option<dialogo::Dialogo>,
    datos: datos::Datos,
    pregunta: Option<archivo::Pregunta>,
    tras: Tras,
    ayuda: Option<(&'static str, f32, f32)>,
    /// What was copied here: source tab, cells and sheet.
    interno: Option<(u64, ::hoja::edicion::Copiado, usize)>,
    copia: Option<word::Copia>,
    /// Where the last menu was opened.
    pos_menu: (f32, f32),
    solo_valores: bool,
    /// Number of the last search, and the one still running in another thread.
    num_busca: u64,
    buscando: Option<Arc<AtomicBool>>,
    /// Address of the link under the mouse.
    destino: Option<String>,
    /// Comment under the mouse, and where to show it.
    comentario: Option<(String, f32, f32)>,
    ver_avisos: bool,
    soltando: bool,
    pase: Option<laminas::Pase>,
    imp: imprimir::Estado,
    ver_notas: bool,
    /// The open save dialog is for a PDF.
    pide_pdf: bool,
    primera_hoja: usize,
    resumen: Option<((u64, usize, ::hoja::Rango), Option<String>)>,
    /// Scale the interface is prepared for.
    e: f32,
    folio: folio::Folio,
    pub suite: suite::Suite,
    /// Donate banner of this session, and the donate link (`None`: no donate entries).
    aviso: bool,
    donar: Option<&'static str>,
    orto: ortografia::Ortografia,
    comun: comun::Comun,
    maq: maqueta::Maqueta,
    herr: herramientas::Herramientas,
    password: password::State,
}

const ALTO_PEST: f32 = 34.;
const ALTO_BARRA: f32 = 36.;
const ALTO_FORMULA: f32 = 26.;
const ALTO_PIE: f32 = 26.;
const ANCHO_DESP: f32 = 12.;
const TAM: f32 = 14.;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Clase {
    Hoja,
    Csv,
    Word,
    Diapositivas,
    Ajena,
    Desconocida,
}
pub fn clase(p: &Path) -> Clase {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "xlsx" | "xlsm" | "xltx" | "xltm" => return Clase::Hoja,
        "docx" | "docm" | "dotx" | "dotm" => return Clase::Word,
        "pptx" | "pptm" | "ppsx" | "ppsm" | "potx" | "potm" => return Clase::Diapositivas,
        "csv" | "tsv" => return Clase::Csv,
        _ => {}
    }
    if let Some(t) = crate::formatos::tipo(p) {
        return match t {
            odf::Tipo::Texto => Clase::Word,
            odf::Tipo::Hoja => Clase::Hoja,
            odf::Tipo::Presentacion | odf::Tipo::Dibujo => Clase::Diapositivas,
        };
    }
    // With another extension the content decides: some .xls and .doc files are modern inside.
    if let Ok(q) = ooxml::Paquete::abrir(p) {
        if q.existe("xl/workbook.xml") {
            return Clase::Hoja;
        }
        if q.existe("word/document.xml") {
            return Clase::Word;
        }
        if q.existe("ppt/presentation.xml") {
            return Clase::Diapositivas;
        }
    }
    match ext.as_str() {
        "doc" | "dot" | "xls" | "xlt" | "xlsb" | "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg" | "fodg" | "ppt" | "pps"
        | "rtf" | "fodt" | "fods" | "fodp" => Clase::Ajena,
        _ => Clase::Desconocida,
    }
}

fn leer(id: u64, ruta: &Path, emisor: &Emisor, cerrada: &AtomicBool) -> Result<Option<Vec<String>>, String> {
    let m = std::fs::metadata(ruta).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "El archivo no existe.".to_string(),
        std::io::ErrorKind::PermissionDenied => "No tienes permiso para leer este archivo.".to_string(),
        _ => trf!("No se puede leer el archivo: {}", e),
    })?;
    if !m.is_file() {
        return Err("No es un archivo.".into());
    }
    let e = |e: ooxml::Error| e.to_string();
    let poner_fuentes = |avisos: &mut Vec<String>, f: &Fuentes| {
        avisos.extend(f.sustituidas.iter().map(|(a, b)| trf!("la fuente {} no está instalada: se usa {}", a, b)));
    };
    match clase(ruta) {
        Clase::Hoja => {
            let (mut q, conv) = crate::formatos::paquete(ruta)?;
            let l = Libro::de_paquete(&mut q, &mut |l| {
                if !cerrada.load(Relaxed) {
                    emisor(Evento::Libro(id, l.clone()))
                }
            })
            .map_err(e)?;
            let mut avisos = conv;
            avisos.extend(l.avisos.iter().cloned());
            for h in &l.hojas {
                avisos.extend(h.avisos.iter().map(|a| format!("{}: {a}", h.nombre)));
            }
            let mut f = Fuentes::default();
            for x in &l.estilos.fuentes {
                f.buscar(&x.nombre, x.negrita, x.cursiva);
            }
            poner_fuentes(&mut avisos, &f);
            emisor(Evento::Libro(id, l));
            Ok(Some(avisos))
        }
        Clase::Csv => {
            let l = ::hoja::csv::abrir(ruta).map_err(e)?;
            let avisos = l.avisos.clone();
            emisor(Evento::Libro(id, l));
            Ok(Some(avisos))
        }
        Clase::Word => {
            let (mut q, conv) = crate::formatos::paquete(ruta)?;
            let d = documento::Documento::de_paquete(&mut q).map_err(e)?;
            let mut f = Fuentes::default();
            let p = maquetacion::maquetar_con(&d, &mut f, &mut |p| emisor(Evento::Word(id, p)));
            let mut avisos = conv;
            avisos.extend(d.avisos.iter().cloned());
            poner_fuentes(&mut avisos, &f);
            emisor(Evento::Word(id, p));
            Ok(Some(avisos))
        }
        Clase::Diapositivas => {
            let mut f = Fuentes::default();
            let (mut q, conv) = crate::formatos::paquete(ruta)?;
            let primera = |p: Vec<Pagina>| presentacion::Presentacion { ocultas: vec![false; p.len()], notas: vec![String::new(); p.len()], transiciones: vec![Default::default(); p.len()], paginas: p, avisos: vec![] };
            let mut p = presentacion::leer(&mut q, &mut f, &mut |p| emisor(Evento::Laminas(id, primera(p)))).map_err(e)?;
            if p.paginas.is_empty() {
                return Err("La presentación no tiene diapositivas.".into());
            }
            let mut avisos = conv;
            avisos.append(&mut p.avisos);
            poner_fuentes(&mut avisos, &f);
            emisor(Evento::Laminas(id, p));
            Ok(Some(avisos))
        }
        Clase::Ajena => Ok(None),
        Clase::Desconocida => Err("Este tipo de archivo no se puede abrir.".into()),
    }
}

impl App {
    pub fn nueva(emisor: Emisor, oscuro: bool) -> App {
        let orto = ortografia::Ortografia::nueva(emisor.clone());
        App {
            pestanas: vec![],
            actual: 0,
            fuentes: Fuentes::default(),
            pintor: Pintor::default(),
            emisor,
            sig: 1,
            oscuro,
            zonas: vec![],
            contenido: [0.; 4],
            raton: (-1., -1.),
            arrastre: Arrastre::No,
            pulsado: (0., 0.),
            pulsado_ctrl: false,
            busca: None,
            reemplazo: None,
            foco: None,
            escritos: vec![],
            nombre_hoja: None,
            menu: None,
            filtro: None,
            zona_papel: None,
            ecuacion: None,
            combinar: None,
            dialogo: None,
            datos: Default::default(),
            pregunta: None,
            tras: Tras::Nada,
            ayuda: None,
            interno: None,
            copia: None,
            pos_menu: (0., 0.),
            solo_valores: false,
            num_busca: 0,
            buscando: None,
            destino: None,
            comentario: None,
            ver_avisos: false,
            soltando: false,
            pase: None,
            imp: Default::default(),
            ver_notas: false,
            pide_pdf: false,
            primera_hoja: 0,
            resumen: None,
            e: 1.,
            folio: folio::Folio::default(),
            suite: Default::default(),
            aviso: crate::apoyo::aviso_al_empezar(),
            donar: crate::apoyo::enlace(crate::apoyo::DONAR),
            orto,
            comun: Default::default(),
            maq: Default::default(),
            herr: Default::default(),
            password: Default::default(),
        }
    }
    fn tema(&self) -> &'static Tema {
        herramientas::contraste::tema(self.oscuro)
    }
    pub fn titulo(&self) -> String {
        let n = self.suite.componente.nombre();
        self.pestanas.get(self.actual).map_or(n.into(), |p| format!("{}{} — {n}", if p.cambiado() { "• " } else { "" }, p.titulo))
    }
    pub fn leyendo(&self) -> bool {
        self.buscando.is_some() || self.combinando() || self.pestanas.iter().any(|p| p.leyendo || p.conversion.is_some())
    }
    /// Something is still left to draw: repaint as soon as possible.
    pub fn incompleto(&self) -> bool {
        matches!(self.vista(), Some(Vista::Hoja(v)) if v.incompleto) || self.animando()
    }

    pub fn abrir(&mut self, ruta: PathBuf) {
        if self.desviar(&ruta) || self.abrir_csv(&ruta) {
            return;
        }
        if crate::plantillas::es_plantilla(&ruta) {
            return self.desde_plantilla(&ruta);
        }
        let ruta = std::path::absolute(&ruta).unwrap_or(ruta);
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        if let Some(i) = self.pestanas.iter().position(|p| real(&p.ruta) == real(&ruta)) {
            if matches!(self.pestanas[i].vista, Vista::Error(_)) {
                self.cerrar(i);
            } else {
                self.elegir(i);
                return self.comprobar();
            }
        }
        let id = self.sig;
        self.sig += 1;
        let cerrada = Arc::new(AtomicBool::new(false));
        self.pestanas.push(Pestana {
            id,
            titulo: ruta.file_name().map_or_else(|| ruta.display().to_string(), |n| n.to_string_lossy().into_owned()),
            ruta: ruta.clone(),
            vista: Vista::Cargando,
            avisos: vec![],
            leyendo: true,
            conversion: None,
            nota: None,
            cerrada: cerrada.clone(),
            sello: sello(&ruta),
            recargando: false,
            anterior: None,
            ilegible: None,
            editor: None,
            celda: None,
            pdf: false,
            props: None,
            password: None,
        });
        self.elegir(self.pestanas.len() - 1);
        self.lanzar(id, ruta, cerrada);
    }
    /// Reads the current tab again if the file has changed.
    pub fn comprobar(&mut self) {
        let Some(p) = self.pestanas.get_mut(self.actual).filter(|p| !p.leyendo) else { return };
        let s = sello(&p.ruta);
        if s.is_some() && s != p.sello && s != p.ilegible && p.conversion.is_none() {
            if p.cambiado() || p.celda.is_some() {
                p.nota = Some("Otro programa ha cambiado el archivo: aquí siguen tus cambios".into());
                return;
            }
            self.recargar();
        }
    }
    fn recargar(&mut self) {
        let Some(p) = self.pestanas.get_mut(self.actual).filter(|p| !p.leyendo && !p.ruta.as_os_str().is_empty()) else { return };
        if p.cambiado() {
            p.nota = Some("Hay cambios sin guardar: guárdalos antes de volver a leer el archivo".into());
            return;
        }
        // Whatever is being converted belongs to the previous version.
        let cancela = p.conversion.take().map(|c| c.store(true, Relaxed)).is_some();
        (p.celda, self.interno, p.props) = (None, None, None);
        p.cerrada = Arc::new(AtomicBool::new(false));
        p.anterior = p.sello;
        (p.id, p.leyendo, p.sello, p.nota) = (self.sig, true, sello(&p.ruta), cancela.then(|| "Se ha cancelado la conversión para volver a leer el archivo".into()));
        p.recargando = matches!(p.vista, Vista::Hoja(_) | Vista::Word(_));
        self.sig += 1;
        let (id, ruta, cerrada) = (p.id, p.ruta.clone(), p.cerrada.clone());
        self.lanzar(id, ruta, cerrada);
    }
    fn lanzar(&mut self, id: u64, ruta: PathBuf, cerrada: Arc<AtomicBool>) {
        let em = self.emisor.clone();
        let hilo = move || {
            // A strange file must never bring the application down.
            let r = catch_unwind(AssertUnwindSafe(|| leer(id, &ruta, &em, &cerrada)));
            em(match r {
                Ok(Ok(Some(a))) => Evento::Listo(id, a),
                Ok(Ok(None)) => Evento::Fallo(id, String::new()),
                Ok(Err(e)) => Evento::Fallo(id, e),
                Err(_) => Evento::Fallo(id, "El archivo tiene algo que RustyOffice no sabe leer.".into()),
            });
            // Gives back to the system the memory used only while reading.
            crate::plataforma::soltar_memoria();
        };
        let creado = std::thread::Builder::new().stack_size(64 << 20).spawn(hilo);
        if creado.is_err() {
            (self.emisor)(Evento::Fallo(id, "No hay memoria para abrir el archivo.".into()));
        }
    }
    fn elegir(&mut self, i: usize) {
        if i != self.actual {
            self.confirmar_celda(0, 0);
            self.nombre_hoja = None;
            self.menu = None;
        }
        self.actual = i.min(self.pestanas.len().saturating_sub(1));
        self.ver_avisos = false;
        self.primera_hoja = 0;
        self.destino = None;
        if self.busca.is_some() {
            self.rebuscar();
        }
    }
    fn cerrar(&mut self, i: usize) {
        if i >= self.pestanas.len() {
            return;
        }
        let p = self.pestanas.remove(i);
        self.password_closed(&p);
        self.olvidar_copia(p.id);
        p.cerrada.store(true, Relaxed);
        if let Some(c) = &p.conversion {
            c.store(true, Relaxed);
        }
        drop(p);
        self.pintor.vaciar_imagenes();
        self.resumen = None;
        crate::plataforma::soltar_memoria();
        self.nombre_hoja = None;
        self.actual = if i < self.actual { self.actual - 1 } else { self.actual };
        self.elegir(self.actual);
    }

    pub fn evento(&mut self, e: Evento) -> Option<Orden2> {
        let de = |v: &mut Vec<Pestana>, id| v.iter_mut().position(|p| p.id == id);
        match e {
            Evento::Abrir(v) => {
                self.soltando = false;
                v.into_iter().for_each(|p| self.abrir(p))
            }
            Evento::Libro(id, l) => {
                let Some(i) = de(&mut self.pestanas, id) else { return None };
                if std::mem::take(&mut self.pestanas[i].recargando) {
                    self.pestanas[i].editor = None;
                }
                match &mut self.pestanas[i].vista {
                    Vista::Hoja(v) => v.actualizar(l),
                    v => *v = Vista::Hoja(Box::new(VistaHoja::nueva(l))),
                }
                self.resumen = None;
            }
            Evento::Word(id, p) => {
                let Some(i) = de(&mut self.pestanas, id) else { return None };
                self.pestanas[i].recargando = false;
                match &mut self.pestanas[i].vista {
                    Vista::Word(v) => v.actualizar(p),
                    Vista::Laminas(_) => {}
                    v => *v = Vista::Word(Box::new(VistaWord::nueva(p))),
                }
            }
            Evento::Laminas(id, p) => {
                let i = de(&mut self.pestanas, id)?;
                self.poner_laminas(i, p);
            }
            Evento::Listo(id, a) => {
                let Some(i) = de(&mut self.pestanas, id) else { return None };
                let mut vistos = std::collections::HashSet::new();
                self.pestanas[i].avisos = a.into_iter().filter(|x| vistos.insert(x.clone())).collect();
                self.pestanas[i].leyendo = false;
                self.password_read(i);
                let p = &mut self.pestanas[i];
                if let (Vista::Hoja(v), None) = (&mut p.vista, &p.editor) {
                    v.preparar_grafo = true;
                }
                crate::recientes::apuntar(&self.pestanas[i].ruta);
                if self.busca.is_some() && i == self.actual {
                    self.rebuscar();
                }
            }
            Evento::Fallo(id, e) => {
                let Some(i) = de(&mut self.pestanas, id) else { return None };
                let p = &mut self.pestanas[i];
                p.leyendo = false;
                if std::mem::take(&mut p.recargando) {
                    // It may be being saved right now: keep what was there, without taking the new one as read.
                    (p.ilegible, p.sello) = (p.sello, p.anterior);
                    p.nota = Some("El archivo ha cambiado y no se puede leer: ves la versión anterior (F5 reintenta)".into());
                    return None;
                }
                if self.password_failed(i, &e) {
                    return None;
                }
                let p = &mut self.pestanas[i];
                if e.is_empty() {
                    crate::recientes::apuntar(&p.ruta);
                }
                p.vista = if e.is_empty() {
                    Vista::Ajena("RustyOffice todavía no tiene vista propia para este formato.".into())
                } else if let Some(m) = crate::formatos::ajena(&e) {
                    Vista::Ajena(m)
                } else {
                    Vista::Error(e)
                };
            }
            Evento::Convertido(id, r) => {
                let Some(i) = de(&mut self.pestanas, id) else { return None };
                let p = &mut self.pestanas[i];
                p.conversion = None;
                p.nota = match r {
                    Ok(f) => match libreoffice::abrir_fuera(f.as_os_str()) {
                        Ok(()) => Some("Abierto en el visor de PDF".into()),
                        Err(e) => Some(e),
                    },
                    Err(e) => Some(trf!("Ver con LibreOffice: {}", e)),
                };
            }
            Evento::Pdf(id, r, imprime) => self.pdf_hecho(id, r, imprime),
            Evento::Guardar(id, r) => {
                return match r {
                    Some(r) => self.guardar_en(id, r),
                    None => {
                        self.password_cancelled(id);
                        self.tras = Tras::Nada;
                        self.pide_pdf = false;
                        None
                    }
                }
            }
            Evento::Imagen(id, r) if self.pestanas.iter().any(|p| p.id == id && matches!(p.vista, Vista::Laminas(_))) => self.imagen_laminas(id, r),
            Evento::Imagen(id, r) if self.pestanas.iter().any(|p| p.id == id && matches!(p.vista, Vista::Hoja(_))) => self.poner_imagen_hoja(id, r),
            Evento::Imagen(id, r) => self.poner_imagen(id, r),
            Evento::Hallado(n, r) => {
                if n == self.num_busca && self.buscando.take().is_some() {
                    if let Some(Vista::Hoja(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                        v.poner_hallazgos(r);
                    }
                }
            }
            Evento::Oscuro(o) => self.oscuro = o,
            Evento::Arrastrando(b) => self.soltando = b,
            Evento::Combinar(m) => return self.evento_combinar(m),
            Evento::Imprenta(a) => self.aviso_imprimir(a),
            Evento::Existen(_) | Evento::Activar(_) => {}
            Evento::Ortografia => self.ortografia_lista(),
            Evento::Recuperar => self.recuperacion_tick(),
            Evento::Maqueta(id) => self.maqueta_lista(id),
        }
        None
    }

    // ---------- Drawing ----------

    pub fn pintar(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        self.e = e;
        self.enganchar_ortografia();
        let t = self.tema();
        let (aw, ah) = (w as f32 / e, h as f32 / e);
        self.zonas.clear();
        let mut l = Lienzo::nuevo(px, w, h);
        self.escritos.clear();
        if self.pase.is_some() {
            if self.pintar_pase(&mut l, w, h, e) {
                return;
            }
            self.pase = None;
        }
        let mut y = ALTO_PEST + ALTO_BARRA;
        let es_hoja = matches!(self.vista(), Some(Vista::Hoja(_)));
        let laminas = matches!(self.vista(), Some(Vista::Laminas(_)));
        let con_formato = es_hoja || laminas || matches!(self.vista(), Some(Vista::Word(v)) if v.laminas.is_none());
        if con_formato {
            y += barra::ALTO_FORMATO;
        }
        if es_hoja {
            y += ALTO_FORMULA;
        }
        y += self.alto_aviso(aw);
        let pie = if self.pestanas.is_empty() { 0. } else { ALTO_PIE };
        let lado = self.ancho_correspondencia(aw);
        self.contenido = [0., y, (aw - ANCHO_DESP - lado).max(1.), (ah - y - pie - ANCHO_DESP).max(1.)];
        self.reservar_maq();
        l.rect(0., y * e, w as f32, (ah - y) * e, t.mesa);
        let area = self.contenido;
        // A drawing failure only affects its own tab.
        let r = catch_unwind(AssertUnwindSafe(|| match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.pintar(&mut l, &mut self.pintor, &mut self.fuentes, area, e, t),
            Some(Vista::Word(v)) => v.pintar(&mut l, &mut self.pintor, area, e, t),
            Some(Vista::Laminas(v)) => v.pintar(&mut l, &mut self.pintor, &mut self.fuentes, area, e, t),
            _ => {}
        }));
        if r.is_err() {
            l = Lienzo::nuevo(px, w, h);
            l.rect(0., y * e, w as f32, (ah - y) * e, t.mesa);
            self.pestanas[self.actual].vista = Vista::Error("No se puede mostrar este archivo.".into());
        }
        let mut o = vec![];
        self.botones_filtro();
        self.botones_esquema();
        self.sobre_hoja(&mut o, t);
        self.sobre_laminas(&mut o, t);
        self.centro(&mut o, t);
        self.pintar_notas(&mut o, t);
        self.pintar_globos(&mut o, t);
        self.pintar_zona_folio(&mut o, t);
        self.barras(&mut o, t);
        self.arriba(&mut o, aw, t);
        if laminas && self.es_dibujo_actual() {
            self.barra_dibujo(&mut o, aw, t);
        } else if laminas {
            self.barra_laminas(&mut o, aw, t);
        } else if con_formato {
            self.formato(&mut o, aw, t);
        }
        if es_hoja {
            self.formula(&mut o, aw, t);
        }
        self.pintar_aviso(&mut o, aw, t);
        if pie > 0. {
            self.pie(&mut o, aw, ah, t);
        }
        self.pintar_combinar(&mut o, aw, ah, t);
        if self.busca.is_some() {
            self.cuadro_busqueda(&mut o, aw, y, t);
        }
        if self.ver_avisos {
            self.lista_avisos(&mut o, aw, ah, t);
        }
        if let Some(d) = self.destino.clone() {
            // Shown before clicking: the text of a link may say something else.
            let w = (self.ancho_crudo(&d, TAM, false) + 20.).min(aw - 20.).max(20.);
            let c = [0., ah - pie - ANCHO_DESP - 26., w, 26.];
            o.push(Orden::Rect { x: c[0], y: c[1], w, h: c[3], color: t.barra });
            o.extend(dibujo::marco(c[0], c[1], w, c[3], 1., t.linea));
            self.recortado_crudo(&mut o, &d, 10., c[1] + 13., w - 20., TAM, t.texto);
        }
        if self.soltando {
            o.push(Orden::Velo { x: 0., y, w: aw, h: ah - y, color: t.acento, alfa: 0.25 });
            o.extend(dibujo::marco(0., y, aw, ah - y, 3., t.acento));
            self.rotulo(&mut o, "Suelta para abrir", aw / 2., y + (ah - y) / 2., 20., t.texto, true);
        }
        self.pintar_comentarios_fijos(&mut o, t);
        self.pintar_validacion(&mut o, aw, ah, t);
        self.pintar_comentario(&mut o, aw, ah, t);
        self.pintar_ayuda(&mut o, aw, t);
        self.pintar_filtro(&mut o, aw, ah, t);
        self.pintar_zona(&mut o, aw, ah, t);
        self.pintar_ecuacion(&mut o, aw, ah, t);
        self.pintar_dialogo_folio(&mut o, aw, ah, t);
        self.pintar_orto(&mut o, t);
        self.pintar_completado(&mut o, t);
        self.pintar_maq(&mut o, aw, ah, t);
        self.pintar_dialogo(&mut o, aw, ah, t);
        self.pintar_comun(&mut o, aw, ah, t);
        self.pintar_imprimir(&mut o, aw, ah, t);
        self.pintar_datos(&mut o, aw, ah, t);
        self.pintar_herr(&mut o, aw, ah, t);
        self.pintar_menu(&mut o, aw, ah, t);
        self.pintar_pregunta(&mut o, aw, ah, t);
        self.pintor.pintar(&mut l, &o, e, 0., 0.);
    }
    fn vista(&self) -> Option<&Vista> {
        self.pestanas.get(self.actual).map(|p| &p.vista)
    }
    /// Width of an interface string, translated like [`App::rotulo`] draws it.
    fn ancho(&mut self, s: &str, tam: f32, negrita: bool) -> f32 {
        self.ancho_crudo(crate::idioma::tr(s), tam, negrita)
    }
    /// Width of document text or user input: never translated.
    fn ancho_crudo(&mut self, s: &str, tam: f32, negrita: bool) -> f32 {
        let c = self.fuentes.buscar("Carlito", negrita, false);
        self.fuentes.ancho(&c, s) * tam
    }
    /// Interface string, in the interface language.
    #[allow(clippy::too_many_arguments)]
    fn rotulo(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, tam: f32, color: u32, centro: bool) -> f32 {
        self.rotulo_crudo(o, crate::idioma::tr(s), x, y, tam, color, centro)
    }
    /// Document text, names and user input, drawn as they are.
    #[allow(clippy::too_many_arguments)]
    fn rotulo_crudo(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, tam: f32, color: u32, centro: bool) -> f32 {
        #[cfg(test)]
        crate::idioma::dibujado(s);
        let c = self.fuentes.buscar("Carlito", false, false);
        let forma = self.fuentes.formar(&c, s);
        let w = forma.ancho * tam;
        let x = if centro { x - w / 2. } else { x };
        o.push(Orden::Texto { x, y: y + c.altura_x * tam * 0.62, tam, color, forma, giro: 0. });
        w
    }
    /// Text cut short with an ellipsis. `y` is the centre.
    #[allow(clippy::too_many_arguments)]
    fn recortado(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, w: f32, tam: f32, color: u32) {
        self.recortado_crudo(o, crate::idioma::tr(s), x, y, w, tam, color);
    }
    /// [`App::recortado`] for document text: never translated.
    #[allow(clippy::too_many_arguments)]
    fn recortado_crudo(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, w: f32, tam: f32, color: u32) {
        let s: String = s.chars().take(600).map(|c| if c.is_control() { ' ' } else { c }).collect();
        if self.ancho_crudo(&s, tam, false) <= w {
            self.rotulo_crudo(o, &s, x, y, tam, color, false);
            return;
        }
        let c = self.fuentes.buscar("Carlito", false, false);
        let f = self.fuentes.formar(&c, &s);
        let mut b = f.byte_en(((w - tam * 0.8) / tam).max(0.)).min(s.len());
        while !s.is_char_boundary(b) {
            b -= 1;
        }
        let s = format!("{}…", s[..b].trim_end());
        self.rotulo_crudo(o, &s, x, y, tam, color, false);
    }
    #[allow(clippy::too_many_arguments)]
    fn boton(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, h: f32, a: Accion, t: &Tema) -> f32 {
        let s = crate::idioma::tr(s);
        let w = self.ancho_crudo(s, TAM, false) + 20.;
        let c = [x, y, w, h];
        if dentro(c, self.raton.0, self.raton.1) {
            o.push(Orden::Rect { x, y, w, h, color: t.encima });
        }
        self.rotulo_crudo(o, s, x + 10., y + h / 2., TAM, t.texto, false);
        self.zonas.push((c, a));
        w
    }
    fn aspa(o: &mut Vec<Orden>, x: f32, y: f32, r: f32, color: u32) {
        for s in [1., -1.] {
            o.push(Orden::Linea { x0: x - r, y0: y - r * s, x1: x + r, y1: y + r * s, grosor: 1.3, color, patron: dibujo::Patron::Continuo });
        }
    }

    fn arriba(&mut self, o: &mut Vec<Orden>, aw: f32, t: &Tema) {
        o.push(Orden::Rect { x: 0., y: 0., w: aw, h: ALTO_PEST, color: t.fondo });
        o.push(Orden::Rect { x: 0., y: ALTO_PEST, w: aw, h: ALTO_BARRA, color: t.barra });
        let n = self.pestanas.len().max(1) as f32;
        let w = ((aw - 8.) / n).min(230.);
        for i in 0..self.pestanas.len() {
            let x = 4. + i as f32 * w;
            let c = [x, 4., w - 2., ALTO_PEST - 4.];
            let encima = dentro(c, self.raton.0, self.raton.1);
            if i == self.actual || encima {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if i == self.actual { t.barra } else { t.encima } });
            }
            if i == self.actual {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: 2., color: t.acento });
            }
            self.zonas.push((c, Accion::Pestana(i)));
            let p = &self.pestanas[i];
            let s = format!("{}{}", if p.cambiado() { "• " } else { "" }, p.titulo);
            let cierre = w > 70.;
            self.recortado_crudo(o, &s, x + 10., 4. + c[3] / 2., w - if cierre { 40. } else { 14. }, TAM, t.texto);
            if cierre {
                let q = [x + w - 26., 9., 20., 20.];
                if dentro(q, self.raton.0, self.raton.1) {
                    o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.linea });
                }
                Self::aspa(o, q[0] + 10., q[1] + 10., 4., t.tenue);
                self.zonas.push((q, Accion::Cerrar(i)));
            }
        }
        let y = ALTO_PEST + 4.;
        let h = ALTO_BARRA - 8.;
        let fin = aw - self.reserva_ayuda();
        let mut x = 6.;
        x += self.boton(o, "Archivo ▾", x, y, h, Accion::MenuArchivo, t) + 2.;
        x += self.boton(o, "Abrir", x, y, h, Accion::Abrir, t) + 2.;
        x += self.boton(o, "Herramientas ▾", x, y, h, Accion::Orto(ortografia::Oo::Herramientas), t) + 2.;
        if let Some(p) = self.pestanas.get(self.actual) {
            let (conv, nota, pdf) = (p.conversion.is_some(), p.nota.clone(), p.pdf);
            let laminas = matches!(&p.vista, Vista::Word(v) if v.laminas.is_some());
            let es_hoja = matches!(p.vista, Vista::Hoja(_));
            let (es_lam, otra) = (matches!(p.vista, Vista::Laminas(_)), matches!(p.vista, Vista::Hoja(_) | Vista::Word(_)));
            let dibujo = matches!(&p.vista, Vista::Laminas(v) if v.es_dibujo());
            if es_lam {
                x += self.boton(o, "Guardar", x, y, h, Accion::Guardar, t) + 2.;
                if !dibujo {
                    x += self.boton(o, "Presentar", x, y, h, Accion::Presentar, t) + 2.;
                }
            }
            if otra {
                x += if laminas { self.boton(o, "Presentar", x, y, h, Accion::Presentar, t) } else { self.boton(o, "Guardar", x, y, h, Accion::Guardar, t) } + 2.;
                x += self.boton(o, "Buscar", x, y, h, Accion::Buscar, t) + 2.;
                if !laminas && !matches!(self.vista(), Some(Vista::Hoja(_))) {
                    x += self.boton(o, "Ver ▾", x, y, h, Accion::Maq(maqueta::Am::MenuVer), t) + 2.;
                }
            }
            if es_hoja {
                x += self.boton(o, "Datos ▾", x, y, h, Accion::Dialogo(dialogo::Act::MenuDatos), t) + 2.;
            }
            if conv {
                x += self.boton(o, "Cancelar", x, y, h, Accion::Cancelar, t) + 8.;
                self.rotulo(o, if pdf { "Preparando el PDF…" } else { "Convirtiendo con LibreOffice…" }, x, y + h / 2., TAM, t.tenue, false);
            } else {
                x += self.boton(o, "Ver con LibreOffice", x, y, h, Accion::Libreoffice, t) + 8.;
                if let Some(s) = nota {
                    self.recortado(o, &s, x, y + h / 2., (fin - x - 130.).max(0.), TAM, t.tenue);
                }
            }
        }
        let s = if self.oscuro { "Tema claro" } else { "Tema oscuro" };
        let w = self.ancho(s, TAM, false) + 20.;
        if fin - w - 6. > x {
            self.boton(o, s, fin - w - 6., y, h, Accion::Tema, t);
        }
        self.botones_ayuda(o, fin, x, y, h, t);
        o.push(Orden::Rect { x: 0., y: ALTO_PEST + ALTO_BARRA - 1. / self.e, w: aw, h: 1. / self.e, color: t.linea });
    }

    fn formula(&mut self, o: &mut Vec<Orden>, aw: f32, t: &Tema) {
        let y = ALTO_PEST + ALTO_BARRA + barra::ALTO_FORMATO;
        o.push(Orden::Rect { x: 0., y, w: aw, h: ALTO_FORMULA, color: t.campo });
        let Some(Vista::Hoja(v)) = self.vista() else { return };
        let (Some(h), Some((r, (f, c)))) = (v.hoja(), v.seleccion()) else { return };
        let uno = r.f0 == r.f1 && r.c0 == r.c1 || h.combinada(f, c) == Some(r);
        let (f, c) = h.combinada(f, c).map_or((f, c), |m| (m.f0, m.c0));
        let nombre = if uno {
            format!("{}{}", ::hoja::letras(c), f + 1)
        } else if r.f1 - r.f0 == ::hoja::MAX_FILAS - 1 && r.c1 - r.c0 == ::hoja::MAX_COLS - 1 {
            "Toda la hoja".into()
        } else if r.f1 - r.f0 == ::hoja::MAX_FILAS - 1 {
            format!("{}:{}", ::hoja::letras(r.c0), ::hoja::letras(r.c1))
        } else if r.c1 - r.c0 == ::hoja::MAX_COLS - 1 {
            format!("{}:{}", r.f0 + 1, r.f1 + 1)
        } else {
            format!("{}{}:{}{}", ::hoja::letras(r.c0), r.f0 + 1, ::hoja::letras(r.c1), r.f1 + 1)
        };
        let s = v.libro.editable(&h, f, c);
        self.pintar_caja(o, &nombre, y, t);
        o.push(Orden::Rect { x: 126., y: y + 4., w: 1. / self.e, h: ALTO_FORMULA - 8., color: t.linea });
        let c = [136., y + 1., (aw - 146.).max(10.), ALTO_FORMULA - 3.];
        self.zonas.push(([130., y, aw - 130., ALTO_FORMULA], Accion::Campo(Cual::Formula)));
        match self.pestanas[self.actual].celda.as_ref().map(|c| c.campo.clone()) {
            Some(k) => {
                let cara = self.fuentes.buscar("Carlito", false, false);
                let e = self.pintar_campo(o, &k, c, &cara, TAM, t.texto, t);
                self.escritos.push((Cual::Formula, e));
            }
            None => self.recortado_crudo(o, &s, c[0], y + ALTO_FORMULA / 2., c[2], TAM, t.texto),
        }
        o.push(Orden::Rect { x: 0., y: y + ALTO_FORMULA - 1. / self.e, w: aw, h: 1. / self.e, color: t.linea });
    }

    /// Messages when there is no document to show.
    fn centro(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let [x, y, w, h] = self.contenido;
        let (cx, cy) = (x + w / 2., y + h / 2.);
        let mut v = vec![];
        let (titulo, detalle, ver) = match self.vista() {
            None => {
                let (t, d, b) = self.bienvenida();
                v = b;
                (t, d, false)
            }
            Some(Vista::Cargando) => ("Abriendo…".into(), String::new(), false),
            Some(Vista::Error(e)) => ("No se ha podido abrir".into(), e.clone(), false),
            Some(Vista::Ajena(e)) => ("Sin vista propia".into(), e.clone(), true),
            _ => return,
        };
        let titulo = if self.password_button().is_some() { "Protegido con contraseña".into() } else { titulo };
        self.rotulo(o, &titulo, cx, cy - 20., 22., t.texto, true);
        for (i, l) in detalle.lines().take(5).enumerate() {
            self.rotulo(o, l, cx, cy + 10. + i as f32 * 20., 15., t.tenue, true);
        }
        if ver {
            v = vec![("Ver con LibreOffice", Accion::Libreoffice)];
        }
        v.extend(self.password_button());
        let anchos: Vec<f32> = v.iter().map(|b| self.ancho(b.0, TAM, false) + 20.).collect();
        let mut x = cx - (anchos.iter().sum::<f32>() + 8. * (v.len().max(1) - 1) as f32) / 2.;
        for ((s, a), w) in v.iter().zip(anchos) {
            o.extend(dibujo::marco(x, cy + 34., w, 30., 1., t.linea));
            self.boton(o, s, x, cy + 34., 30., *a, t);
            x += w + 8.;
        }
    }

    fn barra(&self, vertical: bool) -> Option<(f64, f64, f64)> {
        match self.vista()? {
            Vista::Hoja(v) => Some(v.barra(vertical)),
            Vista::Word(v) => Some(v.barra(vertical)),
            _ => None,
        }
    }
    /// Scrollbar thumb: track, start and length.
    fn tirador(&self, vertical: bool) -> Option<(Caja, f32, f32)> {
        let (p, v, t) = self.barra(vertical)?;
        if t <= v + 0.5 {
            return None;
        }
        let [x, y, w, h] = self.contenido;
        let c = if vertical { [x + w, y, ANCHO_DESP, h] } else { [x, y + h, w, ANCHO_DESP] };
        let largo = if vertical { h } else { w };
        let g = ((v / t) as f32 * largo).max(28.).min(largo);
        Some((c, (p / (t - v)) as f32 * (largo - g), g))
    }
    fn barras(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let [x, y, w, h] = self.contenido;
        if self.barra(true).is_none() {
            return;
        }
        o.push(Orden::Rect { x: x + w, y, w: ANCHO_DESP, h: h + ANCHO_DESP, color: t.barra });
        o.push(Orden::Rect { x, y: y + h, w, h: ANCHO_DESP, color: t.barra });
        for v in [true, false] {
            let Some((c, p, g)) = self.tirador(v) else { continue };
            let activo = dentro(c, self.raton.0, self.raton.1) || matches!(self.arrastre, Arrastre::Barra { vertical, .. } if vertical == v);
            let color = if activo { t.tenue } else { t.tirador };
            o.push(if v {
                Orden::Rect { x: c[0] + 3., y: c[1] + p, w: ANCHO_DESP - 6., h: g, color }
            } else {
                Orden::Rect { x: c[0] + p, y: c[1] + 3., w: g, h: ANCHO_DESP - 6., color }
            });
            self.zonas.push((c, Accion::Barra(v)));
        }
    }

    fn pie(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let y = ah - ALTO_PIE;
        let m = y + ALTO_PIE / 2.;
        o.push(Orden::Rect { x: 0., y, w: aw, h: ALTO_PIE, color: t.barra });
        o.push(Orden::Rect { x: 0., y, w: aw, h: 1. / self.e, color: t.linea });
        let mut der = aw - 6.;
        let zoom = match self.vista() {
            Some(Vista::Hoja(v)) => Some(v.zoom()),
            Some(Vista::Word(v)) => Some(v.zoom),
            Some(Vista::Laminas(v)) => Some(v.zoom()),
            _ => None,
        };
        if let Some(z) = zoom {
            for (s, a) in [("+".to_string(), Accion::Zoom(1)), (format!("{} %", (z * 100.).round()), Accion::Zoom(0)), ("−".into(), Accion::Zoom(-1))] {
                der -= self.ancho(&s, TAM, false) + 20.;
                self.boton(o, &s, der, y + 1., ALTO_PIE - 2., a, t);
            }
            if matches!(self.vista(), Some(Vista::Word(_))) {
                der -= self.ancho("Ajustar", TAM, false) + 20.;
                self.boton(o, "Ajustar", der, y + 1., ALTO_PIE - 2., Accion::Ajustar, t);
                if self.notas_actuales().is_some() {
                    der -= self.ancho("Notas", TAM, false) + 20.;
                    self.boton(o, "Notas", der, y + 1., ALTO_PIE - 2., Accion::Notas, t);
                }
            }
        }
        if self.es_presentacion() && !self.es_dibujo_actual() {
            der -= self.ancho("Notas", TAM, false) + 20.;
            self.boton(o, "Notas", der, y + 1., ALTO_PIE - 2., Accion::Notas, t);
        }
        let Some(p) = self.pestanas.get(self.actual) else { return };
        if p.leyendo && !matches!(p.vista, Vista::Cargando) {
            let w = self.ancho("Leyendo…", TAM, false) + 14.;
            der -= w;
            self.rotulo(o, "Leyendo…", der, m, TAM, t.tenue, false);
        }
        let n = self.pestanas[self.actual].avisos.len();
        if n > 0 {
            let s = if n == 1 { "Aviso: 1".to_string() } else { trf!("Avisos: {}", n) };
            der -= self.ancho(&s, TAM, false) + 20.;
            let c = [der, y + 1., aw, ALTO_PIE - 2.];
            o.push(Orden::Rect { x: c[0], y: c[1] + 3., w: self.ancho(&s, TAM, false) + 20., h: c[3] - 6., color: t.aviso });
            let w = self.boton(o, &s, der, y + 1., ALTO_PIE - 2., Accion::Avisos, t);
            debug_assert!(w > 0.);
        }
        der -= 10.;
        let cuenta = self.recuento_folio().map(|c| format!("     {c}")).unwrap_or_default();
        let word = match self.vista() {
            Some(Vista::Word(v)) => Some(if v.laminas.is_some() { trf!("Diapositiva {} de {}", v.pagina_actual() + 1, v.paginas.len()) } else { trf!("Página {} de {}", v.pagina_actual() + 1, v.paginas.len()) } + &cuenta),
            Some(Vista::Laminas(v)) if v.en_patron() => v.estado_patron(),
            Some(Vista::Laminas(v)) => Some(if v.es_dibujo() { trf!("Página {} de {}", v.actual + 1, v.num()) } else { trf!("Diapositiva {} de {}", v.actual + 1, v.num()) }),
            _ => None,
        };
        if let Some(s) = word {
            let s = if self.pestanas[self.actual].leyendo { "Preparando páginas…".into() } else { s };
            self.rotulo(o, &s, 12., m, TAM, t.texto, false);
            return;
        }
        let Some(Vista::Hoja(v)) = self.vista() else { return };
        if let Some((r, _)) = v.seleccion() {
            let k = (self.pestanas[self.actual].id, v.idx, r);
            if self.resumen.as_ref().is_none_or(|x| x.0 != k) {
                let s = v.resumen();
                self.resumen = Some((k, s));
            }
        }
        if let Some(s) = self.resumen.as_ref().and_then(|r| r.1.clone()) {
            let w = self.ancho(&s, TAM, false);
            if w < der * 0.7 {
                der -= w + 10.;
                self.rotulo(o, &s, der, m, TAM, t.texto, false);
            }
        }
        // Sheet tabs.
        let Some(Vista::Hoja(v)) = self.vista() else { return };
        let idx = v.idx;
        let hojas: Vec<(usize, String, Option<u32>)> =
            v.libro.hojas.iter().enumerate().filter(|h| !h.1.oculta).map(|(i, h)| (i, h.nombre.clone(), h.color_pestana)).collect();
        let anchos: Vec<f32> = hojas.iter().map(|h| (self.ancho_crudo(&h.1, TAM, false) + 20.).min(260.)).collect();
        let cabe = |desde: usize, x: f32| {
            let mut x = x;
            (desde..anchos.len()).take_while(|i| {
                x += anchos[*i];
                x <= der
            }).count()
        };
        let mut x = 4.;
        let todas = cabe(0, x) == hojas.len();
        if todas {
            self.primera_hoja = 0;
        } else {
            for (s, d) in [("‹", -1), ("›", 1)] {
                x += self.boton(o, s, x, y + 1., ALTO_PIE - 2., Accion::RuedaHojas(d), t);
            }
            self.primera_hoja = self.primera_hoja.min(hojas.len().saturating_sub(1));
        }
        for (k, (i, n, c)) in hojas.iter().enumerate().skip(self.primera_hoja) {
            let w = anchos[k];
            if x + w > der && k > self.primera_hoja {
                break;
            }
            let caja = [x, y + 1., w.min((der - x).max(20.)), ALTO_PIE - 2.];
            let encima = dentro(caja, self.raton.0, self.raton.1);
            if *i == idx || encima {
                o.push(Orden::Rect { x, y: caja[1], w: caja[2], h: caja[3], color: if *i == idx { t.campo } else { t.encima } });
            }
            if let Some(c) = c.or((*i == idx).then_some(t.acento)) {
                o.push(Orden::Rect { x, y: y + ALTO_PIE - 3., w: caja[2], h: 3., color: c });
            }
            match self.nombre_hoja.as_ref().filter(|n| n.0 == *i).map(|n| n.1.clone()) {
                Some(k) => {
                    let ancho = (self.ancho_crudo(&k.texto, TAM, false) + 20.).max(90.);
                    o.push(Orden::Rect { x, y: caja[1], w: ancho, h: caja[3], color: t.campo });
                    o.extend(dibujo::marco(x, caja[1], ancho, caja[3] - 1., 1.5, t.acento));
                    let cara = self.fuentes.buscar("Carlito", false, false);
                    let c = [x + 8., caja[1], ancho - 16., caja[3]];
                    let e = self.pintar_campo(o, &k, c, &cara, TAM, t.texto, t);
                    self.escritos.push((Cual::NombreHoja, e));
                    self.zonas.push(([x, caja[1], ancho, caja[3]], Accion::Campo(Cual::NombreHoja)));
                    x += ancho;
                }
                None => {
                    self.recortado_crudo(o, n, x + 10., m, caja[2] - 18., TAM, t.texto);
                    self.zonas.push((caja, Accion::Hoja(*i)));
                    x += w;
                }
            }
        }
        if x + 28. < der {
            self.boton(o, "+", x + 2., y + 1., ALTO_PIE - 2., Accion::NuevaHoja, t);
        }
    }

    fn cuadro_busqueda(&mut self, o: &mut Vec<Orden>, aw: f32, y: f32, t: &Tema) {
        let Some(busca) = self.busca.clone() else { return };
        let cambia = self.reemplazo.clone();
        let w = 540f32.min(aw - 20.);
        let (x, y, h) = (aw - w - 24., y + 8., if cambia.is_some() { 72. } else { 38. });
        o.push(Orden::Rect { x, y, w, h, color: t.barra });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        // The box covers what is underneath.
        self.zonas.push(([x, y, w, h], Accion::Campo(Cual::Busca)));
        // Right of the fields: options, the count and five buttons.
        let derecha = 258.;
        let opciones = self.botones_opciones(o, x + w - derecha - 4., y + 6., t);
        let cara = self.fuentes.buscar("Carlito", false, false);
        let hay = !busca.texto.is_empty();
        for (i, (k, pista, cual)) in [(Some(busca), "Buscar", Cual::Busca), (cambia.clone(), "Reemplazar por", Cual::Reemplazo)].into_iter().enumerate() {
            let Some(k) = k else { continue };
            let c = [x + 6., y + 6. + i as f32 * 34., (w - derecha - 12. - opciones).max(20.), 26.];
            let foco = self.foco == Some(cual);
            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
            o.extend(dibujo::marco(c[0], c[1], c[2], c[3], if foco { 2. } else { 1. }, if foco { t.acento } else { t.linea }));
            if k.texto.is_empty() {
                self.rotulo(o, pista, c[0] + 8., c[1] + 13., TAM, t.tenue, false);
            }
            let dentro = [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.];
            if foco || !k.texto.is_empty() {
                let mut v = vec![];
                let e = self.pintar_campo(&mut v, &k, dentro, &cara, TAM, t.texto, t);
                if !foco {
                    // Without the cursor bar, which is the last thing before the clip is closed.
                    v.remove(v.len() - 2);
                }
                o.extend(v);
                self.escritos.push((cual, e));
            }
            self.zonas.push((c, Accion::Campo(cual)));
        }
        let (n, c) = self.cuantos_hallazgos();
        let r = match self.herr.fallo.filter(|_| hay) {
            Some(f) => crate::idioma::tr(herramientas::texto_fallo(f)).to_string(),
            None if !hay => String::new(),
            None if self.buscando.is_some() => crate::idioma::tr("Buscando…").to_string(),
            None if n == 0 => crate::idioma::tr("Sin resultados").to_string(),
            None => trf!("{} de {}", c + 1, n),
        };
        let bx = x + w - derecha;
        self.recortado_crudo(o, &r, bx + 4., y + 19., 116., 13., if self.herr.fallo.is_some() && hay { t.acento } else { t.tenue });
        let mut bx2 = x + w - 139.;
        let lista = self.herr.lista.is_some();
        for (s, a) in [("☰", Accion::Herr(herramientas::Hr::BuscarTodo)), ("⇄", Accion::Reemplazo), ("‹", Accion::Siguiente(-1)), ("›", Accion::Siguiente(1)), ("×", Accion::CerrarBusqueda)] {
            if lista && s == "☰" {
                o.push(Orden::Rect { x: bx2, y: y + 5., w: 26., h: 28., color: t.encima });
            }
            self.boton(o, s, bx2, y + 5., 28., a, t);
            bx2 += 27.;
        }
        if cambia.is_some() {
            let a = self.boton(o, "Reemplazar", bx + 4., y + 39., 28., Accion::Reemplazar(false), t);
            self.boton(o, "Todo", bx + 8. + a, y + 39., 28., Accion::Reemplazar(true), t);
        }
        self.pintar_resultados(o, x, y + h + 4., w, t);
    }

    /// Text in lines no wider than a given width.
    fn lineas(&mut self, s: &str, w: f32, tam: f32, max: usize) -> Vec<String> {
        let mut v = vec![];
        for p in s.split('\n') {
            let mut l = String::new();
            for q in p.split(' ') {
                let con = if l.is_empty() { q.to_string() } else { format!("{l} {q}") };
                if !l.is_empty() && self.ancho_crudo(&con, tam, false) > w {
                    v.push(std::mem::replace(&mut l, q.to_string()));
                } else {
                    l = con;
                }
                if v.len() >= max {
                    v.push("…".into());
                    return v;
                }
            }
            v.push(l);
        }
        v
    }
    fn pintar_comentario(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some((s, x, y)) = self.comentario.clone().filter(|_| self.menu.is_none() && self.filtro.is_none() && self.zona_papel.is_none() && self.pregunta.is_none() && self.arrastre == Arrastre::No) else { return };
        let v = self.lineas(&s, 300f32.min(aw - 40.), TAM, 18);
        let w = v.iter().map(|l| self.ancho_crudo(l, TAM, false)).fold(0f32, f32::max).min(aw - 30.) + 20.;
        let h = v.len() as f32 * 18. + 14.;
        let x = (x + 14.).min(aw - w - 4.).max(2.);
        let y = if y + 18. + h < ah { y + 18. } else { (y - h - 8.).max(2.) };
        o.push(Orden::Velo { x: x + 2., y: y + 3., w, h, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w, h, color: if self.oscuro { t.barra } else { 0xFFF8DC } });
        o.extend(dibujo::marco(x, y, w, h, 1., if self.oscuro { t.linea } else { 0xD8C77A }));
        for (i, l) in v.iter().enumerate() {
            self.recortado_crudo(o, l, x + 10., y + 16. + i as f32 * 18., w - 14., TAM, t.texto);
        }
    }
    fn lista_avisos(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(p) = self.pestanas.get(self.actual) else { return };
        let mut v: Vec<String> = p.avisos.iter().take(14).cloned().collect();
        if p.avisos.len() > 14 {
            v.push(trf!("y {} más", p.avisos.len() - 14));
        }
        let w = 560f32.min(aw - 20.);
        let h = v.len() as f32 * 22. + 16.;
        let (x, y) = (aw - w - 10., ah - ALTO_PIE - h - 6.);
        o.push(Orden::Rect { x, y, w, h, color: t.barra });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        for (i, s) in v.iter().enumerate() {
            let mut c = s.chars();
            let s: String = c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default();
            self.recortado(o, &s, x + 12., y + 19. + i as f32 * 22., w - 24., TAM, t.texto);
        }
        self.zonas.push(([x, y, w, h], Accion::Avisos));
    }

    // ---------- Input ----------

    fn rebuscar(&mut self) {
        self.num_busca += 1;
        if let Some(b) = self.buscando.take() {
            b.store(true, Relaxed);
        }
        let Some(s) = self.busca.as_ref().map(|b| b.texto.clone()) else { return };
        self.pasar_opciones();
        let patron = self.patron_de(&s);
        // In a huge sheet, searching on every key would freeze the window.
        if let Some(Vista::Hoja(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            let Some(patron) = patron.clone() else {
                v.hallazgos.clear();
                return;
            };
            if let Some(h) = v.hoja().filter(|h| !s.is_empty() && h.num_celdas() > 50_000) {
                v.hallazgos.clear();
                let parar = Arc::new(AtomicBool::new(false));
                let (l, em, n, p) = (v.libro.clone(), self.emisor.clone(), self.num_busca, parar.clone());
                let hilo = move || {
                    let r = l.buscar_patron(&h, &patron, &p);
                    if !p.load(Relaxed) {
                        em(Evento::Hallado(n, r));
                    }
                };
                if std::thread::Builder::new().spawn(hilo).is_ok() {
                    self.buscando = Some(parar);
                }
                return;
            }
        }
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.buscar_patron(&patron.unwrap_or_else(busqueda::Patron::nada)),
            Some(Vista::Word(v)) => v.buscar(&s),
            Some(Vista::Laminas(_)) => self.buscar_laminas(&s),
            _ => {}
        }
    }
    /// After a change, the results are brought up to date without moving the view.
    fn rebuscar_aqui(&mut self) {
        let Some(s) = self.busca.as_ref().map(|b| b.texto.clone()) else { return };
        self.pasar_opciones();
        let patron = self.patron_de(&s);
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => match v.hoja().filter(|h| h.num_celdas() <= 50_000) {
                Some(h) => {
                    v.hallazgos = patron.map(|p| v.libro.buscar_patron(&h, &p, &Default::default())).unwrap_or_default();
                    v.cual = v.cual.min(v.hallazgos.len().saturating_sub(1));
                }
                None => self.cerrar_busqueda(),
            },
            Some(Vista::Word(v)) => v.rebuscar(&s),
            Some(Vista::Laminas(_)) => self.rebuscar_laminas(&s),
            _ => {}
        }
    }
    fn cerrar_busqueda(&mut self) {
        (self.busca, self.reemplazo, self.foco) = (None, None, None);
        self.herr.lista = None;
        self.rebuscar();
        for p in &mut self.pestanas {
            match &mut p.vista {
                Vista::Hoja(v) => v.hallazgos.clear(),
                Vista::Word(v) => v.hallazgos.clear(),
                Vista::Laminas(v) => v.extra.hallazgos.clear(),
                _ => {}
            }
        }
    }
    fn siguiente(&mut self, d: i32) {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.siguiente(d),
            Some(Vista::Word(v)) => v.siguiente(d),
            Some(Vista::Laminas(_)) => self.siguiente_laminas(d),
            _ => {}
        }
    }
    fn zoom(&mut self, d: i32) {
        const PASOS: [f32; 14] = [0.25, 0.5, 0.67, 0.75, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3., 4.];
        let nuevo = |z: f32| match d {
            0 => 1.,
            d if d > 0 => PASOS.iter().copied().find(|p| *p > z + 0.01).unwrap_or(4.),
            _ => PASOS.iter().rev().copied().find(|p| *p < z - 0.01).unwrap_or(0.25),
        };
        let raton = self.raton;
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.poner_zoom(nuevo(v.zoom())),
            Some(Vista::Word(v)) => v.poner_zoom(nuevo(v.zoom)),
            Some(Vista::Laminas(v)) => v.poner_zoom_en(nuevo(v.zoom()), raton),
            _ => {}
        }
    }
    fn convertir(&mut self) {
        self.confirmar_celda(0, 0);
        if self.password_blocks_conversion() {
            return;
        }
        let Some(p) = self.pestanas.get_mut(self.actual).filter(|p| p.conversion.is_none()) else { return };
        p.nota = None;
        if libreoffice::programa().is_none() {
            p.nota = Some("LibreOffice no está instalado".into());
            return;
        }
        let Some(base) = libreoffice::cache() else { return };
        // With unsaved changes, a copy of what is shown is converted.
        let ruta = if p.cambiado() || p.ruta.as_os_str().is_empty() {
            match p.copia_temporal() {
                Ok(r) => r,
                Err(e) => {
                    p.nota = Some(trf!("Ver con LibreOffice: {}", e));
                    return;
                }
            }
        } else {
            p.ruta.clone()
        };
        let c = Arc::new(AtomicBool::new(false));
        (p.conversion, p.pdf) = (Some(c.clone()), false);
        let (id, em) = (p.id, self.emisor.clone());
        std::thread::spawn(move || em(Evento::Convertido(id, libreoffice::convertir(&ruta, &base, &c))));
    }

    fn hacer(&mut self, a: Accion) -> Option<Orden2> {
        if !matches!(a, Accion::FiltroMarca(_) | Accion::FiltroOrdenar(_) | Accion::FiltroAceptar) {
            self.filtro = None;
        }
        match a {
            Accion::Folio(m) => return self.hacer_folio(m),
            Accion::Dialogo(d) => self.tocar_dialogo(d),
            Accion::Filtro => self.alternar_filtro(),
            Accion::Correspondencia(o) => return self.orden_combinar(o),
            Accion::AbrirZona(pie) => self.abrir_zona(pie),
            Accion::ZonaNumero => self.marcar_numero(),
            Accion::Impresion(p) => return self.pulsar_impresion(p),
            Accion::Zona(si) => self.cerrar_zona(si),
            Accion::Ecuacion => {
                self.abrir_ecuacion(false);
            }
            Accion::CerrarEcuacion(si) => self.cerrar_ecuacion(si),
            Accion::TrozoEcuacion(i) => self.trozo_ecuacion(i),
            Accion::MenuFiltro(c) => {
                if self.confirmar_celda(0, 0) {
                    self.abrir_filtro(c)
                }
            }
            Accion::FiltroMarca(i) => self.marcar_filtro(i),
            Accion::FiltroOrdenar(d) => self.ordenar_filtro(d),
            Accion::FiltroAceptar => self.aceptar_filtro(),
            Accion::FiltroCerrar => {}
            Accion::Datos(d) => return self.hacer_datos(d),
            Accion::Herr(h) => return self.hacer_herr(h),
            Accion::Pestana(i) => self.elegir(i),
            Accion::Cerrar(i) => self.pedir_cerrar(i),
            Accion::CerrarActual => self.pedir_cerrar(self.actual),
            Accion::Abrir => return Some(Orden2::Dialogo),
            Accion::Buscar => {
                if matches!(self.vista(), Some(Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_))) && self.confirmar_celda(0, 0) {
                    self.busca.get_or_insert_default().todo();
                    self.foco = Some(Cual::Busca);
                }
            }
            Accion::Libreoffice => self.convertir(),
            Accion::Cancelar => {
                if let Some(c) = self.pestanas.get(self.actual).and_then(|p| p.conversion.as_ref()) {
                    c.store(true, Relaxed);
                }
            }
            Accion::Tema => {
                self.oscuro = !self.oscuro;
                crate::guardar_tema(self.oscuro);
            }
            Accion::Hoja(i) => {
                if !self.señalando() && !self.confirmar_celda(0, 0) {
                    return None;
                }
                if let Some(Vista::Hoja(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    v.ir_a_hoja(i);
                }
                self.marcar();
                self.rebuscar();
            }
            Accion::RuedaHojas(d) => self.primera_hoja = (self.primera_hoja as i32 + d).max(0) as usize,
            Accion::Zoom(d) => self.zoom(d),
            Accion::Ajustar => {
                if let Some(Vista::Word(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    v.ajustar_ancho();
                }
            }
            Accion::Avisos => self.ver_avisos = !self.ver_avisos,
            Accion::Siguiente(d) => self.siguiente(d),
            Accion::CerrarBusqueda => self.cerrar_busqueda(),
            Accion::Barra(_) | Accion::Campo(_) => {}
            Accion::Orto(o) => return self.orden_orto(o),
            Accion::Comun(o) => return self.hacer_comun(o),
            Accion::Password(o) => return self.password_action(o),
            Accion::Maq(m) => return self.orden_maq(m),
            Accion::Ayuda(a) => return self.orden_ayuda(a),
            Accion::Completar(i) => {
                if let Some(f) = self.sugeridas().get(i as usize).cloned() {
                    self.completar(&f);
                }
            }
            Accion::Nuevo => self.nuevo_libro(),
            Accion::NuevoWord => self.nuevo_documento(),
            Accion::NuevoPropio | Accion::MenuRecientes(_) | Accion::Reciente(_) => return self.orden_suite(a),
            Accion::Guardar => return self.guardar(Tras::Nada),
            Accion::GuardarComo => {
                self.tras = Tras::Nada;
                return self.guardar_como();
            }
            Accion::GuardarY(t) => return self.guardar(t),
            Accion::NoGuardar(t) => return self.no_guardar(t),
            Accion::Sobrescribir => return self.sobrescribir(),
            Accion::Cancelado => self.tras = Tras::Nada,
            Accion::ExportarPdf => return self.pedir_pdf(),
            Accion::Imprimir => self.imprimir(),
            Accion::Presentar => return self.presentar(false),
            Accion::PresentarAqui => return self.presentar(true),
            Accion::Notas => match self.laminas() {
                Some(v) => v.sin_notas = !v.sin_notas,
                None => self.ver_notas = !self.ver_notas,
            },
            Accion::MenuArchivo
            | Accion::MenuEstilos
            | Accion::MenuFuentes
            | Accion::MenuTam
            | Accion::MenuColor(_)
            | Accion::MenuBordes
            | Accion::MenuGrafico
            | Accion::MenuFormato
            | Accion::MenuInterlinea
            | Accion::MenuInsertar
            | Accion::MenuPagina
            | Accion::MenuTabla => self.desplegar(a),
            Accion::CerrarMenu => self.menu = None,
            Accion::Reemplazo => {
                if self.reemplazo.take().is_none() {
                    self.reemplazo = Some(Campo::default());
                    self.foco = Some(Cual::Reemplazo);
                } else {
                    self.foco = Some(Cual::Busca);
                }
            }
            Accion::Reemplazar(todo) => self.reemplazar(todo),
            Accion::Pegar | Accion::PegarValores => {
                self.solo_valores = a == Accion::PegarValores;
                return Some(Orden2::Pegar);
            }
            Accion::Deshacer | Accion::Rehacer if matches!(self.vista(), Some(Vista::Hoja(_))) => {
                if self.editando() {
                    self.cancelar_celda();
                } else {
                    self.deshacer_hoja(a == Accion::Rehacer);
                }
            }
            Accion::Copiar | Accion::Cortar if matches!(self.vista(), Some(Vista::Hoja(_))) => return self.copiar_hoja(a == Accion::Cortar),
            Accion::Proyector(o) => return self.op_proyector(o),
            Accion::Todo if self.es_presentacion() => return self.orden_laminas(a),
            Accion::Todo => match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                Some(Vista::Hoja(v)) => v.todo(),
                Some(Vista::Word(v)) => v.todo(),
                _ => {}
            },
            _ => match self.vista() {
                Some(Vista::Hoja(_)) => return self.orden_hoja(a),
                Some(Vista::Word(_)) => return self.orden_word(a),
                Some(Vista::Laminas(_)) => return self.orden_laminas(a),
                _ => {}
            },
        }
        None
    }
    /// Field being typed in.
    fn campo(&mut self, c: Cual) -> Option<&mut Campo> {
        match c {
            Cual::Celda | Cual::Formula => self.pestanas.get_mut(self.actual)?.celda.as_mut().map(|c| &mut c.campo),
            Cual::Busca => self.busca.as_mut(),
            Cual::Reemplazo => self.reemplazo.as_mut(),
            Cual::Filtro => self.filtro.as_mut().map(|p| &mut p.campo),
            Cual::Zona => self.zona_papel.as_mut().map(|p| &mut p.campo),
            Cual::Combinar => self.combinar.as_mut().map(|p| &mut p.filtro),
            Cual::Impresion(k) => self.campo_imprimir(k),
            Cual::Ecuacion => self.ecuacion.as_mut().map(|p| &mut p.campo),
            Cual::Datos(i) => self.campo_datos(i),
            Cual::NombreHoja => self.nombre_hoja.as_mut().map(|n| &mut n.1),
            Cual::Comun => self.campo_comun(),
            Cual::Folio(i) => self.campo_folio(i),
            Cual::Notas => self.laminas()?.notas_campo.as_mut(),
            Cual::Dialogo(i) => self.dialogo.as_mut().map(|d| d.campos.entry(i).or_default()),
            Cual::Caja => self.datos.caja.as_mut(),
        }
    }
    /// Puts a field's cursor where the mouse is.
    fn apuntar(&mut self, cual: Cual, x: f32, y: f32, ampliar: bool) {
        let Some(e) = self.escritos.iter().find(|e| e.0 == cual).map(|e| e.1.clone()) else { return };
        let Some(c) = self.campo(cual).map(|c| c.clone()) else { return };
        let i = self.byte_en(&c, &e, x, y);
        if let Some(c) = self.campo(cual) {
            c.poner(i, ampliar);
        }
    }
    fn zona(&self, x: f32, y: f32) -> Option<Accion> {
        self.zonas.iter().rev().find(|z| dentro(z.0, x, y)).map(|z| z.1)
    }

    /// Returns whether a redraw is needed and which cursor applies.
    pub fn mover(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        if self.pase.is_some() {
            return self.mover_pase_ventana(x, y);
        }
        let antes = self.zona(self.raton.0, self.raton.1);
        self.raton = (x, y);
        let ahora = self.zona(x, y);
        match self.arrastre {
            Arrastre::Maq => {
                self.arrastrar_maq(x, y);
                return (true, self.cursor_maq());
            }
            Arrastre::Seleccion => {
                match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    Some(Vista::Hoja(v)) => v.arrastrar(x, y),
                    Some(Vista::Word(v)) => v.arrastrar(x, y),
                    _ => {}
                }
                return (true, if matches!(self.vista(), Some(Vista::Word(_))) { Cursor::Texto } else { Cursor::Celda });
            }
            Arrastre::Barra { vertical, agarre } => {
                self.mover_barra(vertical, agarre);
                return (true, Cursor::Flecha);
            }
            Arrastre::Campo(c) => {
                self.apuntar(c, x, y, true);
                return (true, Cursor::Texto);
            }
            Arrastre::Punta => {
                self.arrastrar_punta(x, y);
                return (true, Cursor::Celda);
            }
            Arrastre::Relleno(de) => {
                let r = self.destino_relleno(de, x, y);
                if let Some(v) = self.vista_hoja() {
                    v.relleno = r;
                }
                return (true, Cursor::Cruz);
            }
            Arrastre::Objeto { i, tam } => {
                let d = (x - self.pulsado.0, y - self.pulsado.1);
                if let Some(v) = self.vista_hoja() {
                    v.fantasma = v.arrastrar_objeto(i, tam, d).map(|c| c.0);
                }
                return (true, if tam { Cursor::Cruz } else { Cursor::Mano });
            }
            Arrastre::Borde { filas, .. } => return (true, if filas { Cursor::Alto } else { Cursor::Ancho }),
            Arrastre::Proyector => return self.arrastrar_laminas(x, y),
            Arrastre::No => {}
        }
        let c = if matches!(ahora, Some(Accion::Campo(_))) {
            Cursor::Texto
        } else if ahora.is_some() || !dentro(self.contenido, x, y) {
            Cursor::Flecha
        } else {
            match self.vista() {
                Some(Vista::Hoja(v)) => {
                    if let Some((filas, _)) = v.borde_en(x, y) {
                        if filas { Cursor::Alto } else { Cursor::Ancho }
                    } else if let Some((_, tam)) = v.objeto_en(x, y) {
                        if tam { Cursor::Cruz } else { Cursor::Flecha }
                    } else if v.en_tirador(x, y) {
                        Cursor::Cruz
                    } else if v.enlace_en(x, y).is_some() {
                        Cursor::Mano
                    } else {
                        Cursor::Celda
                    }
                }
                Some(Vista::Word(v)) if v.borde_columna(x, y).is_some() => Cursor::Ancho,
                Some(Vista::Word(v)) if v.enlace_en(x, y).is_some() => Cursor::Mano,
                Some(Vista::Word(v)) if v.sobre_texto(x, y) => Cursor::Texto,
                Some(Vista::Laminas(v)) => v.cursor(x, y),
                _ => Cursor::Flecha,
            }
        };
        let destino = (c == Cursor::Mano).then(|| self.enlace_en(x, y)).flatten().map(|d| {
            // Without control characters or direction marks, which can disguise it.
            d.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}')).take(500).collect::<String>()
        });
        let nota = match self.vista() {
            _ if ahora.is_some() || !dentro(self.contenido, x, y) => None,
            Some(Vista::Hoja(v)) => v.comentario_en(x, y),
            Some(Vista::Word(v)) => v.comentario_en(x, y),
            _ => None,
        };
        let cambia = destino != self.destino || nota != self.comentario.as_ref().map(|c| c.0.clone());
        self.destino = destino;
        // It stays where it appeared as long as it is the same one.
        if nota != self.comentario.as_ref().map(|c| c.0.clone()) {
            self.comentario = nota.map(|n| (n, x, y));
        }
        (antes != ahora || cambia, c)
    }
    fn enlace_en(&self, x: f32, y: f32) -> Option<String> {
        match self.vista()? {
            Vista::Hoja(v) => v.enlace_en(x, y),
            Vista::Word(v) => v.enlace_en(x, y),
            _ => None,
        }
    }
    fn mover_barra(&mut self, vertical: bool, agarre: f32) {
        let (Some((c, _, g)), Some((_, v, t))) = (self.tirador(vertical), self.barra(vertical)) else { return };
        let (p, ini, largo) = if vertical { (self.raton.1, c[1], c[3]) } else { (self.raton.0, c[0], c[2]) };
        let k = ((p - agarre - ini) / (largo - g).max(1.)).clamp(0., 1.) as f64;
        self.ir(vertical, k * (t - v));
    }
    fn ir(&mut self, vertical: bool, p: f64) {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.ir(vertical, p),
            Some(Vista::Word(v)) => v.ir(vertical, p),
            _ => {}
        }
    }
    pub fn pulsar(&mut self, x: f32, y: f32, m: Mods, veces: u32) -> Option<Orden2> {
        if self.pase.is_some() {
            return self.pulsar_pase_ventana(x, y);
        }
        self.raton = (x, y);
        self.pulsado = (x, y);
        self.pulsado_ctrl = m.ctrl;
        let a = self.zona(x, y);
        if a.is_none() && self.pregunta.is_some() {
            return None;
        }
        if self.ver_avisos && a != Some(Accion::Avisos) {
            self.ver_avisos = false;
        }
        if let Some(Accion::Barra(vertical)) = a {
            if let Some((c, p, g)) = self.tirador(vertical) {
                let q = if vertical { y - c[1] } else { x - c[0] };
                let agarre = if q >= p && q <= p + g { q - p } else { g / 2. };
                self.arrastre = Arrastre::Barra { vertical, agarre };
                self.mover_barra(vertical, agarre);
            }
            return None;
        }
        if let Some(Accion::Campo(c)) = a {
            if c == Cual::Formula && !self.editando() && !self.empezar_celda(None) {
                return None;
            }
            if matches!(c, Cual::Celda | Cual::Formula) {
                self.escribir_en_barra(c == Cual::Formula);
            }
            if matches!(c, Cual::Busca | Cual::Reemplazo | Cual::Combinar) {
                self.confirmar_celda(0, 0);
                self.foco = Some(c);
            }
            if let Cual::Impresion(k) = c {
                self.enfocar_imprimir(k);
            }
            self.enfocar_folio(c);
            if let (Cual::Dialogo(i), Some(d)) = (c, &mut self.dialogo) {
                d.foco = i;
            }
            self.apuntar(c, x, y, m.mayus);
            if veces >= 2 {
                if let Some(c) = self.campo(c) {
                    c.todo();
                }
            }
            self.arrastre = Arrastre::Campo(c);
            return None;
        }
        if let Some((i, _)) = self.nombre_hoja {
            if a != Some(Accion::RenombrarHoja(i)) {
                self.confirmar_nombre();
            }
        }
        if let Some(a) = a {
            self.menu = None;
            if self.pregunta.is_some() {
                return self.responder(a);
            }
            if veces == 2 {
                if let Accion::Hoja(i) = a {
                    return self.hacer(Accion::RenombrarHoja(i));
                }
            }
            return self.hacer(a);
        }
        if dentro(self.contenido, x, y) {
            self.foco = None;
            if self.es_presentacion() {
                return self.pulsar_laminas(x, y, m, veces);
            }
            if matches!(self.vista(), Some(Vista::Hoja(_))) {
                if self.pulsar_editando(x, y) {
                    self.arrastre = Arrastre::Punta;
                    return None;
                }
                if !self.confirmar_celda(0, 0) {
                    return None;
                }
                if let Some(a) = self.agarrar(x, y, veces) {
                    self.arrastre = a;
                    return None;
                }
                let celda = self.vista_hoja().and_then(|v| v.donde(x, y)).is_some_and(|d| d.0.is_some() && d.1.is_some());
                if veces == 2 && celda && !m.mayus {
                    self.empezar_celda(None);
                    return None;
                }
            }
            if self.pulsar_maq(x, y, veces) {
                return None;
            }
            match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                Some(Vista::Hoja(v)) => v.pulsar(x, y, m.mayus),
                Some(Vista::Word(v)) => v.pulsar(x, y, m.mayus, veces),
                _ => return None,
            }
            if matches!(self.vista(), Some(Vista::Word(_))) {
                let _ = self.preparar_word();
                self.folio.ctrl = m.ctrl;
                if veces == 2 {
                    if self.abrir_ecuacion(true) {
                        return None;
                    }
                    self.doble_clic_folio(x, y);
                }
            }
            self.arrastre = Arrastre::Seleccion;
        }
        None
    }
    pub fn soltar(&mut self, x: f32, y: f32) -> Option<Orden2> {
        if self.soltar_datos(x, y) {
            return None;
        }
        let a = std::mem::replace(&mut self.arrastre, Arrastre::No);
        match a {
            Arrastre::Proyector => return self.soltar_laminas(x, y),
            Arrastre::Borde { filas, i } => self.soltar_borde(filas, i, x, y),
            Arrastre::Maq => self.soltar_maq(x, y),
            Arrastre::Objeto { i, tam } => {
                let d = (x - self.pulsado.0, y - self.pulsado.1);
                if let Some(v) = self.vista_hoja() {
                    v.fantasma = None;
                }
                if d.0.abs() >= 4. || d.1.abs() >= 4. {
                    self.mover_objeto(i, tam, d);
                }
            }
            Arrastre::Relleno(de) => {
                let r = self.destino_relleno(de, x, y);
                if let Some(v) = self.vista_hoja() {
                    v.relleno = None;
                }
                if let Some(r) = r {
                    self.rellenar(de, r);
                }
            }
            _ => {}
        }
        let quieto = (x - self.pulsado.0).abs() < 4. && (y - self.pulsado.1).abs() < 4.;
        if a != Arrastre::Seleccion || !quieto {
            return None;
        }
        let d = match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) if self.pulsado_ctrl => {
                let d = v.enlace_en(x, y)?;
                if d.starts_with('#') {
                    v.ir_a_referencia(&d);
                    return None;
                }
                d
            }
            Some(Vista::Word(v)) if !v.hay_seleccion() || v.editor().is_some() => v.enlace_en(x, y)?,
            _ => return None,
        };
        // In a document being edited, a click places the cursor: links open with Ctrl.
        if matches!(self.vista(), Some(Vista::Word(v)) if v.editor().is_some()) && !std::mem::take(&mut self.folio.ctrl) {
            return None;
        }
        if let Some(m) = d.strip_prefix('#').filter(|_| matches!(self.vista(), Some(Vista::Word(_)))) {
            self.ir_a_marcador(m);
            return None;
        }
        // Only web and mail: never files or programs.
        if ooxml::enlace_seguro(&d) {
            return Some(Orden2::Fuera(d));
        }
        self.pestanas[self.actual].nota = Some("Este enlace no se abre por seguridad".into());
        None
    }
    pub fn pulsar_medio(&mut self, x: f32, y: f32) {
        if let Some(Accion::Pestana(i) | Accion::Cerrar(i)) = self.zona(x, y) {
            self.pedir_cerrar(i);
        }
    }
    pub fn pulsar_derecho(&mut self, x: f32, y: f32) {
        if self.pase.is_some() {
            self.derecho_pase_ventana(x, y);
            return;
        }
        self.raton = (x, y);
        if self.pregunta.is_none() && self.dialogo.is_none() && self.menu_palabra_campo(x, y) {
            return;
        }
        if self.pregunta.is_some() || self.dialogo.is_some() || !self.confirmar_celda(0, 0) {
            return;
        }
        self.menu = None;
        self.nombre_hoja = None;
        match self.zona(x, y) {
            Some(Accion::Pestana(i) | Accion::Cerrar(i)) => {
                self.elegir(i);
                self.abrir_menu(x, y, vec![op("Guardar", "Ctrl+S", Accion::Guardar), op("Guardar como…", "Ctrl+Mayús+S", Accion::GuardarComo), op("Cerrar", "Ctrl+W", Accion::Cerrar(i))]);
            }
            Some(Accion::Hoja(i)) => {
                self.hacer(Accion::Hoja(i));
                let mut v = vec![op("Cambiar nombre…", "", Accion::RenombrarHoja(i)), op("Insertar hoja", "Mayús+F11", Accion::NuevaHoja)];
                self.opciones_hoja(i, &mut v);
                v.extend([raya(), op("Eliminar hoja", "", Accion::QuitarHoja(i))]);
                self.abrir_menu(x, y, v);
            }
            None if dentro(self.contenido, x, y) => {
                if !self.menu_objeto(x, y) && !self.menu_palabra(x, y) {
                    self.menu_contenido(x, y)
                }
            }
            _ => {}
        }
    }
    pub fn rueda(&mut self, dx: f64, dy: f64, m: Mods) {
        if self.pase.is_some() {
            self.rueda_pase_ventana(dy);
            return;
        }
        if self.imp.dialogo.is_some() {
            return self.rueda_imprimir(dy);
        }
        if self.pregunta.is_some() || self.menu.is_some() || self.zona_papel.is_some() || self.ecuacion.is_some() || self.folio.dialogo.is_some() || self.rueda_comun(dy) {
            return;
        }
        if self.datos.abierto() {
            return self.rueda_datos(dy);
        }
        if self.rueda_maq(dy) {
            return;
        }
        if let Some(p) = &mut self.filtro {
            p.rodar(dy);
            return;
        }
        if self.dialogo.is_some() {
            return self.rodar_dialogo(dy);
        }
        if self.rodar_combinar(dy) || self.rueda_herr(dy) {
            return;
        }
        if m.ctrl {
            if dy != 0. {
                self.zoom(if dy < 0. { 1 } else { -1 });
            }
            return;
        }
        let (dx, dy) = if m.mayus && dx == 0. { (dy, 0.) } else { (dx, dy) };
        if self.raton.1 < ALTO_PEST && self.pestanas.len() > 1 {
            return;
        }
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => v.desplazar(dx, dy),
            Some(Vista::Word(v)) => v.desplazar(dx, dy),
            Some(Vista::Laminas(_)) => self.rueda_laminas(dx, dy),
            _ => {}
        }
        let (x, y) = self.raton;
        self.mover(x, y);
    }
    pub fn pegar(&mut self, s: &str) {
        if self.pegar_especiales(s) {
            return;
        }
        let valores = std::mem::take(&mut self.solo_valores);
        let linea = || s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect::<String>();
        if self.menu.is_some() || self.pregunta.is_some() || self.pegar_imprimir(s) || self.pegar_dialogo_folio(s) || self.pegar_combinar(s) || self.pegar_maq(s) || self.pegar_caja(s) {
            return;
        }
        if let Some(c) = self.campo_comun() {
            c.insertar(&linea());
        } else if let Some(p) = &mut self.ecuacion {
            p.campo.insertar(&linea());
        } else if self.dialogo.is_some() {
            self.pegar_dialogo(s);
        } else if self.datos.abierto() {
            self.pegar_datos(&linea());
        } else if let Some(p) = &mut self.zona_papel {
            p.campo.insertar(&linea());
        } else if let Some(p) = &mut self.filtro {
            p.campo.insertar(&linea());
            p.desde = 0;
        } else if let Some((_, c)) = &mut self.nombre_hoja {
            c.insertar(&linea());
        } else if self.editando() {
            self.escribir_en_celda(&s.replace('\r', ""));
        } else if let Some(c) = self.foco.filter(|_| self.busca.is_some()) {
            if let Some(c) = self.campo(c) {
                c.insertar(&linea());
            }
            if c == Cual::Busca {
                self.rebuscar();
            }
        } else {
            match self.vista() {
                Some(Vista::Hoja(_)) => self.pegar_hoja(s, valores),
                Some(Vista::Word(_)) => self.pegar_word(s, valores),
                Some(Vista::Laminas(_)) => self.pegar_laminas(s),
                _ => {}
            }
        }
    }
    /// In a spreadsheet, the numeric keypad's comma is the decimal separator.
    pub fn coma_decimal(&self) -> bool {
        self.foco.is_none() && matches!(self.vista(), Some(Vista::Hoja(v)) if !v.libro.csv)
    }

    pub fn tecla(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        if self.pase.is_some() {
            return self.tecla_pase(k);
        }
        if let Some(p) = &self.pregunta {
            let a = match k {
                Tecla::Intro => p.botones.first().map(|b| b.1),
                Tecla::Esc => Some(Accion::Cancelado),
                _ => None,
            }?;
            return self.responder(a);
        }
        if let Some(r) = self.tecla_panel_herr(k, m, texto) {
            return r;
        }
        if self.menu.is_some() {
            let a = self.tecla_menu(k)?;
            return self.hacer(a);
        }
        if self.imp.dialogo.is_some() {
            return self.tecla_imprimir(k, m, texto);
        }
        if let Some(r) = self.tecla_comun(k, m, texto) {
            return r;
        }
        if self.dialogo.is_some() {
            return self.tecla_dialogo(k, m, texto);
        }
        if self.zona_papel.is_some() {
            return self.tecla_zona(k, m, texto);
        }
        if self.ecuacion.is_some() {
            return self.tecla_ecuacion(k, m, texto);
        }
        if self.folio.dialogo.is_some() {
            return self.tecla_dialogo_folio(k, m, texto);
        }
        if self.datos.abierto() {
            return self.tecla_datos(k, m, texto);
        }
        if self.atajo_datos(k, m) {
            return None;
        }
        if self.filtro.is_some() {
            return self.tecla_filtro(k, m, texto);
        }
        if let Some(r) = self.tecla_caja(k, m, texto) {
            return r;
        }
        if let Some((_, c)) = &mut self.nombre_hoja {
            match k {
                Tecla::Intro | Tecla::Tab => self.confirmar_nombre(),
                Tecla::Esc => self.nombre_hoja = None,
                Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
                _ => {
                    c.tecla(k, m, texto);
                }
            }
            return None;
        }
        // Ctrl+Z right after an AutoCorrect change in a text field undoes just that.
        if m.ctrl && !m.mayus && k == Tecla::Letra('z') && self.deshacer_auto_campo() {
            return None;
        }
        if let Some(r) = self.tecla_maq(k, m, texto) {
            return r;
        }
        // What always applies.
        if m.ctrl {
            let a = match k {
                Tecla::Letra('o') => Accion::Abrir,
                // Ctrl+N is bold: the new document goes with Shift.
                Tecla::Letra('n') if m.mayus => Accion::NuevoPropio,
                Tecla::Letra('s' | 'g') if m.mayus => Accion::GuardarComo,
                Tecla::Letra('s' | 'g') => Accion::Guardar,
                Tecla::Letra('p') => Accion::Imprimir,
                Tecla::Letra('q') => return self.salir(),
                Tecla::Letra('w') if self.pestanas.is_empty() => return Some(Orden2::Salir),
                Tecla::Letra('w') => Accion::CerrarActual,
                Tecla::Letra('l') if m.mayus && matches!(self.vista(), Some(Vista::Hoja(_))) => Accion::Filtro,
                Tecla::Letra('f') => Accion::Buscar,
                Tecla::Letra('h' | 'l') => {
                    self.hacer(Accion::Buscar);
                    if self.busca.is_some() && self.reemplazo.is_none() {
                        self.hacer(Accion::Reemplazo);
                        self.foco = Some(Cual::Busca);
                    }
                    return None;
                }
                Tecla::Letra('+' | '=') => Accion::Zoom(1),
                Tecla::Letra('-') => Accion::Zoom(-1),
                Tecla::Letra('0') => Accion::Zoom(0),
                Tecla::Tab if !self.pestanas.is_empty() => {
                    let n = self.pestanas.len();
                    Accion::Pestana((self.actual + if m.mayus { n - 1 } else { 1 }) % n)
                }
                _ => Accion::Barra(false),
            };
            if a != Accion::Barra(false) {
                return self.hacer(a);
            }
        }
        if self.foco == Some(Cual::Combinar) {
            return self.tecla_combinar(k, m, texto);
        }
        if self.editando() {
            return self.tecla_celda(k, m, texto);
        }
        if k == Tecla::F5 && self.es_presentacion() {
            return self.presentar(m.mayus);
        }
        if k == Tecla::F5 {
            self.recargar();
            return None;
        }
        if k == Tecla::F7 && self.orto_panel_cerrado() {
            return self.hacer(Accion::Orto(ortografia::Oo::Revisar));
        }
        if self.tecla_orto(k) {
            return None;
        }
        if let Some(r) = self.tecla_herr(k, m) {
            return r;
        }
        if self.busca.is_some() {
            match k {
                Tecla::Esc => {
                    self.cerrar_busqueda();
                    return None;
                }
                Tecla::F3 => {
                    self.siguiente(if m.mayus { -1 } else { 1 });
                    return None;
                }
                _ => {}
            }
        }
        if let Some(f) = self.foco.filter(|_| self.busca.is_some()) {
            match k {
                Tecla::Intro if f == Cual::Reemplazo => self.reemplazar(false),
                Tecla::Intro => self.siguiente(if m.mayus { -1 } else { 1 }),
                Tecla::Tab if self.reemplazo.is_some() => self.foco = Some(if f == Cual::Busca { Cual::Reemplazo } else { Cual::Busca }),
                Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
                Tecla::Letra('c' | 'x') if m.ctrl => {
                    let c = self.campo(f)?;
                    let s = c.elegido().to_string();
                    if s.is_empty() {
                        // With nothing selected, what was found is copied.
                        return if k == Tecla::Letra('c') { self.hacer(Accion::Copiar) } else { None };
                    }
                    if k == Tecla::Letra('x') {
                        c.insertar("");
                        self.rebuscar();
                    }
                    return Some(Orden2::Copiar(s));
                }
                Tecla::Arr | Tecla::Aba | Tecla::RePag | Tecla::AvPag => self.tecla_vista(k, m),
                _ => {
                    let c = self.campo(f)?;
                    let antes = c.texto.clone();
                    c.tecla(k, m, texto);
                    if c.texto != antes && f == Cual::Busca {
                        self.rebuscar();
                    }
                }
            }
            return None;
        }
        if k == Tecla::Esc {
            self.ver_avisos = false;
            if self.interno.take().is_some() {
                self.marcar();
            }
        }
        if let Some(a) = self.tecla_folio(k, m) {
            return self.hacer_folio(a);
        }
        if m.ctrl {
            let a = match k {
                Tecla::Letra('z') if m.mayus => Some(Accion::Rehacer),
                Tecla::Letra('z') => Some(Accion::Deshacer),
                Tecla::Letra('y') => Some(Accion::Rehacer),
                Tecla::Letra('c') => Some(Accion::Copiar),
                Tecla::Letra('x') => Some(Accion::Cortar),
                Tecla::Letra('v') if m.mayus => Some(Accion::PegarValores),
                Tecla::Letra('v') => Some(Accion::Pegar),
                Tecla::Letra('a') => Some(Accion::Todo),
                Tecla::Letra('n' | 'b') => Some(Accion::Negrita),
                Tecla::Letra('k' | 'i') => Some(Accion::Cursiva),
                Tecla::Letra('u') => Some(Accion::Subrayado),
                Tecla::Letra('5') => Some(Accion::Tachado),
                _ => None,
            };
            if let Some(a) = a {
                return self.hacer(a);
            }
        }
        let propia = match self.vista() {
            Some(Vista::Hoja(_)) => self.tecla_hoja(k, m, texto),
            Some(Vista::Word(_)) => self.tecla_word(k, m, texto),
            Some(Vista::Laminas(_)) => self.tecla_dibujo(k) || self.tecla_laminas(k, m, texto),
            _ => false,
        };
        if !propia {
            self.tecla_vista(k, m);
        }
        None
    }
    fn tecla_vista(&mut self, k: Tecla, m: Mods) {
        let mut otra_hoja = false;
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) if !v.libro.hojas.is_empty() => match k {
                Tecla::Izq => v.mover(0, -1, m.mayus, m.ctrl),
                Tecla::Der => v.mover(0, 1, m.mayus, m.ctrl),
                Tecla::Arr => v.mover(-1, 0, m.mayus, m.ctrl),
                Tecla::Aba => v.mover(1, 0, m.mayus, m.ctrl),
                Tecla::Intro => v.mover(if m.mayus { -1 } else { 1 }, 0, false, false),
                Tecla::Tab => v.mover(0, if m.mayus { -1 } else { 1 }, false, false),
                Tecla::RePag | Tecla::AvPag if m.ctrl => {
                    v.hoja_vecina(if k == Tecla::AvPag { 1 } else { -1 });
                    v.marcas.clear();
                    otra_hoja = true;
                }
                Tecla::RePag => v.pagina(-1, m.mayus),
                Tecla::AvPag => v.pagina(1, m.mayus),
                Tecla::Inicio => v.inicio(m.ctrl, m.mayus),
                Tecla::Fin if m.ctrl => v.fin(m.mayus),
                _ => {}
            },
            Some(Vista::Word(v)) => match k {
                Tecla::RePag | Tecla::AvPag if v.laminas.is_some() => {
                    let i = v.pagina_actual();
                    v.ir_a_pagina(if k == Tecla::AvPag { i + 1 } else { i.saturating_sub(1) });
                }
                Tecla::Arr => v.desplazar(0., -50.),
                Tecla::Aba => v.desplazar(0., 50.),
                Tecla::Izq => v.desplazar(-50., 0.),
                Tecla::Der => v.desplazar(50., 0.),
                Tecla::RePag => v.pantalla(-1.),
                Tecla::AvPag => v.pantalla(1.),
                Tecla::Letra(' ') => v.pantalla(if m.mayus { -1. } else { 1. }),
                Tecla::Inicio => v.ir_a_pagina(0),
                Tecla::Fin => v.ir(true, f64::MAX),
                _ => {}
            },
            _ => {}
        }
        if otra_hoja {
            self.rebuscar();
        }
    }
    /// Only for screenshots and tests.
    pub fn preparar(&mut self, hoja: Option<usize>, zoom: Option<f32>, baja: f64, buscar: Option<&str>) {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Hoja(v)) => {
                if let Some(h) = hoja {
                    v.ir_a_hoja(h);
                }
                if let Some(z) = zoom {
                    v.poner_zoom(z);
                }
                v.desplazar(0., baja);
            }
            Some(Vista::Word(v)) => {
                if let Some(z) = zoom {
                    v.poner_zoom(z);
                }
                if let Some(h) = hoja {
                    v.ir_a_pagina(h);
                }
                v.desplazar(0., baja);
            }
            _ => {}
        }
        if let Some(b) = buscar {
            self.busca = Some(Campo::nuevo(b));
            self.rebuscar();
        }
    }
}

#[cfg(test)]
mod pruebas_hoja;
#[cfg(test)]
mod pruebas_datos;
#[cfg(test)]
mod pruebas_calc;
#[cfg(test)]
mod pruebas_word;
#[cfg(test)]
mod pruebas_ecuacion;
#[cfg(test)]
mod pruebas_folio;
#[cfg(test)]
mod pruebas_odf;
#[cfg(test)]
mod pruebas_antiguos;
#[cfg(test)]
mod pruebas_idioma;
#[cfg(test)]
mod pruebas_regional;

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::Mutex;

    pub(super) struct Banco {
        pub app: App,
        rx: Receiver<Evento>,
        px: Vec<u32>,
    }
    impl Banco {
        pub fn nuevo() -> Banco {
            let (tx, rx) = channel();
            let tx = Mutex::new(tx);
            Banco { app: App::nueva(Arc::new(move |e| drop(tx.lock().unwrap().send(e))), false), rx, px: vec![0; 900 * 600] }
        }
        pub fn abrir(&mut self, nombre: &str, datos: &[u8]) {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("oficina-ui-{}-{}-{nombre}", std::process::id(), N.fetch_add(1, Relaxed)));
            std::fs::write(&p, datos).unwrap();
            self.app.abrir(p.clone());
            self.esperar();
            std::fs::remove_file(p).unwrap();
        }
        pub fn esperar(&mut self) {
            while self.app.leyendo() {
                let e = self.rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
                self.app.evento(e);
            }
            self.pintar();
        }
        pub fn esperar_evento(&mut self) {
            let e = self.rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
            self.app.evento(e);
        }
        pub fn pintar(&mut self) {
            self.app.pintar(&mut self.px, 900, 600, 1.);
        }
        pub fn clic(&mut self, x: f32, y: f32) -> Option<Orden2> {
            self.pintar();
            self.app.mover(x, y);
            let a = self.app.pulsar(x, y, Mods::default(), 1);
            let b = self.app.soltar(x, y);
            self.pintar();
            a.or(b)
        }
        pub fn accion(&mut self, a: Accion) -> Option<Orden2> {
            self.pintar();
            let c = self.app.zonas.iter().find(|z| z.1 == a).unwrap_or_else(|| panic!("{a:?} no está en pantalla")).0;
            self.clic(c[0] + c[2] / 2., c[1] + c[3] / 2.)
        }
        pub fn tecla(&mut self, k: Tecla, ctrl: bool) -> Option<Orden2> {
            let t = if let Tecla::Letra(c) = k { c.to_string() } else { String::new() };
            let r = self.app.tecla(k, Mods { ctrl, ..Default::default() }, Some(&t));
            self.pintar();
            r
        }
    }
    const CTRL_C: (Tecla, bool) = (Tecla::Letra('c'), true);

    #[test]
    fn hoja_teclado_busqueda_y_copia() {
        let mut b = Banco::nuevo();
        b.abrir("a.csv", "nombre;total\nuno;1,5\ndos;2\n\"con \"\"tab\"\"\";3\n".as_bytes());
        b.tecla(Tecla::Letra('a'), true);
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("nombre\ttotal\nuno\t1,5\ndos\t2\n\"con \"\"tab\"\"\"\t3\n".into())));
        b.tecla(Tecla::Inicio, true);
        b.tecla(Tecla::Aba, true);
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("con \"tab\"".into())));
        b.tecla(Tecla::Letra('f'), true);
        for c in "DOS".chars() {
            b.tecla(Tecla::Letra(c), false);
        }
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("dos".into())));
        b.tecla(Tecla::Esc, false);
        // Whole column from its header.
        let Some(Vista::Hoja(v)) = b.app.vista() else { panic!() };
        let x = v.seleccion().map(|_| 34.5 + 64. + 20.).unwrap();
        b.clic(x, ALTO_PEST + ALTO_BARRA + barra::ALTO_FORMATO + ALTO_FORMULA + 8.);
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("total\n1,5\n2\n3\n".into())));
    }
    #[test]
    fn pestanas_y_errores() {
        let mut b = Banco::nuevo();
        assert_eq!(b.accion(Accion::Abrir), Some(Orden2::Dialogo));
        b.abrir("a.docx", b"PK\x03\x04roto");
        assert!(matches!(b.app.vista(), Some(Vista::Error(_))));
        b.abrir("b.csv", b"a;b\n");
        b.abrir("c.odp", b"x");
        assert!(matches!(b.app.vista(), Some(Vista::Ajena(_))));
        b.abrir("d.zzz", b"x");
        b.app.abrir("/no/existe.xlsx".into());
        b.esperar();
        let Some(Vista::Error(e)) = b.app.vista() else { panic!() };
        assert!(e.contains("no existe"));
        assert_eq!(b.app.pestanas.len(), 5);
        b.accion(Accion::Pestana(1));
        assert!(matches!(b.app.vista(), Some(Vista::Hoja(_))));
        b.accion(Accion::Cerrar(0));
        assert!(matches!(b.app.vista(), Some(Vista::Hoja(_))), "sigue en la misma pestaña");
        for _ in 0..4 {
            assert_eq!(b.tecla(Tecla::Letra('w'), true), None);
        }
        assert_eq!(b.tecla(Tecla::Letra('w'), true), Some(Orden2::Salir));
    }
    #[test]
    fn enlaces_solo_web_y_correo() {
        let mut f = Fuentes::default();
        let cara = f.buscar("Carlito", false, false);
        for (d, va) in [("https://example.com/a", true), ("mailto:a@b.c", true), ("file:///etc/passwd", false), ("javascript:alert(1)", false), ("../otro.docx", false), ("HTTP://x", true)] {
            let mut b = Banco::nuevo();
            b.abrir("a.csv", b"x");
            let texto = maquetacion::TextoPag { x: 0., y: 0., w: 300., h: 300., tam: 10., forma: f.formar(&cara, "x"), tras: maquetacion::Tras::Parrafo, sale: Default::default() };
            let p = Pagina { ancho: 300., alto: 300., textos: vec![texto], enlaces: vec![maquetacion::EnlacePag { caja: [0., 0., 300., 300.], destino: d.into() }], ..Default::default() };
            b.app.pestanas[0].vista = Vista::Word(Box::new(VistaWord::nueva(vec![p])));
            b.pintar();
            b.app.mover(440., 200.);
            assert_eq!(b.app.destino.as_deref(), Some(d));
            let r = b.clic(440., 200.);
            assert_eq!(r, va.then(|| Orden2::Fuera(d.into())), "{d}");
            assert_eq!(b.app.pestanas[0].nota.is_some(), !va);
        }
    }
    #[test]
    fn recarga_y_busqueda_en_otro_hilo() {
        let mut b = Banco::nuevo();
        let p = std::env::temp_dir().join(format!("oficina-ui-recarga-{}.csv", std::process::id()));
        std::fs::write(&p, "viejo\n").unwrap();
        b.app.abrir(p.clone());
        b.esperar();
        b.app.comprobar();
        assert!(!b.app.leyendo(), "sin cambios no se relee");
        std::fs::write(&p, format!("nuevo\n{}aguja\n", "x\n".repeat(60_000))).unwrap();
        b.app.abrir(p.clone());
        assert!(b.app.leyendo() && b.app.pestanas.len() == 1);
        b.esperar();
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("nuevo".into())));
        b.tecla(Tecla::Letra('f'), true);
        for c in "aguja".chars() {
            b.tecla(Tecla::Letra(c), false);
        }
        assert!(b.app.buscando.is_some());
        b.esperar();
        assert_eq!(b.tecla(CTRL_C.0, true), Some(Orden2::Copiar("aguja".into())));
        // If it can no longer be read, what was there is kept.
        std::fs::remove_file(&p).unwrap();
        b.tecla(Tecla::F5, false);
        b.esperar();
        assert!(matches!(b.app.vista(), Some(Vista::Hoja(_))) && b.app.pestanas[0].nota.is_some());
    }
    #[test]
    fn barra_y_tamanos_minimos() {
        let mut b = Banco::nuevo();
        b.abrir("a.csv", "x\n".repeat(5000).as_bytes());
        let c = b.app.zonas.iter().find(|z| z.1 == Accion::Barra(true)).unwrap().0;
        b.app.pulsar(c[0] + 5., c[1] + 2., Mods::default(), 1);
        b.app.mover(c[0] + 5., 9999.);
        let (p, v, t) = b.app.barra(true).unwrap();
        assert!((p + v - t).abs() < 1.);
        b.app.soltar(0., 0.);
        for (w, h) in [(1, 1), (40, 900), (900, 40), (200, 200)] {
            let mut px = vec![0; w * h];
            b.app.ver_avisos = true;
            b.app.busca = Some(Campo::nuevo("x"));
            b.app.pintar(&mut px, w, h, 2.);
        }
    }
}
