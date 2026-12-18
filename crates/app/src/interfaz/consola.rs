//! Presenter console: the current and next slides, the speaker notes, a timer, the clock and
//! every slide in a strip to jump to. With two screens it fills the main window while the show
//! has its own; with one, C switches between it and the show. Slides are drawn once per change;
//! the only thing that changes by itself is the clock, at most once a second.
use super::laminas::Mando;
use super::proyector::{Mapa, Op};
use super::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const FONDO: u32 = 0x16191D;
const PANEL: u32 = 0x22262B;
const TEXTO: u32 = 0xE6E9ED;
const TENUE: u32 = 0x9BA4AF;
const ACENTO: u32 = 0x3D8BEB;
const ALTO_ARRIBA: f32 = 56.;
const ALTO_BOTONES: f32 = 46.;
/// Thumbnails kept at most, beyond those in sight.
const MAX_MINIS: usize = 400;

pub(super) struct Consola {
    /// Shown in the main window instead of the show (only with one screen).
    pub(super) visible: bool,
    /// Notes text size.
    pub(super) tam: f32,
    inicio: Instant,
    parado: Option<Instant>,
    /// Scroll of the thumbnail strip and of the notes, in logical pixels.
    desp: f32,
    pub(super) desp_notas: f32,
    /// Strip thumbnails by (slide, version), all of one size.
    minis: HashMap<(usize, u64), Mapa>,
    mini_px: (usize, usize),
    /// Current slide as shown, and the next one: (slide, clicks, version, w, h).
    actual: Option<((usize, usize, u64, usize, usize), Mapa)>,
    siguiente: Option<((usize, usize, u64, usize, usize), Mapa)>,
    /// Where the strip and the notes were last drawn, for the wheel.
    pub(super) tira: Caja,
    pub(super) notas: Caja,
    /// Position in the show last scrolled into view.
    visto: usize,
}

impl Consola {
    pub(super) fn nueva() -> Consola {
        Consola {
            visible: false,
            tam: 20.,
            inicio: Instant::now(),
            parado: None,
            desp: 0.,
            desp_notas: 0.,
            minis: HashMap::new(),
            mini_px: (0, 0),
            actual: None,
            siguiente: None,
            tira: [0.; 4],
            notas: [0.; 4],
            visto: usize::MAX,
        }
    }
    pub(super) fn transcurrido(&self) -> Duration {
        self.parado.unwrap_or_else(Instant::now).saturating_duration_since(self.inicio)
    }
    pub(super) fn pausar(&mut self) {
        match self.parado.take() {
            Some(t) => self.inicio += t.elapsed(),
            None => self.parado = Some(Instant::now()),
        }
    }
    pub(super) fn parado(&self) -> bool {
        self.parado.is_some()
    }
    pub(super) fn reiniciar(&mut self) {
        let ahora = Instant::now();
        self.inicio = ahora;
        if self.parado.is_some() {
            self.parado = Some(ahora);
        }
    }
    pub(super) fn letra(&mut self, d: i8) {
        self.tam = (self.tam + d as f32 * 2.).clamp(10., 60.);
    }
    /// Next time the timer or the clock shows another second.
    pub(super) fn proximo_tic(&self, ahora: Instant) -> Instant {
        let ms = if self.parado.is_some() {
            let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
            1000 - s.subsec_millis()
        } else {
            1000 - self.transcurrido().subsec_millis()
        };
        ahora + Duration::from_millis(ms.max(5) as u64)
    }
    pub(super) fn rodar(&mut self, en_tira: bool, dy: f32) {
        if en_tira {
            self.desp = (self.desp + dy).max(0.);
        } else {
            self.desp_notas = (self.desp_notas + dy).max(0.);
        }
    }
}

/// hh:mm:ss.
pub(super) fn reloj(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
/// Hours and minutes of the local time.
fn hora_local() -> (i32, i32) {
    // SAFETY: `time` with a null pointer only returns; `localtime_r` writes into our own `tm`.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return (0, 0);
        }
        (tm.tm_hour, tm.tm_min)
    }
}

/// Where a page of `pw`×`ph` fits inside a box, centred.
fn encajar(c: Caja, pw: f32, ph: f32) -> Caja {
    let k = (c[2] / pw.max(1.)).min(c[3] / ph.max(1.)).max(0.);
    let (w, h) = (pw * k, ph * k);
    [(c[0] + (c[2] - w) / 2.).round(), (c[1] + (c[3] - h) / 2.).round(), w.round(), h.round()]
}

