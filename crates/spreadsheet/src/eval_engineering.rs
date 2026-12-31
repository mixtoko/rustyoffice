//! Engineering: unit conversion, complex numbers, Bessel functions, bases, bits and the
//! error function.
use super::more::erfc;
use super::*;
use std::f64::consts::{FRAC_PI_4, PI};

/// Units by kind: name, value in the base unit of its kind, and whether it takes prefixes.
/// The values are the exact definitions (LibreOffice rounds some of them).
const UNITS: &[(char, &str)] = &[
    (
        'm', // grams
        "g 1 p;sg 14593.902937206;lbm 453.59237;u 1.6605390666e-24 p;ozm 28.349523125;stone 6350.29318;ton 907184.74;grain 0.06479891;pweight 1.55517384;\
         cwt 45359.237;shweight 45359.237;uk_cwt 50802.34544;lcwt 50802.34544;hweight 50802.34544;uk_ton 1016046.9088;LTON 1016046.9088;brton 1016046.9088",
    ),
    (
        'l', // metres
        "m 1 p;mi 1609.344;Nmi 1852;in 0.0254;ft 0.3048;yd 0.9144;ang 1e-10 p;Pica 0.00035277777777777778;Picapt 0.00035277777777777778;picapt 0.00035277777777777778;\
         pica 0.0042333333333333333;ell 1.143;parsec 30856775814913673 p;pc 30856775814913673 p;lightyear 9460730472580800 p;ly 9460730472580800 p;survey_mi 1609.3472186944374",
    ),
    ('t', "yr 31557600;day 86400;d 86400;hr 3600;mn 60;min 60;sec 1 p;s 1 p"),
    ('p', "Pa 1 p;p 1 p;atm 101325 p;at 101325 p;mmHg 133.322387415 p;Torr 133.32236842105263;psi 6894.7572931683613"),
    ('f', "N 1 p;dyn 1e-5 p;dy 1e-5 p;lbf 4.4482216152605;pond 0.00980665 p"),
    (
        'e',
        "J 1 p;e 1e-7 p;c 4.184 p;cal 4.1868 p;eV 1.602176634e-19 p;ev 1.602176634e-19 p;HPh 2684519.5376961727;hh 2684519.5376961727;Wh 3600 p;wh 3600 p;flb 1.3558179483314004;\
         BTU 1055.05585262;btu 1055.05585262",
    ),
    ('w', "W 1 p;w 1 p;HP 745.69987158227022;h 745.69987158227022;PS 735.49875"),
    ('g', "T 1 p;ga 0.0001 p"),
    ('k', "C 1;cel 1;F 0.55555555555555556;fah 0.55555555555555556;K 1 p;kel 1 p;Rank 0.55555555555555556;Reau 1.25"),
    (
        'v', // litres
        "tsp 0.00492892159375;tspm 0.005;tbs 0.01478676478125;oz 0.0295735295625;cup 0.2365882365;pt 0.473176473;us_pt 0.473176473;uk_pt 0.56826125;qt 0.946352946;uk_qt 1.1365225;\
         gal 3.785411784;uk_gal 4.54609;l 1 p;L 1 p;lt 1 p;m3 1000 p;mi3 4168181825440.579584;Nmi3 6352182208000;in3 0.016387064;ft3 28.316846592;yd3 764.554857984;ang3 1e-27 p;\
         Pica3 4.3903999507887517e-8;Picapt3 4.3903999507887517e-8;picapt3 4.3903999507887517e-8;pica3 0.0000758659259259259;ly3 8.4678666462371486e50;barrel 158.987294928;\
         bushel 35.23907016688;regton 2831.6846592;GRT 2831.6846592;MTON 1132.67386368;Schooner 0.425;Middy 0.285;Glass 0.2;Sixpack 2;Humpen 0.5",
    ),
    (
        'a', // square metres
        "m2 1 p;mi2 2589988.110336;Nmi2 3429904;in2 0.00064516;ft2 0.09290304;yd2 0.83612736;ang2 1e-20 p;Pica2 1.2445216049382716e-7;Picapt2 1.2445216049382716e-7;\
         picapt2 1.2445216049382716e-7;pica2 0.000017921111111111111;Morgen 2500;ar 100 p;uk_acre 4046.8564224;acre 4046.8564224;us_acre 4046.8726098742516;ha 10000;ly2 8.9505421074818927e31",
    ),
    ('s', "m/s 1 p;m/sec 1 p;m/h 0.00027777777777777778 p;m/hr 0.00027777777777777778 p;mph 0.44704;kn 0.51444444444444444;admkn 0.51477333333333333"),
    ('i', "bit 1 p;byte 8 p"),
];

