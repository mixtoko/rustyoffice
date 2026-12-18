//! Format bar, menus, questions and text fields.
use super::*;
use dibujo::{Cara, Patron};

pub(super) const ALTO_FORMATO: f32 = 34.;
const FILA: f32 = 26.;

#[derive(Clone, Debug, Default)]
pub(super) struct Opcion {
    pub texto: String,
    pub atajo: &'static str,
    /// Without a command it is a separator line.
    pub orden: Option<Accion>,
}
#[derive(Clone, Debug)]
pub(super) enum Lista {
    Opciones(Vec<Opcion>),
    /// Font or fill colours.
    Paleta(bool),
    /// Size of a new table.
    Rejilla,
}
#[derive(Clone, Debug)]
pub(super) struct Menu {
    pub x: f32,
    pub y: f32,
    pub que: Lista,
    /// Option highlighted with the keyboard.
    pub cual: Option<usize>,
}
pub(super) fn op(texto: impl Into<String>, atajo: &'static str, orden: Accion) -> Opcion {
    Opcion { texto: texto.into(), atajo, orden: Some(orden) }
}
pub(super) fn raya() -> Opcion {
    Opcion::default()
}
/// Menus and boxes whose text comes from the document (style and font names): not translated.
pub(super) fn de_documento(a: Option<Accion>) -> bool {
    matches!(a, Some(Accion::Estilo(_) | Accion::Fuente(_) | Accion::MenuEstilos | Accion::MenuFuentes))
}
/// N, K, S on the bold, italic and underline buttons are B, I, U in English.
pub(super) fn letra_de_formato(s: &'static str, a: Accion) -> &'static str {
    if !crate::idioma::ingles() {
        return s;
    }
    match a {
        Accion::Negrita => "B",
        Accion::Cursiva => "I",
        Accion::Subrayado => "U",
        _ => s,
    }
}

const COLORES: [u32; 40] = [
    0x000000, 0x404040, 0x7F7F7F, 0xA6A6A6, 0xD9D9D9, 0xF2F2F2, 0xFFFFFF, 0x1F3864, 0x833C0B, 0x385623, //
    0xC00000, 0xFF0000, 0xFFC000, 0xFFFF00, 0x92D050, 0x00B050, 0x00B0F0, 0x0070C0, 0x002060, 0x7030A0, //
    0xF4B6B6, 0xFAD7AC, 0xFFF2CC, 0xFFFFCC, 0xE2EFDA, 0xC6E0B4, 0xDDEBF7, 0xBDD7EE, 0xD9E1F2, 0xE4DFEC, //
    0xE06666, 0xF6B26B, 0xFFD966, 0xFFF176, 0xA9D08E, 0x63BE7B, 0x9BC2E6, 0x5B9BD5, 0x8EA9DB, 0xB4A7D6,
];

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Icono {
    Deshacer,
    Rehacer,
    Izquierda,
    Centro,
    Derecha,
    Justificar,
    Ajustar,
    Combinar,
    Bordes,
    Relleno(Option<u32>),
    Letra(Option<u32>),
    Vinetas,
    Numeros,
    Sangria(bool),
    Interlinea,
    Grafico,
}
fn linea(o: &mut Vec<Orden>, a: (f32, f32), b: (f32, f32), g: f32, color: u32) {
    o.push(Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor: g, color, patron: Patron::Continuo });
}

