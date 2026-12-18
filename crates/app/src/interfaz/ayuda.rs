//! Help menu, About, the «Donar» button of the top bar and the donate banner.
use super::*;
use crate::apoyo::{self, Pieza};
use crate::componente::Componente;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Ay {
    Menu,
    AcercaDe,
    Donar,
    Codigo,
    Aviso(Pieza),
}

/// Help menu entries; the donate one only with a link.
fn opciones(donar: Option<&str>) -> Vec<barra::Opcion> {
    let mut v = vec![barra::op("Acerca de RustyOffice…", "", Accion::Ayuda(Ay::AcercaDe))];
    if donar.is_some() {
        v.push(barra::op(apoyo::ROTULO, "", Accion::Ayuda(Ay::Donar)));
    }
    v
}
/// The About dialog: name, version, license, repository and, with a link, donate.
fn acerca_de(c: Componente, donar: Option<&str>) -> archivo::Pregunta {
    let repo = apoyo::REPOSITORIO.trim_start_matches("https://");
    let parte = if c == Componente::Oficina { String::new() } else { format!("Parte de {} · ", Componente::Oficina.nombre()) };
    let mut botones = vec![("Cerrar", Accion::Cancelado), ("Código fuente", Accion::Ayuda(Ay::Codigo))];
    if donar.is_some() {
        botones.push((apoyo::ROTULO, Accion::Ayuda(Ay::Donar)));
    }
    archivo::Pregunta { de: None, texto: format!("{} {}", c.nombre(), apoyo::VERSION), detalle: format!("{parte}Software libre ({}) · {repo}", apoyo::LICENCIA), botones }
}