/// Kind of a unit and its value in the base one.
fn unit(t: &str) -> Option<(char, f64, &'static str)> {
    let t = match t.rfind('^') {
        Some(i) if i > 0 && i + 2 == t.len() => format!("{}{}", &t[..i], &t[i + 1..]),
        _ => t.to_string(),
    };
    let mut partial = None;
    for (kind, list) in UNITS {
        for u in list.split(';') {
            let mut p = u.split(' ');
            let (name, value) = (p.next()?, p.next()?);
            // Reading the number of each one is what takes long, and nearly none is the one.
            if !t.ends_with(name) {
                continue;
            }
            let value = value.parse::<f64>().ok()?;
            // The exact name wins over any with a prefix.
            if name == t {
                return Some((*kind, value, name));
            }
            if p.next().is_none() {
                continue;
            }
            let Some(prefix) = t.strip_suffix(name) else { continue };
            let mut e = match prefix {
                "y" => -24,
                "z" => -21,
                "a" => -18,
                "f" => -15,
                "p" => -12,
                "n" => -9,
                "u" => -6,
                "m" => -3,
                "c" => -2,
                "d" => -1,
                "da" | "e" => 1,
                "h" => 2,
                "k" => 3,
                "M" => 6,
                "G" => 9,
                "T" => 12,
                "P" => 15,
                "E" => 18,
                "Z" => 21,
                "Y" => 24,
                x if *kind == 'i' => {
                    let Some(k) = ["ki", "Mi", "Gi", "Ti", "Pi", "Ei", "Zi", "Yi"].iter().position(|y| *y == x) else { continue };
                    partial = Some((*kind, value * 1024f64.powi(k as i32 + 1), name));
                    continue;
                }
                _ => continue,
            };
            // «cm3» is a cube one centimetre wide.
            if let Some(d) = name.chars().last().and_then(|c| c.to_digit(10)) {
                e *= d as i32;
            }
            partial = Some((*kind, if e < 0 { value / 10f64.powi(-e) } else { value * 10f64.powi(e) }, name));
        }
    }
    partial
}
fn convert(x: f64, from: &str, to: &str) -> Option<f64> {
    let (a, b) = (unit(from)?, unit(to)?);
    if a.0 != b.0 {
        return None;
    }
    if from == to {
        return Some(x);
    }
    if a.0 == 'k' {
        // Where each scale has its zero, in kelvins.
        let zero = |n: &str| match n {
            "C" | "cel" | "Reau" => 273.15,
            "F" | "fah" => 459.67 / 1.8,
            _ => 0.,
        };
        let kelvin = x * a.1 + zero(a.2);
        let r = (kelvin - zero(b.2)) / b.1;
        // The zeros are far away: what is left of subtracting them is not a result.
        return Some(if r.abs() < 1e-12 * kelvin.abs() { 0. } else { r });
    }
    Some(x * (a.1 / b.1))
}

