//! Outlines: ODF `draw:enhanced-geometry` to paths and back, and arcs to curves.
use super::model::{Path, Cmd};
use std::collections::HashMap;
use std::f64::consts::PI;

/// LibreOffice native shapes that have an equivalent OOXML preset with no adjust values.
pub const NATIVE: &[(&str, &str)] = &[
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

/// The shapes LibreOffice draws by itself, which need no path.
pub fn native_shape(prst: &str) -> Option<&'static str> {
    // LibreOffice would stretch the corners of these even in a path that is already done, and its
    // heart and its sun are others.
    if matches!(prst, "plus" | "octagon" | "flowChartAlternateProcess" | "heart" | "sun") {
        return None;
    }
    NATIVE.iter().find(|n| n.1 == prst && n.0 != "circle").map(|n| n.0)
}

/// The adjust values of the preset of one of LibreOffice's shapes; `None` if it has none, or if the
/// two do not look the same (`own`: with the path of LibreOffice).
pub fn native_adjust(kind: &str, mods: &[f64], own: bool) -> Option<Vec<(String, i64)>> {
    NATIVE.iter().find(|n| n.0 == kind)?;
    if own && matches!(kind, "heart" | "sun") {
        return None;
    }
    let part = |m: f64| m / 21600. * 100_000.;
    let (usual, v) = match (kind, mods.first()) {
        ("octagon", Some(m)) => (29289., part(*m)),
        ("cross", Some(m)) => (25000., part(*m)),
        ("moon", Some(m)) => (50000., part(*m)),
        ("smiley", Some(m)) => (4653., (m - 16515.) / 2005. * 4653.),
        _ => return Some(vec![]),
    };
    // Those files of ours say the values of OOXML.
    Some(if !own || (v - usual).abs() < 30. { vec![] } else { vec![("adj".into(), v.clamp(-100_000., 100_000.) as i64)] })
}

/// Names of the adjust values of an OOXML preset, in order.
pub fn adjust_names(prst: &str, n: usize) -> Vec<String> {
    let fixed: &[&str] = match prst {
        "star5" | "star7" => &["adj", "hf", "vf"],
        "star6" | "star10" => &["adj", "hf"],
        "hexagon" => &["adj", "vf"],
        _ => &[],
    };
    (0..n)
        .map(|i| match fixed.get(i) {
            Some(f) => f.to_string(),
            None if n == 1 => "adj".into(),
            None => format!("adj{}", i + 1),
        })
        .collect()
}

/// `draw:equation` expressions and path coordinates.
pub struct Calc<'a> {
    pub vars: HashMap<&'static str, f64>,
    pub equations: HashMap<&'a str, &'a str>,
    pub settings: Vec<f64>,
    /// The right and the bottom written as numbers in a path that stretches, and where they fall.
    pub far: [(f64, f64); 2],
    finished: HashMap<&'a str, f64>,
    depth: usize,
}

impl<'a> Calc<'a> {
    pub fn new(view: [f64; 4], logical: (f64, f64), equations: HashMap<&'a str, &'a str>, settings: Vec<f64>) -> Calc<'a> {
        let [l, t, w, h] = view;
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
        vars.insert("logwidth", logical.0);
        vars.insert("logheight", logical.1);
        vars.insert("pi", PI);
        Calc { vars, equations, settings, far: [(0., 0.); 2], finished: HashMap::new(), depth: 0 }
    }

    /// Value of a coordinate, across (0) or down (1).
    pub fn place(&mut self, s: &str, axis: usize) -> f64 {
        let v = self.value(s);
        let (edge, at) = self.far[axis & 1];
        if edge != at && v == edge && !s.starts_with(['?', '$']) { at } else { v }
    }
    /// Value of a path parameter: number, `?f3`, `$0` or name.
    pub fn value(&mut self, s: &str) -> f64 {
        if let Ok(v) = s.parse::<f64>() {
            return v;
        }
        if let Some(n) = s.strip_prefix('?') {
            return self.equation(n);
        }
        if let Some(n) = s.strip_prefix('$') {
            return n.parse::<usize>().ok().and_then(|i| self.settings.get(i).copied()).unwrap_or(0.);
        }
        self.vars.get(s).copied().unwrap_or(0.)
    }

    fn equation(&mut self, n: &str) -> f64 {
        if let Some(v) = self.finished.get(n) {
            return *v;
        }
        let Some((k, f)) = self.equations.get_key_value(n).map(|(k, f)| (*k, *f)) else { return 0. };
        // An equation that refers to itself cannot hang the conversion.
        if self.depth > 64 {
            return 0.;
        }
        self.depth += 1;
        let mut p = Expr { s: f.as_bytes(), i: 0, c: self };
        let v = p.sum();
        self.depth -= 1;
        let v = if v.is_finite() { v } else { 0. };
        self.finished.insert(k, v);
        v
    }
}

