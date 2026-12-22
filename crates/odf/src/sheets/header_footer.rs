//! Headers and footers of printed sheets that differ on the first page and on even pages.
//! ODF keeps them as `header-left` and `header-first`, each switched on by itself; Excel has one
//! switch for the header and the footer together.
use super::escaped;
use ooxml::xml::Node;

/// The six texts of an Excel `headerFooter`: usual, even and first, header and footer.
/// `None` is the same as the usual one.
pub struct Texts {
    pub usual: [String; 2],
    pub even: Option<[String; 2]>,
    pub first: Option<[String; 2]>,
}
impl Texts {
    pub fn read(hf: Option<&Node>) -> Texts {
        let text = |k: &str| hf.and_then(|h| h.child(k)).map(|x| x.text.clone()).unwrap_or_default();
        let on = |k: &str| matches!(hf.and_then(|h| h.attr(k)), Some("1" | "true"));
        Texts {
            usual: [text("oddHeader"), text("oddFooter")],
            even: on("differentOddEven").then(|| [text("evenHeader"), text("evenFooter")]),
            first: on("differentFirst").then(|| [text("firstHeader"), text("firstFooter")]),
        }
    }
    /// Whether some page has a header (`k` 0) or a footer (1).
    pub fn any(&self, k: usize) -> bool {
        !self.usual[k].is_empty() || [&self.even, &self.first].iter().any(|p| p.as_ref().is_some_and(|p| !p[k].is_empty()))
    }
    /// The content of the master page.
    pub fn odf(&self, regions: &dyn Fn(&str) -> String) -> String {
        let mut o = String::new();
        for (k, name) in ["header", "footer"].iter().enumerate() {
            let on = self.any(k);
            for (suffix, t) in [("", Some(&self.usual)), ("-left", self.even.as_ref()), ("-first", self.first.as_ref())] {
                match t {
                    // An empty one has to be there, or the usual one would be used instead.
                    Some(t) if on => o += &format!("<style:{name}{suffix}>{}</style:{name}{suffix}>", regions(&t[k])),
                    _ => o += &format!("<style:{name}{suffix} style:display=\"false\"/>"),
                }
            }
        }
        o
    }
}

/// `headerFooter` of a master page. `text` reads a header with Excel's codes.
pub fn xlsx(master: &Node, text: &dyn Fn(&Node) -> String, logos: &[Option<super::logos::Logo>]) -> String {
    let get = |k: &str| {
        let logo = logos.get(usize::from(k.starts_with("footer"))).and_then(|x| x.as_ref());
        master.child(k).filter(|c| c.attr("display") != Some("false")).map(text).map(|t| logo.map_or_else(|| t.clone(), |x| super::logos::with_logo(&t, x.zone)))
    };
    let (header, footer) = (get("header"), get("footer"));
    // Without the usual one the others do not come out either.
    let own = |suffix: &str| {
        let (a, b) = (get(&format!("header{suffix}")).filter(|_| header.is_some()), get(&format!("footer{suffix}")).filter(|_| footer.is_some()));
        let same = |x: &Option<String>, usual: &Option<String>| x.is_none() || x == usual;
        if same(&a, &header) && same(&b, &footer) {
            return None;
        }
        Some((a.or_else(|| header.clone()).unwrap_or_default(), b.or_else(|| footer.clone()).unwrap_or_default()))
    };
    let (even, first) = (own("-left"), own("-first"));
    let usual = (header.clone().unwrap_or_default(), footer.clone().unwrap_or_default());
    if usual.0.is_empty() && usual.1.is_empty() && even.is_none() && first.is_none() {
        return String::new();
    }
    let mut o = String::from("<headerFooter");
    for (on, k) in [(even.is_some(), "differentOddEven"), (first.is_some(), "differentFirst")] {
        if on {
            o += &format!(" {k}=\"1\"");
        }
    }
    o.push('>');
    for (n, p) in [("odd", Some(&usual)), ("even", even.as_ref()), ("first", first.as_ref())] {
        let Some(p) = p else { continue };
        for (k, t) in [("Header", &p.0), ("Footer", &p.1)] {
            if !t.is_empty() {
                o += &format!("<{n}{k}>{}</{n}{k}>", escaped(t));
            }
        }
    }
    o + "</headerFooter>"
}
