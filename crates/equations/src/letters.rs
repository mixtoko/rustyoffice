//! Unicode mathematical letters (italic, bold, calligraphic…) and the class of each symbol.
use crate::model::{Family, Char};

/// Atom class, as in TeX: it decides the spacing between neighbours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Ord,
    Op,
    Bin,
    Rel,
    Open,
    Close,
    Punt,
    Interior,
}

pub fn class(c: char) -> Class {
    match c {
        '+' | '−' | '-' | '±' | '∓' | '×' | '÷' | '⋅' | '·' | '∗' | '∘' | '∙' | '∪' | '∩' | '∧' | '∨' | '⊕' | '⊖' | '⊗' | '⊘' | '⊙' | '∖' | '⊎' | '⊓' | '⊔' | '⋄' | '⋆' | '†' | '‡' | '⨯' | '*' | '⨁' | '⨂' => Class::Bin,
        '=' | '<' | '>' | '≠' | '≤' | '≥' | '⩽' | '⩾' | '≪' | '≫' | '≈' | '∼' | '≃' | '≅' | '≡' | '≢' | '∝' | '∥' | '⊥' | '∣' | '∤' | '→' | '←' | '↔' | '⇒' | '⇐' | '⇔' | '↦' | '⟶' | '⟵' | '⟹' | '⟸' | '⟺' | '↑' | '↓' | '∈' | '∉' | '∋' | '∌' | '⊂' | '⊃' | '⊆' | '⊇' | '⊄' | '⊅' | '⊈' | '⊉' | '≺' | '≻' | '≼' | '≽' | '⊷' | '⊶' | '≝' | '≜' | '∶' | '≔' | '⊢' | '⊨' | '≍' | '≐' | '≮' | '≯' | '↗' | '↘' | ':' => Class::Rel,
        '(' | '[' | '{' | '⟨' | '⌊' | '⌈' | '⟦' | '⦃' | '〈' => Class::Open,
        ')' | ']' | '}' | '⟩' | '⌋' | '⌉' | '⟧' | '⦄' | '〉' | '!' => Class::Close,
        ',' | ';' => Class::Punt,
        '∑' | '∏' | '∐' | '∫' | '∬' | '∭' | '∮' | '∯' | '∰' | '⋃' | '⋂' | '⋁' | '⋀' | '⨀' | '⨄' | '⨆' => Class::Op,
        _ => Class::Ord,
    }
}

/// Symbols that can be an n-ary operator (`m:nary`).
pub fn is_nary(c: char) -> bool {
    class(c) == Class::Op
}
/// Integrals: their limits go to the side.
pub fn is_integral(c: char) -> bool {
    matches!(c, '∫' | '∬' | '∭' | '∮' | '∯' | '∰' | '∱' | '∲' | '∳' | '⨌')
}

const MAY: u32 = 0;
const MIN: u32 = 26;

/// Start of the Latin letter block for each style: (bold, italic, family).
fn latin_block(bold: bool, italic: bool, f: Family) -> Option<u32> {
    Some(match (f, bold, italic) {
        (Family::Roman, true, false) => 0x1D400,
        (Family::Roman, false, true) => 0x1D434,
        (Family::Roman, true, true) => 0x1D468,
        (Family::Script, false, _) => 0x1D49C,
        (Family::Script, true, _) => 0x1D4D0,
        (Family::Fraktur, false, _) => 0x1D504,
        (Family::Fraktur, true, _) => 0x1D56C,
        (Family::DoubleStruck, _, _) => 0x1D538,
        (Family::SansSerif, false, false) => 0x1D5A0,
        (Family::SansSerif, true, false) => 0x1D5D4,
        (Family::SansSerif, false, true) => 0x1D608,
        (Family::SansSerif, true, true) => 0x1D63C,
        (Family::Fixed, _, _) => 0x1D670,
        _ => return None,
    })
}
/// Holes in the blocks: letters that already existed earlier in Unicode.
const GAPS: [(u32, char); 24] = [
    (0x1D455, 'ℎ'),
    (0x1D49D, 'ℬ'),
    (0x1D4A0, 'ℰ'),
    (0x1D4A1, 'ℱ'),
    (0x1D4A3, 'ℋ'),
    (0x1D4A4, 'ℐ'),
    (0x1D4A7, 'ℒ'),
    (0x1D4A8, 'ℳ'),
    (0x1D4AD, 'ℛ'),
    (0x1D4BA, 'ℯ'),
    (0x1D4BC, 'ℊ'),
    (0x1D4C4, 'ℴ'),
    (0x1D506, 'ℭ'),
    (0x1D50B, 'ℌ'),
    (0x1D50C, 'ℑ'),
    (0x1D515, 'ℜ'),
    (0x1D51D, 'ℨ'),
    (0x1D53A, 'ℂ'),
    (0x1D53F, 'ℍ'),
    (0x1D545, 'ℕ'),
    (0x1D547, 'ℙ'),
    (0x1D548, 'ℚ'),
    (0x1D549, 'ℝ'),
    (0x1D551, 'ℤ'),
];
fn greek_block(bold: bool, italic: bool, f: Family) -> Option<u32> {
    Some(match (f, bold, italic) {
        (Family::Roman, true, false) => 0x1D6A8,
        (Family::Roman, false, true) => 0x1D6E2,
        (Family::Roman, true, true) => 0x1D71C,
        (Family::SansSerif, true, false) => 0x1D756,
        (Family::SansSerif, true, true) => 0x1D790,
        _ => return None,
    })
}
fn digit_block(bold: bool, f: Family) -> Option<u32> {
    Some(match (f, bold) {
        (Family::Roman, true) => 0x1D7CE,
        (Family::DoubleStruck, _) => 0x1D7D8,
        (Family::SansSerif, false) => 0x1D7E2,
        (Family::SansSerif, true) => 0x1D7EC,
        (Family::Fixed, _) => 0x1D7F6,
        _ => return None,
    })
}

