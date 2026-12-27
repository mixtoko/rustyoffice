//! The suite's components: names, identifiers, icons and file types.
//! Everything that tells them apart lives in `COMPONENT_INFO`: renaming one means changing its line.
use crate::ui::{class, Class};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Component {
    /// The launcher. Inside the app (screenshots, PDF, tests) it opens everything.
    #[default]
    Office,
    Writer,
    Calc,
    Impress,
    /// RustyDraw: drawings, on the presentation editor.
    Draw,
}

pub struct ComponentInfo {
    /// Name of the link, Wayland app_id, WM_CLASS, icon, `.desktop` and socket.
    pub id: &'static str,
    /// The one it had before, to understand old commands and old `.desktop` files.
    pub before: &'static str,
    pub name: &'static str,
    pub generic: &'static str,
    /// What it opens, for the filter of the open dialog.
    pub kinds: &'static str,
    pub comment: &'static str,
    /// For the launcher button and the file menu.
    pub new: &'static str,
    /// It can already create a blank document.
    pub creates: bool,
    /// Main colour of the icon.
    pub color: u32,
    pub categories: &'static str,
    pub words: &'static str,
    /// Its own, to dispatch what is not recognised by its content.
    pub extensions: &'static [&'static str],
    pub mime: &'static [&'static str],
}

const COMPONENT_INFO: [ComponentInfo; 5] = [
    ComponentInfo {
        id: "rustyoffice",
        before: "oficina",
        name: "RustyOffice",
        generic: "Documentos, hojas de cálculo y presentaciones",
        kinds: "Documentos",
        comment: "Crear documentos y abrir los recientes",
        new: "",
        creates: false,
        color: 0x1A6FD4,
        categories: "Office;",
        words: "documento;hoja;presentación;recientes;",
        extensions: &[],
        mime: &[],
    },
    ComponentInfo {
        id: "rustywriter",
        before: "folio",
        name: "RustyWriter",
        generic: "Procesador de textos",
        kinds: "Textos",
        comment: "Escribir y editar documentos de texto",
        new: "Nuevo texto",
        creates: true,
        color: 0x1A6FD4,
        categories: "Office;WordProcessor;",
        words: "word;docx;odt;rtf;texto;documento;carta;",
        extensions: &["docx", "docm", "dotx", "dotm", "odt", "ott", "fodt", "odm", "doc", "dot", "rtf"],
        mime: &[
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.template",
            "application/vnd.ms-word.document.macroEnabled.12",
            "application/vnd.ms-word.template.macroEnabled.12",
            "application/vnd.oasis.opendocument.text",
            "application/vnd.oasis.opendocument.text-template",
            "application/vnd.oasis.opendocument.text-flat-xml",
            "application/vnd.oasis.opendocument.text-master",
            "application/msword",
            "application/msword-template",
            "application/rtf",
            "text/rtf",
            "text/plain",
            "text/markdown",
        ],
    },
    ComponentInfo {
        id: "rustycalc",
        before: "abaco",
        name: "RustyCalc",
        generic: "Hoja de cálculo",
        kinds: "Hojas de cálculo",
        comment: "Hacer cuentas, tablas y gráficos",
        new: "Nueva hoja",
        creates: true,
        color: 0x1F9D63,
        categories: "Office;Spreadsheet;",
        words: "excel;xlsx;ods;csv;hoja;cálculo;tabla;",
        extensions: &["xlsx", "xlsm", "xltx", "xltm", "ods", "ots", "fods", "csv", "tsv", "tab", "xls", "xlt", "xlsb"],
        mime: &[
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.template",
            "application/vnd.ms-excel.sheet.macroEnabled.12",
            "application/vnd.ms-excel.sheet.binary.macroEnabled.12",
            "application/vnd.ms-excel.template.macroEnabled.12",
            "application/vnd.oasis.opendocument.spreadsheet",
            "application/vnd.oasis.opendocument.spreadsheet-template",
            "application/vnd.oasis.opendocument.spreadsheet-flat-xml",
            "text/csv",
            "text/tab-separated-values",
            "application/vnd.ms-excel",
            "application/vnd.ms-excel.sheet.binary.macroEnabled.12",
        ],
    },
    ComponentInfo {
        id: "rustyimpress",
        before: "proyector",
        name: "RustyImpress",
        generic: "Presentaciones",
        kinds: "Presentaciones",
        comment: "Crear, editar y presentar diapositivas",
        new: "Nueva presentación",
        creates: true,
        color: 0xD9622B,
        categories: "Office;Presentation;",
        words: "powerpoint;pptx;odp;presentación;diapositivas;",
        extensions: &["pptx", "pptm", "ppsx", "ppsm", "potx", "potm", "odp", "otp", "fodp", "ppt", "pps", "pot"],
        mime: &[
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
            "application/vnd.openxmlformats-officedocument.presentationml.template",
            "application/vnd.ms-powerpoint.presentation.macroEnabled.12",
            "application/vnd.ms-powerpoint.slideshow.macroEnabled.12",
            "application/vnd.ms-powerpoint.template.macroEnabled.12",
            "application/vnd.oasis.opendocument.presentation",
            "application/vnd.oasis.opendocument.presentation-template",
            "application/vnd.oasis.opendocument.presentation-flat-xml",
            "application/vnd.ms-powerpoint",
        ],
    },
    ComponentInfo {
        id: "rustydraw",
        before: "trazo",
        name: "RustyDraw",
        generic: "Dibujo",
        kinds: "Dibujos",
        comment: "Hacer dibujos, esquemas y diagramas",
        new: "Nuevo dibujo",
        creates: true,
        color: 0x8A4FC7,
        categories: "Office;Graphics;VectorGraphics;",
        words: "draw;odg;dibujo;diagrama;esquema;flecha;",
        extensions: &["odg", "otg", "fodg"],
        mime: &["application/vnd.oasis.opendocument.graphics", "application/vnd.oasis.opendocument.graphics-template", "application/vnd.oasis.opendocument.graphics-flat-xml"],
    },
];

