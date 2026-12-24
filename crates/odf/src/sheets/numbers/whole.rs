//! A data style of an ODS that a code of Excel does not say whole (its language, the names of its
//! quarters, numbers in letters or in other digits…), kept next to the code as it was.
use ooxml::light_sort::LightSort as _;
use super::{code, style};
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::fmt::Write;

/// Longest one that is kept.
const MAX: usize = 4000;
const STYLES: [&str; 7] = ["number-style", "currency-style", "percentage-style", "date-style", "time-style", "boolean-style", "text-style"];
const PIECES: [&str; 20] = [
    "number", "scientific-number", "fraction", "currency-symbol", "text", "embedded-text", "fill-character", "day", "month", "year", "era", "day-of-week", "week-of-year", "quarter", "hours", "minutes",
    "seconds", "am-pm", "boolean", "text-content",
];

/// `n` with only what is known of it, as the style `name`, that links `nameP0`, `nameP1`…
fn write(n: &Node, name: Option<&str>, links: &str, depth: usize, o: &mut String) {
    let prefix = if matches!(&*n.name, "text-properties" | "map") { "style" } else { "number" };
    let _ = write!(o, "<{prefix}:{}", n.name);
    if let Some(x) = name {
        let _ = write!(o, " style:name=\"{}\"", escape(x));
    }
    let known = |a: &str| a.starts_with("number:") || a.starts_with("loext:") || matches!(a, "fo:color" | "style:condition" | "style:volatile");
    let mut all = crate::sound::attributes(n.attributes().filter(|a| known(a.0)));
    all.light_sort();
    for (a, v) in all {
        let _ = write!(o, " {a}=\"{}\"", escape(v));
    }
    if n.is("map") {
        o.push_str(links);
    }
    o.push('>');
    if depth > 0 {
        let mut k = 0;
        for h in n.children.iter().filter(|h| PIECES.contains(&&*h.name) || name.is_some() && matches!(&*h.name, "text-properties" | "map")).take(100) {
            let link = if h.is("map") { format!(" style:apply-style-name=\"{}P{k}\"", escape(name.unwrap_or(""))) } else { String::new() };
            k += usize::from(h.is("map"));
            write(h, None, &link, depth - 1, o);
        }
    }
    let _ = write!(o, "{}</{prefix}:{}>", escape(&n.text), n.name);
}
/// The styles in `all`, the main one the last, for the style `name`.
fn together(all: &[&Node], name: &str) -> Option<String> {
    let (main, rest) = all.split_last()?;
    if rest.len() != main.all_items("map").count() || all.iter().any(|n| !STYLES.contains(&&*n.name)) || rest.iter().any(|n| n.child("map").is_some()) {
        return None;
    }
    let mut o = String::new();
    for (k, n) in rest.iter().enumerate() {
        write(n, Some(&format!("{name}P{k}")), "", 2, &mut o);
    }
    write(main, Some(name), "", 2, &mut o);
    Some(o)
}
fn read(xml: &str) -> Option<Node> {
    Node::read(format!("<r>{xml}</r>").as_bytes()).ok()
}