impl App {
    /// Paints the presenter console over the whole canvas.
    pub(super) fn pintar_consola(&mut self, l: &mut Lienzo, w: usize, h: usize, e: f32) -> bool {
        let t = &OSCURO;
        let (aw, ah) = (w as f32 / e, h as f32 / e);
        l.rect(0., 0., w as f32, h as f32, FONDO);
        let Some(p) = self.pase.as_ref() else { return false };
        let (i, clic, n, pantalla, aparte) = (p.i, p.clic, p.orden.len(), p.pantalla, p.aparte);
        let k = p.orden.get(i).copied();
        let sig = p.orden.get(i + 1).copied();
        let (parado, pasado) = (p.consola.parado(), p.consola.transcurrido());
        let tam_notas = p.consola.tam;
        let Some((sw, sh)) = self.vista_pase().map(|v| v.medidas()) else { return false };
        let pasos = k.map_or(0, |k| self.pasos_pase(k));
        let mut o = vec![];

        // Top: where we are, the timer and the clock.
        o.push(Orden::Rect { x: 0., y: 0., w: aw, h: ALTO_ARRIBA, color: PANEL });
        let donde = match (k, pantalla) {
            (None, _) => "Fin de la presentación".to_string(),
            (Some(_), Some(0)) => trf!("Diapositiva {} de {} · pantalla negra", i + 1, n),
            (Some(_), Some(_)) => trf!("Diapositiva {} de {} · pantalla blanca", i + 1, n),
            (Some(_), None) if pasos > 0 => trf!("Diapositiva {} de {} · clic {} de {}", i + 1, n, clic, pasos),
            (Some(_), None) => trf!("Diapositiva {} de {}", i + 1, n),
        };
        self.recortado(&mut o, &donde, 16., ALTO_ARRIBA / 2., (aw * 0.33).max(40.), 18., TEXTO);
        let crono = reloj(pasado);
        let cw = self.ancho(&crono, 30., false);
        let cx = aw / 2. - cw / 2. - 60.;
        self.rotulo(&mut o, &crono, cx, ALTO_ARRIBA / 2., 30., if parado { 0xE8C46A } else { TEXTO }, false);
        let mut bx = cx + cw + 14.;
        bx += self.boton(&mut o, if parado { "Seguir" } else { "Pausa" }, bx, 12., 32., Accion::Proyector(Op::Pase(Mando::Pausa)), t) + 4.;
        self.boton(&mut o, "Reiniciar", bx, 12., 32., Accion::Proyector(Op::Pase(Mando::Reiniciar)), t);
        let (hh, mm) = hora_local();
        let hora = format!("{hh:02}:{mm:02}");
        let hw = self.ancho(&hora, 24., false);
        self.rotulo(&mut o, &hora, aw - hw - 18., ALTO_ARRIBA / 2., 24., TENUE, false);

        // Bottom: the strip of slides, and the buttons above it.
        let alto_tira = (ah * 0.17).clamp(80., 150.);
        let tira = [0., ah - alto_tira, aw, alto_tira];
        let botones_y = tira[1] - ALTO_BOTONES;
        o.push(Orden::Rect { x: 0., y: botones_y, w: aw, h: ALTO_BOTONES + alto_tira, color: PANEL });
        o.push(Orden::Rect { x: 0., y: tira[1], w: aw, h: 1., color: t.linea });
        let mut x = 12.;
        let negro = pantalla == Some(0);
        let mut v: Vec<(&str, Mando)> = vec![("◀  Anterior", Mando::Anterior), ("Siguiente  ▶", Mando::Siguiente), (if negro { "Volver de negro" } else { "Pantalla negra" }, Mando::Negro), ("A−", Mando::Letra(-1)), ("A+", Mando::Letra(1))];
        v.push(if aparte { ("Cambiar pantallas", Mando::Cambiar) } else { ("Ver la presentación (C)", Mando::Consola) });
        v.push(("Terminar", Mando::Terminar));
        for (s, m) in v {
            x += self.boton(&mut o, s, x, botones_y + 7., 32., Accion::Proyector(Op::Pase(m)), t) + 6.;
        }

        // Middle: the current slide, the next one and the notes.
        let medio = [16., ALTO_ARRIBA + 30., aw - 32., (botones_y - ALTO_ARRIBA - 46.).max(10.)];
        let izq = [medio[0], medio[1], (medio[2] * 0.6).round(), medio[3]];
        let der_x = izq[0] + izq[2] + 24.;
        let der = [der_x, medio[1], (medio[0] + medio[2] - der_x).max(10.), medio[3]];
        let caja_actual = encajar(izq, sw, sh);
        let alto_sig = (der[3] * 0.42).max(10.);
        let caja_sig = encajar([der[0], der[1], der[2], alto_sig], sw, sh);
        let caja_sig = [der[0], caja_sig[1], caja_sig[2], caja_sig[3]];
        self.rotulo(&mut o, "Actual", caja_actual[0], medio[1] - 14., 14., TENUE, false);
        self.rotulo(&mut o, if sig.is_some() { "Siguiente" } else { "Siguiente: fin de la presentación" }, caja_sig[0], medio[1] - 14., 14., TENUE, false);
        let notas_y = caja_sig[1] + caja_sig[3] + 34.;
        let notas = [der[0], notas_y, der[2], (der[1] + der[3] - notas_y).max(0.)];
        self.rotulo(&mut o, "Notas", notas[0], notas_y - 14., 14., TENUE, false);
        self.pintor.pintar(l, &o, e, 0., 0.);
        o.clear();

        // Slide images, drawn again only when they change.
        let px = |c: Caja| ((c[2] * e).round().max(1.) as usize, (c[3] * e).round().max(1.) as usize);
        if let Some(k) = k {
            let ver = self.vista_pase().map_or(0, |v| v.ver(k));
            let (wp, hp) = px(caja_actual);
            let clave = (k, clic, ver, wp, hp);
            if self.pase.as_ref().and_then(|p| p.consola.actual.as_ref()).is_none_or(|c| c.0 != clave) {
                let m = self.pagina_pase(k, clic).map(|g| Mapa::de(&g, wp, hp, 0xFFFFFF, &mut self.pintor));
                if let (Some(p), Some(m)) = (self.pase.as_mut(), m) {
                    p.consola.actual = Some((clave, m));
                }
            }
            if let Some((_, m)) = self.pase.as_ref().and_then(|p| p.consola.actual.as_ref()) {
                l.volcar((caja_actual[0] * e).round() as i32, (caja_actual[1] * e).round() as i32, m.w, m.h, &m.px);
            }
            if pantalla.is_some() {
                l.velo(caja_actual[0] * e, caja_actual[1] * e, caja_actual[2] * e, caja_actual[3] * e, pantalla.unwrap_or(0), 0.75);
            }
        }
        match sig {
            Some(k2) => {
                let ver = self.vista_pase().map_or(0, |v| v.ver(k2));
                let (wp, hp) = px(caja_sig);
                let clave = (k2, 0, ver, wp, hp);
                if self.pase.as_ref().and_then(|p| p.consola.siguiente.as_ref()).is_none_or(|c| c.0 != clave) {
                    let f = &mut self.fuentes;
                    let id = self.pase.as_ref().map_or(0, |p| p.pestana_id());
                    let g = match self.pestanas.iter_mut().find(|x| x.id == id).map(|p| &mut p.vista) {
                        Some(Vista::Laminas(v)) => v.pagina(k2, f),
                        _ => None,
                    };
                    let m = g.map(|g| Mapa::de(&g, wp, hp, 0xFFFFFF, &mut self.pintor));
                    if let (Some(p), Some(m)) = (self.pase.as_mut(), m) {
                        p.consola.siguiente = Some((clave, m));
                    }
                }
                if let Some((_, m)) = self.pase.as_ref().and_then(|p| p.consola.siguiente.as_ref()) {
                    l.volcar((caja_sig[0] * e).round() as i32, (caja_sig[1] * e).round() as i32, m.w, m.h, &m.px);
                }
            }
            None => l.rect(caja_sig[0] * e, caja_sig[1] * e, caja_sig[2] * e, caja_sig[3] * e, 0),
        }
        for c in [caja_actual, caja_sig] {
            o.extend(dibujo::marco(c[0] - 1., c[1] - 1., c[2] + 2., c[3] + 2., 1., t.linea));
        }

        // Speaker notes, wrapped to the column, at the chosen size.
        let texto = k.and_then(|k| self.vista_pase().map(|v| v.notas_de(k))).unwrap_or_default();
        o.push(Orden::Rect { x: notas[0], y: notas[1], w: notas[2], h: notas[3], color: PANEL });
        let paso = tam_notas * 1.3;
        let lineas = if texto.trim().is_empty() { vec![] } else { self.lineas(&texto, (notas[2] - 24.).max(20.), tam_notas, 2000) };
        let caben = ((notas[3] - 16.) / paso).floor().max(0.);
        let sobra = (lineas.len() as f32 - caben).max(0.) * paso;
        let desp = self.pase.as_ref().map_or(0., |p| p.consola.desp_notas).min(sobra);
        if let Some(p) = self.pase.as_mut() {
            p.consola.desp_notas = desp;
            p.consola.notas = notas;
        }
        o.push(Orden::Recorte { x: notas[0], y: notas[1], w: notas[2], h: notas[3] });
        if lineas.is_empty() {
            self.rotulo(&mut o, "Esta diapositiva no tiene notas", notas[0] + 12., notas[1] + 22., 15., TENUE, false);
        }
        let primera = (desp / paso).floor() as usize;
        for (j, s) in lineas.iter().enumerate().skip(primera) {
            let y = notas[1] + 10. + j as f32 * paso - desp + paso / 2.;
            if y > notas[1] + notas[3] + paso {
                break;
            }
            self.rotulo(&mut o, s, notas[0] + 12., y, tam_notas, TEXTO, false);
        }
        o.push(Orden::FinRecorte);
        self.pintor.pintar(l, &o, e, 0., 0.);
        o.clear();

        // The strip: every slide of the show, numbered, the current one marked.
        self.tira_consola(l, &mut o, tira, e, sw, sh);
        self.pintor.pintar(l, &o, e, 0., 0.);
        true
    }
    fn tira_consola(&mut self, l: &mut Lienzo, o: &mut Vec<Orden>, tira: Caja, e: f32, sw: f32, sh: f32) {
        let Some(p) = self.pase.as_ref() else { return };
        let (orden, i) = (p.orden.clone(), p.i);
        let mh = (tira[3] - 34.).max(10.);
        let mw = (mh * sw / sh.max(1.)).round();
        let paso = mw + 14.;
        let total = 14. + orden.len() as f32 * paso;
        let (wp, hp) = ((mw * e).round().max(1.) as usize, (mh * e).round().max(1.) as usize);
        let Some(p) = self.pase.as_mut() else { return };
        let c = &mut p.consola;
        c.tira = tira;
        if c.mini_px != (wp, hp) {
            c.minis.clear();
            c.mini_px = (wp, hp);
        }
        // The current slide scrolls into view when it changes.
        if c.visto != i {
            c.visto = i;
            let x = 14. + i as f32 * paso;
            if x < c.desp {
                c.desp = x - 14.;
            } else if x + paso > c.desp + tira[2] {
                c.desp = x + paso - tira[2] + 14.;
            }
        }
        c.desp = c.desp.min((total - tira[2]).max(0.)).max(0.);
        let desp = c.desp;
        let primera = ((desp - 14.) / paso).floor().max(0.) as usize;
        l.meter_recorte(tira[0] * e, tira[1] * e, tira[2] * e, tira[3] * e);
        for (n, k) in orden.iter().enumerate().skip(primera) {
            let x = tira[0] + 14. + n as f32 * paso - desp;
            if x > tira[0] + tira[2] {
                break;
            }
            let y = tira[1] + 8.;
            let ver = self.vista_pase().map_or(0, |v| v.ver(*k));
            let hay = self.pase.as_ref().is_some_and(|p| p.consola.minis.contains_key(&(*k, ver)));
            if !hay {
                let f = &mut self.fuentes;
                let id = self.pase.as_ref().map_or(0, |p| p.pestana_id());
                let g = match self.pestanas.iter_mut().find(|x| x.id == id).map(|p| &mut p.vista) {
                    Some(Vista::Laminas(v)) => v.pagina(*k, f),
                    _ => None,
                };
                if let (Some(g), Some(_)) = (g, self.pase.as_ref()) {
                    let m = Mapa::de(&g, wp, hp, 0xFFFFFF, &mut self.pintor);
                    if let Some(p) = self.pase.as_mut() {
                        if p.consola.minis.len() > MAX_MINIS {
                            p.consola.minis.clear();
                        }
                        p.consola.minis.insert((*k, ver), m);
                    }
                }
            }
            if n == i {
                l.rect((x - 3.) * e, (y - 3.) * e, (mw + 6.) * e, (mh + 6.) * e, ACENTO);
            }
            if let Some(m) = self.pase.as_ref().and_then(|p| p.consola.minis.get(&(*k, ver))) {
                l.volcar((x * e).round() as i32, (y * e).round() as i32, m.w, m.h, &m.px);
            }
            let c = [x, y, mw, mh + 22.];
            self.zonas.push((c, Accion::Proyector(Op::Pase(Mando::Ir(n as u32)))));
            self.rotulo(o, &(k + 1).to_string(), x + mw / 2., y + mh + 13., 13., if n == i { ACENTO } else { TENUE }, true);
        }
        l.sacar_recorte();
    }
    /// A click in the console: its buttons and thumbnails.
    pub(super) fn pulsar_consola(&mut self, x: f32, y: f32) -> Option<Orden2> {
        self.raton = (x, y);
        match self.zona(x, y) {
            Some(Accion::Proyector(o @ Op::Pase(_))) => self.op_pase(o),
            _ => None,
        }
    }
    /// The wheel in the console: the strip or the notes scroll; elsewhere it moves the show.
    pub(super) fn rueda_consola(&mut self, dy: f64) {
        let (x, y) = self.raton;
        let Some(p) = self.pase.as_mut() else { return };
        let c = &mut p.consola;
        if dentro(c.tira, x, y) {
            c.rodar(true, dy as f32);
        } else if dentro(c.notas, x, y) {
            c.rodar(false, dy as f32);
        } else {
            self.rueda_pase(dy);
        }
    }
}
