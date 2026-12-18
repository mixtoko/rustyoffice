//! Elbow and curved connectors read from ODF: LibreOffice routes them by itself, so the box only
//! says where the ends are. They are turned into the OOXML preset that leaves each shape
//! perpendicular to its glued side (as the editor does, `presentacion::edicion::ConnectorKind`).
use super::modelo::{Caja, Forma, Tipo};

/// Gives a glued elbow or curved connector its preset and box.
pub(super) fn orient(f: &mut Forma) {
    let (Tipo::Conector(prst), Some(en)) = (&f.tipo, f.enlace) else { return };
    let family = if prst.starts_with("bentConnector") {
        "bentConnector"
    } else if prst.starts_with("curvedConnector") {
        "curvedConnector"
    } else {
        return;
    };
    // OOXML sites: 0 top, 1 left, 2 bottom, 3 right.
    let vertical = |s: Option<(u32, u32)>| s.map(|(_, k)| k % 2 == 0);
    let v0 = vertical(en.ini).or(vertical(en.fin)).unwrap_or(false);
    let v1 = vertical(en.fin).or(vertical(en.ini)).unwrap_or(false);
    let (a, b) = f.caja.extremos();
    let prst = format!("{family}{}", if v0 == v1 { 3 } else { 2 });
    f.caja = if v0 {
        // A quarter turn: the preset's first leg goes down or up.
        let c = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
        let (w, h) = ((b.1 - a.1).abs(), (b.0 - a.0).abs());
        Caja { x: (c.0 - w / 2.).round() as i64, y: (c.1 - h / 2.).round() as i64, w: w.round() as i64, h: h.round() as i64, rot: 90., fh: a.1 > c.1, fv: a.0 < c.0 }
    } else {
        Caja { x: a.0.min(b.0).round() as i64, y: a.1.min(b.1).round() as i64, w: (b.0 - a.0).abs().round() as i64, h: (b.1 - a.1).abs().round() as i64, rot: 0., fh: b.0 < a.0, fv: b.1 < a.1 }
    };
    f.tipo = Tipo::Conector(prst);
}

#[cfg(test)]
mod tests {
    use super::super::modelo::Enlace;
    use super::*;

    #[test]
    fn glued_elbows_turn_and_keep_their_ends() {
        let mut f = Forma::nueva(Tipo::Conector("bentConnector3".into()));
        f.caja = Caja { x: 1000, y: 2000, w: 5000, h: 8000, ..Default::default() };
        f.enlace = Some(Enlace { ini: Some((1, 2)), fin: Some((2, 0)) });
        let antes = f.caja.extremos();
        orient(&mut f);
        let despues = f.caja.extremos();
        let near = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() < 2. && (p.1 - q.1).abs() < 2.;
        assert!(near(antes.0, despues.0) && near(antes.1, despues.1), "{antes:?} {despues:?}");
        assert_eq!((f.caja.rot, &f.tipo), (90., &Tipo::Conector("bentConnector3".into())));
        // Mixed directions: one bend.
        f.enlace = Some(Enlace { ini: Some((1, 3)), fin: Some((2, 0)) });
        orient(&mut f);
        assert_eq!(f.tipo, Tipo::Conector("bentConnector2".into()));
        // Straight connectors are left alone.
        let mut g = Forma::nueva(Tipo::Conector("straightConnector1".into()));
        g.enlace = f.enlace;
        g.caja = Caja { w: 10, h: 10, ..Default::default() };
        orient(&mut g);
        assert_eq!(g.caja.rot, 0.);
    }
}
