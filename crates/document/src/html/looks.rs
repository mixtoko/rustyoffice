//! What a copied page says of its letters, and which of it somebody chose. A web page says the look of all it
//! has, and that is of the page: its grey is not read over a dark slide. What a word processor or a
//! spreadsheet says of its letters is what somebody gave them.
use super::{HtmlBlock, HtmlRun};
use ooxml::css::{self, Css};
use std::collections::HashMap;

/// The start of a page, where it says who wrote it.
const HEAD: usize = 4096;
/// What the cells and texts of ours say of the letters they do not mention: the size, `;` and the font.
const USUAL_FONT: &str = "<meta name=\"rusty-font\" content=\"";

#[derive(Default)]
pub(super) struct Page {
    /// An office program wrote it: what it says of its letters is what somebody gave them.
    office: bool,
    /// Its look stays, all of it.
    keep: bool,
    usual: Option<(f32, String)>,
    /// What its rules say of all the cells.
    cells: (Option<f32>, Option<String>),
}
pub use css::from_office;
impl Page {
    pub fn of(html: &str, keep: bool) -> Page {
        let head = html[..html.floor_char_boundary(HEAD)].split("<!--StartFragment-->").next().unwrap_or("");
        let usual = head.split_once(USUAL_FONT).and_then(|x| x.1.split('"').next()).and_then(|s| {
            let (size, name) = s.split_once(';')?;
            Some((size.parse().ok()?, super::unescape(name)))
        });
        Page { office: from_office(html), keep, usual, cells: Default::default() }
    }
    pub fn with_rules(self, rules: &Css) -> Page {
        let s = rules.said("td", "", "");
        Page { cells: (s.get("font-size").and_then(css::points), s.get("font-family").and_then(css::family)), ..self }
    }
    /// Leaves only what somebody chose.
    pub fn sift(&self, v: &mut [HtmlBlock]) {
        let pages = (!self.office && !self.keep).then(|| (most(v, |r| r.color.filter(|_| r.link.is_none())), most(v, |r| r.highlight)));
        for b in v {
            match b {
                HtmlBlock::Paragraph { chunks, align, fill, lines, .. } => {
                    if pages.is_some() {
                        (*align, *fill, *lines) = (None, None, None);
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
        if cell && !self.keep {
            r.size = r.size.filter(|s| self.cells.0 != Some(*s));
            r.font = r.font.take().filter(|f| self.cells.1.as_ref() != Some(f));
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
#[cfg(test)]
mod tests {
    use super::super::read;
    use super::*;

    fn runs(html: &str) -> Vec<HtmlRun> {
        read(html).into_iter().flat_map(|b| if let HtmlBlock::Paragraph { chunks, .. } = b { chunks } else { vec![] }).collect()
    }
    #[test]
    fn cells_of_excel_are_a_table() {
        // What was copied starts and ends inside the table, and the classes are in the head.
        let page = "<html xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><head><meta name=Generator content=\"Microsoft Excel 15\"><style>\n<!--table\n\t{mso-displayed-decimal-separator:\"\\,\";}\ntd\n\t{color:black;\n\ttext-align:general;}\n.xl65\n\t{font-weight:700;\n\tbackground:#D9E1F2;\n\ttext-align:center;}\n.xl66\n\t{mso-number-format:\"\\#\\,\\#\\#0\\.00\";\n\ttext-align:general;}\n-->\n</style></head><body><table border=0 width=192>\n<!--StartFragment-->\n <col width=64 span=2>\n <tr height=20>\n  <td class=xl65>Mes</td>\n  <td class=xl65>Ventas</td>\n </tr>\n <tr height=20>\n  <td>Enero</td>\n  <td class=xl66 align=right>1.200,50</td>\n </tr>\n<!--EndFragment-->\n</table></body></html>";
        let v = read(page);
        let [HtmlBlock::Table(t, _)] = &v[..] else { panic!("{v:?}") };
        let text = |c: &crate::html::HtmlCell| c.chunks.iter().map(|r| r.text.as_str()).collect::<String>();
        assert_eq!(t.iter().map(|f| f.iter().map(text).collect::<Vec<_>>().join("|")).collect::<Vec<_>>(), ["Mes|Ventas", "Enero|1.200,50"]);
        assert!(t[0][1].chunks[0].bold && t[0][1].fill == Some(0xD9E1F2) && t[0][1].align == Some(crate::Align::Center));
        assert!(!t[1][1].chunks[0].bold && t[1][1].fill.is_none() && t[1][1].align == Some(crate::Align::Right));
        // One cut in the middle of a cell keeps what there is.
        let v = read("<table><tr><td>a</td><td>b");
        assert!(matches!(&v[..], [HtmlBlock::Table(t, _)] if t[0].len() == 2 && text(&t[0][1]) == "b"), "{v:?}");
        // After a table that ended, what was copied is not in it.
        assert!(matches!(&read("<table><tr><td>a</td></tr></table><!--StartFragment--><p>b</p><!--EndFragment-->")[..], [HtmlBlock::Paragraph { .. }]));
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
    #[test]
    fn what_the_rules_of_a_page_say() {
        use super::super::{read_as, HtmlCell};
        // Excel, saying what it is and not its name; the size and the font of all of it are not a choice.
        let page = "<html><head><meta name=ProgId content=Excel.Sheet><style><!--table {mso-x:\"\\,\";} td{font-size:11.0pt;font-family:Calibri;color:windowtext} .xl65 {font-weight:700;background:#FFFF00;border:.5pt solid windowtext;font-size:14.0pt} .xl66 {border-top:none;border-bottom:1.0pt solid red;text-align:right}--></style></head><body><table width=160><col width=80 span=2><!--StartFragment--><tr><td class=xl65>Mes</td><td class=xl66>1</td></tr><!--EndFragment--></table></body></html>";
        let cells = |keep: bool| match read_as(page, keep).remove(0) {
            HtmlBlock::Table(t, _) => t.into_iter().next().unwrap(),
            _ => panic!(),
        };
        let v = cells(false);
        let line = |width: f32, color: u32| Some(css::Edge { width, color, line: css::Line::Solid });
        let seen = |c: &HtmlCell| (c.chunks[0].bold, c.fill, c.align, c.width, c.chunks[0].size, c.chunks[0].font.clone());
        assert_eq!(seen(&v[0]), (true, Some(0xFF_FF00), None, Some(60.), Some(14.), None));
        assert_eq!(seen(&v[1]), (false, None, Some(crate::Align::Right), Some(60.), None, None));
        assert_eq!((v[0].borders, v[1].borders), (Some([line(0.5, 0); 4]), Some([None, None, line(1., 0xFF_0000), None])));
        assert_eq!(seen(&cells(true)[1]).5.as_deref(), Some("Calibri"));
        // A web page: its emphasis goes, and its look only if it is asked for.
        let page = "<style>body{font-family:Inter;font-size:16px;color:#333} h2,.big{font-size:20pt} p.c{text-align:center;color:#c00000} .b{font-weight:600} .n{font-weight:normal}</style><h2>T</h2><p class=c>a <b class=n>b</b> <span class='big b' style='font-family:Georgia'>c</span></p><div align=right><p>d</p><p>e</p></div><p>much more text than that of the others</p>";
        let see = |keep: bool| read_as(page, keep).into_iter().filter_map(|b| if let HtmlBlock::Paragraph { chunks, align, .. } = b { Some((align, chunks)) } else { None }).collect::<Vec<_>>();
        let v = see(false);
        assert!(v.iter().all(|p| p.0.is_none() && p.1.iter().all(|r| r.font.is_none() && r.size.is_none())));
        assert_eq!(v[1].1.iter().map(|r| (r.text.as_str(), r.bold, r.color)).collect::<Vec<_>>(), [("a b ", false, Some(0xC0_0000)), ("c", true, Some(0xC0_0000))]);
        let v = see(true);
        assert_eq!(v.iter().map(|p| p.0).collect::<Vec<_>>(), [None, Some(crate::Align::Center), Some(crate::Align::Right), Some(crate::Align::Right), None]);
        let look = |r: &HtmlRun| (r.font.clone().unwrap(), r.size.unwrap(), r.color.unwrap());
        assert_eq!(look(&v[0].1[0]), ("Inter".into(), 20., 0x33_3333));
        assert_eq!(look(&v[1].1[1]), ("Georgia".into(), 20., 0xC0_0000));
        assert_eq!(look(&v[4].1[0]), ("Inter".into(), 12., 0x33_3333));
    }
    #[test]
    fn a_look_ends_with_what_says_it() {
        let v = |h: &str| runs(&format!("<meta name=generator content=LibreOffice><!--StartFragment-->{h}<!--EndFragment-->")).into_iter().map(|r| (r.text.trim().to_string(), r.color.is_some(), r.bold)).collect::<Vec<_>>();
        let red = "style='color:#c00000'";
        let is = |x: &[(&str, bool, bool)]| x.iter().map(|x| (x.0.to_string(), x.1, x.2)).collect::<Vec<_>>();
        assert_eq!(v(&format!("<div {red}><p>a</p>b</div>c")), is(&[("a", true, false), ("b", true, false), ("c", false, false)]));
        // Without their ends, or with those of others.
        assert_eq!(v(&format!("<p {red}>a<p>b<ul><li {red}>c<li>d</ul>e")), is(&[("a", true, false), ("b", false, false), ("c", true, false), ("d", false, false), ("e", false, false)]));
        assert_eq!(v(&format!("<p {red}>a</span></b><i>b</i></p><p><b>c</p><p>d</b>e</p>")), is(&[("a", true, false), ("b", true, false), ("c", false, true), ("d", false, true), ("e", false, false)]));
        let t = read(&format!("<div {red}><table><tr {red}><td><b>a<td>b</table>c</div>d"));
        assert_eq!(t.len(), 3, "{t:?}");
        // And one inside of another: its text is that of the cell, and those after it are there.
        let t = read("<table><tr><td>a<table><tr><td>b</td><td>c</td></tr><tr><td>d</td></tr></table>e</td><td>f</td></tr></table>");
        let [HtmlBlock::Table(t, _)] = &t[..] else { panic!("{t:?}") };
        assert_eq!(t[0].iter().map(|c| c.chunks.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>(), ["a\u{2029}b c\u{2029}d\u{2029}e", "f"]);
        let deep = "<div style='color:red'><p>".repeat(100_000) + "x" + &"</div>".repeat(100_000) + "<style></style>".repeat(100_000).as_str();
        let clock = testdir::CpuTimer::start();
        read(&deep);
        // Each cell with all that a rule can say.
        let long = (0..14).map(|k| format!("font-family:{}{k};", "x".repeat(150))).collect::<String>();
        read(&format!("<style>td{{{long}}}</style><table>{}</table>", "<tr><td>x".repeat(300_000)));
        assert!(clock.elapsed().as_secs() < 5, "{:?}", clock.elapsed());
    }
}
