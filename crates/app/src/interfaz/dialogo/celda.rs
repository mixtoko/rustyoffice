//! Comentarios e hipervínculos de una celda: menú, diálogos y notas siempre a la vista.
use super::*;
use ::hoja::{letras, Rango};

/// Líneas del comentario: cada una, un campo.
const LINEAS: u8 = 8;
const MAX_NOTAS: usize = 40;

/// Órdenes sueltas de los menús, sin diálogo.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum Hace {
    BorrarNota,
    VerNota(bool),
    QuitarEnlace,
}

struct Nota {
    hoja: usize,
    celda: (u32, u32),
    antes: String,
}
struct Vinculo {
    hoja: usize,
    celda: (u32, u32),
    habia: bool,
    texto: String,
}

fn nombre(c: (u32, u32)) -> String {
    format!("{}{}", letras(c.1), c.0 + 1)
}

impl App {
    /// Entradas del menú de una celda para su comentario y su enlace.
    pub(super) fn opciones_nota(&mut self, v: &mut Vec<barra::Opcion>) {
        let Some((_, _, p)) = self.activa() else { return };
        let Some(h) = self.vista_hoja().and_then(|v| v.hoja()) else { return };
        let abre = |a: Abre| Accion::Dialogo(Act::Abrir(a));
        let hace = |a: Hace| Accion::Dialogo(Act::Hacer(a));
        if h.comentarios.contains_key(&p) {
            let ver = h.notas_visibles.contains(&p);
            v.extend([op("Editar comentario…", "Ctrl+Alt+C", abre(Abre::Nota)), op(if ver { "Ocultar comentario" } else { "Mostrar comentario" }, "", hace(Hace::VerNota(!ver))), op("Borrar comentario", "", hace(Hace::BorrarNota))]);
        } else {
            v.push(op("Insertar comentario…", "Ctrl+Alt+C", abre(Abre::Nota)));
        }
        if h.enlace(p.0, p.1).is_some() {
            v.extend([op("Editar hipervínculo…", "Ctrl+Alt+K", abre(Abre::Enlace)), op("Quitar hipervínculo", "", hace(Hace::QuitarEnlace))]);
        } else {
            v.push(op("Insertar hipervínculo…", "Ctrl+Alt+K", abre(Abre::Enlace)));
        }
    }
    /// Atajos de la hoja que abren diálogos.
    pub(in super::super) fn atajo_hoja(&mut self, k: Tecla, m: Mods) -> bool {
        match k {
            Tecla::Letra('1') if m.ctrl && !m.alt => self.abrir_formato(),
            // Ctrl+K es la cursiva, como en Calc y Excel en español.
            Tecla::Letra('k') if m.ctrl && m.alt => self.abrir_enlace(),
            Tecla::Letra('c') if m.ctrl && m.alt => self.abrir_nota(),
            _ => return false,
        }
        true
    }
    pub(super) fn hacer_celda(&mut self, a: Hace) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((hoja, _, p)) = self.activa() else { return };
        match a {
            Hace::BorrarNota => self.editar(|e, v| e.comentar(&mut v.libro, hoja, p, None)),
            Hace::VerNota(si) => self.editar(|e, v| e.ver_comentario(&mut v.libro, hoja, p, si)),
            Hace::QuitarEnlace => self.editar(|e, v| e.enlazar(&mut v.libro, hoja, p, None, None)),
        };
    }
    pub(super) fn abrir_nota(&mut self) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((hoja, _, p)) = self.activa() else { return };
        let Some(h) = self.vista_hoja().and_then(|v| v.hoja()) else { return };
        if h.protegida {
            return self.avisar("La hoja está protegida");
        }
        let antes = h.comentarios.get(&p).cloned().unwrap_or_default();
        // Lo que no quepa en las líneas va en la última.
        let mut lineas: Vec<String> = antes.split('\n').map(String::from).collect();
        if lineas.len() > LINEAS as usize {
            let resto = lineas.split_off(LINEAS as usize - 1).join(" ");
            lineas.push(resto);
        }
        let campos = (0..LINEAS).map(|i| (i + 1, lineas.get(i as usize).cloned().unwrap_or_default())).collect();
        let foco = (lineas.len().clamp(1, LINEAS as usize)) as u8;
        self.abrir_dialogo(Box::new(Nota { hoja, celda: p, antes }), campos, foco);
    }
    pub(super) fn abrir_enlace(&mut self) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((hoja, _, p)) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        if h.protegida {
            return self.avisar("La hoja está protegida");
        }
        let destino = h.enlace(p.0, p.1).map(String::from);
        let texto = v.libro.visible(&h, p.0, p.1);
        let d = Vinculo { hoja, celda: p, habia: destino.is_some(), texto: texto.clone() };
        self.abrir_dialogo(Box::new(d), vec![(1, texto), (2, destino.unwrap_or_default())], 2);
    }
    /// Las notas que se ven siempre, junto a su celda.
    pub(in super::super) fn pintar_comentarios_fijos(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja().filter(|h| !h.notas_visibles.is_empty()) else { return };
        let cuerpo = v.cuerpo();
        let mut notas = vec![];
        // Solo las de las celdas que se ven.
        for p in h.notas_visibles.iter().take(10_000) {
            let b = v.caja(h.combinada(p.0, p.1).unwrap_or(Rango::una(p.0, p.1)));
            if b[0] + b[2] < cuerpo[0] || b[1] + b[3] < cuerpo[1] || b[0] > cuerpo[0] + cuerpo[2] || b[1] > cuerpo[1] + cuerpo[3] {
                continue;
            }
            if let Some(s) = h.comentarios.get(p) {
                notas.push((b, s.clone()));
            }
            if notas.len() >= MAX_NOTAS {
                break;
            }
        }
        if notas.is_empty() {
            return;
        }
        o.push(Orden::Recorte { x: cuerpo[0], y: cuerpo[1], w: cuerpo[2], h: cuerpo[3] });
        for (b, s) in notas {
            let v = self.lineas(&s, 200., TAM, 8);
            let w = v.iter().map(|l| self.ancho_crudo(l, TAM, false)).fold(0f32, f32::max).min(200.) + 16.;
            let hh = v.len() as f32 * 18. + 10.;
            let (x, y) = (b[0] + b[2] + 14., b[1] - 4.);
            o.push(Orden::Linea { x0: b[0] + b[2], y0: b[1] + 2., x1: x, y1: y + 8., grosor: 1., color: 0x404040, patron: dibujo::Patron::Continuo });
            o.push(Orden::Velo { x: x + 2., y: y + 3., w, h: hh, color: 0, alfa: 0.15 });
            o.push(Orden::Rect { x, y, w, h: hh, color: if self.oscuro { t.barra } else { 0xFFFFE1 } });
            o.extend(dibujo::marco(x, y, w, hh, 1., if self.oscuro { t.linea } else { 0x808080 }));
            for (i, l) in v.iter().enumerate() {
                self.recortado_crudo(o, l, x + 8., y + 14. + i as f32 * 18., w - 12., TAM, t.texto);
            }
        }
        o.push(Orden::FinRecorte);
    }
}

