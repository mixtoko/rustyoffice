//! Colour spaces and functions (ISO 32000-2, 8.6 and 7.10), reduced to what a drawing needs:
//! one RGB colour for each colour that is set, and a middle colour for shadings.
use crate::file::File;
use crate::object::{Dict, Obj};

#[derive(Clone, Debug)]
pub enum Space {
    Gray,
    Rgb,
    Cmyk,
    Lab,
    Indexed { base: Box<Space>, hival: usize, lut: Vec<u8> },
    /// Separation and DeviceN: `n` tints through a function to an alternate space.
    Tint { n: usize, alt: Box<Space>, func: Option<Function> },
    Pattern,
}

#[derive(Clone, Debug)]
pub enum Function {
    Exponential { c0: Vec<f64>, c1: Vec<f64>, n: f64, domain: [f64; 2] },
    Stitching { parts: Vec<Function>, bounds: Vec<f64>, encode: Vec<f64>, domain: [f64; 2] },
    Sampled { samples: Vec<f64>, size: usize, outputs: usize, domain: [f64; 2], range: Vec<f64> },
}

pub fn nums(o: Option<&Obj>, f: &File) -> Vec<f64> {
    o.map(|x| f.resolve(x)).and_then(|a| a.as_array().map(|a| a.iter().take(256).map(|x| f.resolve(x).as_f64().unwrap_or(0.)).collect())).unwrap_or_default()
}

impl Function {
    pub fn load(f: &File, o: &Obj, depth: usize) -> Option<Function> {
        if depth > 8 {
            return None;
        }
        let original = o;
        let o = f.resolve(o);
        let d = o.as_dict()?;
        let dom = nums(d.get(b"Domain"), f);
        let domain = if dom.len() >= 2 { [dom[0], dom[1]] } else { [0., 1.] };
        match d.get(b"FunctionType").and_then(|x| x.as_i64())? {
            2 => {
                let c0 = nums(d.get(b"C0"), f);
                let c1 = nums(d.get(b"C1"), f);
                Some(Function::Exponential { c0: if c0.is_empty() { vec![0.] } else { c0 }, c1: if c1.is_empty() { vec![1.] } else { c1 }, n: d.get(b"N").and_then(|x| x.as_f64()).unwrap_or(1.), domain })
            }
            3 => {
                let parts: Vec<Function> = d.get(b"Functions").map(|x| f.resolve(x)).and_then(|a| a.as_array().map(|a| a.iter().take(64).filter_map(|x| Function::load(f, x, depth + 1)).collect()))?;
                Some(Function::Stitching { parts, bounds: nums(d.get(b"Bounds"), f), encode: nums(d.get(b"Encode"), f), domain })
            }
            0 => {
                o.as_stream()?;
                let size = nums(d.get(b"Size"), f);
                let bps = d.get(b"BitsPerSample").and_then(|x| x.as_i64()).unwrap_or(8);
                let range = nums(d.get(b"Range"), f);
                let outputs = range.len() / 2;
                // Only functions of one input.
                if size.len() != 1 || outputs == 0 || !matches!(bps, 8 | 16) {
                    return None;
                }
                let n = (size[0] as usize).clamp(1, 1 << 16);
                let data = f.decode_shared(original)?;
                let step = bps as usize / 8;
                let max = if bps == 8 { 255. } else { 65535. };
                let samples: Vec<f64> = data.chunks_exact(step).take(n * outputs).map(|c| if step == 1 { c[0] as f64 } else { u16::from_be_bytes([c[0], c[1]]) as f64 } / max).collect();
                if samples.len() < n * outputs {
                    return None;
                }
                Some(Function::Sampled { samples, size: n, outputs, domain, range })
            }
            _ => None,
        }
    }
    pub fn eval(&self, x: f64, depth: usize) -> Vec<f64> {
        match self {
            Function::Exponential { c0, c1, n, domain } => {
                let x = x.max(domain[0]).min(domain[1]);
                let t = if *n == 1. { x } else { x.max(0.).powf(*n) };
                c0.iter().zip(c1.iter().chain(std::iter::repeat(&1.))).map(|(a, b)| a + t * (b - a)).collect()
            }
            Function::Stitching { parts, bounds, encode, domain } => {
                if parts.is_empty() || depth > 8 {
                    return vec![0.];
                }
                let x = x.max(domain[0]).min(domain[1]);
                let k = bounds.iter().take_while(|b| x >= **b).count().min(parts.len() - 1);
                let lo = if k == 0 { domain[0] } else { bounds.get(k - 1).copied().unwrap_or(domain[0]) };
                let hi = bounds.get(k).copied().unwrap_or(domain[1]);
                let (e0, e1) = (encode.get(2 * k).copied().unwrap_or(0.), encode.get(2 * k + 1).copied().unwrap_or(1.));
                let t = if hi > lo { e0 + (x - lo) / (hi - lo) * (e1 - e0) } else { e0 };
                parts[k].eval(t, depth + 1)
            }
            Function::Sampled { samples, size, outputs, domain, range } => {
                let x = x.max(domain[0]).min(domain[1]);
                let t = if domain[1] > domain[0] { (x - domain[0]) / (domain[1] - domain[0]) } else { 0. };
                let t = if t.is_finite() { t.clamp(0., 1.) * (*size - 1) as f64 } else { 0. };
                let i = (t as usize).min(size - 1);
                let (j, t) = ((i + 1).min(size - 1), t - i as f64);
                (0..*outputs).map(|o| {
                    let (lo, hi) = (range[2 * o], range[2 * o + 1]);
                    lo + (samples[i * outputs + o] * (1. - t) + samples[j * outputs + o] * t) * (hi - lo)
                }).collect()
            }
        }
    }
}

