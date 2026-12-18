//! Defined names: the Name Box left of the formula bar and the Manage Names dialog (Ctrl+F3).
//!
//! The Name Box shows the address of the selection, or its name if it has one. Typing a
//! reference or a name there goes to it; typing a new name defines it for the selection.
use super::*;
use ::hoja::nombres;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum Hace {
    /// Click on the box: start typing in it.
    Caja,
    /// The arrow: the list of names.
    Menu,
    /// Go to a name of that list.
    Ir(u16),
}
/// Names compared with the selection on every frame, at most.
const MAX_COMPARAR: usize = 200;
const ANCHO_CAJA: f32 = 126.;

const NOMBRE: u8 = 1;
const REF: u8 = 2;
const AMBITO: u8 = 3;
const LISTA: u8 = 10;
const ANADIR: u8 = 20;
const CAMBIAR: u8 = 21;
const QUITAR: u8 = 22;

impl App {
    pub(in super::super) fn hacer_nombre(&mut self, a: Hace) {
        match a {
            Hace::Caja => {
                if !self.confirmar_celda(0, 0) {
                    return;
                }
                let t = self.texto_caja().unwrap_or_default();
                let mut c = Campo::nuevo(&t);
                c.todo();
                self.datos.caja = Some(c);
                self.foco = Some(Cual::Caja);
            }
            Hace::Menu => {
                let Some(v) = self.vista_hoja() else { return };
                let lista: Vec<String> = nombres::visibles(&v.libro).iter().filter(|n| nombres::rango_de(&v.libro, &n.formula, n.hoja.unwrap_or(v.idx)).is_some()).map(|n| n.nombre.clone()).take(60).collect();
                let mut o: Vec<barra::Opcion> = lista.into_iter().enumerate().map(|(i, n)| op(n, "", Accion::Dialogo(Act::Nombre(Hace::Ir(i as u16))))).collect();
                if o.is_empty() {
                    o.push(op("(no hay nombres)", "", Accion::Cancelado));
                }
                o.extend([raya(), op("Gestionar nombres…", "Ctrl+F3", Accion::Dialogo(Act::Abrir(Abre::Nombres)))]);
                let y = ALTO_PEST + ALTO_BARRA + barra::ALTO_FORMATO + ALTO_FORMULA;
                self.abrir_menu(0., y, o);
            }
            Hace::Ir(i) => {
                let Some(v) = self.vista_hoja() else { return };
                let n = nombres::visibles(&v.libro).iter().filter(|n| nombres::rango_de(&v.libro, &n.formula, n.hoja.unwrap_or(v.idx)).is_some()).nth(i as usize).map(|n| n.nombre.clone());
                if let Some(n) = n {
                    let r = self.ir_o_definir(&n);
                    self.anotar(r.unwrap_or_else(|e| e));
                }
            }
        }
    }
    /// The address of the selection, or the name that stands for exactly it.
    fn texto_caja(&self) -> Option<String> {
        let Some(Vista::Hoja(v)) = self.vista() else { return None };
        let (r, _) = v.seleccion()?;
        let l = &v.libro;
        if l.nombres.len() <= MAX_COMPARAR {
            // Cheap enough for every frame: no sorting, no name lookups.
            let propio = |n: &&::hoja::Nombre| !n.nombre.starts_with('_') && n.hoja.is_none_or(|h| h == v.idx);
            if let Some(n) = l.nombres.iter().filter(propio).find(|n| nombres::rango_de_referencia(l, &n.formula, v.idx) == Some((v.idx, r))) {
                return Some(n.nombre.clone());
            }
        }
        None
    }
    /// Paints the Name Box: the field while typing, otherwise `celda` or the name.
    pub(in super::super) fn pintar_caja(&mut self, o: &mut Vec<Orden>, celda: &str, y: f32, t: &Tema) {
        if self.datos.caja.is_some() && self.foco != Some(Cual::Caja) {
            self.datos.caja = None;
        }
        let h = ALTO_FORMULA;
        let flecha_x = ANCHO_CAJA - 18.;
        match self.datos.caja.clone() {
            Some(c) => {
                let caja = [4., y + 2., flecha_x - 6., h - 4.];
                o.push(Orden::Rect { x: caja[0], y: caja[1], w: caja[2], h: caja[3], color: t.campo });
                o.extend(dibujo::marco(caja[0], caja[1], caja[2], caja[3], 1., t.acento));
                let cara = self.fuentes.buscar("Carlito", false, false);
                let e = self.pintar_campo(o, &c, [caja[0] + 4., caja[1], caja[2] - 8., caja[3]], &cara, TAM, t.texto, t);
                self.escritos.push((Cual::Caja, e));
                self.zonas.push((caja, Accion::Campo(Cual::Caja)));
            }
            None => {
                let s = self.texto_caja().unwrap_or_else(|| celda.to_string());
                self.recortado_crudo(o, &s, 10., y + h / 2., flecha_x - 14., TAM, t.texto);
                self.zonas.push(([0., y, flecha_x, h], Accion::Dialogo(Act::Nombre(Hace::Caja))));
            }
        }
        flecha(o, flecha_x + 6., y + h / 2., t.tenue);
        self.zonas.push(([flecha_x, y, 18., h], Accion::Dialogo(Act::Nombre(Hace::Menu))));
    }
    /// Keys while the Name Box has the focus; `None` if it does not.
    /// Also Ctrl+F3, which opens Manage Names.
    pub(in super::super) fn tecla_caja(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Option<Orden2>> {
        if self.foco != Some(Cual::Caja) {
            if k == Tecla::F3 && m.ctrl && self.dialogo.is_none() && matches!(self.vista(), Some(Vista::Hoja(_))) {
                self.abrir_nombres();
                return Some(None);
            }
            return None;
        }
        let c = self.datos.caja.as_mut()?;
        match k {
            Tecla::Intro => {
                let t = c.texto.clone();
                self.datos.caja = None;
                self.foco = None;
                match self.ir_o_definir(&t) {
                    Ok(s) if !s.is_empty() => self.anotar(s),
                    Ok(_) => {}
                    Err(e) => self.anotar(e),
                }
            }
            Tecla::Esc | Tecla::Tab => {
                self.datos.caja = None;
                self.foco = None;
            }
            Tecla::Letra('v') if m.ctrl => return Some(Some(Orden2::Pegar)),
            Tecla::Letra('c') if m.ctrl => return Some(Some(Orden2::Copiar(c.elegido().to_string()))),
            _ => {
                c.tecla(k, m, texto);
            }
        }
        Some(None)
    }
    pub(in super::super) fn pegar_caja(&mut self, s: &str) -> bool {
        match (self.foco, &mut self.datos.caja) {
            (Some(Cual::Caja), Some(c)) => {
                c.insertar(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(255).collect::<String>());
                true
            }
            _ => false,
        }
    }
    /// Goes to a name or reference; a new valid name is defined for the selection.
    fn ir_o_definir(&mut self, texto: &str) -> Result<String, String> {
        let t = texto.trim();
        let v = self.vista_hoja().ok_or("")?;
        if t.is_empty() {
            return Ok(String::new());
        }
        if let Some((h, r)) = nombres::rango_de(&v.libro, t, v.idx) {
            if v.libro.hojas.get(h).is_some_and(|h| h.oculta) {
                return Err("Está en una hoja oculta".into());
            }
            if h != v.idx {
                v.ir_a_hoja(h);
            }
            v.ir_a_celda(r.f0, r.c0);
            v.elegir(r);
            return Ok(String::new());
        }
        if v.libro.nombre(t, v.idx).is_some() {
            return Err(trf!("«{}» no se refiere a un rango", t));
        }
        nombres::valido(t).map_err(|_| trf!("«{}» no es una referencia ni un nombre válido", t))?;
        let (i, r, _) = self.activa().ok_or("")?;
        let v = self.vista_hoja().ok_or("")?;
        let referencia = nombres::referencia_absoluta(&v.libro, i, r);
        self.editar(|e, v| e.definir_nombre(&mut v.libro, None, t, None, &referencia)).ok_or_else(|| condicional::nota(self))?;
        Ok(trf!("Nombre «{}» definido para {}", t, referencia))
    }
    /// Opens Manage Names, ready to define one for the selection.
    pub(in super::super) fn abrir_nombres(&mut self) {
        if !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((i, r, _)) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let referencia = format!("={}", nombres::referencia_absoluta(&v.libro, i, r));
        let mut g = Gestor { lista: vec![], elegida: usize::MAX, ambito: 0, hojas: v.libro.hojas.iter().map(|h| h.nombre.clone()).collect() };
        g.releer(&v.libro);
        self.abrir_dialogo(Box::new(g), vec![(NOMBRE, String::new()), (REF, referencia)], NOMBRE);
    }
}

/// Manage Names: the list, and the name, reference and scope being edited.
struct Gestor {
    /// Name, scope and what it refers to, in Spanish.
    lista: Vec<(String, Option<usize>, String)>,
    elegida: usize,
    /// 0 is the workbook; k is sheet k - 1.
    ambito: usize,
    hojas: Vec<String>,
}
impl Gestor {
    fn releer(&mut self, l: &::hoja::Libro) {
        self.lista = nombres::visibles(l).iter().map(|n| (n.nombre.clone(), n.hoja, format!("={}", ::hoja::funciones::a_espanol(&n.formula)))).collect();
    }
    fn ambito(&self, h: Option<usize>) -> String {
        match h {
            None => crate::idioma::tr("Libro").to_string(),
            Some(h) => self.hojas.get(h).cloned().unwrap_or_default(),
        }
    }
    fn hacer(&mut self, app: &mut App, d: &mut Dialogo, b: u8) -> Result<(), String> {
        let (nombre, referencia) = (d.texto(NOMBRE).trim().to_string(), d.texto(REF).to_string());
        let hoja = self.ambito.checked_sub(1);
        let antes = self.lista.get(self.elegida).map(|x| (x.0.clone(), x.1));
        let r = match b {
            ANADIR => app.editar(|e, v| e.definir_nombre(&mut v.libro, None, &nombre, hoja, &referencia)),
            CAMBIAR => {
                let (n, h) = antes.clone().ok_or("Elige en la lista el nombre que quieres cambiar")?;
                app.editar(|e, v| e.definir_nombre(&mut v.libro, Some((&n, h)), &nombre, hoja, &referencia))
            }
            _ => {
                let (n, h) = antes.clone().ok_or("Elige en la lista el nombre que quieres eliminar")?;
                app.editar(|e, v| e.quitar_nombre(&mut v.libro, &n, h))
            }
        };
        r.ok_or_else(|| condicional::nota(app))?;
        if let Some(v) = app.vista_hoja() {
            self.releer(&v.libro);
        }
        self.elegida = match b {
            QUITAR => {
                d.poner(NOMBRE, "");
                usize::MAX
            }
            _ => self.lista.iter().position(|x| x.0.eq_ignore_ascii_case(&nombre) && x.1 == hoja).unwrap_or(usize::MAX),
        };
        Ok(())
    }
}
impl Contenido for Gestor {
    fn titulo(&self) -> String {
        "Gestionar nombres".into()
    }
    fn ancho(&self) -> f32 {
        620.
    }
    fn boton(&self) -> Option<&'static str> {
        None
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let opciones: Vec<String> = if self.lista.is_empty() {
            vec![crate::idioma::tr("(no hay nombres)").to_string()]
        } else {
            self.lista.iter().map(|(n, h, r)| format!("{n}   ·   {}   ·   {r}", self.ambito(*h))).collect()
        };
        let mut ambitos = vec![crate::idioma::tr("Libro").to_string()];
        ambitos.extend(self.hojas.iter().cloned());
        let rot = |s: &str| vec![Control::Rotulo(s.into())];
        vec![
            vec![Control::Lista { id: LISTA, ancho: 580., filas: 7, opciones, elegida: self.elegida.min(self.lista.len()) }],
            vec![
                Control::Columna(110., vec![rot("Nombre"), rot("Se refiere a"), rot("Ámbito")]),
                Control::Columna(
                    470.,
                    vec![
                        vec![Control::Campo { id: NOMBRE, ancho: 300. }],
                        vec![Control::Campo { id: REF, ancho: 460. }],
                        vec![Control::Desplegable { id: AMBITO, ancho: 220., opciones: ambitos, elegida: self.ambito }],
                    ],
                ),
            ],
            vec![Control::Boton { id: ANADIR, texto: "Añadir".into() }, Control::Boton { id: CAMBIAR, texto: "Cambiar".into() }, Control::Boton { id: QUITAR, texto: "Eliminar".into() }],
        ]
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(LISTA, i) if (i as usize) < self.lista.len() => {
                self.elegida = i as usize;
                let (n, h, r) = self.lista[i as usize].clone();
                d.poner(NOMBRE, &n);
                d.poner(REF, &r);
                self.ambito = h.map_or(0, |h| h + 1);
            }
            Act::Elegir(AMBITO, i) => self.ambito = (i as usize).min(self.hojas.len()),
            Act::Boton(b @ (ANADIR | CAMBIAR | QUITAR)) => {
                d.nota = self.hacer(app, d, b).err();
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, _: &mut App, _: &mut Dialogo) -> Result<(), String> {
        Ok(())
    }
}
