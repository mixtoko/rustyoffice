//! Los componentes de la suite: nombres, identificadores, iconos y tipos de archivo.
//! Todo lo que los distingue vive en `FICHAS`: renombrar uno es cambiar su línea.
use crate::interfaz::{clase, Clase};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Componente {
    /// El lanzador. Dentro de la app (capturas, PDF, pruebas) abre de todo.
    #[default]
    Oficina,
    Folio,
    Abaco,
    Proyector,
    /// RustyDraw: drawings, on the presentation editor.
    Trazo,
}

pub struct Ficha {
    /// Nombre del enlace, app_id de Wayland, WM_CLASS, icono, `.desktop` y socket.
    pub id: &'static str,
    /// El que tuvo antes, para entender las órdenes y los `.desktop` viejos.
    pub antes: &'static str,
    pub nombre: &'static str,
    pub generico: &'static str,
    /// Lo que abre, para el filtro del diálogo de abrir.
    pub tipos: &'static str,
    pub comentario: &'static str,
    /// Para el botón del lanzador y el menú de archivo.
    pub nuevo: &'static str,
    /// Ya sabe crear un documento en blanco.
    pub crea: bool,
    /// Color principal del icono.
    pub color: u32,
    pub categorias: &'static str,
    pub palabras: &'static str,
    /// Las propias, para repartir lo que no se reconoce por el contenido.
    pub extensiones: &'static [&'static str],
    pub mime: &'static [&'static str],
}

const FICHAS: [Ficha; 5] = [
    Ficha {
        id: "rustyoffice",
        antes: "oficina",
        nombre: "RustyOffice",
        generico: "Documentos, hojas de cálculo y presentaciones",
        tipos: "Documentos",
        comentario: "Crear documentos y abrir los recientes",
        nuevo: "",
        crea: false,
        color: 0x1A6FD4,
        categorias: "Office;",
        palabras: "documento;hoja;presentación;recientes;",
        extensiones: &[],
        mime: &[],
    },
    Ficha {
        id: "rustywriter",
        antes: "folio",
        nombre: "RustyWriter",
        generico: "Procesador de textos",
        tipos: "Textos",
        comentario: "Escribir y editar documentos de texto",
        nuevo: "Nuevo texto",
        crea: true,
        color: 0x1A6FD4,
        categorias: "Office;WordProcessor;",
        palabras: "word;docx;odt;rtf;texto;documento;carta;",
        extensiones: &["docx", "docm", "dotx", "dotm", "odt", "ott", "fodt", "doc", "dot", "rtf"],
        mime: &[
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.template",
            "application/vnd.ms-word.document.macroEnabled.12",
            "application/vnd.ms-word.template.macroEnabled.12",
            "application/vnd.oasis.opendocument.text",
            "application/vnd.oasis.opendocument.text-template",
            "application/msword",
            "application/rtf",
            "text/rtf",
        ],
    },
    Ficha {
        id: "rustycalc",
        antes: "abaco",
        nombre: "RustyCalc",
        generico: "Hoja de cálculo",
        tipos: "Hojas de cálculo",
        comentario: "Hacer cuentas, tablas y gráficos",
        nuevo: "Nueva hoja",
        crea: true,
        color: 0x1F9D63,
        categorias: "Office;Spreadsheet;",
        palabras: "excel;xlsx;ods;csv;hoja;cálculo;tabla;",
        extensiones: &["xlsx", "xlsm", "xltx", "xltm", "ods", "ots", "fods", "csv", "tsv", "xls", "xlt", "xlsb"],
        mime: &[
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.template",
            "application/vnd.ms-excel.sheet.macroEnabled.12",
            "application/vnd.ms-excel.template.macroEnabled.12",
            "application/vnd.oasis.opendocument.spreadsheet",
            "application/vnd.oasis.opendocument.spreadsheet-template",
            "text/csv",
            "text/tab-separated-values",
            "application/vnd.ms-excel",
        ],
    },
    Ficha {
        id: "rustyimpress",
        antes: "proyector",
        nombre: "RustyImpress",
        generico: "Presentaciones",
        tipos: "Presentaciones",
        comentario: "Crear, editar y presentar diapositivas",
        nuevo: "Nueva presentación",
        crea: true,
        color: 0xD9622B,
        categorias: "Office;Presentation;",
        palabras: "powerpoint;pptx;odp;presentación;diapositivas;",
        extensiones: &["pptx", "pptm", "ppsx", "ppsm", "potx", "potm", "odp", "otp", "fodp", "ppt", "pps", "pot"],
        mime: &[
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
            "application/vnd.openxmlformats-officedocument.presentationml.template",
            "application/vnd.ms-powerpoint.presentation.macroEnabled.12",
            "application/vnd.ms-powerpoint.slideshow.macroEnabled.12",
            "application/vnd.oasis.opendocument.presentation",
            "application/vnd.oasis.opendocument.presentation-template",
            "application/vnd.ms-powerpoint",
        ],
    },
    Ficha {
        id: "rustydraw",
        antes: "trazo",
        nombre: "RustyDraw",
        generico: "Dibujo",
        tipos: "Dibujos",
        comentario: "Hacer dibujos, esquemas y diagramas",
        nuevo: "Nuevo dibujo",
        crea: true,
        color: 0x8A4FC7,
        categorias: "Office;Graphics;VectorGraphics;",
        palabras: "draw;odg;dibujo;diagrama;esquema;flecha;",
        extensiones: &["odg", "otg", "fodg"],
        mime: &["application/vnd.oasis.opendocument.graphics", "application/vnd.oasis.opendocument.graphics-template"],
    },
];

