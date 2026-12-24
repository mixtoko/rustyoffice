//! Fonts (ISO 32000-2, 9.5 to 9.10), only as far as text needs them: which characters a string
//! stands for, how wide each one is and what family, weight and slant it asks for. Embedded
//! font programs are read apart (`embed`).
use ooxml::light_sort::LightSort as _;
use crate::cmap::CMap;
use crate::embed::{self, Codes, Own, Source};
use crate::file::File;
use crate::object::{Dict, Obj};
use crate::tables;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Widths a CID font may give (one per glyph of the largest fonts, and some more).
const MAX_WIDTHS: usize = 1 << 18;
/// Bytes of a map from characters to glyphs: two for each of the 65,536.
const MAX_MAP: usize = 1 << 17;

/// Unicode of a glyph name: the Adobe list, `uniXXXX`, `uXXXX[XX]`.
pub fn glyph_unicode(n: &[u8]) -> Option<char> {
    let s = std::str::from_utf8(n).ok()?;
    // `a.sc`, `f_i`: the part before the suffix (ligatures by their first letter are worse
    // than nothing, so only the suffix goes).
    let base = s.split('.').next().unwrap_or(s);
    let mut name = [0; 20];
    if let Some(n) = name.get_mut(..base.len()) {
        n.copy_from_slice(base.as_bytes());
        if let Ok(i) = tables::GLYPHS.binary_search_by(|x| x.0.cmp(&name)) {
            return char::from_u32(tables::GLYPHS[i].1 as u32);
        }
    }
    let hex = |h: &str| u32::from_str_radix(h, 16).ok().and_then(char::from_u32);
    if let Some(h) = base.strip_prefix("uni").filter(|h| h.len() >= 4) {
        return hex(&h[..4]);
    }
    if let Some(h) = base.strip_prefix('u').filter(|h| (4..=6).contains(&h.len()) && h.chars().all(|c| c.is_ascii_hexdigit())) {
        return hex(h);
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Base {
    Standard,
    WinAnsi,
    MacRoman,
    Symbol,
    Dingbats,
}

/// The Symbol font, by code: Greek letters and the mathematical signs text uses.
fn symbol(c: u8) -> Option<char> {
    const UPPER: &str = "ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ";
    const LOWER: &str = "αβχδεφγηιϕκλμνοπθρστυϖωξψζ";
    Some(match c {
        b'A'..=b'Z' => UPPER.chars().nth((c - b'A') as usize)?,
        b'a'..=b'z' => LOWER.chars().nth((c - b'a') as usize)?,
        0x22 => '∀',
        0x24 => '∃',
        0x27 => '∋',
        0x2A => '∗',
        0x2D => '−',
        0x40 => '≅',
        0x5C => '∴',
        0x5E => '⊥',
        0xA2 => '′',
        0xA3 => '≤',
        0xA5 => '∞',
        0xA7 => '♣',
        0xA8 => '♦',
        0xA9 => '♥',
        0xAA => '♠',
        0xAB => '↔',
        0xAC => '←',
        0xAD => '↑',
        0xAE => '→',
        0xAF => '↓',
        0xB0 => '°',
        0xB1 => '±',
        0xB2 => '″',
        0xB3 => '≥',
        0xB4 => '×',
        0xB5 => '∝',
        0xB6 => '∂',
        0xB7 => '•',
        0xB8 => '÷',
        0xB9 => '≠',
        0xBA => '≡',
        0xBB => '≈',
        0xBC => '…',
        0xC5 => '⊕',
        0xC6 => '∅',
        0xC7 => '∩',
        0xC8 => '∪',
        0xCC => '⊂',
        0xCD => '⊆',
        0xCE => '∈',
        0xCF => '∉',
        0xD0 => '∠',
        0xD5 => '∏',
        0xD6 => '√',
        0xD7 => '⋅',
        0xD8 => '¬',
        0xD9 => '∧',
        0xDA => '∨',
        0xDB => '⇔',
        0xDC => '⇐',
        0xDE => '⇒',
        0xE0 => '◊',
        0xE5 => '∑',
        0xF2 => '∫',
        0x20..=0x3F => c as char,
        _ => return None,
    })
}

/// The few dingbats lists are made of (ZapfDingbats and Wingdings by code).
fn dingbat(c: u8, wingdings: bool) -> Option<char> {
    Some(match (wingdings, c) {
        (_, 0x20) => ' ',
        (true, 0x6C) | (false, 0x6C) => '●',
        (true, 0x6E) | (false, 0x6E) => '■',
        (true, 0x71) => '❑',
        (true, 0x76) | (false, 0x76) => '❖',
        (true, 0xA7) => '▪',
        (true, 0x9F) => '•',
        (true, 0xD8) => '➢',
        (true, 0xE0) => '➠',
        (true, 0xFC) => '✓',
        (true, 0xFB) => '✗',
        (false, 0x33) | (false, 0x34) => '✓',
        (false, 0xA8) => '♣',
        (false, 0xD8) => '➘',
        _ => return None,
    })
}

#[derive(Debug, Clone, Default)]
pub struct Style {
    /// The family as the file calls it.
    pub name: String,
    /// Families to try, best first.
    pub families: Vec<String>,
    pub bold: bool,
    pub italic: bool,
    pub serif: bool,
    pub fixed: bool,
}

#[derive(Debug)]
enum Kind {
    Simple { text: Vec<Rc<str>>, widths: [f32; 256] },
    Cid { cmap: Option<CMap>, text: HashMap<u32, String>, widths: HashMap<u32, f32>, dw: f32 },
}

#[derive(Debug)]
pub struct Font {
    kind: Kind,
    pub style: Style,
    /// Glyph space to text space (`[0.001 0 0 0.001 0 0]` except in Type 3 fonts).
    pub matrix: [f64; 6],
    /// Ascent and descent as fractions of the size.
    pub ascent: f32,
    pub type3: bool,
    /// The size of its letters at size 1: 1, but in Type 3 fonts, where it is a guess.
    pub em: f64,
    /// How a Type 3 font draws each letter.
    pub drawings: Option<Drawings>,
    /// The program in the file, if there is one.
    pub source: Option<Source>,
    /// The code of each character.
    codes: OnceCell<HashMap<char, u32>>,
}

/// The contents that draw the letters of a Type 3 font.
#[derive(Debug)]
pub struct Drawings {
    /// By code: references to streams.
    pub letters: HashMap<u8, Obj>,
    pub resources: Option<Rc<Dict>>,
}

/// Codes to characters, as a simple font keeps them.
fn shared(t: Vec<Option<String>>) -> Vec<Rc<str>> {
    let none: Rc<str> = "".into();
    t.into_iter().map(|t| t.map_or_else(|| none.clone(), |t| t.into())).collect()
}

/// The character of a code of a symbol font, by the name of the font.
pub fn symbol_text(font: &str, c: u8) -> Option<char> {
    let low = font.to_ascii_lowercase();
    if low.contains("wingding") {
        dingbat(c, true)
    } else if low.contains("symbol") {
        symbol(c)
    } else {
        (0x21..0x7F).contains(&c).then_some(c as char)
    }
}

/// One code of a string.
pub struct Glyph {
    /// What it stands for (empty if not known).
    pub text: Rc<str>,
    /// Advance in text space units at size 1.
    pub width: f64,
    /// A single-byte code 32: word spacing applies.
    pub space: bool,
    /// The font made for the drawing that has it (`embed::NONE` if none).
    pub variant: u16,
}

/// The program of a font, and where its letters go.
pub type Owned<'a> = (&'a Own, &'a File, &'a RefCell<embed::Embed>);

fn num(o: Option<&Obj>) -> Option<f64> {
    o.and_then(|x| x.as_f64())
}

/// The name of a font without the mark of a subset (`ABCDEF+`).
fn without_tag(name: &str) -> &str {
    match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|c| c.is_ascii_uppercase()) => rest,
        _ => name,
    }
}

