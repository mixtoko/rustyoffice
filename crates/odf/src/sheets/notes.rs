//! Where the box of a note is and its size. In ODF, from the corner of the sheet; in the VML of an
//! XLSX, by cells and whole pixels, with the exact points in the `style` of the shape.
use super::points;
use ooxml::xml::Node;

const MAX_COLS: u32 = 16_384;
const MAX_ROWS: u32 = 1_048_576;

/// Left, top, width and height, in points.
pub type Rect = [f64; 4];
/// Two pixels: what separates the `style` from the anchor by rounding alone.
const SAME: f64 = 1.5;
const PX: f64 = 0.75;
/// Nobody makes a note bigger than this; further away than any cell there is nothing.
const MAX_SIDE: f64 = 20_000.;
const MAX_AT: f64 = 1e8;

fn sane(r: Rect) -> Option<Rect> {
    let far = |v: f64| (0. ..MAX_AT).contains(&v);
    let side = |v: f64| v > 1. && v < MAX_SIDE;
    (far(r[0]) && far(r[1]) && side(r[2]) && side(r[3])).then_some(r)
}
/// The box that an `office:annotation` says. Without the four measures, it goes where it always does.
pub fn of_odf(n: &Node) -> Option<Rect> {
    let v = |k: &str| n.attr(k).and_then(points);
    sane([v("x")?, v("y")?, v("width")?, v("height")?])
}
/// The attributes of an `office:annotation` with its box.
pub fn to_odf(r: &Rect) -> String {
    let cm = |v: f64| format!("{}cm", super::short(v / 72. * 2.54));
    format!(" svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\"", cm(r[2]), cm(r[3]), cm(r[0]), cm(r[1]))
}

/// That of the notes that are that high. LibreOffice adds the padding to the height of one that does not
/// say its least, each time that it opens it. `Note` is the style that it has for all of them. It is not
/// in the file: Calc does not open one with a common style of shapes and no default one, and with a
/// default one the next shape drawn there would be another.
pub fn style(name: &str, height: Option<f64>, paint: &str) -> String {
    let least = height.map(|h| format!(" fo:min-height=\"{}cm\"", super::short((h / 72. * 2.54 - 0.2).max(0.)))).unwrap_or_default();
    format!("<style:style style:name=\"{name}\" style:family=\"graphic\" style:parent-style-name=\"Note\"><style:graphic-properties{least}{paint}/></style:style>")
}

/// How a note looks, besides its letters.
#[derive(Default)]
pub struct Look {
    /// Attributes of its style: what it is painted of.
    pub paint: String,
    /// Its own ones: how its text is aligned and whether it is locked, which ODF does not say.
    pub said: String,
}
/// What is said of a note in its VML: the element, the attribute here and its values.
const SAID: [(&str, &str, &[&str]); 4] = [
    ("Locked", "ro:locked", &["False"]),
    ("LockText", "ro:lock-text", &["False"]),
    ("TextHAlign", "ro:text-align", &["Center", "Right", "Justify", "Distributed"]),
    ("TextVAlign", "ro:vertical-align", &["Center", "Bottom", "Justify", "Distributed"]),
];
/// The colours of the notes of Excel and of LibreOffice.
const USUAL: [&str; 2] = ["ffffe1", "ffffc0"];
fn paint(v: &str) -> Option<String> {
    super::color_hex(v.split(' ').next()?).map(|c| c.to_lowercase()).filter(|c| !USUAL.contains(&c.as_str()))
}
/// The notes of a VML drawing that do not look as the usual ones.
pub fn looks_of_vml(n: &Node, into: &mut std::collections::BTreeMap<(u32, u32), Look>) {
    n.walk(&mut |s| {
        let Some(d) = s.child("ClientData").filter(|d| s.is("shape") && d.attr("ObjectType") == Some("Note")) else { return };
        let number = |k: &str| d.child(k).and_then(|n| n.text.trim().parse::<u32>().ok());
        let (Some(f), Some(c)) = (number("Row"), number("Column")) else { return };
        let mut l = Look { paint: s.attr("fillcolor").and_then(paint).map(|c| format!(" draw:fill=\"solid\" draw:fill-color=\"#{c}\"")).unwrap_or_default(), ..Default::default() };
        for (e, a, values) in SAID {
            let v = d.child(e).map(|x| x.text.trim());
            if let Some(v) = values.iter().find(|x| v == Some(x)) {
                l.said.push_str(&format!(" {a}=\"{v}\""));
            }
        }
        if !l.paint.is_empty() || !l.said.is_empty() {
            into.insert((f, c), l);
        }
    });
}
/// The same from an `office:annotation` and the attributes of its style: the colour, and the elements of its VML.
pub fn look_of_odf(n: &Node, style: Option<&Node>) -> (Option<String>, String) {
    let fill = style.filter(|s| s.attr("fill") != Some("none")).and_then(|s| s.attr("fill-color")).and_then(paint);
    let said = SAID.iter().filter_map(|(e, a, values)| n.attr(a).filter(|v| values.contains(v)).map(|v| format!("<x:{e}>{v}</x:{e}>"))).collect();
    (fill, said)
}