impl Space {
    pub fn components(&self) -> usize {
        match self {
            Space::Gray | Space::Indexed { .. } | Space::Pattern => 1,
            Space::Rgb | Space::Lab => 3,
            Space::Cmyk => 4,
            Space::Tint { n, .. } => *n,
        }
    }
    /// What turning a pixel of this space to RGB costs, against copying it: the weight of its
    /// samples in what the document may decode (one component goes through a table).
    pub fn cost(&self) -> usize {
        match self {
            Space::Gray | Space::Rgb | Space::Pattern => 1,
            _ if self.components() == 1 => 1,
            Space::Cmyk | Space::Lab => 2,
            Space::Tint { func: Some(_), alt, .. } => 16 + alt.cost(),
            _ => 2,
        }
    }
    /// The initial colour of the space.
    pub fn initial(&self) -> Vec<f64> {
        match self {
            Space::Cmyk => vec![0., 0., 0., 1.],
            Space::Lab => vec![0., 0., 0.],
            Space::Tint { n, .. } => vec![1.; *n],
            s => vec![0.; s.components()],
        }
    }
    pub fn load(f: &File, o: &Obj, resources: Option<&Dict>, depth: usize) -> Space {
        if depth > 8 {
            return Space::Gray;
        }
        let o = f.resolve(o);
        let by_name = |n: &[u8]| -> Option<Space> {
            Some(match n {
                b"DeviceGray" | b"G" | b"CalGray" => Space::Gray,
                b"DeviceRGB" | b"RGB" | b"CalRGB" => Space::Rgb,
                b"DeviceCMYK" | b"CMYK" => Space::Cmyk,
                b"Pattern" => Space::Pattern,
                b"Lab" => Space::Lab,
                _ => return None,
            })
        };
        match &*o {
            Obj::Name(n) => by_name(n).unwrap_or_else(|| {
                // A name of the resources.
                let r = resources.and_then(|r| r.get(b"ColorSpace")).map(|x| f.resolve(x)).and_then(|cs| cs.as_dict().and_then(|d| d.get(n)).cloned());
                match r {
                    Some(x) => Space::load(f, &x, None, depth + 1),
                    None => Space::Gray,
                }
            }),
            Obj::Array(a) => {
                let kind = a.first().and_then(|x| x.as_name()).unwrap_or(b"");
                match kind {
                    b"ICCBased" => {
                        let n = a.get(1).map(|x| f.resolve(x)).and_then(|s| s.as_dict().and_then(|d| d.get(b"N")).and_then(|x| x.as_i64())).unwrap_or(3);
                        match n {
                            1 => Space::Gray,
                            4 => Space::Cmyk,
                            _ => Space::Rgb,
                        }
                    }
                    b"Indexed" | b"I" => {
                        let base = a.get(1).map(|x| Space::load(f, x, resources, depth + 1)).unwrap_or(Space::Rgb);
                        let hival = a.get(2).and_then(|x| f.resolve(x).as_i64()).unwrap_or(0).clamp(0, 255) as usize;
                        // Decoded once however often it is set, and only as much as it can index.
                        let most = (hival + 1) * base.components().max(1);
                        let lut = a.get(3).map(|x| match &*f.resolve(x) {
                            Obj::Str(s) => s[..s.len().min(most)].to_vec(),
                            Obj::Stream(_) => f.decode_shared(x).map(|d| d[..d.len().min(most)].to_vec()).unwrap_or_default(),
                            _ => vec![],
                        });
                        Space::Indexed { base: Box::new(base), hival, lut: lut.unwrap_or_default() }
                    }
                    b"Separation" | b"DeviceN" => {
                        let n = if kind == b"Separation" { 1 } else { a.get(1).map(|x| f.resolve(x)).and_then(|x| x.as_array().map(|x| x.len())).unwrap_or(1).clamp(1, 32) };
                        let alt = a.get(2).map(|x| Space::load(f, x, resources, depth + 1)).unwrap_or(Space::Gray);
                        let func = a.get(3).and_then(|x| Function::load(f, x, 0));
                        Space::Tint { n, alt: Box::new(alt), func }
                    }
                    b"Pattern" => Space::Pattern,
                    k => by_name(k).unwrap_or(Space::Rgb),
                }
            }
            _ => Space::Gray,
        }
    }
    /// The colour as 0xRRGGBB.
    pub fn rgb(&self, c: &[f64]) -> u32 {
        let v = |i: usize, d: f64| c.get(i).copied().unwrap_or(d).clamp(0., 1.);
        let pack = |r: f64, g: f64, b: f64| ((r * 255.).round() as u32) << 16 | ((g * 255.).round() as u32) << 8 | (b * 255.).round() as u32;
        match self {
            Space::Gray => {
                let g = v(0, 0.);
                pack(g, g, g)
            }
            Space::Rgb => pack(v(0, 0.), v(1, 0.), v(2, 0.)),
            Space::Cmyk => {
                let k = v(3, 1.);
                pack((1. - v(0, 0.)) * (1. - k), (1. - v(1, 0.)) * (1. - k), (1. - v(2, 0.)) * (1. - k))
            }
            Space::Lab => {
                // L* only: good enough for the rare Lab colour.
                let l = c.first().copied().unwrap_or(0.).clamp(0., 100.) / 100.;
                pack(l, l, l)
            }
            Space::Indexed { base, hival, lut } => {
                let i = (c.first().copied().unwrap_or(0.).max(0.) as usize).min(*hival);
                let n = base.components();
                let comps: Vec<f64> = (0..n).map(|k| lut.get(i * n + k).copied().unwrap_or(0) as f64 / 255.).collect();
                base.rgb(&comps)
            }
            Space::Tint { n, alt, func } => match func {
                Some(f) if *n == 1 => alt.rgb(&f.eval(v(0, 1.), 0)),
                _ => {
                    // Without a function: as much black as there is tint.
                    let t = c.iter().take(*n).fold(0f64, |a, b| a.max(*b)).clamp(0., 1.);
                    pack(1. - t, 1. - t, 1. - t)
                }
            },
            Space::Pattern => 0x808080,
        }
    }
}

