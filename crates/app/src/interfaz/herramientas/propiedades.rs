//! File > Properties: title, subject, author, keywords, comments and category, with the
//! dates and the statistics. Edits wait in the tab and are written with the next save, into
//! `docProps/core.xml` or `meta.xml` (see `ooxml::propiedades`).
use super::super::dialogo::{Contenido, Control, Dialogo};
use super::*;
use ooxml::propiedades::{self as props, Propiedades};
use ooxml::Paquete;

/// The fields, with their control ids.
const CAMPOS: [(u8, &str); 6] = [(1, "Título"), (2, "Asunto"), (3, "Autor"), (4, "Palabras clave"), (5, "Comentarios"), (6, "Categoría")];

struct Dialogo_ {
    antes: Propiedades,
    /// OpenDocument keeps no category.
    odf: bool,
    datos: Vec<String>,
}

fn valor(p: &Propiedades, id: u8) -> &str {
    match id {
        1 => &p.titulo,
        2 => &p.asunto,
        3 => &p.autor,
        4 => &p.palabras,
        5 => &p.comentarios,
        _ => &p.categoria,
    }
}
/// `2020-01-02T03:04:05Z` → `2020-01-02 03:04`.
fn fecha(s: &str) -> String {
    let s = s.trim().trim_end_matches('Z');
    let (d, h) = s.split_once('T').unwrap_or((s, ""));
    format!("{d} {}", h.get(..5).unwrap_or(h)).trim().to_string()
}

/// The properties a tab has now: its pending edits, or those of its file.
pub(in crate::interfaz) fn de_pestana(p: &Pestana) -> Propiedades {
    if let Some(x) = &p.props {
        return x.0.clone();
    }
    de_archivo(&p.ruta)
}
fn de_archivo(r: &Path) -> Propiedades {
    if r.as_os_str().is_empty() || crate::formatos::antigua(r) {
        return Propiedades::default();
    }
    if let Some(mut q) = crate::encrypted::plain_odf(r) {
        return props::leer(&mut q);
    }
    Paquete::abrir(r).map(|mut q| props::leer(&mut q)).unwrap_or_default()
}

/// What to write in `destino`: like `formatos::para_guardar`, with the properties. Those of an
/// OpenDocument file go on even if nobody touched them: the translation only carries a few.
pub(in crate::interfaz) fn para_guardar(destino: &Path, propio: &Path, pendientes: Option<&Propiedades>, ooxml: Vec<u8>) -> Result<(Vec<u8>, Vec<String>), String> {
    let era_odf = crate::formatos::odf(propio).is_some();
    let ext = destino.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let a_odf = matches!(ext.as_str(), "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg") || destino == propio && era_odf;
    let fuente = pendientes.cloned().or_else(|| era_odf.then(|| de_archivo(propio)));
    let mut avisos = vec![];
    let no_van = "las propiedades del documento no se han podido guardar";
    let ooxml = match &fuente {
        Some(p) => match props::poner_en_ooxml(ooxml.clone(), p) {
            Ok(b) => b,
            Err(_) => {
                avisos.push(no_van.to_string());
                ooxml
            }
        },
        None => ooxml,
    };
    // To OpenDocument: all of them, from the document itself if nothing else says.
    let para_odf = match (&fuente, a_odf) {
        (Some(p), true) => Some(p.clone()),
        (None, true) => Paquete::de_bytes(ooxml.clone()).ok().map(|mut q| props::leer(&mut q)),
        _ => None,
    };
    let (mut b, mut perdidas) = crate::formatos::para_guardar(destino, propio, ooxml)?;
    if let Some(p) = para_odf.filter(|_| odf::tipo(&b).is_some()) {
        match props::poner_en_odf(b.clone(), &p) {
            Ok(x) => b = x,
            Err(_) => avisos.push(no_van.to_string()),
        }
    }
    perdidas.extend(avisos);
    Ok((b, perdidas))
}

impl App {
    pub(in crate::interfaz) fn abrir_propiedades(&mut self) {
        let Some(p) = self.pestanas.get(self.actual) else { return };
        if !matches!(p.vista, Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_)) || p.leyendo {
            return;
        }
        let antes = de_pestana(p);
        let odf = crate::formatos::odf(&p.ruta).is_some();
        let mut datos = vec![];
        if !antes.creado.is_empty() {
            datos.push(trf!("Creado: {}", fecha(&antes.creado)));
        }
        if !antes.modificado.is_empty() {
            let por = if antes.ultimo.is_empty() { String::new() } else { trf!(" por {}", antes.ultimo) };
            datos.push(trf!("Modificado: {}", fecha(&antes.modificado)) + &por);
        }
        if let Ok(m) = std::fs::metadata(&p.ruta) {
            let kb = m.len().div_ceil(1024);
            datos.push(trf!("Tamaño: {} KB", kb) + "    " + &p.ruta.display().to_string());
        }
        let estad = match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) => {
                let paginas = if v.paginas.len() == 1 { crate::idioma::tr("1 página").to_string() } else { trf!("{} páginas", v.paginas.len()) };
                // Only the totals: a selection would change the count.
                v.recuento().filter(|r| !r.contains('/')).map_or(paginas.clone(), |r| format!("{paginas}, {r}"))
            }
            Some(Vista::Hoja(v)) => {
                let n = v.libro.hojas.len();
                let celdas = v.hoja().map_or(0, |h| h.num_celdas());
                let hojas = if n == 1 { crate::idioma::tr("1 hoja").to_string() } else { trf!("{} hojas", n) };
                format!("{hojas}, {}", trf!("{} celdas con datos en esta", celdas))
            }
            Some(Vista::Laminas(v)) => {
                let n = v.num();
                match (v.es_dibujo(), n) {
                    (true, 1) => crate::idioma::tr("1 página").to_string(),
                    (true, n) => trf!("{} páginas", n),
                    (false, 1) => crate::idioma::tr("1 diapositiva").to_string(),
                    (false, n) => trf!("{} diapositivas", n),
                }
            }
            _ => String::new(),
        };
        datos.push(trf!("Estadísticas: {}", estad));
        let campos = CAMPOS.iter().map(|(id, _)| (*id, valor(&antes, *id).to_string())).collect();
        self.abrir_dialogo(Box::new(Dialogo_ { antes, odf, datos }), campos, 1);
    }
}

