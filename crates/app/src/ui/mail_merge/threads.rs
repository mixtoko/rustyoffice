//! Work off the window thread: reading data, generating, file dialogs.
use super::*;
use document::merge::Template;
use document::edit::Editor;

pub struct Loaded {
    pub origin: Origin,
    pub sheets: Vec<String>,
    pub data: Arc<Data>,
    pub warning: Option<String>,
}
pub enum Done {
    /// New document and how many copies it has.
    Document(Box<Editor>, usize),
    /// PDF and its page count.
    Pdf(PathBuf, usize),
    /// Folder and how many PDFs.
    Folder(PathBuf, usize),
    /// Folder and what was written.
    Mail(PathBuf, mail::Written),
}
pub(super) enum Target {
    Document,
    Pdf(PathBuf),
    /// Folder and the field that names each file.
    Folder(PathBuf, String),
    Mail(PathBuf, mail::Mail),
}

/// Reads an Excel workbook, an ODS sheet or a CSV. With several sheets, the requested one or the first visible.
pub(super) fn load(path: &Path, sheet: Option<&str>) -> Result<Loaded, String> {
    let m = std::fs::metadata(path).map_err(|_| trf!("No se encuentra {}", name(path)))?;
    if !m.is_file() {
        return Err("No es un archivo".into());
    }
    if m.len() > 200 << 20 {
        return Err("El archivo de datos es demasiado grande".into());
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let e = |e: ooxml::Error| trf!("No se puede leer {}: {}", name(path), crate::lang::message(&e.to_string()));
    let workbook = if matches!(ext.as_str(), "csv" | "tsv" | "tab" | "txt") {
        ::spreadsheet::csv::open(path).map_err(e)?
    } else {
        // ODS goes through the same in-memory translation as opening it.
        if crate::formats::odf(path).is_some_and(|t| t != odf::Kind::Sheet) {
            return Err("Ese archivo no es una hoja de cálculo".into());
        }
        let mut q = crate::formats::package(path).map_err(|x| trf!("No se puede leer {}: {}", name(path), crate::lang::message(x.trim_start_matches(crate::formats::FOREIGN))))?.0;
        if !q.exists("xl/workbook.xml") {
            return Err("Ese archivo no es una hoja de cálculo".into());
        }
        Workbook::from_package(&mut q, &mut |_| {}).map_err(e)?
    };
    let visible: Vec<usize> = (0..workbook.sheets.len()).filter(|i| !workbook.sheets[*i].hidden).collect();
    let i = sheet.and_then(|h| visible.iter().copied().find(|i| workbook.sheets[*i].name == h)).or(visible.first().copied()).ok_or("El libro no tiene hojas visibles")?;
    let h = &workbook.sheets[i];
    let cols = h.used.1.min(document::merge::MAX_FIELDS as u32 + 1);
    let rows = (0..h.used.0).filter(|f| !h.row(*f).is_empty()).map(|f| (0..cols).map(|c| workbook.visible(h, f, c)).collect::<Vec<String>>());
    let data = Data::new_ones(rows);
    if data.fields.is_empty() {
        return Err(trf!("{} no tiene datos", if visible.len() > 1 { trf!("La hoja {}", h.name) } else { name(path) }));
    }
    let warning = data.cut.then(|| trf!("Solo se usan los primeros {} registros", data.rows()));
    let csv = workbook.csv;
    Ok(Loaded {
        origin: Origin { path: path.to_path_buf(), sheet: (!csv).then(|| h.name.clone()) },
        sheets: if csv { vec![] } else { visible.iter().map(|i| workbook.sheets[*i].name.clone()).collect() },
        data: Arc::new(data),
        warning,
    })
}

/// Pages of an in-memory document.
pub(super) fn pages(b: Vec<u8>, f: &mut Fonts) -> Result<Vec<Page>, String> {
    let e = |e: ooxml::Error| e.to_string();
    let mut q = ooxml::Package::from_bytes(b).map_err(e)?;
    let part = q.primary().map_err(e)?;
    let n = q.xml(&part).map_err(e)?;
    let d = document::Document::read(&mut q, &part, &n, &mut Default::default()).map_err(e)?;
    Ok(layout::layout(&d, f))
}
/// File name from a value: no slashes or control characters, never overwriting another.
pub(super) fn file(dir: &Path, value: &str, i: usize, used: &mut std::collections::HashSet<String>) -> PathBuf {
    let clean: String = value.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c }).collect();
    let clean: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(['.', ' ']).chars().take(80).collect();
    let base = if clean.is_empty() { trf!("Registro {}", i + 1) } else { clean };
    let mut n = base.clone();
    let mut k = 2;
    while used.contains(&n.to_lowercase()) || dir.join(format!("{n}.pdf")).exists() {
        n = format!("{base} ({k})");
        k += 1;
    }
    used.insert(n.to_lowercase());
    dir.join(format!("{n}.pdf"))
}

