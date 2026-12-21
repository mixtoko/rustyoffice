//! Formulas of animated values: `#ppt_x-0.25`, `1+#ppt_w/2`, `#ppt_w*sin(2.5*pi*$)`.

/// What a formula can use, all in fractions of the slide.
#[derive(Clone, Copy, Debug, Default)]
pub struct Vars {
    /// Centre and size of the shape at rest.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// `$`: the value being animated.
    pub t: f32,
}
#[derive(Clone, Debug, PartialEq)]
enum Op {
    Num(f32),
    X,
    Y,
    W,
    H,
    T,
    Neg,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Fun(&'static str),
}
/// A formula ready to evaluate, in postfix order.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula(Vec<Op>);

const FUNCTIONS: [&str; 15] = ["abs", "acos", "asin", "atan", "ceil", "cos", "exp", "floor", "log", "max", "min", "rand", "sin", "sqrt", "tan"];
const MAX_LEN: usize = 4000;
const MAX_DEPTH: usize = 40;

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    out: Vec<Op>,
}
impl Parser<'_> {
    fn peek(&mut self) -> u8 {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
        self.s.get(self.i).copied().unwrap_or(0)
    }
    fn sum(&mut self, d: usize) -> Option<()> {
        self.product(d)?;
        while let c @ (b'+' | b'-') = self.peek() {
            self.i += 1;
            self.product(d)?;
            self.out.push(if c == b'+' { Op::Add } else { Op::Sub });
        }
        Some(())
    }
    fn product(&mut self, d: usize) -> Option<()> {
        self.factor(d)?;
        while let c @ (b'*' | b'/') = self.peek() {
            self.i += 1;
            self.factor(d)?;
            self.out.push(if c == b'*' { Op::Mul } else { Op::Div });
        }
        Some(())
    }
    fn factor(&mut self, d: usize) -> Option<()> {
        if d > MAX_DEPTH {
            return None;
        }
        match self.peek() {
            b'-' => {
                self.i += 1;
                self.factor(d + 1)?;
                self.out.push(Op::Neg);
            }
            b'+' => {
                self.i += 1;
                self.factor(d + 1)?;
            }
            _ => {
                self.atom(d)?;
                if self.peek() == b'^' {
                    self.i += 1;
                    self.factor(d + 1)?;
                    self.out.push(Op::Pow);
                }
            }
        }
        Some(())
    }
    fn close(&mut self) -> Option<()> {
        (self.peek() == b')').then(|| self.i += 1)
    }
    fn atom(&mut self, d: usize) -> Option<()> {
        let c = self.peek();
        let b = self.i;
        match c {
            b'(' => {
                self.i += 1;
                self.sum(d + 1)?;
                self.close()?;
            }
            b'$' => {
                self.i += 1;
                self.out.push(Op::T);
            }
            b'0'..=b'9' | b'.' => {
                while let Some(c) = self.s.get(self.i) {
                    let exponent = matches!(c, b'e' | b'E') && self.s.get(self.i + 1).is_some_and(|x| x.is_ascii_digit() || matches!(x, b'-' | b'+'));
                    let sign = matches!(c, b'-' | b'+') && matches!(self.s[self.i - 1], b'e' | b'E') && self.i > b;
                    if !(c.is_ascii_digit() || *c == b'.' || exponent || sign) {
                        break;
                    }
                    self.i += 1;
                }
                let v: f32 = std::str::from_utf8(&self.s[b..self.i]).ok()?.parse().ok()?;
                self.out.push(Op::Num(v));
            }
            b'#' | b'a'..=b'z' | b'A'..=b'Z' => {
                self.i += 1;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') {
                    self.i += 1;
                }
                let n = std::str::from_utf8(&self.s[b..self.i]).ok()?.trim_start_matches('#').to_ascii_lowercase();
                match n.as_str() {
                    "ppt_x" | "x" => self.out.push(Op::X),
                    "ppt_y" | "y" => self.out.push(Op::Y),
                    "ppt_w" | "width" => self.out.push(Op::W),
                    "ppt_h" | "height" => self.out.push(Op::H),
                    "pi" => self.out.push(Op::Num(std::f32::consts::PI)),
                    "e" => self.out.push(Op::Num(std::f32::consts::E)),
                    _ => {
                        let f = FUNCTIONS.iter().find(|f| **f == n)?;
                        if self.peek() != b'(' {
                            return None;
                        }
                        self.i += 1;
                        self.sum(d + 1)?;
                        if matches!(*f, "min" | "max") {
                            if self.peek() != b',' {
                                return None;
                            }
                            self.i += 1;
                            self.sum(d + 1)?;
                        }
                        self.close()?;
                        self.out.push(Op::Fun(f));
                    }
                }
            }
            _ => return None,
        }
        Some(())
    }
}

impl Formula {
    pub fn number(v: f32) -> Formula {
        Formula(vec![Op::Num(v)])
    }
    /// `None` if it is not a formula these animations use.
    pub fn parse(s: &str) -> Option<Formula> {
        if s.len() > MAX_LEN {
            return None;
        }
        let mut p = Parser { s: s.as_bytes(), i: 0, out: vec![] };
        p.sum(0)?;
        (p.peek() == 0 && p.i >= p.s.len()).then_some(Formula(p.out))
    }
    pub fn eval(&self, v: &Vars) -> f32 {
        let mut st: Vec<f32> = Vec::with_capacity(8);
        for o in &self.0 {
            let r = match o {
                Op::Num(n) => *n,
                Op::X => v.x,
                Op::Y => v.y,
                Op::W => v.w,
                Op::H => v.h,
                Op::T => v.t,
                Op::Neg => -st.pop().unwrap_or(0.),
                Op::Fun(f) => {
                    let a = st.pop().unwrap_or(0.);
                    match *f {
                        "abs" => a.abs(),
                        "acos" => a.acos(),
                        "asin" => a.asin(),
                        "atan" => a.atan(),
                        "ceil" => a.ceil(),
                        "cos" => a.cos(),
                        "exp" => a.exp(),
                        "floor" => a.floor(),
                        "log" => a.ln(),
                        "sin" => a.sin(),
                        "sqrt" => a.sqrt(),
                        "tan" => a.tan(),
                        // The same in every frame.
                        "rand" => a / 2.,
                        "min" => st.pop().unwrap_or(0.).min(a),
                        _ => st.pop().unwrap_or(0.).max(a),
                    }
                }
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Pow => {
                    let b = st.pop().unwrap_or(0.);
                    let a = st.pop().unwrap_or(0.);
                    match o {
                        Op::Add => a + b,
                        Op::Sub => a - b,
                        Op::Mul => a * b,
                        Op::Div => a / b,
                        _ => a.powf(b),
                    }
                }
            };
            st.push(r);
        }
        let r = st.pop().unwrap_or(0.);
        if r.is_finite() { r.clamp(-1e4, 1e4) } else { 0. }
    }
}