pub const TODOS: [Componente; 5] = [Componente::Oficina, Componente::Folio, Componente::Abaco, Componente::Proyector, Componente::Trazo];
/// Los que abren documentos.
pub const EDITORES: [Componente; 4] = [Componente::Folio, Componente::Abaco, Componente::Proyector, Componente::Trazo];

impl Componente {
    pub fn ficha(self) -> &'static Ficha {
        &FICHAS[self as usize]
    }
    pub fn id(self) -> &'static str {
        self.ficha().id
    }
    pub fn nombre(self) -> &'static str {
        self.ficha().nombre
    }
    /// Por su identificador o su nombre visible, sin importar mayúsculas.
    pub fn de_id(s: &str) -> Option<Componente> {
        let s = s.trim().to_lowercase();
        TODOS.into_iter().find(|c| c.id() == s || c.nombre().to_lowercase() == s || c.ficha().antes == s)
    }
    /// Por el nombre con que se ha llamado al programa (`rustywriter`, `/ruta/rustycalc`…).
    pub fn de_programa(argv0: &str) -> Componente {
        let n = Path::new(argv0).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Componente::de_id(&n).unwrap_or_default()
    }
    /// A quién le toca el archivo. `None` si no se sabe.
    pub fn de_ruta(p: &Path) -> Option<Componente> {
        // Primero el contenido: hay .xls y .doc que por dentro son modernos.
        match clase(p) {
            Clase::Hoja | Clase::Csv => return Some(Componente::Abaco),
            Clase::Word => return Some(Componente::Folio),
            // ODG is read with the presentation engine, but it is a drawing.
            Clase::Diapositivas if crate::formatos::odf(p) == Some(odf::Tipo::Dibujo) => return Some(Componente::Trazo),
            Clase::Diapositivas => return Some(Componente::Proyector),
            _ => {}
        }
        Componente::de_extension(p)
    }
    /// Solo por la extensión, sin leer el archivo: para listas que se dibujan.
    pub fn de_extension(p: &Path) -> Option<Componente> {
        let ext = p.extension()?.to_string_lossy().to_lowercase();
        EDITORES.into_iter().find(|c| c.ficha().extensiones.contains(&ext.as_str()))
    }
}

/// Carpeta de la suite dentro de `base` (`~/.config`, `~/.local/state`, `~/.cache`).
/// La primera vez se renombra la del nombre anterior: no se pierden ni el tema ni los recientes.
pub fn carpeta(base: &Path) -> PathBuf {
    let f = Componente::Oficina.ficha();
    let nueva = base.join(f.id);
    if std::fs::symlink_metadata(&nueva).is_err() {
        let vieja = base.join(f.antes);
        if vieja.is_dir() {
            // Si otra ventana se adelanta, falla sin más: la carpeta ya estará en su sitio.
            let _ = std::fs::rename(&vieja, &nueva);
        }
    }
    nueva
}

/// Extensiones de todos los componentes.
pub fn todas_las_extensiones() -> Vec<&'static str> {
    EDITORES.iter().flat_map(|c| c.ficha().extensiones.iter().copied()).collect()
}