/// Generates on another thread. Reports progress about a hundred times at most.
#[allow(clippy::too_many_arguments)]
pub(super) fn generate(id: u64, p: Template, d: Arc<Data>, rows: Vec<usize>, target: Target, title: String, stop: Arc<AtomicBool>, em: EventSender) {
    let em2 = em.clone();
    let thread = move || {
        let total = rows.len();
        let step = (total / 100).max(1);
        let advance = |n: usize| {
            if n % step == 0 || n == total {
                em(Event::Merge(Message::Progress(id, n, total)));
            }
            !stop.load(Relaxed)
        };
        let r = catch_unwind(AssertUnwindSafe(|| -> Result<Done, String> {
            match target {
                Target::Document => {
                    let b = p.generate_held(&d, &rows, &mut |n| advance(n))?;
                    let mut ed = Editor::new(b)?;
                    ed.mark_never_saved();
                    Ok(Done::Document(Box::new(ed), total))
                }
                Target::Pdf(path) => {
                    let b = p.generate_held(&d, &rows, &mut |n| advance(n))?;
                    let page_list = pages(b, &mut Fonts::default())?;
                    let pdf = pdf::create(&page_list, &title, &stop).filter(|_| !stop.load(Relaxed)).ok_or("cancelado")?;
                    ooxml::save_atomic(&path, &pdf).map_err(|e| format!("no se ha guardado: {e}"))?;
                    Ok(Done::Pdf(path, page_list.len()))
                }
                Target::Folder(dir, field) => {
                    let mut f = Fonts::default();
                    let mut used = Default::default();
                    let col = d.column(&field);
                    for (i, row) in rows.iter().enumerate() {
                        if !advance(i) {
                            return Err("cancelado".into());
                        }
                        let b = p.generate_held(&d, &[*row], &mut |_| true)?;
                        let page_list = pages(b, &mut f)?;
                        let pdf = pdf::create(&page_list, &title, &stop).ok_or("cancelado")?;
                        let r = file(&dir, col.map_or("", |c| d.cell(*row, c)), *row, &mut used);
                        ooxml::save_atomic(&r, &pdf).map_err(|e| trf!("no se ha guardado {}: {}", name(&r), e))?;
                    }
                    advance(total);
                    Ok(Done::Folder(dir, total))
                }
                Target::Mail(dir, m) => {
                    let w = mail::write(&m, &dir, &p, &d, &rows, &stop, &advance)?;
                    Ok(Done::Mail(dir, w))
                }
            }
        }))
        .unwrap_or_else(|_| Err("hay algo en el documento que no se puede combinar".into()));
        em(Event::Merge(Message::Done(id, r)));
        crate::platform::release_memory();
    };
    if std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_err() {
        em2(Event::Merge(Message::Done(id, Err("no se ha podido empezar".into()))));
    }
}

/// Window dialogs, on their own thread.
pub(crate) fn dialog(p: Request, em: EventSender) {
    std::thread::spawn(move || {
        let mut d = crate::outside::FileDialog::new();
        if let Some(c) = &p.folder {
            d = d.set_directory(c);
        }
        let r = match p.what {
            What::Data => d.set_title("Datos para combinar").add_filter("Hojas de cálculo y CSV", &["xlsx", "xlsm", "ods", "csv", "tsv", "tab", "txt"]).pick_file(),
            What::Pdf => d.set_title("Guardar el PDF combinado").set_file_name(&p.name).add_filter("PDF", &["pdf"]).save_file(),
            What::Folder => d.set_title("Carpeta para los PDF").pick_folder(),
            What::Mail => d.set_title(crate::lang::tr("Carpeta para los borradores")).pick_folder(),
            What::Document => None,
        };
        if let Some(r) = r {
            em(Event::Merge(Message::Selected(p.id, p.what, r)));
        }
    });
}