impl Contenido for Nota {
    fn titulo(&self) -> String {
        trf!("Comentario de {}", nombre(self.celda))
    }
    fn ancho(&self) -> f32 {
        440.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut f: Vec<Vec<Control>> = (1..=LINEAS).map(|i| vec![Control::Campo { id: i, ancho: 400. }]).collect();
        f.push(vec![Control::Tenue("Tab pasa a la línea siguiente. Sin texto, se borra.".into())]);
        f
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let mut v: Vec<&str> = (1..=LINEAS).map(|i| d.texto(i).trim_end()).collect();
        while v.last().is_some_and(|x| x.is_empty()) {
            v.pop();
        }
        let s = v.join("\n");
        if s == self.antes.trim_end() {
            return Ok(());
        }
        let (hoja, p) = (self.hoja, self.celda);
        let t = (!s.trim().is_empty()).then_some(s);
        app.editar(|e, w| e.comentar(&mut w.libro, hoja, p, t)).ok_or_else(|| condicional::nota(app))
    }
}

impl Contenido for Vinculo {
    fn titulo(&self) -> String {
        trf!("Hipervínculo de {}", nombre(self.celda))
    }
    fn ancho(&self) -> f32 {
        500.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let rot = |s: &str| Control::Rotulo(s.into());
        let mut f = vec![
            vec![rot("Texto       "), Control::Campo { id: 1, ancho: 360. }],
            vec![rot("Dirección "), Control::Campo { id: 2, ancho: 360. }],
            vec![Control::Tenue("Una web (https://…), un correo (ana@…) o un sitio del libro (#Hoja2!A1).".into())],
            vec![Control::Tenue("En la hoja se abre con Ctrl+clic.".into())],
        ];
        if self.habia {
            f.push(vec![Control::Boton { id: 20, texto: "Quitar el hipervínculo".into() }]);
        }
        f
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        if a == Act::Boton(20) {
            let (hoja, p) = (self.hoja, self.celda);
            if app.editar(|e, w| e.enlazar(&mut w.libro, hoja, p, None, None)).is_some() {
                d.cerrar = true;
            } else {
                d.nota = Some(condicional::nota(app));
            }
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let destino = ::hoja::enlaces::destino_valido(d.texto(2))?;
        let t = d.texto(1).trim().to_string();
        // Sin texto, la celda enseña la dirección.
        let texto = match (t.is_empty(), self.texto.is_empty()) {
            (true, true) => Some(destino.trim_start_matches("mailto:").to_string()),
            (false, _) if t != self.texto => Some(t),
            _ => None,
        };
        let (hoja, p) = (self.hoja, self.celda);
        app.editar(|e, w| e.enlazar(&mut w.libro, hoja, p, Some(destino), texto)).ok_or_else(|| condicional::nota(app))
    }
}
