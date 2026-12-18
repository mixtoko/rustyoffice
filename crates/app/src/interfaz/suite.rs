//! What depends on the component: what is opened here, the new document and the recent files.
use super::*;
use crate::componente::Componente;
use crate::{recientes, reparto};

#[derive(Default)]
pub struct Suite {
    pub componente: Componente,
    /// What the recent files menu shows, in order.
    recientes: Vec<PathBuf>,
}

/// How many recent files fit in a component's menu.
const EN_MENU: usize = 12;

impl App {
    /// Takes care of anything other than opening a file here: the new document requested
    /// by another program and the files of another component.
    pub(super) fn desviar(&mut self, ruta: &Path) -> bool {
        if ruta.as_os_str() == reparto::NUEVO {
            self.nuevo_propio();
            return true;
        }
        if ruta.as_os_str() == reparto::PLANTILLAS {
            self.abrir_plantillas_todas();
            return true;
        }
        let propio = self.suite.componente;
        if propio == Componente::Oficina {
            return false;
        }
        match Componente::de_ruta(ruta) {
            Some(c) if c != propio => {
                let v = vec![std::path::absolute(ruta).unwrap_or(ruta.to_path_buf())];
                // May take a while if the other window does not respond.
                std::thread::spawn(move || {
                    if let Err(e) = reparto::pasar(c, v) {
                        eprintln!("{}: {e}", propio.id());
                    }
                });
                true
            }
            _ => false,
        }
    }
    /// Blank document of the component's type.
    pub(super) fn nuevo_propio(&mut self) {
        match self.suite.componente {
            Componente::Folio => self.nuevo_documento(),
            Componente::Abaco => self.nuevo_libro(),
            Componente::Proyector => self.nueva_presentacion(),
            Componente::Trazo => self.nuevo_dibujo(),
            Componente::Oficina => {}
        }
    }
    /// The first thing in the file menu.
    pub(super) fn opciones_nuevo(&self) -> Vec<barra::Opcion> {
        match self.suite.componente {
            Componente::Oficina => vec![op("Nuevo libro", "", Accion::Nuevo), op("Nuevo documento", "", Accion::NuevoWord), op("Nueva presentación", "", Accion::Proyector(super::proyector::Op::NuevaPresentacion)), op("Nuevo dibujo", "", Accion::Proyector(super::proyector::Op::Dibujo(super::proyector::OpD::Nuevo))), op("Abrir…", "Ctrl+O", Accion::Abrir)],
            c => vec![op(c.ficha().nuevo, "Ctrl+Mayús+N", Accion::NuevoPropio), op("Abrir…", "Ctrl+O", Accion::Abrir), op("Recientes", "›", Accion::MenuRecientes(false))],
        }
    }
    /// Title, explanation and buttons of the empty window.
    pub(super) fn bienvenida(&self) -> (String, String, Vec<(&'static str, Accion)>) {
        let c = self.suite.componente;
        let que = match c {
            Componente::Oficina => {
                let v = vec![("Abrir archivo", Accion::Abrir), ("Nuevo libro", Accion::Nuevo), ("Nuevo documento", Accion::NuevoWord), ("Nueva presentación", Accion::Proyector(super::proyector::Op::NuevaPresentacion))];
                return ("Abre un Word, un Excel o un PowerPoint".into(), "Pulsa Ctrl+O, arrastra aquí tus archivos o crea uno nuevo desde Archivo".into(), v);
            }
            Componente::Folio => "un texto",
            Componente::Abaco => "una hoja de cálculo",
            Componente::Proyector => "una presentación",
            Componente::Trazo => "un dibujo",
        };
        let mut v = vec![("Abrir archivo", Accion::Abrir)];
        if c.ficha().crea {
            v.push((c.ficha().nuevo, Accion::NuevoPropio));
        }
        v.push(("Recientes", Accion::MenuRecientes(true)));
        let detalle = if c.ficha().crea { "Pulsa Ctrl+O, arrastra aquí tus archivos o crea uno nuevo con Ctrl+Mayús+N" } else { "Pulsa Ctrl+O o arrastra aquí tus archivos" };
        (trf!("Abre {}", crate::idioma::tr(que)), detalle.into(), v)
    }
    pub(super) fn orden_suite(&mut self, a: Accion) -> Option<Orden2> {
        match a {
            Accion::NuevoPropio => self.nuevo_propio(),
            Accion::MenuRecientes(boton) => self.menu_recientes(boton),
            Accion::Reciente(i) => {
                if let Some(p) = self.suite.recientes.get(i as usize).cloned() {
                    self.abrir(p);
                }
            }
            _ => {}
        }
        None
    }
    fn menu_recientes(&mut self, boton: bool) {
        let c = self.suite.componente;
        // Only by extension: opening each file to look inside it would delay the menu.
        self.suite.recientes = recientes::leer().into_iter().map(|r| r.ruta).filter(|p| Componente::de_extension(p) == Some(c)).take(EN_MENU).collect();
        let mut v: Vec<barra::Opcion> = self
            .suite
            .recientes
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let nombre = p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
                op(format!("{nombre}   {}", corto(&recientes::carpeta(p), 40)), "", Accion::Reciente(i as u8))
            })
            .collect();
        if v.is_empty() {
            v.push(op("No hay documentos recientes", "", Accion::CerrarMenu));
        }
        // From the button of the empty window, below it; from the menu, in its place.
        let (x, y) = match self.zonas.iter().find(|z| boton && z.1 == Accion::MenuRecientes(true)) {
            Some(z) => (z.0[0], z.0[1] + z.0[3] + 1.),
            None => self.pos_menu,
        };
        self.abrir_menu(x, y, v);
    }
}

