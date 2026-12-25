//! What a copied page says of its letters, and which of it somebody chose. A web page says the look of all it
//! has, and that is of the page: its grey is not read over a dark slide. What a word processor or a
//! spreadsheet says of its letters is what somebody gave them.
use super::{HtmlBlock, HtmlRun};
use std::collections::HashMap;

/// Who wrote a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Origin {
    Office,
    Web,
}
/// The start of a page, where it says who wrote it.
const HEAD: usize = 4096;
/// What the cells and texts of ours say of the letters they do not mention: the size, `;` and the font.
const USUAL_FONT: &str = "<meta name=\"rusty-font\" content=\"";

pub(super) struct Page {
    pub origin: Origin,
    usual: Option<(f32, String)>,
}
/// Whether an office program wrote it.
pub fn from_office(html: &str) -> bool {
    Page::of(html).origin == Origin::Office
}
impl Page {
    pub fn of(html: &str) -> Page {
        let mut n = html.len().min(HEAD);
        while !html.is_char_boundary(n) {
            n -= 1;
        }
        let head = html[..n].split("<!--StartFragment-->").next().unwrap_or("");
        let low = head.to_ascii_lowercase();
        let who = low.split("<meta").skip(1).filter_map(|m| m.split('>').next()).find(|m| m.contains("generator")).unwrap_or("");
        let office = ["rustyoffice", "libreoffice", "openoffice", "microsoft word", "microsoft excel", "microsoft powerpoint", "wps office"].iter().any(|w| who.contains(w));
        let usual = head.split_once(USUAL_FONT).and_then(|x| x.1.split('"').next()).and_then(|s| {
            let (size, name) = s.split_once(';')?;
            Some((size.parse().ok()?, super::unescape(name)))
        });
        Page { origin: if office { Origin::Office } else { Origin::Web }, usual }
    }
    /// Leaves only what somebody chose.
    pub fn sift(&self, v: &mut [HtmlBlock]) {
        let pages = (self.origin == Origin::Web).then(|| (most(v, |r| r.color.filter(|_| r.link.is_none())), most(v, |r| r.highlight)));
        for b in v {
            match b {
                HtmlBlock::Paragraph { chunks, align, .. } => {
                    if pages.is_some() {
                        *align = None;
                    }
                    chunks.iter_mut().for_each(|r| self.sift_run(r, pages, false));
                    chunks.dedup_by(|b, a| {
                        let same = a.alike(b);
                        if same {
                            a.text.push_str(&b.text);
                        }
                        same
                    });
                }
                HtmlBlock::Table(t, _) => t.iter_mut().flatten().flat_map(|c| &mut c.chunks).for_each(|r| self.sift_run(r, pages, true)),
            }
        }
    }
    fn sift_run(&self, r: &mut HtmlRun, pages: Option<(Option<u32>, Option<u32>)>, cell: bool) {
        if let Some((size, font)) = &self.usual {
            r.size = r.size.filter(|s| (s - size).abs() > 0.05);
            r.font = r.font.take().filter(|f| f != font);
        }
        if pages.is_some() {
            (r.font, r.size) = (None, None);
        }
        r.highlight = r.highlight.filter(|c| *c != 0xFF_FFFF && pages.is_none_or(|p| vivid(*c) && p.1 != Some(*c)));
        // Those of a cell go with its background.
        if cell {
            return;
        }
        // Black is that of any page, and white on nothing is not seen.
        let seen = |c: u32| c != 0 && (r.highlight.is_some() || !pale(c));
        r.color = r.color.filter(|c| r.link.is_none() && seen(*c) && pages.is_none_or(|p| vivid(*c) && p.0 != Some(*c)));
    }
}
/// The colour that most of the letters have.
fn most(v: &[HtmlBlock], of: impl Fn(&HtmlRun) -> Option<u32>) -> Option<u32> {
    let (mut all, mut n) = (0, HashMap::new());
    for b in v {
        let HtmlBlock::Paragraph { chunks, .. } = b else { continue };
        for r in chunks {
            all += r.text.len();
            if let Some(c) = of(r) {
                *n.entry(c).or_insert(0) += r.text.len();
            }
        }
    }
    n.into_iter().find(|x| x.1 * 2 > all).map(|x| x.0)
}
fn parts(c: u32) -> [u32; 3] {
    [c >> 16 & 255, c >> 8 & 255, c & 255]
}
/// Not a grey, nor nearly one.
fn vivid(c: u32) -> bool {
    let p = parts(c);
    p.iter().max().zip(p.iter().min()).is_some_and(|(a, b)| a - b >= 80)
}
/// On paper it is not seen without its background.
pub(super) fn pale(c: u32) -> bool {
    parts(c).iter().all(|k| *k > 200)
}
/// The font that a `font-family` or a `face` begins with, if it is one.
pub(super) fn family(s: &str) -> Option<String> {
    let n = s.split(',').next()?.trim().trim_matches(['\'', '"']).trim();
    let general = ["inherit", "initial", "unset", "serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui"];
    (!n.is_empty() && n.len() < 100 && !n.starts_with(['-', '+']) && !general.contains(&n.to_ascii_lowercase().as_str())).then(|| n.to_string())
}
/// A size of CSS, without spaces and in lower case, in points.
pub(super) fn points(s: &str) -> Option<f32> {
    let n = |u: &str| s.strip_suffix(u).and_then(|n| n.parse::<f32>().ok());
    n("pt").or_else(|| n("px").map(|x| x * 0.75)).map(|s| (s * 10.).round() / 10.).filter(|s| (1. ..=409.).contains(s))
}

