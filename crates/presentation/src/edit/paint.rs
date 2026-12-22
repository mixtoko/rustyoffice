//! The line and the area of shapes with every value chosen: width, colour, transparency, dashes
//! and heads of a line; colours, angle and spacing of a fill, or a picture in it.
use super::*;
use crate::look::FillLook;
use stroke::{ARROWHEADS, DASHES};

/// What changes in a line; what is `None` stays as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LineChange {
    /// With a line or without it.
    pub on: Option<bool>,
    /// Points.
    pub width: Option<f32>,
    pub color: Option<u32>,
    /// From 0 to 1.
    pub transparency: Option<f32>,
    /// One of `DASHES`.
    pub dash: Option<&'static str>,
    /// Of `ARROWHEADS`: at the start and at the end.
    pub ends: [Option<&'static str>; 2],
}

const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

fn color_xml(pa: &str, c: u32, transparency: f32) -> String {
    let alpha = ((1. - transparency.clamp(0., 1.)) * 100_000.).round() as u32;
    let a = if alpha < 100_000 { format!("<{pa}:alpha val=\"{alpha}\"/>") } else { String::new() };
    format!("<{pa}:srgbClr val=\"{:06X}\">{a}</{pa}:srgbClr>", c & 0xFF_FFFF)
}
/// The nearest `pattFill` preset to a hatch: other programs show that one.
fn nearest_pattern(angle: f32, lines: u8) -> &'static str {
    let k = ((angle.rem_euclid(180.) / 45.).round() as usize) % 4;
    match (lines, k) {
        (2.., 0 | 2) => "cross",
        (2.., _) => "diagCross",
        (_, 0) => "horz",
        (_, 1) => "upDiag",
        (_, 2) => "vert",
        _ => "dnDiag",
    }
}

