//! Shadow, transparency and rounded corners of shapes and pictures, and what a picture hides.
use super::*;
use crate::shadow::{Shadow, Shine};
use ooxml::picture::Look;

const EFFECT_ORDER: &[&str] = &["blur", "fillOverlay", "glow", "innerShdw", "outerShdw", "prstShdw", "reflection", "softEdge"];
const FILL_ORDER: &[&str] = &["blip", "srcRect", "tile", "stretch"];
/// Most of a picture that can be hidden between two opposite sides.
pub const MAX_CROP: f32 = 0.95;

/// The picture fill of a shape: a `pic`'s own, or the one its properties carry.
fn blip_fill(s: &mut Elem) -> Option<&mut Elem> {
    if s.is("pic") {
        s.child_mut("blipFill")
    } else {
        s.child_mut("spPr")?.child_mut("blipFill")
    }
}

impl Editor {
    /// Changes the properties of these shapes, in one step.
    fn each_shape(&mut self, i: usize, ids: &[u32], mut f: impl FnMut(&mut Tree, &mut Elem, &str) -> bool) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut any = false;
            for id in ids {
                let mut s = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut s) {
                    any |= f(&mut x.0, s, &pa);
                }
                *Self::shape_mut(&mut x.0, *id)? = s;
            }
            if any { Ok(()) } else { Err("esto no se puede cambiar en lo elegido".into()) }
        })
    }
    /// Puts an outer shadow on the shapes, or takes away any they have (also from their style).
    pub fn set_shadow(&mut self, i: usize, ids: &[u32], shadow: Option<Shadow>) -> R<()> {
        self.each_shape(i, ids, |x, s, pa| {
            if !matches!(s.local(), "sp" | "pic" | "cxnSp") {
                return false;
            }
            let Some(sp) = s.child_mut("spPr") else { return false };
            sp.remove("effectDag");
            if sp.child("effectLst").is_none() {
                let e = x.new(&format!("{pa}:effectLst"));
                insert(sp, e, SPPR_ORDER);
            }
            let l = sp.child_mut("effectLst").expect("effectLst");
            for k in ["outerShdw", "innerShdw", "prstShdw"] {
                l.remove(k);
            }
            if let Some(d) = shadow {
                let n = x.from_text(&format!(
                    "<{pa}:outerShdw blurRad=\"{}\" dist=\"{}\" dir=\"{}\" algn=\"ctr\" rotWithShape=\"0\"><{pa}:srgbClr val=\"{:06X}\"><{pa}:alpha val=\"{}\"/></{pa}:srgbClr></{pa}:outerShdw>",
                    emu(d.blur.clamp(0., 100.)),
                    emu(d.distance.clamp(0., 1000.)),
                    (d.angle.rem_euclid(360.) as f64 * 60_000.).round() as i64 % 21_600_000,
                    d.color & 0xFFFFFF,
                    (d.opacity.clamp(0., 1.) * 100_000.).round() as i64
                ));
                insert(l, n, EFFECT_ORDER);
            }
            true
        })
    }
    /// Glow, soft edges and reflection of the shapes; what is `None` stays as it is. `shown` is
    /// the shadow each one shows: it stays when it was not its own but its style's.
    pub fn set_shine(&mut self, i: usize, shown: &[(u32, Option<Shadow>)], now: Shine, change: [bool; 3]) -> R<()> {
        let ids: Vec<u32> = shown.iter().map(|s| s.0).collect();
        let mut from_style = vec![];
        self.group(|e| {
            e.each_shape(i, &ids, |x, s, pa| {
                if !matches!(s.local(), "sp" | "pic" | "cxnSp") {
                    return false;
                }
                let id = s.id;
                let Some(sp) = s.child_mut("spPr") else { return false };
                sp.remove("effectDag");
                if sp.child("effectLst").is_none() {
                    let l = x.new(&format!("{pa}:effectLst"));
                    insert(sp, l, SPPR_ORDER);
                    from_style.push(id);
                }
                let l = sp.child_mut("effectLst").expect("effectLst");
                let made = [
                    now.glow.map(|(c, a, r)| format!("<{pa}:glow rad=\"{}\"><{pa}:srgbClr val=\"{:06X}\"><{pa}:alpha val=\"{}\"/></{pa}:srgbClr></{pa}:glow>", emu(r.clamp(0., 500.)), c & 0xFFFFFF, (a.clamp(0., 1.) * 100_000.).round() as i64)),
                    now.soft.map(|r| format!("<{pa}:softEdge rad=\"{}\"/>", emu(r.clamp(0., 500.)))),
                    now.mirror.then(|| format!("<{pa}:reflection stA=\"50000\" endA=\"0\" endPos=\"50000\" dir=\"5400000\" sy=\"-100000\" algn=\"bl\"/>")),
                ];
                for ((k, n), _) in ["glow", "softEdge", "reflection"].into_iter().zip(made).zip(change).filter(|x| x.1) {
                    l.remove(k);
                    if let Some(n) = n {
                        let n = x.from_text(&n);
                        insert(l, n, EFFECT_ORDER);
                    }
                }
                true
            })?;
            for (id, s) in shown.iter().filter(|s| s.1.is_some() && from_style.contains(&s.0)) {
                e.set_shadow(i, &[*id], *s)?;
            }
            Ok(())
        })
    }
    /// Radius of the corners, in points: a rectangle or picture becomes a rounded one, or back.
    /// `shapes`: identifier and size of each.
    pub fn set_corner(&mut self, i: usize, shapes: &[(u32, [f32; 4])], radius: f32) -> R<()> {
        let ids: Vec<u32> = shapes.iter().map(|s| s.0).collect();
        let mut sizes = shapes.iter().map(|s| (s.0, s.1[2].min(s.1[3]))).collect::<Vec<_>>().into_iter();
        let mut now = (0, 0.);
        self.each_shape(i, &ids, |x, s, pa| {
            // The two versions of an alternate content are the same shape.
            if now.0 != s.id {
                now = sizes.next().unwrap_or(now);
            }
            if !matches!(s.local(), "sp" | "pic") {
                return false;
            }
            let Some(sp) = s.child_mut("spPr") else { return false };
            if let Some(g) = sp.child("prstGeom").or(sp.child("custGeom")) {
                if g.is("custGeom") || !matches!(g.attr("prst").as_deref(), Some("rect" | "roundRect")) {
                    return false;
                }
            }
            let r = radius.max(0.);
            let geo = if r < 0.01 {
                format!("<{pa}:prstGeom prst=\"rect\"><{pa}:avLst/></{pa}:prstGeom>")
            } else {
                let v = (r / now.1.max(0.1) * 100_000.).round().min(50_000.) as i64;
                format!("<{pa}:prstGeom prst=\"roundRect\"><{pa}:avLst><{pa}:gd name=\"adj\" fmla=\"val {v}\"/></{pa}:avLst></{pa}:prstGeom>")
            };
            sp.remove("prstGeom");
            let g = x.from_text(&geo);
            insert(sp, g, SPPR_ORDER);
            true
        })
    }
    /// Transparency of the fill or of the picture, from 0 to 100 %.
    pub fn set_transparency(&mut self, i: usize, ids: &[u32], t: u8) -> R<()> {
        let mut plain = vec![];
        let mut pictures = vec![];
        for id in ids {
            let mut s = self.xml(i)?.0.clone();
            let s = Self::shape_mut(&mut s, *id)?;
            if sites_mut(s).into_iter().any(|s| blip_fill(s).is_some()) { pictures.push(*id) } else { plain.push(*id) }
        }
        self.group(|e| {
            if !plain.is_empty() {
                e.poner_estilo_relleno(i, &plain, FillStyle::Transparency(t))?;
            }
            if pictures.is_empty() {
                return Ok(());
            }
            e.each_shape(i, &pictures, |x, s, pa| {
                let Some(b) = blip_fill(s).and_then(|f| f.child_mut("blip")) else { return false };
                b.remove("alphaModFix");
                if t > 0 {
                    let mut a = x.new(&format!("{pa}:alphaModFix"));
                    a.set_attr("amt", &((100 - t.min(100) as u32) * 1000).to_string());
                    b.children.insert(0, Child::E(a));
                }
                true
            })
        })
    }
    /// Brightness, colours and transparency of a picture, or of the one that fills a shape.
    pub fn picture_look(&mut self, i: usize, id: u32) -> Option<Look> {
        let mut x = self.xml(i).ok()?.0.clone();
        sites_mut(Self::shape_mut(&mut x, id).ok()?).into_iter().find_map(|s| Some(Look::of_elem(blip_fill(s)?.child("blip")?)))
    }
    pub fn set_picture_look(&mut self, i: usize, ids: &[u32], look: Look) -> R<()> {
        self.each_shape(i, ids, |x, s, _| {
            let Some(b) = blip_fill(s).and_then(|f| f.child_mut("blip")) else { return false };
            look.put(x, b);
            true
        })
    }
    /// Hides part of a picture on each side (left, top, right, bottom; a part of itself), with
    /// the box it is left in.
    pub fn set_crop(&mut self, i: usize, id: u32, crop: [f32; 4], bbox: [f32; 4]) -> R<()> {
        if crop.iter().any(|v| !v.is_finite()) {
            return Err("ese recorte no vale".into());
        }
        self.free_for(i, &[(id, bbox)])?;
        let c = fit_crop(crop);
        self.each_shape(i, &[id], |x, s, pa| {
            let Some(f) = blip_fill(s) else { return false };
            f.remove("srcRect");
            if c.iter().any(|v| v.abs() > 1e-5) {
                let mut r = x.new(&format!("{pa}:srcRect"));
                for (k, v) in ["l", "t", "r", "b"].iter().zip(c) {
                    if v.abs() > 1e-5 {
                        r.set_attr(k, &((v * 100_000.).round() as i64).to_string());
                    }
                }
                insert(f, r, FILL_ORDER);
            }
            set_xfrm(x, s, bbox, pa);
            true
        })
    }
}
/// A crop that leaves something of the picture to see.
pub fn fit_crop(mut c: [f32; 4]) -> [f32; 4] {
    for (a, b) in [(0, 2), (1, 3)] {
        c[a] = c[a].clamp(-1., MAX_CROP);
        c[b] = c[b].clamp(-1., MAX_CROP);
        let over = c[a] + c[b] - MAX_CROP;
        if over > 0. {
            c[b] -= over;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ShapeView;

    /// A picture of 8 by 4 dots.
    fn bmp() -> Vec<u8> {
        let mut b = b"BM".to_vec();
        for v in [54 + 96, 0, 54, 40, 8, 4, 1 | 24 << 16, 0, 96, 0, 0, 0, 0u32] {
            b.extend(v.to_le_bytes());
        }
        b.extend((0..96).map(|i| i as u8 * 2));
        b
    }
    fn view(e: &mut Editor, id: u32) -> (Page, ShapeView) {
        let (p, v) = e.draw(0, &mut Fonts::default()).unwrap();
        (p, v.into_iter().find(|s| s.id == id).unwrap())
    }

    #[test]
    fn shadow_corners_and_transparency() {
        let mut e = Editor::blank();
        let id = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        let (_, v) = view(&mut e, id);
        assert_eq!((v.look.shadow, v.look.corner, v.look.transparency), (None, Some(0.), Some(0.)));
        let n = v.commands.1 - v.commands.0;
        let want = Shadow { color: 0x102030, opacity: 0.5, blur: 6., distance: 10., angle: 90. };
        e.set_shadow(0, &[id], Some(want)).unwrap();
        e.set_corner(0, &[(id, v.bbox)], 25.).unwrap();
        e.set_transparency(0, &[id], 30).unwrap();
        let (p, v) = view(&mut e, id);
        assert_eq!(v.look.shadow, Some(want));
        assert!((v.look.corner.unwrap() - 25.).abs() < 0.01 && (v.look.transparency.unwrap() - 0.3).abs() < 0.01);
        assert_eq!(v.commands.1 - v.commands.0, n + 6);
        // It falls down, and fades out around where the shape and its border would be.
        let Command::Figure(g) = &p.commands[v.commands.0] else { panic!() };
        let y = g.contours[0].0.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        assert!((y - 106.5).abs() < 0.1, "{y}");
        // Turning the shape does not turn where the light comes from.
        e.rotate_shapes(0, &[(id, v.bbox, 90.)]).unwrap();
        assert_eq!(view(&mut e, id).1.look.shadow, Some(want));
        // It survives a file, and goes away leaving no trace drawn.
        let mut e2 = Editor::new(e.bytes().unwrap()).unwrap();
        let s2 = e2.draw(0, &mut Fonts::default()).unwrap().1.last().unwrap().clone();
        assert_eq!(s2.look.shadow, Some(want));
        e.set_shadow(0, &[id], None).unwrap();
        e.set_corner(0, &[(id, v.bbox)], 0.).unwrap();
        let look = view(&mut e, id).1.look;
        assert_eq!((look.shadow, look.corner), (None, Some(0.)));
    }
    #[test]
    fn glow_soft_edge_and_reflection() {
        let mut e = Editor::blank();
        let id = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        let shadow = Some(Shadow { color: 0x102030, opacity: 0.5, blur: 6., distance: 10., angle: 90. });
        let steps = e.done.len();
        let want = Shine { glow: Some((0xFF8800, 0.6, 8.)), soft: Some(5.), mirror: true };
        e.set_shine(0, &[(id, shadow)], want, [true; 3]).unwrap();
        assert_eq!(e.done.len(), steps + 1);
        let look = view(&mut e, id).1.look;
        assert_eq!((look.shine, look.shadow), (want, shadow));
        let mut e2 = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(e2.draw(0, &mut Fonts::default()).unwrap().1.last().unwrap().look.shine, want);
        // Only what is asked for changes, and the shadow is not made again.
        e.set_shadow(0, &[id], None).unwrap();
        e.set_shine(0, &[(id, shadow)], Shine::default(), [false, true, false]).unwrap();
        let look = view(&mut e, id).1.look;
        assert_eq!((look.shine, look.shadow), (Shine { soft: None, ..want }, None));
        for _ in 0..3 {
            assert!(e.undo(false));
        }
        assert_eq!(view(&mut e, id).1.look.shine, Shine::default());
    }
    #[test]
    fn crop_and_transparency_of_a_picture() {
        let mut e = Editor::blank();
        let id = e.insert_image(0, bmp(), "bmp", 8, 4).unwrap();
        let (_, v) = view(&mut e, id);
        assert_eq!((v.look.crop, v.look.keep_ratio), (Some([0.; 4]), true));
        let [x, y, w, h] = v.bbox;
        let steps = e.done.len();
        e.set_crop(0, id, [0.25, 0., 0.25, 0.5], [x + w / 4., y, w / 2., h / 2.]).unwrap();
        e.set_transparency(0, &[id], 40).unwrap();
        assert_eq!(e.done.len(), steps + 2);
        let (_, v) = view(&mut e, id);
        assert_eq!(v.look.crop, Some([0.25, 0., 0.25, 0.5]));
        assert!((v.look.transparency.unwrap() - 0.4).abs() < 0.01 && (v.bbox[2] - w / 2.).abs() < 0.01);
        assert_eq!(fit_crop([0.9, 0., 0.9, 2.])[2], MAX_CROP - 0.9);
        // Its colours: other pixels are drawn, and the transparency stays as it was set.
        let drawn = |e: &mut Editor| {
            let (l, _) = e.draw(0, &mut Fonts::default()).unwrap();
            format!("{:?}", l.commands)
        };
        let before = drawn(&mut e);
        let grey = Look { tone: ooxml::picture::Tone::Grey, bright: 0.1, ..e.picture_look(0, id).unwrap() };
        assert!((grey.alpha - 0.6).abs() < 0.001);
        e.set_picture_look(0, &[id], grey).unwrap();
        assert_eq!(e.picture_look(0, id), Some(grey));
        assert_ne!(drawn(&mut e), before);
        e.undo(false);
        assert_eq!(drawn(&mut e), before);
        // A shape without a picture has nothing to crop.
        let s = e.insert_shape(0, 0, [0., 0., 10., 10.]).unwrap();
        assert!(e.set_crop(0, s, [0.1; 4], [0., 0., 5., 5.]).is_err());
        assert!(e.picture_look(0, s).is_none() && e.set_picture_look(0, &[s], grey).is_err());
    }
}