impl Contenido for Dialogo_ {
    fn titulo(&self) -> String {
        crate::idioma::tr("Propiedades del documento").to_string()
    }
    fn ancho(&self) -> f32 {
        560.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut f: Vec<Vec<Control>> = CAMPOS
            .iter()
            .filter(|(id, _)| !(self.odf && *id == 6))
            .map(|(id, s)| vec![Control::Columna(130., vec![vec![Control::Rotulo(s.to_string())]]), Control::Campo { id: *id, ancho: 390. }])
            .collect();
        f.extend(self.datos.iter().map(|s| vec![Control::Tenue(s.clone())]));
        f.push(vec![Control::Tenue(crate::idioma::tr("Los cambios se guardan con el documento.").to_string())]);
        f
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let t = |id: u8| d.texto(id).trim().to_string();
        let nuevo = Propiedades { titulo: t(1), asunto: t(2), autor: t(3), palabras: t(4), comentarios: t(5), categoria: if self.odf { self.antes.categoria.clone() } else { t(6) }, ..self.antes.clone() };
        if nuevo == self.antes {
            return Ok(());
        }
        let p = app.pestanas.get_mut(app.actual).ok_or("no hay documento")?;
        p.props = Some(Box::new((nuevo, true)));
        p.nota = Some(crate::idioma::tr("Propiedades cambiadas: se guardan con el documento").to_string());
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::super::super::pruebas::Banco;
    use super::*;

    #[test]
    fn fechas() {
        assert_eq!(fecha("2020-01-02T03:04:05Z"), "2020-01-02 03:04");
        assert_eq!(fecha("2020-01-02"), "2020-01-02");
    }

    #[test]
    fn se_editan_y_se_guardan() {
        let d = std::env::temp_dir().join(format!("oficina-props-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        b.app.tecla(Tecla::Letra('h'), Mods::default(), Some("h"));
        b.app.abrir_propiedades();
        assert!(b.app.dialogo.is_some());
        b.pintar();
        for c in "Mi informe".chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
        // Tab to the keywords.
        for _ in 0..3 {
            b.app.tecla(Tecla::Tab, Mods::default(), None);
            b.pintar();
        }
        for c in "uno, dos".chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
        b.pintar();
        b.app.tecla(Tecla::Intro, Mods::default(), None);
        assert!(b.app.dialogo.is_none());
        let p = &b.app.pestanas[b.app.actual];
        assert!(p.cambiado());
        assert_eq!(p.props.as_ref().map(|x| x.0.titulo.as_str()), Some("Mi informe"));
        // Saved as DOCX and as ODT, they are in the file; saved again, they stay.
        for n in ["a.docx", "a.docx", "a.odt", "a.odt"] {
            let r = d.join(n);
            b.app.guardar_en(b.app.pestanas[b.app.actual].id, r.clone());
            let mut q = Paquete::abrir(&r).unwrap();
            let x = props::leer(&mut q);
            assert_eq!((x.titulo.as_str(), x.palabras.as_str()), ("Mi informe", "uno, dos"), "{n}");
            assert!(!b.app.pestanas[b.app.actual].cambiado(), "{n}");
        }
        // Reading it back, the dialog shows them.
        b.app.abrir_propiedades();
        assert_eq!(b.app.dialogo.as_ref().map(|d| d.texto(4).to_string()), Some("uno, dos".into()));
        b.app.tecla(Tecla::Esc, Mods::default(), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn opendocument_conserva_las_suyas() {
        let d = std::env::temp_dir().join(format!("oficina-props-odt-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut e = documento::edicion::Editor::en_blanco();
        let s = e.inicio();
        e.escribir((s, s), "Hola", &[]).unwrap();
        let odt = odf::texto::de_docx(&e.bytes().unwrap()).unwrap().bytes;
        let p = Propiedades { titulo: "T".into(), asunto: "S".into(), palabras: "k1, k2".into(), comentarios: "C".into(), ..Default::default() };
        let r = d.join("x.odt");
        std::fs::write(&r, props::poner_en_odf(odt, &p).unwrap()).unwrap();
        let mut b = Banco::nuevo();
        b.app.abrir(r.clone());
        b.esperar();
        b.app.tecla(Tecla::Letra('a'), Mods::default(), Some("a"));
        b.app.guardar_en(b.app.pestanas[b.app.actual].id, r.clone());
        let x = props::leer(&mut Paquete::abrir(&r).unwrap());
        assert_eq!((x.titulo, x.asunto, x.palabras, x.comentarios), ("T".into(), "S".into(), "k1, k2".into(), "C".into()));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