#[cfg(test)]
mod tests {
    use super::super::read;
    use super::*;

    fn runs(html: &str) -> Vec<HtmlRun> {
        read(html).into_iter().flat_map(|b| if let HtmlBlock::Paragraph { chunks, .. } = b { chunks } else { vec![] }).collect()
    }
    #[test]
    fn a_page_gives_only_the_colours_somebody_chose() {
        let page = "<p><span style=\"color: rgb(51, 51, 51); font-family: Inter, sans-serif; font-size: 16px; background-color: rgb(255, 255, 255)\">All the text is grey, and </span><span style='color:#c00000;font-size:30px'>this</span> <span style='color:#777'>less</span> <mark>that</mark> <a href='https://a.example' style='color:blue'>link</a></p>";
        let v = runs(page);
        assert!(v.iter().all(|r| r.font.is_none() && r.size.is_none()));
        let with = |f: &dyn Fn(&HtmlRun) -> bool| v.iter().filter(|r| f(r)).map(|r| r.text.trim()).collect::<Vec<_>>();
        assert_eq!(with(&|r| r.color.is_some()), ["this"]);
        assert_eq!(with(&|r| r.highlight == Some(0xFFFF00)), ["that"]);
        // Blue all over is the look of the page.
        assert!(runs("<p><span style='color:#0000c0'>All of it</span></p>")[0].color.is_none());
    }
    #[test]
    fn what_an_office_program_says_is_kept() {
        let head = "<html><head><meta name=\"generator\" content=\"LibreOffice 25.8\"></head><body><!--StartFragment-->";
        let v = runs(&format!("{head}<p align=center><font color=\"#0000c0\"><font face=\"DejaVu Sans, sans-serif\"><font size=5 style=\"font-size: 18pt\">All</font></font></font><font color=\"#000000\"> a </font><font color=\"#ffffff\">b</font><span style=\"color:#ffffff;background:#000080\"> c</span></p><!--EndFragment-->"));
        assert_eq!((v[0].color, v[0].font.as_deref(), v[0].size), (Some(0xC0), Some("DejaVu Sans"), Some(18.)));
        assert!(v[1].text == " a b" && v[1].color.is_none(), "{v:?}");
        assert_eq!((v[2].color, v[2].highlight), (Some(0xFF_FFFF), Some(0x80)));
        let HtmlBlock::Paragraph { align, .. } = &read(&format!("{head}<p align=center>a</p>"))[0] else { panic!() };
        assert_eq!(*align, Some(crate::Align::Center));
        // The usual font of a sheet is not a choice.
        let v = runs(&format!("<meta name=\"generator\" content=\"RustyOffice\">{USUAL_FONT}11;Calibri\"><!--StartFragment--><font face=\"Calibri\" style=\"font-size:11pt\">a</font><font face=\"Arial\" style=\"font-size:11pt\">b</font><!--EndFragment-->"));
        assert_eq!(v.iter().map(|r| (r.font.as_deref(), r.size)).collect::<Vec<_>>(), [(None, None), (Some("Arial"), None)]);
    }
}
