//! Filters by the colour of the cells or of their letters. ODF has no words for them: this is
//! what LibreOffice writes.
use super::{color_hex, escaped};
use ooxml::theme::Color;
use ooxml::xml::Node;

/// The colour in a differential format of Excel: the front one of a solid fill, also for letters.
pub fn color(dxfs: &[Node], i: usize, read: &dyn Fn(&Node) -> Option<Color>) -> Option<Color> {
    let d = dxfs.get(i)?;
    let pattern = d.child("fill").and_then(|f| f.child("patternFill")).filter(|p| p.attr("patternType") != Some("none"));
    let of_fill = pattern.and_then(|p| p.child("fgColor").filter(|_| p.attr("patternType") == Some("solid")).or(p.child("bgColor")));
    of_fill.or_else(|| d.child("font").and_then(|f| f.child("color"))).and_then(read)
}

/// `colorFilter` as a condition on column `k`.
pub fn odf(k: u32, f: &Node, dxf: &dyn Fn(usize) -> Option<Color>) -> String {
    let background = !matches!(f.attr("cellColor"), Some("0" | "false"));
    let value = match f.num::<usize>("dxfId").and_then(dxf) {
        Some(c) => format!("#{:06x}", c & 0xFFFFFF),
        None => if background { "transparent" } else { "window-font-color" }.into(),
    };
    format!("<table:filter-condition table:field-number=\"{k}\" table:value=\"{value}\" table:operator=\"=\" loext:data-type=\"{}\"/>", if background { "background-color" } else { "text-color" })
}

/// The other way round, if it is one. `dxf` adds a differential format with that colour.
pub fn xlsx(k: u32, c: &Node, dxf: &mut dyn FnMut(Option<&str>) -> u32) -> Option<String> {
    let background = match c.attr("data-type")? {
        "background-color" => true,
        "text-color" => false,
        _ => return None,
    };
    let value = c.attr("value").filter(|v| !v.is_empty()).or_else(|| c.child("filter-set-item").and_then(|i| i.attr("value"))).unwrap_or("");
    let id = dxf(color_hex(value).as_deref());
    Some(format!("<filterColumn colId=\"{k}\"><colorFilter dxfId=\"{}\"{}/></filterColumn>", escaped(&id.to_string()), if background { "" } else { " cellColor=\"0\"" }))
}
