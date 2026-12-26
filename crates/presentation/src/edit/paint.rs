//! The line and the area of shapes with every value chosen: width, colour, transparency, dashes
//! and heads of a line; colours, angle and spacing of a fill, or a picture in it.
use super::*;
use std::collections::{HashMap, HashSet};
use crate::look::{FillLook, Spread};
use stroke::{ARROWHEADS, DASHES, HEAD_SIZES, LINE_CAPS, LINE_JOINS};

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
    /// Instead of those, how long its dashes and its gaps are, in hundredths of its width.
    pub own_dash: Option<(u16, u16)>,
    /// Of `ARROWHEADS`: at the start and at the end.
    pub ends: [Option<&'static str>; 2],
    /// Of `HEAD_SIZES`: of those two.
    pub sizes: [Option<&'static str>; 2],
    /// Of `LINE_CAPS` and `LINE_JOINS`.
    pub cap: Option<&'static str>,
    pub join: Option<&'static str>,
}

/// How a picture fills a shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PicturePlace {
    #[default]
    Stretched,
    /// In proportion, without what does not fit.
    Covering,
    /// Repeated from one of `CORNERS` and so many points from there, at those percentages of its
    /// width and of its height.
    Tiled { size: [f32; 2], corner: u8, moved: [f32; 2] },
    /// Only one, at its size, in the middle.
    Once,
}
/// Where tiles begin, by rows.
pub const CORNERS: [&str; 9] = ["tl", "t", "tr", "l", "ctr", "r", "bl", "b", "br"];

const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