struct Expr<'s, 'c, 'a> {
    s: &'s [u8],
    i: usize,
    c: &'c mut Calc<'a>,
}
impl Expr<'_, '_, '_> {
    fn skip_ws(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn scan(&mut self) -> Option<u8> {
        self.skip_ws();
        self.s.get(self.i).copied()
    }
    fn sum(&mut self) -> f64 {
        let mut v = self.product();
        while let Some(c @ (b'+' | b'-')) = self.scan() {
            self.i += 1;
            let w = self.product();
            v = if c == b'+' { v + w } else { v - w };
        }
        v
    }
    fn product(&mut self) -> f64 {
        let mut v = self.unary();
        while let Some(c @ (b'*' | b'/')) = self.scan() {
            self.i += 1;
            let w = self.unary();
            v = if c == b'*' { v * w } else if w != 0. { v / w } else { 0. };
        }
        v
    }
    fn unary(&mut self) -> f64 {
        match self.scan() {
            Some(b'-') => {
                self.i += 1;
                -self.unary()
            }
            Some(b'+') => {
                self.i += 1;
                self.unary()
            }
            _ => self.primary(),
        }
    }
    fn primary(&mut self) -> f64 {
        match self.scan() {
            None => 0.,
            Some(b'(') => {
                self.i += 1;
                let v = self.sum();
                if self.scan() == Some(b')') {
                    self.i += 1;
                }
                v
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let begin = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.' || *c == b'e' || *c == b'E') {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[begin..self.i]).ok().and_then(|x| x.parse().ok()).unwrap_or(0.)
            }
            Some(b'?' | b'$') => {
                let begin = self.i;
                self.i += 1;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                    self.i += 1;
                }
                let t = String::from_utf8_lossy(&self.s[begin..self.i]).into_owned();
                self.c.value(&t)
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let begin = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric()) {
                    self.i += 1;
                }
                let n = String::from_utf8_lossy(&self.s[begin..self.i]).into_owned();
                if self.scan() == Some(b'(') {
                    self.i += 1;
                    let mut a = vec![];
                    loop {
                        a.push(self.sum());
                        match self.scan() {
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

/// Curves of an elliptical arc; angles in radians, in screen orientation (y pointing down).
pub fn arc(cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, sweep: f64, o: &mut Vec<Cmd>) {
    let n = ((sweep.abs() / (PI / 2.)).ceil() as usize).clamp(1, 16);
    let step = sweep / n as f64;
    let k = 4. / 3. * (step / 4.).tan();
    let mut a = a0;
    for _ in 0..n {
        let b = a + step;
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

/// Angle of a point seen from the centre of an ellipse.
fn angle(cx: f64, cy: f64, rx: f64, ry: f64, x: f64, y: f64) -> f64 {
    ((y - cy) / ry.max(1e-9)).atan2((x - cx) / rx.max(1e-9))
}

/// Evaluates `draw:enhanced-path` and returns the paths in the space of `view`.
pub fn odf_path(path: &str, c: &mut Calc, w: f64, h: f64) -> Vec<Path> {
    let tokens: Vec<&str> = path.split(|ch: char| ch.is_ascii_whitespace() || ch == ',').filter(|t| !t.is_empty()).collect();
    let mut paths = vec![];
    let mut current = Path { w, h, cmds: vec![], fill: true, line: true, shade: 0. };
    let mut i = 0;
    let mut order = 'M';
    let mut pos = (0., 0.);
    let mut start = (0., 0.);
    let is_command = |t: &str| t.len() == 1 && t.as_bytes()[0].is_ascii_alphabetic();
    let first = std::cell::Cell::new(0);
    let num = |c: &mut Calc, i: &mut usize| -> Option<f64> {
        let t = tokens.get(*i).filter(|t| !is_command(t))?;
        // Every command takes its numbers by pairs.
        let axis = *i - first.get();
        *i += 1;
        Some(c.place(t, axis))
    };
    let mut turns = 0usize;
    while i < tokens.len() {
        turns += 1;
        if turns > 200_000 || current.cmds.len() > 50_000 {
            break;
        }
        if is_command(tokens[i]) {
            order = tokens[i].chars().next().unwrap_or('M');
            i += 1;
            match order {
                'Z' => {
                    current.cmds.push(Cmd::Z);
                    pos = start;
                    continue;
                }
                'N' => {
                    if !current.cmds.is_empty() {
                        paths.push(std::mem::replace(&mut current, Path { w, h, cmds: vec![], fill: true, line: true, shade: 0. }));
                    }
                    continue;
                }
                'F' => {
                    current.fill = false;
                    continue;
                }
                'S' => {
                    current.line = false;
                    continue;
                }
                // Extensions of LibreOffice: the faces of a shape, darker or lighter.
                'H'..='K' => {
                    current.shade = SHADES[order as usize - 'H' as usize];
                    continue;
                }
                _ => {}
            }
        }
        let before = i;
        first.set(i);
        match order {
            'M' => {
                let (Some(x), Some(y)) = (num(c, &mut i), num(c, &mut i)) else { break };
                current.cmds.push(Cmd::M(x, y));
                pos = (x, y);
                start = pos;
                order = 'L';
            }
            'L' => {
                let (Some(x), Some(y)) = (num(c, &mut i), num(c, &mut i)) else { break };
                current.cmds.push(Cmd::L(x, y));
                pos = (x, y);
            }
            'C' => {
                let v: Vec<f64> = (0..6).filter_map(|_| num(c, &mut i)).collect();
                let [a, b, d, e, x, y] = v[..] else { break };
                current.cmds.push(Cmd::C([a, b, d, e, x, y]));
                pos = (x, y);
            }
            'Q' => {
                let v: Vec<f64> = (0..4).filter_map(|_| num(c, &mut i)).collect();
                let [a, b, x, y] = v[..] else { break };
                current.cmds.push(Cmd::Q([a, b, x, y]));
                pos = (x, y);
            }
            'T' | 'U' => {
                // Centre, radii and angles in degrees (anticlockwise, with y pointing up).
                let v: Vec<f64> = (0..6).filter_map(|_| num(c, &mut i)).collect();
                let [x, y, rx, ry, a0, a1] = v[..] else { break };
                let (a0, a1) = (-a0.to_radians(), -a1.to_radians());
                let mut b = a1 - a0;
                if b > 0. {
                    b -= 2. * PI;
                }
                let p0 = (x + rx * a0.cos(), y + ry * a0.sin());
                if order == 'U' || current.cmds.is_empty() {
                    current.cmds.push(Cmd::M(p0.0, p0.1));
                    start = p0;
                } else {
                    current.cmds.push(Cmd::L(p0.0, p0.1));
                }
                arc(x, y, rx, ry, a0, if b == 0. { -2. * PI } else { b }, &mut current.cmds);
                pos = (x + rx * a1.cos(), y + ry * a1.sin());
            }
            'A' | 'B' | 'W' | 'V' => {
                // Ellipse by its bounding box, from point 3 to 4; A and B anticlockwise.
                let v: Vec<f64> = (0..8).filter_map(|_| num(c, &mut i)).collect();
                let [x1, y1, x2, y2, x3, y3, x4, y4] = v[..] else { break };
                let (cx, cy, rx, ry) = ((x1 + x2) / 2., (y1 + y2) / 2., (x2 - x1).abs() / 2., (y2 - y1).abs() / 2.);
                let a0 = angle(cx, cy, rx, ry, x3, y3);
                let a1 = angle(cx, cy, rx, ry, x4, y4);
                let mut b = a1 - a0;
                if matches!(order, 'A' | 'B') {
                    if b >= 0. {
                        b -= 2. * PI;
                    }
                } else if b <= 0. {
                    b += 2. * PI;
                }
                let p0 = (cx + rx * a0.cos(), cy + ry * a0.sin());
                if matches!(order, 'B' | 'V') || current.cmds.is_empty() {
                    current.cmds.push(Cmd::M(p0.0, p0.1));
                    start = p0;
                } else {
                    current.cmds.push(Cmd::L(p0.0, p0.1));
                }
                arc(cx, cy, rx, ry, a0, b, &mut current.cmds);
                pos = (cx + rx * a1.cos(), cy + ry * a1.sin());
            }
            'X' | 'Y' => {
                // Quarter ellipse that starts horizontal (X) or vertical (Y); they alternate.
                let (Some(x), Some(y)) = (num(c, &mut i), num(c, &mut i)) else { break };
                let k = 0.5523;
                let (dx, dy) = (x - pos.0, y - pos.1);
                let cmd = if order == 'X' {
                    Cmd::C([pos.0 + dx * k, pos.1, x, y - dy * k, x, y])
                } else {
                    Cmd::C([pos.0, pos.1 + dy * k, x - dx * k, y, x, y])
                };
                current.cmds.push(cmd);
                pos = (x, y);
                order = if order == 'X' { 'Y' } else { 'X' };
            }
            'G' => {
                // OOXML arcTo: radii, start angle and sweep in degrees.
                let v: Vec<f64> = (0..4).filter_map(|_| num(c, &mut i)).collect();
                let [rx, ry, a0, b] = v[..] else { break };
                let (a0, b) = (a0.to_radians(), b.to_radians());
                let (cx, cy) = (pos.0 - rx * a0.cos(), pos.1 - ry * a0.sin());
                arc(cx, cy, rx, ry, a0, b, &mut current.cmds);
                pos = (cx + rx * (a0 + b).cos(), cy + ry * (a0 + b).sin());
            }
            _ => {
                i += 1;
            }
        }
        if i == before {
            i += 1;
        }
    }
    if !current.cmds.is_empty() {
        paths.push(current);
    }
    paths
}

/// The faces that LibreOffice paints lighter or darker for being of a type: 28 bits with one of
/// four for each path (the last one goes for the rest), after how many there are.
pub(super) fn faces(kind: &str, v: &mut [Path]) {
    let data = match kind {
        "can" => 0x2040_0000,
        "cube" => 0x302D_0000,
        "paper" | "smiley" => 0x20D0_0000,
        "quad-bevel" => 0x502A_D400,
        "vertical-scroll" | "horizontal-scroll" => 0x30EE_0000,
        // Those of its gallery say it in their name.
        _ => kind.strip_prefix("col-").filter(|k| k.len() == 8).and_then(|k| u32::from_str_radix(k, 16).ok()).unwrap_or(0),
    };
    let n = data >> 28;
    if n == 0 {
        return;
    }
    for (i, p) in v.iter_mut().enumerate() {
        let four = (data << ((1 + (i as u32).min(n - 1)).min(7) * 4)) as i32 >> 28;
        // As much as can be said of a path: the nearest one.
        let shade = [-0.4, -0.2, 0., 0.2, 0.4].into_iter().min_by(|a: &f32, b| (a - four as f32 / 10.).abs().total_cmp(&(b - four as f32 / 10.).abs()));
        if p.fill && p.shade == 0. {
            p.shade = shade.unwrap_or(0.);
        }
    }
}

/// What `H`, `I`, `J` and `K` mean in a path for LibreOffice.
const SHADES: [f32; 4] = [-0.4, -0.2, 0.4, 0.2];
/// The command of a path for its shade.
pub(super) fn odf_shade(k: f32) -> &'static str {
    SHADES.iter().position(|s| (s - k).abs() < 0.05).map_or("", |i| ["H ", "I ", "J ", "K "][i])
}

/// ODF path (`draw:enhanced-path` without equations) for a model path.
pub fn odf_path_str(c: &Path, sx: f64, sy: f64) -> String {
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
    if !c.fill {
        o.push_str("F ");
    }
    if !c.line {
        o.push_str("S ");
    }
    o.push_str(odf_shade(c.shade));
    o.push('N');
    o
}

/// ODF SVG path (`svg:d`) for polygons and paths.
pub fn svg_path(d: &str, w: f64, h: f64) -> Path {
    use render::svg::Sec;
    let cmds = render::svg::path(d).into_iter().map(|s| match s {
        Sec::M(x, y) => Cmd::M(x, y),
        Sec::L(x, y) => Cmd::L(x, y),
        Sec::C(a, b, c, d, x, y) => Cmd::C([a, b, c, d, x, y]),
        Sec::Z => Cmd::Z,
    });
    Path { w, h, cmds: cmds.collect(), fill: true, line: true, shade: 0. }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equations_and_path() {
        let mut e = HashMap::new();
        e.insert("f0", "width / 2");
        e.insert("f1", "?f0 + $0 * 2");
        e.insert("f2", "max(?f2, 3)");
        let mut c = Calc::new([0., 0., 100., 50.], (10., 5.), e, vec![5.]);
        assert_eq!(c.value("?f1"), 60.);
        assert_eq!(c.value("?f2"), 3., "una ecuación recursiva no cuelga");
        let v = odf_path("M 0 0 L ?f0 0 100 50 Z N M 0 0 L 1 1 F N", &mut c, 100., 50.);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].cmds, vec![Cmd::M(0., 0.), Cmd::L(50., 0.), Cmd::L(100., 50.), Cmd::Z]);
        assert!(!v[1].fill && v[1].line);
        // Whole ellipse with one arc through its bounding box.
        let v = odf_path("U 50 25 50 25 0 360 Z N", &mut c, 100., 50.);
        let end = match v[0].cmds.iter().rev().nth(1) {
            Some(Cmd::C(p)) => (p[4], p[5]),
            _ => panic!(),
        };
        assert!((end.0 - 100.).abs() < 1e-6 && (end.1 - 25.).abs() < 1e-6, "{end:?}");
        let s = svg_path("M10 20l5 5h10v-5z", 100., 100.);
        assert_eq!(s.cmds, vec![Cmd::M(10., 20.), Cmd::L(15., 25.), Cmd::L(25., 25.), Cmd::L(25., 20.), Cmd::Z]);
        assert_eq!(adjust_names("star5", 3), ["adj", "hf", "vf"]);
        assert_eq!(adjust_names("rightArrow", 2), ["adj1", "adj2"]);
    }
}
