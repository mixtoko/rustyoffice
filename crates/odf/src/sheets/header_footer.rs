//! Headers and footers of printed sheets that differ on the first page and on even pages.
//! ODF keeps them as `header-left` and `header-first`, each switched on by itself; Excel has one
//! switch for the header and the footer together.
use super::{escaped, points, xml_escape};
use ooxml::xml::Node;
use std::fmt::Write;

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
    /// That there are others for some pages, while none of them has anything in it.
    pub fn different(&self) -> &'static str {
        match (self.any(0) || self.any(1), &self.even, &self.first) {
            (true, ..) | (_, None, None) => "",
            (_, Some(_), None) => " ro:different=\"even\"",
            (_, None, Some(_)) => " ro:different=\"first\"",
            _ => " ro:different=\"even first\"",
        }
    }
    /// The content of the master page.
    pub fn odf(&self, regions: &mut dyn FnMut(&str) -> String) -> String {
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

/// From the edge of the paper to a header or a footer, in points, if nothing is said: that of Excel.
pub const USUAL_EDGE: f64 = 21.6;
/// The `headerFooter` of a sheet without any, from what [`Texts::different`] wrote.
pub fn only_different(page: &Node) -> String {
    let said = page.attr("different").unwrap_or("");
    let on: String = [("even", "differentOddEven"), ("first", "differentFirst")].iter().filter(|k| said.split(' ').any(|x| x == k.0)).map(|k| format!(" {}=\"1\"", k.1)).collect();
    if on.is_empty() { on } else { format!("<headerFooter{on}/>") }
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

/// How a piece of a header looks, where it is not the usual way.
#[derive(Default, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Look {
    font: Option<String>,
    size: Option<u32>,
    bold: bool,
    italic: bool,
    strike: bool,
    /// 1 simple, 2 double.
    underline: u8,
    /// 1 superscript, 2 subscript.
    position: u8,
    color: Option<u32>,
    /// The code of one of the theme, as Excel writes it.
    theme: Option<String>,
    outline: bool,
    shadow: bool,
}
/// Excel does not take longer headers than 255 letters: no file needs more than these.
const MAX_LOOKS: usize = 2000;
/// The looks found in all the headers, each one a style with its number.
#[derive(Default)]
pub struct Looks {
    list: Vec<Look>,
    places: std::collections::HashMap<Look, usize>,
}
impl Looks {
    /// The number of a look; `None` for the usual one or if there are too many.
    fn place(&mut self, l: &Look) -> Option<usize> {
        if *l == Look::default() {
            return None;
        }
        if let Some(i) = self.places.get(l) {
            return Some(*i);
        }
        if self.list.len() == MAX_LOOKS {
            return None;
        }
        self.list.push(l.clone());
        self.places.insert(l.clone(), self.list.len());
        Some(self.list.len())
    }
}

impl Look {
    /// `get`: the properties of its style in ODF.
    pub fn read<'a>(get: &dyn Fn(&str) -> Option<&'a str>, font: Option<String>) -> Look {
        let is = |k: &str, v: &str| get(k) == Some(v);
        Look {
            font: font.map(|f| f.replace(['"', ',', '&'], " ").trim().chars().take(100).collect::<String>()).filter(|f| !f.is_empty()),
            size: get("font-size").and_then(points).map(|t| t.round() as u32).filter(|t| (1..=409).contains(t)),
            bold: get("font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600)),
            italic: is("font-style", "italic") || is("font-style", "oblique"),
            strike: get("text-line-through-style").is_some_and(|s| s != "none"),
            underline: get("text-underline-style").is_some_and(|s| s != "none") as u8 * (1 + is("text-underline-type", "double") as u8),
            position: match get("text-position") {
                Some(p) if p.starts_with("super") => 1,
                Some(p) if p.starts_with("sub") => 2,
                _ => 0,
            },
            color: get("color").and_then(super::color_hex).and_then(|c| u32::from_str_radix(&c, 16).ok()).filter(|c| *c != 0),
            theme: get("ro:color").filter(|t| of_theme(t)).map(String::from),
            outline: is("text-outline", "true"),
            shadow: get("text-shadow").is_some_and(|s| s != "none"),
        }
    }
    fn odf(&self) -> String {
        let mut o = String::new();
        if let Some(f) = &self.font {
            let _ = write!(o, " fo:font-family=\"{}\"", escaped(&format!("'{f}'")));
        }
        if let Some(t) = self.size {
            let _ = write!(o, " fo:font-size=\"{t}pt\"");
        }
        for (on, k) in [
            (self.bold, " fo:font-weight=\"bold\""),
            (self.italic, " fo:font-style=\"italic\""),
            (self.strike, " style:text-line-through-style=\"solid\" style:text-line-through-type=\"single\""),
            (self.underline > 0, " style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\""),
            (self.underline > 1, " style:text-underline-type=\"double\""),
            (self.position == 1, " style:text-position=\"super 58%\""),
            (self.position == 2, " style:text-position=\"sub 58%\""),
            (self.outline, " style:text-outline=\"true\""),
            (self.shadow, " fo:text-shadow=\"1pt 1pt\""),
        ] {
            o.push_str(if on { k } else { "" });
        }
        if let Some(c) = self.color {
            let _ = write!(o, " fo:color=\"#{c:06x}\"");
        }
        if let Some(t) = &self.theme {
            let _ = write!(o, " ro:color=\"{t}\"");
        }
        o
    }
    /// Excel's codes to go from this look to another.
    fn codes(&self, to: &Look, o: &mut String) {
        let style = |l: &Look| (l.bold, l.italic);
        if self.font != to.font {
            let kind = match style(to) {
                (false, false) => "Regular",
                (true, false) => "Bold",
                (false, true) => "Italic",
                _ => "Bold Italic",
            };
            let _ = write!(o, "&\"{},{kind}\"", to.font.as_deref().unwrap_or("-"));
        } else {
            o.push_str(if self.bold != to.bold { "&B" } else { "" });
            o.push_str(if self.italic != to.italic { "&I" } else { "" });
        }
        // Each code turns its own on and off.
        for (a, b, one, two) in [(self.underline, to.underline, "&U", "&E"), (self.position, to.position, "&X", "&Y"), (self.strike as u8, to.strike as u8, "&S", ""), (self.outline as u8, to.outline as u8, "&O", ""), (self.shadow as u8, to.shadow as u8, "&H", "")] {
            if a != b {
                for k in [a, b] {
                    o.push_str(["", one, two][k.min(2) as usize]);
                }
            }
        }
        if self.size != to.size {
            let _ = write!(o, "&{}", to.size.unwrap_or(10));
        }
        // After the size, a figure of the text would be taken as part of it.
        if self.color != to.color || self.theme != to.theme || self.size != to.size {
            let _ = match &to.theme {
                Some(t) => write!(o, "&K{t}"),
                None => write!(o, "&K{:06X}", to.color.unwrap_or(0)),
            };
        }
    }
}
/// The styles of the looks that `regions` found.
pub fn styles(looks: &Looks) -> String {
    looks.list.iter().enumerate().map(|(i, l)| format!("<style:style style:name=\"HF{}\" style:family=\"text\"><style:text-properties{}/></style:style>", i + 1, l.odf())).collect()
}

/// `04+040`: the number of a colour of the theme and how much lighter or darker, in hundredths.
fn of_theme(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 6 && matches!(b[2], b'+' | b'-') && b[..2].iter().chain(&b[3..]).all(u8::is_ascii_digit) && b[0] == b'0'
}
/// Excel header or footer (`&L…&C…&R…`) to ODF regions. Its looks go to `looks`.
pub fn regions(s: &str, theme: &ooxml::theme::Theme, looks: &mut Looks) -> String {
    /// A region: its paragraphs, the last one open, and the look of what is open in it.
    #[derive(Default)]
    struct Region {
        text: String,
        open: Look,
        used: bool,
    }
    impl Region {
        fn close(&mut self) {
            if self.open != Look::default() {
                self.text.push_str("</text:span>");
                self.open = Look::default();
            }
        }
        fn put(&mut self, x: &str, look: &Look, looks: &mut Looks) {
            if self.open != *look {
                self.close();
                if let Some(i) = looks.place(look) {
                    let _ = write!(self.text, "<text:span text:style-name=\"HF{i}\">");
                    self.open = look.clone();
                }
            }
            self.used = true;
            self.text.push_str(x);
        }
    }
    let mut all: [Region; 3] = Default::default();
    let mut r = 1;
    let mut look = Look::default();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\n' {
            all[r].close();
            all[r].text.push_str("</text:p><text:p>");
            continue;
        }
        let Some(k) = (if c == '&' { it.next() } else { None }) else {
            let (mut x, mut b) = (String::new(), [0u8; 4]);
            xml_escape(&mut x, c.encode_utf8(&mut b));
            all[r].put(&x, &look, looks);
            continue;
        };
        let field = match k {
            'L' | 'C' | 'R' => {
                (r, look) = (match k { 'L' => 0, 'C' => 1, _ => 2 }, Look::default());
                continue;
            }
            'P' => "<text:page-number>1</text:page-number>",
            'N' => "<text:page-count>1</text:page-count>",
            'A' => "<text:sheet-name>???</text:sheet-name>",
            'D' => "<text:date>00/00/0000</text:date>",
            'T' => "<text:time>00:00:00</text:time>",
            'F' => "<text:file-name text:display=\"name-and-extension\">???</text:file-name>",
            'Z' => {
                // The folder; with the name behind, the whole path.
                let mut after = it.clone();
                if after.next() == Some('&') && after.next() == Some('F') {
                    it = after;
                    "<text:file-name text:display=\"full\">???</text:file-name>"
                } else {
                    "<text:file-name text:display=\"path\">???</text:file-name>"
                }
            }
            '&' => "&amp;",
            '"' => {
                let t: String = it.by_ref().take_while(|c| *c != '"').collect();
                let (name, style) = t.split_once(',').unwrap_or((&t, ""));
                look.font = (!matches!(name, "" | "-")).then(|| name.chars().take(100).collect());
                let style = style.to_lowercase();
                look.bold = ["bold", "negrita"].iter().any(|x| style.contains(x));
                look.italic = ["italic", "oblique", "cursiva"].iter().any(|x| style.contains(x));
                continue;
            }
            '0'..='9' => {
                let mut n = k as u32 - '0' as u32;
                while let Some(d) = it.next_if(char::is_ascii_digit) {
                    n = n.saturating_mul(10).saturating_add(d as u32 - '0' as u32);
                }
                look.size = Some(n).filter(|n| (1..=409).contains(n));
                continue;
            }
            'K' => {
                let t: String = it.by_ref().take(6).collect();
                look.color = u32::from_str_radix(&t, 16).ok().filter(|c| *c != 0);
                look.theme = None;
                if of_theme(&t) {
                    look.color = theme.by_index(t[..2].parse().unwrap_or(0), t[2..].parse::<f64>().unwrap_or(0.) / 100.).map(|c| c & 0xFF_FFFF).filter(|c| *c != 0);
                    look.theme = Some(t);
                }
                continue;
            }
            _ => {
                let turn = |v: &mut u8, k: u8| *v = if *v == k { 0 } else { k };
                match k {
                    'B' => look.bold = !look.bold,
                    'I' => look.italic = !look.italic,
                    'O' => look.outline = !look.outline,
                    'H' => look.shadow = !look.shadow,
                    'S' => look.strike = !look.strike,
                    'U' => turn(&mut look.underline, 1),
                    'E' => turn(&mut look.underline, 2),
                    'X' => turn(&mut look.position, 1),
                    'Y' => turn(&mut look.position, 2),
                    _ => {}
                }
                continue;
            }
        };
        all[r].put(field, &look, looks);
    }
    all.iter_mut().for_each(Region::close);
    let sides = all[0].used || all[2].used;
    ["left", "center", "right"].iter().zip(&all).filter(|x| sides || *x.0 == "center").map(|(n, r)| format!("<style:region-{n}><text:p>{}</text:p></style:region-{n}>", r.text)).collect()
}

