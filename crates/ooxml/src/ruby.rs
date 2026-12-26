//! Phonetic guides, whatever the file: how they go over the text, and the field with which RTF and
//! the old DOC say them (`EQ \* jc2 \* hps10 \o\ad(\s\up 9(guide),text)`).
use std::fmt::Write;

/// Letters of a guide that are read.
pub const LONGEST: usize = 200;

/// How the shorter of the two texts goes along the other one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RubyAlign {
    #[default]
    Center,
    /// Its letters spread out from one end to the other.
    Letters,
    /// The same, with half a gap at each end.
    Spaces,
    Left,
    Right,
}
use RubyAlign::*;
/// Their names in a DOCX, in ODF and in a web page, in the order of the numbers of the field, and its letter.
pub const ALIGNS: [(RubyAlign, &str, &str, &str, &str); 5] = [
    (Center, "center", "center", "center", ""),
    (Letters, "distributeLetter", "distribute-letter", "space-between", "\\ad"),
    (Spaces, "distributeSpace", "distribute-space", "space-around", "\\ad"),
    (Left, "left", "left", "start", "\\al"),
    (Right, "right", "right", "end", "\\ar"),
];
impl RubyAlign {
    fn names(self) -> &'static (RubyAlign, &'static str, &'static str, &'static str, &'static str) {
        ALIGNS.iter().find(|a| a.0 == self).unwrap_or(&ALIGNS[0])
    }
    pub fn word(self) -> &'static str {
        self.names().1
    }
    pub fn odf(self) -> &'static str {
        self.names().2
    }
    pub fn css(self) -> &'static str {
        self.names().3
    }
    pub fn from_word(s: &str) -> RubyAlign {
        ALIGNS.iter().find(|a| a.1 == s).map(|a| a.0).unwrap_or_default()
    }
    /// The one LibreOffice understands when nothing is said is the left.
    pub fn from_odf(s: Option<&str>) -> RubyAlign {
        ALIGNS.iter().find(|a| Some(a.2) == s).map_or(Left, |a| a.0)
    }
    pub fn from_css(s: &str) -> Option<RubyAlign> {
        ALIGNS.iter().find(|a| a.3 == s).map(|a| a.0)
    }
    /// How far each letter goes from the next one, and how far the first one from the start, for a
    /// text of `n` letters to take `room` more.
    pub fn spread(self, n: usize, room: f32) -> (f32, f32) {
        let n = n.max(1) as f32;
        match self {
            Left => (0., 0.),
            Right => (0., room),
            Letters if n > 1. => (room / (n - 1.), 0.),
            Spaces => (room / n, room / n / 2.),
            _ => (0., room / 2.),
        }
    }
}

