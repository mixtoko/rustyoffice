//! Equations of an RTF: the words are the names of Office Math with an `m` before.
use super::*;
use crate::write::xml_escape;

/// Elements with others inside.
const INSIDE: [&str; 49] = [
    "oMathPara", "oMathParaPr", "oMath", "acc", "accPr", "bar", "barPr", "borderBox", "borderBoxPr", "box", "boxPr", "d", "dPr", "e", "eqArr", "eqArrPr", "f", "fPr", "fName", "func", "funcPr", "groupChr", "groupChrPr",
    "lim", "limLow", "limLowPr", "limUpp", "limUppPr", "m", "mPr", "mcs", "mc", "mcPr", "mr", "nary", "naryPr", "phant", "phantPr", "rad", "radPr", "deg", "sPre", "sPrePr", "sSub", "sSubPr", "sSubSup", "sSubSupPr", "sSup", "sSupPr",
];
const MORE: [&str; 4] = ["num", "den", "sub", "sup"];
/// Properties, whose value is their text.
const VALUES: [&str; 38] = [
    "type", "chr", "begChr", "endChr", "sepChr", "pos", "vertJc", "limLoc", "subHide", "supHide", "grow", "degHide", "opEmu", "noBreak", "diff", "aln", "shp", "maxDist", "objDist", "rSpRule", "rSp", "cGpRule", "cGp", "cSp",
    "count", "mcJc", "baseJc", "plcHide", "hideTop", "hideBot", "hideLeft", "hideRight", "strikeH", "strikeV", "show", "transp", "zeroWid", "jc",
];
const MAX_MATH: usize = 1 << 20;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Math {
    All,
    Inside(&'static str),
    Value(&'static str),
    Run,
}
#[derive(Default)]
pub(super) struct Equation {
    out: String,
    run: [&'static str; 4],
}

impl Reader<'_> {
    pub(super) fn start_math(&mut self) {
        if self.state.opened == Opened::Nothing {
            self.equation = Equation::default();
            self.state.opened = Opened::Math(Math::All);
            self.state.dest = Dest::Math;
        }
    }
    pub(super) fn math_word(&mut self, w: &str, v: i32) -> bool {
        if matches!(w, "u" | "uc") {
            return false;
        }
        if w == "mmathPict" {
            self.state.dest = Dest::Skip;
            return true;
        }
        let Some(m) = w.strip_prefix('m') else { return true };
        let pick = |l: &[&'static str]| l.get(v.max(0) as usize).copied().unwrap_or("");
        match m {
            "nor" => self.equation.run[0] = "<m:nor/>",
            "lit" => self.equation.run[1] = "<m:lit/>",
            "scr" => self.equation.run[2] = pick(&["", "<m:scr m:val=\"script\"/>", "<m:scr m:val=\"fraktur\"/>", "<m:scr m:val=\"double-struck\"/>", "<m:scr m:val=\"sans-serif\"/>", "<m:scr m:val=\"monospace\"/>"]),
            "sty" => self.equation.run[3] = pick(&["<m:sty m:val=\"p\"/>", "<m:sty m:val=\"b\"/>", "<m:sty m:val=\"i\"/>", "<m:sty m:val=\"bi\"/>"]),
            _ if self.state.opened != Opened::Nothing || self.state.dest != Dest::Math || self.equation.out.len() > MAX_MATH => {}
            // One inside a matrix is a row of it.
            "r" => {
                self.equation.run = [""; 4];
                self.name.clear();
                self.state.dest = Dest::Name;
                self.state.opened = Opened::Math(Math::Run);
            }
            _ => {
                if let Some(t) = INSIDE.iter().chain(&MORE).find(|t| **t == m) {
                    let _ = write!(self.equation.out, "<m:{t}>");
                    self.state.opened = Opened::Math(Math::Inside(t));
                } else if let Some(t) = VALUES.iter().find(|t| **t == m) {
                    self.name.clear();
                    self.state.dest = Dest::Name;
                    self.state.opened = Opened::Math(Math::Value(t));
                } else {
                    self.state.dest = Dest::Skip;
                }
            }
        }
        true
    }
    pub(super) fn end_math(&mut self, m: Math) {
        let e = &mut self.equation;
        match m {
            Math::Inside(t) => {
                let _ = write!(e.out, "</m:{t}>");
            }
            Math::Value(t) => {
                let v = std::mem::take(&mut self.name);
                let _ = write!(e.out, "<m:{t} m:val=\"");
                // A space may be the character itself.
                xml_escape(&mut e.out, if v.trim().is_empty() { &v } else { v.trim() });
                e.out.push_str("\"/>");
            }
            Math::Run => {
                let v = std::mem::take(&mut self.name);
                let _ = write!(e.out, "<m:r><m:rPr>{}</m:rPr><m:t xml:space=\"preserve\">", e.run.concat());
                xml_escape(&mut e.out, &v);
                e.out.push_str("</m:t></m:r>");
            }
            Math::All => {
                let x = std::mem::take(&mut e.out);
                if x.contains("<m:oMath>") {
                    self.state.dest = Dest::Text;
                    self.flush_text();
                    self.push_run(self.state.chars, |o| o.push_str(&x));
                }
            }
        }
    }
}