/// A `style:header` or `style:footer` in Excel's codes. `look`: how a text style looks.
pub fn text(c: &Node, look: &dyn Fn(&str) -> Option<Look>) -> String {
    let region = |n: &Node| {
        let (mut o, mut now) = (String::new(), Look::default());
        for (i, p) in n.all_items("p").enumerate() {
            if i > 0 {
                o.push('\n');
            }
            fields(p, &Look::default(), look, &mut now, &mut o);
        }
        o
    };
    let sides = [("&L", c.child("region-left")), ("&C", c.child("region-center")), ("&R", c.child("region-right"))];
    if sides.iter().all(|s| s.1.is_none()) {
        let t = region(c);
        return if t.is_empty() { t } else { format!("&C{t}") };
    }
    sides.iter().filter_map(|(k, r)| r.map(region).filter(|t| !t.is_empty()).map(|t| format!("{k}{t}"))).collect()
}
/// `now`: the look that the codes written so far leave.
fn fields(n: &Node, own: &Look, look: &dyn Fn(&str) -> Option<Look>, now: &mut Look, o: &mut String) {
    for h in &n.children {
        let t: std::borrow::Cow<str> = match &*h.name {
            "#" if h.text.is_empty() => continue,
            "#" => h.text.replace('&', "&&").into(),
            "sheet-name" => "&A".into(),
            "page-number" => "&P".into(),
            "page-count" => "&N".into(),
            "date" => "&D".into(),
            "time" => "&T".into(),
            "file-name" if h.attr("display") == Some("full") => "&Z&F".into(),
            "file-name" if h.attr("display") == Some("path") => "&Z".into(),
            "title" | "file-name" => "&F".into(),
            "s" => " ".repeat(h.num::<usize>("c").unwrap_or(1).min(100)).into(),
            "tab" => " ".into(),
            "line-break" => "\n".into(),
            "span" => {
                let l = h.attr("style-name").and_then(look);
                fields(h, l.as_ref().unwrap_or(own), look, now, o);
                continue;
            }
            _ => {
                fields(h, own, look, now, o);
                continue;
            }
        };
        now.codes(own, o);
        *now = own.clone();
        o.push_str(&t);
    }
}
