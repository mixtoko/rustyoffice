//! Connector kinds, as in LibreOffice Draw: standard (elbow), straight and curved. An elbow or
//! curved connector leaves each shape perpendicular to the side it is glued to, so it is drawn
//! horizontal first from a left or right site and vertical first (a quarter turn of the OOXML
//! preset) from a top or bottom one.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectorKind {
    /// Elbow connector, LibreOffice's default.
    #[default]
    Standard,
    Straight,
    Curved,
}

impl ConnectorKind {
    pub const ALL: [ConnectorKind; 3] = [ConnectorKind::Standard, ConnectorKind::Straight, ConnectorKind::Curved];
    /// Kind of an OOXML connector preset.
    pub fn of_preset(prst: &str) -> Option<ConnectorKind> {
        if prst.starts_with("bentConnector") {
            Some(ConnectorKind::Standard)
        } else if prst.starts_with("curvedConnector") {
            Some(ConnectorKind::Curved)
        } else if matches!(prst, "straightConnector1" | "line") {
            Some(ConnectorKind::Straight)
        } else {
            None
        }
    }
    /// Family of presets of a routed kind (the number of bends is added by `route`).
    fn family(self) -> Option<&'static str> {
        match self {
            ConnectorKind::Standard => Some("bentConnector"),
            ConnectorKind::Curved => Some("curvedConnector"),
            ConnectorKind::Straight => None,
        }
    }
}

/// Whether a connection site leaves its shape vertically (top or bottom).
fn vertical(site: u8) -> bool {
    site.is_multiple_of(2)
}

/// Box and preset of a connector of `kind` from `a` to `b`, glued at sites `s0` and `s1` (a free
/// end takes the direction of the other one).
pub(crate) fn route(kind: ConnectorKind, a: (f32, f32), b: (f32, f32), s0: Option<u8>, s1: Option<u8>) -> (Xf, String) {
    let Some(family) = kind.family() else { return (Xf::de_extremos(a, b), "straightConnector1".into()) };
    let v0 = s0.or(s1).is_some_and(vertical);
    let v1 = s1.or(s0).is_some_and(vertical);
    let prst = format!("{family}{}", if v0 == v1 { 3 } else { 2 });
    if !v0 {
        return (Xf::de_extremos(a, b), prst);
    }
    // A quarter turn clockwise: the preset's first (horizontal) leg becomes vertical. The flips
    // put the start of the unrotated box where, once turned, it lands on `a`.
    let c = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
    let (w, h) = ((b.1 - a.1).abs(), (b.0 - a.0).abs());
    (Xf { x: c.0 - w / 2., y: c.1 - h / 2., w, h, rot: 90., fh: a.1 > c.1, fv: a.0 < c.0 }, prst)
}

/// Preset geometry of a shape element (`prstGeom prst`).
pub(crate) fn preset_of(e: &Elem) -> Option<String> {
    e.hijo("spPr")?.hijo("prstGeom")?.atr("prst")
}

/// Sets the preset geometry of a shape element that has one.
pub(crate) fn set_preset(e: &mut Elem, prst: &str) {
    if let Some(g) = e.hijo_mut("spPr").and_then(|s| s.hijo_mut("prstGeom")) {
        g.poner_atr("prst", prst);
        // Adjust values of another preset would bend it wrongly.
        if let Some(av) = g.hijo_mut("avLst") {
            av.hijos.clear();
        }
    }
}

