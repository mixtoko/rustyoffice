//! Full-screen slideshow. Transitions and fades blend two already drawn images; shapes that fly,
//! wipe or zoom are drawn over the slide without them. The slide as shown is kept, so menus, the
//! laser pointer and the typed slide number repaint without drawing it again.
use super::consola::Consola;
use super::proyector::{Mapa, Op, VistaLaminas};
use super::*;
use presentacion::animacion::{self, Animo, Efecto, Pasos};
use presentacion::transicion::{Dir, Tipo, Transicion};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[path = "pase_efectos.rs"]
mod efectos;
#[path = "show_extra.rs"]
mod extra;
#[path = "transitions.rs"]
mod transitions;

/// The pointer hides after this long without moving.
pub(super) const CURSOR_QUIETO: Duration = Duration::from_secs(3);
/// Right-click menu of the show, in logical pixels.
pub(super) const FILA_MENU: f32 = 30.;
const ANCHO_MENU: f32 = 270.;
/// Slides listed at once by "Go to slide".
const MAX_LISTA: usize = 24;
const LASER: u32 = 0xFF2020;

/// What the show can be asked to do, from its menu, keys or the presenter console.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Mando {
    Siguiente,
    Anterior,
    /// Position in the show order.
    Ir(u32),
    Negro,
    Blanco,
    Laser,
    Consola,
    /// Swap the screens of the show and the console.
    Cambiar,
    Terminar,
    Pausa,
    Reiniciar,
    /// Notes text size, up or down.
    Letra(i8),
    /// Opens the list of slides in the menu.
    MenuIr,
}

pub(super) struct MenuPase {
    x: f32,
    y: f32,
    /// The slide list is open beside it.
    ir: bool,
}

/// Running slide show.
pub(super) struct Pase {
    pestana: u64,
    /// The ones that are shown, without the hidden ones.
    pub(super) orden: Vec<usize>,
    pub(super) i: usize,
    /// Click steps already shown on the current slide.
    pub(super) clic: usize,
    /// Animations of the last slide that had them, with each shape's order range and box.
    anim: Option<Anim>,
    paso: Option<Paso>,
    /// Black or white screen hiding the slide (B and W).
    pub(super) pantalla: Option<u32>,
    /// Slide number typed before Enter.
    pub(super) numero: String,
    pub(super) menu: Option<MenuPase>,
    raton: (f32, f32),
    pub(super) movido: Instant,
    pub(super) laser: bool,
    /// The slide as last shown: (slide, clicks, version, width, height).
    cuadro: Option<((usize, usize, u64, usize, usize), Mapa)>,
    pub(super) consola: Consola,
    /// The show has its own window on another screen; the main window shows the console.
    pub(super) aparte: bool,
    /// Logical size of the show screen, for the menu.
    tam: (f32, f32),
    /// Since when the current step is shown, and after how long it goes on by itself.
    llegada: Option<((usize, usize), Instant, Option<Duration>)>,
    cambiar: bool,
    /// Show position whose first effects already started by themselves.
    auto_hecho: Option<usize>,
    /// Preview, settings and rehearsal of the show.
    extra: extra::ShowExtra,
}
struct Anim {
    k: usize,
    pagina: Pagina,
    rangos: HashMap<u32, ((usize, usize), [f32; 4])>,
    pasos: Pasos,
}
impl Anim {
    /// The slide with only the animated shapes for which `ver` says yes.
    /// `clic` clicks shown: shapes moved by motion paths are drawn where those left them.
    fn con(&self, clic: usize, ver: impl Fn(u32) -> bool) -> Pagina {
        let fuera: Vec<(usize, usize)> = self.rangos.iter().filter(|(id, _)| self.pasos.iter().flatten().any(|a| a.id == **id) && !ver(**id)).map(|x| x.1 .0).collect();
        let mut ordenes: Vec<Orden> = vec![];
        let mut n = 0;
        let mut movidas: Vec<(usize, usize, (f32, f32))> = self.rangos.iter().filter(|(id, r)| !fuera.contains(&r.0) && self.pasos.iter().flatten().any(|a| a.id == **id && matches!(a.efecto, Efecto::Trayecto(..)))).filter_map(|(id, r)| {
            let d = self.base(*id, clic);
            (d != (0., 0.)).then_some((r.0 .0, r.0 .1, d))
        }).collect();
        movidas.sort_by_key(|m| m.0);
        let total = self.pagina.ordenes.len();
        while n < total {
            if let Some(m) = movidas.iter().find(|m| m.0 == n && m.1 > n) {
                let fin = m.1.min(total);
                ordenes.extend(efectos::trasladar(&self.pagina.ordenes[n..fin], m.2 .0, m.2 .1));
                n = fin;
                continue;
            }
            if !fuera.iter().any(|r| r.0 <= n && n < r.1) {
                ordenes.push(self.pagina.ordenes[n].clone());
            }
            n += 1;
        }
        Pagina { ancho: self.pagina.ancho, alto: self.pagina.alto, ordenes, ..Default::default() }
    }
    /// Where the motion paths of the first `clic` clicks left a shape, in page units.
    fn base(&self, id: u32, clic: usize) -> (f32, f32) {
        let (x, y) = animacion::desplazamiento(&self.pasos, id, clic);
        (x as f32 / 1000. * self.pagina.ancho, y as f32 / 1000. * self.pagina.alto)
    }
}
/// A blend in progress: from (slide, clicks shown) to (slide, clicks shown); `None` is black.
struct Paso {
    de: Option<(usize, usize)>,
    a: (usize, usize),
    t: Transicion,
    /// Shapes that move, wipe or zoom: drawn over what both ends share instead of blending.
    formas: Vec<Animo>,
    /// Both images (or the shared one twice) and the start time, made on the first paint.
    mapas: Option<(Mapa, Mapa, Instant)>,
}

