//! Calc's Data menu: pivot tables, outline, subtotals, CSV import and goal seek.
//! Each panel lives in its own module; this one routes what comes from the window.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Acc {
    Menu,
    // Pivot tables.
    Dinamica,
    Actualizar,
    QuitarDinamica,
    Plegar,
    /// Field of the list: select it or grab it.
    DCampo(u16),
    /// Filters, columns, rows or values box.
    DCaja(u8),
    DQuitar(u8, u16),
    DFuncion(u16),
    /// Item of a field: shown or not. Without a number, all of them.
    DElemento(Option<u16>),
    DVolver,
    DOpcion(u8),
    // Outline.
    Agrupar(bool),
    Desagrupar(bool),
    Detalle(bool),
    QuitarEsquema,
    /// Margin buttons: level, and plus or minus of a group.
    Nivel(bool, u8),
    Grupo(bool, u32),
    Subtotales,
    SFuncion,
    SColumna(u16),
    SPor,
    SOpcion(u8),
    // CSV.
    ImportarCsv,
    CsvSep(u8),
    CsvOpcion(u8),
    CsvCodigo,
    CsvTipo(u16),
    CsvSalida,
    // Tools.
    Objetivo,
    Estadisticas,
    /// Text field of a panel.
    Foco(u8),
    Aceptar,
    Cancelar,
}

pub(super) enum Panel {
    Dinamica(super::dinamica::PanelDinamica),
    Subtotales(super::agrupar::PanelSubtotales),
    Csv(Box<super::importar::PanelCsv>),
    Objetivo(super::objetivo::PanelObjetivo),
}
#[derive(Default)]
pub(super) struct Datos {
    pub panel: Option<Panel>,
    /// The next CSV opened goes through the import dialog.
    pub importar: bool,
    /// How sheets are written as CSV.
    pub salida: ::hoja::csv::Salida,
}
impl Datos {
    pub fn abierto(&self) -> bool {
        self.panel.is_some()
    }
}

/// Shared panel sizes.
pub(super) const FILA: f32 = 22.;

