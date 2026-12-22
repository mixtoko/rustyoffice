//! How a picture is shown besides its pixels: brightness, contrast, its colours and transparency,
//! as DrawingML says it in `a:blip`.
use crate::tree::{Child, Elem, Tree};
use crate::xml::Node;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tone {
    #[default]
    Color,
    Grey,
    BlackWhite,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// From -1 to 1; 0 leaves it as it is.
    pub bright: f32,
    pub contrast: f32,
    pub tone: Tone,
    /// 1 is opaque.
    pub alpha: f32,
}
impl Default for Look {
    fn default() -> Look {
        Look { bright: 0., contrast: 0., tone: Tone::Color, alpha: 1. }
    }
}
impl Look {
    pub fn is_plain(&self) -> bool {
        *self == Look::default()
    }
    /// Within what it may say, to the thousandth.
    pub fn tidy(self) -> Look {
        let f = |v: f32, least: f32, or: f32| if v.is_finite() { (v.clamp(least, 1.) * 1000.).round() / 1000. } else { or };
        Look { bright: f(self.bright, -1., 0.), contrast: f(self.contrast, -1., 0.), alpha: f(self.alpha, 0., 1.), ..self }
    }
    /// Of an `a:blip`.
    pub fn of(blip: &Node) -> Look {
        let part = |n: &str, k: &str| blip.child(n).and_then(|e| percent(e.attr(k)?));
        Look::made(blip.child("grayscl").is_some(), blip.child("biLevel").is_some(), part("lum", "bright"), part("lum", "contrast"), part("alphaModFix", "amt"))
    }
    /// The same, of one that is being edited.
    pub fn of_elem(blip: &Elem) -> Look {
        let part = |n: &str, k: &str| blip.child(n).and_then(|e| percent(&e.attr(k)?));
        Look::made(blip.child("grayscl").is_some(), blip.child("biLevel").is_some(), part("lum", "bright"), part("lum", "contrast"), part("alphaModFix", "amt"))
    }
    fn made(grey: bool, two: bool, bright: Option<f32>, contrast: Option<f32>, alpha: Option<f32>) -> Look {
        let tone = if two { Tone::BlackWhite } else if grey { Tone::Grey } else { Tone::Color };
        Look { bright: bright.unwrap_or(0.), contrast: contrast.unwrap_or(0.), tone, alpha: alpha.unwrap_or(1.) }.tidy()
    }
    /// Leaves an `a:blip` as this says. Only what differs is touched.
    pub fn put(&self, x: &mut Tree, blip: &mut Elem) {
        let (new, old) = (self.tidy(), Look::of_elem(blip));
        let pre = if blip.prefix().is_empty() { String::new() } else { format!("{}:", blip.prefix()) };
        let mut add = |blip: &mut Elem, n: &str, v: &[(&str, f32)]| {
            let mut e = x.new(&format!("{pre}{n}"));
            for (k, v) in v {
                e.set_attr(k, &((v * 100_000.).round() as i64).to_string());
            }
            blip.children.insert(0, Child::E(e));
        };
        if (new.bright, new.contrast) != (old.bright, old.contrast) {
            blip.remove("lum");
            let v: Vec<(&str, f32)> = [("bright", new.bright), ("contrast", new.contrast)].into_iter().filter(|x| x.1 != 0.).collect();
            if !v.is_empty() {
                add(blip, "lum", &v);
            }
        }
        if new.tone != old.tone {
            blip.remove("grayscl");
            blip.remove("biLevel");
            match new.tone {
                Tone::Color => {}
                Tone::Grey => add(blip, "grayscl", &[]),
                Tone::BlackWhite => add(blip, "biLevel", &[("thresh", 0.5)]),
            }
        }
        if new.alpha != old.alpha {
            blip.remove("alphaModFix");
            if new.alpha < 1. {
                add(blip, "alphaModFix", &[("amt", new.alpha)]);
            }
        }
    }
    /// What goes inside an `a:blip`.
    pub fn xml(&self) -> String {
        let l = self.tidy();
        let n = |v: f32| (v * 100_000.).round() as i64;
        let mut o = String::new();
        if l.alpha < 1. {
            o += &format!("<a:alphaModFix amt=\"{}\"/>", n(l.alpha));
        }
        match l.tone {
            Tone::Color => {}
            Tone::Grey => o += "<a:grayscl/>",
            Tone::BlackWhite => o += "<a:biLevel thresh=\"50000\"/>",
        }
        if l.bright != 0. || l.contrast != 0. {
            o += &format!("<a:lum bright=\"{}\" contrast=\"{}\"/>", n(l.bright), n(l.contrast));
        }
        o
    }
}
/// `50000` or `50%`.
fn percent(s: &str) -> Option<f32> {
    let s = s.trim();
    match s.strip_suffix('%') {
        Some(s) => s.parse::<f32>().ok().map(|v| v / 100.),
        None => s.parse::<f32>().ok().map(|v| v / 100_000.),
    }
}

