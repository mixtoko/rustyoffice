//! Recuperación automática: copia cada pocos minutos lo que no se ha guardado y, al arrancar
//! tras un cierre inesperado, ofrece recuperarlo.
//!
//! El reloj solo se arma cuando hay cambios sin copiar: en reposo no despierta la CPU. La copia
//! (pasar el documento a bytes) se hace en la interfaz, pero solo cuando el usuario lleva un rato
//! sin tocar nada; escribirla en disco va en otro hilo.
use super::comun::{Dialogo, Op};
use super::*;
use crate::recuperacion::{Almacen, Huerfana, Info};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Sin tocar nada durante este rato, se puede copiar sin molestar.
const REPOSO: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Recup {
    /// Sin almacén no se copia nada (pruebas, `--captura`, `--pdf`).
    pub almacen: Option<Almacen>,
    /// Versión copiada de cada pestaña.
    copiadas: HashMap<u64, u64>,
    armado: bool,
    /// Último dibujo: hay alguien usando la aplicación.
    pub actividad: Option<Instant>,
    /// Lo que tardó la última copia en pasarse a bytes.
    pub ultima: Option<Duration>,
}

fn version(p: &Pestana) -> Option<u64> {
    match &p.vista {
        Vista::Word(v) => v.version(),
        Vista::Hoja(_) => p.editor.as_ref().map(|e| e.version()),
        // Not while a text box or the notes are being typed: copying would close them.
        Vista::Laminas(v) if v.texto.is_none() && v.notas_campo.is_none() => v.editor.as_ref().map(|e| e.version_actual()),
        _ => None,
    }
}
/// Extensión de la copia: dice cómo volver a leerla.
fn ext_copia(p: &Pestana) -> String {
    let e = p.ruta.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let e = match &p.vista {
        Vista::Word(_) if matches!(e.as_str(), "docm" | "dotx" | "dotm") => &e,
        Vista::Word(_) => "docx",
        Vista::Hoja(_) if p.editor.as_ref().is_some_and(|e| e.es_csv()) => "csv",
        Vista::Hoja(_) if matches!(e.as_str(), "xlsm" | "xltx" | "xltm") => &e,
        Vista::Laminas(v) if v.es_dibujo() => "odg",
        Vista::Laminas(_) if matches!(e.as_str(), "pptm" | "potx" | "potm" | "ppsx" | "ppsm") => &e,
        Vista::Laminas(_) => "pptx",
        _ => "xlsx",
    };
    e.to_string()
}
/// «hoy a las 10:32», «ayer a las…» o «el 17-12-2026 a las…».
fn cuando(s: u64) -> String {
    let local = |s: u64| s as i64 + ooxml::desfase_local(s as i64);
    let (l, hoy) = (local(s), local(crate::recuperacion::ahora()));
    let hora = format!("{:02}:{:02}", l.rem_euclid(86_400) / 3600, l.rem_euclid(3600) / 60);
    match hoy.div_euclid(86_400) - l.div_euclid(86_400) {
        0 => format!("de hoy a las {hora}"),
        1 => format!("de ayer a las {hora}"),
        _ => {
            let (a, m, d) = crate::plantillas::civil(l.div_euclid(86_400));
            format!("del {d}-{m}-{a} a las {hora}")
        }
    }
}