/// The middle colour of a shading, for shapes that only get one.
pub fn shading_color(f: &File, o: &Obj, resources: Option<&Dict>) -> u32 {
    let o = f.resolve(o);
    let Some(d) = o.as_dict() else { return 0x808080 };
    let cs = d.get(b"ColorSpace").map(|c| Space::load(f, c, resources, 0)).unwrap_or(Space::Rgb);
    let dom = nums(d.get(b"Domain"), f);
    let mid = if dom.len() >= 2 { (dom[0] + dom[1]) / 2. } else { 0.5 };
    let funcs: Vec<Function> = match d.get(b"Function").map(|x| f.resolve(x)).as_deref() {
        Some(Obj::Array(a)) => a.iter().take(32).filter_map(|x| Function::load(f, x, 0)).collect(),
        Some(x) => Function::load(f, x, 0).into_iter().collect(),
        None => vec![],
    };
    let c: Vec<f64> = match funcs.len() {
        0 => return 0x808080,
        1 => funcs[0].eval(mid, 0),
        _ => funcs.iter().map(|g| g.eval(mid, 0).first().copied().unwrap_or(0.)).collect(),
    };
    cs.rgb(&c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert_eq!(Space::Cmyk.rgb(&[0., 1., 1., 0.]), 0xFF0000);
        assert_eq!(Space::Gray.rgb(&[0.5]), 0x808080);
        let i = Space::Indexed { base: Box::new(Space::Rgb), hival: 1, lut: vec![0, 0, 0, 255, 0, 0] };
        assert_eq!(i.rgb(&[1.]), 0xFF0000);
        assert_eq!(i.rgb(&[9.]), 0xFF0000);
        let e = Function::Exponential { c0: vec![1., 1., 1.], c1: vec![0., 0., 1.], n: 1., domain: [0., 1.] };
        assert_eq!(Space::Tint { n: 1, alt: Box::new(Space::Rgb), func: Some(e.clone()) }.rgb(&[1.]), 0x0000FF);
        let s = Function::Stitching { parts: vec![e.clone(), e], bounds: vec![0.5], encode: vec![0., 1., 0., 1.], domain: [0., 1.] };
        assert_eq!(s.eval(0.75, 0), vec![0.5, 0.5, 1.]);
        assert_eq!(Space::Tint { n: 2, alt: Box::new(Space::Cmyk), func: None }.rgb(&[1., 0.]), 0);
        // A domain the wrong way round, or not a number, is no reason to stop.
        for domain in [[1., 0.], [f64::NAN, 0.]] {
            let e = Function::Exponential { c0: vec![0.], c1: vec![1.], n: 1., domain };
            e.eval(0.5, 0);
            Function::Stitching { parts: vec![e], bounds: vec![], encode: vec![], domain }.eval(0.5, 0);
        }
    }
}