/// The place in the `style` of a VML shape, and its anchor. `at` gives the column and the row of a
/// point, each with what is left over.
pub fn to_vml(r: Option<&Rect>, at: impl Fn(f64, f64) -> ((u32, f64), (u32, f64))) -> (String, String) {
    let Some(r) = r else { return ("margin-left:59.25pt;margin-top:1.5pt;width:108pt;height:59.25pt".into(), String::new()) };
    let px = |v: f64| (v / PX).round().clamp(0., 10_000.);
    let corner = |x: f64, y: f64| {
        let ((c, dx), (f, dy)) = at(x, y);
        format!("{c}, {}, {f}, {}", px(dx), px(dy))
    };
    let [x, y, w, h] = r.map(|v| super::short(v));
    (
        format!("margin-left:{x}pt;margin-top:{y}pt;width:{w}pt;height:{h}pt"),
        format!("<x:Anchor>{}, {}</x:Anchor>", corner(r[0], r[1]), corner(r[0] + r[2], r[1] + r[3])),
    )
}

/// Where each column starts, to ask for the columns of many notes.
pub struct Columns {
    /// (first column, where it starts, width of each)
    runs: Vec<(u32, f64, f64)>,
}
impl Columns {
    /// `v`: (first, one past the last, width), sorted.
    pub fn new(v: impl Iterator<Item = (u32, u32, f64)>, default: f64) -> Columns {
        let (mut runs, mut x, mut done) = (vec![], 0., 0);
        for (a, z, w) in v {
            if a > done {
                runs.push((done, x, default));
                x += (a - done) as f64 * default;
                done = a;
            }
            if z > done {
                runs.push((done, x, w));
                x += (z - done) as f64 * w;
                done = z;
            }
        }
        runs.push((done, x, default));
        Columns { runs }
    }
    pub fn left(&self, c: u32) -> f64 {
        let (a, x, w) = self.runs[self.runs.partition_point(|r| r.0 <= c).saturating_sub(1)];
        x + c.saturating_sub(a) as f64 * w
    }
    /// The column at that distance and what is left over.
    pub fn at(&self, x: f64) -> (u32, f64) {
        let (a, left, w) = self.runs[self.runs.partition_point(|r| r.1 <= x).saturating_sub(1)];
        let n = if w > 0. { ((x - left) / w).floor().clamp(0., MAX_COLS.saturating_sub(a + 1) as f64) } else { 0. };
        (a + n as u32, (x - left - n * w).max(0.))
    }
}

/// The anchor of a note and what its `style` says.
pub struct Anchored {
    anchor: [u32; 8],
    style: Option<Rect>,
}
/// The notes of a VML drawing that are not where every new one goes.
pub fn of_vml(n: &Node, into: &mut Vec<((u32, u32), Anchored)>) {
    n.walk(&mut |s| {
        let Some(d) = s.child("ClientData").filter(|d| s.is("shape") && d.attr("ObjectType") == Some("Note")) else { return };
        let number = |k: &str| d.child(k).and_then(|n| n.text.trim().parse::<u32>().ok());
        let (Some(f), Some(c)) = (number("Row"), number("Column")) else { return };
        let v: Vec<u32> = d.child("Anchor").iter().flat_map(|a| a.text.split(',')).take(9).filter_map(|t| t.trim().parse().ok()).collect();
        let Ok(anchor) = <[u32; 8]>::try_from(v) else { return };
        // The one RustyCalc gives to a new note: nobody has chosen it.
        if anchor == [c.saturating_add(1), 15, f.saturating_sub(1), 10, c.saturating_add(3), 15, f.saturating_add(3), 4] {
            return;
        }
        let style = s.attr("style").unwrap_or_default();
        let said = |k: &str| style.split(';').filter_map(|p| p.split_once(':')).find(|p| p.0.trim() == k).and_then(|p| points(p.1));
        let style = (|| Some([said("margin-left")?, said("margin-top")?, said("width")?, said("height")?]))();
        into.push(((f, c), Anchored { anchor, style }));
    });
}
impl Anchored {
    /// `left` and `top` say where a column and a row start.
    pub fn rect(&self, left: impl Fn(u32) -> f64, top: impl Fn(u32) -> f64) -> Option<Rect> {
        let a = &self.anchor;
        let x = |k: usize| left(a[k].min(MAX_COLS - 1)) + a[k + 1].min(10_000) as f64 * PX;
        let y = |k: usize| top(a[k].min(MAX_ROWS - 1)) + a[k + 1].min(10_000) as f64 * PX;
        let r = [x(0), y(2), x(4) - x(0), y(6) - y(2)];
        // Rows and columns may have changed since the `style` was written; the anchor follows them.
        let exact = self.style.filter(|s| s.iter().zip(&r).all(|(a, b)| (a - b).abs() <= SAME));
        sane(exact.unwrap_or(r))
    }
}
