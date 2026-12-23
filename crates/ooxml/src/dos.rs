//! The code pages of DOS, which old programs and the console of Windows still write.

/// Code page 437, the first one of DOS in English, from 0x80 on.
#[rustfmt::skip]
pub const CP437: [u16; 128] = [
    0xC7, 0xFC, 0xE9, 0xE2, 0xE4, 0xE0, 0xE5, 0xE7, 0xEA, 0xEB, 0xE8, 0xEF, 0xEE, 0xEC, 0xC4, 0xC5,
    0xC9, 0xE6, 0xC6, 0xF4, 0xF6, 0xF2, 0xFB, 0xF9, 0xFF, 0xD6, 0xDC, 0xA2, 0xA3, 0xA5, 0x20A7, 0x192,
    0xE1, 0xED, 0xF3, 0xFA, 0xF1, 0xD1, 0xAA, 0xBA, 0xBF, 0x2310, 0xAC, 0xBD, 0xBC, 0xA1, 0xAB, 0xBB,
    0x2591, 0x2592, 0x2593, 0x2502, 0x2524, 0x2561, 0x2562, 0x2556, 0x2555, 0x2563, 0x2551, 0x2557, 0x255D, 0x255C, 0x255B, 0x2510,
    0x2514, 0x2534, 0x252C, 0x251C, 0x2500, 0x253C, 0x255E, 0x255F, 0x255A, 0x2554, 0x2569, 0x2566, 0x2560, 0x2550, 0x256C, 0x2567,
    0x2568, 0x2564, 0x2565, 0x2559, 0x2558, 0x2552, 0x2553, 0x256B, 0x256A, 0x2518, 0x250C, 0x2588, 0x2584, 0x258C, 0x2590, 0x2580,
    0x3B1, 0xDF, 0x393, 0x3C0, 0x3A3, 0x3C3, 0xB5, 0x3C4, 0x3A6, 0x398, 0x3A9, 0x3B4, 0x221E, 0x3C6, 0x3B5, 0x2229,
    0x2261, 0xB1, 0x2265, 0x2264, 0x2320, 0x2321, 0xF7, 0x2248, 0xB0, 0x2219, 0xB7, 0x221A, 0x207F, 0xB2, 0x25A0, 0xA0,
];
/// Code page 850, that of DOS and of the console of Windows in western Europe, from 0x80 on.
#[rustfmt::skip]
pub const CP850: [u16; 128] = [
    0xC7, 0xFC, 0xE9, 0xE2, 0xE4, 0xE0, 0xE5, 0xE7, 0xEA, 0xEB, 0xE8, 0xEF, 0xEE, 0xEC, 0xC4, 0xC5,
    0xC9, 0xE6, 0xC6, 0xF4, 0xF6, 0xF2, 0xFB, 0xF9, 0xFF, 0xD6, 0xDC, 0xF8, 0xA3, 0xD8, 0xD7, 0x192,
    0xE1, 0xED, 0xF3, 0xFA, 0xF1, 0xD1, 0xAA, 0xBA, 0xBF, 0xAE, 0xAC, 0xBD, 0xBC, 0xA1, 0xAB, 0xBB,
    0x2591, 0x2592, 0x2593, 0x2502, 0x2524, 0xC1, 0xC2, 0xC0, 0xA9, 0x2563, 0x2551, 0x2557, 0x255D, 0xA2, 0xA5, 0x2510,
    0x2514, 0x2534, 0x252C, 0x251C, 0x2500, 0x253C, 0xE3, 0xC3, 0x255A, 0x2554, 0x2569, 0x2566, 0x2560, 0x2550, 0x256C, 0xA4,
    0xF0, 0xD0, 0xCA, 0xCB, 0xC8, 0x131, 0xCD, 0xCE, 0xCF, 0x2518, 0x250C, 0x2588, 0x2584, 0xA6, 0xCC, 0x2580,
    0xD3, 0xDF, 0xD4, 0xD2, 0xF5, 0xD5, 0xB5, 0xFE, 0xDE, 0xDA, 0xDB, 0xD9, 0xFD, 0xDD, 0xAF, 0xB4,
    0xAD, 0xB1, 0x2017, 0xBE, 0xB6, 0xA7, 0xF7, 0xB8, 0xB0, 0xA8, 0xB7, 0xB9, 0xB3, 0xB2, 0x25A0, 0xA0,
];

pub fn decode(page: &[u16; 128], b: u8) -> char {
    if b < 0x80 { b as char } else { char::from_u32(page[b as usize - 0x80] as u32).unwrap_or('?') }
}
/// The byte of a character, if the page has it.
pub fn encode(page: &[u16; 128], c: char) -> Option<u8> {
    if c.is_ascii() { Some(c as u8) } else { page.iter().position(|x| *x as u32 == c as u32).map(|i| i as u8 + 0x80) }
}