/// Complex number: real part, imaginary part.
type C = (f64, f64);
fn c_mul(a: C, b: C) -> C {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}
fn c_div(a: C, b: C) -> C {
    // Smith: without squaring, so nothing overflows.
    if b.0.abs() >= b.1.abs() {
        let r = b.1 / b.0;
        let d = b.0 + b.1 * r;
        ((a.0 + a.1 * r) / d, (a.1 - a.0 * r) / d)
    } else {
        let r = b.0 / b.1;
        let d = b.0 * r + b.1;
        ((a.0 * r + a.1) / d, (a.1 * r - a.0) / d)
    }
}
fn c_ln(z: C) -> C {
    (z.0.hypot(z.1).ln(), z.1.atan2(z.0))
}
fn c_exp(z: C) -> C {
    let r = z.0.exp();
    if z.1 == 0. { (r, 0.) } else { (r * z.1.cos(), r * z.1.sin()) }
}
fn c_sin(z: C) -> C {
    (z.0.sin() * z.1.cosh(), z.0.cos() * z.1.sinh())
}
fn c_cos(z: C) -> C {
    (z.0.cos() * z.1.cosh(), -z.0.sin() * z.1.sinh())
}
fn c_sinh(z: C) -> C {
    (z.0.sinh() * z.1.cos(), z.0.cosh() * z.1.sin())
}
fn c_cosh(z: C) -> C {
    (z.0.cosh() * z.1.cos(), z.0.sinh() * z.1.sin())
}
fn c_tan(z: C) -> C {
    // By the double angle: big imaginary parts do not overflow into nothing.
    if z.1.abs() > 20. {
        return (0., z.1.signum());
    }
    let d = (2. * z.0).cos() + (2. * z.1).cosh();
    ((2. * z.0).sin() / d, (2. * z.1).sinh() / d)
}
fn c_sqrt(z: C) -> C {
    if z == (0., 0.) {
        return z;
    }
    let m = ((z.0.hypot(z.1) + z.0.abs()) / 2.).sqrt();
    let o = z.1 / (2. * m);
    if z.0 >= 0. { (m, o) } else { (o.abs(), if z.1 < 0. { -m } else { m }) }
}
fn c_pow(z: C, p: f64) -> C {
    // Whole powers by squaring: (1+i)^2 is exactly 2i.
    if p.fract() == 0. && p.abs() <= 1024. {
        let (mut r, mut b, mut k) = ((1., 0.), z, p.abs() as u32);
        while k > 0 {
            if k & 1 == 1 {
                r = c_mul(r, b);
            }
            b = c_mul(b, b);
            k >>= 1;
        }
        return if p < 0. { c_div((1., 0.), r) } else { r };
    }
    let l = c_ln(z);
    c_exp((l.0 * p, l.1 * p))
}

/// `3+4i`, `-i`, `2,5j`: the number and its letter, if it says any.
fn read_complex(t: &str) -> Option<(C, Option<char>)> {
    let t = t.trim().replace(',', ".");
    if t.is_empty() {
        return None;
    }
    let Some(letter) = t.chars().last().filter(|c| matches!(c, 'i' | 'j')) else { return Some(((super::number(&t)?, 0.), None)) };
    let t = &t[..t.len() - 1];
    // The sign that starts the imaginary part, which is not that of an exponent.
    let b = t.as_bytes();
    let cut = (1..b.len()).rev().find(|i| matches!(b[*i], b'+' | b'-') && !matches!(b[i - 1], b'e' | b'E')).unwrap_or(0);
    let im = match &t[cut..] {
        "" | "+" => 1.,
        "-" => -1.,
        x => super::number(x)?,
    };
    Some(((if cut == 0 { 0. } else { super::number(&t[..cut])? }, im), Some(letter)))
}
fn write_complex(z: C, letter: char) -> R {
    if !z.0.is_finite() || !z.1.is_finite() {
        return Err(NUM);
    }
    let g = |x: f64| ooxml::format::general(x, 15);
    let im = match z.1 {
        x if x == 0. => return Ok(Txt(g(z.0))),
        1. => String::new(),
        -1. => "-".into(),
        x => g(x),
    };
    Ok(Txt(if z.0 == 0. { format!("{im}{letter}") } else { format!("{}{}{im}{letter}", g(z.0), if z.1 > 0. { "+" } else { "" }) }))
}