impl App {
    /// Space the Help buttons take at the right end of the top bar.
    pub(super) fn reserva_ayuda(&mut self) -> f32 {
        let d = if self.donar.is_some() { self.ancho(apoyo::ROTULO, TAM, false) + 22. } else { 0. };
        d + self.ancho("Ayuda ▾", TAM, false) + 26.
    }
    /// «Donar» and «Ayuda ▾», from `fin` to the right edge, if the left side leaves room.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn botones_ayuda(&mut self, o: &mut Vec<Orden>, fin: f32, izquierda: f32, y: f32, h: f32, t: &Tema) {
        if fin < izquierda {
            return;
        }
        let mut x = fin;
        if self.donar.is_some() {
            x += self.boton(o, apoyo::ROTULO, x, y, h, Accion::Ayuda(Ay::Donar), t) + 2.;
        }
        self.boton(o, "Ayuda ▾", x, y, h, Accion::Ayuda(Ay::Menu), t);
    }
    /// Height of the banner, 0 if there is none.
    pub(super) fn alto_aviso(&mut self, aw: f32) -> f32 {
        if self.aviso && self.donar.is_some() { apoyo::alto(&mut self.fuentes, aw) } else { 0. }
    }
    /// The banner, just above the content, which starts lower while it is there.
    pub(super) fn pintar_aviso(&mut self, o: &mut Vec<Orden>, aw: f32, t: &Tema) {
        let h = self.alto_aviso(aw);
        if h == 0. {
            return;
        }
        let z = apoyo::pintar(o, &mut self.fuentes, 0., self.contenido[1] - h, aw, self.raton, t);
        self.zonas.extend(z.into_iter().map(|(c, p)| (c, Accion::Ayuda(Ay::Aviso(p)))));
    }
    pub(super) fn orden_ayuda(&mut self, a: Ay) -> Option<Orden2> {
        let donar = self.donar;
        match a {
            Ay::Menu => {
                let c = self.zonas.iter().find(|z| z.1 == Accion::Ayuda(Ay::Menu)).map(|z| z.0).unwrap_or([self.pos_menu.0, self.pos_menu.1, 0., 0.]);
                self.pos_menu = (c[0], c[1] + c[3] + 1.);
                self.abrir_menu(self.pos_menu.0, self.pos_menu.1, opciones(donar));
            }
            Ay::AcercaDe => self.pregunta = Some(acerca_de(self.suite.componente, donar)),
            Ay::Donar => return donar.map(|u| Orden2::Fuera(u.into())),
            Ay::Codigo => return apoyo::enlace(apoyo::REPOSITORIO).map(|u| Orden2::Fuera(u.into())),
            Ay::Aviso(p) => {
                // Any answer hides it for this session.
                self.aviso = false;
                match p {
                    Pieza::Donar => return donar.map(|u| Orden2::Fuera(u.into())),
                    Pieza::NoMostrar => apoyo::no_volver_a_mostrar(),
                    Pieza::Cerrar => {}
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use super::super::pruebas::Banco;

    fn hay(b: &Banco, a: Accion) -> bool {
        b.app.zonas.iter().any(|z| z.1 == a)
    }
    fn menu(b: &Banco) -> Vec<String> {
        let Some(barra::Menu { que: barra::Lista::Opciones(v), .. }) = &b.app.menu else { panic!("sin menú") };
        v.iter().map(|o| o.texto.clone()).collect()
    }

    #[test]
    fn donar_en_la_barra_ayuda_y_acerca_de() {
        let mut b = Banco::nuevo();
        b.abrir("a.csv", b"1,2\n");
        b.pintar();
        assert!(hay(&b, Accion::Ayuda(Ay::Donar)));
        assert_eq!(b.accion(Accion::Ayuda(Ay::Donar)), Some(Orden2::Fuera(apoyo::DONAR.into())));
        b.accion(Accion::Ayuda(Ay::Menu));
        assert_eq!(menu(&b), ["Acerca de RustyOffice…", apoyo::ROTULO]);
        b.accion(Accion::Ayuda(Ay::AcercaDe));
        let p = b.app.pregunta.as_ref().expect("About");
        assert!(p.texto.ends_with(apoyo::VERSION) && p.detalle.contains("MPL-2.0") && p.detalle.contains("github.com/mixtoko/rustyoffice"));
        assert_eq!(b.accion(Accion::Ayuda(Ay::Codigo)), Some(Orden2::Fuera(apoyo::REPOSITORIO.into())));
        assert!(b.app.pregunta.is_none());
        b.accion(Accion::Ayuda(Ay::Menu));
        b.accion(Accion::Ayuda(Ay::AcercaDe));
        assert_eq!(b.accion(Accion::Ayuda(Ay::Donar)), Some(Orden2::Fuera(apoyo::DONAR.into())));
        assert!(b.app.pregunta.is_none());
        // Enter closes it; nothing opens.
        b.accion(Accion::Ayuda(Ay::Menu));
        b.accion(Accion::Ayuda(Ay::AcercaDe));
        assert_eq!(b.tecla(Tecla::Intro, false), None);
        assert!(b.app.pregunta.is_none());
    }
    #[test]
    fn sin_enlace_no_hay_donativos() {
        let mut b = Banco::nuevo();
        b.app.donar = apoyo::enlace("");
        b.app.aviso = true;
        b.abrir("a.csv", b"1,2\n");
        b.pintar();
        assert!(!hay(&b, Accion::Ayuda(Ay::Donar)));
        assert!(!b.app.zonas.iter().any(|z| matches!(z.1, Accion::Ayuda(Ay::Aviso(_)))));
        b.accion(Accion::Ayuda(Ay::Menu));
        assert_eq!(menu(&b), ["Acerca de RustyOffice…"]);
        b.accion(Accion::Ayuda(Ay::AcercaDe));
        assert!(!b.app.pregunta.as_ref().unwrap().botones.iter().any(|x| x.1 == Accion::Ayuda(Ay::Donar)));
    }
    #[test]
    fn aviso_empuja_el_contenido_y_se_cierra() {
        let mut b = Banco::nuevo();
        assert!(!b.app.aviso, "tests and --pdf start without it");
        b.abrir("a.csv", b"1,2\n");
        b.pintar();
        let arriba = b.app.contenido[1];
        b.app.aviso = true;
        b.pintar();
        let h = b.app.contenido[1] - arriba;
        assert!(h > 30., "{h}");
        let c = b.app.zonas.iter().find(|z| z.1 == Accion::Ayuda(Ay::Aviso(Pieza::Cerrar))).unwrap().0;
        assert!(c[1] >= arriba && c[1] + c[3] <= arriba + h);
        assert_eq!(b.accion(Accion::Ayuda(Ay::Aviso(Pieza::Cerrar))), None);
        assert!(!b.app.aviso);
        assert_eq!(b.app.contenido[1], arriba);
        // «No volver a mostrar» hides it too (the file is not written in tests).
        b.app.aviso = true;
        b.accion(Accion::Ayuda(Ay::Aviso(Pieza::NoMostrar)));
        assert!(!b.app.aviso);
        b.app.aviso = true;
        assert_eq!(b.accion(Accion::Ayuda(Ay::Aviso(Pieza::Donar))), Some(Orden2::Fuera(apoyo::DONAR.into())));
        assert!(!b.app.aviso);
    }
}