/// Entrecomilla una ruta para `Exec=`, como pide la especificación de los `.desktop`.
fn comillas(s: &str) -> String {
    let mut r = String::from("\"");
    for c in s.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            r.push('\\');
        }
        r.push(c);
    }
    r.push('"');
    // En un `.desktop` la barra invertida también se escapa al leer el valor.
    r.replace('\\', "\\\\")
}

/// Texto del `.desktop` del componente, que se ejecuta con `programa`.
pub fn escritorio(c: Componente, programa: &str) -> String {
    let f = c.ficha();
    let mut exe = comillas(programa);
    // Si no se puede llamar por su nombre (otro programa ocupa el enlace), se pide.
    if Componente::de_programa(programa) != c {
        exe += &format!(" --componente {}", f.id);
    }
    let mut s = format!(
        "[Desktop Entry]\nType=Application\nName={}\nGenericName={}\nComment={}\nExec={exe} %F\nIcon={}\nTerminal=false\nCategories={}\nKeywords={}\nStartupWMClass={}\nStartupNotify=true\n",
        f.nombre, f.generico, f.comentario, f.id, f.categorias, f.palabras, f.id
    );
    if !f.mime.is_empty() {
        s += &format!("MimeType={};\n", f.mime.join(";"));
    }
    // Clic derecho en el icono: nuevo documento.
    let nuevos: Vec<Componente> = if c == Componente::Oficina { EDITORES.into_iter().filter(|c| c.ficha().crea).collect() } else if f.crea { vec![c] } else { vec![] };
    if !nuevos.is_empty() {
        s += &format!("Actions={};\n", nuevos.iter().map(|c| format!("nuevo-{}", c.id())).collect::<Vec<_>>().join(";"));
    }
    for n in nuevos {
        let exe = if n == c { exe.clone() } else { format!("{} --componente {}", comillas(programa), n.id()) };
        s += &format!("\n[Desktop Action nuevo-{}]\nName={}\nExec={exe} --nuevo\n", n.id(), n.ficha().nuevo);
    }
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn por_nombre_del_programa() {
        assert_eq!(Componente::de_programa("/home/x/.local/bin/rustywriter"), Componente::Folio);
        assert_eq!(Componente::de_programa("rustycalc"), Componente::Abaco);
        assert_eq!(Componente::de_programa("rustyimpress"), Componente::Proyector);
        assert_eq!(Componente::de_programa("/usr/bin/rustydraw"), Componente::Trazo);
        assert_eq!(Componente::de_id("RustyDraw"), Some(Componente::Trazo));
        assert_eq!(Componente::de_programa("rustyoffice"), Componente::Oficina);
        assert_eq!(Componente::de_programa("target/release/app"), Componente::Oficina);
        assert_eq!(Componente::de_id("RustyCalc"), Some(Componente::Abaco));
        // Los nombres viejos se siguen entendiendo.
        assert_eq!(Componente::de_id("abaco"), Some(Componente::Abaco));
        assert_eq!(Componente::de_programa("/x/folio"), Componente::Folio);
        assert_eq!(Componente::de_id("nada"), None);
    }
    #[test]
    fn reparto_por_extension() {
        let d = |s: &str| Componente::de_ruta(Path::new(s));
        assert_eq!(d("/no/existe/a.docx"), Some(Componente::Folio));
        assert_eq!(d("/no/existe/a.XLSX"), Some(Componente::Abaco));
        assert_eq!(d("/no/existe/a.csv"), Some(Componente::Abaco));
        assert_eq!(d("/no/existe/a.ppsx"), Some(Componente::Proyector));
        for (e, c) in [("odt", Componente::Folio), ("ott", Componente::Folio), ("rtf", Componente::Folio), ("doc", Componente::Folio), ("ods", Componente::Abaco), ("ots", Componente::Abaco), ("xls", Componente::Abaco), ("odp", Componente::Proyector), ("otp", Componente::Proyector), ("ppt", Componente::Proyector), ("odg", Componente::Trazo), ("otg", Componente::Trazo), ("fodg", Componente::Trazo)] {
            assert_eq!(d(&format!("/no/existe/a.{e}")), Some(c), "{e}");
        }
        assert_eq!(d("/no/existe/a.txt"), None);
        assert_eq!(d("/no/existe/sin_extension"), None);
        assert_eq!(Componente::de_extension(Path::new("/a/b.ODS")), Some(Componente::Abaco));
    }
    #[test]
    fn manda_el_contenido() {
        // Un libro de Excel con nombre de .doc va a las hojas.
        let p = std::env::temp_dir().join(format!("oficina-componente-{}.doc", std::process::id()));
        let mut q = ::hoja::nuevo::plantilla("Hoja1");
        std::fs::write(&p, q.escribir().unwrap()).unwrap();
        assert_eq!(Componente::de_ruta(&p), Some(Componente::Abaco));
        std::fs::remove_file(&p).unwrap();
    }
    #[test]
    fn tabla_coherente() {
        for (i, c) in TODOS.into_iter().enumerate() {
            assert_eq!(c as usize, i);
            assert!(c.id().bytes().all(|b| b.is_ascii_lowercase()), "el id va en rutas y en el app_id");
            assert!(c.ficha().extensiones.iter().all(|e| *e == e.to_lowercase()));
        }
        // Una extensión, un solo dueño.
        let mut vistas = std::collections::HashSet::new();
        for c in EDITORES {
            for e in c.ficha().extensiones {
                assert!(vistas.insert(*e), "{e} repetida");
            }
        }
        for m in ["application/vnd.oasis.opendocument.text-template", "application/vnd.oasis.opendocument.spreadsheet-template", "application/vnd.oasis.opendocument.presentation-template", "application/msword", "application/vnd.ms-excel", "application/vnd.ms-powerpoint", "application/rtf"] {
            assert!(EDITORES.iter().any(|c| c.ficha().mime.contains(&m)), "{m}");
        }
    }
    #[test]
    fn carpeta_vieja_se_renombra() {
        let base = std::env::temp_dir().join(format!("oficina-carpeta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("oficina")).unwrap();
        std::fs::write(base.join("oficina/recientes"), "1\t/a.docx\n").unwrap();
        let c = carpeta(&base);
        assert_eq!(c, base.join("rustyoffice"));
        assert_eq!(std::fs::read_to_string(c.join("recientes")).unwrap(), "1\t/a.docx\n");
        assert!(!base.join("oficina").exists());
        // Si ya existe la nueva, la vieja no se toca.
        std::fs::create_dir_all(base.join("oficina")).unwrap();
        carpeta(&base);
        assert!(base.join("oficina").exists() && c.join("recientes").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
    #[test]
    fn archivo_de_escritorio() {
        let s = escritorio(Componente::Folio, "/home/a b/.local/bin/rustywriter");
        assert!(s.starts_with("[Desktop Entry]\n"));
        assert!(s.contains("\nName=RustyWriter\n"));
        assert!(s.contains("\nExec=\"/home/a b/.local/bin/rustywriter\" %F\n"));
        assert!(s.contains("\nStartupWMClass=rustywriter\n"));
        assert!(s.contains("\nIcon=rustywriter\n"));
        assert!(s.contains("application/vnd.oasis.opendocument.text;"));
        assert!(s.contains("[Desktop Action nuevo-rustywriter]\nName=Nuevo texto\nExec=\"/home/a b/.local/bin/rustywriter\" --nuevo\n"));
        let l = escritorio(Componente::Oficina, "/o/rustyoffice");
        assert!(l.contains("\nExec=\"/o/rustyoffice\" %F\n"));
        assert!(l.contains("Exec=\"/o/rustyoffice\" --componente rustycalc --nuevo\n"));
        // Sin enlace con su nombre, se pide el componente.
        assert!(escritorio(Componente::Abaco, "/o/rustyoffice").contains("\nExec=\"/o/rustyoffice\" --componente rustycalc %F\n"));
        assert!(!l.contains("MimeType"), "el lanzador no se ofrece en «Abrir con»");
        assert!(l.contains("Actions=nuevo-rustywriter;nuevo-rustycalc;nuevo-rustyimpress;nuevo-rustydraw;\n"));
        let d = escritorio(Componente::Trazo, "/o/rustydraw");
        assert!(d.contains("\nStartupWMClass=rustydraw\n") && d.contains("MimeType=application/vnd.oasis.opendocument.graphics;"));
        assert!(d.contains("[Desktop Action nuevo-rustydraw]\nName=Nuevo dibujo\n"));
        assert!(escritorio(Componente::Proyector, "/p").contains("Actions=nuevo-rustyimpress;\n"));
        assert_eq!(comillas("a\"$`\\b"), "\"a\\\\\"\\\\$\\\\`\\\\\\\\b\"");
    }
}