pub const ALL: [Component; 5] = [Component::Office, Component::Writer, Component::Calc, Component::Impress, Component::Draw];
/// The ones that open documents.
pub const EDITORS: [Component; 4] = [Component::Writer, Component::Calc, Component::Impress, Component::Draw];

impl Component {
    pub fn token(self) -> &'static ComponentInfo {
        &COMPONENT_INFO[self as usize]
    }
    pub fn id(self) -> &'static str {
        self.token().id
    }
    pub fn name(self) -> &'static str {
        self.token().name
    }
    /// By its identifier or its display name, ignoring case.
    pub fn from_id(s: &str) -> Option<Component> {
        let s = s.trim().to_lowercase();
        ALL.into_iter().find(|c| c.id() == s || c.name().to_lowercase() == s || c.token().before == s)
    }
    /// By the name the program was called by (`rustywriter`, `/ruta/rustycalc`…).
    pub fn from_program(argv0: &str) -> Component {
        let n = Path::new(argv0).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Component::from_id(&n).unwrap_or_default()
    }
    /// Which component the file belongs to. `None` if unknown.
    pub fn from_path(p: &Path) -> Option<Component> {
        // Content first: some .xls and .doc files are modern inside.
        let class = class(p);
        match class {
            Class::Sheet | Class::Csv => return Some(Component::Calc),
            Class::Word => return Some(Component::Writer),
            // ODG is read with the presentation engine, but it is a drawing.
            Class::Presentations if crate::formats::odf(p) == Some(odf::Kind::Drawing) || crate::formats::pdf(p) => return Some(Component::Draw),
            Class::Presentations => return Some(Component::Impress),
            _ => {}
        }
        // Of its name, what it should be: a picture with that of a text is a drawing.
        match crate::misnamed::really(p) {
            Some(e) if crate::ui::IMAGE_EXTENSIONS.contains(&e) => Some(Component::Draw),
            _ => Component::from_extension(p),
        }
    }
    /// By extension only, without reading the file: for lists that are drawn.
    pub fn from_extension(p: &Path) -> Option<Component> {
        let ext = p.extension()?.to_string_lossy().to_lowercase();
        if crate::formats::PLAIN_TEXT_EXTS.contains(&ext.as_str()) {
            return Some(Component::Writer);
        }
        EDITORS.into_iter().find(|c| c.token().extensions.contains(&ext.as_str()))
    }
}

