use ooxml::formato::Formato;
use ooxml::tema::{hex, mezclar, tintar, Color, Tema};
use ooxml::xml::Nodo;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum AlinH {
    #[default]
    General,
    Izquierda,
    Centro,
    Derecha,
    Rellenar,
    Justificar,
    CentroSeleccion,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum AlinV {
    Arriba,
    Centro,
    #[default]
    Abajo,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Fuente {
    pub nombre: String,
    /// In points.
    pub tam: f32,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: bool,
    pub tachado: bool,
    pub color: Option<Color>,
    /// 1 superscript, -1 subscript.
    pub posicion: i8,
}
impl Default for Fuente {
    fn default() -> Self {
        Fuente {
            nombre: "Calibri".into(),
            tam: 11.,
            negrita: false,
            cursiva: false,
            subrayado: false,
            tachado: false,
            color: None,
            posicion: 0,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trazo {
    Fino,
    Medio,
    Grueso,
    Doble,
    Puntos,
    Rayas,
}
pub type Lado = Option<(Trazo, Color)>;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Borde {
    pub izq: Lado,
    pub der: Lado,
    pub arr: Lado,
    pub aba: Lado,
    /// Diagonal: down and up.
    pub diag: Lado,
    pub diag_baja: bool,
    pub diag_sube: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Estilo {
    pub fuente: u32,
    pub relleno: Option<Color>,
    pub borde: u32,
    pub formato: u32,
    pub h: AlinH,
    pub v: AlinV,
    pub ajustar: bool,
    pub reducir: bool,
    pub sangria: u32,
    /// Degrees, 255 for stacked text.
    pub giro: i16,
    /// Can be changed even when the sheet is protected.
    pub libre: bool,
    /// With the sheet protected the formula is not shown.
    pub oculta: bool,
    /// Its named style (`xfId`, position in `cellStyleXfs`).
    pub named: u16,
}
#[derive(Clone, Debug, Default)]
pub struct Diferencial {
    pub relleno: Option<Color>,
    pub color: Option<Color>,
    pub negrita: Option<bool>,
    pub cursiva: Option<bool>,
    pub subrayado: bool,
    pub tachado: bool,
    pub borde: Option<Borde>,
}
#[derive(Clone, Debug, Default)]
pub struct Estilos {
    pub tema: Tema,
    pub fuentes: Vec<Fuente>,
    pub bordes: Vec<Borde>,
    formatos: Vec<Formato>,
    estilos: Vec<Estilo>,
    pub dif: Vec<Diferencial>,
    pub indexados: Vec<Color>,
    pub desconocidos: usize,
    /// Named cell styles.
    pub cell_styles: Vec<crate::cell_styles::NamedStyle>,
    vacio: Estilo,
    fuente0: Fuente,
    borde0: Borde,
    general: Formato,
}

const PALETA: [Color; 64] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x000000, 0xFFFFFF,
    0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000, 0x008000, 0x000080, 0x808000,
    0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366, 0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080,
    0x0066CC, 0xCCCCFF, 0x000080, 0xFF00FF, 0xFFFF00, 0x00FFFF, 0x800080, 0x800000, 0x008080, 0x0000FF,
    0x00CCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC,
    0x99CC00, 0xFFCC00, 0xFF9900, 0xFF6600, 0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300,
    0x993300, 0x993366, 0x333399, 0x333333,
];

impl Estilos {
    pub fn basico(tema: Tema) -> Estilos {
        Estilos { tema, indexados: PALETA.to_vec(), ..Default::default() }
    }
    pub fn estilo(&self, i: u16) -> &Estilo {
        self.estilos.get(i as usize).unwrap_or(&self.vacio)
    }
    pub fn fuente(&self, e: &Estilo) -> &Fuente {
        self.fuentes.get(e.fuente as usize).unwrap_or(&self.fuente0)
    }
    pub fn borde(&self, e: &Estilo) -> &Borde {
        self.bordes.get(e.borde as usize).unwrap_or(&self.borde0)
    }
    pub fn formato(&self, i: u16) -> &Formato {
        self.formatos.get(self.estilo(i).formato as usize).unwrap_or(&self.general)
    }
    pub fn anadir(&mut self, e: Estilo) {
        self.estilos.push(e);
    }
    pub fn color(&self, n: &Nodo) -> Option<Color> {
        let t = n.num::<f64>("tint").unwrap_or(0.);
        if let Some(h) = n.atr("rgb").and_then(hex) {
            return Some(tintar(h, t));
        }
        if let Some(i) = n.num::<usize>("theme") {
            return self.tema.por_indice(i, t);
        }
        n.num::<usize>("indexed").and_then(|i| self.indexados.get(i).copied())
    }
    pub fn leer_fuente(&self, n: &Nodo) -> Fuente {
        let on = |k: &str| n.hijo(k).is_some_and(|x| x.activo());
        Fuente {
            nombre: n
                .hijo("name")
                .or(n.hijo("rFont"))
                .and_then(|x| x.atr("val"))
                .unwrap_or("Calibri")
                .into(),
            tam: n
                .hijo("sz")
                .and_then(|x| x.num::<f32>("val"))
                .filter(|t| t.is_finite())
                .unwrap_or(11.)
                .clamp(1., 409.),
            negrita: on("b"),
            cursiva: on("i"),
            subrayado: on("u"),
            tachado: on("strike"),
            color: n.hijo("color").and_then(|c| self.color(c)),
            posicion: match n.hijo("vertAlign").and_then(|x| x.atr("val")) {
                Some("superscript") => 1,
                Some("subscript") => -1,
                _ => 0,
            },
        }
    }
    fn relleno(&self, n: &Nodo, dif: bool) -> Option<Color> {
        if let Some(g) = n.hijo("gradientFill") {
            let mut c = g.todos("stop").filter_map(|s| self.color(s.hijo("color")?));
            let a = c.next()?;
            return Some(c.next().map_or(a, |b| mezclar(a, b, 0.5)));
        }
        let p = n.hijo("patternFill")?;
        let fg = p.hijo("fgColor").and_then(|c| self.color(c));
        let bg = p.hijo("bgColor").and_then(|c| self.color(c));
        let k = match p.atr("patternType") {
            // In differential formats the useful color is the background one.
            None | Some("solid") if dif => return bg.or(fg),
            None | Some("none") => return None,
            Some("solid") => return Some(fg.unwrap_or(0)),
            Some("gray125") => 0.125,
            Some("gray0625") => 0.0625,
            Some("darkGray") => 0.75,
            Some("lightGray") => 0.25,
            Some(x) if x.starts_with("light") => 0.25,
            _ => 0.5,
        };
        Some(mezclar(bg.unwrap_or(0xFFFFFF), fg.unwrap_or(0), k))
    }
    fn leer_borde(&self, n: &Nodo) -> Borde {
        let l = |k: &str, k2: &str| {
            let x = n.hijo(k).or(n.hijo(k2))?;
            let t = match x.atr("style")? {
                "none" => return None,
                "medium" => Trazo::Medio,
                "thick" => Trazo::Grueso,
                "double" => Trazo::Doble,
                "dotted" | "hair" => Trazo::Puntos,
                s if s.to_ascii_lowercase().contains("dash") => Trazo::Rayas,
                _ => Trazo::Fino,
            };
            Some((t, x.hijo("color").and_then(|c| self.color(c)).unwrap_or(0)))
        };
        let on = |k: &str| matches!(n.atr(k), Some("1" | "true"));
        Borde {
            izq: l("left", "start"),
            der: l("right", "end"),
            arr: l("top", "top"),
            aba: l("bottom", "bottom"),
            diag: l("diagonal", "diagonal"),
            diag_baja: on("diagonalDown"),
            diag_sube: on("diagonalUp"),
        }
    }
    pub fn leer(n: &Nodo, tema: Tema) -> Estilos {
        let mut e = Estilos::basico(tema);
        if let Some(c) = n.ruta(&["colors", "indexedColors"]) {
            for (i, x) in c.todos("rgbColor").enumerate().take(64) {
                if let Some(h) = x.atr("rgb").and_then(hex) {
                    e.indexados[i] = h;
                }
            }
        }
        let lista = |k: &str| n.hijo(k).map(|x| x.hijos.as_slice()).unwrap_or(&[]);
        e.fuentes = lista("fonts").iter().map(|f| e.leer_fuente(f)).collect();
        e.bordes = lista("borders").iter().map(|b| e.leer_borde(b)).collect();
        let rellenos: Vec<_> = lista("fills").iter().map(|f| e.relleno(f, false)).collect();
        let propios: HashMap<u32, &str> = lista("numFmts")
            .iter()
            .filter_map(|f| Some((f.num("numFmtId")?, f.atr("formatCode")?)))
            .collect();
        let mut vistos: HashMap<u32, u32> = HashMap::new();
        for x in lista("cellXfs").iter().take(65536) {
            let id = x.num::<u32>("numFmtId").unwrap_or(0);
            let formato = *vistos.entry(id).or_insert_with(|| {
                let f = match propios.get(&id) {
                    Some(c) => Formato::analizar(c),
                    None => Formato::integrado(id),
                };
                e.desconocidos += f.desconocido as usize;
                e.formatos.push(f);
                e.formatos.len() as u32 - 1
            });
            let a = x.hijo("alignment");
            let at = |k: &str| a.and_then(|a| a.atr(k));
            let si = |k: &str| matches!(at(k), Some("1" | "true"));
            let giro = a.and_then(|a| a.num::<i16>("textRotation")).unwrap_or(0);
            e.estilos.push(Estilo {
                fuente: x.num("fontId").unwrap_or(0),
                relleno: x.num::<usize>("fillId").and_then(|i| rellenos.get(i).copied().flatten()),
                borde: x.num("borderId").unwrap_or(0),
                formato,
                h: match at("horizontal") {
                    Some("left") => AlinH::Izquierda,
                    Some("center") | Some("distributed") => AlinH::Centro,
                    Some("right") => AlinH::Derecha,
                    Some("fill") => AlinH::Rellenar,
                    Some("justify") => AlinH::Justificar,
                    Some("centerContinuous") => AlinH::CentroSeleccion,
                    _ => AlinH::General,
                },
                v: match at("vertical") {
                    Some("top") | Some("justify") => AlinV::Arriba,
                    Some("center") | Some("distributed") => AlinV::Centro,
                    _ => AlinV::Abajo,
                },
                ajustar: si("wrapText") || at("horizontal") == Some("justify"),
                reducir: si("shrinkToFit"),
                sangria: a.and_then(|a| a.num("indent")).unwrap_or(0).min(250),
                libre: x.hijo("protection").is_some_and(|p| matches!(p.atr("locked"), Some("0" | "false"))),
                oculta: x.hijo("protection").is_some_and(|p| matches!(p.atr("hidden"), Some("1" | "true"))),
                named: x.num("xfId").unwrap_or(0),
                giro: match giro {
                    91..=180 => 90 - giro,
                    0..=90 | 255 => giro,
                    _ => 0,
                },
            });
        }
        e.cell_styles = crate::cell_styles::read(n);
        e.dif = lista("dxfs")
            .iter()
            .map(|d| {
                let f = d.hijo("font");
                let on = |k: &str| f.and_then(|f| f.hijo(k)).map(|x| x.activo());
                Diferencial {
                    relleno: d.hijo("fill").and_then(|x| e.relleno(x, true)),
                    color: f.and_then(|f| f.hijo("color")).and_then(|c| e.color(c)),
                    negrita: on("b"),
                    cursiva: on("i"),
                    subrayado: on("u") == Some(true),
                    tachado: on("strike") == Some(true),
                    borde: d.hijo("border").map(|b| e.leer_borde(b)),
                }
            })
            .collect();
        e
    }
}