impl Editor {
    /// Dashes and heads of the line of a shape, as its file says them (`DASHES`, `ARROWHEADS`).
    pub fn line_marks(&mut self, i: usize, id: u32) -> Option<(&'static str, [&'static str; 2])> {
        let x = self.xml(i).ok()?;
        let mut f = tree_of(&x.0.root)?.elems().find(|e| e.id == id)?.clone();
        let s = sites_mut(&mut f).into_iter().next()?;
        let ln = s.child("spPr").and_then(|p| p.child("ln"));
        let known = |t: &[(&'static str, &'static str)], v: Option<String>| t.iter().find(|x| Some(x.1) == v.as_deref()).map(|x| x.1);
        let end = |k: &str| known(&ARROWHEADS, ln.and_then(|l| l.child(k)).and_then(|e| e.attr("type"))).unwrap_or("none");
        // The dashes not offered are shown as the nearest one.
        let dash = ln.and_then(|l| l.child("prstDash")).and_then(|e| e.attr("val"));
        let dash = known(&DASHES, dash.clone()).unwrap_or(match dash.as_deref() {
            None => "solid",
            Some("dot") => "sysDot",
            Some("lgDashDot" | "lgDashDotDot" | "sysDashDot" | "sysDashDotDot") => "dashDot",
            Some(_) => "dash",
        });
        Some((dash, [end("headEnd"), end("tailEnd")]))
    }
    /// Changes the line of the shapes, all in one step to undo. `was` is the colour and the
    /// transparency each one shows, for when only one of them changes.
    pub fn change_line(&mut self, i: usize, ids: &[u32], was: &[(u32, f32)], c: &LineChange) -> R<()> {
        self.group(|e| {
            if c.on == Some(false) {
                return e.set_color(i, ids, true, None);
            }
            if c.on.is_some() || c.color.is_some() || c.transparency.is_some() {
                e.make(None, |e| {
                    let x = e.touch(i)?;
                    let pa = prefix(&mut x.0.root, A, "a");
                    for (k, id) in ids.iter().enumerate() {
                        let (color, transparency) = was.get(k).copied().unwrap_or((0, 0.));
                        let fill = format!("<{pa}:solidFill>{}</{pa}:solidFill>", color_xml(&pa, c.color.unwrap_or(color), c.transparency.unwrap_or(transparency)));
                        let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                        for s in sites_mut(&mut f) {
                            if !matches!(s.local(), "sp" | "cxnSp" | "pic") {
                                continue;
                            }
                            let Some(sp) = s.child_mut("spPr") else { continue };
                            if sp.child("ln").is_none() {
                                let ln = x.0.new(&format!("{pa}:ln"));
                                insert(sp, ln, SPPR_ORDER);
                            }
                            let Some(ln) = sp.child_mut("ln") else { continue };
                            for k in ["noFill", "solidFill", "gradFill", "pattFill"] {
                                ln.remove(k);
                            }
                            insert(ln, x.0.from_text(&fill), LN_ORDER);
                        }
                        *Self::shape_mut(&mut x.0, *id)? = f;
                    }
                    Ok(())
                })?;
            }
            if c.width.is_some() || c.dash.is_some() {
                e.set_line(i, ids, c.width, c.dash)?;
            }
            if c.ends.iter().any(Option::is_some) {
                e.set_arrowheads(i, ids, c.ends[0], c.ends[1])?;
            }
            Ok(())
        })
    }
    /// Fills the shapes. Pictures and lines are left alone; `FillLook::Picture` changes only the
    /// transparency, and `Other` nothing.
    pub fn set_fill(&mut self, i: usize, ids: &[u32], fill: &FillLook, transparency: f32) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let pp = x.0.root.prefix().to_string();
            let c = |v: u32| color_xml(&pa, v, transparency);
            let xml = match *fill {
                FillLook::Nothing => format!("<{pa}:noFill/>"),
                FillLook::Solid(v) => format!("<{pa}:solidFill>{}</{pa}:solidFill>", c(v)),
                FillLook::Gradient { from, to, angle, radial } => {
                    let way = if radial { format!("<{pa}:path path=\"circle\"><{pa}:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></{pa}:path>") } else { format!("<{pa}:lin ang=\"{}\" scaled=\"0\"/>", (angle.rem_euclid(360.) * 60_000.).round() as i64 % 21_600_000) };
                    format!("<{pa}:gradFill rotWithShape=\"1\"><{pa}:gsLst><{pa}:gs pos=\"0\">{}</{pa}:gs><{pa}:gs pos=\"100000\">{}</{pa}:gs></{pa}:gsLst>{way}</{pa}:gradFill>", c(from), c(to))
                }
                FillLook::Hatch { color, back, angle, lines, .. } => {
                    let back = match back {
                        Some(b) => c(b),
                        None => format!("<{pa}:srgbClr val=\"FFFFFF\"><{pa}:alpha val=\"0\"/></{pa}:srgbClr>"),
                    };
                    format!("<{pa}:pattFill prst=\"{}\"><{pa}:fgClr>{}</{pa}:fgClr><{pa}:bgClr>{back}</{pa}:bgClr></{pa}:pattFill>", nearest_pattern(angle, lines), color_xml(&pa, color, 0.))
                }
                FillLook::Picture | FillLook::Other => return Err("elige antes una forma con relleno".into()),
            };
            let mut n = 0;
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    if !s.is("sp") || s.child("spPr").is_none() {
                        continue;
                    }
                    if let FillLook::Hatch { angle, distance, lines, .. } = *fill {
                        let exact = format!("{} {} {}", angle.rem_euclid(180.), (distance.clamp(0.5, 300.) * 12_700.).round() as i64, lines.clamp(1, 3));
                        if let Some(o) = page::odf_ext_mut(&mut x.0, s, &pp) {
                            o.set_attr("hatch", &exact);
                        }
                    }
                    put_fill(s, x.0.from_text(&xml));
                    n += 1;
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            if n == 0 { Err("elige antes una forma con relleno".into()) } else { Ok(()) }
        })
    }
    /// Fills the shapes with a picture (`ext` is its format), stretched to each one.
    pub fn set_picture_fill(&mut self, i: usize, ids: &[u32], picture: Vec<u8>, ext: &str) -> R<()> {
        if render::image_size(&picture).is_none() {
            return Err("ese archivo no es una imagen PNG, JPEG, GIF o BMP".into());
        }
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let ext = if ext == "jpeg" { "jpg" } else { ext };
        let media = self.free_part("ppt/media", "relleno", ext);
        self.q.set(&media, picture);
        self.added.push((media.clone(), if ext == "jpg" { "image/jpeg".into() } else { format!("image/{ext}") }));
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let rp = prefix(&mut x.0.root, RNS, "r");
            let rid = add_rel(&mut x.1, dir_of(&part), "image", &media, false);
            let mut n = 0;
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f).into_iter().filter(|s| s.is("sp") && s.child("spPr").is_some()) {
                    let fill = x.0.from_text(&format!("<{pa}:blipFill dpi=\"0\" rotWithShape=\"1\"><{pa}:blip {rp}:embed=\"{rid}\"/><{pa}:srcRect/><{pa}:stretch><{pa}:fillRect/></{pa}:stretch></{pa}:blipFill>"));
                    put_fill(s, fill);
                    n += 1;
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            if n == 0 { Err("elige antes una forma con relleno".into()) } else { Ok(()) }
        })
    }
}
fn put_fill(s: &mut Elem, new: Elem) {
    let Some(sp) = s.child_mut("spPr") else { return };
    for k in FILLS {
        sp.remove(k);
    }
    insert(sp, new, SPPR_ORDER);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::LineLook;

    fn xml(e: &mut Editor) -> String {
        String::from_utf8(e.xml(0).unwrap().0.write()).unwrap()
    }
    fn look(e: &mut Editor, id: u32) -> crate::Look {
        let mut f = render::Fonts::default();
        e.draw(0, &mut f).unwrap().1.iter().find(|s| s.id == id).unwrap().look
    }

    #[test]
    fn a_line_changes_only_in_what_is_asked() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_line(0, (0., 0.), (100., 50.), ["none", "triangle"], [None, None]).unwrap();
        e.change_line(0, &[a], &[], &LineChange { color: Some(0x336699), transparency: Some(0.25), width: Some(3.5), dash: Some("lgDash"), ..Default::default() }).unwrap();
        assert_eq!(look(&mut e, a).line, Some(LineLook { width: 3.5, color: 0x336699, transparency: 0.25 }));
        assert_eq!(e.line_marks(0, a), Some(("lgDash", ["none", "triangle"])));
        // Only the transparency: the colour is the one it had.
        e.change_line(0, &[a], &[(0x336699, 0.25)], &LineChange { transparency: Some(0.), ends: [Some("oval"), None], ..Default::default() }).unwrap();
        assert_eq!(look(&mut e, a).line, Some(LineLook { width: 3.5, color: 0x336699, transparency: 0. }));
        assert_eq!(e.line_marks(0, a), Some(("lgDash", ["oval", "triangle"])));
        // One step to undo.
        assert!(e.undo(false));
        assert_eq!(e.line_marks(0, a), Some(("lgDash", ["none", "triangle"])));
        e.change_line(0, &[a], &[], &LineChange { on: Some(false), ..Default::default() }).unwrap();
        assert_eq!(look(&mut e, a).line, None);
    }
    #[test]
    fn fills_are_what_was_chosen() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "Rectángulo", "rect", [100., 100., 100., 50.]).unwrap();
        for f in [
            FillLook::Solid(0x102030),
            FillLook::Gradient { from: 0xFF0000, to: 0x0000FF, angle: 30., radial: false },
            FillLook::Gradient { from: 0xFFFFFF, to: 0x00FF00, angle: 0., radial: true },
            FillLook::Hatch { color: 0x800000, back: None, angle: 30., distance: 6., lines: 1 },
            FillLook::Hatch { color: 0x800000, back: Some(0xFFFF00), angle: 45., distance: 10., lines: 2 },
            FillLook::Nothing,
        ] {
            e.set_fill(0, &[a], &f, 0.).unwrap();
            assert_eq!(look(&mut e, a).fill, f);
        }
        e.set_fill(0, &[a], &FillLook::Gradient { from: 1, to: 2, angle: 0., radial: false }, 0.4).unwrap();
        assert!((look(&mut e, a).transparency.unwrap() - 0.4).abs() < 0.001);
        assert_eq!(xml(&mut e).matches("<a:alpha val=\"60000\"/>").count(), 2);
        let l = e.insert_line(0, (0., 0.), (10., 10.), ["none", "none"], [None, None]).unwrap();
        assert!(e.set_fill(0, &[l], &FillLook::Solid(0), 0.).is_err());
    }
    #[test]
    fn a_picture_fills_a_shape() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "Elipse", "ellipse", [100., 100., 100., 50.]).unwrap();
        assert!(e.set_picture_fill(0, &[a], b"no".to_vec(), "png").is_err());
        const PNG: [u8; 67] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
        e.set_picture_fill(0, &[a], PNG.to_vec(), "png").unwrap();
        assert_eq!(look(&mut e, a).fill, FillLook::Picture);
        assert!(e.undo(false));
        assert!(!xml(&mut e).contains("blipFill"));
        assert!(e.undo(true));
        assert!(xml(&mut e).contains("<a:blipFill") && !e.bytes().unwrap().is_empty());
    }
}