/// The suite's folder inside `base` (`~/.config`, `~/.local/state`, `~/.cache`).
/// The first time, the folder with the old name is renamed: neither the theme nor the recent files are lost.
pub fn folder(base: &Path) -> PathBuf {
    let f = Component::Office.token();
    let fresh = base.join(f.id);
    if std::fs::symlink_metadata(&fresh).is_err() {
        let former = base.join(f.before);
        if former.is_dir() {
            // If another window gets there first, it just fails: the folder will already be in place.
            let _ = std::fs::rename(&former, &fresh);
        }
    }
    fresh
}

/// `dir/new`. The first time, a file or folder still under its old Spanish name (`old`) is
/// renamed, so nothing written by earlier versions is lost.
pub fn renamed(dir: &Path, old: &str, new: &str) -> PathBuf {
    let fresh = dir.join(new);
    if std::fs::symlink_metadata(&fresh).is_err() {
        let former = dir.join(old);
        if std::fs::symlink_metadata(&former).is_ok() {
            // If another window gets there first, it just fails: the new one will already be in place.
            let _ = std::fs::rename(&former, &fresh);
        }
    }
    fresh
}

/// Extensions of all components.
pub fn all_extensions() -> Vec<&'static str> {
    EDITORS.iter().flat_map(|c| c.token().extensions.iter().copied()).chain(crate::formats::PLAIN_TEXT_EXTS.iter().copied()).collect()
}

/// What File > Open offers: the components' own files, and PDF and pictures for RustyDraw.
pub fn open_extensions() -> Vec<&'static str> {
    let mut v = all_extensions();
    v.push("pdf");
    v.extend(crate::ui::pictures::IMAGE_EXTENSIONS);
    v
}

/// Quotes a path for `Exec=`, as the `.desktop` specification requires.
fn quotes(s: &str) -> String {
    let mut r = String::from("\"");
    for c in s.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            r.push('\\');
        }
        r.push(c);
    }
    r.push('"');
    // In a `.desktop` file the backslash is also unescaped when the value is read.
    r.replace('\\', "\\\\")
}

/// A `.desktop` key in English, the default of the specification, and in the other languages.
fn localized(key: &str, text: &str) -> String {
    use crate::lang::{in_language, Lang};
    let en = in_language(Lang::En, text);
    let mut s = format!("{key}={en}\n");
    for l in Lang::ALL {
        let t = in_language(l, text);
        if l != Lang::En && t != en {
            s += &format!("{key}[{}]={t}\n", l.code().replace('-', "_"));
        }
    }
    s
}

