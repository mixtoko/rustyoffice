//! Slide size with everything on the slides made to fit, and the number of the first slide.
//! On masters and layouts the placeholders and bands stretch with the page; what is on the
//! slides keeps its proportions, in the middle.
use super::*;

/// From one size to another.
#[derive(Clone, Copy)]
struct Fit {
    from: (f32, f32),
    to: (f32, f32),
    /// Of letters, lines and what keeps its proportions.
    s: f32,
}
impl Fit {
    fn new(from: (f32, f32), to: (f32, f32)) -> Fit {
        Fit { from, to, s: (to.0 / from.0).min(to.1 / from.1) }
    }
    fn stretch(&self) -> (f32, f32) {
        (self.to.0 / self.from.0, self.to.1 / self.from.1)
    }
    /// A point of a slide: scaled, in the middle of the new page.
    fn point(&self, (x, y): (f32, f32)) -> (f32, f32) {
        ((self.to.0 - self.from.0 * self.s) / 2. + x * self.s, (self.to.1 - self.from.1 * self.s) / 2. + y * self.s)
    }
    /// The new box of something on a slide or, with `design`, on a master or layout.
    fn bbox(&self, [x, y, w, h]: [f32; 4], design: bool, stretches: bool) -> [f32; 4] {
        let (sx, sy) = self.stretch();
        if design {
            if stretches {
                return [x * sx, y * sy, w * sx, h * sy];
            }
            let (w2, h2) = (w * self.s, h * self.s);
            return [(x + w / 2.) * sx - w2 / 2., (y + h / 2.) * sy - h2 / 2., w2, h2];
        }
        let (x2, y2) = self.point((x, y));
        let mut b = [x2, y2, w * self.s, h * self.s];
        // A band from side to side still is.
        if stretches && x <= 1. && x + w >= self.from.0 - 1. {
            (b[0], b[2]) = (x * sx, w * sx);
        }
        if stretches && y <= 1. && y + h >= self.from.1 - 1. {
            (b[1], b[3]) = (y * sy, h * sy);
        }
        b
    }
    fn shape(&self, e: &mut Elem, design: bool) {
        for s in sites_mut(e) {
            let placeholder = placeholder_of(s).is_some();
            let prst = s.child("spPr").and_then(|p| p.child("prstGeom")).and_then(|g| g.attr("prst"));
            let plain = s.is("cxnSp") || s.is("sp") && (placeholder || matches!(prst.as_deref(), None | Some("rect" | "roundRect" | "line")) && s.child("spPr").is_none_or(|p| p.child("custGeom").is_none()));
            let Some(x) = xfrm_mut(s) else { continue };
            let n = |e: &Elem, c: &str, k: &str| e.child(c).and_then(|o| o.attr(k)).and_then(|v| v.parse::<f64>().ok()).map(|v| (v / EMU as f64) as f32);
            let (Some(a), Some(b), Some(w), Some(h)) = (n(x, "off", "x"), n(x, "off", "y"), n(x, "ext", "cx"), n(x, "ext", "cy")) else { continue };
            let straight = x.attr("rot").and_then(|r| r.parse::<i64>().ok()).unwrap_or(0) % 10_800_000 == 0;
            // A picture as big as the page is its background.
            let whole = design && w >= self.from.0 * 0.95 && h >= self.from.1 * 0.95;
            let [a, b, w, h] = self.bbox([a, b, w, h], design, straight && plain || whole);
            if s.is("graphicFrame") {
                zooms::fit_frame(s, [a, b, w, h]);
            }
            let Some(x) = xfrm_mut(s) else { continue };
            if let Some(o) = x.child_mut("off") {
                o.set_attr("x", &emu(a));
                o.set_attr("y", &emu(b));
            }
            if let Some(o) = x.child_mut("ext") {
                o.set_attr("cx", &emu(w));
                o.set_attr("cy", &emu(h));
            }
        }
    }
    /// Letters, spaces, lines, tables and motion paths.
    fn metrics(&self, e: &mut Elem) {
        let s = self.s as f64;
        let lines = text_edit::odf_lines(e).is_some();
        let by = |e: &mut Elem, k: &str, k2: f64, min: f64| {
            if let Some(v) = e.attr(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| *v != 0.) {
                e.set_attr(k, &format!("{}", if v > 0. { (v * k2).max(min) } else { v * k2 }.round() as i64));
            }
        };
        match e.local() {
            "rPr" | "defRPr" | "endParaRPr" => by(e, "sz", s, 100.),
            "spcPts" => by(e, "val", s, 0.),
            "odf" => ["least", "added"].iter().for_each(|k| by(e, k, s, 0.)),
            "pPr" => ["marL", "indent", "defTabSz"].iter().for_each(|k| by(e, k, s, 0.)),
            n if n.starts_with("lvl") && n.ends_with("pPr") => ["marL", "indent", "defTabSz"].iter().for_each(|k| by(e, k, s, 0.)),
            "tab" => by(e, "pos", s, 0.),
            "bodyPr" => ["lIns", "tIns", "rIns", "bIns", "spcCol"].iter().for_each(|k| by(e, k, s, 0.)),
            "ln" | "gridCol" => by(e, "w", s, 1.),
            "tr" => by(e, "h", s, 1.),
            "outerShdw" => ["blurRad", "dist"].iter().for_each(|k| by(e, k, s, 0.)),
            "animMotion" => {
                let (kx, ky) = (self.from.0 * self.s / self.to.0, self.from.1 * self.s / self.to.1);
                if let Some(p) = e.attr("path").and_then(|p| scaled_path(&p, kx, ky)) {
                    e.set_attr("path", &p);
                }
            }
            _ => {}
        }
        e.elems_mut().for_each(|h| self.metrics(h));
        if lines {
            text_edit::stamp_lines(e);
        }
    }
}
/// The numbers of a motion path go in pairs; one with formulas stays as it is.
fn scaled_path(p: &str, kx: f32, ky: f32) -> Option<String> {
    let mut n = 0;
    let mut o = vec![];
    for t in p.split_whitespace() {
        if t.len() == 1 && t.as_bytes()[0].is_ascii_alphabetic() {
            o.push(t.to_string());
            continue;
        }
        let v: f32 = t.parse().ok()?;
        o.push(format!("{:.5}", v * if n % 2 == 0 { kx } else { ky }));
        n += 1;
    }
    (n % 2 == 0).then(|| o.join(" "))
}
fn xfrm_mut(s: &mut Elem) -> Option<&mut Elem> {
    match s.local() {
        "graphicFrame" => s.child_mut("xfrm"),
        "grpSp" => s.child_mut("grpSpPr")?.child_mut("xfrm"),
        _ => s.child_mut("spPr")?.child_mut("xfrm"),
    }
}
/// Texts that say no size take the one of the document, which does not change: they are given one.
fn own_sizes(x: &mut Tree, e: &mut Elem, size: i64, pa: &str) {
    if e.is("lstStyle") {
        return;
    }
    if e.is("r") || e.is("fld") || e.is("br") {
        if e.child("rPr").is_none() {
            let r = x.new(&if pa.is_empty() { "rPr".to_string() } else { format!("{pa}:rPr") });
            e.children.insert(0, Child::E(r));
        }
        if let Some(r) = e.child_mut("rPr").filter(|r| r.attr("sz").is_none()) {
            r.set_attr("sz", &size.to_string());
        }
        return;
    }
    if e.is("endParaRPr") && e.attr("sz").is_none() {
        e.set_attr("sz", &size.to_string());
    }
    e.elems_mut().for_each(|h| own_sizes(x, h, size, pa));
}

