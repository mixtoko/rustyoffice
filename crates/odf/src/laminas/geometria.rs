//! Contornos: `draw:enhanced-geometry` de ODF a caminos y de vuelta, y arcos a curvas.
use super::modelo::{Camino, Cmd};
use std::collections::HashMap;
use std::f64::consts::PI;

/// Formas nativas de LibreOffice que tienen una prefijada equivalente en OOXML sin ajustes.
pub const NATIVAS: &[(&str, &str)] = &[
    ("rectangle", "rect"),
    ("ellipse", "ellipse"),
    ("circle", "ellipse"),
    ("diamond", "diamond"),
    ("right-triangle", "rtTriangle"),
    ("octagon", "octagon"),
    ("pentagon", "pentagon"),
    ("cross", "plus"),
    ("cloud", "cloud"),
    ("heart", "heart"),
    ("smiley", "smileyFace"),
    ("sun", "sun"),
    ("moon", "moon"),
    ("lightning", "lightningBolt"),
    ("flowchart-process", "flowChartProcess"),
    ("flowchart-decision", "flowChartDecision"),
    ("flowchart-terminator", "flowChartTerminator"),
    ("flowchart-connector", "flowChartConnector"),
    ("flowchart-data", "flowChartInputOutput"),
    ("flowchart-document", "flowChartDocument"),
    ("flowchart-alternate-process", "flowChartAlternateProcess"),
    ("flowchart-predefined-process", "flowChartPredefinedProcess"),
    ("flowchart-manual-input", "flowChartManualInput"),
    ("flowchart-preparation", "flowChartPreparation"),
    ("flowchart-merge", "flowChartMerge"),
    ("flowchart-extract", "flowChartExtract"),
];

/// Las formas que LibreOffice dibuja él solo y no necesitan camino.
pub fn nativa_de(prst: &str) -> Option<&'static str> {
    NATIVAS.iter().find(|n| n.1 == prst && n.0 != "circle").map(|n| n.0)
}

/// Nombres de los ajustes de una prefijada de OOXML, en orden.
pub fn nombres_ajustes(prst: &str, n: usize) -> Vec<String> {
    let fijos: &[&str] = match prst {
        "star5" | "star7" => &["adj", "hf", "vf"],
        "star6" | "star10" => &["adj", "hf"],
        "hexagon" => &["adj", "vf"],
        _ => &[],
    };
    (0..n)
        .map(|i| match fijos.get(i) {
            Some(f) => f.to_string(),
            None if n == 1 => "adj".into(),
            None => format!("adj{}", i + 1),
        })
        .collect()
}

/// Expresiones de `draw:equation` y coordenadas del camino.
pub struct Calculo<'a> {
    pub vars: HashMap<&'static str, f64>,
    pub ecuaciones: HashMap<&'a str, &'a str>,
    pub ajustes: Vec<f64>,
    hechas: HashMap<&'a str, f64>,
    prof: usize,
}

impl<'a> Calculo<'a> {
    pub fn nuevo(vista: [f64; 4], logico: (f64, f64), ecuaciones: HashMap<&'a str, &'a str>, ajustes: Vec<f64>) -> Calculo<'a> {
        let [l, t, w, h] = vista;
        let mut vars = HashMap::new();
        vars.insert("left", l);
        vars.insert("top", t);
        vars.insert("right", l + w);
        vars.insert("bottom", t + h);
        vars.insert("width", w);
        vars.insert("height", h);
        vars.insert("xstretch", 0.);
        vars.insert("ystretch", 0.);
        vars.insert("hasstroke", 1.);
        vars.insert("hasfill", 1.);
        vars.insert("logwidth", logico.0);
        vars.insert("logheight", logico.1);
        vars.insert("pi", PI);
        Calculo { vars, ecuaciones, ajustes, hechas: HashMap::new(), prof: 0 }
    }

    /// Valor de un parámetro del camino: número, `?f3`, `$0` o nombre.
    pub fn valor(&mut self, s: &str) -> f64 {
        if let Ok(v) = s.parse::<f64>() {
            return v;
        }
        if let Some(n) = s.strip_prefix('?') {
            return self.ecuacion(n);
        }
        if let Some(n) = s.strip_prefix('$') {
            return n.parse::<usize>().ok().and_then(|i| self.ajustes.get(i).copied()).unwrap_or(0.);
        }
        self.vars.get(s).copied().unwrap_or(0.)
    }

    fn ecuacion(&mut self, n: &str) -> f64 {
        if let Some(v) = self.hechas.get(n) {
            return *v;
        }
        let Some((k, f)) = self.ecuaciones.get_key_value(n).map(|(k, f)| (*k, *f)) else { return 0. };
        // Una ecuación que se llama a sí misma no puede colgar la conversión.
        if self.prof > 64 {
            return 0.;
        }
        self.prof += 1;
        let mut p = Expr { s: f.as_bytes(), i: 0, c: self };
        let v = p.suma();
        self.prof -= 1;
        let v = if v.is_finite() { v } else { 0. };
        self.hechas.insert(k, v);
        v
    }
}