impl App {
    pub(super) fn hacer_datos(&mut self, a: Acc) -> Option<Orden2> {
        if self.datos.panel.is_some() && !self.es_del_panel(a) {
            return None;
        }
        match a {
            Acc::Menu => self.menu_datos(),
            Acc::Dinamica => self.abrir_dinamica(),
            Acc::Actualizar => self.actualizar_dinamica(),
            Acc::QuitarDinamica => self.quitar_dinamica(),
            Acc::Plegar => self.plegar_dinamica(),
            Acc::DCampo(_) | Acc::DCaja(_) | Acc::DQuitar(..) | Acc::DFuncion(_) | Acc::DElemento(_) | Acc::DVolver | Acc::DOpcion(_) => self.accion_dinamica(a),
            Acc::Agrupar(f) => self.agrupar(f, true),
            Acc::Desagrupar(f) => self.agrupar(f, false),
            Acc::Detalle(ver) => self.detalle(ver),
            Acc::QuitarEsquema => self.quitar_esquema(),
            Acc::Nivel(f, n) => self.nivel_esquema(f, n),
            Acc::Grupo(f, i) => self.boton_grupo(f, i),
            Acc::Subtotales => self.abrir_subtotales(),
            Acc::SFuncion | Acc::SColumna(_) | Acc::SPor | Acc::SOpcion(_) => self.accion_subtotales(a),
            Acc::ImportarCsv => return self.pedir_csv(),
            Acc::CsvSep(_) | Acc::CsvOpcion(_) | Acc::CsvCodigo | Acc::CsvTipo(_) => self.accion_csv(a),
            Acc::CsvSalida => self.opciones_salida(),
            Acc::Objetivo => self.abrir_objetivo(),
            Acc::Estadisticas => self.estadisticas(),
            Acc::Foco(i) => self.foco_datos(i),
            Acc::Aceptar => self.aceptar_datos(),
            Acc::Cancelar => self.cerrar_datos(),
        }
        None
    }
    fn es_del_panel(&self, a: Acc) -> bool {
        !matches!(a, Acc::Menu | Acc::Dinamica | Acc::Actualizar | Acc::QuitarDinamica | Acc::Plegar | Acc::Agrupar(_) | Acc::Desagrupar(_) | Acc::Detalle(_) | Acc::QuitarEsquema | Acc::Nivel(..) | Acc::Grupo(..) | Acc::Subtotales | Acc::ImportarCsv | Acc::CsvSalida | Acc::Objetivo | Acc::Estadisticas)
    }
    /// Id of the visible tab: a panel belongs to one tab.
    pub(super) fn pestana_actual(&self) -> u64 {
        self.pestanas.get(self.actual).map_or(0, |p| p.id)
    }
    fn menu_datos(&mut self) {
        let Some(c) = self.zonas.iter().find(|z| z.1 == Accion::Datos(Acc::Menu)).map(|z| z.0) else { return };
        let mut v = vec![];
        let en_dinamica = self.dinamica_aqui().is_some();
        v.push(op(if en_dinamica { "Cambiar la tabla dinámica…" } else { "Tabla dinámica…" }, "", Accion::Datos(Acc::Dinamica)));
        if en_dinamica {
            v.extend([op("Actualizar la tabla dinámica", "", Accion::Datos(Acc::Actualizar)), op("Mostrar u ocultar el detalle", "", Accion::Datos(Acc::Plegar)), op("Quitar la tabla dinámica", "", Accion::Datos(Acc::QuitarDinamica))]);
        }
        v.extend([
            raya(),
            op("Agrupar filas", "Alt+Mayús+→", Accion::Datos(Acc::Agrupar(true))),
            op("Agrupar columnas", "", Accion::Datos(Acc::Agrupar(false))),
            op("Desagrupar filas", "Alt+Mayús+←", Accion::Datos(Acc::Desagrupar(true))),
            op("Desagrupar columnas", "", Accion::Datos(Acc::Desagrupar(false))),
            op("Ocultar detalle", "", Accion::Datos(Acc::Detalle(false))),
            op("Mostrar detalle", "", Accion::Datos(Acc::Detalle(true))),
            op("Quitar el esquema", "", Accion::Datos(Acc::QuitarEsquema)),
            op("Subtotales…", "", Accion::Datos(Acc::Subtotales)),
            raya(),
            op("Importar CSV…", "", Accion::Datos(Acc::ImportarCsv)),
            op("Opciones al guardar como CSV…", "", Accion::Datos(Acc::CsvSalida)),
            op("Estadísticas descriptivas", "", Accion::Datos(Acc::Estadisticas)),
            op("Buscar objetivo…", "", Accion::Datos(Acc::Objetivo)),
        ]);
        self.abrir_menu(c[0], c[1] + c[3] + 1., v);
    }
    /// Data entries for the right-click menu.
    pub(super) fn opciones_datos(&mut self) -> Vec<barra::Opcion> {
        if self.dinamica_aqui().is_none() {
            return vec![];
        }
        vec![op("Actualizar la tabla dinámica", "", Accion::Datos(Acc::Actualizar)), op("Cambiar la tabla dinámica…", "", Accion::Datos(Acc::Dinamica)), op("Mostrar u ocultar el detalle", "", Accion::Datos(Acc::Plegar)), raya()]
    }
    /// Menu button in the top bar.
    pub(super) fn boton_datos(&mut self, o: &mut Vec<Orden>, x: f32, y: f32, h: f32, t: &Tema) -> f32 {
        if !matches!(self.vista(), Some(Vista::Hoja(_))) {
            return 0.;
        }
        self.boton(o, "Datos ▾", x, y, h, Accion::Datos(Acc::Menu), t) + 2.
    }
    pub(super) fn cerrar_datos(&mut self) {
        self.datos.panel = None;
    }
    fn aceptar_datos(&mut self) {
        match &self.datos.panel {
            Some(Panel::Dinamica(_)) => self.aceptar_dinamica(),
            Some(Panel::Subtotales(_)) => self.aceptar_subtotales(),
            Some(Panel::Csv(_)) => self.aceptar_csv(),
            Some(Panel::Objetivo(_)) => self.aceptar_objetivo(),
            None => {}
        }
    }
    fn foco_datos(&mut self, i: u8) {
        // Clicking the panel background takes the focus away from the field.
        let si = i != u8::MAX;
        match &mut self.datos.panel {
            Some(Panel::Dinamica(p)) => p.foco = si,
            Some(Panel::Csv(p)) => p.foco = si.then_some(i),
            Some(Panel::Objetivo(p)) => p.foco = i,
            _ => {}
        }
        if let Some(c) = self.campo_datos(i).filter(|_| si) {
            c.todo();
        }
    }
    /// Text field being typed in a panel.
    pub(super) fn campo_datos(&mut self, i: u8) -> Option<&mut Campo> {
        match self.datos.panel.as_mut()? {
            Panel::Dinamica(p) => {
                p.foco = true;
                Some(&mut p.celda)
            }
            Panel::Csv(p) => {
                p.foco = Some(i);
                Some(if i == 0 { &mut p.otro } else { &mut p.fila })
            }
            Panel::Objetivo(p) => {
                p.foco = i;
                p.campos.get_mut(i as usize)
            }
            Panel::Subtotales(_) => None,
        }
    }
    pub(super) fn tecla_datos(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        if m.ctrl && k == Tecla::Letra('v') {
            return Some(Orden2::Pegar);
        }
        match &self.datos.panel {
            Some(Panel::Dinamica(_)) => self.tecla_dinamica(k, m, texto),
            Some(Panel::Subtotales(_)) => self.tecla_subtotales(k),
            Some(Panel::Csv(_)) => self.tecla_csv(k, m, texto),
            Some(Panel::Objetivo(_)) => self.tecla_objetivo(k, m, texto),
            None => {}
        }
        None
    }
    pub(super) fn pegar_datos(&mut self, s: &str) {
        let i = match &self.datos.panel {
            Some(Panel::Dinamica(p)) if p.foco => 0,
            Some(Panel::Csv(p)) => match p.foco {
                Some(i) => i,
                None => return,
            },
            Some(Panel::Objetivo(p)) => p.foco,
            _ => return,
        };
        if let Some(c) = self.campo_datos(i) {
            c.insertar(s);
        }
    }
    pub(super) fn rueda_datos(&mut self, dy: f64) {
        match &mut self.datos.panel {
            Some(Panel::Dinamica(p)) => p.rodar(dy),
            Some(Panel::Csv(p)) => p.rodar(dy),
            Some(Panel::Subtotales(p)) => p.rodar(dy),
            _ => {}
        }
    }
    /// Mouse released after grabbing something in a panel. Tells whether it was handled.
    pub(super) fn soltar_datos(&mut self, x: f32, y: f32) -> bool {
        let destino = self.zona(x, y);
        let Some(Panel::Dinamica(p)) = &mut self.datos.panel else { return false };
        let Some(c) = p.agarrado.take() else { return false };
        let lejos = (x - self.pulsado.0).abs() >= 4. || (y - self.pulsado.1).abs() >= 4.;
        if !lejos {
            return false;
        }
        match destino {
            Some(Accion::Datos(Acc::DCaja(k) | Acc::DQuitar(k, _))) => p.poner(c, k),
            Some(Accion::Datos(Acc::DCampo(_))) => p.def.quitar(c),
            _ => {}
        }
        true
    }
    /// Keyboard shortcuts of the Data menu, with a sheet in view.
    pub(super) fn atajo_datos(&mut self, k: Tecla, m: Mods) -> bool {
        if !(m.alt && m.mayus) || !matches!(self.vista(), Some(Vista::Hoja(_))) || self.editando() {
            return false;
        }
        match k {
            Tecla::Der => self.agrupar(true, true),
            Tecla::Izq => self.agrupar(true, false),
            _ => return false,
        }
        true
    }
    pub(super) fn pintar_datos(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let aqui = self.pestana_actual();
        let suyo = match &self.datos.panel {
            Some(Panel::Dinamica(p)) => p.pestana,
            Some(Panel::Subtotales(p)) => p.pestana,
            Some(Panel::Csv(p)) => p.pestana,
            Some(Panel::Objetivo(p)) => p.pestana,
            None => return,
        };
        if suyo != aqui {
            self.datos.panel = None;
            return;
        }
        match &self.datos.panel {
            Some(Panel::Dinamica(_)) => self.pintar_dinamica(o, aw, ah, t),
            Some(Panel::Subtotales(_)) => self.pintar_subtotales(o, aw, ah, t),
            Some(Panel::Csv(_)) => self.pintar_csv(o, aw, ah, t),
            Some(Panel::Objetivo(_)) => self.pintar_objetivo(o, aw, ah, t),
            None => {}
        }
    }
    /// Frame of a centered panel. Returns its corner.
    pub(super) fn marco_panel(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, w: f32, h: f32, titulo: &str, t: &Tema) -> (f32, f32) {
        let (x, y) = (((aw - w) / 2.).max(2.), ((ah - h) / 3.).max(2.));
        self.zonas.push(([0., 0., aw, ah], Accion::Datos(Acc::Cancelar)));
        o.push(Orden::Velo { x: x + 2., y: y + 3., w, h, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w, h, color: t.barra });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        // Clicking inside, outside the controls, does nothing.
        self.zonas.push(([x, y, w, h], Accion::Datos(Acc::Foco(u8::MAX))));
        self.rotulo(o, titulo, x + 12., y + 18., TAM, t.texto, false);
        (x, y)
    }
    /// Text field of a panel, with its click zone.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn campo_panel(&mut self, o: &mut Vec<Orden>, c: &Campo, caja: Caja, i: u8, foco: bool, t: &Tema) {
        o.push(Orden::Rect { x: caja[0], y: caja[1], w: caja[2], h: caja[3], color: t.campo });
        o.extend(dibujo::marco(caja[0], caja[1], caja[2], caja[3], 1., if foco { t.acento } else { t.linea }));
        let cara = self.fuentes.buscar("Carlito", false, false);
        if foco {
            let e = self.pintar_campo(o, c, [caja[0] + 5., caja[1] + 1., caja[2] - 10., caja[3] - 2.], &cara, TAM, t.texto, t);
            self.escritos.push((Cual::Datos(i), e));
            self.zonas.push((caja, Accion::Campo(Cual::Datos(i))));
        } else {
            self.recortado(o, &c.texto, caja[0] + 5., caja[1] + caja[3] / 2., caja[2] - 10., TAM, t.texto);
            self.zonas.push((caja, Accion::Datos(Acc::Foco(i))));
        }
    }
    /// Checkbox with its label. Returns the width.
    pub(super) fn casilla_panel(&mut self, o: &mut Vec<Orden>, x: f32, y: f32, s: &str, si: bool, a: Accion, t: &Tema) -> f32 {
        self.pintar_marca(o, [x, y + 4., 14., 14.], si, t);
        let w = self.rotulo(o, s, x + 20., y + 11., TAM, t.texto, false);
        self.zonas.push(([x - 2., y, w + 26., FILA], a));
        w + 34.
    }
    /// Radio button. Returns the width.
    pub(super) fn opcion_panel(&mut self, o: &mut Vec<Orden>, x: f32, y: f32, s: &str, si: bool, a: Accion, t: &Tema) -> f32 {
        o.push(Orden::Rect { x, y: y + 4., w: 14., h: 14., color: t.campo });
        o.extend(dibujo::marco(x, y + 4., 14., 14., 1., if si { t.acento } else { t.tenue }));
        if si {
            o.push(Orden::Rect { x: x + 4., y: y + 8., w: 6., h: 6., color: t.acento });
        }
        let w = self.rotulo(o, s, x + 20., y + 11., TAM, t.texto, false);
        self.zonas.push(([x - 2., y, w + 26., FILA], a));
        w + 30.
    }
    /// Selection in the sheet, after closing any cell edit.
    pub(super) fn hoja_y_seleccion(&mut self) -> Option<(usize, ::hoja::Rango, (u32, u32))> {
        if !self.confirmar_celda(0, 0) {
            return None;
        }
        self.activa()
    }
}