impl App {
    /// Icon centred on (x, y), about 16 pixels across.
    pub(super) fn icono(&mut self, o: &mut Vec<Orden>, i: Icono, x: f32, y: f32, color: u32, t: &Tema) {
        let mut filas = |v: [(f32, f32); 4]| v.iter().enumerate().for_each(|(k, (a, b))| linea(o, (x + a, y - 6. + k as f32 * 4.), (x + b, y - 6. + k as f32 * 4.), 1.4, color));
        match i {
            Icono::Izquierda => filas([(-7., 7.), (-7., 2.), (-7., 7.), (-7., 0.)]),
            Icono::Centro => filas([(-7., 7.), (-4., 4.), (-7., 7.), (-3., 3.)]),
            Icono::Derecha => filas([(-7., 7.), (-2., 7.), (-7., 7.), (0., 7.)]),
            Icono::Justificar => filas([(-7., 7.); 4]),
            Icono::Grafico => {
                linea(o, (x - 7., y + 6.5), (x + 7., y + 6.5), 1.4, color);
                for (a, al, c) in [(-5.5, 6., color), (-1.5, 11., t.acento), (2.5, 8., color)] {
                    o.push(Orden::Rect { x: x + a, y: y + 5. - al, w: 3., h: al, color: c });
                }
            }
            Icono::Vinetas => {
                filas([(-2., 7.), (-2., -2.), (-2., 7.), (-2., 7.)]);
                o.truncate(o.len() - 4);
                for k in [-5., 0., 5.] {
                    linea(o, (x - 2., y + k), (x + 7., y + k), 1.4, color);
                    o.push(Orden::Rect { x: x - 7., y: y + k - 1.2, w: 2.6, h: 2.6, color });
                }
            }
            Icono::Numeros => {
                for (n, k) in [("1", -5.), ("2", 0.), ("3", 5.)] {
                    linea(o, (x - 1., y + k), (x + 7., y + k), 1.4, color);
                    self.rotulo(o, n, x - 5., y + k, 8., color, true);
                }
            }
            Icono::Sangria(mas) => {
                linea(o, (x - 7., y - 6.), (x + 7., y - 6.), 1.4, color);
                linea(o, (x, y - 2.), (x + 7., y - 2.), 1.4, color);
                linea(o, (x, y + 2.), (x + 7., y + 2.), 1.4, color);
                linea(o, (x - 7., y + 6.), (x + 7., y + 6.), 1.4, color);
                let (a, b) = if mas { (-7., -3.) } else { (-3., -7.) };
                o.push(Orden::Poligono { puntos: vec![(x + a, y - 3.), (x + b, y), (x + a, y + 3.)], color });
            }
            Icono::Interlinea => {
                for k in [-5., 0., 5.] {
                    linea(o, (x - 1., y + k), (x + 7., y + k), 1.4, color);
                }
                linea(o, (x - 5., y - 4.), (x - 5., y + 4.), 1.2, color);
                for s in [-1., 1.] {
                    o.push(Orden::Poligono { puntos: vec![(x - 7.5, y + s * 3.), (x - 2.5, y + s * 3.), (x - 5., y + s * 7.)], color });
                }
            }
            Icono::Deshacer | Icono::Rehacer => {
                let s = if i == Icono::Deshacer { 1. } else { -1. };
                let p = [(-6., -2.), (2., -2.), (5.5, 0.), (6.5, 3.), (5., 6.), (1., 6.5)];
                for w in p.windows(2) {
                    linea(o, (x + s * w[0].0, y + w[0].1), (x + s * w[1].0, y + w[1].1), 1.5, color);
                }
                linea(o, (x - s * 6., y - 2.), (x - s * 2., y - 6.), 1.5, color);
                linea(o, (x - s * 6., y - 2.), (x - s * 2., y + 2.), 1.5, color);
            }
            Icono::Ajustar => {
                linea(o, (x - 7., y - 5.), (x + 7., y - 5.), 1.4, color);
                linea(o, (x - 7., y), (x + 5., y), 1.4, color);
                linea(o, (x + 5., y), (x + 6.5, y + 2.5), 1.4, color);
                linea(o, (x + 6.5, y + 2.5), (x + 5., y + 5.), 1.4, color);
                linea(o, (x + 5., y + 5.), (x, y + 5.), 1.4, color);
                linea(o, (x, y + 5.), (x + 2.5, y + 2.7), 1.4, color);
                linea(o, (x, y + 5.), (x + 2.5, y + 7.3), 1.4, color);
                linea(o, (x - 7., y + 5.), (x - 4., y + 5.), 1.4, color);
            }
            Icono::Combinar => {
                o.extend(dibujo::marco(x - 8., y - 6., 16., 12., 1.2, color));
                linea(o, (x - 5., y), (x + 5., y), 1.3, color);
                for s in [-1., 1.] {
                    linea(o, (x + s * 1.5, y), (x + s * 4., y - 2.5), 1.3, color);
                    linea(o, (x + s * 1.5, y), (x + s * 4., y + 2.5), 1.3, color);
                }
            }
            Icono::Bordes => {
                o.extend(dibujo::marco(x - 7., y - 7., 14., 14., 1.4, color));
                linea(o, (x, y - 6.), (x, y + 6.), 1., t.tenue);
                linea(o, (x - 6., y), (x + 6., y), 1., t.tenue);
            }
            Icono::Relleno(c) => {
                o.push(Orden::Poligono { puntos: vec![(x - 6., y - 1.), (x, y - 7.), (x + 6., y - 1.), (x, y + 4.)], color });
                o.push(Orden::Poligono { puntos: vec![(x + 6.5, y - 1.), (x + 8.5, y + 3.), (x + 5., y + 3.)], color });
                o.push(Orden::Rect { x: x - 8., y: y + 5., w: 16., h: 3.5, color: c.unwrap_or(t.linea) });
            }
            Icono::Letra(c) => {
                self.rotulo(o, "A", x, y - 2.5, 15., color, true);
                o.push(Orden::Rect { x: x - 8., y: y + 5., w: 16., h: 3.5, color: c.unwrap_or(color) });
                o.extend(c.map(|_| dibujo::marco(x - 8., y + 5., 16., 3.5, 0.5, t.linea)).into_iter().flatten());
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn casilla(&mut self, o: &mut Vec<Orden>, x: f32, w: f32, activo: bool, a: Accion, t: &Tema) -> Caja {
        let c = [x, ALTO_PEST + ALTO_BARRA + 4., w, ALTO_FORMATO - 8.];
        let encima = dentro(c, self.raton.0, self.raton.1);
        if activo || encima {
            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if activo { t.cabecera_activa } else { t.encima } });
        }
        if encima {
            self.ayuda = Some((ayuda(a), x, c[1] + c[3]));
        }
        self.zonas.push((c, a));
        c
    }
    pub(super) fn formato(&mut self, o: &mut Vec<Orden>, aw: f32, t: &Tema) {
        let y = ALTO_PEST + ALTO_BARRA;
        o.push(Orden::Rect { x: 0., y, w: aw, h: ALTO_FORMATO, color: t.barra });
        o.push(Orden::Rect { x: 0., y: y + ALTO_FORMATO - 1. / self.e, w: aw, h: 1. / self.e, color: t.linea });
        let Some(e) = self.aspecto() else { return };
        let m = y + ALTO_FORMATO / 2.;
        let mut x = 6.;
        enum B {
            I(Icono, bool, Accion),
            T(&'static str, bool, Accion),
            /// Text with its fixed width and an arrow.
            L(String, f32, Accion),
            Raya,
        }
        use B::*;
        let mut v = vec![I(Icono::Deshacer, false, Accion::Deshacer), I(Icono::Rehacer, false, Accion::Rehacer), Raya];
        if let Some(n) = &e.parrafo {
            v.push(L(n.clone(), 120., Accion::MenuEstilos));
        } else if let Some(n) = self.cell_style_label().filter(|_| aw >= 1120.) {
            v.push(L(n, 122., Accion::MenuEstilos));
        }
        v.push(L(e.fuente.clone(), 120., Accion::MenuFuentes));
        v.extend([
            T("−", false, Accion::Tam(-1)),
            L(if e.tam > 0. { format!("{}", (e.tam * 10.).round() / 10.).replace('.', ",") } else { String::new() }, 44., Accion::MenuTam),
            T("+", false, Accion::Tam(1)),
            Raya,
            T("N", e.negrita, Accion::Negrita),
            T("K", e.cursiva, Accion::Cursiva),
            T("S", e.subrayado, Accion::Subrayado),
            I(Icono::Letra(e.color), false, Accion::MenuColor(false)),
            I(Icono::Relleno(e.relleno), false, Accion::MenuColor(true)),
        ]);
        if e.parrafo.is_none() {
            v.push(I(Icono::Bordes, false, Accion::MenuBordes));
        }
        v.extend([Raya, I(Icono::Izquierda, e.alin == 0, Accion::AlinH(0)), I(Icono::Centro, e.alin == 1, Accion::AlinH(1)), I(Icono::Derecha, e.alin == 2, Accion::AlinH(2))]);
        if e.parrafo.is_some() {
            v.extend([I(Icono::Justificar, e.alin == 3, Accion::AlinH(3)), Raya, I(Icono::Vinetas, e.lista == 1, Accion::ListaTexto(false)), I(Icono::Numeros, e.lista == 2, Accion::ListaTexto(true)), I(Icono::Sangria(false), false, Accion::Sangria(-1)), I(Icono::Sangria(true), false, Accion::Sangria(1)), I(Icono::Interlinea, false, Accion::MenuInterlinea), Raya, L("Insertar".into(), 78., Accion::MenuInsertar), L("Revisar".into(), 78., Accion::Folio(super::folio::Mas::MenuRevisar))]);
        } else {
            v.extend([
                I(Icono::Ajustar, e.ajustar, Accion::AjustarTexto),
                I(Icono::Combinar, e.combinada, Accion::Combinar),
                Raya,
                L(e.formato.clone(), 104., Accion::MenuFormato),
                T(::ooxml::regional::actual().moneda, false, Accion::Formato(3)),
                T("%", false, Accion::Formato(5)),
                T(",0−", false, Accion::Decimales(-1)),
                T(",0+", false, Accion::Decimales(1)),
                Raya,
                T("Σ", false, Accion::Suma),
                T("A↓Z", false, Accion::Ordenar(false)),
                T("Z↓A", false, Accion::Ordenar(true)),
                I(Icono::Grafico, false, Accion::MenuGrafico),
            ]);
        }
        for b in v {
            if x > aw - 30. {
                break;
            }
            match b {
                Raya => {
                    o.push(Orden::Rect { x: x + 3., y: y + 8., w: 1. / self.e, h: ALTO_FORMATO - 16., color: t.linea });
                    x += 7.;
                }
                I(i, activo, a) => {
                    let c = self.casilla(o, x, 28., activo, a, t);
                    let gris = matches!(a, Accion::Deshacer) && !e.puede.0 || matches!(a, Accion::Rehacer) && !e.puede.1;
                    self.icono(o, i, c[0] + 14., m, if gris { t.linea } else { t.texto }, t);
                    x += 29.;
                }
                T(s, activo, a) => {
                    let s = letra_de_formato(s, a);
                    let w = (self.ancho(s, TAM, false) + 14.).max(26.);
                    let c = self.casilla(o, x, w, activo, a, t);
                    match a {
                        Accion::Negrita | Accion::Cursiva => {
                            let cara = self.fuentes.buscar("Carlito", a == Accion::Negrita, a == Accion::Cursiva);
                            let forma = self.fuentes.formar(&cara, s);
                            o.push(Orden::Texto { x: c[0] + (w - forma.ancho * 15.) / 2., y: m + 5., tam: 15., color: t.texto, forma, giro: 0. });
                        }
                        _ => {
                            self.rotulo(o, s, c[0] + w / 2., m, 15., t.texto, true);
                            if a == Accion::Subrayado {
                                linea(o, (c[0] + w / 2. - 5., m + 8.), (c[0] + w / 2. + 5., m + 8.), 1.3, t.texto);
                            }
                        }
                    }
                    x += w + 1.;
                }
                L(s, w, a) => {
                    let c = self.casilla(o, x, w, false, a, t);
                    o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1. / self.e, t.linea));
                    if de_documento(Some(a)) {
                        self.recortado_crudo(o, &s, x + 6., m, w - 20., TAM, t.texto);
                    } else {
                        self.recortado(o, &s, x + 6., m, w - 20., TAM, t.texto);
                    }
                    let fx = x + w - 9.;
                    linea(o, (fx - 3., m - 1.5), (fx, m + 1.5), 1.3, t.tenue);
                    linea(o, (fx, m + 1.5), (fx + 3., m - 1.5), 1.3, t.tenue);
                    x += w + 2.;
                }
            }
        }
        if let Some(a) = self.ayuda.as_mut().filter(|a| a.0 == "Estilo del párrafo" && e.parrafo.is_none()) {
            a.0 = "Estilo de la celda";
        }
    }
    /// What the button under the mouse does.
    pub(super) fn pintar_ayuda(&mut self, o: &mut Vec<Orden>, aw: f32, t: &Tema) {
        let Some((s, x, y)) = self.ayuda.take().filter(|a| !a.0.is_empty() && self.menu.is_none()) else { return };
        let w = self.ancho(s, 13., false) + 14.;
        let x = x.min(aw - w - 4.).max(2.);
        o.push(Orden::Rect { x, y: y + 8., w, h: 22., color: t.texto });
        self.rotulo(o, s, x + 7., y + 19., 13., t.barra, false);
    }