struct Expr<'s, 'c, 'a> {
    s: &'s [u8],
    i: usize,
    c: &'c mut Calculo<'a>,
}
impl Expr<'_, '_, '_> {
    fn blancos(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn mira(&mut self) -> Option<u8> {
        self.blancos();
        self.s.get(self.i).copied()
    }
    fn suma(&mut self) -> f64 {
        let mut v = self.producto();
        while let Some(c @ (b'+' | b'-')) = self.mira() {
            self.i += 1;
            let w = self.producto();
            v = if c == b'+' { v + w } else { v - w };
        }
        v
    }
    fn producto(&mut self) -> f64 {
        let mut v = self.unario();
        while let Some(c @ (b'*' | b'/')) = self.mira() {
            self.i += 1;
            let w = self.unario();
            v = if c == b'*' { v * w } else if w != 0. { v / w } else { 0. };
        }
        v
    }
    fn unario(&mut self) -> f64 {
        match self.mira() {
            Some(b'-') => {
                self.i += 1;
                -self.unario()
            }
            Some(b'+') => {
                self.i += 1;
                self.unario()
            }
            _ => self.primario(),
        }
    }
    fn primario(&mut self) -> f64 {
        match self.mira() {
            None => 0.,
            Some(b'(') => {
                self.i += 1;
                let v = self.suma();
                if self.mira() == Some(b')') {
                    self.i += 1;
                }
                v
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let ini = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.' || *c == b'e' || *c == b'E') {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[ini..self.i]).ok().and_then(|x| x.parse().ok()).unwrap_or(0.)
            }
            Some(b'?' | b'$') => {
                let ini = self.i;
                self.i += 1;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                    self.i += 1;
                }
                let t = String::from_utf8_lossy(&self.s[ini..self.i]).into_owned();
                self.c.valor(&t)
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let ini = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric()) {
                    self.i += 1;
                }
                let n = String::from_utf8_lossy(&self.s[ini..self.i]).into_owned();
                if self.mira() == Some(b'(') {
                    self.i += 1;
                    let mut a = vec![];
                    loop {
                        a.push(self.suma());
                        match self.mira() {
                            Some(b',') => self.i += 1,
                            Some(b')') => {
                                self.i += 1;
                                break;
                            }
                            _ => break,
                        }
                        if a.len() > 8 {
                            break;
                        }
                    }
                    let x = |i: usize| a.get(i).copied().unwrap_or(0.);
                    match n.as_str() {
                        "abs" => x(0).abs(),
                        "sqrt" => x(0).max(0.).sqrt(),
                        "sin" => x(0).sin(),
                        "cos" => x(0).cos(),
                        "tan" => x(0).tan(),
                        "atan" => x(0).atan(),
                        "atan2" => x(0).atan2(x(1)),
                        "min" => x(0).min(x(1)),
                        "max" => x(0).max(x(1)),
                        "if" => {
                            if x(0) > 0. {
                                x(1)
                            } else {
                                x(2)
                            }
                        }
                        _ => 0.,
                    }
                } else {
                    self.c.vars.get(n.as_str()).copied().unwrap_or(0.)
                }
            }
            Some(_) => {
                self.i += 1;
                0.
            }
        }
    }
}

/// Curvas de un arco de elipse; ángulos en radianes, en el sentido de la pantalla (y hacia abajo).
pub fn arco(cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, barrido: f64, o: &mut Vec<Cmd>) {
    let n = ((barrido.abs() / (PI / 2.)).ceil() as usize).clamp(1, 16);
    let paso = barrido / n as f64;
    let k = 4. / 3. * (paso / 4.).tan();
    let mut a = a0;
    for _ in 0..n {
        let b = a + paso;
        let (s0, c0) = a.sin_cos();
        let (s1, c1) = b.sin_cos();
        o.push(Cmd::C([
            cx + rx * (c0 - k * s0),
            cy + ry * (s0 + k * c0),
            cx + rx * (c1 + k * s1),
            cy + ry * (s1 - k * c1),
            cx + rx * c1,
            cy + ry * s1,
        ]));
        a = b;
    }
}

