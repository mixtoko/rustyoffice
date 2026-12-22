//! Equations: the math words of RTF are the names of OMML with an `m` before.
use super::super::dom::{self, E, H};
use super::escape;
use std::fmt::Write;

const MAX_DEPTH: usize = 60;

/// An `m:oMath` or `m:oMathPara` as RTF.
pub fn write(omml: &str) -> String {
    let mut o = String::from("{\\mmath");
    if let Ok(e) = dom::read(omml.as_bytes()) {
        element(&e, 0, &mut o);
    }
    o + "}"
}

fn text(e: &E, o: &mut String) {
    for h in &e.h {
        if let H::T(t) = h {
            escape(t, o);
        }
    }
}
fn element(e: &E, depth: usize, o: &mut String) {
    let Some(n) = e.n.strip_prefix("m:") else { return };
    if depth > MAX_DEPTH || matches!(n, "ctrlPr") {
        return;
    }
    if n == "r" {
        o.push_str("{\\mr");
        for x in e.child("m:rPr").iter().flat_map(|p| p.elems()) {
            let v = x.attr("m:val").unwrap_or("");
            let pick = |l: &[&str]| l.iter().position(|k| *k == v).unwrap_or(0);
            let _ = match x.n.as_str() {
                "m:nor" if v != "0" && v != "off" => write!(o, "\\mnor"),
                "m:lit" if v != "0" && v != "off" => write!(o, "\\mlit"),
                "m:sty" => write!(o, "\\msty{}", pick(&["p", "b", "i", "bi"])),
                "m:scr" => write!(o, "\\mscr{}", pick(&["roman", "script", "fraktur", "double-struck", "sans-serif", "monospace"])),
                _ => Ok(()),
            };
        }
        o.push(' ');
        e.children("m:t").for_each(|t| text(t, o));
        o.push('}');
        return;
    }
    let _ = write!(o, "{{{}\\m{n}", if matches!(n, "oMath" | "oMathPara") { "\\*" } else { "" });
    if let Some(v) = e.attr("m:val") {
        o.push(' ');
        escape(match v { "on" | "true" => "1", "off" | "false" => "0", v => v }, o);
    } else if e.h.is_empty() && !matches!(n, "e" | "num" | "den" | "sub" | "sup" | "deg" | "lim" | "fName") {
        // A property that is there without saying its value is on.
        o.push_str(" 1");
    }
    e.elems().for_each(|x| element(x, depth + 1, o));
    o.push('}');
}
