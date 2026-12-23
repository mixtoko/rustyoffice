//! LibreOffice's own shapes that OOXML does not have (its arrows, stars, callouts...): here they are a
//! plain outline, and what they were made of (type, adjust values, equations and handles) travels
//! with them, so that saving gives back the same shape and not a polygon.
use super::dom::{xml_escape, El, Node};
use super::model::{Cmd, Kind, Path, Rect, Shape};
use std::collections::HashMap;
use std::fmt::Write as _;

/// The attribute it travels in (`extras`).
pub(super) const KEY: &str = "geometry";
/// Longest one kept; LibreOffice's are under 6000 bytes.
pub(super) const MAX: usize = 12_000;
const ATTRS: [&str; 8] = ["svg:viewBox", "draw:type", "draw:modifiers", "draw:enhanced-path", "draw:text-areas", "draw:glue-points", "draw:path-stretchpoint-x", "draw:path-stretchpoint-y"];
const HANDLE: &str = "draw:handle-";

/// A piece per attribute (`a`), equation (`e`) and handle (`h`), between bars.
pub(super) fn of(g: &El) -> Option<String> {
    let kind = g.attr("draw:type")?;
    if kind.starts_with("ooxml-") || kind == "non-primitive" || kind.starts_with("fontwork") || g.attr("draw:enhanced-path").is_none_or(|p| p.trim().is_empty()) {
        return None;
    }
    let clean = |s: &str| !s.contains(['|', '~']);
    let mut o = String::new();
    for k in ATTRS {
        if let Some(v) = g.attr(k) {
            if !clean(v) {
                return None;
            }
            let _ = write!(o, "a{k}={v}|");
        }
    }
    for e in g.elems() {
        match &*e.n {
            "draw:equation" => {
                let (n, f) = (e.attr("draw:name")?, e.attr("draw:formula")?);
                if !clean(n) || !clean(f) || n.contains('=') {
                    return None;
                }
                let _ = write!(o, "e{n}={f}|");
            }
            "draw:handle" => {
                let v: Vec<String> = e.a.iter().filter_map(|(k, v)| Some(format!("{}={v}", k.strip_prefix(HANDLE)?))).collect();
                if !v.iter().all(|x| clean(x)) {
                    return None;
                }
                let _ = write!(o, "h{}|", v.join("~"));
            }
            _ => {}
        }
        if o.len() > MAX {
            return None;
        }
    }
    (o.len() <= MAX).then_some(o)
}
fn read(s: &str) -> El {
    let mut g = El::new("draw:enhanced-geometry");
    for x in s.split('|').filter(|x| !x.is_empty()) {
        let (what, rest) = x.split_at(x.chars().next().map_or(0, char::len_utf8));
        match (what, rest.split_once('=')) {
            // Once each: an element with the same attribute twice cannot be read.
            ("a", Some((k, v))) if ATTRS.contains(&k) && g.attr(k).is_none() => g.a.push((k.into(), v.into())),
            ("e", Some((k, v))) => {
                let mut e = El::new("draw:equation");
                e.a = vec![("draw:name".into(), k.into()), ("draw:formula".into(), v.into())];
                g.h.push(Node::E(e));
            }
            ("h", _) => {
                let mut e = El::new("draw:handle");
                let known = |k: &str| !k.is_empty() && k.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
                for (k, v) in rest.split('~').filter_map(|p| p.split_once('=')).filter(|p| known(p.0)) {
                    let k = format!("{HANDLE}{k}");
                    if e.attr(&k).is_none() {
                        e.a.push((k.into(), v.into()));
                    }
                }
                g.h.push(Node::E(e));
            }
            _ => {}
        }
    }
    g
}
fn points(p: &Path) -> impl Iterator<Item = (u8, f64, f64)> + '_ {
    let (w, h) = (p.w.max(1e-6), p.h.max(1e-6));
    p.cmds.iter().flat_map(|c| match c {
        Cmd::M(x, y) => vec![(0, *x, *y)],
        Cmd::L(x, y) => vec![(1, *x, *y)],
        Cmd::C(v) => v.chunks_exact(2).map(|q| (2, q[0], q[1])).collect(),
        Cmd::Q(v) => v.chunks_exact(2).map(|q| (3, q[0], q[1])).collect(),
        Cmd::Z => vec![(4, 0., 0.)],
    }).map(move |(k, x, y)| (k, x / w, y / h))
}
/// Whether two outlines are the same but for the rounding of their points.
fn alike(a: &[Path], b: &[Path]) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.004;
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            let (mut p, mut q) = (points(a), points(b));
            a.fill == b.fill
                && a.line == b.line
                && loop {
                    match (p.next(), q.next()) {
                        (None, None) => break true,
                        (Some(a), Some(b)) if a.0 == b.0 && near(a.1, b.1) && near(a.2, b.2) => {}
                        _ => break false,
                    }
                }
        })
}
/// The `draw:enhanced-geometry` a shape came with, if it still has that outline.
pub(super) fn write(f: &Shape, more: &str) -> Option<String> {
    let Kind::Custom(now) = &f.kind else { return None };
    let g = read(super::extras::get(&f.extras, KEY)?);
    let equations: HashMap<&str, &str> = g.elems().filter_map(|e| Some((e.attr("draw:name")?, e.attr("draw:formula")?))).take(2000).collect();
    let bbox = Rect { fh: false, fv: false, rot: 0., ..f.bbox };
    let Kind::Custom(was) = super::read_odp::outline(&|k| g.attr(k), equations, &bbox, &mut |_| {}) else { return None };
    if !alike(&was, now) {
        return None;
    }
    let attrs = |e: &El| e.a.iter().map(|(k, v)| format!(" {k}=\"{}\"", xml_escape(v))).collect::<String>();
    let inside: String = g.elems().map(|e| format!("<{}{}/>", e.n, attrs(e))).collect();
    Some(format!("<draw:enhanced-geometry{}{more}>{inside}</draw:enhanced-geometry>", attrs(&g)))
}

