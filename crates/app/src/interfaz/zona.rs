//! Panel para escribir el encabezado o el pie de página.
use super::*;

const ANCHO: f32 = 380.;

pub(super) struct PanelZona {
    pestana: u64,
    pie: bool,
    pub campo: Campo,
    numero: bool,
    /// Lo que hay tiene algo que aquí no se puede conservar.
    mas: bool,
}

impl App {
    pub(super) fn abrir_zona(&mut self, pie: bool) {
        if matches!(self.vista(), Some(Vista::Word(_))) {
            if let Err(e) = self.preparar_word() {
                return self.anotar(e);
            }
        }
        let z = match self.vista() {
            Some(Vista::Hoja(v)) => v.hoja().map(|h| h.impresion.zona(pie)),
            Some(Vista::Word(v)) => v.zona(pie),
            _ => None,
        };
        let Some((t, numero, mas)) = z else { return };
        let mut campo = Campo::nuevo(&t);
        campo.todo();
        self.zona_papel = Some(PanelZona { pestana: self.pestanas[self.actual].id, pie, campo, numero, mas });
        self.foco = Some(Cual::Zona);
    }
    pub(super) fn marcar_numero(&mut self) {
        if let Some(z) = &mut self.zona_papel {
            z.numero = !z.numero;
        }
    }
    pub(super) fn cerrar_zona(&mut self, aceptar: bool) {
        self.foco = None;
        let Some(z) = self.zona_papel.take().filter(|z| aceptar && self.pestanas.get(self.actual).is_some_and(|p| p.id == z.pestana)) else { return };
        let t = z.campo.texto.trim().to_string();
        match self.vista() {
            Some(Vista::Hoja(_)) => {
                self.editar(|e, v| e.poner_zona(&mut v.libro, v.idx, z.pie, &t, z.numero));
            }
            Some(Vista::Word(_)) => self.editar_word(|e, s| e.poner_zona(s, z.pie, &t, z.numero)),
            _ => {}
        }
    }
    pub(super) fn tecla_zona(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        match k {
            Tecla::Esc => self.cerrar_zona(false),
            Tecla::Intro => self.cerrar_zona(true),
            Tecla::Letra('v') if m.ctrl => return Some(Orden2::Pegar),
            _ => {
                if let Some(z) = &mut self.zona_papel {
                    z.campo.tecla(k, m, texto);
                }
            }
        }
        None
    }
    pub(super) fn pintar_zona(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(z) = &self.zona_papel else { return };
        let (pie, campo, numero, mas) = (z.pie, z.campo.clone(), z.numero, z.mas);
        let alto = 144. + if mas { 24. } else { 0. };
        let (x, y) = (((aw - ANCHO) / 2.).max(2.), ((ah - alto) / 3.).max(2.));
        self.zonas.push(([0., 0., aw, ah], Accion::Zona(false)));
        o.push(Orden::Velo { x: x + 2., y: y + 3., w: ANCHO, h: alto, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w: ANCHO, h: alto, color: t.barra });
        o.extend(dibujo::marco(x, y, ANCHO, alto, 1., t.linea));
        self.zonas.push(([x, y, ANCHO, alto], Accion::Campo(Cual::Zona)));
        self.rotulo(o, if pie { "Pie de página" } else { "Encabezado" }, x + 12., y + 18., TAM, t.texto, false);
        let c = [x + 12., y + 34., ANCHO - 24., 28.];
        o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.campo });
        o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., t.acento));
        let cara = self.fuentes.buscar("Carlito", false, false);
        let e = self.pintar_campo(o, &campo, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &cara, TAM, t.texto, t);
        self.escritos.push((Cual::Zona, e));
        self.zonas.push((c, Accion::Campo(Cual::Zona)));
        let q = [x + 12., y + 74., 14., 14.];
        self.pintar_marca(o, q, numero, t);
        self.rotulo(o, "Número de página", x + 34., y + 81., TAM, t.texto, false);
        self.zonas.push(([x + 8., y + 68., 200., 26.], Accion::ZonaNumero));
        let mut yb = y + 102.;
        if mas {
            self.rotulo(o, "Sustituye al actual, que lleva más cosas.", x + 12., yb + 6., 13., t.tenue, false);
            yb += 24.;
        }
        let w = self.boton(o, "Aceptar", x + 8., yb, 30., Accion::Zona(true), t);
        self.boton(o, "Cancelar", x + 14. + w, yb, 30., Accion::Zona(false), t);
    }
    /// Casilla de marcar.
    pub(super) fn pintar_marca(&self, o: &mut Vec<Orden>, q: Caja, si: bool, t: &Tema) {
        o.push(Orden::Rect { x: q[0], y: q[1], w: 14., h: 14., color: if si { t.acento } else { t.campo } });
        o.extend(dibujo::marco(q[0], q[1], 14., 14., 1., if si { t.acento } else { t.tenue }));
        if si {
            for (a, b) in [((3., 7.), (6., 10.)), ((6., 10.), (11., 4.))] {
                o.push(Orden::Linea { x0: q[0] + a.0, y0: q[1] + a.1, x1: q[0] + b.0, y1: q[1] + b.1, grosor: 1.6, color: 0xFFFFFF, patron: dibujo::Patron::Continuo });
            }
        }
    }
}
