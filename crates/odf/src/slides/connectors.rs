//! Elbow and curved connectors read from ODF: LibreOffice routes them by itself, so the box only
//! says where the ends are. They are turned into the OOXML preset that leaves each shape
//! perpendicular to its glued side (as the editor does, `presentation::edit::ConnectorKind`).
use super::model::{Rect, Shape, Kind};

/// Gives a glued elbow or curved connector its preset and box.
pub(super) fn orient(f: &mut Shape) {
    let (Kind::Connector(prst), Some(en)) = (&f.kind, f.link) else { return };
    let family = if prst.starts_with("bentConnector") {
        "bentConnector"
    } else if prst.starts_with("curvedConnector") {
        "curvedConnector"
    } else {
        return;
    };
    // OOXML sites: 0 top, 1 left, 2 bottom, 3 right.
    let vertical = |s: Option<(u32, u32)>| s.map(|(_, k)| k % 2 == 0);
    let v0 = vertical(en.begin).or(vertical(en.end)).unwrap_or(false);
    let v1 = vertical(en.end).or(vertical(en.begin)).unwrap_or(false);
    let (a, b) = f.bbox.ends();
    let prst = format!("{family}{}", if v0 == v1 { 3 } else { 2 });
    f.bbox = if v0 {
        // A quarter turn: the preset's first leg goes down or up.
        let c = ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
        let (w, h) = ((b.1 - a.1).abs(), (b.0 - a.0).abs());
        Rect { x: (c.0 - w / 2.).round() as i64, y: (c.1 - h / 2.).round() as i64, w: w.round() as i64, h: h.round() as i64, rot: 90., fh: a.1 > c.1, fv: a.0 < c.0 }
    } else {
        Rect { x: a.0.min(b.0).round() as i64, y: a.1.min(b.1).round() as i64, w: (b.0 - a.0).abs().round() as i64, h: (b.1 - a.1).abs().round() as i64, rot: 0., fh: b.0 < a.0, fv: b.1 < a.1 }
    };
    f.kind = Kind::Connector(prst);
}

/// A connector glued to the same side of its two shapes goes round them: where LibreOffice puts
/// its middle leg, half a centimetre out, and where its ends are, on the axis of that side.
fn round(f: &Shape) -> Option<(f64, f64, f64)> {
    let l = f.link?;
    let side = l.begin?.1 % 4;
    if l.end?.1 % 4 != side || !matches!(&f.kind, Kind::Connector(p) if p.ends_with('3')) {
        return None;
    }
    let (a, b) = f.bbox.ends();
    let (p, q) = if side % 2 == 0 { (a.1, b.1) } else { (a.0, b.0) };
    let q = if (q - p).abs() < 1. { p + 1270. } else { q };
    Some((if side < 2 { p.min(q) - 180_000. } else { p.max(q) + 180_000. }, p, q))
}
/// Which way the first leg of a connector goes on the page, across or down: along the axis or against it.
fn way(b: &Rect) -> f64 {
    let q = (b.rot / 90.).round().rem_euclid(4.) as u8;
    if (q >= 2) != b.fh { -1. } else { 1. }
}
/// The middle leg moved away from the centre (`draw:line-skew`, in EMU) of a connector, from its
/// adjust value; `None` in the centre or without that leg.
pub(super) fn skew(f: &Shape) -> Option<i64> {
    if let Some((edge, p, q)) = round(f) {
        let v: f64 = super::extras::get(&f.extras, "bend")?.parse().ok()?;
        let x = p + (q - p) * v / 100_000. - edge;
        return (x.abs() >= 1000.).then_some(x.round() as i64);
    }
    let v: f64 = super::extras::get(&f.extras, "bend")?.parse().ok()?;
    let x = (v / 100_000. - 0.5) * f.bbox.w as f64 * way(&f.bbox);
    (matches!(&f.kind, Kind::Connector(p) if p.ends_with('3')) && x.abs() >= 1.).then_some(x.round() as i64)
}
/// Turns the `skew` read from ODF, once the connector has its box, into its adjust value (`bend`).
pub(super) fn bend(f: &mut Shape) {
    let skew = f.extras.iter().position(|e| e.0 == "skew").map(|i| f.extras.remove(i).1.parse::<f64>().unwrap_or(0.));
    if f.link.is_some() && f.bbox.w < 1270 && round(f).is_some() {
        // The leg is a part of the width of the box, which cannot be none.
        f.bbox.w = 1270;
    }
    if let Some((edge, p, q)) = round(f) {
        let adj = (edge + skew.unwrap_or(0.) - p) / (q - p) * 100_000.;
        f.extras.push(("bend".into(), (adj.clamp(-2e9, 2e9).round() as i64).to_string()));
        return;
    }
    let Some(v) = skew else { return };
    if v != 0. && f.bbox.w > 0 && matches!(&f.kind, Kind::Connector(p) if p.ends_with('3')) {
        let adj = (0.5 + v * way(&f.bbox) / f.bbox.w as f64) * 100_000.;
        f.extras.push(("bend".into(), (adj.clamp(-1e6, 1e6).round() as i64).to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::Link;
    use super::*;

    #[test]
    fn glued_elbows_turn_and_keep_their_ends() {
        let mut f = Shape::fresh(Kind::Connector("bentConnector3".into()));
        f.bbox = Rect { x: 1000, y: 2000, w: 5000, h: 8000, ..Default::default() };
        f.link = Some(Link { begin: Some((1, 2)), end: Some((2, 0)) });
        let before = f.bbox.ends();
        orient(&mut f);
        let after = f.bbox.ends();
        let near = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() < 2. && (p.1 - q.1).abs() < 2.;
        assert!(near(before.0, after.0) && near(before.1, after.1), "{before:?} {after:?}");
        assert_eq!((f.bbox.rot, &f.kind), (90., &Kind::Connector("bentConnector3".into())));
        // Mixed directions: one bend.
        f.link = Some(Link { begin: Some((1, 3)), end: Some((2, 0)) });
        orient(&mut f);
        assert_eq!(f.kind, Kind::Connector("bentConnector2".into()));
        // The middle leg set apart goes and comes back, whichever way the connector looks.
        for (rot, fh) in [(0., false), (0., true), (90., false), (90., true), (180., false), (270., true)] {
            let mut c = Shape::fresh(Kind::Connector("bentConnector3".into()));
            c.bbox = Rect { w: 4_000_000, h: 1_000_000, rot, fh, ..Default::default() };
            c.extras.push(("bend".into(), "20000".into()));
            let s = skew(&c).unwrap();
            assert_eq!(s.abs(), 1_200_000);
            c.extras = vec![("skew".into(), s.to_string())];
            bend(&mut c);
            assert_eq!(c.extras, [("bend".to_string(), "20000".to_string())]);
        }
        // Straight connectors are left alone.
        let mut g = Shape::fresh(Kind::Connector("straightConnector1".into()));
        g.link = f.link;
        g.bbox = Rect { w: 10, h: 10, ..Default::default() };
        orient(&mut g);
        assert_eq!(g.bbox.rot, 0.);
    }
}
