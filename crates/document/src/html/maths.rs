//! The equations in the HTML of the clipboard, as Word writes them: the equation in a comment with a condition,
//! and after it what is seen by who does not know the condition.
//!
//! `<!--[if gte msEquation 12]><m:oMath>…</m:oMath><![endif]--><![if !msEquation]>…<![endif]>`
use super::{attribute, unescape, MAX_MATH};
use equations::{omml, Equation};
use ooxml::tree::escape;
use std::fmt::Write;

const SPACE: &str = "http://schemas.microsoft.com/office/2004/12/omml";
/// More tags than these one inside of another are not an equation.
const DEEPEST: usize = 400;

/// For the other programs.
pub fn write(e: &Equation) -> String {
    format!("<!--[if gte msEquation 12]>{}<![endif]--><![if !msEquation]>{}<![endif]>", outer(&omml::write(e)), escape(&e.said()))
}
/// A page that says whose the tags of its equations are, if it has any.
pub fn page(html: String) -> String {
    if html.starts_with("<html>") && html.contains("msEquation") { html.replacen("<html>", &format!("<html xmlns:m=\"{SPACE}\">"), 1) } else { html }
}
/// The letters go right inside of their run, and there is nothing of other languages.
fn outer(xml: &str) -> String {
    let mut o = String::with_capacity(xml.len());
    let mut r = xml;
    while let Some(i) = r.find('<') {
        // Spaces at the ends, or together, would be lost.
        o += &r[..i].replace(' ', "&#160;").replace('>', "&gt;");
        let Some(f) = r[i..].find('>') else { break };
        let tag = &r[i + 1..i + f];
        r = &r[i + f + 1..];
        let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("");
        if !name.starts_with("m:") || name == "m:t" {
            continue;
        }
        match attribute(tag, "m:val") {
            Some(v) => _ = write!(o, "<{name} m:val=\"{}\"/>", escape(&v).replace('>', "&gt;")),
            None if tag.starts_with('/') => _ = write!(o, "</{name}>"),
            None => _ = write!(o, "<{name}{}>", if tag.ends_with('/') { "/" } else { "" }),
        }
    }
    o
}

/// The equation of a comment, if it is one of these.
pub(super) fn read(comment: &str) -> Option<Equation> {
    let (condition, inside) = comment.trim_start().strip_prefix("[if")?.split_once(']')?;
    if comment.len() > MAX_MATH || condition.contains('!') || !condition.contains("msEquation") {
        return None;
    }
    // As a file has it: the tags of HTML in between say only how it looks.
    let mut o = format!("<all xmlns:m=\"{}\">", omml::SPACE_M);
    let mut open: Vec<&str> = vec![];
    let mut r = inside.strip_prefix('>')?.trim_end();
    r = r.strip_suffix("<![endif]")?;
    while let Some(i) = r.find('<') {
        if open.last() == Some(&"m:r") {
            letters(&r[..i], &mut o);
        }
        let f = r[i..].find('>')?;
        let tag = &r[i + 1..i + f];
        r = &r[i + f + 1..];
        let (closes, body) = tag.strip_prefix('/').map_or((false, tag), |t| (true, t));
        let name = body.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        let plain = name.strip_prefix("m:").is_some_and(|n| !n.is_empty() && n != "t" && n.bytes().all(|b| b.is_ascii_alphanumeric()));
        if !plain {
            continue;
        }
        if closes {
            if open.pop() != Some(name) {
                return None;
            }
            let _ = write!(o, "</{name}>");
            continue;
        }
        let _ = write!(o, "<{name}");
        if let Some(v) = attribute(tag, "m:val") {
            let _ = write!(o, " m:val=\"{}\"", escape(&v));
        }
        if tag.ends_with('/') {
            o += "/>";
        } else {
            o += ">";
            open.push(name);
            if open.len() > DEEPEST {
                return None;
            }
        }
    }
    if !open.is_empty() {
        return None;
    }
    o += "</all>";
    let e = omml::read_all(&ooxml::xml::Node::read(o.as_bytes()).ok()?);
    (!e.root.is_empty()).then_some(e)
}
fn letters(s: &str, o: &mut String) {
    // The lines are broken anywhere between two tags.
    if s.is_empty() || s.trim().is_empty() && s.contains('\n') {
        return;
    }
    let mut t = String::with_capacity(s.len());
    for c in unescape(s).chars() {
        match c {
            '\u{a0}' => t.push(' '),
            c if c.is_whitespace() => {
                if !t.ends_with(' ') {
                    t.push(' ');
                }
            }
            c if c.is_control() => {}
            c => t.push(c),
        }
    }
    let _ = write!(o, "<m:t xml:space=\"preserve\">{}</m:t>", escape(&t));
}

