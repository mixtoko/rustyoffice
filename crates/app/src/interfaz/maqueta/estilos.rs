//! Styles panel (F11): the document's paragraph and character styles, the ones in use first.
use super::dialogo::{color_elegido, elige_color, Dialogo, Para, Valor};
use super::*;
use documento::edicion::{nombre_visible, DatosEstilo, FormatoP, InfoEstilo};
use documento::{Alin, Interlinea};

pub(super) struct Panel {
    pub desde: usize,
    lista: Vec<InfoEstilo>,
    /// The ones not in use are shown.
    otros: bool,
    pestana: u64,
}
enum Fila {
    Titulo(&'static str),
    Plegar(usize),
    Estilo(usize),
}
const ALINEACIONES: [(&str, Alin); 4] = [("Izquierda", Alin::Izquierda), ("Centrada", Alin::Centro), ("Derecha", Alin::Derecha), ("Justificada", Alin::Justificado)];
const INTERLINEAS: [(&str, f32); 5] = [("Sencillo", 1.), ("1,15", 1.15), ("1,5 líneas", 1.5), ("Doble", 2.), ("Triple", 3.)];

impl App {
    pub(in crate::interfaz) fn alternar_estilos(&mut self) {
        if self.maq.estilos.take().is_some() {
            return;
        }
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        self.maq.estilos = Some(Panel { desde: 0, lista: vec![], otros: false, pestana: 0 });
        self.renovar_estilos_panel();
    }
    pub(super) fn renovar_estilos_panel(&mut self) {
        let id = self.pestana_maq();
        let mut l = self.vw_maq().and_then(|v| v.con_ed_mut(|e| e.lista_estilos())).unwrap_or_default();
        // In use first; paragraphs before characters, and then by name.
        l.sort_by_key(|x| (x.usos == 0 && !x.defecto, x.caracter, x.datos.nombre.to_lowercase()));
        if let Some(p) = &mut self.maq.estilos {
            (p.lista, p.pestana) = (l, id);
        }
    }
    fn filas_estilos(p: &Panel) -> Vec<Fila> {
        let en_uso = |x: &InfoEstilo| x.usos > 0 || x.defecto;
        let mut v = vec![Fila::Titulo("En uso")];
        v.extend(p.lista.iter().enumerate().filter(|x| en_uso(x.1)).map(|x| Fila::Estilo(x.0)));
        let n = p.lista.iter().filter(|x| !en_uso(x)).count();
        if n > 0 {
            v.push(Fila::Plegar(n));
            if p.otros {
                v.extend(p.lista.iter().enumerate().filter(|x| !en_uso(x.1)).map(|x| Fila::Estilo(x.0)));
            }
        }
        v
    }
    pub(in crate::interfaz) fn pintar_estilos(&mut self, o: &mut Vec<Orden>, c: Caja, t: &Tema) {
        if self.maq.estilos.as_ref().is_some_and(|p| p.pestana != self.pestana_maq()) {
            self.renovar_estilos_panel();
        }
        self.cabecera_panel(o, c, "Estilos", Am::Estilos, t);
        let Some(p) = self.maq.estilos.take() else { return };
        let actual = self.vw_maq().and_then(|v| {
            let s = v.sitio_cursor()?;
            v.con_ed(|e| e.parrafo(s.p).map(|p| p.prop.estilo.to_string())).flatten()
        });
        if self.vw_maq().is_some_and(|v| v.en_fondo()) {
            self.rotulo(o, "Actualizando…", c[0] + 80., c[1] + 16., 12., t.tenue, false);
        }
        let mut y = c[1] + 32.;
        self.boton(o, "Nuevo desde la selección…", c[0] + 6., y, 26., Accion::Maq(Am::NuevoEstilo), t);
        y += 32.;
        o.push(Orden::Rect { x: c[0], y, w: c[2], h: 1. / self.e, color: t.linea });
        let filas = Self::filas_estilos(&p);
        let caben = ((c[1] + c[3] - y) / FILA).floor().max(1.) as usize;
        let desde = p.desde.min(filas.len().saturating_sub(caben));
        for f in filas.iter().skip(desde).take(caben) {
            let r = [c[0] + 2., y, c[2] - 4., FILA];
            let encima = dentro(r, self.raton.0, self.raton.1);
            match f {
                Fila::Titulo(s) => {
                    self.rotulo(o, s, c[0] + 12., y + FILA / 2., 12., t.tenue, false);
                }
                Fila::Plegar(n) => {
                    if encima {
                        o.push(Orden::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.encima });
                    }
                    let s = trf!("{} Otros estilos ({})", if p.otros { "▾" } else { "▸" }, n);
                    self.rotulo(o, &s, c[0] + 12., y + FILA / 2., 12., t.tenue, false);
                    self.zonas.push((r, Accion::Maq(Am::Otros)));
                }
                Fila::Estilo(i) => {
                    let e = &p.lista[*i];
                    let es = actual.as_deref().is_some_and(|a| a == e.id || a.is_empty() && e.defecto && !e.caracter);
                    if es {
                        o.push(Orden::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.cabecera_activa });
                    } else if encima {
                        o.push(Orden::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.encima });
                    }
                    self.rotulo(o, if e.caracter { "a" } else { "¶" }, c[0] + 12., y + FILA / 2., 12., t.tenue, false);
                    let botones = if encima { if e.propio { 48. } else { 26. } } else { 0. };
                    let nombre = nombre_visible(&e.datos.nombre);
                    let cuenta = if e.usos > 0 { format!("{}", e.usos) } else { String::new() };
                    let wc = if cuenta.is_empty() { 0. } else { self.ancho(&cuenta, 12., false) + 8. };
                    self.recortado(o, &nombre, c[0] + 28., y + FILA / 2., c[2] - 36. - botones - wc, TAM, t.texto);
                    if !cuenta.is_empty() {
                        self.rotulo(o, &cuenta, c[0] + c[2] - 8. - botones - wc + 4., y + FILA / 2., 12., t.tenue, false);
                    }
                    self.zonas.push((r, Accion::Maq(Am::Aplicar(*i as u16))));
                    if encima {
                        let mut bx = c[0] + c[2] - 6. - botones;
                        for (s, a) in [("✎", Am::Modificar(*i as u16)), ("×", Am::Borrar(*i as u16))].into_iter().take(if e.propio { 2 } else { 1 }) {
                            let b = [bx, y + 1., 22., FILA - 2.];
                            if dentro(b, self.raton.0, self.raton.1) {
                                o.push(Orden::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.linea });
                            }
                            self.rotulo(o, s, b[0] + 11., b[1] + b[3] / 2., TAM, t.texto, true);
                            self.zonas.push((b, Accion::Maq(a)));
                            bx += 24.;
                        }
                    }
                }
            }
            y += FILA;
        }
        self.maq.estilos = Some(Panel { desde, ..p });
    }
    pub(in crate::interfaz) fn orden_estilos(&mut self, a: Am) {
        let Some(p) = &mut self.maq.estilos else { return };
        let elegido = match a {
            Am::Aplicar(i) | Am::Borrar(i) | Am::Modificar(i) => p.lista.get(i as usize).cloned(),
            _ => None,
        };
        let info = |_: u16| elegido.clone();
        match a {
            Am::Otros => p.otros = !p.otros,
            Am::Aplicar(i) => {
                let Some(e) = info(i) else { return };
                if e.caracter {
                    self.editar_word(|ed, s| ed.estilo_caracter(s, Some(&e.id)));
                } else {
                    let f = FormatoP::Estilo(e.id.clone());
                    self.editar_word(|ed, s| ed.parrafos_con(s, &f));
                }
                if let Some(v) = self.vw_maq() {
                    v.renovar_estilos();
                }
                self.renovar_estilos_panel();
            }
            Am::Borrar(i) => {
                let Some(e) = info(i) else { return };
                if self.editar_en_fondo(|ed, s| ed.borrar_estilo(s, &e.id)) {
                    self.renovar_estilos_panel();
                }
            }
            Am::NuevoEstilo => {
                let d = Dialogo::nuevo("Nuevo estilo desde la selección", Para::NuevoEstilo, vec![("Nombre", Valor::Texto(Campo::nuevo("Mi estilo"))), ("Tipo", Valor::Elige(0, vec!["Párrafo".into(), "Carácter".into()]))], self.pestana_maq());
                self.abrir_dlg_maq(d);
            }
            Am::Modificar(i) => {
                let Some(e) = info(i) else { return };
                let d = self.dialogo_estilo(&e);
                self.abrir_dlg_maq(d);
            }
            _ => {}
        }
    }
    fn dialogo_estilo(&self, e: &InfoEstilo) -> Dialogo {
        let x = &e.datos;
        let mut fuentes: Vec<String> = super::super::hoja::FUENTES.iter().map(|s| s.to_string()).collect();
        let fi = fuentes.iter().position(|f| f.eq_ignore_ascii_case(&x.fuente)).unwrap_or_else(|| {
            fuentes.insert(0, x.fuente.clone());
            0
        });
        // Bases and following styles: the others of the same kind.
        let otros: Vec<&InfoEstilo> = self.maq.estilos.iter().flat_map(|p| &p.lista).filter(|o| o.caracter == e.caracter && o.id != e.id && !o.id.starts_with('+')).collect();
        let mut bases = vec!["(ninguno)".to_string()];
        bases.extend(otros.iter().map(|o| nombre_visible(&o.datos.nombre)));
        let bi = otros.iter().position(|o| o.id == x.basado).map_or(0, |i| i + 1);
        let mut v = vec![
            ("Nombre", Valor::Texto(Campo::nuevo(&nombre_visible(&x.nombre)))),
            ("Fuente", Valor::Elige(fi, fuentes)),
            ("Tamaño (pt)", Valor::Texto(Campo::nuevo(&format!("{}", x.tam).replace('.', ",")))),
            ("Color", elige_color(x.color)),
            ("Negrita", Valor::Si(x.negrita)),
            ("Cursiva", Valor::Si(x.cursiva)),
            ("Basado en", Valor::Elige(bi, bases)),
        ];
        if !e.caracter {
            let ai = ALINEACIONES.iter().position(|a| a.1 == x.alin).unwrap_or(0);
            let mut lineas: Vec<String> = INTERLINEAS.iter().map(|l| l.0.to_string()).collect();
            let li = match x.interlinea {
                Interlinea::Multiple(m) => INTERLINEAS.iter().position(|l| (l.1 - m).abs() < 0.01),
                _ => None,
            }
            .unwrap_or_else(|| {
                lineas.push(match x.interlinea {
                    Interlinea::Multiple(m) => format!("{m:.2} veces").replace('.', ","),
                    Interlinea::Minimo(p) => format!("Mínimo {p} pt"),
                    Interlinea::Exacto(p) => format!("Exacto {p} pt"),
                });
                lineas.len() - 1
            });
            let mut sig = vec!["(el mismo)".to_string()];
            sig.extend(otros.iter().map(|o| nombre_visible(&o.datos.nombre)));
            let si = otros.iter().position(|o| o.id == x.siguiente).map_or(0, |i| i + 1);
            v.extend([
                ("Alineación", Valor::Elige(ai, ALINEACIONES.iter().map(|a| a.0.to_string()).collect())),
                ("Sangría izquierda (cm)", Valor::Texto(Campo::nuevo(&cm(x.izq)))),
                ("Sangría derecha (cm)", Valor::Texto(Campo::nuevo(&cm(x.der)))),
                ("Primera línea (cm)", Valor::Texto(Campo::nuevo(&cm(x.primera)))),
                ("Espacio antes (pt)", Valor::Texto(Campo::nuevo(&format!("{}", x.antes).replace('.', ",")))),
                ("Espacio después (pt)", Valor::Texto(Campo::nuevo(&format!("{}", x.despues).replace('.', ",")))),
                ("Interlineado", Valor::Elige(li, lineas)),
                ("Estilo siguiente", Valor::Elige(si, sig)),
            ]);
        }
        Dialogo::nuevo(&trf!("Modificar el estilo «{}»", nombre_visible(&x.nombre)), Para::ModEstilo(e.id.clone(), e.caracter), v, self.pestana_maq())
    }
    pub(super) fn aceptar_estilo(&mut self, d: &Dialogo) -> Result<(), String> {
        match &d.para {
            Para::NuevoEstilo => {
                let n = d.texto(0).trim().to_string();
                if n.is_empty() {
                    return Err("Pon un nombre al estilo".into());
                }
                let caracter = d.elegido(1) == 1;
                if self.maq.estilos.iter().flat_map(|p| &p.lista).any(|x| nombre_visible(&x.datos.nombre).eq_ignore_ascii_case(&n)) {
                    return Err("Ya hay un estilo con ese nombre".into());
                }
                self.editar_word(|e, s| e.nuevo_estilo(s, &n, caracter).map(|r| r.0));
            }
            Para::ModEstilo(id, caracter) => {
                let Some(antes) = self.maq.estilos.iter().flat_map(|p| &p.lista).find(|x| &x.id == id).map(|x| x.datos.clone()) else { return Ok(()) };
                let otros: Vec<String> = self.maq.estilos.iter().flat_map(|p| &p.lista).filter(|o| o.caracter == *caracter && &o.id != id && !o.id.starts_with('+')).map(|o| o.id.clone()).collect();
                let num = |i: usize, que: &str| numero(&d.texto(i)).ok_or(trf!("{}: escribe un número", crate::idioma::tr(que)));
                let nombre = d.texto(0).trim().to_string();
                if nombre.is_empty() {
                    return Err("El estilo necesita un nombre".into());
                }
                let fuente = match &d.campos[1].1 {
                    Valor::Elige(k, l) => l.get(*k).cloned().unwrap_or(antes.fuente.clone()),
                    _ => antes.fuente.clone(),
                };
                let tam = num(2, "Tamaño")?;
                if !(1. ..=1638.).contains(&tam) {
                    return Err("El tamaño va de 1 a 1638 puntos".into());
                }
                let mut n = DatosEstilo {
                    // The visible name stays as it was if it was only translated here.
                    nombre: if nombre == nombre_visible(&antes.nombre) { antes.nombre.clone() } else { nombre },
                    fuente,
                    tam,
                    color: color_elegido(&d.campos[3].1, antes.color),
                    negrita: d.si(4),
                    cursiva: d.si(5),
                    basado: d.elegido(6).checked_sub(1).and_then(|i| otros.get(i).cloned()).unwrap_or_default(),
                    ..antes.clone()
                };
                if !caracter {
                    n.alin = ALINEACIONES.get(d.elegido(7)).map_or(antes.alin, |a| a.1);
                    n.izq = num(8, "Sangría izquierda")? * CM;
                    n.der = num(9, "Sangría derecha")? * CM;
                    n.primera = num(10, "Primera línea")? * CM;
                    n.antes = num(11, "Espacio antes")?.max(0.);
                    n.despues = num(12, "Espacio después")?.max(0.);
                    n.interlinea = INTERLINEAS.get(d.elegido(13)).map_or(antes.interlinea, |l| Interlinea::Multiple(l.1));
                    n.siguiente = d.elegido(14).checked_sub(1).and_then(|i| otros.get(i).cloned()).unwrap_or_default();
                }
                if n == antes {
                    return Ok(());
                }
                let id = id.clone();
                // Used all over the document: the visible pages first, the rest in another thread.
                if !self.editar_en_fondo(|e, s| e.modificar_estilo(s, &id, &n)) {
                    let e = self.pestanas.get_mut(self.actual).and_then(|p| p.nota.take()).unwrap_or_default();
                    return Err(e);
                }
            }
            _ => {}
        }
        if let Some(v) = self.vw_maq() {
            v.renovar_estilos();
        }
        self.renovar_estilos_panel();
        Ok(())
    }
}

#[cfg(test)]
impl App {
    pub(super) fn nombres_estilos(&self) -> Vec<(String, usize)> {
        self.maq.estilos.iter().flat_map(|p| &p.lista).map(|x| (nombre_visible(&x.datos.nombre), x.usos)).collect()
    }
}