/// What the field says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Eq {
    pub align: RubyAlign,
    pub font: Option<String>,
    /// Of the guide, and how far over the line of the text its own is, in points.
    pub size: Option<f32>,
    pub raise: Option<f32>,
    pub guide: String,
    pub base: String,
}
/// Up to the bracket or the separator that is not escaped, and what comes after it.
fn piece<'a>(s: &'a str, ends: &[char]) -> Option<(String, &'a str)> {
    let mut o = String::new();
    let mut it = s.char_indices();
    while let Some((k, c)) = it.next() {
        match c {
            '\\' => match it.next()?.1 {
                c if c.is_ascii_alphanumeric() => return None,
                c => o.push(c),
            },
            c if ends.contains(&c) => return Some((o, &s[k + c.len_utf8()..])),
            // Another one inside is of something else.
            '(' => return None,
            c => o.push(c),
        }
        if o.len() > LONGEST * 8 {
            return None;
        }
    }
    None
}
impl Eq {
    pub fn read(instr: &str) -> Option<Eq> {
        let s = instr.trim();
        let s = s.get(..2).filter(|k| k.eq_ignore_ascii_case("EQ")).map(|_| &s[2..])?;
        let k = s.find("\\o")?;
        let (head, body) = (&s[..k], &s[k + 2..]);
        let (align, body) = body.split_once('(')?;
        let mut q = Eq { align: ALIGNS[1..].iter().find(|a| a.4 == align.trim()).map(|a| a.0).unwrap_or_default(), ..Eq::default() };
        for x in head.split("\\*").map(str::trim) {
            let number = |p: &str| x.strip_prefix(p)?.trim().parse::<usize>().ok();
            if let Some(a) = number("jc").and_then(|n| ALIGNS.get(n)) {
                q.align = a.0;
            } else if let Some(h) = number("hps").filter(|h| (1..=800).contains(h)) {
                q.size = Some(h as f32 / 2.);
            } else if let Some(f) = x.strip_prefix("\"Font:").and_then(|f| f.strip_suffix('"')).filter(|f| !f.is_empty() && f.len() < 100) {
                q.font = Some(f.to_string());
            }
        }
        let (up, body) = body.trim_start().strip_prefix("\\s")?.trim_start().strip_prefix("\\up")?.split_once('(')?;
        q.raise = up.trim().parse().ok().filter(|v| (0f32..=400.).contains(v));
        let (guide, body) = piece(body, &[')'])?;
        let (base, _) = piece(body.trim_start().strip_prefix([',', ';'])?, &[')'])?;
        q.guide = guide.chars().take(LONGEST).collect();
        q.base = base;
        (!q.guide.trim().is_empty() && !q.base.is_empty()).then_some(q)
    }
    pub fn write(&self) -> String {
        let of = |t: &str| t.chars().fold(String::new(), |mut o, c| {
            if matches!(c, '\\' | '(' | ')' | ',' | ';') {
                o.push('\\');
            }
            o.push(c);
            o
        });
        let k = ALIGNS.iter().position(|a| a.0 == self.align).unwrap_or(0);
        let mut o = format!("EQ \\* jc{k}");
        if let Some(f) = &self.font {
            let _ = write!(o, " \\* \"Font:{}\"", f.replace(['"', '\\'], ""));
        }
        let _ = write!(o, " \\* hps{} \\o{}(\\s\\up {}({}),{})", (self.size.unwrap_or(6.) * 2.).round(), ALIGNS[k].4, self.raise.unwrap_or(9.).round(), of(&self.guide), of(&self.base));
        o
    }
    /// The content of a run whose properties are `rpr`: what Word has now instead of the field.
    pub fn word(&self, rpr: &str) -> String {
        let half = (self.size.unwrap_or(6.) * 2.).round();
        let mut own = String::new();
        let mut rest = rpr;
        let mut sized = false;
        // The guide is as the text, of its own size.
        for tag in ["<w:sz w:val=\"", "<w:szCs w:val=\""] {
            if let Some((a, b)) = rest.split_once(tag).and_then(|(a, b)| Some((a, &b[b.find('"')?..]))) {
                let _ = write!(own, "{a}{tag}{half}");
                rest = b;
                sized = true;
            }
        }
        own += rest;
        if !sized {
            own = format!("<w:rPr><w:sz w:val=\"{half}\"/><w:szCs w:val=\"{half}\"/></w:rPr>");
        }
        if let Some(f) = self.font.as_ref().filter(|_| !own.contains("<w:rFonts") && !own.contains("<w:rStyle")) {
            let f = crate::properties::xml_escape(f);
            own = own.replacen("<w:rPr>", &format!("<w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:eastAsia=\"{f}\"/>"), 1);
        }
        let raise = (self.raise.unwrap_or(9.) * 2.).round();
        let t = |t: &str| format!("<w:t xml:space=\"preserve\">{}</w:t>", crate::properties::xml_escape(t));
        format!("<w:ruby><w:rubyPr><w:rubyAlign w:val=\"{}\"/><w:hps w:val=\"{half}\"/><w:hpsRaise w:val=\"{raise}\"/><w:hpsBaseText w:val=\"{raise}\"/><w:lid w:val=\"ja-JP\"/></w:rubyPr><w:rt><w:r>{own}{}</w:r></w:rt><w:rubyBase><w:r>{rpr}{}</w:r></w:rubyBase></w:ruby>", self.align.word(), t(&self.guide), t(&self.base))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_there_and_back() {
        let q = Eq::read(" EQ \\* jc2 \\* \"Font:MS Mincho\" \\* hps10 \\o\\ad(\\s\\up 9(とう),東) ").unwrap();
        assert_eq!((q.align, q.font.as_deref(), q.size, q.raise), (Spaces, Some("MS Mincho"), Some(5.), Some(9.)));
        assert_eq!((q.guide.as_str(), q.base.as_str()), ("とう", "東"));
        for a in ALIGNS {
            let q = Eq { align: a.0, guide: "a(b),\\".into(), base: "c;d)".into(), ..q.clone() };
            assert_eq!(Eq::read(&q.write()), Some(q));
        }
        assert_eq!(Eq::read("EQ \\o\\ar(\\s\\up 4(a);b)").unwrap().align, Right);
        for bad in ["", "EQ", "é", "EQ \\f(1,2)", "EQ \\o(a,b)", "EQ \\o(\\s\\up 9(a)", "EQ \\o(\\s\\up 9(a),b", "EQ \\o(\\s\\up 9(a),\\f(1,2))", "EQ \\o(\\s\\up 9( ),b)"] {
            assert_eq!(Eq::read(bad), None, "{bad}");
        }
    }
}