#[cfg(test)]
mod tests {
    use super::super::{HtmlBlock, HtmlRun};
    use super::*;
    use equations::syntax;

    fn runs(html: &str) -> Vec<HtmlRun> {
        super::super::read(html).into_iter().flat_map(|b| if let HtmlBlock::Paragraph { chunks, .. } = b { chunks } else { vec![] }).collect()
    }
    /// What the letters say, with the equations between brackets.
    fn told(html: &str) -> String {
        runs(html).iter().map(|r| if r.equation.is_some() { format!("[{}]", r.text) } else { r.text.clone() }).collect()
    }

    #[test]
    fn what_is_written_is_read() {
        for s in ["a over b", "sqrt{x^2 + 1}", "sum from{i=0} to{n} x_i", "left ( matrix{a # b ## c # d} right )", "\"two  words \" < b", "nroot{3}{x} > \"-->\"", "bold x = %alpha"] {
            for block in [false, true] {
                let e = Equation::fresh(syntax::read(s), block);
                let h = write(&e);
                assert_eq!(h.matches("-->").count(), 1, "{h}");
                let v = runs(&format!("<p>See {h} end</p>"));
                assert_eq!(v.iter().filter_map(|r| r.equation.as_deref()).collect::<Vec<_>>(), [&e], "{s}: {h}");
                assert_eq!(v.len(), 3, "{v:?}");
            }
        }
        assert!(page("<html><body>msEquation".into()).starts_with("<html xmlns:m="));
    }
    #[test]
    fn those_of_word() {
        let run = |t: &str| format!("<i style='mso-bidi-font-style:\nnormal'><span lang=EN-US style='font-family:\"Cambria Math\",serif'><m:r>{t}</m:r></span></i>");
        let one = format!("<!--[if gte msEquation 12]><m:oMath><m:f><m:fPr><span\n style='font-family:\"Cambria Math\"'><m:ctrlPr></m:ctrlPr></span></m:fPr><m:num>{}</m:num><m:den>{}</m:den></m:f></m:oMath><![endif]-->", run("a&#946;"), run("<m:rPr><m:scr m:val=\"roman\"/><m:sty m:val=\"p\"/></m:rPr>2"));
        let instead = "<![if !msEquation]><span lang=EN-US style='position:relative;top:3pt'><!--[if gte vml 1]><v:shape id=\"x\"><v:imagedata/></v:shape><![endif]--><![if !vml]><img width=9 src=\"file:///x.png\">seen<![endif]></span><![endif]>";
        assert_eq!(told(&format!("<p class=MsoNormal><span>See </span>{one}{instead}<span> and {one}</span>{instead} end</p>")), "See [(aβ)/(2)] and [(aβ)/(2)] end");
        // One on its own.
        let display = one.replace("<m:oMath>", "<m:oMathPara><m:oMath>").replace("</m:oMath>", "</m:oMath></m:oMathPara>");
        let v = runs(&format!("<p>{display}{instead}</p><p>next</p>"));
        assert!(v.len() == 2 && v[0].equation.as_ref().is_some_and(|e| e.block), "{v:?}");
        // In a cell too.
        let HtmlBlock::Table(t, _) = &super::super::read(&format!("<table><tr><td>{one}{instead}</td><td>b</td></tr></table>"))[0] else { panic!() };
        assert!(t[0][0].chunks.len() == 1 && t[0][0].chunks[0].equation.is_some() && t[0].len() == 2, "{t:?}");
    }
    #[test]
    fn what_is_not_understood_leaves_what_is_seen() {
        for bad in ["<m:oMath><m:r>a</m:oMath>", "<m:oMath></m:oMath>", "", "<m:oMath><m:r>a", "<m:oMath", "</m:r>"] {
            assert_eq!(told(&format!("<p>a <!--[if gte msEquation 12]>{bad}<![endif]--><![if !msEquation]>seen<![endif]> b</p>")), "a seen b", "{bad}");
        }
        let good = write(&Equation::fresh(syntax::read("x"), false));
        // What is seen does not end: the paragraph does.
        let open = good.strip_suffix("<![endif]>").unwrap();
        assert_eq!(told(&format!("<p>a {open} b</p><p>c</p>")), "a [x]c");
        assert_eq!(told("<p>a <!--[if gte msEquation 12]><m:oMath><m:r>x</p>"), "a");
        // Words in between: it is not that of the equation.
        assert_eq!(told("<p>a <![if !msEquation]>seen<![endif]> b</p>"), "a seen b");
    }
    #[test]
    fn a_page_that_draws_them_too_says_them_once() {
        let m = "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><semantics><mi>x</mi><annotation encoding=\"application/x-tex\">x</annotation></semantics></math>";
        let katex = format!("<p>a <span class=\"katex\"><span class=\"katex-mathml\">{m}</span><span class=\"katex-html\" aria-hidden=\"true\"><span class=\"base\"><span>x</span></span></span></span> b</p>");
        assert_eq!(told(&katex), "a [x] b");
        // Without the other one, what is drawn is all there is.
        assert_eq!(told("<p>a <span class=\"katex\"><span class=\"katex-html\" aria-hidden=\"true\">x</span></span> b</p>"), "a x b");
        let mathjax = format!("<p>a <span class=\"MathJax\"><nobr aria-hidden=\"true\"><span>x</span></nobr><span class=\"MJX_Assistive_MathML\" role=\"presentation\">{m}</span></span> b</p>");
        assert_eq!(told(&mathjax), "a [x] b");
        assert_eq!(told("<p>a <nobr aria-hidden=\"true\">x</nobr> b</p>"), "a x b");
        let wiki = format!("<p>a <span class=\"mwe-math-element\"><span class=\"mwe-math-mathml-inline\" style=\"display: none;\">{m}</span><img src=\"x.svg\" alt=\"x\"></span> b</p>");
        assert_eq!(told(&wiki), "a [x] b");
    }
    #[test]
    fn many_and_broken_do_not_take_long() {
        let clock = testdir::CpuTimer::start();
        let good = write(&Equation::fresh(syntax::read("a over b"), false));
        let deep = format!("<!--[if gte msEquation 12]>{}<![endif]-->", "<m:e>".repeat(150_000));
        for h in [
            good.repeat(8_000),
            good.strip_suffix("<![endif]>").unwrap().repeat(8_000),
            "<!--[if gte msEquation 12]>".repeat(150_000),
            "<!--[if gte msEquation 12]><m:oMath><![endif]--><![if !msEquation]>".repeat(50_000),
            format!("{good}{}", "<![if !msEquation]>".repeat(200_000)),
            deep.repeat(4),
            "<nobr aria-hidden=\"true\">x<i class=\"MJX_Assistive\">".repeat(60_000),
        ] {
            super::super::read(&format!("<p>{h}</p>"));
        }
        assert!(clock.elapsed().as_secs() < 5, "{:?}", clock.elapsed());
    }
}