/// Bytes that between two letters are one more letter in page 850 (`espa\xA4a`) and in Windows-1252
/// a sign nobody writes there, or nothing at all.
const ONLY_DOS: [u8; 22] = [
    0x81, 0x82, 0x83, 0x84, 0x86, 0x87, 0x88, 0x89, 0x8B, 0x8D, 0x8F, 0x90, 0x98, 0x9B, 0x9D, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xB5, 0xB6,
];
/// Whether a text that is not UTF-8 is in page 850 rather than in Windows-1252, whose character of
/// each byte says `windows`. When in doubt, it is not: some words have to say it, more than
/// those that could be either, and no letter may only make sense the other way.
pub fn is_cp850(b: &[u8], windows: fn(u8) -> char) -> bool {
    let of = |b: u8| decode(&CP850, b);
    let near = |i: Option<usize>| i.and_then(|i| b.get(i)).map(|x| of(*x)).filter(|c| c.is_alphabetic());
    let (mut found, mut either) = (0usize, 0);
    for (i, x) in b.iter().enumerate().filter(|x| *x.1 >= 0x80) {
        let (d, w) = (of(*x), windows(*x));
        // Nobody draws boxes here.
        if ('\u{2500}'..='\u{25FF}').contains(&d) {
            return false;
        }
        let (a, z) = (near(i.checked_sub(1)), near(Some(i + 1)));
        // A small letter among capitals is not what was written, nor a capital inside a word.
        let fits = |c: char| {
            let v = [a, z];
            let mut v = v.iter().flatten();
            c.is_alphabetic() && if c.is_uppercase() { a.is_none() || v.any(|x| x.is_uppercase()) } else { a.is_none() && z.is_none() || v.any(|x| x.is_lowercase()) }
        };
        if matches!(x, 0x8A | 0x8C | 0x8E | 0x9A | 0x9C | 0x9E | 0x9F | 0xC0..) && w.is_alphabetic() {
            if !fits(d) {
                return false;
            }
            either += fits(w) as usize;
        }
        found += (a.is_some() && z.is_some() && ONLY_DOS.contains(x) && fits(d)) as usize;
    }
    found > either
}

#[cfg(test)]
mod tests {
    use super::*;
    fn windows(b: u8) -> char {
        match b {
            0x80 => '€',
            0x8A => 'Š',
            0x9A => 'š',
            0x81..0xA0 => '\u{81}',
            _ => b as char,
        }
    }
    #[test]
    fn there_and_back() {
        for p in [&CP437, &CP850] {
            assert!((0..=255).all(|b| encode(p, decode(p, b)) == Some(b)));
        }
        assert_eq!((decode(&CP850, 0xA4), decode(&CP437, 0xE1), encode(&CP850, '€')), ('ñ', 'ß', None));
    }
    #[test]
    fn dos_or_windows() {
        let dos = |t: &str| t.chars().map(|c| encode(&CP850, c).unwrap()).collect::<Vec<u8>>();
        for t in ["España", "año;café\nMálaga;León;Óscar", "Camión;CAMIÓN;Ñu;nº 5;5 €".trim_end_matches(" €"), "façade;élève", "Köln;Düsseldorf", "João e Conceição, coração", "ESPAÑA;AÑO", "¿Qué? ¡Día!"] {
            assert!(is_cp850(&dos(t), windows), "{t}");
        }
        let latin = |t: &str| t.chars().map(|c| if c == '€' { 0x80 } else { u8::try_from(c as u32).unwrap() }).collect::<Vec<u8>>();
        for t in ["España", "año;café", "5 °C;±2;nº 3;«sí»", "col·lecció", "¡Hola!;¿qué?", "A¡B", "5 €;£3;¥8;2¢", "CAMIÓN;ÑU", "Köln;Über;Straße", "\u{a0}a\u{a0}b", "" ] {
            // The inverted mark between two capitals would be a small letter in the other one.
            assert!(!is_cp850(&latin(t), windows), "{t}");
        }
        // Mixed with UTF-8, or with letters of both: as always.
        assert!(!is_cp850(&[&dos("España;"), "Málaga".as_bytes()].concat(), windows));
        assert!(!is_cp850(&[dos("España;"), latin("Málaga")].concat(), windows));
        // Polish capitals in Windows-1250.
        assert!(!is_cp850(b"Z\xA3OTY;PAWE\xA3", windows));
        // An accent only at the end of a word says too little.
        assert!(!is_cp850(&dos("café"), windows));
    }
}