    // ---------- Menus ----------

    pub(super) fn abrir_menu(&mut self, x: f32, y: f32, v: Vec<Opcion>) {
        self.menu = Some(Menu { x, y, que: Lista::Opciones(v), cual: None });
        // Whatever drops down from it opens in the same place.
        self.pos_menu = (x, y);
    }
    /// Opens a button's menu, just below it.
    pub(super) fn desplegar(&mut self, a: Accion) {
        // These come out of another menu, in the same place.
        let sigue = matches!(a, Accion::MenuTabla | Accion::MenuPagina | Accion::MenuGrafico);
        let Some(c) = self.zonas.iter().find(|z| z.1 == a).map(|z| z.0).or(sigue.then_some([0.; 4])) else { return };
        let (x, y) = if sigue { self.pos_menu } else { (c[0], c[1] + c[3] + 1.) };
        self.pos_menu = (x, y);
        let hay = matches!(self.vista(), Some(Vista::Hoja(_) | Vista::Word(_)));
        let v = match a {
            Accion::MenuArchivo => {
                let mut v = self.opciones_nuevo();
                v.insert(1, op("Nuevo desde plantilla…", "", Accion::Comun(super::comun::Op::Plantillas)));
                if self.es_dibujo_actual() {
                    v.extend(super::proyector::archivo_dibujo());
                } else if self.es_presentacion() {
                    v.extend([raya(), op("Guardar", "Ctrl+S", Accion::Guardar), op("Guardar como…", "Ctrl+Mayús+S", Accion::GuardarComo), op("Presentar", "F5", Accion::Presentar), op("Exportar a PDF…", "", Accion::ExportarPdf), op("Exportar diapositiva como PNG…", "", Accion::Proyector(super::proyector::Op::ExportarPng)), op("Exportar todas como PNG…", "", Accion::Proyector(super::proyector::Op::Patron(super::proyector::OpP::PngTodas))), op("Exportar diapositiva como SVG…", "", Accion::Proyector(super::proyector::Op::Dibujo(super::proyector::OpD::Exportar(true)))), op("Imprimir…", "Ctrl+P", Accion::Imprimir)]);
                } else if hay {
                    v.extend([raya(), op("Guardar", "Ctrl+S", Accion::Guardar), op("Guardar como…", "Ctrl+Mayús+S", Accion::GuardarComo)]);
                }
                if matches!(self.vista(), Some(Vista::Hoja(_) | Vista::Word(_))) {
                    v.push(op("Guardar como plantilla…", "", Accion::Comun(super::comun::Op::GuardarPlantilla)));
                }
                if matches!(self.vista(), Some(Vista::Hoja(_) | Vista::Word(_))) {
                    v.extend([op("Configurar página…", "", Accion::MenuPagina), op("Encabezado…", "", Accion::AbrirZona(false)), op("Pie y número de página…", "", Accion::AbrirZona(true)), op("Exportar a PDF…", "", Accion::ExportarPdf), op("Imprimir…", "Ctrl+P", Accion::Imprimir)]);
                }
                v.extend(self.archivo_herr());
                if !self.pestanas.is_empty() {
                    v.extend([raya(), op("Ver con LibreOffice", "", Accion::Libreoffice), op("Cerrar", "Ctrl+W", Accion::CerrarActual)]);
                }
                v
            }
            Accion::MenuFuentes => super::hoja::FUENTES.iter().enumerate().map(|(i, f)| op(*f, "", Accion::Fuente(i as u8))).collect(),
            Accion::MenuTam => super::hoja::TAMANOS.iter().enumerate().map(|(i, f)| op(f.to_string(), "", Accion::PonerTam(i as u8))).collect(),
            Accion::MenuFormato => (0..super::hoja::FORMATOS.len()).map(|i| op(super::hoja::rotulo_formato(i), "", Accion::Formato(i as u8))).collect(),
            Accion::MenuBordes => ["Todos los bordes", "Borde exterior", "Borde inferior", "Borde superior", "Sin bordes"].iter().enumerate().map(|(i, s)| op(*s, "", Accion::Bordes(i as u8))).collect(),
            Accion::MenuGrafico => ::hoja::objetos::GRAFICOS.iter().enumerate().map(|(i, s)| op(*s, "", Accion::Grafico(i as u8))).collect(),
            Accion::MenuEstilos => match self.vista() {
                Some(Vista::Word(v)) => v.estilos().into_iter().enumerate().map(|(i, s)| op(s, "", Accion::Estilo(i as u8))).collect(),
                Some(Vista::Hoja(_)) => self.cell_style_menu(),
                _ => return,
            },
            Accion::MenuInterlinea => super::word::INTERLINEAS.iter().enumerate().map(|(i, f)| op(format!("{f}").replace('.', ","), "", Accion::Interlinea(i as u8))).collect(),
            Accion::MenuInsertar => {
                let mut v = vec![op("Tabla…", "", Accion::MenuTabla), op("Imagen…", "", Accion::Imagen), op("Ecuación…", "", Accion::Ecuacion), op("Salto de página", "Ctrl+Intro", Accion::SaltoPagina)];
                v.extend(self.insertar_folio());
                if matches!(self.vista(), Some(Vista::Word(_))) {
                    v.extend(self.opciones_insertar_maq());
                }
                if matches!(self.vista(), Some(Vista::Word(v)) if v.en_tabla()) {
                    v.extend(super::word::opciones_tabla());
                }
                v
            }
            Accion::MenuPagina => self.opciones_pagina(),
            Accion::MenuTabla => {
                self.menu = Some(Menu { x, y, que: Lista::Rejilla, cual: None });
                return;
            }
            Accion::MenuColor(relleno) => {
                self.menu = Some(Menu { x, y, que: Lista::Paleta(relleno), cual: None });
                return;
            }
            _ => return,
        };
        self.abrir_menu(x, y, v);
    }
    fn opciones_pagina(&mut self) -> Vec<Opcion> {
        use ooxml::papel::{self, Pagina, MARGENES, PAPELES};
        if matches!(self.vista(), Some(Vista::Word(_))) {
            if let Err(e) = self.preparar_word() {
                self.anotar(e);
                return vec![];
            }
        }
        let (w, h, m, excel) = match self.vista() {
            Some(Vista::Hoja(v)) => {
                let Some(h) = v.hoja() else { return vec![] };
                let (p, m) = (h.impresion.papel, h.impresion.margen);
                (p.0, p.1, [m[2], m[1], m[3], m[0]], Some((h.impresion.ajustar, h.impresion.escala, h.impresion.cuadricula)))
            }
            Some(Vista::Word(v)) => {
                let Some(s) = v.seccion() else { return vec![] };
                (s.ancho, s.alto, s.margen, None)
            }
            _ => return vec![],
        };
        let o = |si: bool, t: &str, p: Pagina| op(format!("{}{}", if si { "✓ " } else { "     " }, crate::idioma::tr(t)), "", Accion::Pagina(p));
        let mut v = vec![o(w <= h, crate::idioma::trc("papel", "Vertical"), Pagina::Girada(false)), o(w > h, crate::idioma::trc("papel", "Horizontal"), Pagina::Girada(true)), raya()];
        v.extend(PAPELES.iter().enumerate().map(|(i, p)| o(papel::papel(w, h) == Some(i as u8), p.0, Pagina::Papel(i as u8))));
        v.push(raya());
        v.extend(MARGENES.iter().enumerate().map(|(i, p)| o(papel::margenes(m) == Some(i as u8), p.0, Pagina::Margenes(i as u8))));
        v.extend(self.opciones_pagina_maq());
        if let Some((a, e, c)) = excel {
            v.push(raya());
            for (t, x) in [("Tamaño real", None), ("Ajustar las columnas a una página", Some((1, 0))), ("Ajustar la hoja a una página", Some((1, 1)))] {
                v.push(o(a == x && (x.is_some() || e == 1.), t, Pagina::Ajustar(x)));
            }
            v.extend([raya(), o(c, "Imprimir las líneas de la cuadrícula", Pagina::Cuadricula(!c))]);
        }
        v
    }
    pub(super) fn pintar_menu(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(m) = self.menu.clone() else { return };
        // Clicking outside closes it.
        self.zonas.push(([0., 0., aw, ah], Accion::CerrarMenu));
        let marco = |o: &mut Vec<Orden>, c: Caja| {
            o.push(Orden::Velo { x: c[0] + 2., y: c[1] + 3., w: c[2], h: c[3], color: 0, alfa: 0.18 });
            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.barra });
            o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., t.linea));
        };
        match m.que {
            Lista::Opciones(v) => {
                let mut w = 120f32;
                for x in &v {
                    let a = if x.atajo.is_empty() { 0. } else { self.ancho(x.atajo, 13., false) + 24. };
                    let tw = if de_documento(x.orden) { self.ancho_crudo(&x.texto, TAM, false) } else { self.ancho(&x.texto, TAM, false) };
                    w = w.max(tw + a + 32.);
                }
                let alto = |x: &Opcion| if x.orden.is_some() { FILA } else { 9. };
                let h: f32 = v.iter().map(alto).sum::<f32>() + 8.;
                // In two columns if it does not fit vertically.
                let cols = (h / (ah - 8.)).ceil().max(1.);
                let por = (v.len() as f32 / cols).ceil() as usize;
                let h = v.chunks(por.max(1)).map(|c| c.iter().map(alto).sum::<f32>()).fold(0., f32::max) + 8.;
                let (x, y) = (m.x.min(aw - w * cols - 4.).max(2.), if m.y + h > ah { (ah - h - 2.).max(2.) } else { m.y });
                marco(o, [x, y, w * cols, h]);
                for (k, grupo) in v.chunks(por.max(1)).enumerate() {
                    let (x, mut yy) = (x + k as f32 * w, y + 4.);
                    for (i, q) in grupo.iter().enumerate() {
                        let Some(a) = q.orden else {
                            o.push(Orden::Rect { x: x + 8., y: yy + 4., w: w - 16., h: 1. / self.e, color: t.linea });
                            yy += 9.;
                            continue;
                        };
                        let c = [x + 3., yy, w - 6., FILA];
                        if dentro(c, self.raton.0, self.raton.1) || m.cual == Some(k * por + i) {
                            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.encima });
                        }
                        // The keyboard's entry, visible as such.
                        if m.cual == Some(k * por + i) {
                            o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1.5, t.acento));
                        }
                        if de_documento(q.orden) {
                            self.rotulo_crudo(o, &q.texto, x + 14., yy + FILA / 2., TAM, t.texto, false);
                        } else {
                            self.rotulo(o, &q.texto, x + 14., yy + FILA / 2., TAM, t.texto, false);
                        }
                        if !q.atajo.is_empty() {
                            let a = self.ancho(q.atajo, 13., false);
                            self.rotulo(o, q.atajo, x + w - a - 12., yy + FILA / 2., 13., t.tenue, false);
                        }
                        self.zonas.push((c, a));
                        yy += FILA;
                    }
                }
            }
            Lista::Rejilla => {
                let c = [m.x.min(aw - 196.).max(2.), m.y, 192., 214.];
                marco(o, c);
                let mut tam = (0, 0);
                for f in 0..8u8 {
                    for k in 0..8u8 {
                        let q = [c[0] + 8. + k as f32 * 22., c[1] + 30. + f as f32 * 22., 22., 22.];
                        if dentro(q, self.raton.0, self.raton.1) {
                            tam = (f + 1, k + 1);
                        }
                        self.zonas.push((q, Accion::Tabla(f + 1, k + 1)));
                    }
                }
                for f in 0..8u8 {
                    for k in 0..8u8 {
                        let (x, y) = (c[0] + 9. + k as f32 * 22., c[1] + 31. + f as f32 * 22.);
                        let si = f < tam.0 && k < tam.1;
                        o.push(Orden::Rect { x, y, w: 19., h: 19., color: if si { t.cabecera_activa } else { t.campo } });
                        o.extend(dibujo::marco(x, y, 19., 19., 1., if si { t.acento } else { t.linea }));
                    }
                }
                let s = if tam.0 > 0 { trf!("{} filas × {} columnas", tam.0, tam.1) } else { "Tamaño de la tabla".into() };
                self.rotulo(o, &s, c[0] + 10., c[1] + 16., TAM, t.texto, false);
            }
            Lista::Paleta(relleno) => {
                let c = [m.x.min(aw - 238.).max(2.), m.y, 234., 4. * 22. + FILA + 18.];
                marco(o, c);
                let s = if relleno { "Sin relleno" } else { "Automático" };
                self.boton(o, s, c[0] + 5., c[1] + 5., FILA, Accion::Color(relleno, None), t);
                for (i, k) in COLORES.iter().enumerate() {
                    let q = [c[0] + 8. + (i % 10) as f32 * 22., c[1] + FILA + 10. + (i / 10) as f32 * 22., 19., 19.];
                    o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: *k });
                    let encima = dentro(q, self.raton.0, self.raton.1);
                    o.extend(dibujo::marco(q[0], q[1], q[2], q[3], if encima { 2. } else { 1. }, if encima { t.acento } else { t.linea }));
                    self.zonas.push((q, Accion::Color(relleno, Some(*k))));
                }
            }
        }
    }
    /// Keys while a menu is open. Returns the chosen command.
    pub(super) fn tecla_menu(&mut self, k: Tecla) -> Option<Accion> {
        let m = self.menu.as_mut()?;
        let Lista::Opciones(v) = &m.que else {
            if k == Tecla::Esc {
                self.menu = None;
            }
            return None;
        };
        let n = v.len() as i32;
        let paso = |i: i32, d: i32| (1..=n).map(|k| (i + d * k).rem_euclid(n)).find(|i| v[*i as usize].orden.is_some()).map(|i| i as usize);
        match k {
            Tecla::Aba => m.cual = paso(m.cual.map_or(-1, |c| c as i32), 1),
            Tecla::Arr => m.cual = paso(m.cual.map_or(n, |c| c as i32), -1),
            Tecla::Intro => {
                let a = m.cual.and_then(|i| v[i].orden);
                self.menu = None;
                return a;
            }
            Tecla::Esc => self.menu = None,
            _ => {}
        }
        None
    }

    // ---------- Questions ----------

    pub(super) fn pintar_pregunta(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(p) = self.pregunta.take() else { return };
        self.zonas.clear();
        o.push(Orden::Velo { x: 0., y: 0., w: aw, h: ah, color: 0, alfa: 0.35 });
        let anchos: Vec<f32> = p.botones.iter().map(|b| self.ancho(b.0, TAM, false) + 32.).collect();
        let w = (self.ancho(&p.texto, 17., false) + 48.).max(self.ancho(&p.detalle, TAM, false) + 48.).max(anchos.iter().sum::<f32>() + 60.).clamp(320f32.min(aw - 10.), (aw - 10.).max(320f32.min(aw)));
        let h = 138.;
        let (x, y) = ((aw - w) / 2., ((ah - h) / 2.).max(2.));
        o.push(Orden::Rect { x, y, w, h, color: t.barra });
        o.extend(dibujo::marco(x, y, w, h, 1., t.linea));
        self.recortado(o, &p.texto, x + 24., y + 32., w - 48., 17., t.texto);
        self.recortado(o, &p.detalle, x + 24., y + 60., w - 48., TAM, t.tenue);
        let mut bx = x + w - 20.;
        for (i, (s, a)) in p.botones.iter().enumerate().rev() {
            bx -= anchos[i];
            let c = [bx, y + h - 46., anchos[i], 30.];
            let encima = dentro(c, self.raton.0, self.raton.1);
            let color = if i == 0 { t.acento } else if encima { t.encima } else { t.campo };
            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color });
            o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., if encima { t.texto } else { t.linea }));
            self.rotulo(o, s, bx + anchos[i] / 2., c[1] + 15., TAM, if i == 0 { 0xFFFFFF } else { t.texto }, true);
            self.zonas.push((c, *a));
            bx -= 8.;
        }
        self.pregunta = Some(p);
    }

    // ---------- Text fields ----------

    /// Draws an editable text with its selection and cursor. Returns how far it scrolled.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pintar_campo(&mut self, o: &mut Vec<Orden>, c: &Campo, caja: Caja, cara: &Arc<Cara>, tam: f32, color: u32, t: &Tema) -> Escrito {
        let [x, y, w, h] = caja;
        let paso = cara.alto() * tam;
        let lineas: Vec<&str> = c.texto.split('\n').collect();
        let una = lineas.len() == 1;
        let formas: Vec<_> = lineas.iter().map(|l| self.fuentes.formar(cara, l)).collect();
        // Line and position of the cursor.
        let sitio = |i: usize| {
            let l = c.texto[..i].matches('\n').count();
            let ini = c.texto[..i].rfind('\n').map_or(0, |k| k + 1);
            (l, formas[l].x_de(i - ini) * tam)
        };
        let (lc, xc) = sitio(c.cur);
        let dx = (xc - w + 4.).max(0.);
        let y0 = if una { y + (h - paso) / 2. } else { y + 1. - ((lc + 1) as f32 * paso - h + 2.).max(0.) };
        o.push(Orden::Recorte { x: x - 1., y, w: w + 2., h });
        let (a, b) = c.rango();
        if a != b {
            let ((la, xa), (lb, xb)) = (sitio(a), sitio(b));
            for (l, f) in formas.iter().enumerate().take(lb + 1).skip(la) {
                let p = if l == la { xa } else { 0. };
                let q = if l == lb { xb } else { f.ancho * tam + tam * 0.3 };
                o.push(Orden::Velo { x: x + p - dx, y: y0 + l as f32 * paso, w: q - p, h: paso, color: t.acento, alfa: 0.3 });
            }
        }
        for (l, f) in formas.iter().enumerate() {
            let base = y0 + l as f32 * paso + (cara.ascenso + cara.entrelinea) * tam;
            if base > y - paso && base < y + h + paso {
                o.push(Orden::Texto { x: x - dx, y: base, tam, color, forma: f.clone(), giro: 0. });
            }
        }
        o.push(Orden::Rect { x: x + xc - dx, y: y0 + lc as f32 * paso, w: 1.3, h: paso, color });
        o.push(Orden::FinRecorte);
        Escrito { caja, dx, y0, paso, tam, cara: cara.clone() }
    }
    /// Position in the text under the mouse.
    pub(super) fn byte_en(&mut self, c: &Campo, e: &Escrito, x: f32, y: f32) -> usize {
        let l = ((y - e.y0) / e.paso).floor().max(0.) as usize;
        let mut ini = 0;
        let n = c.texto.matches('\n').count();
        for (k, s) in c.texto.split('\n').enumerate() {
            if k == l.min(n) {
                let f = self.fuentes.formar(&e.cara, s);
                return ini + f.byte_en((x - e.caja[0] + e.dx) / e.tam).min(s.len());
            }
            ini += s.len() + 1;
        }
        c.texto.len()
    }
}
/// How a field was drawn, to know where a click lands.
#[derive(Clone)]
pub(super) struct Escrito {
    pub caja: Caja,
    pub dx: f32,
    pub y0: f32,
    pub paso: f32,
    pub tam: f32,
    pub cara: Arc<Cara>,
}

