//! Protect and unprotect a sheet or the workbook structure, with an optional password.
use super::*;
use ::hoja::proteccion::{Permiso, Permisos};

/// The options of the dialog, as LibreOffice and Excel name them.
const OPCIONES: [(Permiso, &str); 12] = [
    (Permiso::SeleccionBloqueadas, "Seleccionar celdas protegidas"),
    (Permiso::SeleccionLibres, "Seleccionar celdas sin proteger"),
    (Permiso::FormatoCeldas, "Dar formato a las celdas"),
    (Permiso::FormatoColumnas, "Cambiar el ancho de las columnas"),
    (Permiso::FormatoFilas, "Cambiar el alto de las filas"),
    (Permiso::InsertarColumnas, "Insertar columnas"),
    (Permiso::InsertarFilas, "Insertar filas"),
    (Permiso::InsertarEnlaces, "Insertar hipervínculos"),
    (Permiso::BorrarColumnas, "Eliminar columnas"),
    (Permiso::BorrarFilas, "Eliminar filas"),
    (Permiso::Ordenar, "Ordenar"),
    (Permiso::Filtro, "Usar el filtro automático"),
];
const CLAVE: u8 = 1;
const OTRA: u8 = 2;

struct Proteger {
    /// The sheet, or `None` for the workbook structure.
    hoja: Option<usize>,
    nombre: String,
    permisos: Permisos,
}
impl Contenido for Proteger {
    fn titulo(&self) -> String {
        match self.hoja {
            Some(_) => trf!("Proteger la hoja «{}»", self.nombre),
            None => "Proteger la estructura del libro".into(),
        }
    }
    fn ancho(&self) -> f32 {
        520.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let rot = |s: &str| vec![Control::Rotulo(s.into())];
        let mut f = vec![
            vec![
                Control::Columna(170., vec![rot("Contraseña"), rot("Repetir contraseña")]),
                Control::Columna(250., vec![vec![Control::Clave { id: CLAVE, ancho: 250. }], vec![Control::Clave { id: OTRA, ancho: 250. }]]),
            ],
            vec![Control::Tenue("Sin contraseña, cualquiera puede quitar la protección.".into())],
        ];
        match self.hoja {
            Some(_) => {
                f.push(vec![Control::Tenue("Todos los usuarios de esta hoja pueden:".into())]);
                let columna = |k: usize| OPCIONES.iter().enumerate().skip(k).step_by(2).map(|(j, (p, t))| vec![Control::Casilla { id: 10 + j as u8, texto: (*t).into(), si: self.permisos.permite(*p) }]).collect();
                f.push(vec![Control::Columna(240., columna(0)), Control::Columna(240., columna(1))]);
            }
            None => f.push(vec![Control::Tenue("No se podrán añadir, eliminar, mover, ocultar ni renombrar hojas.".into())]),
        }
        f
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        if let Act::Marcar(k @ 10..=21) = a {
            let p = OPCIONES[(k - 10) as usize].0;
            self.permisos.poner(p, !self.permisos.permite(p));
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let clave = d.texto(CLAVE).to_string();
        if clave != d.texto(OTRA) {
            d.poner(OTRA, "");
            d.foco = OTRA;
            return Err("Las contraseñas no coinciden".into());
        }
        let p = self.permisos;
        let r = match self.hoja {
            Some(i) => app.editar(|e, v| e.proteger_hoja(&mut v.libro, i, &clave, p)),
            None => app.editar(|e, v| e.proteger_libro(&mut v.libro, &clave)),
        };
        r.ok_or_else(|| condicional::nota(app))?;
        app.anotar(match self.hoja {
            Some(_) => "Hoja protegida: las celdas bloqueadas no se pueden cambiar",
            None => "Estructura del libro protegida",
        });
        Ok(())
    }
}

struct Desproteger {
    hoja: Option<usize>,
}
impl Contenido for Desproteger {
    fn titulo(&self) -> String {
        if self.hoja.is_some() { "Desproteger la hoja".into() } else { "Desproteger la estructura del libro".into() }
    }
    fn ancho(&self) -> f32 {
        400.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        vec![vec![Control::Rotulo(crate::idioma::tr("Contraseña").to_string()), Control::Clave { id: CLAVE, ancho: 260. }]]
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let clave = d.texto(CLAVE).to_string();
        let r = match self.hoja {
            Some(i) => app.editar(|e, v| e.desproteger_hoja(&mut v.libro, i, &clave)),
            None => app.editar(|e, v| e.desproteger_libro(&mut v.libro, &clave)),
        };
        if r.is_none() {
            d.poner(CLAVE, "");
            return Err(condicional::nota(app));
        }
        app.anotar(if self.hoja.is_some() { "Hoja desprotegida" } else { "Estructura del libro desprotegida" });
        Ok(())
    }
}

impl App {
    /// Menu entry that protects or unprotects sheet `i` (`None`: the workbook structure).
    pub(in super::super) fn opcion_proteger(&mut self, i: Option<usize>) -> Option<barra::Opcion> {
        let v = self.vista_hoja()?;
        let abre = |a: Abre| Accion::Dialogo(Act::Abrir(a));
        let k = i.map(|i| i.min(u16::MAX as usize) as u16);
        let protegida = match i {
            Some(i) => v.libro.hojas.get(i)?.protegida,
            None => v.libro.estructura,
        };
        Some(match (i, protegida) {
            (Some(_), false) => op("Proteger hoja…", "", abre(Abre::Proteger(k))),
            (Some(_), true) => op("Desproteger hoja…", "", abre(Abre::Desproteger(k))),
            (None, false) => op("Proteger la estructura del libro…", "", abre(Abre::Proteger(None))),
            (None, true) => op("Desproteger la estructura del libro…", "", abre(Abre::Desproteger(None))),
        })
    }
    /// Opens the dialog; unprotecting without a password needs none.
    pub(in super::super) fn abrir_proteger(&mut self, i: Option<u16>, proteger: bool) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let i = i.map(usize::from);
        let Some(v) = self.vista_hoja() else { return };
        let (nombre, clave) = match i {
            Some(i) => match v.libro.hojas.get(i) {
                Some(h) => (h.nombre.clone(), h.claves.hay()),
                None => return,
            },
            None => (String::new(), v.libro.claves_libro.hay()),
        };
        if proteger {
            let d = Proteger { hoja: i, nombre, permisos: Permisos::default() };
            return self.abrir_dialogo(Box::new(d), vec![(CLAVE, String::new()), (OTRA, String::new())], CLAVE);
        }
        if clave {
            return self.abrir_dialogo(Box::new(Desproteger { hoja: i }), vec![(CLAVE, String::new())], CLAVE);
        }
        let r = match i {
            Some(i) => self.editar(|e, v| e.desproteger_hoja(&mut v.libro, i, "")),
            None => self.editar(|e, v| e.desproteger_libro(&mut v.libro, "")),
        };
        if r.is_some() {
            self.anotar(if i.is_some() { "Hoja desprotegida" } else { "Estructura del libro desprotegida" });
        }
    }
}

impl App {
    /// Named commands of RustyCalc's sheet tools, for `--captura --guion 'o:…'`.
    pub fn orden_calc(&mut self, s: &str) -> Option<Orden2> {
        let a = match s.trim() {
            "proteger-hoja" => Abre::Proteger(self.vista_hoja().map(|v| v.idx as u16)),
            "desproteger-hoja" => Abre::Desproteger(self.vista_hoja().map(|v| v.idx as u16)),
            "proteger-libro" => Abre::Proteger(None),
            "nombres" => Abre::Nombres,
            "filtro-estandar" => Abre::Estandar(u16::MAX),
            "impresion-hoja" => Abre::ImpresionHoja,
            _ => return self.calc_order(s),
        };
        self.tocar_dialogo(Act::Abrir(a));
        None
    }
}