/// Effective bold and italic of a character.
pub fn shape(c: char, l: Char) -> (bool, bool) {
    match l {
        Char::Auto => (false, c.is_ascii_alphabetic() || ('α'..='ω').contains(&c) || matches!(c, 'ϑ' | 'ϕ' | 'ϖ' | 'ϵ' | 'ϱ' | 'ϰ' | 'ı' | 'ȷ')),
        Char::Upright => (false, false),
        Char::Italic => (false, true),
        Char::Bold => (true, false),
        Char::BoldItalic => (true, true),
    }
}

/// The character drawn for a letter with that style.
pub fn stylize(c: char, l: Char, f: Family) -> char {
    let (b, i) = shape(c, l);
    if !b && !i && f == Family::Roman {
        return c;
    }
    let u = c as u32;
    let r = if c.is_ascii_alphabetic() {
        latin_block(b, i, f).map(|k| k + if c.is_ascii_uppercase() { MAY + u - 'A' as u32 } else { MIN + u - 'a' as u32 })
    } else if c.is_ascii_digit() {
        digit_block(b, f).map(|k| k + u - '0' as u32)
    } else if (0x391..=0x3A9).contains(&u) || c == 'ϴ' {
        let k = if c == 'ϴ' { 17 } else { u - 0x391 };
        greek_block(b, i, f).map(|x| x + k)
    } else if (0x3B1..=0x3C9).contains(&u) {
        greek_block(b, i, f).map(|x| x + 26 + u - 0x3B1)
    } else if c == 'ı' && i && !b && f == Family::Roman {
        Some(0x1D6A4)
    } else if c == 'ȷ' && i && !b && f == Family::Roman {
        Some(0x1D6A5)
    } else {
        None
    };
    let Some(r) = r else { return c };
    if let Some((_, h)) = GAPS.iter().find(|(k, _)| *k == r) {
        return *h;
    }
    char::from_u32(r).unwrap_or(c)
}

/// The opposite of `stylize`: the plain letter, bold, italic and family.
pub fn unstyle(c: char) -> Option<(char, bool, bool, Family)> {
    let mut u = c as u32;
    if let Some((k, _)) = GAPS.iter().find(|(_, h)| *h == c) {
        u = *k;
    }
    if !(0x1D400..=0x1D7FF).contains(&u) {
        return None;
    }
    let family = [Family::Roman, Family::Script, Family::Fraktur, Family::DoubleStruck, Family::SansSerif, Family::Fixed];
    for f in family {
        for (b, i) in [(false, false), (true, false), (false, true), (true, true)] {
            if let Some(k) = latin_block(b, i, f).filter(|k| (*k..k + 52).contains(&u)) {
                let n = u - k;
                let l = if n < 26 { 'A' as u32 + n } else { 'a' as u32 + n - 26 };
                return Some((char::from_u32(l)?, b, i && !matches!(f, Family::Script | Family::Fraktur), f));
            }
            if let Some(k) = greek_block(b, i, f).filter(|k| (*k..k + 51).contains(&u)) {
                let n = u - k;
                let l = match n {
                    0..=24 if n == 17 => 'ϴ' as u32,
                    0..=24 => 0x391 + n,
                    26..=50 => 0x3B1 + n - 26,
                    _ => return None,
                };
                return Some((char::from_u32(l)?, b, i, f));
            }
            if let Some(k) = digit_block(b, f).filter(|k| (*k..k + 10).contains(&u)) {
                return Some((char::from_u32('0' as u32 + u - k)?, b, false, f));
            }
        }
    }
    match u {
        0x1D6A4 => Some(('ı', false, true, Family::Roman)),
        0x1D6A5 => Some(('ȷ', false, true, Family::Roman)),
        _ => None,
    }
}

/// The text symbols that have a character of their own in a formula.
pub fn symbol(c: char) -> char {
    match c {
        '-' => '−',
        '\'' => '′',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn italics_and_gaps() {
        assert_eq!(stylize('x', Char::Auto, Family::Roman), '𝑥');
        assert_eq!(stylize('h', Char::Auto, Family::Roman), 'ℎ');
        assert_eq!(stylize('2', Char::Auto, Family::Roman), '2');
        assert_eq!(stylize('α', Char::Auto, Family::Roman), '𝛼');
        assert_eq!(stylize('Γ', Char::Auto, Family::Roman), 'Γ');
        assert_eq!(stylize('R', Char::Upright, Family::DoubleStruck), 'ℝ');
        assert_eq!(stylize('A', Char::Upright, Family::Script), '𝒜');
        assert_eq!(stylize('v', Char::Bold, Family::Roman), '𝐯');
        for c in ['𝑥', 'ℎ', 'ℝ', '𝒜', '𝐯', '𝛼', '𝟙', '𝔤'] {
            let (p, b, i, f) = unstyle(c).unwrap();
            let l = match (b, i) {
                (false, false) => Char::Upright,
                (true, false) => Char::Bold,
                (false, true) => Char::Italic,
                _ => Char::BoldItalic,
            };
            assert_eq!(stylize(p, l, f), c, "{c}");
        }
        assert_eq!(unstyle('x'), None);
    }
    #[test]
    fn classes() {
        assert_eq!(class('+'), Class::Bin);
        assert_eq!(class('='), Class::Rel);
        assert_eq!(class('∑'), Class::Op);
        assert_eq!(class('a'), Class::Ord);
    }
}