impl Editor {
    /// A connector of `kind` from `a` to `b` (slide points), with arrowheads `puntas` and its ends
    /// glued to shapes if `uniones` says so.
    pub fn insertar_conector(&mut self, i: usize, a: (f32, f32), b: (f32, f32), puntas: [&str; 2], uniones: [Option<Union>; 2], kind: ConnectorKind) -> R<u32> {
        let sites = uniones.map(|u| u.map(|u| u.sitio % 4));
        let (_, prst) = route(kind, a, b, sites[0], sites[1]);
        self.insertar_linea_geo(i, a, b, puntas, uniones, Some(&prst))
    }
    /// Kind of a connector or line shape, if it is one.
    pub fn tipo_conector(&mut self, i: usize, id: u32) -> Option<ConnectorKind> {
        let x = self.xml(i).ok()?;
        let e = arbol_de(&x.0.raiz)?.elems().find(|e| e.id == id)?;
        if !e.es("cxnSp") {
            return None;
        }
        ConnectorKind::of_preset(&preset_of(e)?)
    }
    /// Changes the kind of the connectors (and lines) among `ids`; other shapes are left alone.
    pub fn poner_tipo_conector(&mut self, i: usize, ids: &[u32], kind: ConnectorKind) -> R<()> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pa = prefijo(&mut x.0.raiz, A, "a");
            let mut n = 0;
            for id in ids {
                let Ok(f) = Self::forma_mut(&mut x.0, *id) else { continue };
                if !f.es("cxnSp") || preset_of(f).and_then(|p| ConnectorKind::of_preset(&p)).is_none() {
                    continue;
                }
                let mut f = f.clone();
                let Some(g) = xf_de(&f) else { continue };
                let [a, b] = g.extremos();
                let sites = uniones_de(&f).map(|u| u.map(|u| u.1));
                let (g, prst) = route(kind, a, b, sites[0], sites[1]);
                set_preset(&mut f, &prst);
                poner_xf(&mut x.0, &mut f, g, &pa);
                *Self::forma_mut(&mut x.0, *id)? = f;
                n += 1;
            }
            if n == 0 {
                return Err("elige antes un conector".into());
            }
            reconectar(&mut x.0);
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
        let (c, rot, fh, fv) = e.sitio_de(0, id).unwrap();
        Xf { x: c[0], y: c[1], w: c[2], h: c[3], rot, fh, fv }.extremos()
    }
    fn preset(e: &mut Editor, id: u32) -> String {
        let x = e.xml(0).unwrap();
        preset_of(arbol_de(&x.0.raiz).unwrap().elems().find(|f| f.id == id).unwrap()).unwrap()
    }

    #[test]
    fn route_keeps_the_ends_in_every_direction() {
        for (a, b) in [((10., 20.), (110., 220.)), ((110., 20.), (10., 220.)), ((10., 220.), (110., 20.)), ((110., 220.), (10., 20.)), ((50., 10.), (50., 90.))] {
            for (s0, s1) in [(None, None), (Some(1), Some(3)), (Some(0), Some(2)), (Some(3), Some(0)), (Some(2), Some(1)), (Some(2), None)] {
                for kind in ConnectorKind::ALL {
                    let (g, prst) = route(kind, a, b, s0, s1);
                    let [p, q] = g.extremos();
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
        let mut e = Editor::dibujo_en_blanco();
        let a = e.insertar_geometria(0, "Rectángulo", "rect", [100., 100., 100., 50.]).unwrap();
        let b = e.insertar_geometria(0, "Elipse", "ellipse", [400., 300., 100., 50.]).unwrap();
        let glue = [Some(Union { forma: a, sitio: 3 }), Some(Union { forma: b, sitio: 1 })];
        let c = e.insertar_conector(0, (0., 0.), (1., 1.), ["none", "triangle"], glue, ConnectorKind::Standard).unwrap();
        let [p, q] = ends(&mut e, c);
        assert!(near(p, (200., 125.)) && near(q, (400., 325.)), "{p:?} {q:?}");
        assert_eq!(preset(&mut e, c), "bentConnector3");
        assert_eq!(e.tipo_conector(0, c), Some(ConnectorKind::Standard));
        // B straight below A: the elbow now leaves A's bottom vertically.
        e.poner_cajas(0, &[(b, [120., 400., 100., 50.])]).unwrap();
        let [p, q] = ends(&mut e, c);
        assert!(near(p, (150., 150.)) && near(q, (170., 400.)), "{p:?} {q:?}");
        assert_eq!(e.sitio_de(0, c).unwrap().1, 90.);
        // Curved, then straight: one undo step each.
        e.poner_tipo_conector(0, &[c], ConnectorKind::Curved).unwrap();
        assert!(preset(&mut e, c).starts_with("curvedConnector"));
        e.poner_tipo_conector(0, &[c, a], ConnectorKind::Straight).unwrap();
        assert_eq!(preset(&mut e, c), "straightConnector1");
        let [p, q] = ends(&mut e, c);
        assert!(near(p, (150., 150.)) && near(q, (170., 400.)), "{p:?} {q:?}");
        assert!(e.deshacer(false));
        assert!(preset(&mut e, c).starts_with("curvedConnector"));
        assert!(e.poner_tipo_conector(0, &[a], ConnectorKind::Curved).is_err(), "not a connector");
        // Drawn, it goes through the corner of the elbow.
        let mut f = dibujo::Fuentes::default();
        e.poner_tipo_conector(0, &[c], ConnectorKind::Standard).unwrap();
        let (_, v) = e.dibujar(0, &mut f).unwrap();
        assert!(v.iter().any(|x| x.id == c && x.linea));
    }
}