/// The parts hidden on each side (left, top, right, bottom), of a `blipFill`.
pub fn crop_of(fill: &Node) -> [f32; 4] {
    let r = fill.child("srcRect");
    ["l", "t", "r", "b"].map(|k| r.and_then(|r| percent(r.attr(k)?)).filter(|v| v.is_finite()).map_or(0., |v| v.clamp(0., 0.95)))
}
/// Leaves the crop of a `blipFill`.
pub fn put_crop(x: &mut Tree, fill: &mut Elem, c: [f32; 4]) {
    let pre = fill.child("blip").map_or("a".to_string(), |b| b.prefix().to_string());
    fill.remove("srcRect");
    if c.iter().any(|v| *v > 0.) {
        let mut e = x.new(&if pre.is_empty() { "srcRect".into() } else { format!("{pre}:srcRect") });
        for (k, v) in ["l", "t", "r", "b"].iter().zip(c) {
            if v > 0. {
                e.set_attr(k, &((v * 100_000.).round() as i64).to_string());
            }
        }
        crate::tree::insert(fill, e, &["blip", "srcRect", "tile", "stretch"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_put_is_read() {
        let s = "<p:blipFill xmlns:p=\"p\" xmlns:a=\"a\"><a:blip r:embed=\"r1\"><a:lum bright=\"20000\" contrast=\"-40%\"/><a:hslClr/><a:extLst/></a:blip><a:srcRect l=\"10000\" b=\"-5000\"/><a:stretch/></p:blipFill>";
        let mut t = Tree::read(s.as_bytes()).unwrap();
        let n = t.root.to_node();
        let l = Look::of(n.child("blip").unwrap());
        assert_eq!(l, Look { bright: 0.2, contrast: -0.4, ..Look::default() });
        assert_eq!(crop_of(&n), [0.1, 0., 0., 0.]);
        let mut root = std::mem::replace(&mut t.root, Elem::new(0, ""));
        // The same: nothing is written again.
        l.put(&mut t, root.child_mut("blip").unwrap());
        assert_eq!(root.to_node().child("blip").unwrap().child("lum").unwrap().attr("contrast"), Some("-40%"));
        for new in [Look { bright: -0.5, contrast: 0., tone: Tone::Grey, alpha: 0.3 }, Look { tone: Tone::BlackWhite, ..Look::default() }, Look::default()] {
            new.put(&mut t, root.child_mut("blip").unwrap());
            let n = root.to_node();
            let b = n.child("blip").unwrap();
            assert_eq!(Look::of(b), new);
            assert!(b.child("hslClr").is_some() && b.children.last().unwrap().is("extLst"));
            let again = Node::read(format!("<a:blip xmlns:a=\"a\">{}</a:blip>", new.xml()).as_bytes()).unwrap();
            assert_eq!(Look::of(&again), new);
        }
        put_crop(&mut t, &mut root, [0., 0.25, 0.5, 0.]);
        assert_eq!(crop_of(&root.to_node()), [0., 0.25, 0.5, 0.]);
        assert_eq!(root.elems().map(|e| e.local().to_string()).collect::<Vec<_>>(), ["blip", "srcRect", "stretch"]);
        put_crop(&mut t, &mut root, [0.; 4]);
        assert!(root.child("srcRect").is_none());
        assert_eq!(Look { bright: f32::NAN, contrast: 9., tone: Tone::Color, alpha: -3. }.tidy(), Look { bright: 0., contrast: 1., tone: Tone::Color, alpha: 0. });
    }
}