/// Text of the component's `.desktop` file, which runs `program`.
pub fn desktop_entry(c: Component, program: &str) -> String {
    let f = c.token();
    let mut exe = quotes(program);
    // If it cannot be called by its name (another program owns the link), the component is passed explicitly.
    if Component::from_program(program) != c {
        exe += &format!(" --component {}", f.id);
    }
    let mut s = format!(
        "[Desktop Entry]\nType=Application\nName={}\n{}{}Exec={exe} %F\nIcon={}\nTerminal=false\nCategories={}\nKeywords={}\nStartupWMClass={}\nStartupNotify=true\n",
        f.name, localized("GenericName", f.generic), localized("Comment", f.comment), f.id, f.categories, f.words, f.id
    );
    if !f.mime.is_empty() {
        s += &format!("MimeType={};\n", f.mime.join(";"));
    }
    // Right click on the icon: new document.
    let new_ones: Vec<Component> = if c == Component::Office { EDITORS.into_iter().filter(|c| c.token().creates).collect() } else if f.creates { vec![c] } else { vec![] };
    if !new_ones.is_empty() {
        s += &format!("Actions={};\n", new_ones.iter().map(|c| format!("new-{}", c.id())).collect::<Vec<_>>().join(";"));
    }
    for n in new_ones {
        let exe = if n == c { exe.clone() } else { format!("{} --component {}", quotes(program), n.id()) };
        s += &format!("\n[Desktop Action new-{}]\n{}Exec={exe} --new\n", n.id(), localized("Name", n.token().new));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn by_program_name() {
        assert_eq!(Component::from_program("/home/x/.local/bin/rustywriter"), Component::Writer);
        assert_eq!(Component::from_program("rustycalc"), Component::Calc);
        assert_eq!(Component::from_program("rustyimpress"), Component::Impress);
        assert_eq!(Component::from_program("/usr/bin/rustydraw"), Component::Draw);
        assert_eq!(Component::from_id("RustyDraw"), Some(Component::Draw));
        assert_eq!(Component::from_program("rustyoffice"), Component::Office);
        assert_eq!(Component::from_program("target/release/app"), Component::Office);
        assert_eq!(Component::from_id("RustyCalc"), Some(Component::Calc));
        // Old names are still understood.
        assert_eq!(Component::from_id("abaco"), Some(Component::Calc));
        assert_eq!(Component::from_program("/x/folio"), Component::Writer);
        assert_eq!(Component::from_id("nada"), None);
    }
    #[test]
    fn dispatch_by_extension() {
        let d = |s: &str| Component::from_path(Path::new(s));
        assert_eq!(d("/no/existe/a.docx"), Some(Component::Writer));
        assert_eq!(d("/no/existe/a.XLSX"), Some(Component::Calc));
        assert_eq!(d("/no/existe/a.csv"), Some(Component::Calc));
        assert_eq!(d("/no/existe/a.ppsx"), Some(Component::Impress));
        for (e, c) in [("odt", Component::Writer), ("ott", Component::Writer), ("rtf", Component::Writer), ("doc", Component::Writer), ("ods", Component::Calc), ("ots", Component::Calc), ("xls", Component::Calc), ("odp", Component::Impress), ("otp", Component::Impress), ("ppt", Component::Impress), ("odg", Component::Draw), ("otg", Component::Draw), ("fodg", Component::Draw)] {
            assert_eq!(d(&format!("/no/existe/a.{e}")), Some(c), "{e}");
        }
        assert_eq!(d("/no/existe/a.md"), Some(Component::Writer));
        assert_eq!(d("/no/existe/a.tab"), Some(Component::Calc));
        assert_eq!(d("/no/existe/a.iso"), None);
        assert_eq!(d("/no/existe/sin_extension"), None);
        assert_eq!(Component::from_extension(Path::new("/a/b.ODS")), Some(Component::Calc));
    }
    #[test]
    fn content_decides() {
        // An Excel workbook named as a .doc goes to the spreadsheets.
        let tmp = testdir::TempDir::new("component");
        let p = tmp.join("book.doc");
        let mut q = ::spreadsheet::blank::template("Hoja1");
        std::fs::write(&p, q.write().unwrap()).unwrap();
        assert_eq!(Component::from_path(&p), Some(Component::Calc));
        std::fs::remove_file(&p).unwrap();
    }
    #[test]
    fn consistent_table() {
        for (i, c) in ALL.into_iter().enumerate() {
            assert_eq!(c as usize, i);
            assert!(c.id().bytes().all(|b| b.is_ascii_lowercase()), "el id va en rutas y en el app_id");
            assert!(c.token().extensions.iter().all(|e| *e == e.to_lowercase()));
        }
        // One extension, a single owner.
        let mut views = std::collections::HashSet::new();
        for c in EDITORS {
            for e in c.token().extensions {
                assert!(views.insert(*e), "{e} repetida");
            }
        }
        for m in ["application/vnd.oasis.opendocument.text-template", "application/vnd.oasis.opendocument.spreadsheet-template", "application/vnd.oasis.opendocument.presentation-template", "application/msword", "application/vnd.ms-excel", "application/vnd.ms-powerpoint", "application/rtf"] {
            assert!(EDITORS.iter().any(|c| c.token().mime.contains(&m)), "{m}");
        }
    }
    #[test]
    fn old_folder_is_renamed() {
        let base = testdir::TempDir::new("old-folder");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("oficina")).unwrap();
        std::fs::write(base.join("oficina/recientes"), "1\t/a.docx\n").unwrap();
        let c = folder(&base);
        assert_eq!(c, base.join("rustyoffice"));
        assert_eq!(std::fs::read_to_string(c.join("recientes")).unwrap(), "1\t/a.docx\n");
        assert!(!base.join("oficina").exists());
        // If the new one already exists, the old one is left alone.
        std::fs::create_dir_all(base.join("oficina")).unwrap();
        folder(&base);
        assert!(base.join("oficina").exists() && c.join("recientes").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
    #[test]
    fn old_file_name_is_renamed() {
        let base = testdir::TempDir::new("renamed");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("recientes"), "1\t/a.docx\n").unwrap();
        assert_eq!(renamed(&base, "recientes", "recent"), base.join("recent"));
        assert_eq!(std::fs::read_to_string(base.join("recent")).unwrap(), "1\t/a.docx\n");
        assert!(!base.join("recientes").exists());
        // If the new one already exists, the old one is left alone.
        std::fs::write(base.join("recientes"), "2\t/b.docx\n").unwrap();
        renamed(&base, "recientes", "recent");
        assert_eq!(std::fs::read_to_string(base.join("recent")).unwrap(), "1\t/a.docx\n");
        assert!(base.join("recientes").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
    #[test]
    fn desktop_file() {
        let s = desktop_entry(Component::Writer, "/home/a b/.local/bin/rustywriter");
        assert!(s.starts_with("[Desktop Entry]\n"));
        assert!(s.contains("\nName=RustyWriter\n"));
        assert!(s.contains("\nExec=\"/home/a b/.local/bin/rustywriter\" %F\n"));
        assert!(s.contains("\nStartupWMClass=rustywriter\n"));
        assert!(s.contains("\nIcon=rustywriter\n"));
        assert!(s.contains("application/vnd.oasis.opendocument.text;"));
        assert!(s.contains("[Desktop Action new-rustywriter]\nName=New Document\nName[es]=Nuevo texto\n"));
        assert!(s.contains("\nExec=\"/home/a b/.local/bin/rustywriter\" --new\n"));
        // English by default, every language in its own key.
        assert!(s.contains("\nGenericName=Word Processor\nGenericName[es]=Procesador de textos\n") && s.contains("\nGenericName[de]=Textverarbeitung\n"));
        let l = desktop_entry(Component::Office, "/o/rustyoffice");
        assert!(l.contains("\nExec=\"/o/rustyoffice\" %F\n"));
        assert!(l.contains("Exec=\"/o/rustyoffice\" --component rustycalc --new\n"));
        // Without a link with its name, the component is passed explicitly.
        assert!(desktop_entry(Component::Calc, "/o/rustyoffice").contains("\nExec=\"/o/rustyoffice\" --component rustycalc %F\n"));
        assert!(!l.contains("MimeType"), "el lanzador no se ofrece en «Abrir con»");
        assert!(l.contains("Actions=new-rustywriter;new-rustycalc;new-rustyimpress;new-rustydraw;\n"));
        let d = desktop_entry(Component::Draw, "/o/rustydraw");
        assert!(d.contains("\nStartupWMClass=rustydraw\n") && d.contains("MimeType=application/vnd.oasis.opendocument.graphics;"));
        // PDF opens in RustyDraw, but the desktop file does not claim it: it must never become the default.
        assert!(!d.contains("pdf"));
        assert!(d.contains("[Desktop Action new-rustydraw]\nName=New Drawing\nName[es]=Nuevo dibujo\n"));
        assert!(desktop_entry(Component::Impress, "/p").contains("Actions=new-rustyimpress;\n"));
        assert_eq!(quotes("a\"$`\\b"), "\"a\\\\\"\\\\$\\\\`\\\\\\\\b\"");
    }
}
