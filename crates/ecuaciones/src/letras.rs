//! Letras matemáticas de Unicode (cursiva, negrita, caligráfica…) y clase de cada signo.
use crate::modelo::{Familia, Letra};

/// Clase de átomo, como en TeX: decide el espacio entre vecinos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Ord,
    Op,
    Bin,
    Rel,
    Abre,
    Cierra,
    Punt,
    Interior,
}

pub fn clase(c: char) -> Clase {
    match c {
        '+' | '−' | '-' | '±' | '∓' | '×' | '÷' | '⋅' | '·' | '∗' | '∘' | '∙' | '∪' | '∩' | '∧' | '∨' | '⊕' | '⊖' | '⊗' | '⊘' | '⊙' | '∖' | '⊎' | '⊓' | '⊔' | '⋄' | '⋆' | '†' | '‡' | '⨯' | '*' | '⨁' | '⨂' => Clase::Bin,
        '=' | '<' | '>' | '≠' | '≤' | '≥' | '⩽' | '⩾' | '≪' | '≫' | '≈' | '∼' | '≃' | '≅' | '≡' | '≢' | '∝' | '∥' | '⊥' | '∣' | '∤' | '→' | '←' | '↔' | '⇒' | '⇐' | '⇔' | '↦' | '⟶' | '⟵' | '⟹' | '⟸' | '⟺' | '↑' | '↓' | '∈' | '∉' | '∋' | '∌' | '⊂' | '⊃' | '⊆' | '⊇' | '⊄' | '⊅' | '⊈' | '⊉' | '≺' | '≻' | '≼' | '≽' | '⊷' | '⊶' | '≝' | '≜' | '∶' | '≔' | '⊢' | '⊨' | '≍' | '≐' | '≮' | '≯' | '↗' | '↘' | ':' => Clase::Rel,
        '(' | '[' | '{' | '⟨' | '⌊' | '⌈' | '⟦' | '⦃' | '〈' => Clase::Abre,
        ')' | ']' | '}' | '⟩' | '⌋' | '⌉' | '⟧' | '⦄' | '〉' | '!' => Clase::Cierra,
        ',' | ';' => Clase::Punt,
        '∑' | '∏' | '∐' | '∫' | '∬' | '∭' | '∮' | '∯' | '∰' | '⋃' | '⋂' | '⋁' | '⋀' | '⨀' | '⨄' | '⨆' => Clase::Op,
        _ => Clase::Ord,
    }
}

/// Signos que pueden ser operador n-ario (`m:nary`).
pub fn es_nario(c: char) -> bool {
    clase(c) == Clase::Op
}
/// Integrales: sus límites van al lado.
pub fn es_integral(c: char) -> bool {
    matches!(c, '∫' | '∬' | '∭' | '∮' | '∯' | '∰' | '∱' | '∲' | '∳' | '⨌')
}

const MAY: u32 = 0;
const MIN: u32 = 26;

