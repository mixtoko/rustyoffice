//! Colours of the theme in ODF as LibreOffice writes them: beside the colour that is seen, an element
//! that says which one of the theme it is and how much lighter or darker.
//!
//! In here one is a colour with the top byte of `ooxml::theme::picked`. The writers put it in a style
//! as one more attribute (`said`), that `as_elements` turns into its element when the style is whole;
//! the readers of a text tree find it after the colour (`joined`, `parse`).
use ooxml::theme::picked::{known, of_theme, plain};
use std::fmt::Write as _;

/// The names of ODF, in the order of `Theme::colors`.
pub const NAMES: [&str; 12] = ["dark1", "light1", "dark2", "light2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hyperlink", "followed-hyperlink"];
/// What has a colour, and the attribute that says it.
const OF: [(&str, &str); 3] = [("char", "fo:color"), ("fill", "draw:fill-color"), ("stroke", "svg:stroke-color")];
/// Nothing that comes from a file has this in it.
const SAID: &str = " \u{1}";

/// What goes in the attributes of a style with a colour: nothing if it is not one of the theme.
pub fn said(what: &str, c: u32) -> String {
    if of_theme(c).is_some() { format!("{SAID}{what}=\"{}\"", c >> 24) } else { String::new() }
}
/// The same for what has no place for that element: an attribute for this program (`dom::join_stop`).
pub fn beside(c: u32) -> String {
    if of_theme(c).is_some() { format!(" {BESIDE}=\"{}\"", c >> 24) } else { String::new() }
}
pub const BESIDE: &str = "ro:theme";
/// The attribute that has the colour of which one of those speaks.
pub fn colour_of(said: &str) -> Option<&'static str> {
    let what = said.strip_prefix('\u{1}')?;
    OF.iter().find(|o| o.0 == what).map(|o| o.1)
}
/// The body of a style with those attributes as the elements they are.
pub fn as_elements(body: String) -> String {
    if !body.contains(SAID) {
        return body;
    }
    let mut o = String::with_capacity(body.len() + 200);
    let mut rest = body.as_str();
    // Tag by tag, without what is written between them.
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>').map_or(rest.len(), |k| start + k);
        let (before, tag) = (&rest[..start], &rest[start..end]);
        o.push_str(before);
        rest = &rest[(end + 1).min(rest.len())..];
        let mut inside = String::new();
        let mut kept = tag.trim_end_matches('/').to_string();
        while let Some((a, b)) = kept.split_once(SAID) {
            let Some((what, n, b)) = b.split_once("=\"").and_then(|(w, x)| x.split_once('"').map(|(n, b)| (w, n, b))) else { break };
            inside += &element(what, n.parse::<u32>().unwrap_or(0) << 24);
            kept = format!("{a}{b}");
        }
        o.push_str(&kept);
        if inside.is_empty() {
            o.push_str(&tag[kept.len()..]);
            o.push('>');
            continue;
        }
        o.push('>');
        o.push_str(&inside);
        if tag.ends_with('/') {
            let name = kept[1..].split([' ', '\n']).next().unwrap_or("");
            let _ = write!(o, "</{name}>");
        }
    }
    o + rest
}
/// The same with nothing of them.
pub fn without(body: String) -> String {
    let mut o = body;
    while let Some(i) = o.find(SAID) {
        let n = o[i..].match_indices('"').nth(1).map_or(o.len() - i, |q| q.0 + 1);
        o.replace_range(i..i + n, "");
    }
    o
}
fn element(what: &str, c: u32) -> String {
    let Some((slot, tone)) = of_theme(c) else { return String::new() };
    let mut o = format!("<loext:{what}-complex-color loext:theme-type=\"{}\" loext:color-type=\"theme\"", NAMES[slot]);
    if tone == 0 {
        return o + "/>";
    }
    o.push('>');
    let mut one = |k: &str, v: u32| _ = write!(o, "<loext:transformation loext:type=\"{k}\" loext:value=\"{}\"/>", v * 100);
    one("lummod", 100 - tone.unsigned_abs() as u32);
    if tone > 0 {
        one("lumoff", tone as u32);
    }
    o + &format!("</loext:{what}-complex-color>")
}