impl Editor {
    /// Another size for the slides, in points. With `fit`, what they have is made to fit; without
    /// it, everything stays where it was.
    pub fn set_slide_size(&mut self, w: f32, h: f32, fit: bool) -> R<()> {
        let before = self.sizes();
        if !fit || (w, h) == before && !self.mixed_sizes() {
            return self.poner_tamano(w, h);
        }
        let f = Fit::new(before, (w, h));
        let was: Vec<(f32, f32)> = (0..self.num()).map(|i| self.size_of(i)).collect();
        self.ensure_masters();
        let size = self.pres.root.child("defaultTextStyle").and_then(|d| d.child("lvl1pPr")).and_then(|l| l.child("defRPr")).and_then(|r| r.attr("sz")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(1800);
        let guides = self.guides();
        self.group(|e| {
            e.poner_tamano(w, h)?;
            e.make(None, |e| {
                let designs = (0..e.state.infos.len()).filter(|k| e.state.infos[*k].class != MasterKind::Theme).map(|k| MASTER + k);
                let all: Vec<usize> = designs.chain(0..e.num()).collect();
                for i in all {
                    let f = was.get(i).map_or(f, |s| Fit::new(*s, (w, h)));
                    let x = e.touch(i)?;
                    let pa = prefix(&mut x.0.root, A, "a");
                    let mut root = std::mem::replace(&mut x.0.root, Elem::new(0, "p:x"));
                    if let Some(t) = root.child_mut("cSld").and_then(|c| c.child_mut("spTree")) {
                        for s in t.elems_mut() {
                            f.shape(s, i >= MASTER);
                            let sized = sites_mut(s).into_iter().any(|s| placeholder_of(s).is_some() || s.child("txBody").and_then(|b| b.child("lstStyle")).is_some_and(|l| l.elems().next().is_some()));
                            if f.s != 1. && !sized {
                                own_sizes(&mut x.0, s, size, &pa);
                            }
                        }
                    }
                    if f.s != 1. {
                        f.metrics(&mut root);
                    }
                    x.0.root = root;
                }
                Ok(())
            })?;
            if guides.is_empty() {
                return Ok(());
            }
            e.set_guides(guides.iter().map(|g| Guide { vertical: g.vertical, at: { let p = f.point((g.at, g.at)); if g.vertical { p.0 } else { p.1 } } }).collect())
        })?;
        self.sync_doc();
        Ok(())
    }
    /// Number the first slide has.
    pub fn first_number(&self) -> i64 {
        self.reader.first
    }
    pub fn set_first_number(&mut self, n: i64) -> R<()> {
        if !(0..=9999).contains(&n) {
            return Err("el número va de 0 a 9999".into());
        }
        if n == self.first_number() {
            return Ok(());
        }
        self.change_doc(|d| d.first = Some(n))
    }
}

#[cfg(test)]
#[path = "resize_tests.rs"]
mod tests;
