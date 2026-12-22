//! Comparing what is marked with what is written: without case or accents, and without what cannot be seen.

/// The letter under each accented one, from U+00C0 and from U+1E00; a space for none.
const LATIN: &[u8; 192] = b"aaaaaa ceeeeiiiidnooooo ouuuuyt aaaaaa ceeeeiiiidnooooo ouuuuytyaaaaaaccccccccddddeeeeeeeeeegggggggghhhhiiiiiiiiii  jjkkkllllllllllnnnnnn nnoooooo  rrrrrrssssssssttttttuuuuuuuuuuuuwwyyyzzzzzz ";
const MORE_LATIN: &[u8; 256] = b"aabbbbbbccddddddddddeeeeeeeeeeffgghhhhhhhhhhiiiikkkkkkllllllllmmmmmmnnnnnnnnoooooooopppprrrrrrrrssssssssssttttttttuuuuuuuuuuvvvvwwwwwwwwwwxxxxyyzzzzzzhtwy      aaaaaaaaaaaaaaaaaaaaaaaaeeeeeeeeeeeeeeeeiiiioooooooooooooooooooooooouuuuuuuuuuuuuuyyyyyyyy      ";

/// Nobody sees it on its own: optional hyphens, joiners, marks of direction, variation selectors and combining accents.
fn unseen(c: char) -> bool {
    matches!(c,
        '\u{AD}' | '\u{300}'..='\u{36F}' | '\u{483}'..='\u{487}' | '\u{591}'..='\u{5BD}' | '\u{61C}' | '\u{64B}'..='\u{65F}' | '\u{180B}'..='\u{180E}'
        | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}'
        | '\u{20D0}'..='\u{20FF}' | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}' | '\u{FEFF}' | '\u{E0000}'..='\u{E01EF}')
}
/// Written without spaces between words: there, two letters are already a name.
pub(super) fn dense(c: char) -> bool {
    matches!(c,
        '\u{E00}'..='\u{EFF}' | '\u{1000}'..='\u{109F}' | '\u{1100}'..='\u{11FF}' | '\u{1780}'..='\u{17FF}' | '\u{2E80}'..='\u{2FDF}' | '\u{3005}'..='\u{3007}'
        | '\u{3040}'..='\u{31FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7FF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF66}'..='\u{FF9F}'
        | '\u{20000}'..='\u{3FFFF}')
}
/// Each letter with the position of the character it comes from. Several spaces are one.
pub(super) fn folded(text: &[char]) -> Vec<(char, usize)> {
    let mut o: Vec<(char, usize)> = Vec::with_capacity(text.len());
    for (i, &c) in text.iter().enumerate() {
        if unseen(c) {
            continue;
        }
        if c.is_whitespace() || c.is_control() && c != '\u{1}' {
            if o.last().is_none_or(|x| x.0 != ' ') {
                o.push((' ', i));
            }
            continue;
        }
        let several = match c {
            'æ' | 'Æ' => "ae",
            'œ' | 'Œ' => "oe",
            'ß' | 'ẞ' => "ss",
            '\u{FB00}' => "ff",
            '\u{FB01}' => "fi",
            '\u{FB02}' => "fl",
            '\u{FB03}' => "ffi",
            '\u{FB04}' => "ffl",
            _ => "",
        };
        if !several.is_empty() {
            o.extend(several.chars().map(|l| (l, i)));
            continue;
        }
        let c = c.to_lowercase().next().unwrap_or(c);
        let plain = |t: &[u8], from: u32| t.get((c as u32).wrapping_sub(from) as usize).filter(|b| **b != b' ').map(|b| *b as char);
        o.push((
            match c {
                '\u{2010}' | '\u{2011}' => '-',
                '\u{2019}' => '\'',
                '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).and_then(|c| c.to_lowercase().next()).unwrap_or(c),
                'ά' => 'α',
                'έ' => 'ε',
                'ή' => 'η',
                'ί' | 'ϊ' | 'ΐ' => 'ι',
                'ό' => 'ο',
                'ύ' | 'ϋ' | 'ΰ' => 'υ',
                'ώ' => 'ω',
                'й' => 'и',
                'ё' => 'е',
                'ї' => 'і',
                'ў' => 'у',
                _ => plain(LATIN, 0xC0).or_else(|| plain(MORE_LATIN, 0x1E00)).unwrap_or(c),
            },
            i,
        ));
    }
    o
}
/// Up to where what ends before `end` goes: with its accents and whatever is stuck to it.
pub(super) fn with_unseen(text: &[char], mut end: usize) -> usize {
    while text.get(end).is_some_and(|c| unseen(*c)) {
        end += 1;
    }
    end
}
