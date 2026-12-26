//! What DrawingML takes from its theme, said by its value, so that what goes to another document looks
//! there as it did.
use super::Theme;
use crate::tree::Elem;

/// The colours and the letters by their name are said by their value. A colour keeps how much lighter,
/// darker or clearer it is than that of the theme. True if there was anything.
pub fn said(e: &mut Elem, t: &Theme) -> bool {
    let mut any = false;
    e.walk_mut(&mut |x| any |= one(x, t));
    any
}
fn one(x: &mut Elem, t: &Theme) -> bool {
    if x.is("schemeClr") {
        // Also with a prefix, as Word has it in its effects. `phClr` is whatever colour it is given.
        let Some(key) = x.attributes().into_iter().map(|a| a.0).find(|k| k.rsplit(':').next() == Some("val")) else { return false };
        let Some(c) = x.attr("val").and_then(|v| t.by_name(&v)) else { return false };
        let pre = x.prefix().to_string();
        x.name = if pre.is_empty() { "srgbClr".into() } else { format!("{pre}:srgbClr").into() };
        // In small letters: a chart that arrives with the usual colours in capitals takes those of the
        // theme it goes to (`chart::parts::arriving`), and these are not to.
        x.set_attr(&key, &format!("{c:06x}"));
        return true;
    }
    let Some(f) = x.attr("typeface").filter(|f| f.starts_with('+')) else { return false };
    let name = match f.as_str() {
        "+mj-lt" => &t.major,
        "+mn-lt" => &t.minor,
        _ => return false,
    };
    x.set_attr("typeface", name);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Tree;

    #[test]
    fn by_its_value() {
        let own = Theme { major: "Georgia & co".into(), ..Theme::default() };
        // As the map of a dark master leaves it.
        let mut t = Theme { unmapped: own.colors.first_chunk().copied(), ..own };
        (t.colors[0], t.colors[1]) = (0xFFFFFF, 0x44546A);
        let mut x = Tree::read(br#"<a:x xmlns:a="u"><a:schemeClr val="tx1"/><a:schemeClr val="bg1"><a:lumMod val="75000"/></a:schemeClr><a:schemeClr val="dk1"/><a:schemeClr val="phClr"/><w14:schemeClr w14:val="accent1"/><a:latin typeface="+mj-lt"/><a:latin typeface="Arial"/><a:ea typeface="+mj-ea"/><a:schemeClr/></a:x>"#).unwrap();
        assert!(said(&mut x.root, &t));
        let mut o = String::new();
        x.root.write(&mut o);
        assert_eq!(o, r#"<a:x xmlns:a="u"><a:srgbClr val="ffffff"/><a:srgbClr val="44546a"><a:lumMod val="75000"/></a:srgbClr><a:srgbClr val="000000"/><a:schemeClr val="phClr"/><w14:srgbClr w14:val="4472c4"/><a:latin typeface="Georgia &amp; co"/><a:latin typeface="Arial"/><a:ea typeface="+mj-ea"/><a:schemeClr/></a:x>"#);
    }
}
