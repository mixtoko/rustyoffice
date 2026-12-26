//! Looks that are given at once: those of the shapes, with the colours of the theme, and those of the pictures.
use super::*;

/// The kinds of look of a shape, from the plainest, and how many colours each one has: that of the text and the
/// six of the theme.
pub const SHAPE_LOOKS: [&str; 6] = ["Contorno", "Relleno", "Relleno claro", "Borde blanco", "Degradado", "Degradado con sombra"];
pub const SHAPE_COLORS: usize = 7;
const COLORS: [&str; SHAPE_COLORS] = ["dk1", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6"];

/// A look of a picture: its name, its outline (with the value of its corners), its line (width in points and
/// colour), its shadow (blur, distance, angle, opacity) and its effect.
pub struct PictureLook {
    pub name: &'static str,
    pub outline: (&'static str, u32),
    pub line: Option<(f32, u32)>,
    pub shadow: Option<(f32, f32, f32, f32)>,
    pub extra: Extra,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Extra {
    None,
    /// Edges that fade, this wide in points.
    Soft(f32),
    Mirror,
}
const fn one(name: &'static str, outline: (&'static str, u32), line: Option<(f32, u32)>, shadow: Option<(f32, f32, f32, f32)>, extra: Extra) -> PictureLook {
    PictureLook { name, outline, line, shadow, extra }
}
const SMALL: Option<(f32, f32, f32, f32)> = Some((4.5, 1.5, 90., 0.4));
const WIDE: Option<(f32, f32, f32, f32)> = Some((18., 8., 45., 0.5));
pub const PICTURE_LOOKS: [PictureLook; 12] = [
    one("Sin estilo", ("rect", 0), None, None, Extra::None),
    one("Marco blanco", ("rect", 0), Some((7., 0xFFFFFF)), SMALL, Extra::None),
    one("Rectángulo con sombra", ("rect", 0), None, WIDE, Extra::None),
    one("Marco negro", ("rect", 0), Some((3., 0)), None, Extra::None),
    one("Marco negro grueso", ("rect", 0), Some((12., 0)), WIDE, Extra::None),
    one("Bordes suaves", ("rect", 0), None, None, Extra::Soft(9.)),
    one("Redondeado con sombra", ("roundRect", 8594), None, WIDE, Extra::None),
    one("Redondeado con reflejo", ("roundRect", 8594), None, None, Extra::Mirror),
    one("Esquinas opuestas redondeadas", ("round2DiagRect", 16667), Some((7., 0xFFFFFF)), SMALL, Extra::None),
    one("Elipse", ("ellipse", 0), None, None, Extra::None),
    one("Elipse con marco", ("ellipse", 0), Some((5., 0x333333)), WIDE, Extra::None),
    one("Elipse de bordes suaves", ("ellipse", 0), None, None, Extra::Soft(9.)),
];

/// Its place in SPPR_ORDER, once what there was of the same is away.
fn put(a: &mut Tree, sp: &mut Elem, away: &[&str], new: Option<String>) {
    away.iter().for_each(|k| while sp.remove(k) {});
    if let Some(n) = new {
        let n = a.from_text(&n);
        insert(sp, n, SPPR_ORDER);
    }
}
const EFFECTS: [&str; 4] = ["effectLst", "effectDag", "scene3d", "sp3d"];
const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

fn shadow((blur, distance, angle, opacity): (f32, f32, f32, f32), a: &str) -> String {
    format!("<{a}:outerShdw blurRad=\"{}\" dist=\"{}\" dir=\"{}\" algn=\"ctr\" rotWithShape=\"0\">{}</{a}:outerShdw>", emu(blur), emu(distance), (angle * 60_000.) as u32, paint::color_xml(a, 0, 1. - opacity))
}

impl Editor {
    /// Look `row` of `SHAPE_LOOKS` in colour `color`, for the shapes and the lines among these.
    pub fn put_shape_look(&mut self, i: usize, ids: &[u32], row: usize, color: usize) -> R<()> {
        let c = *COLORS.get(color).filter(|_| row < SHAPE_LOOKS.len()).ok_or("ese estilo no existe")?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let (a, p) = (prefix(&mut x.0.root, A, "a"), prefix(&mut x.0.root, P, "p"));
            let plain = |m: &str| format!("<{a}:solidFill><{a}:schemeClr val=\"{c}\">{m}</{a}:schemeClr></{a}:solidFill>");
            let white = format!("<{a}:solidFill><{a}:schemeClr val=\"lt1\"/></{a}:solidFill>");
            // Half black is grey: the colour of the text is made lighter in another way.
            let light = if color == 0 { format!("<{a}:lumMod val=\"10000\"/><{a}:lumOff val=\"90000\"/>") } else { format!("<{a}:lumMod val=\"20000\"/><{a}:lumOff val=\"80000\"/>") };
            let dark = format!("<{a}:lumMod val=\"75000\"/>");
            let above = if color == 0 { format!("<{a}:lumMod val=\"65000\"/><{a}:lumOff val=\"35000\"/>") } else { format!("<{a}:lumMod val=\"80000\"/><{a}:lumOff val=\"20000\"/>") };
            let gradient = format!("<{a}:gradFill rotWithShape=\"1\"><{a}:gsLst><{a}:gs pos=\"0\"><{a}:schemeClr val=\"{c}\">{above}</{a}:schemeClr></{a}:gs><{a}:gs pos=\"100000\"><{a}:schemeClr val=\"{c}\">{}</{a}:schemeClr></{a}:gs></{a}:gsLst><{a}:lin ang=\"5400000\" scaled=\"0\"/></{a}:gradFill>", if color == 0 { "" } else { &dark });
            let ln = |w: f32, fill: &str| format!("<{a}:ln w=\"{}\">{fill}</{a}:ln>", emu(w));
            let none = format!("<{a}:noFill/>");
            let (fill, line, effects, letter) = match row {
                0 => (white, ln(1.5, &plain("")), None, "dk1"),
                1 => (plain(""), ln(1., &plain(&dark)), None, "lt1"),
                2 => (plain(&light), ln(1., &plain("")), None, "dk1"),
                3 => (plain(""), ln(2.25, &white), SMALL, "lt1"),
                4 => (gradient, ln(0.75, &none), None, "lt1"),
                _ => (gradient, ln(0.75, &none), Some((6., 3., 90., 0.5)), "lt1"),
            };
            let mut any = false;
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f).into_iter().filter(|s| matches!(s.local(), "sp" | "cxnSp")) {
                    any = true;
                    // A line has no more than its colour and its thickness.
                    let line_only = s.is("cxnSp") || s.child("spPr").and_then(|q| q.child("prstGeom")?.attr("prst")).is_some_and(|k| k == "line" || k.contains("onnector"));
                    let effects = format!("<{a}:effectLst>{}</{a}:effectLst>", effects.map_or(String::new(), |e| shadow(e, &a)));
                    let Some(sp) = s.child_mut("spPr") else { continue };
                    if line_only {
                        let w = [0.75, 1., 1.5, 2.25, 3., 4.5][row];
                        // Its dashes and its arrows stay.
                        if sp.child("ln").is_none() {
                            put(&mut x.0, sp, &[], Some(format!("<{a}:ln/>")));
                        }
                        let n = x.0.from_text(&plain(""));
                        let l = sp.child_mut("ln").expect("just put");
                        l.set_attr("w", &emu(w));
                        FILLS.iter().for_each(|k| while l.remove(k) {});
                        insert(l, n, LN_ORDER);
                        put(&mut x.0, sp, &EFFECTS, Some(effects));
                        continue;
                    }
                    put(&mut x.0, sp, &FILLS, Some(fill.clone()));
                    put(&mut x.0, sp, &["ln"], Some(line.clone()));
                    put(&mut x.0, sp, &EFFECTS, Some(effects));
                    let n = x.0.from_text(&stroke::style(&p, &a, 1, 1, letter).replace("\"accent1\"", &format!("\"{c}\"")));
                    while s.remove("style") {}
                    insert(s, n, SP_ORDER);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            if any { Ok(()) } else { Err("esto no se puede cambiar en lo elegido".into()) }
        })
    }
    /// One of `PICTURE_LOOKS`, for the pictures among these.
    pub fn put_picture_look(&mut self, i: usize, ids: &[u32], k: usize) -> R<()> {
        let l = PICTURE_LOOKS.get(k).ok_or("ese estilo no existe")?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let a = prefix(&mut x.0.root, A, "a");
            let mut any = false;
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    let pic = s.is("pic") || s.child("spPr").is_some_and(|p| p.child("blipFill").is_some());
                    let Some(sp) = s.child_mut("spPr").filter(|_| pic) else { continue };
                    any = true;
                    let (name, v) = l.outline;
                    let guide = match name {
                        "roundRect" => format!("<{a}:gd name=\"adj\" fmla=\"val {v}\"/>"),
                        "round2DiagRect" => format!("<{a}:gd name=\"adj1\" fmla=\"val {v}\"/><{a}:gd name=\"adj2\" fmla=\"val 0\"/>"),
                        _ => String::new(),
                    };
                    put(&mut x.0, sp, &["prstGeom", "custGeom"], Some(format!("<{a}:prstGeom prst=\"{name}\"><{a}:avLst>{guide}</{a}:avLst></{a}:prstGeom>")));
                    put(&mut x.0, sp, &["ln"], Some(match l.line {
                        Some((w, c)) => format!("<{a}:ln w=\"{}\">{}<{a}:miter lim=\"800000\"/></{a}:ln>", emu(w), format_args!("<{a}:solidFill>{}</{a}:solidFill>", paint::color_xml(&a, c, 0.))),
                        None => format!("<{a}:ln><{a}:noFill/></{a}:ln>"),
                    }));
                    let mut inside = l.shadow.map_or(String::new(), |s| shadow(s, &a));
                    match l.extra {
                        Extra::None => {}
                        Extra::Soft(r) => inside += &format!("<{a}:softEdge rad=\"{}\"/>", emu(r)),
                        Extra::Mirror => inside += &format!("<{a}:reflection stA=\"50000\" endA=\"0\" endPos=\"50000\" dir=\"5400000\" sy=\"-100000\" algn=\"bl\"/>"),
                    }
                    put(&mut x.0, sp, &EFFECTS, Some(format!("<{a}:effectLst>{inside}</{a}:effectLst>")));
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            if any { Ok(()) } else { Err("esto no se puede cambiar en lo elegido".into()) }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_for_shapes_and_pictures() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        let a = e.insert_geometry(0, "x", "rect", [50., 50., 200., 80.]).unwrap();
        let b = e.insert_geometry(0, "x", "ellipse", [50., 250., 200., 80.]).unwrap();
        for row in 0..SHAPE_LOOKS.len() {
            for c in 0..SHAPE_COLORS {
                e.put_shape_look(0, &[a, b], row, c).unwrap();
                let look = e.draw(0, &mut f).unwrap().1.into_iter().find(|s| s.id == b).unwrap().look;
                assert_eq!(look.shadow.is_some(), row == 3 || row == 5, "{row}");
            }
        }
        e.undo(false);
        assert!(e.put_shape_look(0, &[a], 9, 0).is_err() && e.put_picture_look(0, &[a], 1).is_err());
        let mut again = Editor::new(e.bytes().unwrap()).unwrap();
        assert!(again.draw(0, &mut f).unwrap().1.iter().filter(|s| s.look.shadow.is_some()).count() == 2);
        let mut bmp = b"BM".to_vec();
        [54 + 96, 0, 54, 40, 8, 4, 1 | 24 << 16, 0, 96, 0, 0, 0, 0u32].iter().for_each(|v| bmp.extend(v.to_le_bytes()));
        bmp.extend([90; 96]);
        let p = e.insert_image(0, bmp, "bmp", 8, 4).unwrap();
        for k in 0..PICTURE_LOOKS.len() {
            e.put_picture_look(0, &[p], k).unwrap();
            let look = e.draw(0, &mut f).unwrap().1.into_iter().find(|s| s.id == p).unwrap().look;
            assert_eq!(look.shadow.is_some(), PICTURE_LOOKS[k].shadow.is_some(), "{}", PICTURE_LOOKS[k].name);
        }
    }
}