const GAMMA: f64 = std::f64::consts::EULER_GAMMA;
/// Values of J of orders 0 to `top`, by downward recurrence.
fn bessel_j_all(x: f64, top: usize) -> Vec<f64> {
    let far = (top as f64).max(x);
    let start = ((far + (60. * far).sqrt() + 30.) as usize) | 1;
    let mut r = vec![0.; top + 1];
    let (mut next, mut now, mut s) = (0f64, 1e-300f64, 0f64);
    for k in (0..=start).rev() {
        // `now` is the one of order k.
        if k <= top {
            r[k] = now;
        }
        if k % 2 == 0 {
            s += if k == 0 { now } else { 2. * now };
        }
        if k == 0 {
            break;
        }
        (next, now) = (now, 2. * k as f64 / x * now - next);
        if now.abs() > 1e250 {
            next *= 1e-250;
            now *= 1e-250;
            s *= 1e-250;
            r.iter_mut().for_each(|v| *v *= 1e-250);
        }
    }
    r.iter_mut().for_each(|v| *v /= s);
    r
}
/// J and Y for big `x`, by Hankel's expansion.
fn bessel_far(x: f64, n: f64) -> (f64, f64) {
    let (mut p, mut q, mut t) = (1., 0., 1f64);
    let mu = 4. * n * n;
    for k in 1..200 {
        let new = t * (mu - (2. * k as f64 - 1.).powi(2)) / (k as f64 * 8. * x);
        if new.abs() >= t.abs() && k as f64 > n || new.abs() < 1e-17 {
            break;
        }
        t = new;
        match k % 4 {
            1 => q += t,
            2 => p -= t,
            3 => q -= t,
            _ => p += t,
        }
    }
    // Reducing the order first keeps the digits of the angle.
    let (s, c) = x.sin_cos();
    let a = n * PI / 2. + FRAC_PI_4;
    let (sa, ca) = a.sin_cos();
    let (cos, sin) = (c * ca + s * sa, s * ca - c * sa);
    let k = (2. / (PI * x)).sqrt();
    (k * (p * cos - q * sin), k * (p * sin + q * cos))
}
fn bessel_j(x: f64, n: usize) -> f64 {
    let sign = if x < 0. && n % 2 == 1 { -1. } else { 1. };
    let x = x.abs();
    let nf = n as f64;
    if x == 0. {
        return (n == 0) as u8 as f64;
    }
    sign * if x * x / 4. < nf + 1. {
        // The series, whose terms only get smaller.
        let mut t = (1..=n).fold(1., |t, k| t * (x / 2.) / k as f64);
        let mut s = t;
        let mut k = 0.;
        while t.abs() > 1e-17 * s.abs() {
            k += 1.;
            t *= -x * x / 4. / (k * (k + nf));
            s += t;
        }
        s
    } else if x > 30f64.max(nf * nf) {
        bessel_far(x, nf).0
    } else {
        bessel_j_all(x, n)[n]
    }
}
fn bessel_y(x: f64, n: usize) -> f64 {
    let (y0, y1) = if x > 30. {
        (bessel_far(x, 0.).1, bessel_far(x, 1.).1)
    } else {
        // Neumann's series over the J.
        let j = bessel_j_all(x, 90);
        let l = (x / 2.).ln() + GAMMA;
        let (mut a, mut b) = (0., 0.);
        for k in (1..44).rev() {
            let s = if k % 2 == 0 { 1. } else { -1. };
            a += s * j[2 * k] / k as f64;
            b += s * (2 * k + 1) as f64 / (k * (k + 1)) as f64 * j[2 * k + 1];
        }
        (2. / PI * l * j[0] - 4. / PI * a, -2. / (PI * x) * j[0] + 2. / PI * (l - 1.) * j[1] - 2. / PI * b)
    };
    upwards(y0, y1, n, |k, a, b| 2. * k / x * b - a)
}
fn bessel_i(x: f64, n: usize) -> f64 {
    let mut t = (1..=n).fold(1., |t, k| t * (x / 2.) / k as f64);
    let mut s = t;
    let mut k = 0.;
    while t.abs() > 1e-17 * s.abs() && k < 1e5 {
        k += 1.;
        t *= x * x / 4. / (k * (k + n as f64));
        s += t;
    }
    s
}
fn bessel_k(x: f64, n: usize) -> f64 {
    // The integral of exp(-x·cosh t)·cosh(nt), which the trapezoid rule gets to the last digit.
    let f = |n: f64| {
        let h = 1. / 32.;
        let mut s = 0.5;
        let mut i = 1.;
        loop {
            let t: f64 = i * h;
            let y = (-2. * x * (t / 2.).sinh().powi(2)).exp() * (n * t).cosh();
            s += y;
            if y < 1e-18 * s {
                return s * h * (-x).exp();
            }
            i += 1.;
        }
    };
    upwards(f(0.), f(1.), n, |k, a, b| a + 2. * k / x * b)
}
/// The value of order `n` from those of 0 and 1.
fn upwards(v0: f64, v1: f64, n: usize, step: impl Fn(f64, f64, f64) -> f64) -> f64 {
    if n == 0 {
        return v0;
    }
    let (mut a, mut b) = (v0, v1);
    for k in 1..n {
        (a, b) = (b, step(k as f64, a, b));
        if !b.is_finite() {
            break;
        }
    }
    b
}

