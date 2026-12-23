//! Fill styles of RustyDraw (and of slide shapes): transparency, gradients and hatches, built
//! from the shape's current fill colour so the colour scheme carries over.
use ooxml::light_sort::LightSort as _;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FillStyle {
    /// Transparency of the fill, from 0 to 100 %.
    Transparency(u8),
    /// From the fill colour to white: 0 left to right, 1 top to bottom, 2 diagonal, 3 radial.
    Gradient(u8),
    /// Hatch preset (`horz`, `vert`, `upDiag`, `dnDiag`, `cross`, `diagCross`) in the fill
    /// colour over white.
    Hatch(&'static str),
    /// Back to a plain colour, the first one of the fill.
    Solid,
}

/// Hatch presets offered, with their names.
pub const HATCHES: [(&str, &str); 6] = [("Líneas horizontales", "horz"), ("Líneas verticales", "vert"), ("Diagonales ascendentes", "upDiag"), ("Diagonales descendentes", "dnDiag"), ("Cuadrícula", "cross"), ("Cuadrícula diagonal", "diagCross")];

/// Colour element (`srgbClr`, `schemeClr`…) of the fill a shape shows, from its own fill or from
/// its theme style.
fn fill_color(s: &Elem) -> Option<Elem> {
    let sp = s.child("spPr")?;
    let es_color = |e: &&Elem| matches!(e.local(), "srgbClr" | "schemeClr" | "sysClr" | "prstClr" | "scrgbClr" | "hslClr");
    let own = sp.child("solidFill").and_then(|f| f.elems().find(es_color)).or_else(|| sp.child("gradFill").and_then(|g| g.child("gsLst")).and_then(|l| l.elems().next()).and_then(|g| g.elems().find(es_color))).or_else(|| sp.child("pattFill").and_then(|p| p.child("fgClr")).and_then(|c| c.elems().find(es_color)));
    if sp.child("noFill").is_some() {
        return None;
    }
    own.or_else(|| s.child("style")?.child("fillRef")?.elems().find(es_color)).cloned()
}

/// `c` with `alpha` (0 to 100 000), or without it.
fn with_alpha(a: &mut Tree, c: &Elem, alpha: Option<u32>, pa: &str) -> Elem {
    let mut c = a.copy(c);
    c.children.retain(|h| !matches!(h, Child::E(e) if e.is("alpha")));
    if let Some(v) = alpha {
        let mut e = a.new(&format!("{pa}:alpha"));
        e.set_attr("val", &v.to_string());
        c.children.push(Child::E(e));
    }
    c
}
/// Alpha of a colour element (100 000 if opaque).
fn alpha_of(c: &Elem) -> Option<u32> {
    c.elems().find(|e| e.is("alpha")).and_then(|e| e.attr("val")).and_then(|v| v.parse().ok())
}

impl Editor {
    /// Changes the fill style of the shapes (pictures and lines are left alone).
    pub fn poner_estilo_relleno(&mut self, i: usize, ids: &[u32], style: FillStyle) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut n = 0;
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    if !s.is("sp") || s.child("spPr").is_none() {
                        continue;
                    }
                    let base = fill_color(s).unwrap_or_else(|| x.0.from_text(&format!("<{pa}:srgbClr val=\"4472C4\"/>")));
                    let alpha = alpha_of(&base);
                    let blank = x.0.from_text(&format!("<{pa}:srgbClr val=\"FFFFFF\"/>"));
                    let txt = |a: &mut Tree, name: &str| a.new(&format!("{pa}:{name}"));
                    let new = match style {
                        FillStyle::Transparency(t) => {
                            let v = (100 - t.min(100) as u32) * 1000;
                            let alpha = (v < 100_000).then_some(v);
                            let sp = s.child("spPr").expect("spPr");
                            if let Some(g) = sp.child("gradFill") {
                                // Every stop gets the same transparency.
                                let mut g = g.clone();
                                for gs in g.child_mut("gsLst").into_iter().flat_map(|l| l.elems_mut()) {
                                    let colors: Vec<Elem> = gs.elems().cloned().collect();
                                    gs.children.clear();
                                    for c in colors {
                                        let c = with_alpha(&mut x.0, &c, alpha, &pa);
                                        gs.children.push(Child::E(c));
                                    }
                                }
                                g
                            } else {
                                let mut sf = txt(&mut x.0, "solidFill");
                                let c = with_alpha(&mut x.0, &base, alpha, &pa);
                                sf.children.push(Child::E(c));
                                sf
                            }
                        }
                        FillStyle::Gradient(k) => {
                            let a0 = with_alpha(&mut x.0, &base, alpha, &pa);
                            let a1 = with_alpha(&mut x.0, &blank, alpha, &pa);
                            let pos = |a: &mut Tree, p: &str, c: Elem| {
                                let mut gs = a.new(&format!("{pa}:gs"));
                                gs.set_attr("pos", p);
                                gs.children.push(Child::E(c));
                                gs
                            };
                            let mut l = txt(&mut x.0, "gsLst");
                            // Radial: white in the middle, the colour outside.
                            let (p0, p1) = if k == 3 { ("100000", "0") } else { ("0", "100000") };
                            l.children.push(Child::E(pos(&mut x.0, p0, a0)));
                            l.children.push(Child::E(pos(&mut x.0, p1, a1)));
                            l.children.light_sort_by_key(|h| if let Child::E(e) = h { e.attr("pos").and_then(|p| p.parse::<u32>().ok()).unwrap_or(0) } else { 0 });
                            let mut g = txt(&mut x.0, "gradFill");
                            g.set_attr("rotWithShape", "1");
                            g.children.push(Child::E(l));
                            let dir = match k {
                                3 => format!("<{pa}:path path=\"circle\"><{pa}:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></{pa}:path>"),
                                1 => format!("<{pa}:lin ang=\"5400000\" scaled=\"0\"/>"),
                                2 => format!("<{pa}:lin ang=\"2700000\" scaled=\"0\"/>"),
                                _ => format!("<{pa}:lin ang=\"0\" scaled=\"0\"/>"),
                            };
                            let d = x.0.from_text(&dir);
                            g.children.push(Child::E(d));
                            g
                        }
                        FillStyle::Hatch(prst) => {
                            let prst = HATCHES.iter().find(|h| h.1 == prst).map_or("horz", |h| h.1);
                            let mut p = txt(&mut x.0, "pattFill");
                            p.set_attr("prst", prst);
                            let mut fg = txt(&mut x.0, "fgClr");
                            let c = with_alpha(&mut x.0, &base, None, &pa);
                            fg.children.push(Child::E(c));
                            let mut bg = txt(&mut x.0, "bgClr");
                            bg.children.push(Child::E(blank));
                            p.children.push(Child::E(fg));
                            p.children.push(Child::E(bg));
                            p
                        }
                        FillStyle::Solid => {
                            let mut sf = txt(&mut x.0, "solidFill");
                            let c = with_alpha(&mut x.0, &base, alpha, &pa);
                            sf.children.push(Child::E(c));
                            sf
                        }
                    };
                    s.remove_attr("useBgFill");
                    let sp = s.child_mut("spPr").expect("spPr");
                    for k in ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"] {
                        sp.remove(k);
                    }
                    insert(sp, new, SPPR_ORDER);
                    n += 1;
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            if n == 0 {
                return Err("elige antes una forma con relleno".into());
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xml(e: &mut Editor) -> String {
        String::from_utf8(e.xml(0).unwrap().0.write()).unwrap()
    }

    #[test]
    fn transparency_gradients_and_hatches() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "Rectángulo", "rect", [100., 100., 100., 50.]).unwrap();
        // From the theme style's colour.
        e.poner_estilo_relleno(0, &[a], FillStyle::Transparency(40)).unwrap();
        let s = xml(&mut e);
        assert!(s.contains("<a:solidFill><a:schemeClr val=\"accent1\"><a:alpha val=\"60000\"/></a:schemeClr></a:solidFill>"), "{s}");
        e.set_color(0, &[a], false, Some(0x336699)).unwrap();
        e.poner_estilo_relleno(0, &[a], FillStyle::Gradient(1)).unwrap();
        let s = xml(&mut e);
        assert!(s.contains("<a:gs pos=\"0\"><a:srgbClr val=\"336699\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"FFFFFF\"/></a:gs>") && s.contains("ang=\"5400000\""), "{s}");
        assert!(!s.contains("solidFill"));
        // Transparency on a gradient goes to every stop.
        e.poner_estilo_relleno(0, &[a], FillStyle::Transparency(50)).unwrap();
        assert_eq!(xml(&mut e).matches("<a:alpha val=\"50000\"/>").count(), 2);
        e.poner_estilo_relleno(0, &[a], FillStyle::Transparency(0)).unwrap();
        assert!(!xml(&mut e).contains("alpha"));
        e.poner_estilo_relleno(0, &[a], FillStyle::Hatch("diagCross")).unwrap();
        let s = xml(&mut e);
        assert!(s.contains("<a:pattFill prst=\"diagCross\"><a:fgClr><a:srgbClr val=\"336699\"/></a:fgClr><a:bgClr><a:srgbClr val=\"FFFFFF\"/></a:bgClr></a:pattFill>"), "{s}");
        // Drawn as lines.
        let mut f = render::Fonts::default();
        let (p, _) = e.draw(0, &mut f).unwrap();
        assert!(p.commands.iter().filter(|o| matches!(o, Command::Line { color: 0x336699, .. })).count() > 10);
        e.poner_estilo_relleno(0, &[a], FillStyle::Solid).unwrap();
        assert!(xml(&mut e).contains("<a:solidFill><a:srgbClr val=\"336699\"/></a:solidFill>"));
        // Radial and undo.
        e.poner_estilo_relleno(0, &[a], FillStyle::Gradient(3)).unwrap();
        assert!(xml(&mut e).contains("path=\"circle\""));
        assert!(e.undo(false));
        assert!(!xml(&mut e).contains("path=\"circle\""));
        let l = e.insert_line(0, (0., 0.), (10., 10.), ["none", "none"], [None, None]).unwrap();
        assert!(e.poner_estilo_relleno(0, &[l], FillStyle::Gradient(0)).is_err());
    }
}