fn color_xml(pa: &str, c: u32, transparency: f32) -> String {
    let alpha = ((1. - transparency.clamp(0., 1.)) * 100_000.).round() as u32;
    let a = if alpha < 100_000 { format!("<{pa}:alpha val=\"{alpha}\"/>") } else { String::new() };
    format!("<{pa}:srgbClr val=\"{:06X}\">{a}</{pa}:srgbClr>", c & 0xFF_FFFF)
}
/// The element of a fill; of a hatch, the preset that looks most like it.
pub(super) fn fill_xml(pa: &str, fill: &FillLook, transparency: f32) -> R<String> {
    let c = |v: u32| color_xml(pa, v, transparency);
    Ok(match *fill {
        FillLook::Nothing => format!("<{pa}:noFill/>"),
        FillLook::Solid(v) => format!("<{pa}:solidFill>{}</{pa}:solidFill>", c(v)),
        FillLook::Gradient(g) => {
            let part = |v: f32| (v.clamp(0., 1.) as f64 * 100_000.).round() as i64;
            let [l, t, r, b] = g.focus;
            let from = |path: &str| format!("<{pa}:path path=\"{path}\"><{pa}:fillToRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/></{pa}:path>", part(l), part(t), 100_000 - part(r), 100_000 - part(b));
            let way = match g.spread {
                Spread::Radial => from("circle"),
                Spread::Rectangular => from("rect"),
                _ => format!("<{pa}:lin ang=\"{}\" scaled=\"0\"/>", (g.angle.rem_euclid(360.) as f64 * 60_000.).round() as i64 % 21_600_000),
            };
            let stops: String = g.written().iter().map(|s| format!("<{pa}:gs pos=\"{}\">{}</{pa}:gs>", part(s.0), color_xml(pa, s.1, 1. - s.2 * (1. - transparency)))).collect();
            format!("<{pa}:gradFill rotWithShape=\"1\"><{pa}:gsLst>{stops}</{pa}:gsLst>{way}</{pa}:gradFill>")
        }
        FillLook::Pattern { prst, front, back } => format!("<{pa}:pattFill prst=\"{prst}\"><{pa}:fgClr>{}</{pa}:fgClr><{pa}:bgClr>{}</{pa}:bgClr></{pa}:pattFill>", color_xml(pa, front, 0.), color_xml(pa, back, 0.)),
        FillLook::Hatch { color, back, angle, lines, .. } => {
            let back = match back {
                Some(b) => c(b),
                None => format!("<{pa}:srgbClr val=\"FFFFFF\"><{pa}:alpha val=\"0\"/></{pa}:srgbClr>"),
            };
            format!("<{pa}:pattFill prst=\"{}\"><{pa}:fgClr>{}</{pa}:fgClr><{pa}:bgClr>{back}</{pa}:bgClr></{pa}:pattFill>", nearest_pattern(angle, lines), color_xml(pa, color, 0.))
        }
        FillLook::Picture | FillLook::Other => return Err("elige antes una forma con relleno".into()),
    })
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
        let mut f = scoped(&x.0)?.elems().find(|e| e.id == id)?.clone();
        let s = sites_mut(&mut f).into_iter().next()?;
        let ln = s.child("spPr").and_then(|p| p.child("ln"));
        let known = |t: &[(&'static str, &'static str)], v: Option<String>| t.iter().find(|x| Some(x.1) == v.as_deref()).map(|x| x.1);
        let end = |k: &str| known(&ARROWHEADS, ln.and_then(|l| l.child(k)).and_then(|e| e.attr("type"))).unwrap_or("none");
        // The dashes not offered are shown as the nearest one.
        let dash = ln.and_then(ooxml::dash::of_elem);
        let dash = known(&DASHES, dash.clone()).unwrap_or(match dash.as_deref() {
            None => "solid",
            Some("dot") => "sysDot",
            Some("lgDashDot" | "lgDashDotDot" | "sysDashDot" | "sysDashDotDot") => "dashDot",
            Some(_) => "dash",
        });
        Some((dash, [end("headEnd"), end("tailEnd")]))
    }
    /// The dash and the gap of that line, if they are its own (`LineChange::own_dash`).
    pub fn line_own_dash(&mut self, i: usize, id: u32) -> Option<(u16, u16)> {
        let x = self.xml(i).ok()?;
        let mut f = scoped(&x.0)?.elems().find(|e| e.id == id)?.clone();
        let s = sites_mut(&mut f).into_iter().next()?;
        ooxml::dash::own_elem(s.child("spPr")?.child("ln")?)
    }
    /// Ends and corners of that line, and the sizes of its heads: positions in `LINE_CAPS`,
    /// `LINE_JOINS` and `HEAD_SIZES`. What it leaves to the theme shows as the usual.
    pub fn line_finish(&mut self, i: usize, id: u32) -> (usize, usize, [usize; 2]) {
        let read = |e: &mut Self| {
            let x = e.xml(i).ok()?;
            let mut f = scoped(&x.0)?.elems().find(|e| e.id == id)?.clone();
            let s = sites_mut(&mut f).into_iter().next()?;
            let ln = s.child("spPr").and_then(|p| p.child("ln"))?;
            let cap = ln.attr("cap").and_then(|c| LINE_CAPS.iter().position(|x| x.1 == c)).unwrap_or(0);
            let join = LINE_JOINS.iter().position(|x| ln.child(x.1).is_some()).unwrap_or(0);
            // Of one that is not there, what a new one has.
            let size = |k: &str| match ln.child(k).filter(|e| !matches!(e.attr("type").as_deref(), None | Some("none"))) {
                Some(e) => e.attr("w").and_then(|w| HEAD_SIZES.iter().position(|x| x.1 == w)).unwrap_or(1),
                None => 2,
            };
            Some((cap, join, [size("headEnd"), size("tailEnd")]))
        };
        read(self).unwrap_or((0, 0, [2, 2]))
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
            if let Some(d) = c.own_dash {
                e.set_own_dash(i, ids, d)?;
            }
            if c.ends.iter().any(Option::is_some) {
                e.set_arrowheads(i, ids, c.ends[0], c.ends[1])?;
            }
            if c.cap.is_some() || c.join.is_some() || c.sizes.iter().any(Option::is_some) {
                e.finish_line(i, ids, c.cap, c.join, c.sizes)?;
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
            let xml = fill_xml(&pa, fill, transparency)?;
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
    /// How the picture that fills a shape is placed, if it has one.
    pub fn picture_place(&mut self, i: usize, id: u32) -> Option<PicturePlace> {
        let x = self.xml(i).ok()?;
        let mut f = scoped(&x.0)?.elems().find(|e| e.id == id)?.clone();
        let s = sites_mut(&mut f).into_iter().find(|s| s.is("sp"))?;
        let b = s.child("spPr")?.child("blipFill")?;
        let n = |e: &Elem, k: &str| e.attr(k).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.);
        if let Some(t) = b.child("tile") {
            let corner = t.attr("algn").unwrap_or_default();
            let size = ["sx", "sy"].map(|k| if t.attr(k).is_some() { n(t, k) / 1000. } else { 100. });
            return Some(PicturePlace::Tiled { size, moved: ["tx", "ty"].map(|k| n(t, k) / 12_700.), corner: CORNERS.iter().position(|c| *c == corner).unwrap_or(0) as u8 });
        }
        let some = |e: Option<&Elem>| e.is_some_and(|e| ["l", "t", "r", "b"].iter().any(|k| n(e, k).abs() > 1.));
        Some(if some(b.child("stretch").and_then(|e| e.child("fillRect"))) {
            PicturePlace::Once
        } else if some(b.child("srcRect")) {
            PicturePlace::Covering
        } else {
            PicturePlace::Stretched
        })
    }
    /// Places the picture that fills each of these shapes, given with their boxes.
    pub fn set_picture_place(&mut self, i: usize, shapes: &[(u32, [f32; 4])], place: PicturePlace) -> R<()> {
        let rels = self.xml(i)?.1.clone();
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let targets = list_rels(&rels, dir_of(&part));
        let mut used = HashSet::new();
        for f in scoped(&self.xml(i)?.0).into_iter().flat_map(|r| r.elems()).filter(|e| shapes.iter().any(|s| s.0 == e.id)) {
            f.walk(&mut |e| used.extend(e.is("blip").then(|| e.attributes().into_iter().find(|a| a.0.ends_with(":embed")).map(|a| a.1)).flatten()));
        }
        // In points, at 96 pixels per inch.
        let mut sizes: HashMap<String, (f32, f32)> = HashMap::new();
        for rid in used {
            let size = targets.get(&rid).filter(|r| !r.external).and_then(|t| render::canvas::image_size(&self.q.part(&t.target).ok()?));
            if let Some((w, h, _)) = size {
                sizes.insert(rid, (w.max(1) as f32 * 0.75, h.max(1) as f32 * 0.75));
            }
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let rp = prefix(&mut x.0.root, RNS, "r");
            let mut any = false;
            for (id, [_, _, w, h]) in shapes {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f).into_iter().filter(|s| s.is("sp")) {
                    let Some(b) = s.child_mut("spPr").and_then(|p| p.child_mut("blipFill")) else { continue };
                    let rid = b.child("blip").and_then(|b| b.attr(&format!("{rp}:embed"))).unwrap_or_default();
                    let own = sizes.get(&rid).copied();
                    let way = match place {
                        PicturePlace::Tiled { size, corner, moved } => {
                            let [w, h] = size.map(|k| ((k.clamp(1., 1000.) * 1000.).round() as i64).to_string());
                            let [x0, y0] = moved.map(|v| ((v.clamp(-4000., 4000.) as f64 * 12_700.).round() as i64).to_string());
                            // The rest of what it says of the tiles stays.
                            let mut t = b.child("tile").cloned().unwrap_or_else(|| x.0.from_text(&format!("<{pa}:tile flip=\"none\"/>")));
                            for (n, v) in [("tx", x0), ("ty", y0), ("sx", w), ("sy", h), ("algn", CORNERS[corner as usize % CORNERS.len()].to_string())] {
                                t.set_attr(n, &v);
                            }
                            t
                        }
                        PicturePlace::Once => {
                            let (pw, ph) = own.ok_or("esa imagen no se puede leer")?;
                            let side = |room: f32, own: f32| ((room - own) / 2. / room.max(0.1) * 100_000.).round() as i64;
                            let (a, d) = (side(*w, pw), side(*h, ph));
                            x.0.from_text(&format!("<{pa}:stretch><{pa}:fillRect l=\"{a}\" t=\"{d}\" r=\"{a}\" b=\"{d}\"/></{pa}:stretch>"))
                        }
                        _ => x.0.from_text(&format!("<{pa}:stretch><{pa}:fillRect/></{pa}:stretch>")),
                    };
                    let crop = if let PicturePlace::Covering = place {
                        let (pw, ph) = own.ok_or("esa imagen no se puede leer")?;
                        let k = (w / pw).max(h / ph).max(1e-6);
                        let side = |room: f32, own: f32| ((1. - room / (own * k)) / 2. * 100_000.).round().max(0.) as i64;
                        let (a, d) = (side(*w, pw), side(*h, ph));
                        format!("<{pa}:srcRect l=\"{a}\" t=\"{d}\" r=\"{a}\" b=\"{d}\"/>")
                    } else {
                        format!("<{pa}:srcRect/>")
                    };
                    for k in ["srcRect", "tile", "stretch"] {
                        b.remove(k);
                    }
                    b.children.push(Child::E(x.0.from_text(&crop)));
                    b.children.push(Child::E(way));
                    any = true;
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            if any { Ok(()) } else { Err("elige antes una forma con relleno".into()) }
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
    s.remove_attr("useBgFill");
    let Some(sp) = s.child_mut("spPr") else { return };
    for k in FILLS {
        sp.remove(k);
    }
    insert(sp, new, SPPR_ORDER);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{Gradient, LineLook, Stops};

    fn xml(e: &mut Editor) -> String {
        String::from_utf8(e.xml(0).unwrap().0.write()).unwrap()
    }
    fn look(e: &mut Editor, id: u32) -> crate::Look {
        let mut f = render::Fonts::default();
        e.draw(0, &mut f).unwrap().1.iter().find(|s| s.id == id).unwrap().look
    }

    /// Once it is given a fill, it is no longer that of the background.
    #[test]
    fn a_fill_instead_of_the_background() {
        for way in 0..3 {
            let mut e = Editor::blank_drawing();
            let a = e.insert_shape(0, 0, [0., 0., 100., 50.]).unwrap();
            e.make(None, |e| {
                Editor::shape_mut(&mut e.touch(0)?.0, a)?.set_attr("useBgFill", "1");
                Ok(())
            }).unwrap();
            assert!(xml(&mut e).contains("useBgFill"));
            match way {
                0 => e.set_fill(0, &[a], &FillLook::Solid(0x336699), 0.).unwrap(),
                1 => e.set_color(0, &[a], false, Some(0x336699)).unwrap(),
                _ => e.poner_estilo_relleno(0, &[a], crate::edit::FillStyle::Gradient(0)).unwrap(),
            }
            assert!(!xml(&mut e).contains("useBgFill"), "{way}");
            assert!(e.undo(false) && xml(&mut e).contains("useBgFill"), "{way}");
        }
    }
    /// As LibreOffice writes them if the ends of the line are not flat: they were seen as a continuous line.
    #[test]
    fn dashes_with_lengths_of_their_own() {
        let ln = r#"<a:ln w="36000" cap="rnd"><a:solidFill><a:srgbClr val="112233"/></a:solidFill><a:custDash><a:ds d="899000" sp="201000"/></a:custDash></a:ln>"#;
        let mut e = Editor::blank_drawing();
        let a = e.insert_shape(0, 0, [10., 10., 100., 50.]).unwrap();
        e.set_color(0, &[a], true, Some(0x112233)).unwrap();
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
        let (i, j) = (x.find("<a:ln").unwrap(), x.find("</a:ln>").unwrap() + 7);
        q.set("ppt/slides/slide1.xml", format!("{}{ln}{}", &x[..i], &x[j..]).into_bytes());
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        let (p, shapes) = e.draw(0, &mut render::Fonts::default()).unwrap();
        let a = shapes[0].id;
        assert_eq!(e.line_marks(0, a).unwrap().0, "lgDash");
        assert!(format!("{:?}", p.commands).contains("dash: Pattern([8, 3])"), "{:?}", p.commands);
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
    fn ends_corners_and_sizes_of_the_heads() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_line(0, (0., 0.), (100., 50.), ["none", "triangle"], [None, None]).unwrap();
        assert_eq!(e.line_finish(0, a), (0, 0, [2, 2]));
        e.change_line(0, &[a], &[], &LineChange { cap: Some("rnd"), join: Some("bevel"), sizes: [None, Some("sm")], ..Default::default() }).unwrap();
        assert_eq!(e.line_finish(0, a), (1, 2, [2, 0]));
        let mut f = render::Fonts::default();
        let page = e.page(0, &mut f).unwrap();
        assert!(page.commands.iter().any(|c| matches!(c, render::Command::Figure(g) if g.stroke.is_some_and(|s| s.cap == render::LineCap::Round && s.join == render::LineJoin::Bevel))));
        // Another head keeps the size, and another corner replaces the one there was.
        e.change_line(0, &[a], &[], &LineChange { ends: [None, Some("oval")], join: Some("miter"), ..Default::default() }).unwrap();
        assert_eq!(e.line_finish(0, a), (1, 0, [2, 0]));
        let x = xml(&mut e);
        assert!(!x.contains("bevel") && x.contains("<a:miter lim=\"800000\"/><a:tailEnd type=\"oval\" w=\"sm\" len=\"sm\"/>"), "{x}");
        assert!(e.undo(false));
        assert_eq!(e.line_finish(0, a), (1, 2, [2, 0]));
    }
    #[test]
    fn fills_are_what_was_chosen() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "Rectángulo", "rect", [100., 100., 100., 50.]).unwrap();
        for f in [
            FillLook::Solid(0x102030),
            FillLook::Gradient(Gradient { angle: 30., ..Gradient::two(0xFF0000, 0x0000FF) }),
            FillLook::Gradient(Gradient { spread: Spread::Radial, focus: [0.25, 0.75, 0.25, 0.75], ..Gradient::two(0xFFFFFF, 0x00FF00) }),
            FillLook::Gradient(Gradient { spread: Spread::Rectangular, focus: [0.25, 0.5, 0.5, 0.75], ..Gradient::two(0xFFFFFF, 0x00FF00) }),
            FillLook::Gradient(Gradient { spread: Spread::Mirrored, angle: 90., ..Gradient::two(0xFFFFFF, 0x00FF00) }),
            FillLook::Gradient(Gradient { stops: Stops::new(&[(0., 1, 1.), (0.25, 2, 0.5), (0.5, 3, 1.), (1., 4, 0.)]).unwrap(), spread: Spread::Mirrored, ..Gradient::two(0, 0) }),
            FillLook::Gradient(Gradient { stops: Stops::new(&[(0., 1, 1.), (0.25, 2, 0.5), (1., 4, 0.)]).unwrap(), ..Gradient::two(0, 0) }),
            FillLook::Pattern { prst: "horzBrick", front: 0x800000, back: 0xFFFFEE },
            FillLook::Hatch { color: 0x800000, back: None, angle: 30., distance: 6., lines: 1 },
            FillLook::Hatch { color: 0x800000, back: Some(0xFFFF00), angle: 45., distance: 10., lines: 2 },
            FillLook::Nothing,
        ] {
            e.set_fill(0, &[a], &f, 0.).unwrap();
            assert_eq!(look(&mut e, a).fill, f);
            assert_eq!(crate::look::sample(&f, 0., [0., 0., 60., 40.]).is_empty(), f == FillLook::Nothing);
        }
        e.set_fill(0, &[a], &FillLook::Gradient(Gradient::two(1, 2)), 0.4).unwrap();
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
        for p in [PicturePlace::Tiled { size: [50., 75.], corner: 4, moved: [10., -5.] }, PicturePlace::Covering, PicturePlace::Once, PicturePlace::Stretched] {
            e.set_picture_place(0, &[(a, [100., 100., 100., 50.])], p).unwrap();
            assert_eq!(e.picture_place(0, a), Some(p));
            assert_eq!(look(&mut e, a).fill, FillLook::Picture);
            assert!(e.undo(false));
        }
        // A square in a box twice as wide: a quarter goes from above and another from below.
        e.set_picture_place(0, &[(a, [100., 100., 100., 50.])], PicturePlace::Covering).unwrap();
        assert!(xml(&mut e).contains("<a:srcRect l=\"0\" t=\"25000\" r=\"0\" b=\"25000\"/>"));
        assert!(e.undo(false));
        let r = e.insert_geometry(0, "Rectángulo", "rect", [0., 0., 9., 9.]).unwrap();
        assert!(e.picture_place(0, r).is_none() && e.set_picture_place(0, &[(r, [0., 0., 9., 9.])], PicturePlace::Once).is_err());
        assert!(e.undo(false));
        assert!(e.undo(false));
        assert!(!xml(&mut e).contains("blipFill"));
        assert!(e.undo(true));
        assert!(xml(&mut e).contains("<a:blipFill") && !e.bytes().unwrap().is_empty());
    }
}
