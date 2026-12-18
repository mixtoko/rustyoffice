//! Export to PDF and print: the job done in another thread.
use super::compaginar::{self, Contenido};
use super::esquema::Esquema;
use super::imprenta::{Envio, Programas};
use super::*;
use std::collections::HashMap;

/// What is needed to lay out the pages in another thread.
pub(super) enum Origen {
    /// Ready pages and, for a workbook, each sheet's name and first page.
    Paginas(Arc<Vec<Pagina>>, Vec<(String, usize)>),
    Libro { libro: Libro, editado: bool, hojas: Vec<usize>, solo: Option<::hoja::Rango> },
}
/// Which source pages come out.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Eleccion {
    Todas,
    Lista(Vec<usize>),
    /// As typed by the user, from 1.
    Intervalo(String),
}
/// Where the PDF bookmarks come from.
pub(super) enum Marcas {
    Ninguna,
    /// Text headings: already placed, to be read from the file or, when editing, the styled paragraphs.
    Texto(Option<Esquema>, Option<PathBuf>, Vec<(u32, String)>),
    Hojas,
    Laminas,
}
pub(super) enum Destino {
    Archivo(PathBuf),
    /// To the system PDF viewer, to print from there.
    Visor,
    Impresora(Envio, Programas),
}
pub(super) struct Trabajo {
    pub origen: Origen,
    pub eleccion: Eleccion,
    pub contenido: Contenido,
    /// Notes of each slide.
    pub notas: Arc<Vec<String>>,
    pub marcas: Marcas,
    pub comentarios: bool,
    /// Outline in the PDF; `marcas` may still be read for the internal link targets.
    pub marcadores: bool,
    pub op: pdf::Opciones,
    pub destino: Destino,
}

