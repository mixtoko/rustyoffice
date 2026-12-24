//! Embedded objects between ODT and Word. In the model each one goes just before its picture.
use super::dom::E;
use super::model::{Anchor, Figure, HAlign, Image, Ins, RelH, RelV, VAlign, Wrap};
use crate::objects::Object;
use crate::slides::model::{Color, Kind, Line, Rect, Shape};
use std::fmt::Write;

/// The picture of an object: only that, although it came turned or with a line around.
pub(super) fn picture(i: &Ins) -> Option<Image> {
    match i {
        Ins::Image(i) => Some(i.clone()),
        Ins::Figure(f) => match f.shape.kind {
            Kind::Image { middle, .. } => {
                let b = &f.shape.bbox;
                Some(Image { middle, width: b.w as f32 / 12_700., height: b.h as f32 / 12_700., anchor: f.anchor.clone(), rise: 0., name: f.shape.name.clone(), description: f.shape.description.clone().unwrap_or_default(), washout: false, look: Default::default(), signature: None, map: None, kept: Default::default() })
            }
            _ => None,
        },
        _ => None,
    }
}

/// The style of VML and what goes in the shape so that it is where it says.
fn place(a: &Anchor) -> (String, String) {
    let mut s = String::from("position:absolute;");
    let axis = |s: &mut String, align: Option<&str>, rel: &str, axis: &str, side: &str, d: f32| {
        let _ = write!(s, "margin-{side}:{d:.2}pt;mso-position-{axis}-relative:{rel};");
        if let Some(v) = align {
            let _ = write!(s, "mso-position-{axis}:{v};");
        }
    };
    let h = a.h_align.map(|x| match x {
        HAlign::Left => "left",
        HAlign::Center => "center",
        HAlign::Right => "right",
    });
    let v = a.v_align.map(|x| match x {
        VAlign::Top => "top",
        VAlign::Center => "center",
        VAlign::Bottom => "bottom",
    });
    let rh = match a.rel_h {
        RelH::Page => "page",
        RelH::Margin => "margin",
        _ => "text",
    };
    let rv = match a.rel_v {
        RelV::Page => "page",
        RelV::Margin => "margin",
        _ => "text",
    };
    axis(&mut s, h, rh, "horizontal", "left", a.x);
    axis(&mut s, v, rv, "vertical", "top", a.y);
    let z = a.depth.unwrap_or(1).clamp(1, 0x7FFF_FFFF) as i64;
    let _ = write!(s, "z-index:{};", if a.fitting == Wrap::Behind { -z } else { z });
    for (k, v) in [("top", a.margin[0]), ("bottom", a.margin[1]), ("left", a.margin[2]), ("right", a.margin[3])] {
        if v != 0. {
            let _ = write!(s, "mso-wrap-distance-{k}:{v:.2}pt;");
        }
    }
    let wrap = match a.fitting {
        Wrap::Square => "<w10:wrap xmlns:w10=\"urn:schemas-microsoft-com:office:word\" type=\"square\"/>",
        Wrap::TopAndBottom => "<w10:wrap xmlns:w10=\"urn:schemas-microsoft-com:office:word\" type=\"topAndBottom\"/>",
        _ => "",
    };
    (s, wrap.into())
}
/// How the frame of an object is: turned, flipped, cropped or with a line around.
fn dress(s: &Shape) -> (String, String, String) {
    let (mut style, mut shape, mut image) = (String::new(), String::new(), String::new());
    if s.bbox.rot != 0. {
        let _ = write!(style, "rotation:{:.4};", s.bbox.rot);
    }
    if s.bbox.fh || s.bbox.fv {
        let _ = write!(style, "flip:{};", [(s.bbox.fh, "x"), (s.bbox.fv, "y")].iter().filter(|f| f.0).map(|f| f.1).collect::<Vec<_>>().join(" "));
    }
    if let Some((l, c)) = s.line.as_ref().and_then(|l| Some((l, l.color.as_ref()?))) {
        let _ = write!(shape, " stroked=\"t\" strokecolor=\"#{:06x}\" strokeweight=\"{:.2}pt\"", c.rgb & 0xFF_FFFF, (l.width as f64 / 12_700.).max(0.25));
    }
    if let Kind::Image { clip, .. } = &s.kind {
        for (k, v) in ["cropleft", "croptop", "cropright", "cropbottom"].iter().zip(clip).filter(|x| *x.1 != 0. && x.1.is_finite()) {
            let _ = write!(image, " {k}=\"{}f\"", (*v as f64 * 65_536.).round() as i64);
        }
    }
    (style, shape, image)
}
/// The picture of an object of a DOCX, with what `dress` writes.
pub(super) fn dressed(e: &E, style: &str, im: Image) -> Ins {
    let get = |k: &str| style.split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == k)).map(|x| x.1.trim());
    let rot = get("rotation").and_then(|r| match r.strip_suffix("fd") {
        Some(r) => r.parse::<f64>().ok().map(|r| r / 65_536.),
        None => r.parse::<f64>().ok(),
    });
    let rot = rot.filter(|r| r.is_finite()).map_or(0., |r| r.rem_euclid(360.));
    let flip = |k: &str| get("flip").is_some_and(|f| f.split_whitespace().any(|f| f == k));
    let line = matches!(e.attr("stroked"), Some("t" | "true")).then(|| Line {
        color: Some(Color { rgb: e.attr("strokecolor").and_then(super::docx_read::vml_color).and_then(|c| u32::from_str_radix(&c, 16).ok()).unwrap_or(0), alpha: 1., auto: false }),
        width: (e.attr("strokeweight").and_then(super::model::length).unwrap_or(0.75).clamp(0., 100.) as f64 * 12_700.) as i64,
        ..Default::default()
    });
    let data = e.find("v:imagedata");
    let clip = ["cropleft", "croptop", "cropright", "cropbottom"].map(|k| {
        let v = data.and_then(|d| d.attr(k)).and_then(|v| match v.strip_suffix('f') {
            Some(v) => v.parse::<f64>().ok().map(|v| v / 65_536.),
            None => v.parse().ok(),
        });
        v.filter(|v| v.is_finite()).map_or(0., |v| v.clamp(-10., 0.95)) as _
    });
    let bbox = Rect { w: (im.width as f64 * 12_700.) as i64, h: (im.height as f64 * 12_700.) as i64, rot, fh: flip("x"), fv: flip("y"), ..Default::default() };
    if rot == 0. && !bbox.fh && !bbox.fv && line.is_none() && clip.iter().all(|c| *c == 0.) {
        return Ins::Image(im);
    }
    let shape = Shape { bbox, line, description: Some(im.description).filter(|d| !d.is_empty()), ..Shape::fresh(Kind::Image { middle: im.middle, clip }) };
    Ins::Figure(Box::new(Figure { shape, charts: vec![], texts: vec![], anchor: im.anchor, room: [0.; 4], kept: Default::default() }))
}
/// An old drawing with only one shape, placed as its picture is.
pub(super) fn arranged(x: String, im: &Image) -> String {
    let Some(a) = &im.anchor else { return x };
    let (style, wrap) = place(a);
    x.replacen(" style=\"", &format!(" style=\"{style}"), 1).replacen("</v:shape>", &format!("{wrap}</v:shape>"), 1)
}
/// The object as Word has it.
pub(super) fn word(o: &Object, n: u32, im: &Image, seen: &Ins, picture: &str, data: &str) -> String {
    let mut x = ooxml::embedded::word_object(n, &o.prog, picture, data, (im.width, im.height), (im.width, im.height));
    if let Ins::Figure(f) = seen {
        let (style, shape, image) = dress(&f.shape);
        x = x.replacen("style=\"width:", &format!("style=\"{style}width:"), 1).replacen("o:ole=\"\"", &format!("o:ole=\"\"{shape}"), 1).replacen("<v:imagedata ", &format!("<v:imagedata{image} "), 1);
    }
    x = arranged(x, im);
    if !im.description.is_empty() {
        x = x.replacen("o:ole=\"\"", &format!("alt=\"{}\" o:ole=\"\"", super::dom::xml_escape(&im.description)), 1);
    }
    x
}
