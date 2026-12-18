//! Pivot table panel: fields to filters, columns, rows and values.
use super::datos::{Acc, Panel, FILA};
use super::*;
use ::hoja::dinamica::{self as din, Definicion, Funcion, Item};
use ::hoja::{Destino, Rango};

pub(super) struct PanelDinamica {
    pub pestana: u64,
    pub def: Definicion,
    nombres: Vec<String>,
    /// Whether the first value of each field is a number.
    numeros: Vec<bool>,
    /// Sheet and index of the table being changed; if none, a new one is created.
    cambia: Option<(usize, usize)>,
    elegido: usize,
    desde: usize,
    /// Field whose items are being chosen, with its items and whether they are shown.
    elementos: Option<(usize, Vec<(Item, bool)>)>,
    pub agarrado: Option<usize>,
    hoja_nueva: bool,
    pub celda: Campo,
    pub foco: bool,
}
const ANCHO: f32 = 660.;
const ALTO: f32 = 480.;
const LISTA: usize = 13;
const CAJAS: [&str; 4] = ["Filtros", "Columnas", "Filas", "Valores"];

impl PanelDinamica {
    fn largo(&self) -> usize {
        self.elementos.as_ref().map_or(self.nombres.len(), |e| e.1.len())
    }
    pub fn rodar(&mut self, d: f64) {
        let max = self.largo().saturating_sub(LISTA) as i64;
        self.desde = (self.desde as i64 + d.signum() as i64 * 3).clamp(0, max) as usize;
    }
    fn ver(&mut self) {
        let n = self.largo();
        self.elegido = self.elegido.min(n.saturating_sub(1));
        if self.elegido < self.desde {
            self.desde = self.elegido;
        } else if self.elegido >= self.desde + LISTA {
            self.desde = self.elegido + 1 - LISTA;
        }
    }
    /// Moves a field into a box.
    pub fn poner(&mut self, c: usize, k: u8) {
        let d = &mut self.def;
        if k == 3 {
            let f = if self.numeros.get(c) == Some(&true) { Funcion::Suma } else { Funcion::Cuenta };
            d.valores.push((c, f));
            return;
        }
        d.filas.retain(|x| *x != c);
        d.columnas.retain(|x| *x != c);
        d.filtros.retain(|x| *x != c);
        match k {
            0 => d.filtros.push(c),
            1 => d.columnas.push(c),
            _ => d.filas.push(c),
        }
    }
    fn caja(&self, k: u8) -> Vec<String> {
        let d = &self.def;
        let n = |c: &usize| self.nombres.get(*c).cloned().unwrap_or_default();
        match k {
            0 => d.filtros.iter().map(n).collect(),
            1 => d.columnas.iter().map(n).collect(),
            2 => d.filas.iter().map(n).collect(),
            _ => d.valores.iter().map(|(c, f)| trf!("{} de {}", crate::idioma::tr(f.nombre().trim_end_matches('.')), n(c))).collect(),
        }
    }
    fn quitar(&mut self, k: u8, i: usize) {
        let d = &mut self.def;
        match k {
            0 if i < d.filtros.len() => drop(d.filtros.remove(i)),
            1 if i < d.columnas.len() => drop(d.columnas.remove(i)),
            2 if i < d.filas.len() => drop(d.filas.remove(i)),
            3 if i < d.valores.len() => drop(d.valores.remove(i)),
            _ => {}
        }
    }
    /// Keeps the choice made in the item list and goes back to the fields.
    fn volver(&mut self) {
        if let Some((c, v)) = self.elementos.take() {
            let ocultos: std::collections::BTreeSet<String> = v.iter().filter(|x| !x.1).map(|x| x.0.clave()).collect();
            if ocultos.is_empty() {
                self.def.ocultos.remove(&c);
            } else {
                self.def.ocultos.insert(c, ocultos);
            }
            self.elegido = c;
            self.desde = 0;
            self.ver();
        }
    }
}

