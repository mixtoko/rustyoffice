//! Work off the window thread: reading data, generating, file dialogs.
use super::*;
use documento::combinar::Plantilla;
use documento::edicion::Editor;

pub struct Cargado {
    pub origen: Origen,
    pub hojas: Vec<String>,
    pub datos: Arc<Datos>,
    pub aviso: Option<String>,
}
pub enum Hecho {
    /// New document and how many copies it has.
    Documento(Box<Editor>, usize),
    /// PDF and its page count.
    Pdf(PathBuf, usize),
    /// Folder and how many PDFs.
    Carpeta(PathBuf, usize),
}
pub(super) enum Destino {
    Documento,
    Pdf(PathBuf),
    /// Folder and the field that names each file.
    Carpeta(PathBuf, String),
}

/// Reads an Excel workbook, an ODS sheet or a CSV. With several sheets, the requested one or the first visible.
pub(super) fn cargar(ruta: &Path, hoja: Option<&str>) -> Result<Cargado, String> {
    let m = std::fs::metadata(ruta).map_err(|_| format!("No se encuentra {}", nombre(ruta)))?;
    if !m.is_file() {
        return Err("No es un archivo".into());
    }
    if m.len() > 200 << 20 {
        return Err("El archivo de datos es demasiado grande".into());
    }
    let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let e = |e: ooxml::Error| format!("No se puede leer {}: {e}", nombre(ruta));
    let libro = if matches!(ext.as_str(), "csv" | "tsv" | "txt") {
        ::hoja::csv::abrir(ruta).map_err(e)?
    } else {
        // ODS goes through the same in-memory translation as opening it.
        if crate::formatos::odf(ruta).is_some_and(|t| t != odf::Tipo::Hoja) {
            return Err("Ese archivo no es una hoja de cálculo".into());
        }
        let mut q = crate::formatos::paquete(ruta).map_err(|x| format!("No se puede leer {}: {}", nombre(ruta), x.trim_start_matches(crate::formatos::AJENA)))?.0;
        if !q.existe("xl/workbook.xml") {
            return Err("Ese archivo no es una hoja de cálculo".into());
        }
        Libro::de_paquete(&mut q, &mut |_| {}).map_err(e)?
    };
    let visibles: Vec<usize> = (0..libro.hojas.len()).filter(|i| !libro.hojas[*i].oculta).collect();
    let i = hoja.and_then(|h| visibles.iter().copied().find(|i| libro.hojas[*i].nombre == h)).or(visibles.first().copied()).ok_or("El libro no tiene hojas visibles")?;
    let h = &libro.hojas[i];
    let cols = h.usadas.1.min(documento::combinar::MAX_CAMPOS as u32 + 1);
    let filas = (0..h.usadas.0).filter(|f| !h.fila(*f).is_empty()).map(|f| (0..cols).map(|c| libro.visible(h, f, c)).collect::<Vec<String>>());
    let datos = Datos::nuevos(filas);
    if datos.campos.is_empty() {
        return Err(format!("{} no tiene datos", if visibles.len() > 1 { format!("La hoja {}", h.nombre) } else { nombre(ruta) }));
    }
    let aviso = datos.cortado.then(|| format!("Solo se usan los primeros {} registros", datos.filas()));
    let csv = libro.csv;
    Ok(Cargado {
        origen: Origen { ruta: ruta.to_path_buf(), hoja: (!csv).then(|| h.nombre.clone()) },
        hojas: if csv { vec![] } else { visibles.iter().map(|i| libro.hojas[*i].nombre.clone()).collect() },
        datos: Arc::new(datos),
        aviso,
    })
}

/// Pages of an in-memory document.
fn paginas(b: Vec<u8>, f: &mut Fuentes) -> Result<Vec<Pagina>, String> {
    let e = |e: ooxml::Error| e.to_string();
    let mut q = ooxml::Paquete::de_bytes(b).map_err(e)?;
    let parte = q.principal().map_err(e)?;
    let n = q.xml(&parte).map_err(e)?;
    let d = documento::Documento::leer(&mut q, &parte, &n, &mut Default::default()).map_err(e)?;
    Ok(maquetacion::maquetar(&d, f))
}
/// File name from a value: no slashes or control characters, never overwriting another.
pub(super) fn archivo(dir: &Path, valor: &str, i: usize, usados: &mut std::collections::HashSet<String>) -> PathBuf {
    let limpio: String = valor.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c }).collect();
    let limpio: String = limpio.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(['.', ' ']).chars().take(80).collect();
    let base = if limpio.is_empty() { format!("Registro {}", i + 1) } else { limpio };
    let mut n = base.clone();
    let mut k = 2;
    while usados.contains(&n.to_lowercase()) || dir.join(format!("{n}.pdf")).exists() {
        n = format!("{base} ({k})");
        k += 1;
    }
    usados.insert(n.to_lowercase());
    dir.join(format!("{n}.pdf"))
}

