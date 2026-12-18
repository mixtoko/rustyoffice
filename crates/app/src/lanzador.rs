//! RustyOffice window without files: new document, open, and recent files.
//! Whatever is chosen opens in its component and the launcher closes.
use crate::apoyo;
use crate::componente::{Componente, EDITORES};
use crate::interfaz::{Cursor, Emisor, Evento, Mods, Orden2, Tecla};
use crate::recientes::{self, Reciente};
use crate::reparto;
use crate::{dentro, Caja, Tema};
use dibujo::{Fuentes, Lienzo, Orden, Pintor};
use std::path::PathBuf;

const PANEL: f32 = 248.;
const FILA: f32 = 52.;
const ARRIBA: f32 = 58.;
const TAM: f32 = 14.;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Boton {
    Nuevo(Componente),
    Plantillas,
    Abrir,
    Fila(usize),
    Quitar(usize),
    /// The donate link at the bottom of the panel.
    Donar,
    Aviso(apoyo::Pieza),
}

pub struct Lanzador {
    fuentes: Fuentes,
    pintor: Pintor,
    oscuro: bool,
    lista: Vec<Reciente>,
    /// Whether each one is still in place; empty while it is being checked.
    existe: Vec<bool>,
    zonas: Vec<(Caja, Boton)>,
    raton: (f32, f32),
    elegida: Option<usize>,
    /// Scroll offset of the list, in pixels.
    baja: f32,
    /// Visible height of the list in the last draw.
    alto_lista: f32,
    nota: Option<String>,
    soltando: bool,
    /// What is handed over as soon as the activation token arrives.
    pendiente: Vec<(Componente, Vec<PathBuf>)>,
    /// Donate link; `None` hides it.
    donar: Option<&'static str>,
    /// The donate banner of this session, at the bottom.
    aviso: bool,
}