impl Pase {
    pub(super) fn al_final(&self) -> bool {
        self.i >= self.orden.len()
    }
    pub(super) fn pestana_id(&self) -> u64 {
        self.pestana
    }
    /// The presenter console is drawn in the main window.
    pub(super) fn con_consola(&self) -> bool {
        self.aparte || self.consola.visible
    }
}

/// Cheap ease so that moving shapes settle instead of stopping dead.
fn suave(k: f32) -> f32 {
    let k = k.clamp(0., 1.);
    k * k * (3. - 2. * k)
}

impl App {
    pub(super) fn es_presentacion(&self) -> bool {
        matches!(self.vista(), Some(Vista::Laminas(_)))
    }
    /// In presentations the notes always go below, in their own panel.
    pub(super) fn notas_actuales(&self) -> Option<&str> {
        None
    }
    pub(super) fn pintar_notas(&mut self, _o: &mut [Orden], _t: &Tema) {}
    /// There is a transition halfway in this window: painting has to go on.
    pub(super) fn animando(&self) -> bool {
        self.pase.as_ref().is_some_and(|p| p.paso.is_some() && !p.con_consola())
    }
    /// The same, for the show's own window on another screen.
    pub(super) fn animando_aparte(&self) -> bool {
        self.pase.as_ref().is_some_and(|p| p.paso.is_some() && p.aparte)
    }
    /// Starts from the first one or from the one in view.
    pub(super) fn presentar(&mut self, desde_aqui: bool) -> Option<Orden2> {
        // Animations need the slide trees; without them the show still runs.
        if self.es_presentacion() {
            let _ = self.preparar_laminas();
        }
        let p = self.pestanas.get_mut(self.actual)?;
        let (id, leyendo) = (p.id, p.leyendo);
        let Vista::Laminas(v) = &mut p.vista else { return None };
        if let Err(e) = v.dejar_notas() {
            p.nota = Some(e);
        }
        v.salir_patron();
        v.dejar_texto();
        let orden: Vec<usize> = (0..v.num()).filter(|i| !v.oculta(*i)).collect();
        if orden.is_empty() || leyendo {
            return None;
        }
        let i = if desde_aqui { orden.iter().position(|i| *i >= v.actual).unwrap_or(0) } else { 0 };
        (self.menu, self.destino, self.ayuda) = (None, None, None);
        self.pase = Some(Pase {
            pestana: id,
            orden,
            i,
            clic: 0,
            anim: None,
            paso: None,
            pantalla: None,
            numero: String::new(),
            menu: None,
            raton: (-1., -1.),
            movido: Instant::now(),
            laser: false,
            cuadro: None,
            consola: Consola::nueva(),
            aparte: false,
            tam: (0., 0.),
            llegada: None,
            cambiar: false,
            auto_hecho: None,
            extra: Default::default(),
        });
        self.setup_show(desde_aqui);
        Some(Orden2::Completa(true))
    }
    pub(super) fn acabar_pase(&mut self) -> Option<Orden2> {
        let p = self.pase.take()?;
        self.finish_rehearsal(&p);
        let i = *p.orden.get(p.i.min(p.orden.len() - 1))?;
        if let Some(Vista::Laminas(v)) = self.pestanas.iter_mut().find(|x| x.id == p.pestana).map(|p| &mut p.vista) {
            let _ = v.ir(i);
        }
        Some(Orden2::Completa(false))
    }
    pub(super) fn vista_pase(&mut self) -> Option<&mut VistaLaminas> {
        let id = self.pase.as_ref()?.pestana;
        match &mut self.pestanas.iter_mut().find(|x| x.id == id)?.vista {
            Vista::Laminas(v) => Some(v),
            _ => None,
        }
    }
    /// Number of click steps of slide `k`, reading its animations if needed.
    pub(super) fn pasos_pase(&mut self, k: usize) -> usize {
        if let Some(a) = self.pase.as_ref().and_then(|p| p.anim.as_ref()).filter(|a| a.k == k) {
            return a.pasos.len();
        }
        let id = match self.pase.as_ref() {
            Some(p) => p.pestana,
            None => return 0,
        };
        let f = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.iter_mut().find(|x| x.id == id).map(|p| &mut p.vista) else { return 0 };
        let Some(e) = v.editor.as_mut() else { return 0 };
        let pasos = e.efectos(k);
        if pasos.is_empty() {
            return 0;
        }
        let Ok((pagina, formas)) = e.dibujar(k, f) else { return 0 };
        let rangos = formas.iter().map(|f| (f.id, (f.ordenes, f.caja))).collect();
        let n = pasos.len();
        if let Some(p) = self.pase.as_mut() {
            p.anim = Some(Anim { k, pagina, rangos, pasos });
        }
        n
    }
    pub(super) fn mover_pase(&mut self, d: i32) -> Option<Orden2> {
        let p = self.pase.as_mut()?;
        p.menu = None;
        p.numero.clear();
        // A black or white screen goes away first, on the same slide.
        if p.pantalla.take().is_some() {
            return None;
        }
        let (i, clic) = (p.i, p.clic);
        let actual = p.orden.get(i).copied();
        if let Some(k) = actual {
            let n = self.pasos_pase(k);
            let p = self.pase.as_mut()?;
            if d > 0 && clic < n {
                // Next effect on the same slide.
                let efectos = p.anim.as_ref().map(|a| a.pasos[clic].clone()).unwrap_or_default();
                p.clic += 1;
                let mueven: Vec<Animo> = efectos.iter().filter(|a| a.efecto.enfasis() || matches!(a.efecto, Efecto::Volar(_) | Efecto::Barrido(_) | Efecto::Zoom)).copied().collect();
                let funde = efectos.iter().any(|a| a.efecto == Efecto::Desvanecer);
                // Each effect plays at its own delay and for its own length, as the file says.
                let largo = efectos::largo(&efectos).max(1);
                let juntos = efectos.iter().all(|a| a.ini_ms == 0);
                let t = Transicion { tipo: Tipo::Desvanecer, dir: Dir::Izq, ms: largo };
                let solo_fundido = mueven.is_empty() && juntos;
                p.paso = (funde || !solo_fundido).then_some(Paso { de: Some((k, clic)), a: (k, clic + 1), t, formas: if solo_fundido { vec![] } else { efectos }, mapas: None });
                return None;
            }
            if d < 0 && clic > 0 {
                (p.clic, p.paso) = (clic - 1, None);
                return None;
            }
        }
        let p = self.pase.as_ref()?;
        let mut n = i as i64 + d as i64;
        // Looping: after the last slide comes the first again.
        if d > 0 && p.extra.looping && n >= p.orden.len() as i64 {
            n = 0;
        }
        // After the last one there is a black screen, and then the show exits.
        if n > p.orden.len() as i64 {
            return self.acabar_pase();
        }
        let a = n.max(0) as usize;
        // Only when moving forward, as in PowerPoint.
        let t = match p.orden.get(a).copied() {
            Some(k) if d > 0 && i < p.orden.len() => self.vista_pase().map(|v| v.transicion(k)),
            _ => None,
        };
        // Going back shows the previous slide complete.
        let clic_a = match self.pase.as_ref()?.orden.get(a).copied() {
            Some(k) if d < 0 => self.pasos_pase(k),
            _ => 0,
        };
        let p = self.pase.as_mut()?;
        let de = actual.map(|k| (k, clic));
        (p.i, p.clic) = (a, clic_a);
        p.paso = match p.orden.get(a) {
            Some(&k) => t.filter(|t| t.tipo != Tipo::Ninguna && t.ms > 0).map(|t| Paso { de, a: (k, 0), t, formas: vec![], mapas: None }),
            None => None,
        };
        None
    }
    /// Jumps to a position of the show, with the slide's animations not yet shown.
    pub(super) fn ir_pase(&mut self, n: usize) {
        let Some(p) = self.pase.as_mut() else { return };
        let n = n.min(p.orden.len().saturating_sub(1));
        (p.i, p.clic, p.paso, p.pantalla, p.menu) = (n, 0, None, None, None);
        p.numero.clear();
    }
    /// Slide `k` by its number as typed (1 is the first): a hidden one is shown anyway.
    fn ir_numero(&mut self) {
        let Some(p) = self.pase.as_mut() else { return };
        let n = std::mem::take(&mut p.numero).parse::<usize>().unwrap_or(0);
        if n == 0 {
            return;
        }
        let k = n - 1;
        let total = self.vista_pase().map_or(0, |v| v.num());
        if k >= total {
            return;
        }
        let Some(p) = self.pase.as_mut() else { return };
        let pos = match p.orden.iter().position(|x| *x == k) {
            Some(pos) => pos,
            None => {
                let pos = p.orden.iter().position(|x| *x > k).unwrap_or(p.orden.len());
                p.orden.insert(pos, k);
                pos
            }
        };
        self.ir_pase(pos);
    }
    pub(super) fn mando_pase(&mut self, m: Mando) -> Option<Orden2> {
        let p = self.pase.as_mut()?;
        if m != Mando::MenuIr {
            p.menu = None;
        }
        match m {
            Mando::Siguiente => return self.mover_pase(1),
            Mando::Anterior => return self.mover_pase(-1),
            Mando::Ir(n) => self.ir_pase(n as usize),
            Mando::Negro | Mando::Blanco => {
                let c = if m == Mando::Negro { 0 } else { 0xFFFFFF };
                p.pantalla = if p.pantalla == Some(c) { None } else { Some(c) };
            }
            Mando::Laser => p.laser = !p.laser,
            Mando::Consola => {
                if !p.aparte {
                    p.consola.visible = !p.consola.visible;
                }
            }
            Mando::Cambiar => p.cambiar = true,
            Mando::Terminar => return self.acabar_pase(),
            Mando::Pausa => p.consola.pausar(),
            Mando::Reiniciar => p.consola.reiniciar(),
            Mando::Letra(d) => p.consola.letra(d),
            Mando::MenuIr => {
                if let Some(x) = &mut p.menu {
                    x.ir = !x.ir;
                }
            }
        }
        None
    }
    pub(super) fn tecla_pase(&mut self, k: Tecla) -> Option<Orden2> {
        let p = self.pase.as_mut()?;
        match k {
            Tecla::Esc if p.menu.is_some() => p.menu = None,
            Tecla::Esc if !p.numero.is_empty() => p.numero.clear(),
            Tecla::Esc | Tecla::F5 => return self.acabar_pase(),
            Tecla::Letra(c) if c.is_ascii_digit() => {
                if p.numero.len() < 5 {
                    p.numero.push(c);
                }
            }
            Tecla::Intro if !p.numero.is_empty() => self.ir_numero(),
            Tecla::Borrar if !p.numero.is_empty() => {
                p.numero.pop();
            }
            Tecla::Letra('b' | '.') => return self.mando_pase(Mando::Negro),
            Tecla::Letra('w' | ',') => return self.mando_pase(Mando::Blanco),
            Tecla::Letra('l') => return self.mando_pase(Mando::Laser),
            Tecla::Letra('c') => return self.mando_pase(Mando::Consola),
            Tecla::Der | Tecla::Aba | Tecla::AvPag | Tecla::Intro | Tecla::Letra(' ' | 'n') => return self.mover_pase(1),
            Tecla::Izq | Tecla::Arr | Tecla::RePag | Tecla::Borrar | Tecla::Letra('p') => return self.mover_pase(-1),
            Tecla::Inicio => self.ir_pase(0),
            Tecla::Fin => {
                let n = p.orden.len().saturating_sub(1);
                self.ir_pase(n);
            }
            _ => {}
        }
        None
    }
    /// A click on the show: the menu, or the next step.
    pub(super) fn clic_pase(&mut self, x: f32, y: f32) -> Option<Orden2> {
        let p = self.pase.as_mut()?;
        p.raton = (x, y);
        if p.menu.is_some() {
            let m = self.opcion_menu_pase(x, y);
            if let Some(p) = self.pase.as_mut() {
                if m != Some(Mando::MenuIr) {
                    p.menu = None;
                }
            }
            return m.and_then(|m| self.mando_pase(m));
        }
        if let Some(o) = self.media_click(x, y) {
            return o;
        }
        self.mover_pase(1)
    }
    pub(super) fn derecho_pase(&mut self, x: f32, y: f32) {
        if let Some(p) = self.pase.as_mut() {
            p.raton = (x, y);
            p.movido = Instant::now();
            p.menu = Some(MenuPase { x, y, ir: false });
        }
    }
    /// The pointer moved over the show. Whether to repaint.
    pub(super) fn mover_en_pase(&mut self, x: f32, y: f32) -> bool {
        let Some(p) = self.pase.as_mut() else { return false };
        let quieto = p.movido.elapsed() >= CURSOR_QUIETO;
        p.raton = (x, y);
        p.movido = Instant::now();
        p.laser || p.menu.is_some() || quieto
    }
    pub(super) fn rueda_pase(&mut self, dy: f64) {
        if dy == 0. {
            return;
        }
        // The wheel does not exit.
        let fin = self.pase.as_ref().is_some_and(|p| p.al_final());
        if dy < 0. || !fin {
            self.mover_pase(dy.signum() as i32);
        }
    }
    /// The pointer should be hidden over the show.
    pub(super) fn cursor_oculto_pase(&self) -> bool {
        self.pase.as_ref().is_some_and(|p| p.menu.is_none() && (p.laser || p.movido.elapsed() >= CURSOR_QUIETO) && (p.aparte || !p.consola.visible))
    }
    /// When something has to change by itself: the console clock or hiding the pointer.
    pub(super) fn proximo_tic_pase(&self) -> Option<Instant> {
        let p = self.pase.as_ref()?;
        let ahora = Instant::now();
        let reloj = p.con_consola().then(|| p.consola.proximo_tic(ahora));
        let cursor = (!self.cursor_oculto_pase() && p.menu.is_none() && (p.aparte || !p.consola.visible)).then(|| p.movido + CURSOR_QUIETO);
        let solo = p.llegada.and_then(|(_, t, d)| Some(t + d?));
        [reloj, cursor, solo, p.extra.next_tick()].into_iter().flatten().min()
    }
    /// The screens are to be swapped; asks once.
    pub(super) fn tomar_cambio_pase(&mut self) -> bool {
        self.pase.as_mut().is_some_and(|p| std::mem::take(&mut p.cambiar))
    }
    /// Slide `k` with `clic` steps shown: shapes not in sight are left out.
    pub(super) fn pagina_pase(&mut self, k: usize, clic: usize) -> Option<Arc<Pagina>> {
        // Shapes still to come must not show before the first click.
        self.pasos_pase(k);
        let animada = self.pase.as_ref().and_then(|p| p.anim.as_ref()).is_some_and(|a| a.k == k);
        if animada {
            let a = self.pase.as_ref()?.anim.as_ref()?;
            return Some(Arc::new(a.con(clic, |id| animacion::visible(&a.pasos, id, clic))));
        }
        let id = self.pase.as_ref()?.pestana;
        let f = &mut self.fuentes;
        let Vista::Laminas(v) = &mut self.pestanas.iter_mut().find(|x| x.id == id)?.vista else { return None };
        v.pagina(k, f)
    }
    /// A slide of the show drawn full screen.
    fn mapa_pase(&mut self, k: usize, clic: usize, w: usize, h: usize) -> Option<Mapa> {
        let g = self.pagina_pase(k, clic)?;
        Some(Mapa::de(&g, w, h, 0, &mut self.pintor))
    }
    /// What both ends of a click share: the slide without the shapes that move.
    fn mapa_comun(&mut self, k: usize, clic: usize, w: usize, h: usize) -> Option<Mapa> {
        let a = self.pase.as_ref()?.anim.as_ref().filter(|a| a.k == k)?;
        // Shapes emphasised or moving in this click are drawn over it.
        let encima = |id: u32| a.pasos.get(clic).is_some_and(|p| p.iter().any(|x| x.id == id && x.efecto.enfasis()));
        let g = a.con(clic, |id| animacion::visible(&a.pasos, id, clic) && animacion::visible(&a.pasos, id, clic + 1) && !encima(id));
        Some(Mapa::de(&g, w, h, 0, &mut self.pintor))
    }
    /// Paints the main window during the show: the slide, or the presenter console. False if it cannot.
    pub(super) fn pintar_pase(&mut self, l: &mut Lienzo, w: usize, h: usize, e: f32) -> bool {
        if self.vista_pase().is_none() {
            return false;
        }
        if self.pase.as_ref().is_some_and(|p| p.con_consola()) {
            self.avanzar_solo();
            return self.pintar_consola(l, w, h, e);
        }
        self.pintar_diapo_pase(l, w, h, e)
    }
    /// Slides with a timing go on by themselves: after it, the next step (effect or slide).
    fn avanzar_solo(&mut self) {
        self.rehearsal_tick();
        let Some(p) = self.pase.as_ref() else { return };
        let (pos, k) = ((p.i, p.clic), p.orden.get(p.i).copied());
        // The first effects of a slide can start by themselves when it comes in (once).
        if let Some(k) = k.filter(|_| pos.1 == 0 && p.paso.is_none() && p.auto_hecho != Some(pos.0)) {
            self.pasos_pase(k);
            let p = self.pase.as_mut().expect("show");
            p.auto_hecho = Some(pos.0);
            if p.anim.as_ref().filter(|a| a.k == k).and_then(|a| a.pasos.first()?.first()).is_some_and(|x| x.inicio != animacion::Inicio::Clic) {
                self.mover_pase(1);
                return;
            }
        }
        let Some(p) = self.pase.as_ref() else { return };
        if p.llegada.is_none_or(|l| l.0 != pos) {
            let d = match self.pase.as_ref().and_then(|p| p.extra.espera()) {
                Some(d) => d,
                None => k.and_then(|k| self.vista_pase()?.editor.as_mut()?.avance(k)).map(|ms| Duration::from_millis(ms as u64)),
            };
            if let Some(p) = self.pase.as_mut() {
                p.llegada = Some((pos, Instant::now(), d));
            }
            return;
        }
        let quieto = p.paso.is_none() && p.pantalla.is_none() && p.menu.is_none();
        if quieto && p.llegada.is_some_and(|(_, t, d)| d.is_some_and(|d| t.elapsed() >= d)) {
            if self.preview_over() {
                return;
            }
            self.mover_pase(1);
        }
    }
    /// Paints the show itself.
    pub(super) fn pintar_diapo_pase(&mut self, l: &mut Lienzo, w: usize, h: usize, e: f32) -> bool {
        if self.vista_pase().is_none() {
            return false;
        }
        self.avanzar_solo();
        let Some(p) = self.pase.as_mut() else { return false };
        p.tam = (w as f32 / e, h as f32 / e);
        let (actual, clic) = (p.orden.get(p.i).copied(), p.clic);
        let paso = p.paso.as_ref().map(|x| (x.de, x.a, x.mapas.is_none(), !x.formas.is_empty()));
        // Both images are prepared once and then only blended.
        if let Some((de, a, nuevo, formas)) = paso {
            if nuevo {
                let (m0, m1) = if formas {
                    let m = self.mapa_comun(a.0, a.1.saturating_sub(1), w, h);
                    (m, Some(Mapa { w: 0, h: 0, px: vec![] }))
                } else {
                    let m0 = match de {
                        Some((k, c)) => self.mapa_pase(k, c, w, h),
                        None => Some(Mapa { w, h, px: vec![0; w * h] }),
                    };
                    (m0, self.mapa_pase(a.0, a.1, w, h))
                };
                let x = self.pase.as_mut().and_then(|p| p.paso.as_mut());
                match (m0, m1, x) {
                    (Some(m0), Some(m1), Some(x)) => x.mapas = Some((m0, m1, Instant::now())),
                    _ => {
                        if let Some(p) = self.pase.as_mut() {
                            p.paso = None;
                        }
                    }
                }
            }
            let terminado = self.fotograma_pase(l, w, h);
            if !terminado {
                return true;
            }
            if let Some(p) = self.pase.as_mut() {
                p.paso = None;
            }
        }
        let (wf, hf) = (w as f32, h as f32);
        let pantalla = self.pase.as_ref().and_then(|p| p.pantalla);
        match (pantalla, actual) {
            (Some(c), _) => l.rect(0., 0., wf, hf, c),
            (None, Some(k)) => {
                let ver = self.vista_pase().map_or(0, |v| v.ver(k));
                let clave = (k, clic, ver, w, h);
                let hecho = self.pase.as_ref().and_then(|p| p.cuadro.as_ref()).is_some_and(|c| c.0 == clave);
                if !hecho {
                    // The file has changed and is now shorter.
                    let Some(m) = self.mapa_pase(k, clic, w, h) else { return false };
                    if let Some(p) = self.pase.as_mut() {
                        p.cuadro = Some((clave, m));
                    }
                }
                if let Some((_, m)) = self.pase.as_ref().and_then(|p| p.cuadro.as_ref()) {
                    l.volcar(0, 0, m.w, m.h, &m.px);
                }
            }
            (None, None) => {
                l.rect(0., 0., wf, hf, 0);
                let mut o = vec![];
                self.rotulo(&mut o, "Fin de la presentación. Pulsa para salir.", wf / e / 2., 24., 15., 0xB0B0B0, true);
                self.pintor.pintar(l, &o, e, 0., 0.);
            }
        }
        self.encima_pase(l, e);
        true
    }
    /// One frame of a transition or of a click's effects. True when it is over.
    fn fotograma_pase(&mut self, l: &mut Lienzo, w: usize, h: usize) -> bool {
        let Some(Paso { t, mapas: Some((m0, m1, t0)), formas, a, .. }) = self.pase.as_ref().and_then(|p| p.paso.as_ref()) else { return true };
        let k = (t0.elapsed().as_secs_f32() * 1000. / t.ms.max(1) as f32).min(1.);
        if formas.is_empty() {
            fotograma(l, m0, m1, t, k);
            return k >= 1.;
        }
        l.volcar(0, 0, m0.w, m0.h, &m0.px);
        let Some(an) = self.pase.as_ref().and_then(|p| p.anim.as_ref()).filter(|x| x.k == a.0) else { return true };
        let (pw, ph) = (an.pagina.ancho.max(1.), an.pagina.alto.max(1.));
        let (wf, hf) = (w as f32, h as f32);
        let s = (wf / pw).min(hf / ph);
        let (x0, y0) = (((wf - pw * s) / 2.).round(), ((hf - ph * s) / 2.).round());
        l.meter_recorte(x0, y0, pw * s, ph * s);
        let n = t.ms;
        // Shapes emphasised in this click, drawn once with all their effects.
        let mut hechas: Vec<u32> = vec![];
        for f in formas {
            let q = suave(efectos::progreso(f, k, n));
            let Some(((i0, i1), [cx, cy, cw, ch])) = an.rangos.get(&f.id).copied() else { continue };
            let Some(ord) = an.pagina.ordenes.get(i0..i1.min(an.pagina.ordenes.len())) else { continue };
            if f.efecto.enfasis() {
                if hechas.contains(&f.id) {
                    continue;
                }
                hechas.push(f.id);
                // Where earlier paths left it, then this click's effects one over the other.
                let mut acc = an.base(f.id, a.1.saturating_sub(1));
                let mut o = efectos::trasladar(ord, acc.0, acc.1);
                for g in formas.iter().filter(|g| g.id == f.id && g.efecto.enfasis()) {
                    let qg = suave(efectos::progreso(g, k, n));
                    let centro = (cx + cw / 2. + acc.0, cy + ch / 2. + acc.1);
                    o = efectos::enfasis(&o, g.efecto, qg, centro, pw, ph);
                    if let Efecto::Trayecto(x, y) = g.efecto {
                        acc = (acc.0 + x as f32 / 1000. * pw * qg, acc.1 + y as f32 / 1000. * ph * qg);
                    }
                }
                self.pintor.pintar(l, &o, s, x0, y0);
                continue;
            }
            // How much of the shape is in: it grows for an entrance and shrinks for an exit.
            let dentro = if f.salida { 1. - q } else { q };
            match f.efecto {
                Efecto::Volar(d) => {
                    let lejos = 1. - dentro;
                    let (dx, dy) = match d {
                        Dir::Izq => (-(cx + cw) * lejos, 0.),
                        Dir::Der => ((pw - cx) * lejos, 0.),
                        Dir::Arr => (0., -(cy + ch) * lejos),
                        Dir::Aba => (0., (ph - cy) * lejos),
                    };
                    self.pintor.pintar(l, ord, s, x0 + dx * s, y0 + dy * s);
                }
                Efecto::Barrido(d) => {
                    let c = match d {
                        Dir::Izq => [cx, cy, cw * dentro, ch],
                        Dir::Der => [cx + cw * (1. - dentro), cy, cw * dentro, ch],
                        Dir::Arr => [cx, cy, cw, ch * dentro],
                        Dir::Aba => [cx, cy + ch * (1. - dentro), cw, ch * dentro],
                    };
                    // A little slack for outlines and shadows.
                    l.meter_recorte(x0 + (c[0] - 4.) * s, y0 + (c[1] - 4.) * s, (c[2] + 8.) * s, (c[3] + 8.) * s);
                    self.pintor.pintar(l, ord, s, x0, y0);
                    l.sacar_recorte();
                }
                Efecto::Zoom => {
                    if dentro > 0.02 {
                        let (mx, my) = (cx + cw / 2., cy + ch / 2.);
                        let z = s * dentro;
                        self.pintor.pintar(l, ord, z, x0 + mx * (s - z), y0 + my * (s - z));
                    }
                }
                // Mixed with moving shapes, fades and appearances happen halfway.
                Efecto::Desvanecer | Efecto::Aparecer | Efecto::Pulso | Efecto::Girar | Efecto::Trayecto(..) => {
                    if dentro >= 0.5 {
                        self.pintor.pintar(l, ord, s, x0, y0);
                    }
                }
            }
        }
        l.sacar_recorte();
        k >= 1.
    }
    /// Over the slide: the number being typed, the menu and the laser pointer.
    fn encima_pase(&mut self, l: &mut Lienzo, e: f32) {
        let Some(p) = self.pase.as_ref() else { return };
        let (tw, th) = p.tam;
        let numero = p.numero.clone();
        let menu = p.menu.as_ref().map(|m| (m.x, m.y, m.ir));
        let (laser, raton) = (p.laser, p.raton);
        let mut o = vec![];
        if !numero.is_empty() {
            let s = format!("Ir a la diapositiva {numero}");
            let w = self.ancho(&s, 18., false) + 32.;
            o.push(Orden::Velo { x: 20., y: th - 64., w, h: 40., color: 0, alfa: 0.7 });
            self.rotulo(&mut o, &s, 36., th - 44., 18., 0xFFFFFF, false);
        }
        if let Some((mx, my, ir)) = menu {
            let items = self.items_menu_pase();
            let (x, y) = sitio_menu(mx, my, items.len(), ANCHO_MENU, tw, th);
            self.caja_menu_pase(&mut o, x, y, ANCHO_MENU, &items, raton);
            if ir {
                let lista = self.lista_ir_pase();
                let (lx, ly) = sitio_menu(x + ANCHO_MENU - 4., y + 2. * FILA_MENU, lista.len(), ANCHO_MENU, tw, th);
                self.caja_menu_pase(&mut o, lx, ly, ANCHO_MENU, &lista, raton);
            }
        }
        self.rehearsal_overlay(&mut o, th);
        self.media_overlay(&mut o);
        if laser && raton.0 >= 0. && menu.is_none() {
            let (x, y) = raton;
            o.push(Orden::Velo { x: x - 9., y: y - 9., w: 18., h: 18., color: LASER, alfa: 0.25 });
            o.push(Orden::Velo { x: x - 5., y: y - 5., w: 10., h: 10., color: LASER, alfa: 0.6 });
            o.push(Orden::Rect { x: x - 3., y: y - 3., w: 6., h: 6., color: LASER });
        }
        if !o.is_empty() {
            self.pintor.pintar(l, &o, e, 0., 0.);
        }
    }
    /// Items of the show's right-click menu.
    fn items_menu_pase(&self) -> Vec<(String, Option<Mando>)> {
        let Some(p) = self.pase.as_ref() else { return vec![] };
        let marca = |b: bool| if b { "✓ " } else { "" };
        let mut v = vec![
            ("Siguiente".into(), Some(Mando::Siguiente)),
            ("Anterior".into(), Some(Mando::Anterior)),
            ("Ir a la diapositiva ›".into(), Some(Mando::MenuIr)),
            (String::new(), None),
            (format!("{}Pantalla negra (B)", marca(p.pantalla == Some(0))), Some(Mando::Negro)),
            (format!("{}Pantalla blanca (W)", marca(p.pantalla == Some(0xFFFFFF))), Some(Mando::Blanco)),
            (format!("{}Puntero láser (L)", marca(p.laser)), Some(Mando::Laser)),
        ];
        if !p.aparte {
            v.push(("Consola del presentador (C)".into(), Some(Mando::Consola)));
        }
        v.extend([(String::new(), None), ("Terminar la presentación".into(), Some(Mando::Terminar))]);
        v
    }
    /// Slides around the current one, for "Go to slide".
    fn lista_ir_pase(&mut self) -> Vec<(String, Option<Mando>)> {
        let Some(p) = self.pase.as_ref() else { return vec![] };
        let (orden, i) = (p.orden.clone(), p.i);
        let ini = i.saturating_sub(MAX_LISTA / 2).min(orden.len().saturating_sub(MAX_LISTA));
        let Some(v) = self.vista_pase() else { return vec![] };
        orden.iter().enumerate().skip(ini).take(MAX_LISTA).map(|(n, k)| {
            let t = v.titulo(*k);
            let marca = if n == i { "✓ " } else { "" };
            (format!("{marca}{}  {}", k + 1, if t.is_empty() { "Diapositiva".into() } else { t }), Some(Mando::Ir(n as u32)))
        }).collect()
    }
    fn caja_menu_pase(&mut self, o: &mut Vec<Orden>, x: f32, y: f32, w: f32, items: &[(String, Option<Mando>)], raton: (f32, f32)) {
        let h = items.iter().map(|it| if it.1.is_some() { FILA_MENU } else { 9. }).sum::<f32>() + 8.;
        o.push(Orden::Velo { x: x + 3., y: y + 4., w, h, color: 0, alfa: 0.3 });
        o.push(Orden::Rect { x, y, w, h, color: 0x2B2F35 });
        o.extend(dibujo::marco(x, y, w, h, 1., 0x4A515A));
        let mut yy = y + 4.;
        for (s, m) in items {
            if m.is_none() {
                o.push(Orden::Rect { x: x + 8., y: yy + 4., w: w - 16., h: 1., color: 0x4A515A });
                yy += 9.;
                continue;
            }
            if dentro([x, yy, w, FILA_MENU], raton.0, raton.1) {
                o.push(Orden::Rect { x: x + 2., y: yy, w: w - 4., h: FILA_MENU, color: 0x3D8BEB });
            }
            self.recortado(o, s, x + 14., yy + FILA_MENU / 2., w - 24., 15., 0xF0F2F5);
            yy += FILA_MENU;
        }
    }
    /// What the click at (x, y) chooses in the open menu.
    fn opcion_menu_pase(&mut self, x: f32, y: f32) -> Option<Mando> {
        let p = self.pase.as_ref()?;
        let (tw, th) = p.tam;
        let m = p.menu.as_ref()?;
        let (mx, my, ir) = (m.x, m.y, m.ir);
        let items = self.items_menu_pase();
        let (ax, ay) = sitio_menu(mx, my, items.len(), ANCHO_MENU, tw, th);
        if ir {
            let lista = self.lista_ir_pase();
            let (lx, ly) = sitio_menu(ax + ANCHO_MENU - 4., ay + 2. * FILA_MENU, lista.len(), ANCHO_MENU, tw, th);
            if let Some(m) = item_en(&lista, lx, ly, ANCHO_MENU, x, y) {
                return Some(m);
            }
        }
        item_en(&items, ax, ay, ANCHO_MENU, x, y)
    }
}

