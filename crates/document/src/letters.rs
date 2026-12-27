//! What letters have that Word keeps outside its oldest words: the features of their font, how
//! much is seen through them and whether they are turned.
use crate::{Arc, PropC};
use ooxml::font_features as ff;
use ooxml::xml::Node;

/// Bytes of the name of a font. A longer one is of none, and it would be said again in every run of what is
/// saved in other formats.
pub(crate) const MAX_NAME: usize = 255;

/// Another font; its name can say what it is asked for, as LibreOffice writes it.
pub(crate) fn font(c: &mut PropC, name: &str) {
    let (n, f) = if name.contains(':') { ff::split(name) } else { (name, None) };
    if n.len() > MAX_NAME {
        return;
    }
    if f.is_some() || c.features.as_ref().is_some_and(|w| w.starts_with(ff::WHOLE)) {
        c.features = f.and_then(|f| kept(&format!("!{f}")));
    }
    c.font = n.into();
}
impl PropC {
    /// Another font, as it is typed.
    pub fn name_font(&mut self, name: &str) {
        font(self, name);
    }
    /// Asks the font for something else in one of the groups.
    pub fn ask(&mut self, g: ff::Group, now: &str) {
        self.features = kept(&ff::with(self.features.as_deref().unwrap_or(""), g, now));
    }
}
/// The features to keep: none if all is as always.
fn kept(f: &str) -> Option<Arc<str>> {
    let p = ff::plain(f);
    match p.is_empty() {
        true => None,
        _ if f.starts_with(ff::WHOLE) => Some(format!("!{p}").into()),
        _ => Some(p.into()),
    }
}
/// What an element of a run says of the features of its font.
pub(crate) fn said(name: &str, x: &Node) -> Option<String> {
    if name == "features" {
        return x.attr("val").filter(|v| !v.is_empty() && v.len() <= ff::MAX).map(String::from);
    }
    if !ff::OF_WORD.iter().any(|w| w.1 == name) {
        return None;
    }
    ff::from_word(name, x.attr("val"), x.children.iter().filter(|s| &*s.name == "styleSet").filter_map(|s| s.attr("id"))).map(|s| s.1)
}
/// How much is seen of the letters that `textFill` paints, in per cent.
fn opacity(fill: &Node) -> u8 {
    let alpha = fill.child("solidFill").and_then(|s| s.children.first()).and_then(|c| c.child("alpha")).and_then(|a| a.num::<f32>("val"));
    // Word says how much is seen through them.
    100 - alpha.filter(|a| a.is_finite()).map_or(0, |a| (a / 1000.).round().clamp(0., 100.) as u8)
}

/// The only colour of a fill, if it is not one of the theme.
fn plain_color(fill: &Node) -> Option<u32> {
    let c = fill.child("solidFill")?.child("srgbClr").filter(|c| c.children.iter().all(|x| &*x.name == "alpha"))?;
    u32::from_str_radix(c.attr("val").filter(|v| v.len() == 6)?, 16).ok()
}

#[inline(never)]
pub(crate) fn apply(c: &mut PropC, name: &str, x: &Node) {
    match name {
        "textFill" => {
            c.fx.opacity = opacity(x);
            // The colour is there too, and it is the one that holds. Black can also be the automatic one.
            if let Some(v) = plain_color(x).filter(|v| *v != 0) {
                c.color = Some(v);
            }
        }
        "eastAsianLayout" => {
            c.fx.turn = match x.attr("vert") {
                Some("1" | "true" | "on") => if x.attr("turn") == Some("270") { 270 } else { 90 },
                _ => 0,
            };
            c.fx.fit = c.fx.turn != 0 && !matches!(x.attr("vertCompress"), Some("1" | "true" | "on"));
        }
        _ => {
            if let Some(f) = said(name, x) {
                c.features = kept(&ff::over(c.features.as_deref().unwrap_or(""), &f));
            }
        }
    }
}