impl Lanzador {
    pub fn nuevo(emisor: Emisor, oscuro: bool) -> Lanzador {
        Lanzador::con_lista(emisor, oscuro, recientes::leer())
    }
    fn con_lista(emisor: Emisor, oscuro: bool, lista: Vec<Reciente>) -> Lanzador {
        // Checking whether they exist can take a while (network drives): in another thread.
        let rutas: Vec<PathBuf> = lista.iter().map(|r| r.ruta.clone()).collect();
        let em = emisor;
        std::thread::spawn(move || em(Evento::Existen(rutas.iter().map(|r| r.is_file()).collect())));
        Lanzador {
            fuentes: Fuentes::default(),
            pintor: Pintor::default(),
            oscuro,
            lista,
            existe: vec![],
            zonas: vec![],
            raton: (-1., -1.),
            elegida: None,
            baja: 0.,
            alto_lista: 0.,
            nota: None,
            soltando: false,
            pendiente: vec![],
            donar: apoyo::enlace(apoyo::DONAR),
            aviso: apoyo::aviso_al_empezar(),
        }
    }
    fn tema(&self) -> &'static Tema {
        crate::interfaz::tema_de(self.oscuro)
    }
    fn existe(&self, i: usize) -> bool {
        self.existe.get(i).copied().unwrap_or(true)
    }

    // ---------- Actions ----------

    /// Opens the files in their components.
    fn repartir(&mut self, v: Vec<PathBuf>) -> Option<Orden2> {
        self.entregar(reparto::agrupar(v, Componente::Folio))
    }
    /// First a token is requested, so that the window receiving this comes to the front.
    fn entregar(&mut self, g: Vec<(Componente, Vec<PathBuf>)>) -> Option<Orden2> {
        if g.is_empty() {
            return None;
        }
        self.pendiente = g;
        Some(Orden2::Testigo)
    }
    fn hacer(&mut self, b: Boton) -> Option<Orden2> {
        self.nota = None;
        match b {
            Boton::Nuevo(c) if !c.ficha().crea => {
                self.nota = Some(trf!("{} todavía no sabe crear documentos nuevos", c.nombre()));
                None
            }
            Boton::Nuevo(c) => self.entregar(vec![(c, vec![reparto::NUEVO.into()])]),
            Boton::Abrir => Some(Orden2::Dialogo),
            // The gallery has a tab per component: it opens in a RustyWriter window.
            Boton::Plantillas => self.entregar(vec![(Componente::Folio, vec![reparto::PLANTILLAS.into()])]),
            Boton::Donar => self.donar.map(|u| Orden2::Fuera(u.into())),
            Boton::Aviso(p) => {
                self.aviso = false;
                match p {
                    apoyo::Pieza::Donar => return self.donar.map(|u| Orden2::Fuera(u.into())),
                    apoyo::Pieza::NoMostrar => apoyo::no_volver_a_mostrar(),
                    apoyo::Pieza::Cerrar => {}
                }
                None
            }
            Boton::Fila(i) => {
                self.elegida = Some(i);
                let r = self.lista.get(i)?.ruta.clone();
                if !r.is_file() {
                    if let Some(e) = self.existe.get_mut(i) {
                        *e = false;
                    }
                    self.nota = Some(crate::idioma::tr("Ese archivo ya no está en su sitio: quítalo de la lista con ×").into());
                    return None;
                }
                self.repartir(vec![r])
            }
            Boton::Quitar(i) => {
                if i < self.lista.len() {
                    let r = self.lista.remove(i);
                    if i < self.existe.len() {
                        self.existe.remove(i);
                    }
                    self.elegida = self.elegida.filter(|_| !self.lista.is_empty()).map(|e| e.min(self.lista.len() - 1));
                    std::thread::spawn(move || recientes::quitar(&r.ruta));
                }
                None
            }
        }
    }
    fn zona(&self, x: f32, y: f32) -> Option<Boton> {
        self.zonas.iter().rev().find(|z| dentro(z.0, x, y)).map(|z| z.1)
    }
    /// Scrolls the selected one into view.
    fn a_la_vista(&mut self) {
        if let Some(i) = self.elegida {
            let y = i as f32 * FILA;
            self.baja = self.baja.min(y).max(y + FILA - self.alto_lista);
            self.acotar();
        }
    }
    fn acotar(&mut self) {
        let max = (self.lista.len() as f32 * FILA - self.alto_lista).max(0.);
        self.baja = self.baja.clamp(0., max);
    }

    // ---------- Drawing ----------

    /// Interface string, in the interface language.
    #[allow(clippy::too_many_arguments)]
    fn rotulo(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, tam: f32, color: u32, negrita: bool) -> f32 {
        self.rotulo_crudo(o, crate::idioma::tr(s), x, y, tam, color, negrita)
    }
    /// File names, folders and dates: drawn as they are.
    #[allow(clippy::too_many_arguments)]
    fn rotulo_crudo(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, tam: f32, color: u32, negrita: bool) -> f32 {
        let c = self.fuentes.buscar("Carlito", negrita, false);
        let forma = self.fuentes.formar(&c, s);
        let w = forma.ancho * tam;
        o.push(Orden::Texto { x, y: y + c.altura_x * tam * 0.62, tam, color, forma, giro: 0. });
        w
    }
    fn ancho(&mut self, s: &str, tam: f32) -> f32 {
        let c = self.fuentes.buscar("Carlito", false, false);
        self.fuentes.ancho(&c, crate::idioma::tr(s)) * tam
    }
    /// Text no wider than `w`, cut with an ellipsis. Never translated: names and paths.
    #[allow(clippy::too_many_arguments)]
    fn recortado(&mut self, o: &mut Vec<Orden>, s: &str, x: f32, y: f32, w: f32, tam: f32, color: u32, negrita: bool) {
        let s: String = s.chars().take(300).map(|c| if c.is_control() { ' ' } else { c }).collect();
        let c = self.fuentes.buscar("Carlito", negrita, false);
        let f = self.fuentes.formar(&c, &s);
        if f.ancho * tam <= w {
            self.rotulo_crudo(o, &s, x, y, tam, color, negrita);
            return;
        }
        let mut b = f.byte_en(((w - tam * 0.8) / tam).max(0.)).min(s.len());
        while !s.is_char_boundary(b) {
            b -= 1;
        }
        let s = format!("{}…", s[..b].trim_end());
        self.rotulo_crudo(o, &s, x, y, tam, color, negrita);
    }

    fn panel(&mut self, o: &mut Vec<Orden>, ah: f32, t: &Tema) {
        o.push(Orden::Rect { x: 0., y: 0., w: PANEL, h: ah, color: t.barra });
        o.push(Orden::Rect { x: PANEL - 1., y: 0., w: 1., h: ah, color: t.linea });
        icono(o, Componente::Oficina, 22., 18., 30.);
        self.rotulo(o, Componente::Oficina.nombre(), 62., 33., 22., t.texto, true);
        let mut y = 74.;
        let botones: Vec<(Boton, &str, &str)> = EDITORES.iter().map(|c| (Boton::Nuevo(*c), c.ficha().nuevo, "")).chain([(Boton::Plantillas, "Desde plantilla…", ""), (Boton::Abrir, "Abrir…", "Ctrl+O")]).collect();
        for (b, s, atajo) in botones {
            if b == Boton::Abrir {
                o.push(Orden::Rect { x: 20., y: y + 6., w: PANEL - 40., h: 1., color: t.linea });
                y += 13.;
            }
            let c = [12., y, PANEL - 24., 42.];
            if dentro(c, self.raton.0, self.raton.1) {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.encima });
            }
            match b {
                Boton::Nuevo(k) => icono(o, k, 22., y + 9., 24.),
                Boton::Plantillas => icono(o, Componente::Oficina, 22., y + 9., 24.),
                _ => carpeta(o, 22., y + 9., 24., t.tenue),
            }
            let apagado = matches!(b, Boton::Nuevo(k) if !k.ficha().crea);
            self.rotulo(o, s, 58., y + 21., 15., if apagado { t.tenue } else { t.texto }, false);
            if !atajo.is_empty() {
                let w = self.ancho(atajo, 12.5);
                self.rotulo(o, atajo, PANEL - 24. - w, y + 21., 12.5, t.tenue, false);
            }
            self.zonas.push((c, b));
            y += 44.;
        }
        self.pie(o, ah, t);
    }
    /// Version and, if there is one, the donate link: small, at the bottom, never in the way.
    fn pie(&mut self, o: &mut Vec<Orden>, ah: f32, t: &Tema) {
        let y = ah - 22.;
        let v = trf!("Versión {}", apoyo::VERSION);
        self.rotulo(o, &v, 22., y, 12.5, t.tenue, false);
        let Some(_) = self.donar else { return };
        let w = self.ancho(apoyo::ROTULO, 12.5);
        let x = PANEL - 22. - w;
        let c = [x - 4., y - 11., w + 8., 22.];
        let encima = dentro(c, self.raton.0, self.raton.1);
        let color = if encima { t.acento } else { t.tenue };
        self.rotulo(o, apoyo::ROTULO, x, y, 12.5, color, false);
        if encima {
            o.push(Orden::Rect { x, y: y + 7., w, h: 1., color });
        }
        self.zonas.push((c, Boton::Donar));
    }

    fn lista(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let x0 = PANEL;
        let w = aw - x0;
        o.push(Orden::Rect { x: x0, y: 0., w, h: ah, color: t.campo });
        self.rotulo(o, "Recientes", x0 + 24., 32., 17., t.texto, true);
        let pie = if self.nota.is_some() { 34. } else { 0. };
        self.alto_lista = (ah - ARRIBA - pie).max(0.);
        self.acotar();
        if self.lista.is_empty() {
            let s = "Aquí saldrán los documentos que abras";
            let a = self.ancho(s, 15.);
            self.rotulo(o, s, x0 + (w - a) / 2., ARRIBA + self.alto_lista / 2. - 10., 15., t.tenue, false);
            return;
        }
        o.push(Orden::Recorte { x: x0, y: ARRIBA, w, h: self.alto_lista });
        let primera = (self.baja / FILA) as usize;
        let cuantas = (self.alto_lista / FILA).ceil() as usize + 1;
        for i in primera..(primera + cuantas).min(self.lista.len()) {
            let y = ARRIBA + i as f32 * FILA - self.baja;
            let c = [x0 + 8., y, w - 16., FILA - 2.];
            let encima = dentro(c, self.raton.0, self.raton.1) && self.raton.1 >= ARRIBA && self.raton.1 < ARRIBA + self.alto_lista;
            if self.elegida == Some(i) {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.cabecera_activa });
            } else if encima {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.encima });
            }
            let r = self.lista[i].clone();
            let esta = self.existe(i);
            let k = Componente::de_extension(&r.ruta);
            match k {
                Some(k) => icono(o, k, x0 + 22., y + 12., 26.),
                None => carpeta(o, x0 + 22., y + 12., 26., t.tenue),
            }
            if !esta {
                // Dimmed: the icon sits behind a veil of the background colour.
                o.push(Orden::Velo { x: x0 + 20., y: y + 10., w: 30., h: 30., color: t.campo, alfa: 0.6 });
            }
            let fecha = recientes::fecha_local(r.cuando);
            let cara = self.fuentes.buscar("Carlito", false, false);
            let wf = self.fuentes.ancho(&cara, &fecha) * 12.5;
            let derecha = x0 + w - 24.;
            let nombre = r.ruta.file_name().map_or_else(|| r.ruta.display().to_string(), |n| n.to_string_lossy().into_owned());
            let hueco = (derecha - wf - 16. - (x0 + 62.)).max(10.);
            self.recortado(o, &nombre, x0 + 62., y + 18., hueco, 15., if esta { t.texto } else { t.tenue }, false);
            let donde = if esta { recientes::carpeta(&r.ruta) } else { trf!("No está · {}", recientes::carpeta(&r.ruta)) };
            self.recortado(o, &donde, x0 + 62., y + 36., hueco, 12.5, t.tenue, false);
            if encima || self.elegida == Some(i) {
                // To remove it from the list.
                let q = [derecha - 24., y + (FILA - 2.) / 2. - 12., 24., 24.];
                if dentro(q, self.raton.0, self.raton.1) {
                    o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.linea });
                }
                aspa(o, q[0] + 12., q[1] + 12., 4.5, t.texto);
                self.zonas.push((c, Boton::Fila(i)));
                self.zonas.push((q, Boton::Quitar(i)));
            } else {
                self.rotulo_crudo(o, &fecha, derecha - wf, y + 26., 12.5, t.tenue, false);
                self.zonas.push((c, Boton::Fila(i)));
            }
        }
        o.push(Orden::FinRecorte);
        // What sticks out of the list cannot be clicked.
        self.zonas.retain(|z| !matches!(z.1, Boton::Fila(_) | Boton::Quitar(_)) || (z.0[1] + z.0[3] > ARRIBA && z.0[1] < ARRIBA + self.alto_lista));
        let total = self.lista.len() as f32 * FILA;
        if total > self.alto_lista {
            let g = (self.alto_lista / total * self.alto_lista).max(24.);
            let p = self.baja / (total - self.alto_lista) * (self.alto_lista - g);
            o.push(Orden::Rect { x: aw - 7., y: ARRIBA + p, w: 4., h: g, color: t.tirador });
        }
    }
}