/// Ángulo de un punto visto desde el centro de una elipse.
fn angulo(cx: f64, cy: f64, rx: f64, ry: f64, x: f64, y: f64) -> f64 {
    ((y - cy) / ry.max(1e-9)).atan2((x - cx) / rx.max(1e-9))
}

/// Evalúa `draw:enhanced-path` y devuelve los caminos en el espacio de `vista`.
pub fn camino_odf(ruta: &str, c: &mut Calculo, w: f64, h: f64) -> Vec<Camino> {
    let fichas: Vec<&str> = ruta.split(|ch: char| ch.is_ascii_whitespace() || ch == ',').filter(|t| !t.is_empty()).collect();
    let mut caminos = vec![];
    let mut actual = Camino { w, h, cmds: vec![], relleno: true, linea: true };
    let mut i = 0;
    let mut orden = 'M';
    let mut pos = (0., 0.);
    let mut inicio = (0., 0.);
    let es_orden = |t: &str| t.len() == 1 && t.as_bytes()[0].is_ascii_alphabetic();
    let num = |c: &mut Calculo, i: &mut usize| -> Option<f64> {
        let t = fichas.get(*i).filter(|t| !es_orden(t))?;
        *i += 1;
        Some(c.valor(t))
    };
    let mut vueltas = 0usize;
    while i < fichas.len() {
        vueltas += 1;
        if vueltas > 200_000 || actual.cmds.len() > 50_000 {
            break;
        }
        if es_orden(fichas[i]) {
            orden = fichas[i].chars().next().unwrap_or('M');
            i += 1;
            match orden {
                'Z' => {
                    actual.cmds.push(Cmd::Z);
                    pos = inicio;
                    continue;
                }
                'N' => {
                    if !actual.cmds.is_empty() {
                        caminos.push(std::mem::replace(&mut actual, Camino { w, h, cmds: vec![], relleno: true, linea: true }));
                    }
                    continue;
                }
                'F' => {
                    actual.relleno = false;
                    continue;
                }
                'S' => {
                    actual.linea = false;
                    continue;
                }
                _ => {}
            }
        }
        let antes = i;
        match orden {
            'M' => {
                let (Some(x), Some(y)) = (num(c, &mut i), num(c, &mut i)) else { break };
                actual.cmds.push(Cmd::M(x, y));
                pos = (x, y);
                inicio = pos;
                orden = 'L';
            }
            'L' => {
                let (Some(x), Some(y)) = (num(c, &mut i), num(c, &mut i)) else { break };
                actual.cmds.push(Cmd::L(x, y));
                pos = (x, y);
            }
            'C' => {
                let v: Vec<f64> = (0..6).filter_map(|_| num(c, &mut i)).collect();
                let [a, b, d, e, x, y] = v[..] else { break };
                actual.cmds.push(Cmd::C([a, b, d, e, x, y]));
                pos = (x, y);
            }
            'Q' => {
                let v: Vec<f64> = (0..4).filter_map(|_| num(c, &mut i)).collect();
                let [a, b, x, y] = v[..] else { break };
                actual.cmds.push(Cmd::Q([a, b, x, y]));
                pos = (x, y);
            }
            'T' | 'U' => {
                // Centro, radios y ángulos en grados (al revés de las agujas, y hacia arriba).
                let v: Vec<f64> = (0..6).filter_map(|_| num(c, &mut i)).collect();
                let [x, y, rx, ry, a0, a1] = v[..] else { break };
                let (a0, a1) = (-a0.to_radians(), -a1.to_radians());
                let mut b = a1 - a0;
                if b > 0. {
                    b -= 2. * PI;
                }
                let p0 = (x + rx * a0.cos(), y + ry * a0.sin());
                if orden == 'U' || actual.cmds.is_empty() {
                    actual.cmds.push(Cmd::M(p0.0, p0.1));
                    inicio = p0;
                } else {
                    actual.cmds.push(Cmd::L(p0.0, p0.1));
                }
                arco(x, y, rx, ry, a0, if b == 0. { -2. * PI } else { b }, &mut actual.cmds);
                pos = (x + rx * a1.cos(), y + ry * a1.sin());
            }
            'A' | 'B' | 'W' | 'V' => {
                // Elipse por su caja, del punto 3 al 4; A y B al revés de las agujas.
                let v: Vec<f64> = (0..8).filter_map(|_| num(c, &mut i)).collect();
                let [x1, y1, x2, y2, x3, y3, x4, y4] = v[..] else { break };
                let (cx, cy, rx, ry) = ((x1 + x2) / 2., (y1 + y2) / 2., (x2 - x1).abs() / 2., (y2 - y1).abs() / 2.);
                let a0 = angulo(cx, cy, rx, ry, x3, y3);
                let a1 = angulo(cx, cy, rx, ry, x4, y4);
                let mut b = a1 - a0;
                if matches!(orden, 'A' | 'B') {
                    if b >= 0. {
                        b -= 2. * PI;
                    }
                } else if b <= 0. {
                    b += 2. * PI;
                }
                let p0 = (cx + rx * a0.cos(), cy + ry * a0.sin());
                if matches!(orden, 'B' | 'V') || actual.cmds.is_empty() {
                    actual.cmds.push(Cmd::M(p0.0, p0.1));
                    inicio = p0;
                } else {
                    actual.cmds.push(Cmd::L(p0.0, p0.1));
                }
                arco(cx, cy, rx, ry, a0, b, &mut actual.cmds);
                pos = (cx + rx * a1.cos(), cy + ry * a1.sin());
            }
            'X' | 'Y' => {
                // Cuarto de elipse que empieza en horizontal (X) o en vertical (Y); alternan.
                let (Some(x), Some(y)) = (num(c, &mut i), num(c, &mut i)) else { break };
                let k = 0.5523;
                let (dx, dy) = (x - pos.0, y - pos.1);
                let cmd = if orden == 'X' {
                    Cmd::C([pos.0 + dx * k, pos.1, x, y - dy * k, x, y])
                } else {
                    Cmd::C([pos.0, pos.1 + dy * k, x - dx * k, y, x, y])
                };
                actual.cmds.push(cmd);
                pos = (x, y);
                orden = if orden == 'X' { 'Y' } else { 'X' };
            }
            'G' => {
                // arcTo de OOXML: radios, ángulo de inicio y barrido en grados.
                let v: Vec<f64> = (0..4).filter_map(|_| num(c, &mut i)).collect();
                let [rx, ry, a0, b] = v[..] else { break };
                let (a0, b) = (a0.to_radians(), b.to_radians());
                let (cx, cy) = (pos.0 - rx * a0.cos(), pos.1 - ry * a0.sin());
                arco(cx, cy, rx, ry, a0, b, &mut actual.cmds);
                pos = (cx + rx * (a0 + b).cos(), cy + ry * (a0 + b).sin());
            }
            _ => {
                i += 1;
            }
        }
        if i == antes {
            i += 1;
        }
    }
    if !actual.cmds.is_empty() {
        caminos.push(actual);
    }
    caminos
}

