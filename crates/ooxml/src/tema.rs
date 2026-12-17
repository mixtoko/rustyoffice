//! Colores del tema y colores DrawingML.
use crate::xml::Nodo;

/// 0xRRGGBB
pub type Color = u32;

#[derive(Clone, Debug)]
pub struct Tema {
    /// dk1 lt1 dk2 lt2 accent1..6 hlink folHlink
    pub colores: [Color; 12],
    pub mayor: String,
    pub menor: String,
}

impl Default for Tema {
    fn default() -> Self {
        Tema {
            colores: [
                0, 0xFFFFFF, 0x44546A, 0xE7E6E6, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5,
                0x70AD47, 0x0563C1, 0x954F72,
            ],
            mayor: "Calibri Light".into(),
            menor: "Calibri".into(),
        }
    }
}

pub fn hex(s: &str) -> Option<Color> {
    let s = s.trim_start_matches('#');
    let s = if s.len() == 8 { s.get(2..)? } else { s };
    (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok()).flatten()
}

const NOMBRES: [&str; 12] = [
    "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
    "hlink", "folHlink",
];

impl Tema {
    pub fn leer(n: &Nodo) -> Tema {
        let mut t = Tema::default();
        if let Some(c) = n.buscar("clrScheme") {
            for (i, nom) in NOMBRES.iter().enumerate() {
                if let Some(v) = c.hijo(nom).and_then(|x| x.hijos.first()) {
                    if let Some(h) = v.atr("lastClr").or(v.atr("val")).and_then(hex) {
                        t.colores[i] = h;
                    }
                }
            }
        }
        for (nom, d) in [("majorFont", &mut t.mayor), ("minorFont", &mut t.menor)] {
            if let Some(f) = n.buscar(nom).and_then(|f| f.hijo("latin")).and_then(|l| l.atr("typeface")) {
                if !f.is_empty() {
                    *d = f.into();
                }
            }
        }
        t
    }

    /// Nombres de DrawingML y de Word.
    pub fn por_nombre(&self, n: &str) -> Option<Color> {
        let i = match n {
            "tx1" | "text1" | "dark1" => 0,
            "bg1" | "background1" | "light1" => 1,
            "tx2" | "text2" | "dark2" => 2,
            "bg2" | "background2" | "light2" => 3,
            "hyperlink" => 10,
            "followedHyperlink" => 11,
            _ => NOMBRES.iter().position(|x| *x == n)?,
        };
        Some(self.colores[i])
    }

    /// Índice de Excel, donde claro y oscuro van intercambiados.
    pub fn por_indice(&self, i: usize, tinte: f64) -> Option<Color> {
        let i = match i {
            0 => 1,
            1 => 0,
            2 => 3,
            3 => 2,
            _ => i,
        };
        self.colores.get(i).map(|c| tintar(*c, tinte))
    }

    /// Primer color directo dentro de `n` (por ejemplo `solidFill`).
    pub fn color_dml(&self, n: &Nodo) -> Option<Color> {
        let c = n.hijos.iter().find(|h| h.nombre.ends_with("Clr"))?;
        let mut v = match &*c.nombre {
            "srgbClr" => hex(c.atr("val")?)?,
            "sysClr" => c.atr("lastClr").and_then(hex).unwrap_or(0),
            "schemeClr" => self.por_nombre(c.atr("val")?)?,
            "prstClr" => match c.atr("val")? {
                "white" => 0xFFFFFF,
                "red" => 0xFF0000,
                "green" => 0x008000,
                "blue" => 0x0000FF,
                "yellow" => 0xFFFF00,
                "gray" | "grey" => 0x808080,
                _ => 0,
            },
            _ => return None,
        };
        for m in &c.hijos {
            let k = m.num::<f64>("val").unwrap_or(100000.) / 100000.;
            let (h, s, l) = a_hsl(v);
            v = match &*m.nombre {
                "lumMod" => de_hsl(h, s, l * k),
                "lumOff" => de_hsl(h, s, l + k),
                "tint" => mezclar(0xFFFFFF, v, k),
                "shade" => mezclar(0, v, k),
                "alpha" => mezclar(0xFFFFFF, v, k),
                _ => v,
            };
        }
        Some(v)
    }
}

/// `k` = 1 devuelve `b`; 0 devuelve `a`.
pub fn mezclar(a: Color, b: Color, k: f64) -> Color {
    let k = k.clamp(0., 1.);
    let f = |d: u32| {
        let (x, y) = ((a >> d & 255) as f64, (b >> d & 255) as f64);
        ((x + (y - x) * k).round() as u32) << d
    };
    f(16) | f(8) | f(0)
}

pub fn tintar(c: Color, t: f64) -> Color {
    if t == 0. {
        return c;
    }
    let (h, s, l) = a_hsl(c);
    de_hsl(h, s, if t < 0. { l * (1. + t) } else { l * (1. - t) + t })
}

fn a_hsl(c: Color) -> (f64, f64, f64) {
    let [r, g, b] = [16, 8, 0].map(|d| (c >> d & 255) as f64 / 255.);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((mx + mn) / 2., mx - mn);
    if d == 0. {
        return (0., 0., l);
    }
    let s = if l > 0.5 { d / (2. - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r {
        (g - b) / d + if g < b { 6. } else { 0. }
    } else if mx == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    (h / 6., s, l)
}

fn de_hsl(h: f64, s: f64, l: f64) -> Color {
    let l = l.clamp(0., 1.);
    let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
    let p = 2. * l - q;
    let f = |t: f64| {
        let t = t.rem_euclid(1.);
        let v = if t < 1. / 6. {
            p + (q - p) * 6. * t
        } else if t < 0.5 {
            q
        } else if t < 2. / 3. {
            p + (q - p) * (2. / 3. - t) * 6.
        } else {
            p
        };
        (v * 255.).round().clamp(0., 255.) as u32
    };
    f(h + 1. / 3.) << 16 | f(h) << 8 | f(h - 1. / 3.)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn tintes() {
        assert_eq!(tintar(0, 0.5), 0x808080);
        assert_eq!(tintar(0x4472C4, 0.), 0x4472C4);
        assert_eq!(tintar(0xFFFFFF, -0.5), 0x808080);
        assert_eq!(hex("FF112233"), Some(0x112233));
        assert_eq!(hex("auto"), None);
    }
}
