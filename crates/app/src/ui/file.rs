//! Create, save and close without losing anything along the way.
use super::*;
use ::hoja::edicion::Editor;

/// What is left to do once saving finishes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tras {
    Nada,
    Cerrar,
    Salir,
}
pub(super) struct Pregunta {
    /// Tab the question is about.
    pub de: Option<u64>,
    pub texto: String,
    pub detalle: String,
    pub botones: Vec<(&'static str, Accion)>,
}

/// Suggested name and folder for the save dialog.
fn sugerencia(p: &Pestana) -> (String, Option<PathBuf>) {
    let dir = p.ruta.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
    let base = p.titulo.rsplit_once('.').map_or(p.titulo.as_str(), |x| x.0);
    let ext = p.ruta.extension().map(|e| e.to_string_lossy().to_lowercase());
    let ext = match (&p.vista, ext.as_deref()) {
        (Vista::Hoja(_), Some(e @ ("xlsm" | "xltx" | "xltm" | "csv"))) | (Vista::Word(_), Some(e @ ("docm" | "dotx" | "dotm"))) => e.to_string(),
        (Vista::Word(_), Some("odt" | "ott")) => "odt".into(),
        (Vista::Hoja(_), Some("ods" | "ots")) => "ods".into(),
        (Vista::Word(_), _) => "docx".into(),
        (Vista::Laminas(v), _) if v.es_dibujo() => "odg".into(),
        (Vista::Laminas(_), Some(e @ ("pptm" | "potx" | "potm" | "ppsx" | "ppsm"))) => e.to_string(),
        (Vista::Laminas(_), Some("odp" | "otp")) => "odp".into(),
        (Vista::Laminas(_), _) => "pptx".into(),
        _ => "xlsx".into(),
    };
    (format!("{base}.{ext}"), dir)
}

impl App {
    pub fn nuevo_libro(&mut self) {
        let n = (1..).find(|n| !self.pestanas.iter().any(|p| p.titulo == trf!("Libro {}", n))).unwrap_or(1);
        let mut q = crate::plantillas::libro_en_blanco(&crate::ajustes::actuales());
        let l = Libro::de_paquete(&mut q, &mut |_| {});
        let (Ok(l), Ok(e)) = (l, Editor::de_paquete(q)) else { return };
        self.anadir_nueva(trf!("Libro {}", n), Vista::Hoja(Box::new(VistaHoja::nueva(l))));
        if let Some(p) = self.pestanas.last_mut() {
            p.editor = Some(e);
        }
    }
    pub(super) fn anadir_nueva(&mut self, titulo: String, vista: Vista) {
        let id = self.sig;
        self.sig += 1;
        self.pestanas.push(Pestana {
            id,
            titulo,
            ruta: PathBuf::new(),
            vista,
            avisos: vec![],
            leyendo: false,
            conversion: None,
            nota: None,
            cerrada: Arc::new(AtomicBool::new(false)),
            sello: None,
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
    }
    /// Note in the bar of the current tab.
    pub(super) fn anotar(&mut self, s: impl Into<String>) {
        if let Some(p) = self.pestanas.get_mut(self.actual) {
            p.nota = Some(s.into());
        }
    }

    /// Does what was answered, on the tab the question was about, even if another one is showing now.
    pub(super) fn responder(&mut self, a: Accion) -> Option<Orden2> {
        let p = self.pregunta.take()?;
        if let Some(id) = p.de.filter(|_| a != Accion::Cancelado) {
            let i = self.pestanas.iter().position(|p| p.id == id)?;
            if i != self.actual {
                self.elegir(i);
            }
        }
        self.hacer(a)
    }
    pub(super) fn guardar(&mut self, tras: Tras) -> Option<Orden2> {
        if !self.confirmar_celda(0, 0) {
            return None;
        }
        self.tras = tras;
        let p = self.pestanas.get(self.actual)?;
        if p.ruta.as_os_str().is_empty() {
            return self.guardar_como();
        }
        // A legacy .doc/.xls is not overwritten: offer the modern format.
        if crate::formatos::antigua(&p.ruta) {
            return self.guardar_como();
        }
        if !p.cambiado() {
            self.anotar("No hay cambios que guardar");
            return self.despues();
        }
        if sello(&p.ruta) != p.sello {
            let texto = if p.ruta.exists() { "Otro programa ha cambiado el archivo" } else { "El archivo ya no está en su sitio" };
            self.pregunta = Some(Pregunta {
                de: Some(p.id),
                texto: texto.into(),
                detalle: "Si lo sobrescribes se pierde lo que tenga ahora.".into(),
                botones: vec![("Sobrescribir", Accion::Sobrescribir), ("Guardar como…", Accion::GuardarComo), ("Cancelar", Accion::Cancelado)],
            });
            return None;
        }
        self.escribir_en(p.ruta.clone())
    }
    pub(super) fn guardar_como(&mut self) -> Option<Orden2> {
        if !self.confirmar_celda(0, 0) {
            return None;
        }
        self.pide_pdf = false;
        let p = self.pestanas.get(self.actual)?;
        if !matches!(p.vista, Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_)) || p.leyendo {
            return None;
        }
        let p = &self.pestanas[self.actual];
        let (nombre, carpeta) = sugerencia(p);
        Some(Orden2::GuardarComo { id: p.id, nombre, carpeta, pdf: false })
    }
    /// Answer from the save dialog.
    pub(super) fn guardar_en(&mut self, id: u64, ruta: PathBuf) -> Option<Orden2> {
        if let Some(o) = self.password_save_as(id, &ruta).or_else(|| self.password_plain_copy(id, &ruta)) {
            return o;
        }
        let i = self.pestanas.iter().position(|p| p.id == id)?;
        if i != self.actual {
            self.elegir(i);
        }
        let es_pdf = ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if std::mem::take(&mut self.pide_pdf) && !es_pdf {
            let mut n = ruta.into_os_string();
            n.push(".pdf");
            let ruta = PathBuf::from(n);
            if ruta.exists() {
                self.anotar(trf!("No se ha exportado: ya existe {}", ruta.file_name().unwrap_or_default().to_string_lossy()));
                return None;
            }
            return self.exportar_pdf(ruta);
        }
        let p = &self.pestanas[i];
        let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext == "pdf" {
            return self.exportar_pdf(ruta);
        }
        if matches!(p.vista, Vista::Laminas(_)) && (ext == "png" || ext == "svg") {
            return self.exportar_imagen(ruta);
        }
        let propia = p.ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let hoja = matches!(p.vista, Vista::Hoja(_));
        let laminas = matches!(p.vista, Vista::Laminas(_));
        let validas: &[&str] = match (hoja, propia.as_str()) {
            (false, "pptm" | "potx" | "potm" | "ppsx" | "ppsm") if laminas => &[],
            _ if matches!(&p.vista, Vista::Laminas(v) if v.es_dibujo()) => crate::formatos::DE_DIBUJO,
            _ if laminas => crate::formatos::DE_LAMINAS,
            // A workbook with macros can only be saved as one.
            (true, "xlsm" | "xltm" | "xltx") | (false, "docm" | "dotm" | "dotx") => &[],
            (true, _) => crate::formatos::DE_HOJA,
            (false, _) => crate::formatos::DE_TEXTO,
        };
        let mut ruta = ruta;
        let antigua = crate::formatos::antigua(Path::new(&format!("x.{propia}")));
        if ext.is_empty() || crate::formatos::antigua(&ruta) || ext != propia && !validas.contains(&ext.as_str()) {
            let e = if propia.is_empty() || antigua { validas[0].to_string() } else { propia.clone() };
            let mut n = ruta.into_os_string();
            n.push(format!(".{e}"));
            ruta = n.into();
            if ruta.exists() {
                self.anotar(trf!("No se ha guardado: ya existe {}", ruta.file_name().unwrap_or_default().to_string_lossy()));
                self.tras = Tras::Nada;
                return None;
            }
        }
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        if self.pestanas.iter().enumerate().any(|(j, p)| j != i && real(&p.ruta) == real(&ruta)) {
            self.anotar("No se ha guardado: ese archivo está abierto en otra pestaña");
            self.tras = Tras::Nada;
            return None;
        }
        self.escribir_en(ruta)
    }
    pub(super) fn escribir_en(&mut self, ruta: PathBuf) -> Option<Orden2> {
        let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let tras = std::mem::replace(&mut self.tras, Tras::Nada);
        if !self.poder_editar() {
            return None;
        }
        let salida = self.datos.salida.clone();
        let clave = self.take_pending_password();
        let p = self.pestanas.get_mut(self.actual)?;
        let clave = crate::encrypted::for_save(clave, p.password.as_ref(), &ruta).map_err(|e| p.nota = Some(trf!("No se ha guardado: {}", e))).ok()?;
        let mut perdidas = vec![];
        let r = (|| -> Result<bool, String> {
            let ooxml = match &mut p.vista {
                Vista::Hoja(v) => {
                    let e = p.editor.as_mut().ok_or("no hay nada que guardar")?;
                    if ext == "csv" && !e.es_csv() {
                        // A copy: the open workbook stays the one it was.
                        let b = super::importar::exportar(&v.libro, v.idx, &salida);
                        ooxml::guardar_atomico(&ruta, &b).map_err(|e| e.to_string())?;
                        return Ok(false);
                    }
                    if ext != "csv" && ext != "tsv" && e.es_csv() {
                        let antes = v.nombres();
                        e.a_excel(&mut v.libro)?;
                        v.tras_editar(&antes);
                    }
                    e.bytes(&v.libro)?
                }
                Vista::Word(v) => {
                    // Text or web page: a copy, and the document stays the one it was.
                    if let Some(b) = v.exportar(&ext, &p.titulo) {
                        ooxml::guardar_atomico(&ruta, &b?).map_err(|e| e.to_string())?;
                        return Ok(false);
                    }
                    v.bytes()?
                }
                Vista::Laminas(v) => v.bytes()?,
                _ => return Err("no hay nada que guardar".into()),
            };
            let b;
            (b, perdidas) = super::herramientas::propiedades::para_guardar(&ruta, &p.ruta, p.props.as_ref().map(|x| &x.0), ooxml)?;
            let b = crate::encrypted::seal(clave.as_ref(), b)?;
            ooxml::guardar_atomico(&ruta, &b).map_err(|e| e.to_string())?;
            Ok(true)
        })();
        let nombre = ruta.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match r {
            Ok(true) => {
                crate::recientes::apuntar(&ruta);
                p.sello = sello(&ruta);
                crate::encrypted::saved(&p.ruta, &ruta, clave.as_ref());
                p.password = clave;
                p.nota = Some(match crate::formatos::avisar_una_vez(&ruta, &perdidas) {
                    Some(a) => trf!("Guardado, aunque puede faltar algo: {}", a),
                    None => "Guardado".into(),
                });
                p.ruta = ruta;
                p.titulo = nombre;
                p.marcar_guardado();
                let id = p.id;
                self.olvidar_copia(id);
                self.resumen = None;
                self.tras = tras;
                self.despues()
            }
            Ok(false) => {
                let que = if matches!(p.vista, Vista::Word(_)) { "del documento" } else { "de esta hoja" };
                p.nota = Some(trf!("Copia {} guardada en {}", crate::idioma::tr(que), nombre));
                None
            }
            Err(e) => {
                p.nota = Some(trf!("No se ha guardado: {}", e));
                None
            }
        }
    }
    /// Carries on with what was being done before saving.
    fn despues(&mut self) -> Option<Orden2> {
        match std::mem::replace(&mut self.tras, Tras::Nada) {
            Tras::Nada => None,
            Tras::Cerrar => {
                self.cerrar(self.actual);
                None
            }
            Tras::Salir => self.salir(),
        }
    }
    /// Closes the tab, asking first if it has changes.
    pub(super) fn pedir_cerrar(&mut self, i: usize) {
        // A half-typed cell that is not valid stays in view so it can be fixed.
        if self.pestanas.get(i).is_some_and(|p| p.celda.is_some()) {
            self.elegir(i);
            if !self.confirmar_celda(0, 0) {
                return;
            }
        }
        if self.pestanas.get(i).is_some_and(|p| p.cambiado()) {
            self.elegir(i);
            self.preguntar_guardar(Accion::NoGuardar(Tras::Cerrar), Accion::GuardarY(Tras::Cerrar));
        } else {
            self.cerrar(i);
        }
    }
    fn preguntar_guardar(&mut self, no: Accion, si: Accion) {
        let Some(p) = self.pestanas.get(self.actual) else { return };
        let t = p.titulo.clone();
        self.pregunta = Some(Pregunta { de: Some(p.id), texto: trf!("¿Guardar los cambios de «{}»?", t), detalle: "Si no los guardas, se pierden.".into(), botones: vec![("Guardar", si), ("No guardar", no), ("Cancelar", Accion::Cancelado)] });
    }
    /// Quits if nothing is left unsaved; if something is, shows it and asks.
    pub fn salir(&mut self) -> Option<Orden2> {
        while let Some(i) = self.pestanas.iter().position(|p| p.celda.is_some()) {
            self.elegir(i);
            if !self.confirmar_celda(0, 0) {
                return None;
            }
        }
        match self.pestanas.iter().position(|p| p.cambiado()) {
            None => {
                self.terminar_recuperacion();
                Some(Orden2::Salir)
            }
            Some(i) => {
                self.elegir(i);
                self.preguntar_guardar(Accion::NoGuardar(Tras::Salir), Accion::GuardarY(Tras::Salir));
                None
            }
        }
    }
    pub(super) fn no_guardar(&mut self, t: Tras) -> Option<Orden2> {
        self.cerrar(self.actual);
        if t == Tras::Salir { self.salir() } else { None }
    }
    pub(super) fn sobrescribir(&mut self) -> Option<Orden2> {
        let r = self.pestanas.get(self.actual)?.ruta.clone();
        self.escribir_en(r)
    }
    /// Prepares the current tab for editing. If that is not possible, explains why.
    pub(super) fn poder_editar(&mut self) -> bool {
        let Some(p) = self.pestanas.get_mut(self.actual) else { return false };
        if p.leyendo {
            p.nota = Some("Espera a que termine de leerse para editar".into());
            return false;
        }
        match &p.vista {
            Vista::Hoja(v) => {
                if p.editor.is_some() {
                    return true;
                }
                if v.libro.hojas.iter().any(|h| h.incompleta) || v.libro.avisos.iter().any(|a| a.contains("cortado") || a.contains("no se pudieron leer")) {
                    p.nota = Some("El archivo no se ha podido leer entero: no se edita para no estropearlo".into());
                    return false;
                }
                // What was read and what is going to be edited must be the same thing.
                let antes = sello(&p.ruta);
                let b = crate::formatos::leer(&p.ruta).map(|x| x.0);
                if antes.is_none() || antes != p.sello || antes != sello(&p.ruta) {
                    self.anotar("El archivo ha cambiado: se vuelve a leer");
                    self.recargar();
                    return false;
                }
                let csv = clase(&p.ruta) == Clase::Csv;
                match b.map_err(|e| e.to_string()).and_then(|b| Editor::nuevo(b, csv).map_err(|e| e.to_string())) {
                    Ok(mut e) => {
                        if let Vista::Hoja(v) = &mut p.vista {
                            e.recibir_grafo(v.grafo.take());
                        }
                        p.editor = Some(e)
                    }
                    Err(e) => {
                        p.nota = Some(trf!("No se puede editar: {}", e));
                        return false;
                    }
                }
                true
            }
            Vista::Word(_) => match self.preparar_word() {
                Ok(()) => true,
                Err(e) => {
                    self.anotar(e);
                    false
                }
            },
            Vista::Laminas(_) => match self.preparar_laminas() {
                Ok(()) => true,
                Err(e) => {
                    self.anotar(e);
                    false
                }
            },
            _ => false,
        }
    }
}
impl Pestana {
    /// The current content, ready to be written to a file of the same type.
    pub(super) fn bytes(&mut self) -> Result<Vec<u8>, String> {
        match (&mut self.vista, &mut self.editor) {
            (Vista::Hoja(v), Some(e)) => e.bytes(&v.libro),
            (Vista::Word(v), _) => v.bytes(),
            (Vista::Laminas(v), _) => v.bytes(),
            _ => Err("no hay cambios".into()),
        }
    }
    /// Copy of what is on screen, with the unsaved changes.
    pub(super) fn copia_temporal(&mut self) -> Result<PathBuf, String> {
        let b = self.bytes()?;
        let d = libreoffice::carpeta_nueva().map_err(|e| e.to_string())?;
        // What we have is OOXML: LibreOffice reads it just as well without translating it.
        let r = d.join(crate::formatos::en_ooxml(&sugerencia(self).0.replace('/', "-")));
        std::fs::write(&r, b).map_err(|e| e.to_string())?;
        Ok(r)
    }
    pub(super) fn cambiado(&self) -> bool {
        self.props.as_ref().is_some_and(|x| x.1)
            || match &self.vista {
            Vista::Word(v) => v.cambiado(),
            Vista::Laminas(v) => v.cambiado(),
            _ => self.editor.as_ref().is_some_and(|e| e.cambiado()),
        }
    }
    fn marcar_guardado(&mut self) {
        if let Some(x) = &mut self.props {
            x.1 = false;
        }
        match &mut self.vista {
            Vista::Word(v) => v.marcar_guardado(),
            Vista::Laminas(v) => v.marcar_guardado(),
            _ => {
                if let Some(e) = &mut self.editor {
                    e.marcar_guardado()
                }
            }
        }
    }
}
