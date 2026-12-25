//! The connectors of a slide or a drawing: their kind, and where the leg across goes. The way they go
//! is in `ooxml::connector`.
use super::*;

pub use ooxml::connector::ConnectorKind;
pub(crate) use ooxml::connector::{route, same_side, vertical, ROUND};

/// First adjust value of a connector.
pub(crate) fn bend_of(e: &Elem) -> Option<f32> {
    let g = e.child("spPr")?.child("prstGeom")?.child("avLst")?.elems().find(|g| g.is("gd"))?.attr("fmla")?;
    g.strip_prefix("val ")?.trim().parse().ok().filter(|v: &f32| v.is_finite())
}
/// How far a connector that goes round now is from its shapes.
pub(crate) fn out_of(e: &Elem, side: u8) -> Option<f32> {
    ooxml::connector::out_of(&xf_of(e)?, bend_of(e)?, side)
}
pub(crate) fn set_bend(a: &mut Tree, e: &mut Elem, v: i64, pa: &str) {
    let l = a.from_text(&format!("<{pa}:avLst><{pa}:gd name=\"adj1\" fmla=\"val {v}\"/></{pa}:avLst>"));
    if let Some(g) = e.child_mut("spPr").and_then(|s| s.child_mut("prstGeom")) {
        g.remove("avLst");
        g.children.push(Child::E(l));
    }
}

/// Preset geometry of a shape element (`prstGeom prst`).
pub(crate) fn preset_of(e: &Elem) -> Option<String> {
    e.child("spPr")?.child("prstGeom")?.attr("prst")
}

/// Sets the preset geometry of a shape element that has one.
pub(crate) fn set_preset(e: &mut Elem, prst: &str) {
    if let Some(g) = e.child_mut("spPr").and_then(|s| s.child_mut("prstGeom")) {
        g.set_attr("prst", prst);
        // Adjust values of another preset would bend it wrongly.
        if let Some(av) = g.child_mut("avLst") {
            av.children.clear();
        }
    }
}

impl Editor {
    /// A connector of `kind` from `a` to `b` (slide points), with arrowheads `arrowheads` and its ends
    /// glued to shapes if `joins` says so.
    pub fn insertar_conector(&mut self, i: usize, a: (f32, f32), b: (f32, f32), arrowheads: [&str; 2], joins: [Option<Union>; 2], kind: ConnectorKind) -> R<u32> {
        let sites = joins.map(|u| u.map(|u| u.position % 4));
        let (_, prst) = route(kind, a, b, sites[0], sites[1]);
        self.insertar_linea_geo(i, a, b, arrowheads, joins, Some(&prst))
    }
    /// Kind of a connector or line shape, if it is one.
    pub fn tipo_conector(&mut self, i: usize, id: u32) -> Option<ConnectorKind> {
        let x = self.xml(i).ok()?;
        let e = scoped(&x.0)?.elems().find(|e| e.id == id)?;
        if !label::is_connector(e) {
            return None;
        }
        ConnectorKind::of_preset(&preset_of(e)?)
    }
    /// Changes the kind of the connectors (and lines) among `ids`; other shapes are left alone.
    pub fn poner_tipo_conector(&mut self, i: usize, ids: &[u32], kind: ConnectorKind) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let own = label::sites_of(&x.0.root);
            let mut n = 0;
            for id in ids {
                let Ok(f) = Self::shape_mut(&mut x.0, *id) else { continue };
                if !label::is_connector(f) || preset_of(f).and_then(|p| ConnectorKind::of_preset(&p)).is_none() {
                    continue;
                }
                let mut f = f.clone();
                let Some(g) = xf_of(&f) else { continue };
                let [a, b] = g.ends();
                let sites = joins_of(&f, &own).map(|u| u.map(|u| u.1));
                let (g, prst) = route(kind, a, b, sites[0], sites[1]);
                set_preset(&mut f, &prst);
                set_xf(&mut x.0, &mut f, g, &pa);
                label::place(&mut f);
                *Self::shape_mut(&mut x.0, *id)? = f;
                n += 1;
            }
            if n == 0 {
                return Err("elige antes un conector".into());
            }
            reconnect_all_of(&mut x.0, ids);
            Ok(())
        })
    }
}

