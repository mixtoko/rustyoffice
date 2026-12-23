//! Embedded objects between ODT and Word. In the model each one goes just before its picture.
use super::model::{Anchor, HAlign, Image, Ins, RelH, RelV, VAlign, Wrap};
use crate::objects::Object;
use crate::slides::model::Kind;
use std::fmt::Write;

/// The picture of an object: only that, although it came turned or with a line around.
pub(super) fn picture(i: &Ins) -> Option<Image> {
    match i {
        Ins::Image(i) => Some(i.clone()),
        Ins::Figure(f) => match f.shape.kind {
            Kind::Image { middle, .. } => {
                let b = &f.shape.bbox;
                Some(Image { middle, width: b.w as f32 / 12_700., height: b.h as f32 / 12_700., anchor: f.anchor.clone(), description: f.shape.description.clone().unwrap_or_default(), washout: false, look: Default::default() })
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
/// The object as Word has it.
pub(super) fn word(o: &Object, n: u32, im: &Image, picture: &str, data: &str) -> String {
    let mut x = ooxml::embedded::word_object(n, &o.prog, picture, data, (im.width, im.height));
    if let Some(a) = &im.anchor {
        let (style, wrap) = place(a);
        x = x.replacen("style=\"width:", &format!("style=\"{style}width:"), 1).replacen("</v:shape>", &format!("{wrap}</v:shape>"), 1);
    }
    if !im.description.is_empty() {
        x = x.replacen("o:ole=\"\"", &format!("alt=\"{}\" o:ole=\"\"", super::dom::xml_escape(&im.description)), 1);
    }
    x
}