/// The top byte of a colour with this name and these changes, one after the other, if it is one of the
/// tones of the program.
pub fn mark<'a>(name: &str, changes: impl Iterator<Item = (&'a str, &'a str)>) -> Option<u32> {
    let slot = NAMES.iter().position(|n| *n == name)?;
    let (mut keeps, mut adds) = (100f64, 0f64);
    for (k, v) in changes {
        let v = v.parse::<f64>().ok()? / 100.;
        match k {
            "lummod" => keeps = v,
            "lumoff" => adds = v,
            // How much of the way to white or to black.
            "tint" => (keeps, adds) = (100. - v, v),
            "shade" => keeps = 100. - v,
            _ => return None,
        }
    }
    let tone = if adds == 0. { keeps - 100. } else { adds };
    if adds != 0. && (keeps + adds - 100.).abs() > 0.5 {
        return None;
    }
    // It rounds down at each step, and Word keeps only 255.
    known(slot, if (tone - tone.round()).abs() <= 0.2 { tone.round() } else { tone })
}
/// The colours of a `loext:theme-colors`, by the names it has.
pub fn colors<'a>(said: impl Iterator<Item = (&'a str, &'a str)>) -> [u32; 12] {
    let mut o = ooxml::theme::Theme::default().colors;
    for (n, c) in said {
        if let (Some(k), Some(c)) = (NAMES.iter().position(|x| *x == n), parse(c)) {
            o[k] = plain(c);
        }
    }
    o
}
/// Whether a colour is, as it is seen, the one of a theme that it says to be. Each program rounds in its way.
pub fn is_seen(c: u32, theme: &[u32; 12]) -> bool {
    let is = ooxml::theme::Theme { colors: *theme, ..Default::default() }.again(c);
    [16, 8, 0].iter().all(|k| (is >> k & 0xFF).abs_diff(c >> k & 0xFF) <= 8)
}
/// A colour as it was read, without the one of the theme that it says to be when it is seen as another: what LibreOffice
/// leaves under a colour given by hand is the one of the style behind it.
pub fn honest(c: u32, theme: Option<&[u32; 12]>) -> u32 {
    let known = theme.map_or_else(|| is_seen(c, &ooxml::theme::Theme::default().colors), |t| is_seen(c, t));
    if known { c } else { plain(c) }
}
/// The `loext:theme` of a document with these colours.
pub fn theme(colors: &[u32; 12]) -> String {
    let v: String = NAMES.iter().zip(colors).map(|(n, c)| format!("<loext:color loext:name=\"{n}\" loext:color=\"#{:06x}\"/>", plain(*c))).collect();
    format!("<loext:theme loext:name=\"Office\"><loext:theme-colors loext:name=\"Office\">{v}</loext:theme-colors></loext:theme>")
}
/// What goes after a colour in the attribute that has it, from the element beside it.
pub fn joined<'a>(n: &str, attr: &dyn Fn(&str) -> Option<&'a str>, changes: impl Iterator<Item = (&'a str, &'a str)>) -> Option<(&'static str, String)> {
    let (what, m) = of(n, attr, changes)?;
    let (_, k) = OF.iter().find(|o| o.0 == what)?;
    Some((k, format!("@{}", m >> 24)))
}
/// What an element beside a colour says of it: whose it is and its top byte.
pub fn of<'n, 'a>(n: &'n str, attr: &dyn Fn(&str) -> Option<&'a str>, changes: impl Iterator<Item = (&'a str, &'a str)>) -> Option<(&'n str, u32)> {
    let what = n.strip_prefix("loext:")?.strip_suffix("-complex-color")?;
    (attr("loext:color-type") == Some("theme")).then_some(())?;
    Some((what, mark(attr("loext:theme-type")?, changes)?))
}
/// `#rrggbb`, and what `joined` says after it.
pub fn parse(s: &str) -> Option<u32> {
    let s = s.trim().strip_prefix('#')?;
    let (h, of) = s.split_once('@').map_or((s, 0), |(h, k)| (h, k.parse::<u8>().unwrap_or(0)));
    (h.len() == 6 && !h.starts_with('+')).then_some(())?;
    Some((of as u32) << 24 | u32::from_str_radix(h, 16).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_said_is_read() {
        let c = 92 << 24 | 0x2F5597;
        let s = as_elements(format!(">text<style:a x=\"1\"/><style:b fo:color=\"#2f5597\"{} y=\"2\"/><c>", said("char", c)));
        assert!(s.starts_with(">text<style:a x=\"1\"/><style:b fo:color=\"#2f5597\" y=\"2\"><loext:char-complex-color loext:theme-type=\"accent") && s.ends_with("</style:b><c>"), "{s}");
        let open = as_elements(format!("<a{}{} k=\"v\"><b/></a>", said("fill", 81 << 24), said("stroke", 82 << 24)));
        assert_eq!(open, "<a k=\"v\"><loext:fill-complex-color loext:theme-type=\"accent1\" loext:color-type=\"theme\"/><loext:stroke-complex-color loext:theme-type=\"accent1\" loext:color-type=\"theme\"><loext:transformation loext:type=\"lummod\" loext:value=\"9500\"/><loext:transformation loext:type=\"lumoff\" loext:value=\"500\"/></loext:stroke-complex-color><b/></a>");
        assert_eq!(without(format!("a=\"1\"{} b=\"2\"{}", said("fill", 81 << 24), said("char", 82 << 24))), "a=\"1\" b=\"2\"");
        assert_eq!((said("char", 0x123456), as_elements("<a b=\"@\"/>".into())), (String::new(), "<a b=\"@\"/>".into()));
        for tag in 1..=240u32 {
            let (slot, tone) = of_theme(tag << 24).unwrap();
            let k = tone.unsigned_abs() as i32;
            let v = if tone == 0 { vec![] } else if tone > 0 { vec![("lummod", (100 - k) * 100), ("lumoff", k * 100)] } else { vec![("lummod", (100 - k) * 100)] };
            let v: Vec<_> = v.into_iter().map(|(a, b)| (a, b.to_string())).collect();
            assert_eq!(mark(NAMES[slot], v.iter().map(|(a, b)| (*a, b.as_str()))), Some(tag << 24));
        }
    }
    /// As LibreOffice says what comes from Word and from Excel.
    #[test]
    fn those_of_libreoffice() {
        let tone = |v: &[(&str, &str)]| mark("accent1", v.iter().copied()).and_then(|m| of_theme(m)).map(|x| x.1);
        assert_eq!((tone(&[("tint", "4000")]), tone(&[("shade", "2509")]), tone(&[("lummod", "4000"), ("lumoff", "5999")]), tone(&[])), (Some(40), Some(-25), Some(60), Some(0)));
        assert_eq!((tone(&[("lummod", "4321")]), tone(&[("lummod", "5000"), ("lumoff", "1000")]), tone(&[("hue", "1")]), mark("none", [].into_iter())), (None, None, None, None));
        assert_eq!((parse("#8faadc@16"), parse("#8faadc"), parse("8faadc"), parse("#8faadc@999"), parse("#8f"), parse("#+faadc")), (Some(16 << 24 | 0x8FAADC), Some(0x8FAADC), None, Some(0x8FAADC), None, None));
    }
}
