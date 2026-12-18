//! Images, shapes and text boxes on the page: choose with a click, move by dragging, resize by
//! the handles, and the menu with wrapping, turning, border, crop and alternative text.
use super::dialogo::{color_elegido, elige_color, Dialogo, Para, Valor};
use super::*;
use documento::edicion::{Envoltura, FormaNueva, TipoForma};

pub(super) struct Elegido {
    pestana: u64,
    ov: ObjetoVisto,
}
/// Dragging the chosen object (`tirador` is the handle, or none to move it).
#[derive(Clone, Copy)]
pub(super) struct Tirar {
    tirador: Option<u8>,
    desde: (f32, f32),
    hasta: (f32, f32),
}
const ENVOLTURAS: [(&str, Envoltura); 6] = [
    ("En línea con el texto (como carácter)", Envoltura::EnLinea),
    ("Cuadrado", Envoltura::Cuadrado),
    ("Estrecho", Envoltura::Estrecho),
    ("Arriba y abajo", Envoltura::ArribaAbajo),
    ("Detrás del texto", Envoltura::Detras),
    ("Delante del texto", Envoltura::Delante),
];
const FORMAS: [(&str, TipoForma); 6] = [
    ("Cuadro de texto", TipoForma::Cuadro),
    ("Rectángulo", TipoForma::Rectangulo),
    ("Rectángulo redondeado", TipoForma::Redondeado),
    ("Elipse", TipoForma::Elipse),
    ("Flecha", TipoForma::Flecha),
    ("Línea", TipoForma::Linea),
];
/// Half the side of a handle, in window pixels.
const T: f32 = 4.;

/// The eight handles, clockwise from the top left corner.
fn tiradores(c: Caja) -> [(f32, f32); 8] {
    let [x, y, w, h] = c;
    [(x, y), (x + w / 2., y), (x + w, y), (x + w, y + h / 2.), (x + w, y + h), (x + w / 2., y + h), (x, y + h), (x, y + h / 2.)]
}
/// The box after dragging a handle by (dx, dy); corners keep the proportion if asked to.
fn estirar(c: Caja, t: u8, dx: f32, dy: f32, proporcional: bool) -> Caja {
    let [mut x, mut y, mut w, mut h] = c;
    let (izq, der, arr, aba) = (matches!(t, 0 | 6 | 7), matches!(t, 2 | 3 | 4), matches!(t, 0..=2), matches!(t, 4..=6));
    if izq {
        x += dx;
        w -= dx;
    }
    if der {
        w += dx;
    }
    if arr {
        y += dy;
        h -= dy;
    }
    if aba {
        h += dy;
    }
    let (w, h) = (w.max(4.), h.max(4.));
    if proporcional && matches!(t, 0 | 2 | 4 | 6) && c[2] > 0. && c[3] > 0. {
        // The larger change decides.
        let k = (w / c[2]).max(h / c[3]);
        let (nw, nh) = (c[2] * k, c[3] * k);
        let nx = if izq { c[0] + c[2] - nw } else { c[0] };
        let ny = if arr { c[1] + c[3] - nh } else { c[1] };
        return [nx, ny, nw, nh];
    }
    [if izq { x.min(c[0] + c[2] - 4.) } else { x }, if arr { y.min(c[1] + c[3] - 4.) } else { y }, w, h]
}