/// Inicio del bloque de letras latinas para cada estilo: (negrita, cursiva, familia).
fn bloque_latino(negrita: bool, cursiva: bool, f: Familia) -> Option<u32> {
    Some(match (f, negrita, cursiva) {
        (Familia::Romana, true, false) => 0x1D400,
        (Familia::Romana, false, true) => 0x1D434,
        (Familia::Romana, true, true) => 0x1D468,
        (Familia::Caligrafica, false, _) => 0x1D49C,
        (Familia::Caligrafica, true, _) => 0x1D4D0,
        (Familia::Fraktur, false, _) => 0x1D504,
        (Familia::Fraktur, true, _) => 0x1D56C,
        (Familia::DobleTrazo, _, _) => 0x1D538,
        (Familia::Palo, false, false) => 0x1D5A0,
        (Familia::Palo, true, false) => 0x1D5D4,
        (Familia::Palo, false, true) => 0x1D608,
        (Familia::Palo, true, true) => 0x1D63C,
        (Familia::Fija, _, _) => 0x1D670,
        _ => return None,
    })
}
/// Huecos de los bloques: letras que ya existían antes en Unicode.
const HUECOS: [(u32, char); 24] = [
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
fn bloque_griego(negrita: bool, cursiva: bool, f: Familia) -> Option<u32> {
    Some(match (f, negrita, cursiva) {
        (Familia::Romana, true, false) => 0x1D6A8,
        (Familia::Romana, false, true) => 0x1D6E2,
        (Familia::Romana, true, true) => 0x1D71C,
        (Familia::Palo, true, false) => 0x1D756,
        (Familia::Palo, true, true) => 0x1D790,
        _ => return None,
    })
}
fn bloque_cifras(negrita: bool, f: Familia) -> Option<u32> {
    Some(match (f, negrita) {
        (Familia::Romana, true) => 0x1D7CE,
        (Familia::DobleTrazo, _) => 0x1D7D8,
        (Familia::Palo, false) => 0x1D7E2,
        (Familia::Palo, true) => 0x1D7EC,
        (Familia::Fija, _) => 0x1D7F6,
        _ => return None,
    })
}

/// Negrita y cursiva efectivas de un carácter.
pub fn forma(c: char, l: Letra) -> (bool, bool) {
    match l {
        Letra::Auto => (false, c.is_ascii_alphabetic() || ('α'..='ω').contains(&c) || matches!(c, 'ϑ' | 'ϕ' | 'ϖ' | 'ϵ' | 'ϱ' | 'ϰ' | 'ı' | 'ȷ')),
        Letra::Recta => (false, false),
        Letra::Cursiva => (false, true),
        Letra::Negrita => (true, false),
        Letra::NegritaCursiva => (true, true),
    }
}

/// El carácter que se dibuja para una letra con ese estilo.
pub fn estilizar(c: char, l: Letra, f: Familia) -> char {
    let (b, i) = forma(c, l);
    if !b && !i && f == Familia::Romana {
        return c;
    }
    let u = c as u32;
    let r = if c.is_ascii_alphabetic() {
        bloque_latino(b, i, f).map(|k| k + if c.is_ascii_uppercase() { MAY + u - 'A' as u32 } else { MIN + u - 'a' as u32 })
    } else if c.is_ascii_digit() {
        bloque_cifras(b, f).map(|k| k + u - '0' as u32)
    } else if (0x391..=0x3A9).contains(&u) || c == 'ϴ' {
        let k = if c == 'ϴ' { 17 } else { u - 0x391 };
        bloque_griego(b, i, f).map(|x| x + k)
    } else if (0x3B1..=0x3C9).contains(&u) {
        bloque_griego(b, i, f).map(|x| x + 26 + u - 0x3B1)
    } else if c == 'ı' && i && !b && f == Familia::Romana {
        Some(0x1D6A4)
    } else if c == 'ȷ' && i && !b && f == Familia::Romana {
        Some(0x1D6A5)
    } else {
        None
    };
    let Some(r) = r else { return c };
    if let Some((_, h)) = HUECOS.iter().find(|(k, _)| *k == r) {
        return *h;
    }
    char::from_u32(r).unwrap_or(c)
}

/// Lo contrario de `estilizar`: la letra corriente, negrita, cursiva y familia.
pub fn desestilizar(c: char) -> Option<(char, bool, bool, Familia)> {
    let mut u = c as u32;
    if let Some((k, _)) = HUECOS.iter().find(|(_, h)| *h == c) {
        u = *k;
    }
    if !(0x1D400..=0x1D7FF).contains(&u) {
        return None;
    }
    let fam = [Familia::Romana, Familia::Caligrafica, Familia::Fraktur, Familia::DobleTrazo, Familia::Palo, Familia::Fija];
    for f in fam {
        for (b, i) in [(false, false), (true, false), (false, true), (true, true)] {
            if let Some(k) = bloque_latino(b, i, f).filter(|k| (*k..k + 52).contains(&u)) {
                let n = u - k;
                let l = if n < 26 { 'A' as u32 + n } else { 'a' as u32 + n - 26 };
                return Some((char::from_u32(l)?, b, i && !matches!(f, Familia::Caligrafica | Familia::Fraktur), f));
            }
            if let Some(k) = bloque_griego(b, i, f).filter(|k| (*k..k + 51).contains(&u)) {
                let n = u - k;
                let l = match n {
                    0..=24 if n == 17 => 'ϴ' as u32,
                    0..=24 => 0x391 + n,
                    26..=50 => 0x3B1 + n - 26,
                    _ => return None,
                };
                return Some((char::from_u32(l)?, b, i, f));
            }
            if let Some(k) = bloque_cifras(b, f).filter(|k| (*k..k + 10).contains(&u)) {
                return Some((char::from_u32('0' as u32 + u - k)?, b, false, f));
            }
        }
    }
    match u {
        0x1D6A4 => Some(('ı', false, true, Familia::Romana)),
        0x1D6A5 => Some(('ȷ', false, true, Familia::Romana)),
        _ => None,
    }
}

/// Los signos de texto que en una fórmula tienen otro carácter propio.
pub fn signo(c: char) -> char {
    match c {
        '-' => '−',
        '\'' => '′',
        _ => c,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn cursivas_y_huecos() {
        assert_eq!(estilizar('x', Letra::Auto, Familia::Romana), '𝑥');
        assert_eq!(estilizar('h', Letra::Auto, Familia::Romana), 'ℎ');
        assert_eq!(estilizar('2', Letra::Auto, Familia::Romana), '2');
        assert_eq!(estilizar('α', Letra::Auto, Familia::Romana), '𝛼');
        assert_eq!(estilizar('Γ', Letra::Auto, Familia::Romana), 'Γ');
        assert_eq!(estilizar('R', Letra::Recta, Familia::DobleTrazo), 'ℝ');
        assert_eq!(estilizar('A', Letra::Recta, Familia::Caligrafica), '𝒜');
        assert_eq!(estilizar('v', Letra::Negrita, Familia::Romana), '𝐯');
        for c in ['𝑥', 'ℎ', 'ℝ', '𝒜', '𝐯', '𝛼', '𝟙', '𝔤'] {
            let (p, b, i, f) = desestilizar(c).unwrap();
            let l = match (b, i) {
                (false, false) => Letra::Recta,
                (true, false) => Letra::Negrita,
                (false, true) => Letra::Cursiva,
                _ => Letra::NegritaCursiva,
            };
            assert_eq!(estilizar(p, l, f), c, "{c}");
        }
        assert_eq!(desestilizar('x'), None);
    }
    #[test]
    fn clases() {
        assert_eq!(clase('+'), Clase::Bin);
        assert_eq!(clase('='), Clase::Rel);
        assert_eq!(clase('∑'), Clase::Op);
        assert_eq!(clase('a'), Clase::Ord);
    }
}