/// Where a menu goes so that it fits on the screen.
fn sitio_menu(x: f32, y: f32, n: usize, w: f32, tw: f32, th: f32) -> (f32, f32) {
    let h = n as f32 * FILA_MENU + 8.;
    let x = if x + w > tw - 4. { (tw - w - 4.).max(0.) } else { x };
    let y = if y + h > th - 4. { (th - h - 4.).max(0.) } else { y };
    (x, y)
}
fn item_en(items: &[(String, Option<Mando>)], x: f32, y: f32, w: f32, px: f32, py: f32) -> Option<Mando> {
    let mut yy = y + 4.;
    for (_, m) in items {
        let h = if m.is_some() { FILA_MENU } else { 9. };
        if m.is_some() && dentro([x, yy, w, h], px, py) {
            return *m;
        }
        yy += h;
    }
    None
}

impl App {
    /// From a button of the console or the show: the order for the show.
    pub(super) fn op_pase(&mut self, o: Op) -> Option<Orden2> {
        match o {
            Op::Pase(m) => self.mando_pase(m),
            _ => None,
        }
    }
}

/// One frame of the transition, with `k` from 0 to 1.
pub(super) fn fotograma(l: &mut Lienzo, m0: &Mapa, m1: &Mapa, t: &Transicion, k: f32) {
    if transitions::frame(l, m0, m1, t, k) {
        return;
    }
    let (w, h) = (m0.w as f32, m0.h as f32);
    // What comes in moves towards `dir`: it comes from the opposite side.
    let (ux, uy) = match t.dir {
        Dir::Izq => (-1., 0.),
        Dir::Der => (1., 0.),
        Dir::Arr => (0., -1.),
        Dir::Aba => (0., 1.),
    };
    let en = |k: f32| ((ux * w * k).round() as i32, (uy * h * k).round() as i32);
    match t.tipo {
        Tipo::Desvanecer | Tipo::Ninguna => {
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            l.mezclar(0, 0, m1.w, m1.h, &m1.px, k);
        }
        Tipo::Empujar => {
            let (a, b) = (en(k), en(k - 1.));
            l.rect(0., 0., w, h, 0);
            l.volcar(a.0, a.1, m0.w, m0.h, &m0.px);
            l.volcar(b.0, b.1, m1.w, m1.h, &m1.px);
        }
        Tipo::Cubrir => {
            let b = en(k - 1.);
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            l.volcar(b.0, b.1, m1.w, m1.h, &m1.px);
        }
        Tipo::Barrido => {
            l.volcar(0, 0, m0.w, m0.h, &m0.px);
            // It is uncovered from the side it comes from.
            let (x, y, cw, ch) = match t.dir {
                Dir::Izq => (w * (1. - k), 0., w * k, h),
                Dir::Der => (0., 0., w * k, h),
                Dir::Arr => (0., h * (1. - k), w, h * k),
                Dir::Aba => (0., 0., w, h * k),
            };
            l.meter_recorte(x, y, cw, ch);
            l.volcar(0, 0, m1.w, m1.h, &m1.px);
            l.sacar_recorte();
        }
        _ => {}
    }
}