/// Format of the selection, for the bar.
#[derive(Clone, Debug, Default)]
pub(crate) struct Aspecto {
    pub fuente: String,
    pub tam: f32,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: bool,
    pub tachado: bool,
    pub color: Option<u32>,
    pub relleno: Option<u32>,
    /// 0 left, 1 centre, 2 right, 3 justified.
    pub alin: u8,
    pub ajustar: bool,
    pub combinada: bool,
    pub formato: String,
    /// Paragraph style, only in Word.
    pub parrafo: Option<String>,
    pub lista: u8,
    pub puede: (bool, bool),
}

fn ayuda(a: Accion) -> &'static str {
    match a {
        Accion::Deshacer => "Deshacer (Ctrl+Z)",
        Accion::Rehacer => "Rehacer (Ctrl+Y)",
        Accion::Negrita => "Negrita (Ctrl+N)",
        Accion::Cursiva => "Cursiva (Ctrl+K)",
        Accion::Subrayado => "Subrayado (Ctrl+U)",
        Accion::MenuColor(false) => "Color de la letra",
        Accion::MenuColor(true) => "Color de fondo",
        Accion::MenuBordes => "Bordes",
        Accion::MenuGrafico => "Insertar gráfico",
        Accion::AlinH(0) => "Alinear a la izquierda",
        Accion::AlinH(1) => "Centrar",
        Accion::AlinH(2) => "Alinear a la derecha",
        Accion::AlinH(_) => "Justificar",
        Accion::AjustarTexto => "Ajustar el texto a la celda",
        Accion::Combinar => "Combinar o separar celdas",
        Accion::MenuFormato => "Formato de número",
        Accion::Formato(3) if ::ooxml::regional::actual().moneda != "€" => "Moneda",
        Accion::Formato(3) => "Euros",
        Accion::Formato(5) => "Porcentaje",
        Accion::Decimales(1) => "Más decimales",
        Accion::Decimales(_) => "Menos decimales",
        Accion::Suma => "Sumar (Alt+=)",
        Accion::Ordenar(false) => "Ordenar de menor a mayor",
        Accion::Ordenar(true) => "Ordenar de mayor a menor",
        Accion::Tam(1) => "Letra más grande",
        Accion::Tam(_) | Accion::MenuTam => "Tamaño de la letra",
        Accion::MenuFuentes => "Tipo de letra",
        Accion::MenuEstilos => "Estilo del párrafo",
        Accion::ListaTexto(false) => "Lista con viñetas",
        Accion::ListaTexto(true) => "Lista numerada",
        Accion::Sangria(-1) => "Menos sangría",
        Accion::Sangria(_) => "Más sangría",
        Accion::MenuInterlinea => "Espacio entre líneas",
        Accion::MenuInsertar => "Insertar tabla, imagen o salto",
        _ => "",
    }
}