impl App {
    /// Activa las copias de recuperación y busca las de una sesión que se cerró mal.
    pub fn iniciar_recuperacion(&mut self) {
        if let Some(a) = Almacen::por_defecto() {
            self.iniciar_recuperacion_con(a);
        }
    }
    pub(crate) fn iniciar_recuperacion_con(&mut self, a: Almacen) {
        // Each component offers its own documents; a window without one, all of them.
        let propio = match self.suite.componente {
            crate::componente::Componente::Folio => Some(crate::plantillas::Tipo::Folio),
            crate::componente::Componente::Abaco => Some(crate::plantillas::Tipo::Abaco),
            crate::componente::Componente::Proyector => Some(crate::plantillas::Tipo::Proyector),
            crate::componente::Componente::Oficina | crate::componente::Componente::Trazo => None,
        };
        // A drawing's copy is its PPTX tagged `odg`: only RustyDraw and the launcher offer it.
        let dibujo = self.suite.componente == crate::componente::Componente::Trazo;
        let tipo = |e: &str| if e == "csv" { Some(crate::plantillas::Tipo::Abaco) } else { crate::plantillas::Tipo::de_ext(e) };
        let h: Vec<Huerfana> = a.huerfanas().into_iter().filter(|h| if dibujo { h.info.ext == "odg" } else { propio.is_none() || tipo(&h.info.ext) == propio }).collect();
        self.comun.recup.almacen = Some(a);
        if !h.is_empty() {
            self.comun.dialogo = Some(Dialogo::Recuperar(h));
        }
    }
    /// Necesita copia nueva, o quitar la que tiene.
    fn pendiente(&self, p: &Pestana) -> bool {
        let r = &self.comun.recup;
        let Some(a) = &r.almacen else { return false };
        if p.leyendo {
            return false;
        }
        if p.cambiado() {
            version(p) != r.copiadas.get(&p.id).copied()
        } else {
            a.tiene(p.id)
        }
    }
    /// Tras cada dibujo: si hay cambios sin copiar, arma el reloj.
    pub(super) fn vigilar_recuperacion(&mut self) {
        let r = &mut self.comun.recup;
        if r.almacen.is_none() {
            return;
        }
        r.actividad = Some(Instant::now());
        if r.armado || !self.pestanas.iter().any(|p| self.pendiente(p)) {
            return;
        }
        let a = crate::ajustes::actuales();
        let m = match a.minutos() {
            0 if !a.guardar_auto() => return,
            0 => crate::ajustes::MINUTOS_DEFECTO,
            m => m,
        };
        self.armar(Duration::from_secs(u64::from(m) * 60));
    }
    fn armar(&mut self, espera: Duration) {
        let em = self.emisor.clone();
        let h = std::thread::Builder::new().name("reloj".into()).stack_size(64 << 10).spawn(move || {
            std::thread::sleep(espera);
            em(Evento::Recuperar);
        });
        self.comun.recup.armado = h.is_ok();
    }
    /// Ha sonado el reloj: copia (o guarda) un documento, y sigue con el siguiente si hay más.
    pub(super) fn recuperacion_tick(&mut self) {
        self.comun.recup.armado = false;
        if self.comun.recup.almacen.is_none() {
            return;
        }
        // Con el usuario a mitad de algo, se espera a que pare.
        let ocupado = self.pregunta.is_some() || self.menu.is_some() || self.arrastre != Arrastre::No;
        if ocupado || self.comun.recup.actividad.is_some_and(|t| t.elapsed() < REPOSO) {
            return self.armar(REPOSO);
        }
        let Some(i) = self.pestanas.iter().position(|p| self.pendiente(p)) else { return };
        self.copiar_pestana(i);
        if self.pestanas.iter().any(|p| self.pendiente(p)) {
            // Lo que el usuario haya hecho mientras tanto va antes en la cola.
            self.armar(Duration::ZERO);
        }
    }
    fn copiar_pestana(&mut self, i: usize) {
        let p = &self.pestanas[i];
        let id = p.id;
        if !p.cambiado() {
            return self.olvidar_copia(id);
        }
        let con_nombre = !p.ruta.as_os_str().is_empty() && p.celda.is_none() && matches!(p.vista, Vista::Hoja(_) | Vista::Word(_) | Vista::Laminas(_));
        if con_nombre && crate::ajustes::guardar_automatico() && sello(&p.ruta) == p.sello {
            let (antes, ruta) = (self.actual, p.ruta.clone());
            self.actual = i;
            self.escribir_en(ruta);
            self.actual = antes;
            if self.pestanas.get(i).is_some_and(|p| p.id == id && !p.cambiado()) {
                return;
            }
        }
        let p = &mut self.pestanas[i];
        let v = version(p);
        let t = Instant::now();
        let b = p.bytes();
        self.comun.recup.ultima = Some(t.elapsed());
        let info = Info { ruta: p.ruta.clone(), titulo: p.titulo.clone(), ext: ext_copia(p), fecha: crate::recuperacion::ahora(), sello: p.sello };
        // Si no se puede, se espera al próximo cambio: nunca en bucle.
        self.comun.recup.copiadas.insert(id, v.unwrap_or(0));
        match (b, self.comun.recup.almacen.as_mut()) {
            (Ok(b), Some(a)) => a.guardar(id, info, b),
            (Err(e), _) => self.pestanas[i].nota = Some(format!("No se ha podido hacer la copia de recuperación: {e}")),
            _ => {}
        }
    }
    /// El documento se ha guardado o cerrado: su copia sobra.
    pub(super) fn olvidar_copia(&mut self, id: u64) {
        let r = &mut self.comun.recup;
        r.copiadas.remove(&id);
        if let Some(a) = &mut r.almacen {
            a.borrar(id);
        }
    }
    /// Cierre normal: no queda ninguna copia.
    pub(super) fn terminar_recuperacion(&mut self) {
        if let Some(a) = &mut self.comun.recup.almacen {
            a.terminar();
        }
        self.comun.recup.copiadas.clear();
    }