/// What has to be kept of a data style, if its code would not give it back.
pub fn kept(name: &str, styles: &HashMap<String, Node>) -> Option<String> {
    let n = styles.get(name)?;
    let mut all: Vec<&Node> = n.all_items("map").take(4).map(|m| styles.get(m.attr("apply-style-name")?)).collect::<Option<_>>()?;
    all.push(n);
    let own = together(&all, "N").filter(|x| x.len() <= MAX)?;
    let same = match code(name, styles).and_then(|c| style("N", &c)) {
        Some(x) => together(&read(&x)?.children.iter().collect::<Vec<_>>(), "N").as_ref() == Some(&own),
        // The general one, but for its language or a number seen as true or false.
        None => all.iter().all(|n| n.attr("language").is_none() && !n.is("boolean-style")),
    };
    (!same).then_some(own)
}
/// The data style `name` from what was kept.
pub fn back(name: &str, kept: &str) -> Option<String> {
    let n = read(Some(kept).filter(|k| k.len() <= MAX)?)?;
    together(&n.children.iter().collect::<Vec<_>>(), name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles(xml: &str) -> HashMap<String, Node> {
        read(xml).unwrap().children.into_iter().map(|h| (h.attr("name").unwrap().to_string(), h)).collect()
    }
    const DATE: &str = "<number:date-style style:name=\"N1\" number:language=\"nl\" number:country=\"NL\"><number:quarter number:style=\"long\"/><number:text> &amp; \"x\" </number:text><number:year/></number:date-style>";

    #[test]
    fn only_what_a_code_does_not_say() {
        for (x, whole) in [
            (DATE, true),
            ("<number:number-style style:name=\"N1\"><number:number number:decimal-places=\"2\" number:min-decimal-places=\"2\" number:min-integer-digits=\"1\"/></number:number-style>", false),
            ("<number:number-style style:name=\"N1\" number:language=\"en\" number:country=\"US\"><number:number number:decimal-places=\"2\" number:min-decimal-places=\"2\" number:min-integer-digits=\"1\"/></number:number-style>", true),
            ("<number:number-style style:name=\"N1\"><number:number number:min-integer-digits=\"1\"/></number:number-style>", false),
            ("<number:number-style style:name=\"N1\" number:language=\"en\" number:country=\"US\"><number:number number:min-integer-digits=\"1\"/></number:number-style>", true),
            ("<number:boolean-style style:name=\"N1\"><number:boolean/></number:boolean-style>", true),
        ] {
            let k = kept("N1", &styles(x));
            assert_eq!(k.is_some(), whole, "{x}: {k:?}");
            if let Some(k) = k {
                let y = back("N1", &k).unwrap();
                assert_eq!(kept("N1", &styles(&y)), Some(k), "{y}");
            }
        }
        // As it was, letter by letter.
        assert_eq!(back("N1", &kept("N1", &styles(DATE)).unwrap()).unwrap().replace("></number:quarter>", "/>").replace("></number:year>", "/>").replace(" number:country=\"NL\" number:language=\"nl\"", " number:language=\"nl\" number:country=\"NL\""), DATE.replace('"', "\"").replace(" \"x\" ", " &quot;x&quot; "));
    }
    /// The parts of a style have the name of the new one.
    #[test]
    fn with_conditions() {
        let x = "<number:number-style style:name=\"N5P0\" number:language=\"en\"><number:number number:min-integer-digits=\"2\"/></number:number-style><number:number-style style:name=\"N5\" number:language=\"en\"><number:text>-</number:text><style:map style:condition=\"value()&gt;=0\" style:apply-style-name=\"N5P0\"/></number:number-style>";
        let y = back("M", &kept("N5", &styles(x)).unwrap()).unwrap();
        assert!(y.contains("style:name=\"MP0\"") && y.contains("style:apply-style-name=\"MP0\"") && y.contains("style:condition=\"value()&gt;=0\"") && !y.contains("N5"), "{y}");
    }
    #[test]
    fn nothing_else_goes_through() {
        for x in ["", "<", "<number:number-style><style:map/></number:number-style>", "<office:text/>", "<number:number-style style:name=\"a\"><number:number-style/></number:number-style><b/>"] {
            assert_eq!(back("N", x), None, "{x}");
        }
        let y = back("N", "<number:date-style onclick=\"a\" number:language=\"x&quot; y=&quot;\"><office:event/><number:day xlink:href=\"b\"><number:day><number:day/></number:day></number:day></number:date-style>").unwrap();
        assert!(!y.contains("onclick") && !y.contains("office") && !y.contains("href") && !y.contains(" y=\"") && y.matches("<number:day").count() == 2, "{y}");
        assert_eq!(back("N", &DATE.repeat(100)), None);
        // Nor names that no attribute can have.
        let y = back("N", "<number:date-style number:-a=\"1\" number:a:b=\"2\" number:language=\"nl\"><number:day/></number:date-style>").unwrap();
        assert!(y.contains("number:language=\"nl\"") && !y.contains("number:-a") && !y.contains("a:b"), "{y}");
    }
}
