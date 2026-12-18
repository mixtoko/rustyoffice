//! Exportar a PDF e imprimir.
use super::*;

/// Lo que hace falta para componer las páginas en otro hilo.
enum Origen {
    Paginas(Vec<Pagina>),
    Libro { libro: Libro, editado: bool, hojas: Vec<usize> },
}

impl App {
    pub(super) fn pedir_pdf(&mut self) -> Option<Orden2> {
        self.confirmar_celda(0, 0);
        let p = self.pestanas.get(self.actual)?;
        if p.leyendo {
            self.anotar("Espera a que termine de leerse");
            return None;
        }
        let base = p.titulo.rsplit_once('.').map_or(p.titulo.as_str(), |x| x.0);
        let carpeta = p.ruta.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        self.pide_pdf = true;
        Some(Orden2::GuardarComo { id: p.id, nombre: format!("{base}.pdf"), carpeta, pdf: true })
    }
    /// Hace el PDF en la ruta dada, o en la caché para imprimirlo desde el visor.
    fn hacer_pdf(&mut self, ruta: Option<PathBuf>) {
        let em = self.emisor.clone();
        let Some(p) = self.pestanas.get_mut(self.actual).filter(|p| p.conversion.is_none()) else { return };
        if p.leyendo {
            p.nota = Some("Espera a que termine de leerse".into());
            return;
        }
        let imprime = ruta.is_none();
        let (origen, archivo) = match &mut p.vista {
            Vista::Word(v) => (Origen::Paginas(v.paginas.clone()), p.titulo.clone()),
            Vista::Laminas(v) => (Origen::Paginas(v.todas(&mut self.fuentes)), p.titulo.clone()),
            Vista::Hoja(v) => {
                let visibles = (0..v.libro.hojas.len()).filter(|i| !v.libro.hojas[*i].oculta).collect();
                // Al imprimir, solo la hoja que se ve.
                let hojas = if imprime { vec![v.idx] } else { visibles };
                (Origen::Libro { libro: v.libro.clone(), editado: p.editor.is_some(), hojas }, p.titulo.clone())
            }
            _ => return,
        };
        let c = Arc::new(AtomicBool::new(false));
        (p.conversion, p.nota, p.pdf) = (Some(c.clone()), None, true);
        let id = p.id;
        let hilo = move || {
            let r = catch_unwind(AssertUnwindSafe(|| componer(origen, &archivo, ruta, &c))).unwrap_or_else(|_| Err("hay algo en el archivo que no se puede pasar a PDF".into()));
            em(Evento::Pdf(id, r, imprime));
            // SAFETY: función de glibc sin condiciones previas.
            unsafe { libc::malloc_trim(0) };
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(hilo).is_err() {
            p.conversion = None;
        }
    }
    pub(super) fn exportar_pdf(&mut self, ruta: PathBuf) -> Option<Orden2> {
        self.hacer_pdf(Some(ruta));
        None
    }
    /// Para la línea de órdenes.
    pub fn exportar(&mut self, ruta: PathBuf) {
        self.hacer_pdf(Some(ruta));
    }
    /// Fallo de la última exportación.
    pub fn resultado(&self) -> Result<(), String> {
        match self.pestanas.first().and_then(|p| p.nota.as_deref()) {
            Some(n) if n.starts_with("PDF: ") => Err(n[5..].to_string()),
            _ => Ok(()),
        }
    }
    pub(super) fn imprimir(&mut self) {
        self.confirmar_celda(0, 0);
        self.hacer_pdf(None);
    }
    pub(super) fn pdf_hecho(&mut self, id: u64, r: Result<(PathBuf, bool), String>, imprime: bool) {
        let Some(p) = self.pestanas.iter_mut().find(|p| p.id == id) else { return };
        p.conversion = None;
        p.nota = Some(match r {
            Ok((f, cortado)) => {
                let resto = if cortado { " (solo las primeras 3000 páginas)" } else { "" };
                if imprime {
                    match libreoffice::abrir_fuera(f.as_os_str()) {
                        Ok(()) => format!("Abierto en el visor de PDF: imprime desde ahí{resto}"),
                        Err(e) => e,
                    }
                } else {
                    format!("Exportado a {}{resto}", f.file_name().unwrap_or_default().to_string_lossy())
                }
            }
            Err(e) => format!("PDF: {e}"),
        });
    }
}

fn componer(o: Origen, archivo: &str, ruta: Option<PathBuf>, c: &AtomicBool) -> Result<(PathBuf, bool), String> {
    let (paginas, cortado) = match o {
        Origen::Paginas(p) => (p, false),
        Origen::Libro { libro, editado, hojas } => VistaHoja::paginas(libro, editado, &hojas, archivo, &mut Fuentes::default(), c),
    };
    if paginas.is_empty() && !c.load(Relaxed) {
        return Err("no hay nada que imprimir".into());
    }
    let base = archivo.rsplit_once('.').map_or(archivo, |x| x.0);
    let b = pdf::crear(&paginas, base, c).filter(|_| !c.load(Relaxed)).ok_or("cancelado")?;
    let ruta = match ruta {
        Some(r) => r,
        None => {
            let d = libreoffice::carpeta_nueva().map_err(|e| e.to_string())?;
            d.join(format!("{}.pdf", base.replace('/', "-")))
        }
    };
    ooxml::guardar_atomico(&ruta, &b).map_err(|e| format!("no se ha guardado: {e}"))?;
    Ok((ruta, cortado))
}