/// Component icon, like the ones in `instalacion/`: `s` is the side.
fn icono(o: &mut Vec<Orden>, c: Componente, x: f32, y: f32, s: f32) {
    let k = s / 128.;
    let r = |o: &mut Vec<Orden>, a: f32, b: f32, w: f32, h: f32, color: u32| o.push(Orden::Poligono { puntos: redondo(x + a * k, y + b * k, w * k, h * k, 9. * k), color });
    let raya = |o: &mut Vec<Orden>, a: f32, b: f32, w: f32, h: f32, color: u32| o.push(Orden::Rect { x: x + a * k, y: y + b * k, w: w * k, h: h * k, color });
    let ficha = c.ficha();
    match c {
        Componente::Folio => {
            r(o, 22., 8., 84., 112., ficha.color);
            for (i, l) in [52., 52., 52., 32.].iter().enumerate() {
                raya(o, 38., 34. + i as f32 * 18., *l, 8., 0xFFFFFF);
            }
        }
        Componente::Abaco => {
            r(o, 10., 14., 108., 100., ficha.color);
            for b in [41., 66., 91.] {
                raya(o, 10., b, 108., 6., 0xFFFFFF);
            }
            for a in [43., 79.] {
                raya(o, a, 14., 6., 100., 0xFFFFFF);
            }
        }
        Componente::Proyector => {
            r(o, 8., 20., 112., 76., ficha.color);
            o.push(Orden::Poligono { puntos: vec![(x + 52. * k, y + 40. * k), (x + 52. * k, y + 76. * k), (x + 82. * k, y + 58. * k)], color: 0xFFFFFF });
            raya(o, 60., 96., 8., 16., ficha.color);
            r(o, 40., 110., 48., 8., ficha.color);
        }
        Componente::Trazo => {
            r(o, 10., 10., 108., 108., ficha.color);
            o.push(Orden::Poligono { puntos: redondo(x + 26. * k, y + 26. * k, 44. * k, 44. * k, 22. * k), color: 0xFFFFFF });
            o.push(Orden::Poligono { puntos: vec![(x + 82. * k, y + 50. * k), (x + 106. * k, y + 94. * k), (x + 58. * k, y + 94. * k)], color: 0xFFFFFF });
            raya(o, 24., 92., 40., 8., 0xFFFFFF);
        }
        Componente::Oficina => {
            r(o, 48., 4., 70., 88., Componente::Proyector.ficha().color);
            r(o, 32., 16., 72., 92., Componente::Abaco.ficha().color);
            r(o, 14., 28., 72., 94., Componente::Folio.ficha().color);
            for (i, l) in [44., 44., 44., 28.].iter().enumerate() {
                raya(o, 28., 49. + i as f32 * 14., *l, 6., 0xFFFFFF);
            }
        }
    }
    // Only on the big one: on the small ones in the list it would be noise.
    if s >= 30. {
        engranaje(o, x, y, k);
    }
}
/// The rusty gear of the icons, in the corner; `k` is the scale relative to 128.
fn engranaje(o: &mut Vec<Orden>, x: f32, y: f32, k: f32) {
    let (cx, cy) = (x + 106. * k, y + 106. * k);
    let circulo = |r: f32| redondo(cx - r * k, cy - r * k, 2. * r * k, 2. * r * k, r * k);
    o.push(Orden::Poligono { puntos: circulo(21.), color: 0xFFFFFF });
    // Eight teeth: each one, two points outside and two inside.
    let puntos = (0..32)
        .map(|i| {
            let a = (i as f32 * 11.25 + 5.6).to_radians();
            let r = if (i / 2) % 2 == 0 { 19. } else { 12. };
            (cx + r * k * a.cos(), cy + r * k * a.sin())
        })
        .collect();
    o.push(Orden::Poligono { puntos, color: 0xB7410E });
    o.push(Orden::Poligono { puntos: circulo(4.5), color: 0xFFFFFF });
}
/// Simple folder for «Abrir» and for whatever belongs to no component.
fn carpeta(o: &mut Vec<Orden>, x: f32, y: f32, s: f32, color: u32) {
    let k = s / 24.;
    o.push(Orden::Poligono { puntos: vec![(x + 2. * k, y + 5. * k), (x + 9. * k, y + 5. * k), (x + 11. * k, y + 7. * k), (x + 22. * k, y + 7. * k), (x + 22. * k, y + 20. * k), (x + 2. * k, y + 20. * k)], color });
}
fn aspa(o: &mut Vec<Orden>, x: f32, y: f32, r: f32, color: u32) {
    for s in [1., -1.] {
        o.push(Orden::Linea { x0: x - r, y0: y - r * s, x1: x + r, y1: y + r * s, grosor: 1.4, color, patron: dibujo::Patron::Continuo });
    }
}
/// Rounded rectangle as a polygon.
fn redondo(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<(f32, f32)> {
    let r = r.min(w / 2.).min(h / 2.);
    let mut v = Vec::with_capacity(24);
    for (cx, cy, a0) in [(x + w - r, y + r, -90f32), (x + w - r, y + h - r, 0.), (x + r, y + h - r, 90.), (x + r, y + r, 180.)] {
        for i in 0..=5 {
            let a = (a0 + i as f32 * 18.).to_radians();
            v.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    v
}

impl crate::ventana::Pantalla for Lanzador {
    fn id(&self) -> &'static str {
        Componente::Oficina.id()
    }
    fn tamano(&self) -> ((f64, f64), (f64, f64)) {
        ((760., 480.), (560., 340.))
    }
    fn pintar(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        let t = self.tema();
        let (aw, ah) = (w as f32 / e, h as f32 / e);
        self.zonas.clear();
        let mut o = vec![];
        // The banner takes the bottom: the rest is laid out as in a shorter window.
        let aviso = if self.aviso && self.donar.is_some() { apoyo::alto(&mut self.fuentes, aw) } else { 0. };
        let ah = ah - aviso;
        self.panel(&mut o, ah, t);
        self.lista(&mut o, aw, ah, t);
        if aviso > 0. {
            let z = apoyo::pintar(&mut o, &mut self.fuentes, 0., ah, aw, self.raton, t);
            self.zonas.extend(z.into_iter().map(|(c, p)| (c, Boton::Aviso(p))));
        }
        if let Some(n) = self.nota.clone() {
            o.push(Orden::Rect { x: PANEL, y: ah - 34., w: aw - PANEL, h: 34., color: t.aviso });
            self.recortado(&mut o, &n, PANEL + 20., ah - 17., aw - PANEL - 40., TAM, t.texto, false);
        }
        if self.soltando {
            o.push(Orden::Velo { x: 0., y: 0., w: aw, h: ah, color: t.acento, alfa: 0.25 });
            o.extend(dibujo::marco(0., 0., aw, ah, 3., t.acento));
            let s = "Suelta para abrir";
            let a = self.ancho(s, 20.);
            self.rotulo(&mut o, s, (aw - a) / 2., ah / 2., 20., t.texto, false);
        }
        let mut l = Lienzo::nuevo(px, w, h);
        l.rect(0., 0., w as f32, h as f32, t.fondo);
        self.pintor.pintar(&mut l, &o, e, 0., 0.);
    }
    fn incompleto(&self) -> bool {
        false
    }
    fn titulo(&self) -> String {
        Componente::Oficina.nombre().into()
    }
    fn medida(&self) -> Option<bool> {
        Some(true)
    }
    fn evento(&mut self, e: Evento) -> Option<Orden2> {
        match e {
            Evento::Abrir(v) => {
                self.soltando = false;
                return self.repartir(v);
            }
            Evento::Existen(v) if v.len() == self.lista.len() => self.existe = v,
            Evento::Oscuro(o) => self.oscuro = o,
            Evento::Arrastrando(b) => self.soltando = b,
            _ => {}
        }
        None
    }
    fn comprobar(&mut self) {}
    fn mover(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        let antes = self.zona(self.raton.0, self.raton.1);
        let dentro_antes = self.raton.0 >= PANEL;
        self.raton = (x, y);
        let ahora = self.zona(x, y);
        let cursor = if ahora.is_some() { Cursor::Mano } else { Cursor::Flecha };
        // When changing row the × appears or goes away, even when staying in the same zone.
        (antes != ahora || dentro_antes != (x >= PANEL), cursor)
    }
    fn pulsar(&mut self, x: f32, y: f32, _: Mods, _: u32) -> Option<Orden2> {
        self.raton = (x, y);
        let b = self.zona(x, y)?;
        self.hacer(b)
    }
    fn soltar(&mut self, _: f32, _: f32) -> Option<Orden2> {
        None
    }
    fn pulsar_medio(&mut self, _: f32, _: f32) {}
    fn pulsar_derecho(&mut self, _: f32, _: f32) {}
    fn rueda(&mut self, _: f64, dy: f64, _: Mods) {
        self.baja += dy as f32;
        self.acotar();
    }
    fn tecla(&mut self, k: Tecla, m: Mods, _: Option<&str>) -> Option<Orden2> {
        let n = self.lista.len();
        let pagina = ((self.alto_lista / FILA) as usize).max(1);
        let mover = |e: Option<usize>, d: isize| -> Option<usize> {
            (n > 0).then(|| e.map_or(if d > 0 { 0 } else { n - 1 }, |e| (e as isize + d).clamp(0, n as isize - 1) as usize))
        };
        match k {
            Tecla::Letra('o') if m.ctrl => return Some(Orden2::Dialogo),
            Tecla::Letra('q' | 'w') if m.ctrl => return Some(Orden2::Salir),
            Tecla::Esc => return Some(Orden2::Salir),
            Tecla::Aba => self.elegida = mover(self.elegida, 1),
            Tecla::Arr => self.elegida = mover(self.elegida, -1),
            Tecla::AvPag => self.elegida = mover(self.elegida, pagina as isize),
            Tecla::RePag => self.elegida = mover(self.elegida, -(pagina as isize)),
            Tecla::Inicio => self.elegida = mover(Some(0), 0),
            Tecla::Fin => self.elegida = mover(Some(n.saturating_sub(1)), 0),
            Tecla::Intro => {
                let i = self.elegida.or((n > 0).then_some(0))?;
                return self.hacer(Boton::Fila(i));
            }
            Tecla::Supr => {
                let i = self.elegida?;
                return self.hacer(Boton::Quitar(i));
            }
            _ => return None,
        }
        self.a_la_vista();
        None
    }
    fn pegar(&mut self, _: &str) {}
    fn coma_decimal(&self) -> bool {
        false
    }
    fn salir(&mut self) -> Option<Orden2> {
        Some(Orden2::Salir)
    }
    fn vaciar(&mut self) {}
    /// Hands over what is pending. If all goes well, the launcher is no longer needed.
    fn con_testigo(&mut self) -> Option<Orden2> {
        let g = std::mem::take(&mut self.pendiente);
        if g.is_empty() {
            return None;
        }
        let mut fallo = None;
        for (c, v) in g {
            if let Err(e) = reparto::pasar(c, v) {
                fallo = Some(e);
            }
        }
        match fallo {
            None => Some(Orden2::Salir),
            Some(e) => {
                self.nota = Some(e);
                None
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::ventana::Pantalla;
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::{Arc, Mutex};

    fn lanzador(lista: Vec<Reciente>) -> (Lanzador, Receiver<Evento>) {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        (Lanzador::con_lista(Arc::new(move |e| drop(tx.lock().unwrap().send(e))), false, lista), rx)
    }
    fn pintar(l: &mut Lanzador) {
        let mut px = vec![0; 760 * 480];
        l.pintar(&mut px, 760, 480, 1.);
    }
    fn centro(l: &Lanzador, b: Boton) -> (f32, f32) {
        let c = l.zonas.iter().find(|z| z.1 == b).unwrap_or_else(|| panic!("{b:?} no está")).0;
        (c[0] + c[2] / 2., c[1] + c[3] / 2.)
    }
    fn lista(n: usize) -> Vec<Reciente> {
        let d = std::env::temp_dir();
        let exts = ["docx", "xlsx", "pptx", "odt", "txt"];
        (0..n).map(|i| Reciente { ruta: d.join(format!("oficina-lanzador-no-existe-{i}.{}", exts[i % 5])), cuando: 1_800_000_000 - i as u64 * 50_000 }).collect()
    }

    #[test]
    fn nuevo_y_abrir() {
        let (mut l, _rx) = lanzador(vec![]);
        pintar(&mut l);
        let (x, y) = centro(&l, Boton::Nuevo(Componente::Abaco));
        assert_eq!(l.pulsar(x, y, Mods::default(), 1), Some(Orden2::Testigo));
        assert_eq!(l.con_testigo(), Some(Orden2::Salir));
        assert!(reparto::PASADOS.lock().unwrap().contains(&(Componente::Abaco, vec![PathBuf::from(reparto::NUEVO)])));
        let (x, y) = centro(&l, Boton::Nuevo(Componente::Proyector));
        assert_eq!(l.pulsar(x, y, Mods::default(), 1), Some(Orden2::Testigo));
        assert_eq!(l.con_testigo(), Some(Orden2::Salir));
        assert!(reparto::PASADOS.lock().unwrap().contains(&(Componente::Proyector, vec![PathBuf::from(reparto::NUEVO)])));
        let (x, y) = centro(&l, Boton::Plantillas);
        assert_eq!(l.pulsar(x, y, Mods::default(), 1), Some(Orden2::Testigo));
        assert_eq!(l.con_testigo(), Some(Orden2::Salir));
        assert!(reparto::PASADOS.lock().unwrap().contains(&(Componente::Folio, vec![PathBuf::from(reparto::PLANTILLAS)])));
        let (x, y) = centro(&l, Boton::Abrir);
        assert_eq!(l.pulsar(x, y, Mods::default(), 1), Some(Orden2::Dialogo));
        assert_eq!(l.tecla(Tecla::Letra('o'), Mods { ctrl: true, ..Default::default() }, None), Some(Orden2::Dialogo));
        // What was chosen in the dialog, or dropped, is dispatched.
        let v = vec![PathBuf::from("/lanzador/a.ods"), "/lanzador/b.pptx".into()];
        assert_eq!(l.evento(Evento::Abrir(v)), Some(Orden2::Testigo));
        assert_eq!(l.con_testigo(), Some(Orden2::Salir));
        assert_eq!(l.con_testigo(), None, "ya no queda nada");
        let p = reparto::PASADOS.lock().unwrap();
        assert!(p.contains(&(Componente::Abaco, vec![PathBuf::from("/lanzador/a.ods")])));
        assert!(p.contains(&(Componente::Proyector, vec![PathBuf::from("/lanzador/b.pptx")])));
        drop(p);
        assert_eq!(l.tecla(Tecla::Esc, Mods::default(), None), Some(Orden2::Salir));
    }
    #[test]
    fn recientes_atenuados_y_quitar() {
        let (mut l, rx) = lanzador(lista(3));
        let Ok(e) = rx.recv_timeout(std::time::Duration::from_secs(5)) else { panic!("no llegó la comprobación") };
        l.evento(e);
        assert_eq!(l.existe, vec![false; 3]);
        pintar(&mut l);
        // It does not exist: warns and does not close.
        let (x, y) = centro(&l, Boton::Fila(1));
        l.mover(x, y);
        pintar(&mut l);
        assert_eq!(l.pulsar(x, y, Mods::default(), 1), None);
        assert!(l.nota.is_some());
        // The × appears on hover.
        pintar(&mut l);
        let (x, y) = centro(&l, Boton::Quitar(1));
        l.pulsar(x, y, Mods::default(), 1);
        assert_eq!(l.lista.len(), 2);
        assert!(l.lista[1].ruta.to_string_lossy().ends_with("-2.pptx"));
        // With the keyboard.
        l.tecla(Tecla::Aba, Mods::default(), None);
        assert_eq!(l.elegida, Some(1));
        l.tecla(Tecla::Supr, Mods::default(), None);
        assert_eq!(l.lista.len(), 1);
        assert_eq!(l.elegida, Some(0));
    }
    #[test]
    fn abre_el_que_existe_en_su_componente() {
        let p = std::env::temp_dir().join(format!("oficina-lanzador-{}.ods", std::process::id()));
        std::fs::write(&p, b"x").unwrap();
        let (mut l, _rx) = lanzador(vec![Reciente { ruta: p.clone(), cuando: 1 }]);
        assert_eq!(l.tecla(Tecla::Intro, Mods::default(), None), Some(Orden2::Testigo));
        assert_eq!(l.con_testigo(), Some(Orden2::Salir));
        assert!(reparto::PASADOS.lock().unwrap().contains(&(Componente::Abaco, vec![p.clone()])));
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn enlace_de_apoyo_solo_si_hay_direccion() {
        let (mut l, _rx) = lanzador(vec![]);
        pintar(&mut l);
        let (x, y) = centro(&l, Boton::Donar);
        assert_eq!(l.pulsar(x, y, Mods::default(), 1), Some(Orden2::Fuera(apoyo::DONAR.into())));
        assert!(l.nota.is_none() && l.pendiente.is_empty(), "nothing else happens");
        // Emptied constant: no link, and its place does nothing.
        l.donar = apoyo::enlace("");
        pintar(&mut l);
        assert!(!l.zonas.iter().any(|z| z.1 == Boton::Donar));
        assert_eq!(l.pulsar(x, y, Mods::default(), 1), None);
    }
    #[test]
    fn aviso_de_donativo() {
        let (mut l, _rx) = lanzador(vec![]);
        // Off unless the desktop start asks for it.
        assert!(!l.aviso);
        pintar(&mut l);
        assert!(!l.zonas.iter().any(|z| matches!(z.1, Boton::Aviso(_))));
        l.aviso = true;
        pintar(&mut l);
        // The banner pushes the panel up: the donate link stays above it.
        let banner = l.zonas.iter().find(|z| z.1 == Boton::Aviso(apoyo::Pieza::Cerrar)).unwrap().0;
        let enlace = l.zonas.iter().find(|z| z.1 == Boton::Donar).unwrap().0;
        assert!(enlace[1] + enlace[3] <= banner[1]);
        let (x, y) = centro(&l, Boton::Aviso(apoyo::Pieza::Donar));
        assert_eq!(l.pulsar(x, y, Mods::default(), 1), Some(Orden2::Fuera(apoyo::DONAR.into())));
        assert!(!l.aviso, "donating hides it for the session");
        l.aviso = true;
        pintar(&mut l);
        let (x, y) = centro(&l, Boton::Aviso(apoyo::Pieza::Cerrar));
        assert_eq!(l.pulsar(x, y, Mods::default(), 1), None);
        assert!(!l.aviso);
        pintar(&mut l);
        assert!(!l.zonas.iter().any(|z| matches!(z.1, Boton::Aviso(_))));
        // Without a link, no banner even if asked for.
        l.aviso = true;
        l.donar = apoyo::enlace("");
        pintar(&mut l);
        assert!(!l.zonas.iter().any(|z| matches!(z.1, Boton::Aviso(_)) || z.1 == Boton::Donar));
    }
    #[test]
    fn lista_larga_se_desplaza() {
        let (mut l, _rx) = lanzador(lista(40));
        pintar(&mut l);
        // Only the visible rows are drawn.
        let filas = l.zonas.iter().filter(|z| matches!(z.1, Boton::Fila(_))).count();
        assert!(filas > 4 && filas < 12, "{filas}");
        l.tecla(Tecla::Fin, Mods::default(), None);
        pintar(&mut l);
        assert!(l.zonas.iter().any(|z| z.1 == Boton::Fila(39)));
        l.rueda(0., -1e6, Mods::default());
        pintar(&mut l);
        assert!(l.zonas.iter().any(|z| z.1 == Boton::Fila(0)));
    }
}
