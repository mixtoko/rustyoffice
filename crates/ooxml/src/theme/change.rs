//! The colours and the letters of a theme, changed in its part. Everything else in it stays.
use super::COLOR_NAMES;
use crate::tree::{escape, Child, Tree};
use crate::Error;

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

/// Puts other colours (as in `Theme::colors`) and the letters of the headings and of the text.
pub fn change(t: &mut Tree, name: &str, colors: [u32; 12], heading: &str, body: &str) -> Result<(), Error> {
    let damaged = || Error::Corrupt("el tema está dañado".into());
    let pa = t.root.namespace(A).unwrap_or_else(|| t.root.prefix().to_string());
    let n = |l: &str| if pa.is_empty() { l.to_string() } else { format!("{pa}:{l}") };
    let new: Vec<_> = COLOR_NAMES.iter().zip(colors).map(|(k, c)| t.from_text(&format!("<{}><{} val=\"{:06X}\"/></{}>", n(k), n("srgbClr"), c & 0xFF_FFFF, n(k)))).collect();
    let fonts = [("majorFont", heading), ("minorFont", body)].map(|(k, f)| (k, t.from_text(&format!("<{} typeface=\"{}\"/>", n("latin"), escape(f)))));
    let el = t.root.child_mut("themeElements").ok_or_else(damaged)?;
    let cs = el.child_mut("clrScheme").ok_or_else(damaged)?;
    cs.set_attr("name", name);
    // Extra children (extLst) go after the colours.
    cs.children.retain(|h| matches!(h, Child::E(c) if !COLOR_NAMES.contains(&c.local())));
    cs.children.splice(0..0, new.into_iter().map(Child::E));
    if let Some(fs) = el.child_mut("fontScheme") {
        fs.set_attr("name", name);
        for (k, f) in fonts {
            if let Some(m) = fs.child_mut(k) {
                m.remove("latin");
                m.children.insert(0, Child::E(f));
            }
        }
    }
    Ok(())
}