/// Family candidates and style from a PostScript name (`ABCDEF+TimesNewRomanPS-BoldItalicMT`).
pub fn style_from_name(name: &str) -> Style {
    let n = without_tag(name);
    let (fam, sty) = n.split_once(['-', ',']).unwrap_or((n, ""));
    let low = n.to_ascii_lowercase();
    let bold = ["bold", "black", "heavy", "semibold", "demi"].iter().any(|w| low.contains(w));
    let italic = low.contains("italic") || low.contains("oblique") || sty.ends_with("It") || sty.contains("Ital");
    let mut fam = fam.to_string();
    for suffix in ["PSMT", "MT", "PS", "Std", "Pro", "LT"] {
        if fam.len() > suffix.len() + 2 && fam.ends_with(suffix) {
            fam.truncate(fam.len() - suffix.len());
            break;
        }
    }
    // Words of a name joined in CamelCase: `TimesNewRoman` is `Times New Roman`.
    let mut spaced = String::new();
    let cs: Vec<char> = fam.chars().collect();
    for (i, &c) in cs.iter().enumerate() {
        if i > 0 && c.is_uppercase() && (cs[i - 1].is_lowercase() || cs.get(i + 1).is_some_and(|x| x.is_lowercase()) && cs[i - 1].is_uppercase()) {
            spaced.push(' ');
        }
        spaced.push(c);
    }
    let l = fam.to_ascii_lowercase();
    let alias: &[&str] = match l.as_str() {
        "helvetica" | "arial" | "helveticaneue" | "nimbussans" | "nimbussanl" | "swiss" => &["Liberation Sans", "Arial", "Helvetica"],
        "times" | "timesnewroman" | "timesroman" | "nimbusroman" | "nimbusromno9l" => &["Liberation Serif", "Times New Roman", "Times"],
        "courier" | "couriernew" | "nimbusmono" | "nimbusmonol" => &["Liberation Mono", "Courier New", "Courier"],
        "symbol" | "zapfdingbats" | "wingdings" => &["DejaVu Sans", "Liberation Sans"],
        "calibri" => &["Carlito", "Calibri"],
        "cambria" => &["Caladea", "Cambria"],
        _ => &[],
    };
    let serif = matches!(alias.first(), Some(&"Liberation Serif")) || l.contains("serif") && !l.contains("sans") || l.contains("roman") || l.contains("garamond") || l.contains("georgia") || l.contains("cambria");
    let fixed = matches!(alias.first(), Some(&"Liberation Mono")) || l.contains("mono") || l.contains("courier") || l.contains("consol");
    let mut families: Vec<String> = vec![];
    if alias.is_empty() {
        families.push(spaced.clone());
        if spaced != fam {
            families.push(fam.clone());
        }
    }
    families.extend(alias.iter().map(|s| s.to_string()));
    Style { name: spaced, families, bold, italic, serif, fixed }
}