#[cfg(test)]
mod tests {
    const ARROW: &str = r#"<draw:custom-shape draw:name="F" svg:width="4cm" svg:height="2cm" svg:x="2cm" svg:y="12cm"><text:p>Ir</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:text-areas="0 ?f0 ?f1 ?f2" draw:type="right-arrow" draw:modifiers="16200 5400" draw:enhanced-path="M 0 ?f0 L ?f1 ?f0 ?f1 0 21600 10800 ?f1 21600 ?f1 ?f2 0 ?f2 Z N"><draw:equation draw:name="f0" draw:formula="$1 "/><draw:equation draw:name="f1" draw:formula="$0 "/><draw:equation draw:name="f2" draw:formula="21600-$1 "/><draw:handle draw:handle-position="$0 $1" draw:handle-range-x-maximum="21600"/></draw:enhanced-geometry></draw:custom-shape>"#;

    #[test]
    fn a_shape_of_its_own_comes_back_as_it_was() {
        let x = {
            use super::super::draw_tests::*;
            part(&round_trip(&odg("", "", "", ARROW)).1, "content.xml")
        };
        for k in ["draw:custom-shape", "draw:type=\"right-arrow\"", "draw:modifiers=\"16200 5400\"", "draw:formula=\"21600-$1 \"", "draw:handle-position=\"$0 $1\"", "?f1 21600"] {
            assert!(x.contains(k), "{k}: {x}");
        }
        assert!(!x.contains("draw:polygon"));
    }
    #[test]
    fn an_outline_that_changed_or_a_strange_one_is_written_as_drawn() {
        use super::super::model::*;
        let path = |x: f64| Kind::Custom(vec![Path { w: 100., h: 100., cmds: vec![Cmd::M(0., 0.), Cmd::L(x, 50.), Cmd::L(0., 100.), Cmd::Z], fill: true, line: true, shade: 0. }]);
        let mut f = Shape::fresh(path(100.));
        f.bbox = Rect { w: 720_000, h: 720_000, ..Default::default() };
        let kept = "asvg:viewBox=0 0 100 100|adraw:type=x\"><evil/>|adraw:enhanced-path=M 0 0 L ?f0 50 0 100 Z N|ef0=100|h\"<x=1~position=$0 1|bad=1|é";
        f.extras = vec![("geometry".into(), kept.into())];
        let x = super::write(&f, "").expect("the same outline");
        assert!(!x.contains("<evil") && !x.contains("<x") && x.contains("draw:handle-position=\"$0 1\""), "{x}");
        // Said twice, once: an element cannot have the same attribute two times.
        f.extras[0].1 = format!("{kept}|adraw:type=y|hposition=$0 1~position=$1 2");
        let twice = super::write(&f, "").expect("the same outline");
        assert_eq!((twice.matches("draw:type=").count(), twice.matches("$1 2").count()), (1, 0), "{twice}");
        f.kind = path(80.);
        assert_eq!(super::write(&f, ""), None);
        for s in ["", "a", "h", "|||", "adraw:enhanced-path=M", "ef=f|ég"] {
            f.extras[0].1 = s.into();
            let _ = super::write(&f, "");
        }
    }
}