/// Input in the main window during the show: the console takes it when it is there.
impl App {
    pub(super) fn mover_pase_ventana(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        if self.pase.as_ref().is_some_and(|p| p.con_consola()) {
            let antes = self.zona(self.raton.0, self.raton.1);
            self.raton = (x, y);
            let c = if self.zona(x, y).is_some() { Cursor::Mano } else { Cursor::Flecha };
            return (antes != self.zona(x, y), c);
        }
        (self.mover_en_pase(x, y), Cursor::Flecha)
    }
    pub(super) fn pulsar_pase_ventana(&mut self, x: f32, y: f32) -> Option<Orden2> {
        if self.pase.as_ref().is_some_and(|p| p.con_consola()) {
            return self.pulsar_consola(x, y);
        }
        self.clic_pase(x, y)
    }
    pub(super) fn derecho_pase_ventana(&mut self, x: f32, y: f32) {
        if self.pase.as_ref().is_some_and(|p| !p.con_consola()) {
            self.derecho_pase(x, y);
        }
    }
    pub(super) fn rueda_pase_ventana(&mut self, dy: f64) {
        if self.pase.as_ref().is_some_and(|p| p.con_consola()) {
            self.rueda_consola(dy);
        } else {
            self.rueda_pase(dy);
        }
    }
}