/// Generates on another thread. Reports progress about a hundred times at most.
#[allow(clippy::too_many_arguments)]
pub(super) fn generar(id: u64, p: Plantilla, d: Arc<Datos>, filas: Vec<usize>, destino: Destino, titulo: String, parar: Arc<AtomicBool>, em: Emisor) {
    let em2 = em.clone();
    let hilo = move || {
        let total = filas.len();
        let paso = (total / 100).max(1);
        let avance = |n: usize| {
            if n % paso == 0 || n == total {
                em(Evento::Combinar(Mensaje::Avance(id, n, total)));
            }
            !parar.load(Relaxed)
        };
        let r = catch_unwind(AssertUnwindSafe(|| -> Result<Hecho, String> {
            match destino {
                Destino::Documento => {
                    let b = p.generar(&d, &filas, &mut |n| avance(n))?;
                    let mut ed = Editor::nuevo(b)?;
                    ed.por_guardar();
                    Ok(Hecho::Documento(Box::new(ed), total))
                }
                Destino::Pdf(ruta) => {
                    let b = p.generar(&d, &filas, &mut |n| avance(n))?;
                    let pags = paginas(b, &mut Fuentes::default())?;
                    let pdf = pdf::crear(&pags, &titulo, &parar).filter(|_| !parar.load(Relaxed)).ok_or("cancelado")?;
                    ooxml::guardar_atomico(&ruta, &pdf).map_err(|e| format!("no se ha guardado: {e}"))?;
                    Ok(Hecho::Pdf(ruta, pags.len()))
                }
                Destino::Carpeta(dir, campo) => {
                    let mut f = Fuentes::default();
                    let mut usados = Default::default();
                    let col = d.columna(&campo);
                    for (i, fila) in filas.iter().enumerate() {
                        if !avance(i) {
                            return Err("cancelado".into());
                        }
                        let b = p.generar(&d, &[*fila], &mut |_| true)?;
                        let pags = paginas(b, &mut f)?;
                        let pdf = pdf::crear(&pags, &titulo, &parar).ok_or("cancelado")?;
                        let r = archivo(&dir, col.map_or("", |c| d.celda(*fila, c)), *fila, &mut usados);
                        ooxml::guardar_atomico(&r, &pdf).map_err(|e| format!("no se ha guardado {}: {e}", nombre(&r)))?;
                    }
                    avance(total);
                    Ok(Hecho::Carpeta(dir, total))
                }
            }
        }))
        .unwrap_or_else(|_| Err("hay algo en el documento que no se puede combinar".into()));
        em(Evento::Combinar(Mensaje::Hecho(id, r)));
        // SAFETY: glibc function without preconditions.
        unsafe { libc::malloc_trim(0) };
    };
    if std::thread::Builder::new().stack_size(16 << 20).spawn(hilo).is_err() {
        em2(Evento::Combinar(Mensaje::Hecho(id, Err("no se ha podido empezar".into()))));
    }
}

/// Window dialogs, on their own thread.
pub(crate) fn dialogo(p: Pide, em: Emisor) {
    std::thread::spawn(move || {
        let mut d = rfd::FileDialog::new();
        if let Some(c) = &p.carpeta {
            d = d.set_directory(c);
        }
        let r = match p.que {
            Que::Datos => d.set_title("Datos para combinar").add_filter("Hojas de cálculo y CSV", &["xlsx", "xlsm", "ods", "csv", "tsv", "txt"]).pick_file(),
            Que::Pdf => d.set_title("Guardar el PDF combinado").set_file_name(&p.nombre).add_filter("PDF", &["pdf"]).save_file(),
            Que::Carpeta => d.set_title("Carpeta para los PDF").pick_folder(),
            Que::Documento => None,
        };
        if let Some(r) = r {
            em(Evento::Combinar(Mensaje::Elegido(p.id, p.que, r)));
        }
    });
}