    pub(super) fn responder_recuperacion(&mut self, o: Op) -> Option<Orden2> {
        let Some(Dialogo::Recuperar(v)) = &self.comun.dialogo else { return None };
        let todas = v.clone();
        let (quitar, orden): (Vec<usize>, Option<Orden2>) = match o {
            Op::Recuperar(i) | Op::GuardarEn(i) => {
                let h = todas.get(i as usize)?;
                let otra = matches!(o, Op::GuardarEn(_));
                match self.recuperar(h, otra) {
                    Ok(()) => (vec![i as usize], if otra { self.guardar_como() } else { None }),
                    Err(e) => {
                        self.anotar(format!("No se ha recuperado «{}»: {e}", h.info.titulo));
                        (vec![], None)
                    }
                }
            }
            Op::Descartar(i) => {
                let h = todas.get(i as usize)?;
                if let Some(a) = &self.comun.recup.almacen {
                    a.descartar(h);
                }
                (vec![i as usize], None)
            }
            Op::RecuperarTodo => {
                let mut mal = vec![];
                for h in &todas {
                    if let Err(e) = self.recuperar(h, false) {
                        mal.push(format!("«{}»: {e}", h.info.titulo));
                    }
                }
                if !mal.is_empty() {
                    self.anotar(format!("No se ha recuperado {}", mal.join(", ")));
                }
                ((0..todas.len()).collect(), None)
            }
            Op::DescartarTodo => {
                if let Some(a) = &self.comun.recup.almacen {
                    todas.iter().for_each(|h| a.descartar(h));
                }
                ((0..todas.len()).collect(), None)
            }
            _ => ((0..todas.len()).collect(), None),
        };
        if let Some(Dialogo::Recuperar(v)) = &mut self.comun.dialogo {
            let mut k = 0;
            v.retain(|_| {
                k += 1;
                !quitar.contains(&(k - 1))
            });
            if v.is_empty() {
                self.comun.dialogo = None;
            }
        }
        orden
    }
    /// Abre la copia como documento con cambios sin guardar, apuntando a su archivo original
    /// (o sin nombre, para guardarla en otra parte).
    fn recuperar(&mut self, h: &Huerfana, otra_parte: bool) -> Result<(), String> {
        let b = Almacen::leer(h)?;
        let titulo = if otra_parte || h.info.ruta.as_os_str().is_empty() {
            self.titulo_libre(h.info.titulo.rsplit_once('.').map_or(h.info.titulo.as_str(), |x| x.0))
        } else {
            h.info.titulo.clone()
        };
        let id = self.pestana_de_bytes(titulo, &h.info.ext, b)?;
        let i = self.pestanas.iter().position(|p| p.id == id).ok_or("no se ha abierto")?;
        // Desde ahora es de esta sesión: nadie más la ofrecerá, y sigue protegida hasta que se guarde.
        let r = self.comun.recup.almacen.as_mut().ok_or("sin carpeta de recuperación").and_then(|a| a.adoptar(h, id).map_err(|_| "otra ventana ya la ha recuperado"));
        if let Err(e) = r {
            self.cerrar(i);
            return Err(e.into());
        }
        let p = &mut self.pestanas[i];
        if !otra_parte && !h.info.ruta.as_os_str().is_empty() {
            p.ruta = h.info.ruta.clone();
            // Si el original cambió después de la copia, guardar preguntará antes de pisarlo.
            p.sello = h.info.sello;
        }
        match &mut p.vista {
            Vista::Word(v) => v.sin_guardar(),
            Vista::Laminas(v) => {
                if let Some(e) = &mut v.editor {
                    e.sin_guardar()
                }
            }
            _ => {
                if let Some(e) = &mut p.editor {
                    e.sin_guardar()
                }
            }
        }
        p.nota = Some(format!("Recuperado de la copia {}: revísalo y guárdalo", cuando(h.info.fecha)));
        let v = version(p).unwrap_or(0);
        self.comun.recup.copiadas.insert(id, v);
        Ok(())
    }