impl App {
    /// Opens the PDF export options; the file is chosen afterwards.
    pub(super) fn pedir_pdf(&mut self) -> Option<Orden2> {
        self.confirmar_celda(0, 0);
        self.abrir_imprimir(super::imprimir::Modo::Pdf);
        None
    }
    /// The save dialog, for a PDF.
    pub(super) fn elegir_pdf(&mut self) -> Option<Orden2> {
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
    /// The plain job: every page (in a workbook, the visible sheets or the one in view).
    pub(super) fn trabajo_basico(&mut self, destino: Destino) -> Option<Trabajo> {
        let p = self.pestanas.get_mut(self.actual)?;
        let base = p.titulo.rsplit_once('.').map_or(p.titulo.as_str(), |x| x.0).to_string();
        let imprime = !matches!(destino, Destino::Archivo(_));
        let (origen, notas) = match &mut p.vista {
            Vista::Word(v) => (Origen::Paginas(Arc::new(v.paginas.clone()), vec![]), Arc::<Vec<String>>::default()),
            Vista::Laminas(v) => (Origen::Paginas(Arc::new(v.todas(&mut self.fuentes)), vec![]), Arc::new((0..v.num()).map(|i| v.notas_de(i)).collect())),
            Vista::Hoja(v) => {
                let visibles = (0..v.libro.hojas.len()).filter(|i| !v.libro.hojas[*i].oculta).collect();
                // When printing, only the sheet in view.
                let hojas = if imprime { vec![v.idx] } else { visibles };
                (Origen::Libro { libro: v.libro.clone(), editado: p.editor.is_some(), hojas, solo: None }, Arc::default())
            }
            _ => return None,
        };
        Some(Trabajo { origen, eleccion: Eleccion::Todas, contenido: Contenido::Paginas, notas, marcas: Marcas::Ninguna, comentarios: false, marcadores: false, op: pdf::Opciones::con_titulo(&base), destino })
    }
    /// Runs the job in another thread.
    pub(super) fn hacer_trabajo(&mut self, t: Trabajo) {
        let em = self.emisor.clone();
        let Some(p) = self.pestanas.get_mut(self.actual) else { return };
        if p.leyendo {
            p.nota = Some("Espera a que termine de leerse".into());
            return;
        }
        if p.conversion.is_some() {
            p.nota = Some("Espera a que termine el PDF anterior".into());
            return;
        }
        let c = Arc::new(AtomicBool::new(false));
        (p.conversion, p.nota, p.pdf) = (Some(c.clone()), None, true);
        let (id, archivo) = (p.id, p.titulo.clone());
        let hilo = move || {
            let imprime = matches!(t.destino, Destino::Visor);
            let a_lp = matches!(t.destino, Destino::Impresora(..));
            let r = catch_unwind(AssertUnwindSafe(|| componer(t, &archivo, &c))).unwrap_or_else(|_| Err("hay algo en el archivo que no se puede pasar a PDF".into()));
            if a_lp {
                em(Evento::Imprenta(super::imprimir::Aviso::Impreso(id, r)));
            } else {
                em(Evento::Pdf(id, r.map(|x| (x.0, x.1)), imprime));
            }
            crate::plataforma::soltar_memoria();
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(hilo).is_err() {
            p.conversion = None;
        }
    }
    pub(super) fn exportar_pdf(&mut self, ruta: PathBuf) -> Option<Orden2> {
        // With the dialog options, if they were just chosen for this tab.
        let id = self.pestanas.get(self.actual)?.id;
        let t = match self.imp.pendiente.take() {
            Some((i, mut t)) if i == id => {
                t.destino = Destino::Archivo(ruta);
                Some(t)
            }
            _ => self.trabajo_basico(Destino::Archivo(ruta)),
        };
        if let Some(t) = t {
            self.hacer_trabajo(t);
        }
        None
    }
    /// For the command line.
    pub fn exportar(&mut self, ruta: PathBuf) {
        if let Some(t) = self.trabajo_basico(Destino::Archivo(ruta)) {
            self.hacer_trabajo(t);
        }
    }
    /// Failure of the last export.
    pub fn resultado(&self) -> Result<(), String> {
        match self.pestanas.first().and_then(|p| p.nota.as_deref()) {
            Some(n) if n.starts_with("PDF: ") => Err(n[5..].to_string()),
            _ => Ok(()),
        }
    }
    pub(super) fn imprimir(&mut self) {
        self.confirmar_celda(0, 0);
        self.abrir_imprimir(super::imprimir::Modo::Imprimir);
    }
    pub(super) fn pdf_hecho(&mut self, id: u64, r: Result<(PathBuf, bool), String>, imprime: bool) {
        if let (true, Ok((f, _))) = (imprime, &r) {
            self.password_printed(id, f);
        }
        let Some(p) = self.pestanas.iter_mut().find(|p| p.id == id) else { return };
        p.conversion = None;
        p.nota = Some(match r {
            Ok((f, cortado)) => {
                let resto = if cortado { " (solo las primeras 3000 páginas)" } else { "" };
                if imprime {
                    match libreoffice::abrir_fuera(f.as_os_str()) {
                        Ok(()) => trf!("Abierto en el visor de PDF: imprime desde ahí{}", crate::idioma::tr(resto)),
                        Err(e) => e,
                    }
                } else {
                    trf!("Exportado a {}{}", f.file_name().unwrap_or_default().to_string_lossy(), crate::idioma::tr(resto))
                }
            }
            Err(e) => format!("PDF: {e}"),
        });
    }
}

/// First text of a page, to name its bookmark.
fn primer_texto(p: &Pagina) -> Option<String> {
    let t = p.textos.iter().map(|t| t.forma.texto.trim()).find(|t| !t.is_empty())?;
    Some(t.chars().take(80).collect())
}

/// Path of the PDF, whether it was truncated and, if printed, printer and job id.
pub(super) type Hecho = (PathBuf, bool, Option<(String, String)>);

pub(super) fn componer(t: Trabajo, archivo: &str, c: &AtomicBool) -> Result<Hecho, String> {
    let (fuente, hojas, cortado) = match t.origen {
        Origen::Paginas(p, h) => (p, h, false),
        Origen::Libro { libro, editado, hojas, solo } => {
            let nombres: Vec<String> = libro.hojas.iter().map(|h| h.nombre.clone()).collect();
            let (p, cortado, primeras) = VistaHoja::paginas_con(libro, editado, &hojas, archivo, &mut Fuentes::default(), c, solo);
            let h = primeras.into_iter().filter_map(|(i, k)| Some((nombres.get(i)?.clone(), k))).collect();
            (Arc::new(p), h, cortado)
        }
    };
    let n = fuente.len();
    let elegidas: Vec<usize> = match t.eleccion {
        Eleccion::Todas => (0..n).collect(),
        Eleccion::Lista(v) => v.into_iter().filter(|i| *i < n).collect(),
        Eleccion::Intervalo(s) => compaginar::intervalo(&s, n)?,
    };
    if elegidas.is_empty() && !c.load(Relaxed) {
        return Err("no hay nada que imprimir".into());
    }
    // Output page of each source page (its first appearance).
    let mut sale: HashMap<usize, usize> = HashMap::new();
    for (k, i) in elegidas.iter().enumerate() {
        sale.entry(*i).or_insert(t.contenido.donde(k));
    }
    let directas = t.contenido == Contenido::Paginas;
    let mut op = t.op;
    match t.marcas {
        Marcas::Ninguna => {}
        Marcas::Texto(listo, archivo, editado) => {
            let e = match (listo, archivo) {
                (Some(e), _) => e,
                (None, r) if !editado.is_empty() => super::esquema::de_editado(&editado, r.as_deref(), &fuente),
                (None, Some(r)) => std::fs::read(r).map_err(|e| e.to_string()).and_then(super::esquema::de_archivo).unwrap_or_default(),
                _ => Esquema::default(),
            };
            let poner = |p: usize, y: f32| if directas { sale.get(&p).map(|q| (*q, y)) } else { sale.get(&p).map(|q| (*q, 0.)) };
            if t.marcadores {
                op.marcadores = e.titulos.iter().filter_map(|a| poner(a.pagina, a.y).map(|(pagina, y)| pdf::Marcador { titulo: a.titulo.clone(), nivel: a.nivel, pagina, y })).collect();
            }
            op.destinos = e.destinos.into_iter().filter_map(|(k, (p, y))| Some((k, poner(p, y)?))).collect();
        }
        Marcas::Hojas => {
            op.marcadores = hojas.iter().filter_map(|(nombre, p)| {
                // The first chosen page of that sheet.
                let fin = hojas.iter().map(|h| h.1).filter(|q| q > p).min().unwrap_or(n);
                let q = (*p..fin).filter_map(|i| sale.get(&i)).min()?;
                Some(pdf::Marcador { titulo: nombre.clone(), nivel: 1, pagina: *q, y: 0. })
            }).collect();
        }
        Marcas::Laminas => {
            let contenido = t.contenido;
            op.marcadores = elegidas.iter().enumerate().map(|(k, i)| {
                let titulo = primer_texto(&fuente[*i]).map_or(format!("Diapositiva {}", i + 1), |s| format!("{}. {s}", i + 1));
                pdf::Marcador { titulo, nivel: 1, pagina: contenido.donde(k), y: 0. }
            }).collect();
        }
    }
    if t.comentarios && directas {
        // One note per comment, where it starts, signed by its author.
        op.notas = elegidas.iter().enumerate().flat_map(|(k, i)| fuente[*i].globos.iter().map(move |g| {
            let c = &g.datos;
            let texto = if c.autor.trim().is_empty() { c.texto.clone() } else { format!("{}: {}", c.autor.trim(), c.texto) };
            pdf::Nota { pagina: k, caja: [g.x, g.y, 14., g.h.max(14.)], texto }
        })).collect();
    }
    // Pages are only copied when they do not all come out as they are.
    let todas_tal_cual = directas && elegidas.len() == n && elegidas.iter().enumerate().all(|(k, i)| k == *i);
    let hechas: Vec<Pagina>;
    let paginas: &[Pagina] = if todas_tal_cual {
        &fuente
    } else {
        let mut f = Fuentes::default();
        hechas = (0..t.contenido.cuantas(elegidas.len())).filter_map(|i| compaginar::salida(&fuente, &t.notas, &elegidas, t.contenido, i, &mut f)).collect();
        &hechas
    };
    let b = pdf::crear_con(paginas, &op, c).filter(|_| !c.load(Relaxed)).ok_or("cancelado")?;
    let base = archivo.rsplit_once('.').map_or(archivo, |x| x.0);
    let ruta = match &t.destino {
        Destino::Archivo(r) => r.clone(),
        _ => libreoffice::carpeta_nueva().map_err(|e| e.to_string())?.join(format!("{}.pdf", base.replace('/', "-"))),
    };
    ooxml::guardar_atomico(&ruta, &b).map_err(|e| trf!("no se ha guardado: {}", e))?;
    let enviado = match &t.destino {
        Destino::Impresora(e, prog) => {
            let r = prog.enviar(e, &ruta);
            // CUPS already has its own copy.
            let _ = std::fs::remove_file(&ruta);
            Some((e.impresora.clone(), r?))
        }
        _ => None,
    };
    Ok((ruta, cortado, enviado))
}