/// Shortens it to `n` letters by cutting from the start, which says the least.
fn corto(s: &str, n: usize) -> String {
    let k = s.chars().count();
    if k <= n {
        return s.to_string();
    }
    format!("…{}", s.chars().skip(k - n + 1).collect::<String>())
}

#[cfg(test)]
mod pruebas {
    use super::super::pruebas::Banco;
    use super::*;

    fn banco(c: Componente) -> Banco {
        let mut b = Banco::nuevo();
        b.app.suite.componente = c;
        b
    }
    #[test]
    fn nuevo_segun_el_componente() {
        let mut b = banco(Componente::Folio);
        b.app.abrir(reparto::NUEVO.into());
        assert!(matches!(b.app.vista(), Some(Vista::Word(_))));
        let mut b = banco(Componente::Abaco);
        b.app.tecla(Tecla::Letra('n'), Mods { ctrl: true, mayus: true, alt: false }, None);
        assert!(matches!(b.app.vista(), Some(Vista::Hoja(_))));
        assert_eq!(b.app.titulo(), "Libro 1 — RustyCalc");
        // Ctrl+N is still bold.
        b.tecla(Tecla::Letra('n'), true);
        assert_eq!(b.app.pestanas.len(), 1);
        // Presentations too, from the editable blank template.
        let mut b = banco(Componente::Proyector);
        b.app.abrir(reparto::NUEVO.into());
        assert!(matches!(b.app.vista(), Some(Vista::Laminas(_))));
        assert_eq!(b.app.titulo(), "Presentación 1 — RustyImpress");
    }
    #[test]
    fn lo_ajeno_va_a_su_componente() {
        let mut b = banco(Componente::Folio);
        b.app.abrir("/no/existe/cuentas-ajenas.xlsx".into());
        b.app.abrir("/no/existe/carta.odt".into());
        assert_eq!(b.app.pestanas.len(), 1, "el .odt es de los textos");
        b.esperar();
        assert_eq!(b.app.titulo(), "carta.odt — RustyWriter");
        // The hand-off runs in another thread.
        // By name: on Windows the path gets a drive.
        let pasado = || reparto::PASADOS.lock().unwrap().iter().any(|(c, v)| *c == Componente::Abaco && v.len() == 1 && v[0].ends_with("cuentas-ajenas.xlsx"));
        let t = std::time::Instant::now();
        while !pasado() && t.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(pasado());
        // Without a component (screenshots, PDF) everything is opened here.
        let mut b = banco(Componente::Oficina);
        b.app.abrir("/no/existe/cuentas.xlsx".into());
        assert_eq!(b.app.pestanas.len(), 1);
    }
    #[test]
    fn menu_de_archivo_y_ventana_vacia() {
        let b = banco(Componente::Abaco);
        let v = b.app.opciones_nuevo();
        assert_eq!(v[0].texto, "Nueva hoja");
        assert_eq!(v[0].atajo, "Ctrl+Mayús+N");
        assert!(v.iter().any(|o| o.orden == Some(Accion::MenuRecientes(false))));
        let (t, _, botones) = b.app.bienvenida();
        assert_eq!(t, "Abre una hoja de cálculo");
        assert_eq!(botones.len(), 3);
        let (_, _, botones) = banco(Componente::Proyector).app.bienvenida();
        assert!(botones.iter().any(|b| b.1 == Accion::NuevoPropio));
        assert_eq!(banco(Componente::Proyector).app.titulo(), "RustyImpress");
    }
    #[test]
    fn recortes() {
        assert_eq!(corto("abc", 5), "abc");
        assert_eq!(corto("~/una/carpeta/larga", 8), "…a/larga");
    }
}