    pub(super) fn pintar_recuperacion(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(Dialogo::Recuperar(v)) = &self.comun.dialogo else { return };
        const FILA: f32 = 58.;
        let n = v.len();
        let caben = (((ah - 190.) / FILA).floor().max(1.) as usize).min(6);
        let filas: Vec<(String, String, String)> = v
            .iter()
            .take(caben)
            .map(|h| {
                let donde = if h.info.ruta.as_os_str().is_empty() { "Documento nuevo, nunca guardado".to_string() } else { h.info.ruta.display().to_string() };
                (h.info.titulo.clone(), donde, format!("copia {}", cuando(h.info.fecha)))
            })
            .collect();
        let w = 700f32.min(aw - 16.);
        let alto = 150. + filas.len() as f32 * FILA + if n > caben { 22. } else { 0. };
        let (x, y) = self.marco_dialogo(o, aw, ah, w, alto, "Recuperar documentos", t);
        let aviso = format!("{} no se cerró bien. Tenías estos cambios sin guardar:", self.suite.componente.nombre());
        self.rotulo(o, &aviso, x + 20., y + 56., TAM, t.tenue, false);
        let negrita = self.fuentes.buscar("Carlito", true, false);
        for (i, (titulo, donde, fecha)) in filas.iter().enumerate() {
            let y0 = y + 72. + i as f32 * FILA;
            o.push(Orden::Rect { x: x + 12., y: y0 + FILA - 1., w: w - 24., h: 1. / self.e, color: t.linea });
            let mut bx = x + w - 20.;
            for (s, a) in [("Descartar", Op::Descartar(i as u16)), ("Guardar en…", Op::GuardarEn(i as u16)), ("Recuperar", Op::Recuperar(i as u16))] {
                bx -= self.ancho(s, TAM, false) + 28.;
                self.boton_dialogo(o, s, bx, y0 + 14., false, Accion::Comun(a), t);
                bx -= 6.;
            }
            let ancho = (bx - x - 30.).max(20.);
            let forma = self.fuentes.formar(&negrita, titulo);
            o.push(Orden::Recorte { x: x + 20., y: y0, w: ancho, h: FILA });
            o.push(Orden::Texto { x: x + 20., y: y0 + 20., tam: TAM, color: t.texto, forma, giro: 0. });
            o.push(Orden::FinRecorte);
            self.recortado(o, donde, x + 20., y0 + 34., ancho, 12.5, t.tenue);
            self.recortado(o, fecha, x + 20., y0 + 49., ancho, 12.5, t.tenue);
        }
        if n > caben {
            self.rotulo(o, &format!("y {} más: aparecerán al recuperar o descartar estos", n - caben), x + 20., y + 72. + caben as f32 * FILA + 10., 13., t.tenue, false);
        }
        let yb = y + alto - 46.;
        let mut bx = x + w - 20.;
        for (s, a, p) in [("Más tarde", Op::MasTarde, false), ("Descartar todos", Op::DescartarTodo, false), ("Recuperar todos", Op::RecuperarTodo, true)] {
            bx -= self.ancho(s, TAM, false) + 28.;
            self.boton_dialogo(o, s, bx, yb, p, Accion::Comun(a), t);
            bx -= 8.;
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::super::pruebas::Banco;
    use super::*;

    fn carpeta(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oficina-ui-recup-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    fn tic(b: &mut Banco) {
        b.app.comun.recup.actividad = None;
        b.app.evento(Evento::Recuperar);
        b.app.comun.recup.almacen.as_mut().unwrap().esperar(Duration::from_secs(5));
    }
    fn copias(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn copia_solo_lo_cambiado_y_la_borra_al_cerrar() {
        let d = carpeta("cerrar");
        let mut b = Banco::nuevo();
        b.app.iniciar_recuperacion_con(Almacen::nuevo(d.clone()));
        b.app.nuevo_documento();
        b.pintar();
        // Sin cambios no hay nada que copiar ni reloj.
        assert!(!b.app.comun.recup.armado);
        tic(&mut b);
        assert!(copias(&d).is_empty());
        b.app.tecla(Tecla::Letra('h'), Mods::default(), Some("hola"));
        b.pintar();
        assert!(b.app.comun.recup.armado, "un cambio arma el reloj");
        // Con el usuario tecleando se espera.
        b.app.evento(Evento::Recuperar);
        assert!(copias(&d).is_empty());
        tic(&mut b);
        let pid = std::process::id();
        let id = b.app.pestanas[0].id;
        assert_eq!(copias(&d), [format!("{pid}-{id}.docx"), format!("{pid}-{id}.info"), format!("sesion-{pid}")]);
        let antes = std::fs::metadata(d.join(format!("{pid}-{id}.docx"))).unwrap().modified().unwrap();
        // Sin más cambios no se vuelve a copiar ni se arma.
        b.pintar();
        assert!(!b.app.comun.recup.armado);
        assert!(b.app.comun.recup.ultima.is_some());
        // Cerrar sin guardar la borra.
        b.app.pedir_cerrar(0);
        b.app.hacer(Accion::NoGuardar(Tras::Cerrar));
        b.app.comun.recup.almacen.as_mut().unwrap().esperar(Duration::from_secs(5));
        assert!(copias(&d).is_empty(), "{:?}", copias(&d));
        let _ = antes;
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn guardar_borra_la_copia_y_salir_no_deja_nada() {
        let d = carpeta("guardar");
        let mut b = Banco::nuevo();
        b.app.iniciar_recuperacion_con(Almacen::nuevo(d.clone()));
        b.app.nuevo_libro();
        b.app.nuevo_documento();
        b.app.tecla(Tecla::Letra('a'), Mods::default(), Some("a"));
        b.app.elegir(0);
        b.app.tecla(Tecla::Letra('7'), Mods::default(), Some("7"));
        b.app.tecla(Tecla::Intro, Mods::default(), None);
        b.pintar();
        tic(&mut b);
        tic(&mut b);
        assert_eq!(copias(&d).len(), 5, "{:?}", copias(&d));
        // Guardar la hoja quita su copia.
        let f = d.join("libro.xlsx");
        let id = b.app.pestanas[0].id;
        b.app.guardar_en(id, f.clone());
        assert!(!b.app.pestanas[0].cambiado());
        b.app.comun.recup.almacen.as_mut().unwrap().esperar(Duration::from_secs(5));
        assert_eq!(copias(&d).len(), 4, "{:?}", copias(&d));
        // Salir con el documento descartado no deja nada de la sesión.
        b.app.elegir(1);
        b.app.hacer(Accion::NoGuardar(Tras::Salir));
        assert_eq!(b.app.salir(), Some(Orden2::Salir));
        assert_eq!(copias(&d), ["libro.xlsx"]);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn cierre_inesperado_y_recuperar() {
        let d = carpeta("recuperar");
        std::fs::create_dir_all(&d).unwrap();
        let original = d.join("carta.docx");
        // Sesión que se corta sin cerrar: su proceso ya no existe.
        let muerto = {
            let mut h = std::process::Command::new("true").spawn().unwrap();
            let p = h.id();
            h.wait().unwrap();
            p
        };
        {
            let mut b = Banco::nuevo();
            b.app.iniciar_recuperacion_con(Almacen::con_pid(d.clone(), muerto, 1));
            b.app.nuevo_documento();
            b.app.tecla(Tecla::Letra('x'), Mods::default(), Some("Texto recuperado"));
            b.app.guardar_en(b.app.pestanas[0].id, original.clone());
            b.app.tecla(Tecla::Letra('x'), Mods::default(), Some(" y sin guardar"));
            b.app.nuevo_libro();
            b.app.tecla(Tecla::Letra('5'), Mods::default(), Some("5"));
            b.app.tecla(Tecla::Intro, Mods::default(), None);
            b.pintar();
            tic(&mut b);
            tic(&mut b);
            // Aquí la aplicación muere: no hay salir() ni cerrar().
            std::mem::forget(b);
        }
        let guardado = std::fs::read(&original).unwrap();
        let mut b = Banco::nuevo();
        b.app.iniciar_recuperacion_con(Almacen::nuevo(d.clone()));
        let Some(Dialogo::Recuperar(v)) = &b.app.comun.dialogo else { panic!("no se ofrece recuperar") };
        assert_eq!(v.len(), 2);
        b.pintar();
        // El panel se ve, con sus botones.
        assert!(b.app.zonas.iter().any(|z| z.1 == Accion::Comun(Op::Recuperar(1))));
        b.accion(Accion::Comun(Op::RecuperarTodo));
        assert!(b.app.comun.dialogo.is_none());
        assert_eq!(b.app.pestanas.len(), 2);
        let w = b.app.pestanas.iter().find(|p| matches!(p.vista, Vista::Word(_))).unwrap();
        assert_eq!(w.ruta, original);
        assert_eq!(w.titulo, "carta.docx");
        assert!(w.cambiado());
        let Vista::Word(v) = &w.vista else { unreachable!() };
        let todo: String = v.paginas.iter().flat_map(|p| &p.textos).map(|t| &*t.forma.texto).collect();
        assert!(todo.contains("y sin guardar"), "lleva lo no guardado: {todo}");
        let h = b.app.pestanas.iter().find(|p| matches!(p.vista, Vista::Hoja(_))).unwrap();
        assert!(h.ruta.as_os_str().is_empty() && h.cambiado());
        // El original sigue como estaba hasta que se guarda.
        assert_eq!(std::fs::read(&original).unwrap(), guardado);
        let i = b.app.pestanas.iter().position(|p| p.ruta == original).unwrap();
        b.app.elegir(i);
        assert_eq!(b.app.guardar(Tras::Nada), None);
        assert!(!b.app.pestanas[i].cambiado());
        assert_ne!(std::fs::read(&original).unwrap(), guardado);
        // Nada de la sesión muerta.
        b.app.comun.recup.almacen.as_mut().unwrap().esperar(Duration::from_secs(5));
        assert!(!copias(&d).iter().any(|n| n.contains(&muerto.to_string())), "{:?}", copias(&d));
        assert!(Almacen::nuevo(d.clone()).huerfanas().is_empty());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn descartar_y_guardar_en_otra_parte() {
        let d = carpeta("descartar");
        let muerto = {
            let mut h = std::process::Command::new("true").spawn().unwrap();
            let p = h.id();
            h.wait().unwrap();
            p
        };
        let mut vieja = Almacen::con_pid(d.clone(), muerto, 1);
        for (id, t) in [(1, "uno.xlsx"), (2, "dos.xlsx")] {
            let b = crate::plantillas::integrada(crate::plantillas::Boceto::Gastos, &Default::default());
            vieja.guardar(id, Info { ruta: d.join(t), titulo: t.into(), ext: "xlsx".into(), fecha: crate::recuperacion::ahora(), sello: None }, b);
        }
        vieja.esperar(Duration::from_secs(5));
        let mut b = Banco::nuevo();
        b.app.iniciar_recuperacion_con(Almacen::nuevo(d.clone()));
        b.pintar();
        b.accion(Accion::Comun(Op::Descartar(0)));
        let Some(Dialogo::Recuperar(v)) = &b.app.comun.dialogo else { panic!() };
        assert_eq!(v.len(), 1);
        let r = b.accion(Accion::Comun(Op::GuardarEn(0)));
        assert!(matches!(r, Some(Orden2::GuardarComo { .. })), "{r:?}");
        assert!(b.app.comun.dialogo.is_none());
        assert!(b.app.pestanas[0].ruta.as_os_str().is_empty());
        assert!(b.app.pestanas[0].cambiado());
        assert!(Almacen::nuevo(d.clone()).huerfanas().is_empty());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn fechas_legibles() {
        let ahora = crate::recuperacion::ahora();
        assert!(cuando(ahora).starts_with("de hoy a las "));
        assert!(cuando(ahora - 86_400).starts_with("de ayer a las "));
        assert!(cuando(1_000_000_000).starts_with("del 9-9-2001 a las "));
    }
}