/// A CMap of a font, within what the document has left for them.
fn cmap(f: &File, b: &[u8]) -> CMap {
    f.spend(b.len());
    let m = CMap::parse_within(b, f.font_text_left());
    f.spend_font_text(m.size());
    m
}

impl Font {
    /// A font nobody described: Helvetica.
    pub fn fallback() -> Font {
        let mut w = [0.5f32; 256];
        for (i, x) in tables::SANS.iter().enumerate() {
            w[i + 32] = *x as f32 / 1000.;
        }
        Font {
            kind: Kind::Simple { text: shared((0..256).map(|c| char::from_u32(tables::WIN_ANSI[c] as u32).filter(|_| tables::WIN_ANSI[c] != 0).map(String::from)).collect()), widths: w },
            style: style_from_name("Helvetica"),
            matrix: [0.001, 0., 0., 0.001, 0., 0.],
            ascent: 0.905,
            type3: false,
            em: 1.,
            drawings: None,
            source: None,
            codes: OnceCell::new(),
        }
    }

    pub fn load(f: &File, d: &Dict) -> Font {
        let name = |o: Option<&Obj>| o.map(|x| f.resolve(x)).and_then(|x| x.as_name().map(|n| String::from_utf8_lossy(n).into_owned()));
        let subtype = name(d.get(b"Subtype")).unwrap_or_default();
        let base_font = name(d.get(b"BaseFont")).unwrap_or_default();
        let to_unicode = d.get(b"ToUnicode").map(|x| f.resolve(x)).and_then(|o| o.as_stream().and_then(|s| f.decode(s)).map(|x| cmap(f, &x.0)));
        let (desc_dict, cid_dict) = if subtype == "Type0" {
            let des = d.get(b"DescendantFonts").map(|x| f.resolve(x)).and_then(|a| a.as_array().and_then(|a| a.first().cloned()));
            let des = des.map(|x| f.resolve(&x).as_dict().cloned()).flatten();
            (des.as_ref().and_then(|x| x.get(b"FontDescriptor")).map(|x| f.resolve(x).as_dict().cloned()).flatten(), des)
        } else {
            (d.get(b"FontDescriptor").map(|x| f.resolve(x).as_dict().cloned()).flatten(), None)
        };
        let mut style = style_from_name(&base_font);
        let mut ascent = 0.905;
        if let Some(fd) = &desc_dict {
            let flags = num(fd.get(b"Flags")).unwrap_or(0.) as i64;
            style.fixed |= flags & 1 != 0;
            style.serif |= flags & 2 != 0;
            style.italic |= flags & 64 != 0 || num(fd.get(b"ItalicAngle")).is_some_and(|a| a.abs() > 3.);
            style.bold |= flags & (1 << 18) != 0 || num(fd.get(b"FontWeight")).is_some_and(|w| w >= 600.);
            if let Some(fam) = fd.get(b"FontFamily").map(|x| f.resolve(x)).and_then(|x| x.as_str().map(|s| String::from_utf8_lossy(s).into_owned())) {
                if !fam.trim().is_empty() && !style.families.contains(&fam) {
                    style.families.insert(0, fam.trim().to_string());
                }
            }
            if let Some(a) = num(fd.get(b"Ascent")).filter(|a| *a > 100. && *a < 2000.) {
                ascent = a as f32 / 1000.;
            }
        }
        if let Some(cd) = cid_dict {
            let enc = d.get(b"Encoding").map(|x| f.resolve(x));
            let cmap = match enc.as_deref() {
                Some(Obj::Name(n)) if n.starts_with(b"Identity") => None,
                Some(Obj::Stream(s)) => f.decode(s).map(|x| cmap(f, &x.0)),
                // Predefined CMaps of CJK fonts: two bytes, without knowing the CIDs.
                _ => None,
            };
            let file = desc_dict.as_ref().and_then(|x| embed::file(f, x));
            let source = file.map(|file| {
                // One map for all the fonts that share it; what no code can reach is not kept.
                let map = cd.get(b"CIDToGIDMap").filter(|x| f.resolve(x).as_stream().is_some()).and_then(|x| f.decode_shared(x)).map(|m| if m.len() > MAX_MAP { Rc::new(m[..MAX_MAP].to_vec()) } else { m });
                f.spend_font_text(map.as_ref().map_or(0, |m| m.len()));
                Source { file, name: without_tag(&base_font).into(), codes: Codes::Cid { map } }
            });
            let dw = num(cd.get(b"DW")).unwrap_or(1000.) as f32 / 1000.;
            let mut widths = HashMap::new();
            let mut w_items = 0;
            if let Some(w) = cd.get(b"W").map(|x| f.resolve(x)) {
                let a = w.as_array().unwrap_or(&[]);
                w_items = a.len();
                let mut i = 0;
                while i + 1 < a.len() && widths.len() < MAX_WIDTHS {
                    let Some(c) = a[i].as_i64() else { break };
                    match f.resolve(&a[i + 1]).as_array() {
                        Some(list) => {
                            for (k, x) in list.iter().enumerate().take(MAX_WIDTHS.saturating_sub(widths.len())) {
                                widths.insert((c as u32).wrapping_add(k as u32), x.as_f64().unwrap_or(0.) as f32 / 1000.);
                            }
                            i += 2;
                        }
                        None => {
                            let (Some(hi), Some(wv)) = (a[i + 1].as_i64(), a.get(i + 2).and_then(|x| x.as_f64())) else { break };
                            if c >= 0 && hi.checked_sub(c).is_some_and(|d| (0..1 << 16).contains(&d)) {
                                for k in c..=hi {
                                    if widths.len() >= MAX_WIDTHS {
                                        break;
                                    }
                                    widths.insert(k as u32, wv as f32 / 1000.);
                                }
                            }
                            i += 3;
                        }
                    }
                }
            }
            // Reading the widths is work, like playing a content.
            f.spend((widths.len() + w_items) * 8);
            return Font { kind: Kind::Cid { cmap, text: to_unicode.map(|m| m.text).unwrap_or_default(), widths, dw }, style, matrix: [0.001, 0., 0., 0.001, 0., 0.], ascent, type3: false, em: 1., drawings: None, source, codes: OnceCell::new() };
        }

        // Simple fonts.
        let type3 = subtype == "Type3";
        let low = base_font.to_ascii_lowercase();
        let symbolic = desc_dict.as_ref().is_some_and(|fd| num(fd.get(b"Flags")).unwrap_or(0.) as i64 & 4 != 0);
        let builtin = if low.contains("symbol") {
            Base::Symbol
        } else if low.contains("dingbat") || low.contains("wingding") {
            Base::Dingbats
        } else if subtype == "TrueType" && !symbolic || low.contains("arial") || low.contains("times") {
            Base::WinAnsi
        } else {
            Base::Standard
        };
        let enc = d.get(b"Encoding").map(|x| f.resolve(x));
        let base_of = |n: &[u8]| match n {
            b"WinAnsiEncoding" => Some(Base::WinAnsi),
            b"MacRomanEncoding" | b"MacExpertEncoding" => Some(Base::MacRoman),
            b"StandardEncoding" => Some(Base::Standard),
            _ => None,
        };
        let (base, diffs) = match enc.as_deref() {
            Some(Obj::Name(n)) => (base_of(n).unwrap_or(builtin), None),
            Some(Obj::Dict(e)) => (e.get(b"BaseEncoding").and_then(|x| x.as_name()).and_then(base_of).unwrap_or(builtin), e.get(b"Differences").and_then(|x| x.as_array()).map(|a| a[..a.len().min(4096)].to_vec())),
            _ => (builtin, None),
        };
        let wingdings = low.contains("wingding");
        let mut text: Vec<Option<String>> = (0..256u32)
            .map(|c| {
                let u = match base {
                    Base::Standard => tables::STANDARD[c as usize],
                    Base::WinAnsi => tables::WIN_ANSI[c as usize],
                    Base::MacRoman => tables::MAC_ROMAN[c as usize],
                    Base::Symbol => return symbol(c as u8).map(String::from),
                    Base::Dingbats => return dingbat(c as u8, wingdings).map(String::from),
                };
                (u != 0).then(|| char::from_u32(u as u32).map(String::from)).flatten()
            })
            .collect();
        // Predefined names are the file's word; the rest, what fonts of its kind have.
        let given = match enc.as_deref() {
            Some(Obj::Name(n)) => base_of(n).is_some(),
            Some(Obj::Dict(e)) => e.get(b"BaseEncoding").and_then(|x| x.as_name()).and_then(base_of).is_some() || (!symbolic && subtype == "TrueType"),
            _ => false,
        };
        let mut guess = vec![!given; 256];
        let mut names: Vec<(u8, Vec<u8>)> = vec![];
        // Symbolic TrueType fonts are often addressed at U+F0xx: the low byte is the code.
        if let Some(diffs) = diffs {
            let mut c = 0i64;
            for o in diffs.iter().take(4096) {
                match o {
                    Obj::Int(n) => c = (*n).clamp(-1, 1 << 16),
                    Obj::Name(n) => {
                        if (0..256).contains(&c) {
                            // The last one for each code, no longer than any real one.
                            let name = n[..n.len().min(127)].to_vec();
                            match names.iter_mut().find(|x| x.0 == c as u8) {
                                Some(x) => x.1 = name,
                                None => names.push((c as u8, name)),
                            }
                            if let Some(u) = glyph_unicode(n) {
                                guess[c as usize] = false;
                                text[c as usize] = Some(u.to_string());
                            } else if base != Base::Symbol {
                                // Made-up names (`g12`, `glyph3`): nothing known.
                                text[c as usize] = None;
                            }
                        }
                        c += 1;
                    }
                    _ => {}
                }
            }
        }
        let procs = d.get(b"CharProcs").filter(|_| type3).map(|x| f.resolve(x));
        let drawings = procs.as_ref().and_then(|p| p.as_dict()).filter(|p| f.spend(p.0.len().saturating_mul(16))).map(|p| {
            let by_name: HashMap<&[u8], &Obj> = p.0.iter().filter(|x| matches!(x.1, Obj::Ref(..))).map(|x| (&x.0[..], &x.1)).collect();
            let letters = names.iter().filter_map(|(c, n)| Some((*c, (*by_name.get(&n[..])?).clone()))).collect();
            let resources = d.get(b"Resources").map(|x| f.resolve(x)).and_then(|x| x.as_dict().cloned()).map(Rc::new);
            Drawings { letters, resources }
        });
        let source = desc_dict.as_ref().filter(|_| !type3).and_then(|x| embed::file(f, x)).map(|file| {
            let enc = text.iter().map(|t| t.as_deref().and_then(|t| t.chars().next())).collect();
            Source { file, name: without_tag(&base_font).into(), codes: Codes::Simple { names, enc, given, symbolic, guess: vec![] } }
        });
        if let Some(m) = to_unicode {
            for (k, v) in m.text {
                if k < 256 && !v.is_empty() && !v.contains('\0') {
                    guess[k as usize] = false;
                    text[k as usize] = Some(v);
                }
            }
        }
        let source = source.map(|mut s| {
            if let Codes::Simple { guess: g, .. } = &mut s.codes {
                *g = guess;
            }
            s
        });
        let matrix = if type3 {
            let m: Vec<f64> = d.get(b"FontMatrix").map(|x| f.resolve(x)).and_then(|a| a.as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect())).unwrap_or_default();
            if m.len() == 6 && m[0].abs() > 1e-9 && m[3].abs() > 1e-9 { [m[0], m[1], m[2], m[3], m[4], m[5]] } else { [0.001, 0., 0., 0.001, 0., 0.] }
        } else {
            [0.001, 0., 0., 0.001, 0., 0.]
        };
        // Widths, in glyph space; standard fonts without them get the metrics of their family.
        let std_widths: Option<&[u16; 224]> = if style.fixed {
            None
        } else if style.serif {
            Some(if style.bold { &tables::SERIF_BOLD } else if style.italic { &tables::SERIF_ITALIC } else { &tables::SERIF })
        } else {
            Some(if style.bold { &tables::SANS_BOLD } else { &tables::SANS })
        };
        let missing = desc_dict.as_ref().and_then(|fd| num(fd.get(b"MissingWidth"))).filter(|w| *w > 0.);
        let mut widths = [0f32; 256];
        for (c, w) in widths.iter_mut().enumerate() {
            *w = match std_widths {
                // By the character, so that other encodings find theirs.
                Some(t) => text[c].as_deref().and_then(|s| s.chars().next()).and_then(|ch| tables::WIN_ANSI.iter().position(|u| *u as u32 == ch as u32)).filter(|i| *i >= 32).map_or(500., |i| t[i - 32] as f32),
                None => 600.,
            };
            if let Some(m) = missing {
                *w = m as f32;
            }
        }
        if type3 {
            // What is not said takes no room.
            widths = [missing.unwrap_or(0.) as f32; 256];
        }
        if let Some(ws) = d.get(b"Widths").map(|x| f.resolve(x)) {
            let first = num(d.get(b"FirstChar")).unwrap_or(0.) as i64;
            for (k, w) in ws.as_array().unwrap_or(&[]).iter().take(512).enumerate() {
                let c = first.saturating_add(k as i64);
                if (0..256).contains(&c) {
                    widths[c as usize] = f.resolve(w).as_f64().unwrap_or(0.) as f32;
                }
            }
        }
        // To text space at size 1.
        let scale = (matrix[0] * 1000.) as f32;
        for w in widths.iter_mut() {
            *w = *w / 1000. * scale;
        }
        let mut em = if type3 { (matrix[3].abs() * 1000.).clamp(0.01, 100.) } else { 1. };
        if type3 {
            // Their bounding box is the closest thing to an em.
            let bb: Vec<f64> = d.get(b"FontBBox").map(|x| f.resolve(x)).and_then(|a| a.as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect())).unwrap_or_default();
            if bb.len() == 4 {
                let h = (bb[3] - bb[1]).abs() * matrix[3].abs();
                if h > 1e-6 && h.is_finite() {
                    // A box somewhat larger or smaller than the letters is usual.
                    em = if (0.3..3.).contains(&h) { 1. } else { h.clamp(0.01, 5000.) };
                }
                if h > 0.05 && h < 20. {
                    ascent = (bb[3].max(0.) * matrix[3].abs()) as f32;
                }
            }
        }
        Font { kind: Kind::Simple { text: shared(text), widths }, style, matrix, ascent: ascent.clamp(0.3, 1.5), type3, em, drawings, source, codes: OnceCell::new() }
    }

    /// Advance of a code, at size 1.
    pub fn advance(&self, code: u32, cid: u32) -> f64 {
        match &self.kind {
            Kind::Simple { widths, .. } => widths.get(code as usize).copied().unwrap_or(0.) as f64,
            Kind::Cid { widths, dw, .. } => widths.get(&cid).copied().unwrap_or(*dw) as f64,
        }
    }
    fn cid(&self, code: u32) -> u32 {
        match &self.kind {
            Kind::Cid { cmap: Some(m), .. } => m.cid(code),
            _ => code,
        }
    }
    fn codes(&self) -> &HashMap<char, u32> {
        self.codes.get_or_init(|| {
            let mut m: HashMap<char, u32> = HashMap::new();
            let mut add = |t: &str, code: u32| {
                let mut c = t.chars();
                if let (Some(c), None) = (c.next(), c.next()) {
                    m.entry(c).and_modify(|x| *x = code.min(*x)).or_insert(code);
                }
            };
            match &self.kind {
                Kind::Simple { text, .. } => text.iter().enumerate().for_each(|(i, t)| add(t, i as u32)),
                Kind::Cid { text, .. } => text.iter().for_each(|(i, t)| add(t, *i)),
            }
            m
        })
    }
    /// The code of a character, and its identifier.
    pub fn code_of(&self, c: char) -> Option<(u32, u32)> {
        let code = *self.codes().get(&c)?;
        Some((code, self.cid(code)))
    }
    /// Codes, identifiers and characters, in their order: the first ones.
    pub fn letters(&self, most: usize) -> Vec<(u32, u32, char)> {
        let mut v: Vec<_> = self.codes().iter().map(|(c, code)| (*code, self.cid(*code), *c)).collect();
        v.light_sort();
        v.truncate(most);
        v
    }
    /// Advance of the space, at size 1.
    pub fn space(&self) -> f32 {
        let own = self.code_of(' ').map(|(code, cid)| self.advance(code, cid) as f32).filter(|w| (0.05..2.).contains(w));
        own.unwrap_or(if self.style.fixed { 0.6 } else if self.style.serif { 0.25 } else { 0.278 })
    }

    /// The codes of a string with their text and width. `own`: the program of the font, to put
    /// the glyphs used in the fonts of the drawing.
    pub fn glyphs(&self, s: &[u8], own: Option<Owned>, out: &mut Vec<Glyph>) {
        out.clear();
        match &self.kind {
            Kind::Simple { text, widths } => {
                for &c in s {
                    if let Some(g) = own.and_then(|o| o.0.seen(c as u32)) {
                        out.push(g);
                        continue;
                    }
                    let mut g = Glyph { text: text[c as usize].clone(), width: widths[c as usize] as f64, space: c == 32, variant: embed::NONE };
                    if let Some((o, f, e)) = own {
                        o.assign(f, e, c as u32, c as u32, &mut g);
                    }
                    out.push(g);
                }
            }
            Kind::Cid { cmap, text, widths, dw } => {
                let mut i = 0;
                while i < s.len() {
                    let (code, n) = match cmap {
                        Some(m) => m.next_code(&s[i..]),
                        None => {
                            let n = 2.min(s.len() - i);
                            (s[i..i + n].iter().fold(0u32, |a, b| a << 8 | *b as u32), n)
                        }
                    };
                    i += n.max(1);
                    let space = n == 1 && code == 32;
                    if let Some(g) = own.and_then(|o| o.0.seen(code)) {
                        out.push(Glyph { space, ..g });
                        continue;
                    }
                    let cid = cmap.as_ref().map_or(code, |m| m.cid(code));
                    let t = text.get(&code).map_or("", |t| t.as_str()).into();
                    let mut g = Glyph { width: widths.get(&cid).copied().unwrap_or(*dw) as f64, space, text: t, variant: embed::NONE };
                    if let Some((o, f, e)) = own {
                        o.assign(f, e, code, cid, &mut g);
                    }
                    out.push(g);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_styles() {
        assert_eq!(glyph_unicode(b"Aacute"), Some('Á'));
        assert_eq!(glyph_unicode(b"uni20AC"), Some('€'));
        assert_eq!(glyph_unicode(b"u1F600"), Some('😀'));
        assert_eq!(glyph_unicode(b"fi"), Some('ﬁ'));
        assert_eq!(glyph_unicode(b"a.sc"), Some('a'));
        assert_eq!(glyph_unicode(b"g12"), None);
        let s = style_from_name("ABCDEF+TimesNewRomanPS-BoldItalicMT");
        assert!(s.bold && s.italic && s.serif);
        assert_eq!(s.families[0], "Liberation Serif");
        let s = style_from_name("DejaVuSans-Oblique");
        assert!(!s.bold && s.italic && !s.serif);
        assert_eq!(s.families, ["Deja Vu Sans", "DejaVuSans"]);
        let s = style_from_name("BAAAAA+LiberationSerif-Bold");
        assert_eq!(s.families[0], "Liberation Serif");
        assert!(s.bold && s.serif);
        assert!(style_from_name("Courier").fixed);
        assert_eq!(style_from_name("Arial,Bold").families[0], "Liberation Sans");
        assert_eq!(symbol(b'a'), Some('α'));
        assert_eq!(symbol(b'W'), Some('Ω'));
    }

    #[test]
    fn standard_widths() {
        let f = Font::fallback();
        let mut g = vec![];
        f.glyphs(b"Hi ", None, &mut g);
        assert_eq!(g.len(), 3);
        assert!((g[0].width - 0.722).abs() < 1e-3 && g[2].space);
        assert_eq!(&*g[1].text, "i");
    }
}