/// Where the leg across of an elbow or curved connector goes, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leg {
    /// From half way, to the right or down.
    Middle(f32),
    /// Out of both shapes, when it leaves and arrives by the same side.
    Around(f32),
}
/// The leg of a connector that has only one across, with its ends.
fn leg_of(e: &Elem, own: &label::Sites) -> Option<(Leg, f32, f32)> {
    let kind = ConnectorKind::of_preset(&preset_of(e)?)?;
    if kind == ConnectorKind::Straight || !label::is_connector(e) || !preset_of(e)?.ends_with('3') {
        return None;
    }
    let g = xf_of(e)?;
    if let Some(side) = same_side(joins_of(e, own).map(|u| u.map(|u| u.1))) {
        let [p, q] = g.ends().map(|p| if vertical(side) { p.1 } else { p.0 });
        return Some((Leg::Around(out_of(e, side).unwrap_or(ROUND)), p, q));
    }
    let upright = (g.rot.rem_euclid(180.) - 90.).abs() < 45.;
    let [p, q] = g.ends().map(|p| if upright { p.1 } else { p.0 });
    Some((Leg::Middle((q - p) * (bend_of(e).unwrap_or(50_000.) / 100_000. - 0.5)), p, q))
}
impl Editor {
    /// Where the leg across of a connector is, if it has one to move.
    pub fn connector_leg(&mut self, i: usize, id: u32) -> Option<Leg> {
        let x = self.xml(i).ok()?;
        let own = label::sites_of(&x.0.root);
        Some(leg_of(scoped(&x.0)?.elems().find(|e| e.id == id)?, &own)?.0)
    }
    /// Puts it `v` points from where it is counted, as `connector_leg` says it.
    pub fn set_connector_leg(&mut self, i: usize, id: u32, v: f32) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let own = label::sites_of(&x.0.root);
            let mut f = Self::shape_mut(&mut x.0, id)?.clone();
            let (leg, p, q) = leg_of(&f, &own).ok_or("elige antes un conector")?;
            if (q - p).abs() < 0.05 {
                return Err("los extremos del conector están a la misma altura".into());
            }
            let edge = match leg {
                Leg::Middle(_) => (p + q) / 2. + v,
                Leg::Around(_) => {
                    let side = same_side(joins_of(&f, &own).map(|u| u.map(|u| u.1))).unwrap_or(0);
                    let v = v.clamp(2., 1999.);
                    if side < 2 { p.min(q) - v } else { p.max(q) + v }
                }
            };
            set_bend(&mut x.0, &mut f, (((edge - p) / (q - p)) as f64 * 100_000.).clamp(-2e9, 2e9).round() as i64, &pa);
            label::place(&mut f);
            *Self::shape_mut(&mut x.0, id)? = f;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05
    }
    fn ends(e: &mut Editor, id: u32) -> [(f32, f32); 2] {
        let (c, rot, fh, fv) = e.site_of(0, id).unwrap();
        Xf { x: c[0], y: c[1], w: c[2], h: c[3], rot, fh, fv }.ends()
    }
    #[test]
    fn a_connector_leaves_a_turned_shape_by_the_side_seen() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "a", "rect", [200., 40., 120., 40.]).unwrap();
        let b = e.insert_geometry(0, "b", "rect", [160., 200., 120., 40.]).unwrap();
        let c = e.insertar_conector(0, (260., 80.), (220., 200.), ["none", "triangle"], [Some(Union { shape: a, position: 2 }), Some(Union { shape: b, position: 0 })], ConnectorKind::Standard).unwrap();
        let (_, before, ..) = e.site_of(0, c).unwrap();
        assert_eq!((before, preset(&mut e, c).as_str()), (90., "bentConnector3"), "down, across and down");
        let boxes = [(a, [200., 40., 120., 40.]), (b, [160., 200., 120., 40.]), (c, [220., 80., 40., 120.])];
        let g = e.group_shapes(0, &boxes).unwrap();
        e.rotate_shapes(0, &[(g, [160., 40., 160., 200.], 90.)]).unwrap();
        let loose = e.ungroup(0, g).unwrap();
        // What was the bottom of the first one looks to the left now. Half a turn is the same path.
        let (_, rot, ..) = e.site_of(0, loose[2]).unwrap();
        assert_eq!((rot % 180., preset(&mut e, loose[2]).as_str()), (0., "bentConnector3"), "across, down and across");
        assert_eq!(e.joins(0, loose[2]).map(|u| u.unwrap().position), [2, 0]);
    }
    fn preset(e: &mut Editor, id: u32) -> String {
        let x = e.xml(0).unwrap();
        preset_of(scoped(&x.0).unwrap().elems().find(|f| f.id == id).unwrap()).unwrap()
    }

    #[test]
    fn route_keeps_the_ends_in_every_direction() {
        for (a, b) in [((10., 20.), (110., 220.)), ((110., 20.), (10., 220.)), ((10., 220.), (110., 20.)), ((110., 220.), (10., 20.)), ((50., 10.), (50., 90.))] {
            for (s0, s1) in [(None, None), (Some(1), Some(3)), (Some(0), Some(2)), (Some(3), Some(0)), (Some(2), Some(1)), (Some(2), None)] {
                for kind in ConnectorKind::ALL {
                    let (g, prst) = route(kind, a, b, s0, s1);
                    let [p, q] = g.ends();
                    assert!(near(p, a) && near(q, b), "{kind:?} {s0:?} {s1:?}: {p:?} {q:?} instead of {a:?} {b:?}");
                    assert_eq!(ConnectorKind::of_preset(&prst), Some(kind), "{prst}");
                }
            }
        }
        // Vertical first from a top or bottom site; one bend when the directions differ.
        assert_eq!(route(ConnectorKind::Standard, (0., 0.), (10., 10.), Some(2), Some(0)).0.rot, 90.);
        assert_eq!(route(ConnectorKind::Standard, (0., 0.), (10., 10.), Some(3), Some(1)).1, "bentConnector3");
        assert_eq!(route(ConnectorKind::Curved, (0., 0.), (10., 10.), Some(3), Some(0)).1, "curvedConnector2");
    }

    #[test]
    fn elbow_connectors_follow_and_turn() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "Rectángulo", "rect", [100., 100., 100., 50.]).unwrap();
        let b = e.insert_geometry(0, "Elipse", "ellipse", [400., 300., 100., 50.]).unwrap();
        let glue = [Some(Union { shape: a, position: 3 }), Some(Union { shape: b, position: 1 })];
        let c = e.insertar_conector(0, (0., 0.), (1., 1.), ["none", "triangle"], glue, ConnectorKind::Standard).unwrap();
        let [p, q] = ends(&mut e, c);
        assert!(near(p, (200., 125.)) && near(q, (400., 325.)), "{p:?} {q:?}");
        assert_eq!(preset(&mut e, c), "bentConnector3");
        assert_eq!(e.tipo_conector(0, c), Some(ConnectorKind::Standard));
        // B straight below A: the elbow now leaves A's bottom vertically.
        e.set_boxes(0, &[(b, [120., 400., 100., 50.])]).unwrap();
        let [p, q] = ends(&mut e, c);
        assert!(near(p, (150., 150.)) && near(q, (170., 400.)), "{p:?} {q:?}");
        assert_eq!(e.site_of(0, c).unwrap().1, 90.);
        // Curved, then straight: one undo step each.
        e.poner_tipo_conector(0, &[c], ConnectorKind::Curved).unwrap();
        assert!(preset(&mut e, c).starts_with("curvedConnector"));
        e.poner_tipo_conector(0, &[c, a], ConnectorKind::Straight).unwrap();
        assert_eq!(preset(&mut e, c), "straightConnector1");
        let [p, q] = ends(&mut e, c);
        assert!(near(p, (150., 150.)) && near(q, (170., 400.)), "{p:?} {q:?}");
        assert!(e.undo(false));
        assert!(preset(&mut e, c).starts_with("curvedConnector"));
        assert!(e.poner_tipo_conector(0, &[a], ConnectorKind::Curved).is_err(), "not a connector");
        // Drawn, it goes through the corner of the elbow.
        let mut f = render::Fonts::default();
        e.poner_tipo_conector(0, &[c], ConnectorKind::Standard).unwrap();
        let (_, v) = e.draw(0, &mut f).unwrap();
        assert!(v.iter().any(|x| x.id == c && x.line));
    }

    #[test]
    fn the_leg_across_is_put_with_a_number() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "a", "rect", [100., 100., 100., 50.]).unwrap();
        let b = e.insert_geometry(0, "b", "rect", [400., 300., 100., 50.]).unwrap();
        let glue = |p, q| [Some(Union { shape: a, position: p }), Some(Union { shape: b, position: q })];
        let o = (0., 0.);
        let across = e.insertar_conector(0, o, o, ["none"; 2], glue(3, 1), ConnectorKind::Standard).unwrap();
        let around = e.insertar_conector(0, o, o, ["none"; 2], glue(3, 3), ConnectorKind::Standard).unwrap();
        let straight = e.insertar_conector(0, o, o, ["none"; 2], glue(3, 1), ConnectorKind::Straight).unwrap();
        let is = |x: Option<Leg>, y: Leg| match (x, y) {
            (Some(Leg::Middle(a)), Leg::Middle(b)) | (Some(Leg::Around(a)), Leg::Around(b)) => (a - b).abs() < 0.05,
            _ => false,
        };
        assert!(is(e.connector_leg(0, across), Leg::Middle(0.)) && is(e.connector_leg(0, around), Leg::Around(ROUND)));
        assert!(e.connector_leg(0, straight).is_none() && e.connector_leg(0, a).is_none() && e.set_connector_leg(0, a, 5.).is_err());
        e.set_connector_leg(0, across, -40.).unwrap();
        e.set_connector_leg(0, around, 60.).unwrap();
        assert!(is(e.connector_leg(0, across), Leg::Middle(-40.)) && is(e.connector_leg(0, around), Leg::Around(60.)));
        // From 200 to 400: at 260, a third of the way.
        let bend = |e: &mut Editor, id| bend_of(scoped(&e.xml(0).unwrap().0).unwrap().elems().find(|f| f.id == id).unwrap()).unwrap();
        assert_eq!(bend(&mut e, across), 30_000.);
        // The room around the shapes stays when they move.
        e.set_boxes(0, &[(b, [450., 300., 100., 50.])]).unwrap();
        assert!(is(e.connector_leg(0, around), Leg::Around(60.)));
        // Down the page it is counted down, whichever way the connector goes.
        for (p, q) in [(2, 0), (0, 2)] {
            let c = e.insertar_conector(0, o, o, ["none"; 2], glue(p, q), ConnectorKind::Curved).unwrap();
            e.set_connector_leg(0, c, 25.).unwrap();
            assert!(is(e.connector_leg(0, c), Leg::Middle(25.)));
        }
    }
}