/// Error function: near zero, without subtracting from one.
fn erf(x: f64) -> f64 {
    if x.abs() > 0.5 {
        return 1. - erfc(x);
    }
    let (mut t, mut s, mut k) = (x, x, 0.);
    while t.abs() > 1e-18 * s.abs() {
        k += 1.;
        t *= -x * x / k;
        s += t / (2. * k + 1.);
    }
    2. / PI.sqrt() * s
}

/// What one euro was worth, and the decimals of each currency.
const EURO: &[(&str, f64, f64)] = &[
    ("EUR", 1., 2.),
    ("ATS", 13.7603, 2.),
    ("BEF", 40.3399, 0.),
    ("BGN", 1.95583, 2.),
    ("CYP", 0.585274, 2.),
    ("DEM", 1.95583, 2.),
    ("EEK", 15.6466, 2.),
    ("ESP", 166.386, 0.),
    ("FIM", 5.94573, 2.),
    ("FRF", 6.55957, 2.),
    ("GRD", 340.75, 2.),
    ("HRK", 7.5345, 2.),
    ("IEP", 0.787564, 2.),
    ("ITL", 1936.27, 0.),
    ("LTL", 3.4528, 2.),
    ("LUF", 40.3399, 0.),
    ("LVL", 0.702804, 2.),
    ("MTL", 0.4293, 2.),
    ("NLG", 2.20371, 2.),
    ("PTE", 200.482, 2.),
    ("SIT", 239.64, 2.),
    ("SKK", 30.126, 2.),
];