/// What the window code needs for the show on its own screen, for the console clock and for
/// hiding the pointer.
impl App {
    /// The show got (or lost) a window of its own on another screen.
    pub fn pase_aparte(&mut self, si: bool) {
        if let Some(p) = self.pase.as_mut() {
            p.aparte = si;
            p.consola.visible = false;
        }
    }
    pub fn pintar_aparte(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        let mut l = Lienzo::nuevo(px, w, h);
        if self.pase.is_none() || !self.pintar_diapo_pase(&mut l, w, h, e) {
            l.rect(0., 0., w as f32, h as f32, 0);
        }
    }
    pub fn incompleto_aparte(&self) -> bool {
        self.animando_aparte()
    }
    /// Pointer input on the show's own window.
    pub fn mover_aparte(&mut self, x: f32, y: f32) -> bool {
        self.mover_en_pase(x, y)
    }
    pub fn pulsar_aparte(&mut self, x: f32, y: f32, derecho: bool) -> Option<Orden2> {
        if derecho {
            self.derecho_pase(x, y);
            return None;
        }
        self.clic_pase(x, y)
    }
    pub fn rueda_aparte(&mut self, dy: f64) {
        self.rueda_pase(dy);
    }
    pub fn terminar_pase(&mut self) -> Option<Orden2> {
        self.acabar_pase()
    }
    pub fn cursor_oculto(&self) -> bool {
        self.cursor_oculto_pase()
    }
    pub fn proximo_tic(&self) -> Option<Instant> {
        self.proximo_tic_pase()
    }
    pub fn tomar_cambio(&mut self) -> bool {
        self.tomar_cambio_pase()
    }
}