impl App {
    /// Pivot table under the cursor: sheet and index.
    pub(super) fn dinamica_aqui(&mut self) -> Option<(usize, usize)> {
        let (hoja, _, (f, c)) = self.activa()?;
        let v = self.vista_hoja()?;
        ::hoja::edicion::Editor::dinamica_en(&v.libro, hoja, f, c).map(|k| (hoja, k))
    }
    pub(super) fn abrir_dinamica(&mut self) {
        let Some((hoja, r, (f, c))) = self.hoja_y_seleccion() else { return };
        let cambia = self.dinamica_aqui();
        let def = match cambia {
            Some((h, k)) => match self.editar(|e, v| e.leer_dinamica(&v.libro, h, k)) {
                Some(d) => d,
                None => return,
            },
            None => {
                let Some(h) = self.vista_hoja().and_then(|v| v.hoja()) else { return };
                let origen = if (r.f0, r.c0) == (r.f1, r.c1) { super::hoja::bloque_entero(&h, f, c) } else { Rango { f1: r.f1.min(h.usadas.0.max(1) - 1), c1: r.c1.min(h.usadas.1.max(1) - 1), ..r } };
                if origen.f1 <= origen.f0 {
                    return self.anotar("Pon el cursor en una tabla con títulos y datos, o elígela entera");
                }
                Definicion::nueva(hoja, origen)
            }
        };
        let Some(v) = self.vista_hoja() else { return };
        let nombres = din::campos(&v.libro, &def);
        let fuente = &v.libro.hojas[def.hoja];
        let numeros = (0..nombres.len()).map(|i| fuente.celda(def.origen.f0 + 1, def.origen.c0 + i as u32).is_some_and(|x| x.tipo == ::hoja::Tipo::Num)).collect();
        let celda = Campo::nuevo(&format!("{}{}", ::hoja::letras((def.origen.c1 + 2).min(::hoja::MAX_COLS - 1)), def.origen.f0 + 1));
        self.datos.panel = Some(Panel::Dinamica(PanelDinamica { pestana: self.pestana_actual(), def, nombres, numeros, cambia, elegido: 0, desde: 0, elementos: None, agarrado: None, hoja_nueva: true, celda, foco: false }));
    }
    pub(super) fn actualizar_dinamica(&mut self) {
        let Some((h, k)) = self.dinamica_aqui() else { return self.anotar("Pon el cursor en una tabla dinámica") };
        if self.editar(|e, v| e.actualizar_dinamica(&mut v.libro, h, k)).is_some() {
            self.anotar("Tabla dinámica actualizada");
        }
    }
    pub(super) fn quitar_dinamica(&mut self) {
        let Some((h, k)) = self.dinamica_aqui() else { return };
        self.editar(|e, v| e.quitar_dinamica(&mut v.libro, h, k));
    }
    pub(super) fn plegar_dinamica(&mut self) {
        let Some((hoja, _, (f, c))) = self.activa() else { return };
        self.editar(|e, v| e.plegar_dinamica(&mut v.libro, hoja, f, c));
    }
    /// Opens the item list of a field, to choose which ones count.
    fn elementos_de(&mut self, c: usize) {
        let Some(Panel::Dinamica(p)) = &self.datos.panel else { return };
        let def = p.def.clone();
        let Some(v) = self.vista_hoja() else { return };
        let lista = din::elementos(&v.libro, &def, c);
        let Some(Panel::Dinamica(p)) = &mut self.datos.panel else { return };
        let ocultos = p.def.ocultos.get(&c);
        p.elementos = Some((c, lista.into_iter().map(|i| { let si = !ocultos.is_some_and(|s| s.contains(&i.clave())); (i, si) }).collect()));
        (p.elegido, p.desde) = (0, 0);
    }
    pub(super) fn accion_dinamica(&mut self, a: Acc) {
        let Some(Panel::Dinamica(p)) = &mut self.datos.panel else { return };
        p.foco = false;
        let mut abrir = None;
        match a {
            Acc::DCampo(i) => {
                let i = i as usize;
                if let Some((_, v)) = &mut p.elementos {
                    if let Some(x) = v.get_mut(i) {
                        x.1 = !x.1;
                    }
                    p.elegido = i;
                } else {
                    p.elegido = i;
                    p.agarrado = Some(i);
                }
            }
            Acc::DCaja(k) => {
                if p.elementos.is_none() && p.elegido < p.nombres.len() {
                    let c = p.elegido;
                    p.poner(c, k);
                }
            }
            Acc::DQuitar(k, i) => p.quitar(k, i as usize),
            Acc::DFuncion(i) => {
                if let Some(v) = p.def.valores.get_mut(i as usize) {
                    v.1 = v.1.siguiente();
                }
            }
            Acc::DElemento(i) => {
                if let Some((_, v)) = &mut p.elementos {
                    match i {
                        Some(i) => {
                            if let Some(x) = v.get_mut(i as usize) {
                                x.1 = !x.1;
                            }
                        }
                        None => {
                            let si = !v.iter().all(|x| x.1);
                            v.iter_mut().for_each(|x| x.1 = si);
                        }
                    }
                } else {
                    // From a box: opens the items of that field.
                    abrir = i;
                }
            }
            Acc::DVolver => p.volver(),
            Acc::DOpcion(k) => match k {
                0 => p.def.total_filas = !p.def.total_filas,
                1 => p.def.total_columnas = !p.def.total_columnas,
                2 => p.def.subtotales = !p.def.subtotales,
                3 => p.hoja_nueva = true,
                _ => {
                    p.hoja_nueva = false;
                    p.foco = true;
                    p.celda.todo();
                }
            },
            _ => {}
        }
        if let Some(c) = abrir {
            self.elementos_de(c as usize);
        }
    }
    pub(super) fn aceptar_dinamica(&mut self) {
        let Some(Panel::Dinamica(p)) = &mut self.datos.panel else { return };
        if p.elementos.is_some() {
            p.volver();
            return;
        }
        let (d, cambia, nueva, celda) = (p.def.clone(), p.cambia, p.hoja_nueva, p.celda.texto.trim().to_string());
        let destino = if nueva {
            Destino::HojaNueva
        } else {
            let Some(v) = self.vista_hoja() else { return };
            let (hoja, r) = match celda.rsplit_once('!') {
                Some((n, r)) => (v.libro.indice_hoja(n.trim_matches('\'')), r),
                None => (Some(v.idx), celda.as_str()),
            };
            match (hoja, ::hoja::referencia(r)) {
                (Some(h), Some((f, c))) => Destino::Celda(h, f, c),
                _ => return self.anotar("Escribe la celda donde va la tabla, como H1"),
            }
        };
        let r = match cambia {
            Some((h, k)) => self.editar(|e, v| e.cambiar_dinamica(&mut v.libro, h, k, &d).map(|_| (h, v.libro.hojas[h].dinamicas().get(k).copied().unwrap_or(Rango::una(0, 0))))),
            None => self.editar(|e, v| e.crear_dinamica(&mut v.libro, &d, destino)),
        };
        let Some((h, r)) = r else { return };
        self.datos.panel = None;
        if let Some(v) = self.vista_hoja() {
            v.ir_a_hoja(h);
            v.ir_a_celda(r.f0, r.c0);
        }
    }
    pub(super) fn tecla_dinamica(&mut self, k: Tecla, m: Mods, texto: Option<&str>) {
        let Some(Panel::Dinamica(p)) = &mut self.datos.panel else { return };
        if p.foco && !matches!(k, Tecla::Intro | Tecla::Esc | Tecla::Tab) {
            p.celda.tecla(k, m, texto);
            return;
        }
        match k {
            Tecla::Esc if p.foco => p.foco = false,
            Tecla::Esc if p.elementos.is_some() => p.volver(),
            Tecla::Esc => self.datos.panel = None,
            Tecla::Intro => self.aceptar_dinamica(),
            Tecla::Tab if p.cambia.is_none() => {
                p.foco = !p.foco;
                p.hoja_nueva = !p.foco && p.hoja_nueva;
                p.celda.todo();
            }
            Tecla::Arr => {
                p.elegido = p.elegido.saturating_sub(1);
                p.ver();
            }
            Tecla::Aba => {
                p.elegido += 1;
                p.ver();
            }
            Tecla::Supr | Tecla::Borrar if p.elementos.is_none() => {
                let c = p.elegido;
                p.def.quitar(c);
            }
            Tecla::Letra(' ') => {
                if let Some((_, v)) = &mut p.elementos {
                    if let Some(x) = v.get_mut(p.elegido) {
                        x.1 = !x.1;
                    }
                }
            }
            Tecla::Letra(c @ '1'..='4') if p.elementos.is_none() && p.elegido < p.nombres.len() => {
                let e = p.elegido;
                p.poner(e, c as u8 - b'1');
            }
            Tecla::Letra('e') if p.elementos.is_none() => {
                let c = p.elegido;
                self.elementos_de(c);
            }
            _ => {}
        }
    }
    pub(super) fn pintar_dinamica(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(Panel::Dinamica(p)) = &self.datos.panel else { return };
        let titulo = if p.cambia.is_some() { "Cambiar la tabla dinámica" } else { "Tabla dinámica" };
        let (nombres, def, elementos, elegido, desde, cambia, nueva, celda, foco) = (p.nombres.clone(), p.def.clone(), p.elementos.clone(), p.elegido, p.desde, p.cambia, p.hoja_nueva, p.celda.clone(), p.foco);
        let cajas: Vec<Vec<String>> = (0..4).map(|k| p.caja(k)).collect();
        let agarrado = p.agarrado.and_then(|c| nombres.get(c).cloned());
        let (x, y) = self.marco_panel(o, aw, ah, ANCHO, ALTO, titulo, t);
        let origen = trf!("Datos: {}", def.origen.a1());
        let w = self.ancho(&origen, 13., false);
        self.rotulo(o, &origen, x + ANCHO - 12. - w, y + 18., 13., t.tenue, false);
        // Left list: fields, or the items of one.
        let (lx, ly, lw) = (x + 12., y + 40., 210.);
        let total = elementos.as_ref().map_or(nombres.len(), |e| e.1.len());
        match &elementos {
            Some((c, v)) => {
                let w = self.boton(o, "← Campos", lx - 6., ly - 4., 24., Accion::Datos(Acc::DVolver), t);
                self.recortado(o, &nombres[*c], lx + w + 4., ly + 8., lw - w - 4., TAM, t.texto);
                let todos = v.iter().all(|x| x.1);
                self.casilla_panel(o, lx, ly + 24., "(Todos)", todos, Accion::Datos(Acc::DElemento(None)), t);
            }
            None => {
                self.rotulo(o, "Campos", lx, ly + 8., TAM, t.tenue, false);
            }
        }
        let y0 = ly + if elementos.is_some() { 48. } else { 24. };
        let filas = if elementos.is_some() { LISTA - 1 } else { LISTA };
        o.push(Orden::Rect { x: lx - 2., y: y0 - 2., w: lw + 4., h: filas as f32 * FILA + 4., color: t.campo });
        o.extend(dibujo::marco(lx - 2., y0 - 2., lw + 4., filas as f32 * FILA + 4., 1., t.linea));
        for i in desde..(desde + filas).min(total) {
            let yy = y0 + (i - desde) as f32 * FILA;
            let c = [lx, yy, lw, FILA];
            if i == elegido {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.cabecera_activa });
            } else if dentro(c, self.raton.0, self.raton.1) {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.encima });
            }
            match &elementos {
                Some((_, v)) => {
                    let (it, si) = &v[i];
                    self.pintar_marca(o, [lx + 4., yy + 4., 14., 14.], *si, t);
                    self.recortado(o, &it.texto(), lx + 24., yy + 11., lw - 28., TAM, t.texto);
                }
                None => {
                    let usado = def.filas.contains(&i) || def.columnas.contains(&i) || def.filtros.contains(&i) || def.valores.iter().any(|v| v.0 == i);
                    let n = if nombres[i].is_empty() { "(sin título)" } else { &nombres[i] };
                    self.recortado(o, n, lx + 6., yy + 11., lw - 12., TAM, if usado { t.acento } else { t.texto });
                }
            }
            self.zonas.push((c, Accion::Datos(Acc::DCampo(i as u16))));
        }
        if total > filas {
            let (h, g) = (filas as f32 * FILA, (filas as f32 * FILA * filas as f32 / total as f32).max(14.));
            let k = desde as f32 / (total - filas) as f32;
            o.push(Orden::Rect { x: lx + lw - 4., y: y0 + (h - g) * k, w: 4., h: g, color: t.tenue });
        }
        // The four boxes.
        let (cx, cw, ch) = (x + 240., (ANCHO - 240. - 20.) / 2., 150.);
        for k in 0..4u8 {
            let bx = cx + (k % 2) as f32 * (cw + 8.);
            let by = ly + (k / 2) as f32 * (ch + 10.);
            self.rotulo(o, CAJAS[k as usize], bx, by + 8., TAM, t.tenue, false);
            let c = [bx, by + 20., cw, ch - 20.];
            let encima = dentro(c, self.raton.0, self.raton.1);
            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if encima && agarrado.is_some() { t.cabecera_activa } else { t.campo } });
            o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., t.linea));
            self.zonas.push((c, Accion::Datos(Acc::DCaja(k))));
            for (i, s) in cajas[k as usize].iter().enumerate().take(5) {
                let yy = c[1] + 2. + i as f32 * FILA;
                let campo = match k {
                    0 => def.filtros.get(i),
                    1 => def.columnas.get(i),
                    2 => def.filas.get(i),
                    _ => def.valores.get(i).map(|v| &v.0),
                };
                let filtrado = campo.is_some_and(|c| def.ocultos.contains_key(c)) && k < 3;
                let e = [bx + 2., yy, cw - 26., FILA];
                if dentro(e, self.raton.0, self.raton.1) {
                    o.push(Orden::Rect { x: e[0], y: e[1], w: e[2], h: e[3], color: t.encima });
                }
                let s = if k == 3 { format!("{s} ▾") } else if filtrado { format!("{s}  (filtrado)") } else { s.clone() };
                self.recortado(o, &s, bx + 8., yy + 11., cw - 34., TAM, t.texto);
                let a = if k == 3 { Acc::DFuncion(i as u16) } else { Acc::DElemento(campo.map(|c| *c as u16)) };
                self.zonas.push((e, Accion::Datos(a)));
                let q = [bx + cw - 22., yy + 2., 18., 18.];
                if dentro(q, self.raton.0, self.raton.1) {
                    o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.linea });
                }
                Self::aspa(o, q[0] + 9., q[1] + 9., 4., t.tenue);
                self.zonas.push((q, Accion::Datos(Acc::DQuitar(k, i as u16))));
            }
            if cajas[k as usize].len() > 5 {
                self.rotulo(o, &format!("y {} más", cajas[k as usize].len() - 5), bx + 8., c[1] + c[3] - 10., 12., t.tenue, false);
            }
        }
        // Options.
        let mut oy = ly + 2. * (ch + 10.) + 4.;
        let mut ox = cx;
        ox += self.casilla_panel(o, ox, oy, "Total de filas", def.total_filas, Accion::Datos(Acc::DOpcion(0)), t);
        ox += self.casilla_panel(o, ox, oy, "Total de columnas", def.total_columnas, Accion::Datos(Acc::DOpcion(1)), t);
        self.casilla_panel(o, ox, oy, "Subtotales", def.subtotales, Accion::Datos(Acc::DOpcion(2)), t);
        oy += FILA + 6.;
        if cambia.is_none() {
            let mut ox = cx;
            self.rotulo(o, "Dónde:", ox, oy + 11., TAM, t.tenue, false);
            ox += 52.;
            ox += self.opcion_panel(o, ox, oy, "Hoja nueva", nueva, Accion::Datos(Acc::DOpcion(3)), t);
            ox += self.opcion_panel(o, ox, oy, "En la celda", !nueva, Accion::Datos(Acc::DOpcion(4)), t);
            self.campo_panel(o, &celda, [ox, oy - 1., 96., 24.], 0, foco, t);
        }
        self.rotulo(o, "Arrastra los campos a las cajas, o elige uno y pulsa 1 a 4. Pulsa un campo de una caja para elegir sus elementos.", x + 12., y + ALTO - 52., 12., t.tenue, false);
        let w = self.boton(o, "Aceptar", x + 8., y + ALTO - 38., 30., Accion::Datos(Acc::Aceptar), t);
        self.boton(o, "Cancelar", x + 14. + w, y + ALTO - 38., 30., Accion::Datos(Acc::Cancelar), t);
        // The dragged field follows the mouse.
        if let Some(s) = agarrado.filter(|_| (self.raton.0 - self.pulsado.0).abs() >= 4. || (self.raton.1 - self.pulsado.1).abs() >= 4.) {
            let w = self.ancho(&s, TAM, false) + 16.;
            let (mx, my) = (self.raton.0 + 8., self.raton.1 + 4.);
            o.push(Orden::Velo { x: mx, y: my, w, h: FILA, color: t.acento, alfa: 0.25 });
            self.rotulo(o, &s, mx + 8., my + 11., TAM, t.texto, false);
        }
    }
}
