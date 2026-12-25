//! From where a chart with volume is seen: ODF has a camera and a matrix that turns the scene, and
//! Office two angles.
use super::number;
use ooxml::chart::{Body, Solid};
use ooxml::xml::Node;
use std::fmt::Write;

type V = [f64; 3];
/// The camera of LibreOffice, that always looks from the same side.
const NORMAL: V = [0.416199821709347, 0.173649045905254, 0.892537795986984];
const UP: V = [-0.0733876362771618, 0.984807599917971, -0.157379306090273];
/// How far it is, for a perspective: one over it is this and this for each unit.
const NEAR: (f64, f64) = (4.98e-6, 6.417e-7);

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V) -> Option<V> {
    let n = dot(a, a).sqrt();
    (n > 1e-9 && n.is_finite()).then(|| a.map(|v| v / n))
}
fn numbers<const N: usize>(s: &str) -> Option<[f64; N]> {
    let mut o = [0.; N];
    let mut v = s.split_once('(')?.1.trim_end_matches(')').split_whitespace();
    for x in &mut o {
        *x = v.next()?.parse().ok().filter(|v: &f64| v.is_finite())?;
    }
    Some(o)
}
/// To the right, upwards and to who looks.
fn camera(n: V, up: V) -> Option<[V; 3]> {
    let n = unit(n)?;
    let right = unit(cross(up, n))?;
    Some([right, cross(n, right), n])
}
/// The columns of the turn of a chart: with right angles, first it leans and then it turns.
fn turned(tilt: f64, turn: f64, square: bool) -> [V; 3] {
    let ((st, ct), (sa, ca)) = (tilt.to_radians().sin_cos(), turn.to_radians().sin_cos());
    if square { [[ca, 0., sa], [-sa * st, ct, ca * st], [-sa * ct, -st, ca * ct]] } else { [[ca, -sa * st, sa * ct], [0., ct, st], [-sa, -ca * st, ca * ct]] }
}

/// The attributes of the plot area of a chart seen from there.
pub(super) fn scene(tilt: f64, turn: f64, s: &Solid) -> String {
    let c = camera(NORMAL, UP).unwrap_or([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
    // What the camera does is taken from the matrix.
    let m: Vec<String> = turned(tilt, turn, s.square).iter().flat_map(|t| [0, 1, 2].map(|k| c[0][k] * t[0] + c[1][k] * t[1] + c[2][k] * t[2])).map(|v| number((v * 1e12).round() / 1e12)).collect();
    let far = 1. / (NEAR.0 + NEAR.1 * s.perspective as f64);
    let three = |v: V| v.map(number).join(" ");
    format!(
        " dr3d:transform=\"matrix ({} 0cm 0cm 0cm)\" dr3d:vrp=\"({})\" dr3d:vpn=\"({})\" dr3d:vup=\"({})\" dr3d:projection=\"{}\" dr3d:distance=\"4.2cm\" dr3d:focal-length=\"8cm\" dr3d:shadow-slant=\"0\" dr3d:shade-mode=\"flat\" dr3d:ambient-color=\"#cccccc\" dr3d:lighting-mode=\"true\"",
        m.join(" "),
        three(NORMAL.map(|v| (v * far * 1e3).round() / 1e3)),
        three(NORMAL),
        three(UP),
        if s.square || s.perspective == 0 { "parallel" } else { "perspective" }
    )
}

const TYPES: [(&str, Body); 6] = [("cuboid", Body::Box), ("cylinder", Body::Cylinder), ("cone", Body::Cone), ("pyramid", Body::Pyramid), ("cone", Body::ConeToMax), ("pyramid", Body::PyramidToMax)];
pub(super) fn type_of(b: Body) -> &'static str {
    TYPES.iter().find(|t| t.1 == b).map_or("cuboid", |t| t.0)
}
pub(super) fn body(s: &str) -> Option<Body> {
    TYPES.iter().find(|t| t.0 == s).map(|t| t.1)
}
/// What ODF does not have, to have it again.
pub(super) fn said(s: &Solid) -> String {
    let max = matches!(s.body, Body::ConeToMax | Body::PyramidToMax);
    if !max && (s.gap_depth, s.depth, s.height) == (150, 100, None) {
        return String::new();
    }
    format!(" ro:solid=\"{};{};{};{}\"", s.gap_depth, s.depth, s.height.map(|h| h.to_string()).unwrap_or_default(), max as u8)
}

/// How a chart with volume is seen: `c:view3D`, and what its group has after its gap.
pub(super) fn read(area: &Node, plot: Option<&Node>) -> (String, String, Body) {
    let square = plot.and_then(|p| p.attr("right-angled-axes")) == Some("true");
    let three = |k: &str| area.attr(k).and_then(numbers::<3>);
    let eye = three("vpn").zip(three("vup")).and_then(|(n, u)| camera(n, u)).unwrap_or([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
    let usual = (Solid::SEEN.0 as f64, Solid::SEEN.1 as f64);
    let (tilt, turn) = area.attr("transform").and_then(numbers::<9>).map_or(usual, |m| {
        let of = |column: usize, row: usize| dot(eye[row], [m[column * 3], m[column * 3 + 1], m[column * 3 + 2]]);
        let (st, sa) = if square { (-of(2, 1), of(0, 2)) } else { (of(1, 2), -of(2, 0)) };
        (st.atan2(of(1, 1)).to_degrees(), sa.atan2(of(0, 0)).to_degrees())
    });
    let far = three("vrp").map(|v| dot(v, v).sqrt()).filter(|f| *f > 1.);
    let perspective = match far {
        _ if !square && area.attr("projection") == Some("parallel") => 0,
        Some(f) => ((1. / f - NEAR.0) / NEAR.1).round().clamp(0., 200.) as u32,
        None => 30,
    };
    let own: Vec<&str> = area.attr("ro:solid").map(|s| s.split(';').collect()).unwrap_or_default();
    let n = |k: usize, most: u32| own.get(k).and_then(|v| v.parse::<u32>().ok()).filter(|v| *v <= most);
    let mut x = format!("<c:view3D><c:rotX val=\"{}\"/>", tilt.round().clamp(-90., 90.) as i32);
    let _ = n(2, 500).filter(|h| *h >= 5).map(|h| write!(x, "<c:hPercent val=\"{h}\"/>"));
    let _ = write!(x, "<c:rotY val=\"{}\"/><c:depthPercent val=\"{}\"/><c:rAngAx val=\"{}\"/><c:perspective val=\"{perspective}\"/></c:view3D>", turn.rem_euclid(360.).round() as u32 % 360, n(1, 2000).unwrap_or(100).max(20), square as u8);
    let body = plot.and_then(|p| p.attr("solid-type")).and_then(body).unwrap_or_default();
    let body = match (body, n(3, 1)) {
        (Body::Cone, Some(1)) => Body::ConeToMax,
        (Body::Pyramid, Some(1)) => Body::PyramidToMax,
        (b, _) => b,
    };
    (x, format!("<c:gapDepth val=\"{}\"/>", n(0, 500).unwrap_or(150)), body)
}