impl App {
    pub(in crate::interfaz) fn objeto_elegido(&self) -> bool {
        self.maq.objeto.as_ref().is_some_and(|o| o.pestana == self.pestana_maq())
    }
    /// The chosen object, with its place brought up to date.
    fn elegido_al_dia(&mut self) -> Option<ObjetoVisto> {
        let id = self.pestana_maq();
        let e = self.maq.objeto.as_ref().filter(|o| o.pestana == id)?.ov;
        let v = self.vw_maq()?;
        // Usually it is where it was; if not, it is searched by its element.
        let mismo = v.paginas.get(e.pag).and_then(|g| g.objetos.iter().find(|o| o.sale.p == e.sitio.p && o.sale.ini == e.sitio.i)).map(|o| ObjetoVisto { caja: o.caja, flotante: o.flotante, ..e });
        let ov = mismo.or_else(|| v.buscar_objeto(e.id, e.pag));
        match ov {
            Some(ov) => self.maq.objeto = Some(Elegido { pestana: id, ov }),
            None => self.maq.objeto = None,
        }
        ov
    }
    fn caja_elegido(&mut self) -> Option<(ObjetoVisto, Caja)> {
        let ov = self.elegido_al_dia()?;
        let c = self.vw_maq()?.a_pantalla(ov.pag, ov.caja);
        Some((ov, c))
    }
    /// A click on the document: on an object, it is chosen and starts to move. `true` if it was.
    pub(in crate::interfaz) fn pulsar_maq(&mut self, x: f32, y: f32, veces: u32) -> bool {
        if !self.es_word_maq() || self.maq.dialogo.is_some() {
            return false;
        }
        if self.pulsar_columna(x, y) {
            return true;
        }
        if let Some((_, c)) = self.caja_elegido() {
            if let Some(t) = tiradores(c).iter().position(|p| (p.0 - x).abs() <= T + 2. && (p.1 - y).abs() <= T + 2.) {
                self.maq.tirar = Some(Tirar { tirador: Some(t as u8), desde: (x, y), hasta: (x, y) });
                self.arrastre = Arrastre::Maq;
                return true;
            }
        }
        let _ = self.preparar_word();
        let id = self.pestana_maq();
        let Some(v) = self.vw_maq() else { return false };
        let Some(ov) = v.objeto_en_punto(x, y) else {
            self.maq.objeto = None;
            return false;
        };
        v.cursor_en(ov.sitio);
        self.maq.objeto = Some(Elegido { pestana: id, ov });
        if veces >= 2 && self.vw_maq().and_then(|v| v.con_ed(|e| e.info_objeto(ov.id))).flatten().is_some_and(|i| i.forma) {
            self.orden_objeto(Am::TextoForma);
            return true;
        }
        self.maq.tirar = Some(Tirar { tirador: None, desde: (x, y), hasta: (x, y) });
        self.arrastre = Arrastre::Maq;
        true
    }
    pub(in crate::interfaz) fn arrastrar_maq(&mut self, x: f32, y: f32) {
        if self.arrastrar_columna(x) {
            return;
        }
        if let Some(t) = &mut self.maq.tirar {
            t.hasta = (x, y);
        }
    }
    pub(in crate::interfaz) fn soltar_maq(&mut self, x: f32, y: f32) {
        if self.soltar_columna(x) {
            return;
        }
        let Some(t) = self.maq.tirar.take() else { return };
        let (dx, dy) = (x - t.desde.0, y - t.desde.1);
        if dx.abs() < 4. && dy.abs() < 4. {
            return;
        }
        let Some((ov, c)) = self.caja_elegido() else { return };
        let Some(v) = self.vw_maq() else { return };
        let k = v.escala().max(0.01);
        let imagen = v.con_ed(|e| e.info_objeto(ov.id)).flatten().is_some_and(|i| i.imagen);
        match t.tirador {
            Some(h) => {
                let n = estirar(c, h, dx, dy, imagen);
                let (w, hh) = (n[2] / k, n[3] / k);
                // Floating, from the left or the top: it also moves.
                let mueve = ov.flotante && (n[0] != c[0] || n[1] != c[1]);
                let destino = if mueve { v.parrafo_en(n[0], n[1]) } else { None };
                let pag = v.en_la_pagina(n[0], n[1]);
                let id = ov.id;
                self.editar_word(|e, s| {
                    let s = e.tam_objeto(s, id, w, hh)?;
                    match (destino, pag) {
                        (Some((d, arriba)), Some((_, px, py))) => e.mover_objeto(s, id, px, d.p, py - arriba),
                        _ => Ok(s),
                    }
                });
            }
            None if ov.flotante => {
                let (nx, ny) = (c[0] + dx, c[1] + dy);
                let (Some((d, arriba)), Some((_, px, py))) = (v.parrafo_en(x, y), v.en_la_pagina(nx, ny)) else { return };
                let id = ov.id;
                self.editar_word(|e, s| e.mover_objeto(s, id, px, d.p, py - arriba));
            }
            None => {
                let Some((d, _)) = v.parrafo_en(x, y) else { return };
                let id = ov.id;
                self.editar_word(|e, s| e.mover_en_linea(s, id, d));
            }
        }
        if let Some(o) = &mut self.maq.objeto {
            // It is searched again by its element.
            o.ov.sitio.i = u32::MAX;
        }
    }
    pub(in crate::interfaz) fn pintar_objeto(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let Some((_, c)) = self.caja_elegido() else { return };
        let area = self.contenido;
        // Only inside the document.
        let corta = |x: f32, y: f32| dentro(area, x, y);
        let acento = t.acento;
        o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., acento).into_iter().filter(|_| corta(c[0] + c[2] / 2., c[1] + c[3] / 2.) || corta(c[0], c[1])));
        for (x, y) in tiradores(c) {
            if corta(x, y) {
                o.push(Orden::Rect { x: x - T, y: y - T, w: 2. * T, h: 2. * T, color: 0xFFFFFF });
                o.extend(dibujo::marco(x - T, y - T, 2. * T, 2. * T, 1., acento));
            }
        }
        if let Some(tt) = self.maq.tirar {
            let (dx, dy) = (tt.hasta.0 - tt.desde.0, tt.hasta.1 - tt.desde.1);
            if dx.abs() >= 4. || dy.abs() >= 4. {
                let imagen = self.maq.objeto.as_ref().and_then(|e| {
                    let id = e.ov.id;
                    self.vista().and_then(|v| if let Vista::Word(v) = v { v.con_ed(|ed| ed.info_objeto(id)).flatten() } else { None })
                });
                let n = match tt.tirador {
                    Some(h) => estirar(c, h, dx, dy, imagen.is_some_and(|i| i.imagen)),
                    None => [c[0] + dx, c[1] + dy, c[2], c[3]],
                };
                o.push(Orden::Velo { x: n[0], y: n[1], w: n[2], h: n[3], color: acento, alfa: 0.15 });
                o.extend(dibujo::marco(n[0], n[1], n[2], n[3], 1., acento));
            }
        }
    }
    /// Right click on an object: its menu. `true` if there was one.
    pub(in crate::interfaz) fn menu_objeto(&mut self, x: f32, y: f32) -> bool {
        if !self.es_word_maq() || self.maq.dialogo.is_some() {
            return false;
        }
        let _ = self.preparar_word();
        let id = self.pestana_maq();
        let Some(v) = self.vw_maq() else { return false };
        let Some(ov) = v.objeto_en_punto(x, y) else { return false };
        v.cursor_en(ov.sitio);
        let info = v.con_ed(|e| e.info_objeto(ov.id)).flatten();
        self.maq.objeto = Some(Elegido { pestana: id, ov });
        let Some(i) = info else { return false };
        let mut m = vec![op("Ajuste del texto…", "", Accion::Maq(Am::MenuAjuste))];
        if i.imagen {
            m.extend([op("Girar 90° a la derecha", "", Accion::Maq(Am::Girar(true))), op("Girar 90° a la izquierda", "", Accion::Maq(Am::Girar(false)))]);
        }
        m.extend([raya(), op("Tamaño…", "", Accion::Maq(Am::Tam))]);
        if i.imagen {
            m.push(op("Recortar…", "", Accion::Maq(Am::Recortar)));
        }
        m.push(op(if i.forma { "Contorno…" } else { "Borde…" }, "", Accion::Maq(Am::Borde)));
        if i.forma {
            m.extend([op("Relleno…", "", Accion::Maq(Am::Relleno)), op("Texto de la forma…", "", Accion::Maq(Am::TextoForma))]);
        }
        m.extend([op("Texto alternativo…", "", Accion::Maq(Am::Alternativo)), raya(), op("Eliminar", "Supr", Accion::Maq(Am::BorrarObjeto))]);
        self.pos_menu = (x, y);
        self.abrir_menu(x, y, m);
        true
    }
    /// What goes in the Insert menu.
    pub(in crate::interfaz) fn opciones_insertar_maq(&self) -> Vec<barra::Opcion> {
        let mut v = vec![op("Cuadro de texto…", "", Accion::Maq(Am::Forma(0))), op("Forma…", "", Accion::Maq(Am::MenuFormas))];
        let varios = matches!(self.vista(), Some(Vista::Word(w)) if !w.en_tabla() && w.con_ed(|_| ()).is_some() && w.sitio_cursor().is_some());
        if varios {
            v.push(op("Convertir texto en tabla", "", Accion::Maq(Am::TextoTabla)));
        }
        v
    }
    pub(in crate::interfaz) fn orden_objeto(&mut self, a: Am) {
        let pestana = self.pestana_maq();
        if let Am::MenuFormas = a {
            let v = FORMAS.iter().enumerate().skip(1).map(|(i, f)| op(f.0, "", Accion::Maq(Am::Forma(i as u8)))).collect();
            self.abrir_menu(self.raton.0, self.raton.1, v);
            return;
        }
        if let Am::Forma(i) = a {
            let Some((nombre, tipo)) = FORMAS.get(i as usize).copied() else { return };
            if let Err(e) = self.preparar_word() {
                return self.anotar(e);
            }
            let cuadro = tipo == TipoForma::Cuadro;
            let linea = tipo == TipoForma::Linea;
            let mut v = vec![];
            if !linea {
                v.push(("Texto", Valor::Lineas(Campo::nuevo(""))));
                v.push(("Relleno", elige_color(Some(if cuadro { 0xFFFFFF } else { 0x4472C4 }))));
            }
            v.push((if linea { "Color" } else { "Contorno" }, elige_color(Some(if cuadro { 0 } else { 0x2F528F }))));
            v.push(("Ancho (cm)", Valor::Texto(Campo::nuevo(if linea { "6" } else { "5" }))));
            v.push(("Alto (cm)", Valor::Texto(Campo::nuevo(if linea { "0" } else { "3" }))));
            let d = Dialogo::nuevo(&format!("Insertar: {}", nombre.to_lowercase()), Para::Forma(tipo), v, pestana);
            return self.abrir_dlg_maq(d);
        }
        let Some(ov) = self.elegido_al_dia() else { return };
        let id = ov.id;
        let Some(i) = self.vw_maq().and_then(|v| v.con_ed(|e| e.info_objeto(id))).flatten() else { return };
        match a {
            Am::MenuAjuste => {
                let v = ENVOLTURAS.iter().enumerate().map(|(k, e)| op(format!("{}{}", if e.1 == i.envoltura { "✓ " } else { "     " }, e.0), "", Accion::Maq(Am::Envolver(k as u8)))).collect();
                self.abrir_menu(self.raton.0, self.raton.1, v);
            }
            Am::Envolver(k) => {
                let Some(e) = ENVOLTURAS.get(k as usize) else { return };
                let como = e.1;
                self.editar_word(|ed, s| ed.envolver(s, id, como));
                self.reubicar_elegido();
            }
            Am::Girar(derecha) => {
                let datos = self.vw_maq().and_then(|v| v.con_ed_mut(|e| e.datos_imagen(id))).flatten();
                let Some((b, _)) = datos else { return self.anotar("Esta imagen no se puede girar".to_string()) };
                let Some((g, ext)) = dibujo::lienzo::girar_imagen(&b, derecha) else { return self.anotar("Esta imagen no se puede girar".to_string()) };
                self.editar_word(|ed, s| ed.cambiar_imagen(s, id, g, ext, true));
            }
            Am::BorrarObjeto => {
                self.editar_word(|ed, s| ed.borrar_objeto(s, id));
                self.maq.objeto = None;
            }
            Am::Tam => {
                let d = Dialogo::nuevo("Tamaño", Para::Tam(id, i.ancho / i.alto.max(0.01)), vec![("Ancho (cm)", Valor::Texto(Campo::nuevo(&cm(i.ancho)))), ("Alto (cm)", Valor::Texto(Campo::nuevo(&cm(i.alto)))), ("Mantener la proporción", Valor::Si(i.imagen))], pestana);
                self.abrir_dlg_maq(d);
            }
            Am::Recortar => {
                let p = |v: f32| format!("{}", (v * 100.).round());
                let d = Dialogo::nuevo("Recortar (en % de la imagen)", Para::Recorte(id), vec![("Izquierda", Valor::Texto(Campo::nuevo(&p(i.recorte[0])))), ("Arriba", Valor::Texto(Campo::nuevo(&p(i.recorte[1])))), ("Derecha", Valor::Texto(Campo::nuevo(&p(i.recorte[2])))), ("Abajo", Valor::Texto(Campo::nuevo(&p(i.recorte[3]))))], pestana);
                self.abrir_dlg_maq(d);
            }
            Am::Borde => {
                let (g, c) = i.borde.map_or((0.75, None), |b| (b.0, Some(b.1)));
                let d = Dialogo::nuevo(if i.forma { "Contorno" } else { "Borde" }, Para::Borde(id), vec![("Color", elige_color(c)), ("Grosor (pt)", Valor::Texto(Campo::nuevo(&format!("{g}").replace('.', ","))))], pestana);
                self.abrir_dlg_maq(d);
            }
            Am::Relleno => {
                let d = Dialogo::nuevo("Relleno", Para::Relleno(id), vec![("Color", elige_color(i.relleno))], pestana);
                self.abrir_dlg_maq(d);
            }
            Am::Alternativo => {
                let d = Dialogo::nuevo("Texto alternativo", Para::Alternativo(id), vec![("Descripción", Valor::Texto(Campo::nuevo(&i.alternativo)))], pestana);
                self.abrir_dlg_maq(d);
            }
            Am::TextoForma => {
                let s = self.vw_maq().and_then(|v| v.con_ed(|e| e.texto_forma(id))).flatten().unwrap_or_default();
                let d = Dialogo::nuevo("Texto de la forma (Mayús+Intro: otra línea)", Para::TextoForma(id), vec![("Texto", Valor::Lineas(Campo::nuevo(&s)))], pestana);
                self.abrir_dlg_maq(d);
            }
            _ => {}
        }
    }
    /// After a change that moves the object somewhere else.
    fn reubicar_elegido(&mut self) {
        if let Some(o) = &mut self.maq.objeto {
            o.ov.sitio.i = u32::MAX;
        }
    }
    pub(super) fn aceptar_objeto(&mut self, d: &Dialogo) -> Result<(), String> {
        let num = |i: usize, que: &str| numero(&d.texto(i)).ok_or(format!("{que}: escribe un número"));
        match d.para {
            Para::Tam(id, prop) => {
                let (mut w, mut h) = (num(0, "Ancho")? * CM, num(1, "Alto")? * CM);
                if d.si(2) {
                    // The one that was changed decides.
                    let antes = self.vw_maq().and_then(|v| v.con_ed(|e| e.info_objeto(id))).flatten();
                    if antes.is_some_and(|a| (a.ancho - w).abs() < 0.5) {
                        w = h * prop;
                    } else {
                        h = w / prop.max(0.01);
                    }
                }
                if !(1. ..=4000.).contains(&w) || !(1. ..=4000.).contains(&h) {
                    return Err("Ese tamaño no cabe en una página".into());
                }
                self.editar_word(|e, s| e.tam_objeto(s, id, w, h));
            }
            Para::Recorte(id) => {
                let mut r = [0.; 4];
                for (k, que) in ["Izquierda", "Arriba", "Derecha", "Abajo"].iter().enumerate() {
                    r[k] = num(k, que)? / 100.;
                }
                if r.iter().any(|v| !(0. ..=0.9).contains(v)) || r[0] + r[2] > 0.95 || r[1] + r[3] > 0.95 {
                    return Err("Cada lado va de 0 a 90 y tiene que quedar algo que ver".into());
                }
                self.editar_word(|e, s| e.recortar_objeto(s, id, r));
            }
            Para::Borde(id) => {
                let g = num(1, "Grosor")?;
                if !(0.25..=20.).contains(&g) {
                    return Err("El grosor va de 0,25 a 20 puntos".into());
                }
                let b = color_elegido(&d.campos[0].1, None).map(|c| (g, c));
                self.editar_word(|e, s| e.borde_objeto(s, id, b));
            }
            Para::Relleno(id) => {
                let c = color_elegido(&d.campos[0].1, None);
                self.editar_word(|e, s| e.relleno_objeto(s, id, c));
            }
            Para::Alternativo(id) => {
                let t = d.texto(0);
                self.editar_word(|e, s| e.poner_alternativo(s, id, &t));
            }
            Para::TextoForma(id) => {
                let t = d.texto(0);
                self.editar_word(|e, s| e.poner_texto_forma(s, id, &t));
            }
            Para::Forma(tipo) => {
                let linea = tipo == TipoForma::Linea;
                let k = if linea { 0 } else { 2 };
                let (w, h) = (num(k + 1, "Ancho")? * CM, num(k + 2, "Alto")? * CM);
                if !(0.1..=2000.).contains(&w) || !(0. ..=2000.).contains(&h) || !linea && h < 0.1 {
                    return Err("Ese tamaño no vale".into());
                }
                let (x, y) = self.vw_maq().and_then(|v| v.punto_cursor()).map_or((None, 0.), |p| (Some(p.0), p.1));
                let f = FormaNueva {
                    x,
                    y,
                    tipo,
                    texto: if linea { String::new() } else { d.texto(0) },
                    relleno: if linea { None } else { color_elegido(&d.campos[1].1, None) },
                    contorno: color_elegido(&d.campos[k].1, None).map(|c| (if linea { 1.5 } else { 1. }, c)),
                    ancho: w,
                    alto: h,
                };
                self.editar_word(|e, s| e.insertar_forma(s, &f));
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn estirar_por_las_esquinas_y_los_lados() {
        let c = [10., 10., 100., 50.];
        let r = |v: Caja| v.map(|x| (x * 100.).round() / 100.);
        assert_eq!(r(estirar(c, 4, 20., 0., true)), [10., 10., 120., 60.]);
        assert_eq!(estirar(c, 3, 20., 5., true), [10., 10., 120., 50.]);
        assert_eq!(estirar(c, 0, -10., 0., false), [0., 10., 110., 50.]);
        let p = r(estirar(c, 0, -10., 0., true));
        assert_eq!((p[2], p[3], p[0] + p[2], p[1] + p[3]), (110., 55., 110., 60.));
        // It never turns inside out.
        assert!(estirar(c, 4, -500., -500., false)[2] >= 4.);
    }
}