/// Camino de ODF (`draw:enhanced-path` sin ecuaciones) para un camino del modelo.
pub fn ruta_odf(c: &Camino, sx: f64, sy: f64) -> String {
    use std::fmt::Write;
    let mut o = String::new();
    let r = |v: f64| v.round() as i64;
    for m in &c.cmds {
        let _ = match m {
            Cmd::M(x, y) => write!(o, "M {} {} ", r(x * sx), r(y * sy)),
            Cmd::L(x, y) => write!(o, "L {} {} ", r(x * sx), r(y * sy)),
            Cmd::C(p) => write!(o, "C {} {} {} {} {} {} ", r(p[0] * sx), r(p[1] * sy), r(p[2] * sx), r(p[3] * sy), r(p[4] * sx), r(p[5] * sy)),
            Cmd::Q(p) => write!(o, "Q {} {} {} {} ", r(p[0] * sx), r(p[1] * sy), r(p[2] * sx), r(p[3] * sy)),
            Cmd::Z => write!(o, "Z "),
        };
    }
    if !c.relleno {
        o.push_str("F ");
    }
    if !c.linea {
        o.push_str("S ");
    }
    o.push('N');
    o
}

/// Camino SVG (`svg:d`) de ODF para polígonos y trazados: solo M, L, C, Q, Z y sus minúsculas, H y V.
pub fn camino_svg(d: &str, w: f64, h: f64) -> Camino {
    let mut cmds = vec![];
    let b = d.as_bytes();
    let mut i = 0;
    let mut orden = b'M';
    let (mut pos, mut ini) = ((0., 0.), (0., 0.));
    let num = |i: &mut usize| -> Option<f64> {
        while b.get(*i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            *i += 1;
        }
        let s = *i;
        if b.get(*i).is_some_and(|c| *c == b'-' || *c == b'+') {
            *i += 1;
        }
        let mut punto = false;
        while let Some(c) = b.get(*i) {
            if c.is_ascii_digit() {
                *i += 1;
            } else if *c == b'.' && !punto {
                punto = true;
                *i += 1;
            } else if (*c == b'e' || *c == b'E') && *i > s {
                *i += 1;
                if b.get(*i).is_some_and(|c| *c == b'-' || *c == b'+') {
                    *i += 1;
                }
            } else {
                break;
            }
        }
        std::str::from_utf8(&b[s..*i]).ok()?.parse().ok()
    };
    let mut vueltas = 0;
    while i < b.len() && vueltas < 500_000 {
        vueltas += 1;
        while b.get(i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            i += 1;
        }
        let Some(&c) = b.get(i) else { break };
        if c.is_ascii_alphabetic() {
            orden = c;
            i += 1;
            if matches!(orden, b'Z' | b'z') {
                cmds.push(Cmd::Z);
                pos = ini;
                continue;
            }
        }
        let rel = orden.is_ascii_lowercase();
        let (ox, oy) = if rel { pos } else { (0., 0.) };
        let antes = i;
        match orden.to_ascii_uppercase() {
            b'M' | b'L' => {
                let (Some(x), Some(y)) = (num(&mut i), num(&mut i)) else { break };
                let p = (ox + x, oy + y);
                if orden.eq_ignore_ascii_case(&b'M') {
                    cmds.push(Cmd::M(p.0, p.1));
                    ini = p;
                    orden = if rel { b'l' } else { b'L' };
                } else {
                    cmds.push(Cmd::L(p.0, p.1));
                }
                pos = p;
            }
            b'H' => {
                let Some(x) = num(&mut i) else { break };
                pos = (ox + x, pos.1);
                cmds.push(Cmd::L(pos.0, pos.1));
            }
            b'V' => {
                let Some(y) = num(&mut i) else { break };
                pos = (pos.0, if rel { pos.1 + y } else { y });
                cmds.push(Cmd::L(pos.0, pos.1));
            }
            b'C' => {
                let v: Vec<f64> = (0..6).filter_map(|_| num(&mut i)).collect();
                let [a, bb, c, d, x, y] = v[..] else { break };
                cmds.push(Cmd::C([ox + a, oy + bb, ox + c, oy + d, ox + x, oy + y]));
                pos = (ox + x, oy + y);
            }
            b'Q' => {
                let v: Vec<f64> = (0..4).filter_map(|_| num(&mut i)).collect();
                let [a, bb, x, y] = v[..] else { break };
                cmds.push(Cmd::Q([ox + a, oy + bb, ox + x, oy + y]));
                pos = (ox + x, oy + y);
            }
            _ => {
                i += 1;
            }
        }
        if i == antes {
            i += 1;
        }
    }
    Camino { w, h, cmds, relleno: true, linea: true }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn ecuaciones_y_camino() {
        let mut e = HashMap::new();
        e.insert("f0", "width / 2");
        e.insert("f1", "?f0 + $0 * 2");
        e.insert("f2", "max(?f2, 3)");
        let mut c = Calculo::nuevo([0., 0., 100., 50.], (10., 5.), e, vec![5.]);
        assert_eq!(c.valor("?f1"), 60.);
        assert_eq!(c.valor("?f2"), 3., "una ecuación recursiva no cuelga");
        let v = camino_odf("M 0 0 L ?f0 0 100 50 Z N M 0 0 L 1 1 F N", &mut c, 100., 50.);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].cmds, vec![Cmd::M(0., 0.), Cmd::L(50., 0.), Cmd::L(100., 50.), Cmd::Z]);
        assert!(!v[1].relleno && v[1].linea);
        // Elipse entera con un arco por su caja.
        let v = camino_odf("U 50 25 50 25 0 360 Z N", &mut c, 100., 50.);
        let fin = match v[0].cmds.iter().rev().nth(1) {
            Some(Cmd::C(p)) => (p[4], p[5]),
            _ => panic!(),
        };
        assert!((fin.0 - 100.).abs() < 1e-6 && (fin.1 - 25.).abs() < 1e-6, "{fin:?}");
        let s = camino_svg("M10 20l5 5h10v-5z", 100., 100.);
        assert_eq!(s.cmds, vec![Cmd::M(10., 20.), Cmd::L(15., 25.), Cmd::L(25., 25.), Cmd::L(25., 20.), Cmd::Z]);
        assert_eq!(nombres_ajustes("star5", 3), ["adj", "hf", "vf"]);
        assert_eq!(nombres_ajustes("rightArrow", 2), ["adj1", "adj2"]);
    }
}