impl<'a> Ctx<'a> {
    fn complex(&self, v: &Value) -> Result<(C, Option<char>), u8> {
        match v {
            Error(e) => Err(*e),
            Txt(t) => read_complex(t).ok_or(NUM),
            Log(_) => Err(VALUE),
            v => Ok(((v.num().unwrap_or(0.), 0.), None)),
        }
    }
    pub(super) fn engineering_scalar(&self, n: &str, v: &[Value]) -> Option<R> {
        let num = |i: usize| self.number(v.get(i).unwrap_or(&Empty));
        let has = |i: usize| v.len() > i && v[i] != Empty;
        let txt = |i: usize| v.get(i).map(Value::txt).unwrap_or_default();
        let o = |x: f64| if x.is_finite() { Ok(Num(x)) } else { Err(NUM) };
        Some((|| match n {
            "CONVERT" => {
                let x = num(0)?;
                o(convert(x, &txt(1), &txt(2)).ok_or(ND)?)
            }
            "EUROCONVERT" => {
                let x = num(0)?;
                let find = |i: usize| EURO.iter().find(|e| e.0.eq_ignore_ascii_case(&txt(i))).ok_or(VALUE);
                let (a, b) = (find(1)?, find(2)?);
                let digits = if has(4) { Some(num(4)?.floor()) } else { None };
                if digits.is_some_and(|d| d < 3.) {
                    return Err(VALUE);
                }
                if a.0 == b.0 {
                    return o(x);
                }
                let euros = if a.0 == "EUR" { x } else { x / a.1 };
                let euros = digits.filter(|_| a.0 != "EUR").map_or(euros, |d| round(euros, d, 0));
                let r = euros * b.1;
                o(if has(3) && v[3].as_bool() { r } else { round(r, b.2, 0) })
            }
            "BIN2OCT" | "BIN2HEX" | "OCT2BIN" | "OCT2HEX" | "HEX2BIN" | "HEX2OCT" => {
                let x = self.extra_scalar(&format!("{}DEC", &n[..4]), &v[..1])?;
                let mut args = vec![x];
                args.extend(v.get(1).cloned());
                self.extra_scalar(&format!("DEC2{}", &n[4..]), &args)
            }
            "BITAND" | "BITOR" | "BITXOR" | "BITLSHIFT" | "BITRSHIFT" => {
                const TOP: f64 = 281_474_976_710_656.;
                let (a, b) = (num(0)?, num(1)?);
                if !(0. ..TOP).contains(&a) || a.fract() != 0. || b.fract() != 0. && !n.contains("SHIFT") {
                    return Err(NUM);
                }
                if n.contains("SHIFT") {
                    let b = b.trunc() * if n == "BITLSHIFT" { 1. } else { -1. };
                    if b.abs() > 53. {
                        return Err(NUM);
                    }
                    let r = (a * 2f64.powi(b as i32)).floor();
                    return if r < TOP { o(r) } else { Err(NUM) };
                }
                if !(0. ..TOP).contains(&b) {
                    return Err(NUM);
                }
                let (a, b) = (a as u64, b as u64);
                o(match n {
                    "BITAND" => a & b,
                    "BITOR" => a | b,
                    _ => a ^ b,
                } as f64)
            }
            "DELTA" => o((num(0)? == if has(1) { num(1)? } else { 0. }) as u8 as f64),
            "GESTEP" => o((num(0)? >= if has(1) { num(1)? } else { 0. }) as u8 as f64),
            "ERF" => {
                let a = erf(num(0)?);
                if v.len() < 2 {
                    return o(a);
                }
                let (x, y) = (num(0)?, num(1)?);
                // Both far on the same side: the difference of the tails.
                o(if x > 0.5 && y > 0.5 { erfc(x) - erfc(y) } else { erf(y) - a })
            }
            "ERF.PRECISE" => o(erf(num(0)?)),
            "ERFC" | "ERFC.PRECISE" => {
                let x = num(0)?;
                o(if x.abs() < 0.5 { 1. - erf(x) } else { erfc(x) })
            }
            "BESSELI" | "BESSELJ" | "BESSELK" | "BESSELY" => {
                let (x, k) = (num(0)?, num(1)?.trunc());
                if !(0. ..=100_000.).contains(&k) || matches!(n, "BESSELK" | "BESSELY") && x <= 0. {
                    return Err(NUM);
                }
                let k = k as usize;
                o(match n {
                    "BESSELI" => bessel_i(x, k),
                    "BESSELJ" => bessel_j(x, k),
                    "BESSELK" => bessel_k(x, k),
                    _ => bessel_y(x, k),
                })
            }
            "COMPLEX" => {
                let letter = match txt(2).as_str() {
                    "" | "i" => 'i',
                    "j" => 'j',
                    _ => return Err(VALUE),
                };
                write_complex((num(0)?, num(1)?), letter)
            }
            "IMABS" | "IMAGINARY" | "IMREAL" | "IMARGUMENT" => {
                let z = self.complex(&v[0])?.0;
                o(match n {
                    "IMABS" => z.0.hypot(z.1),
                    "IMAGINARY" => z.1,
                    "IMREAL" => z.0,
                    _ if z == (0., 0.) => return Err(DIV0),
                    _ => z.1.atan2(z.0),
                })
            }
            "IMSUB" | "IMDIV" => {
                let ((a, la), (b, lb)) = (self.complex(&v[0])?, self.complex(&v[1])?);
                if la.is_some() && lb.is_some() && la != lb {
                    return Err(VALUE);
                }
                if n == "IMDIV" && b == (0., 0.) {
                    return Err(NUM);
                }
                write_complex(if n == "IMSUB" { (a.0 - b.0, a.1 - b.1) } else { c_div(a, b) }, la.or(lb).unwrap_or('i'))
            }
            "IMPOWER" => {
                let ((z, l), p) = (self.complex(&v[0])?, num(1)?);
                if z == (0., 0.) {
                    return if p <= 0. { Err(NUM) } else { write_complex(z, 'i') };
                }
                write_complex(c_pow(z, p), l.unwrap_or('i'))
            }
            "IMCONJUGATE" | "IMCOS" | "IMCOSH" | "IMCOT" | "IMCSC" | "IMCSCH" | "IMEXP" | "IMLN" | "IMLOG10" | "IMLOG2" | "IMSEC" | "IMSECH" | "IMSIN" | "IMSINH" | "IMSQRT" | "IMTAN" => {
                let (z, l) = self.complex(&v[0])?;
                let inverse = |z: C| if z == (0., 0.) { Err(NUM) } else { Ok(c_div((1., 0.), z)) };
                let log = |b: f64| if z == (0., 0.) { Err(NUM) } else { Ok((c_ln(z).0 / b, c_ln(z).1 / b)) };
                let r = match n {
                    "IMCONJUGATE" => (z.0, -z.1),
                    "IMCOS" => c_cos(z),
                    "IMCOSH" => c_cosh(z),
                    "IMSIN" => c_sin(z),
                    "IMSINH" => c_sinh(z),
                    "IMTAN" => c_tan(z),
                    "IMCOT" => inverse(c_tan(z))?,
                    "IMCSC" => inverse(c_sin(z))?,
                    "IMCSCH" => inverse(c_sinh(z))?,
                    "IMSEC" => inverse(c_cos(z))?,
                    "IMSECH" => inverse(c_cosh(z))?,
                    "IMEXP" => c_exp(z),
                    "IMSQRT" => c_sqrt(z),
                    "IMLN" => log(1.)?,
                    "IMLOG10" => log(std::f64::consts::LN_10)?,
                    _ => log(std::f64::consts::LN_2)?,
                };
                write_complex(r, l.unwrap_or('i'))
            }
            _ => Err(u8::MAX),
        })())
        .filter(|r| *r != Err(u8::MAX))
    }
    /// IMSUM and IMPRODUCT, over lists and ranges.
    pub(super) fn complex_total(&self, n: &str, a: &[Expr]) -> R {
        let mut r = if n == "IMSUM" { (0., 0.) } else { (1., 0.) };
        let (mut letter, mut any) = (None, false);
        for (x, direct) in self.values(a) {
            if x == Empty || !direct && x == Txt(String::new()) {
                continue;
            }
            let (z, l) = self.complex(&x)?;
            if l.is_some() && letter.is_some() && l != letter {
                return Err(VALUE);
            }
            letter = letter.or(l);
            any = true;
            r = if n == "IMSUM" { (r.0 + z.0, r.1 + z.1) } else { c_mul(r, z) };
        }
        write_complex(if any { r } else { (0., 0.) }, letter.unwrap_or('i'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-13 * b.abs().max(1e-300), "{a} {b}");
    }
    #[test]
    fn bessel_known_values() {
        near(bessel_j(1.9, 2), 0.329_925_727_692_387_2);
        near(bessel_j(1., 0), 0.765_197_686_557_966_6);
        near(bessel_j(-2.5, 1), -0.497_094_102_464_274);
        near(bessel_y(2.5, 1), 0.145_918_137_966_785_8);
        near(bessel_y(1., 0), 0.088_256_964_215_676_96);
        near(bessel_i(1.5, 1), 0.981_666_428_577_907_6);
        near(bessel_k(1.5, 1), 0.277_387_800_456_843_8);
        near(bessel_k(1., 0), 0.421_024_438_240_708_3);
        // Both sides of each change of method agree.
        for (x, n) in [(29.9, 0), (30.1, 0), (29.9, 1), (30.1, 1)] {
            let (j, y) = bessel_far(x, n as f64);
            assert!((j - bessel_j_all(x, 1)[n]).abs() < 1e-13 && (n > 0 || (y - bessel_y(x, 0)).abs() < 1e-12));
        }
    }
    #[test]
    fn units() {
        let c = |x, a, b| convert(x, a, b).unwrap();
        near(c(1., "lbm", "kg"), 0.45359237);
        near(c(68., "F", "C"), 20.);
        near(c(0., "C", "F"), 32.);
        near(c(1., "cm3", "mm3"), 1000.);
        near(c(1., "cm^2", "mm2"), 100.);
        near(c(1., "Mibyte", "kbit"), 8388.608);
        near(c(1., "ft", "in"), 12.);
        near(c(1., "mmHg", "Pa"), 133.322387415);
        near(c(2., "dam", "m"), 20.);
        assert!(convert(1., "ft", "sec").is_none() && convert(1., "xx", "m").is_none() && convert(1., "", "m").is_none());
    }
    #[test]
    fn complex_text() {
        assert_eq!(read_complex("3-4i"), Some(((3., -4.), Some('i'))));
        assert_eq!(read_complex("-j"), Some(((0., -1.), Some('j'))));
        assert_eq!(read_complex("1e-3+2E+2i"), Some(((0.001, 200.), Some('i'))));
        assert_eq!(read_complex("7"), Some(((7., 0.), None)));
        assert!(read_complex("a").is_none() && read_complex("").is_none() && read_complex("1+2").is_none() && read_complex("é").is_none());
        assert_eq!(write_complex((0., -1.), 'i'), Ok(Txt("-i".into())));
        assert_eq!(write_complex((2., 1.), 'j'), Ok(Txt("2+j".into())));
        assert_eq!(write_complex(c_pow((1., 1.), 2.), 'i'), Ok(Txt("2i".into())));
    }
    #[test]
    fn error_function() {
        near(erf(0.1), 0.112_462_916_018_284_9);
        near(erf(1.), 0.842_700_792_949_714_9);
        near(erf(-1.), -0.842_700_792_949_714_9);
    }
}
