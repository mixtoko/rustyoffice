use super::*;

/// Checks one line of Unicode's BidiCharacterTest.txt: code points; direction (0 LTR, 1 RTL,
/// 2 auto); paragraph level; levels (`x` for removed characters); visual order.
fn check(line: &str) -> Result<(), String> {
    let f: Vec<&str> = line.split(';').collect();
    if f.len() < 5 {
        return Ok(());
    }
    let chars: Vec<char> = f[0].split_whitespace().filter_map(|h| u32::from_str_radix(h, 16).ok().and_then(char::from_u32)).collect();
    let dir = match f[1].trim() {
        "0" => Some(0),
        "1" => Some(1),
        _ => None,
    };
    let classes: Vec<BidiClass> = chars.iter().map(|c| c.bidi_class()).collect();
    let (base, mut levels) = resolve(&chars, &classes, dir);
    // L1 on the whole line.
    let mut from: Option<usize> = None;
    for i in 0..chars.len() {
        if matches!(classes[i], S | B) {
            for l in &mut levels[from.unwrap_or(i)..=i] {
                if *l != REMOVED {
                    *l = base;
                }
            }
            from = None;
        } else if trailing_class(classes[i]) {
            from.get_or_insert(i);
        } else {
            from = None;
        }
    }
    if let Some(a) = from {
        for l in &mut levels[a..] {
            if *l != REMOVED {
                *l = base;
            }
        }
    }
    let want_base: u8 = f[2].trim().parse().map_err(|_| "level")?;
    let got: Vec<String> = levels.iter().map(|l| if *l == REMOVED { "x".into() } else { l.to_string() }).collect();
    let want: Vec<&str> = f[3].split_whitespace().collect();
    if base != want_base || got != want {
        return Err(format!("{line}\n  levels {base} {}", got.join(" ")));
    }
    let kept: Vec<usize> = (0..chars.len()).filter(|i| levels[*i] != REMOVED).collect();
    let order: Vec<String> = visual(&kept.iter().map(|i| levels[*i]).collect::<Vec<_>>()).iter().map(|k| kept[*k].to_string()).collect();
    let want: Vec<&str> = f[4].split_whitespace().collect();
    if order != want {
        return Err(format!("{line}\n  order {}", order.join(" ")));
    }
    Ok(())
}

/// A sample of BidiCharacterTest.txt (Unicode 18): numbers, brackets, isolates, embeddings,
/// overrides, marks and their mixtures.
const SAMPLE: &str = include_str!("bidi_sample.txt");

#[test]
fn unicode_sample() {
    let mut n = 0;
    for l in SAMPLE.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        if let Err(e) = check(l) {
            panic!("{e}");
        }
        n += 1;
    }
    assert!(n >= 100, "{n}");
}

/// The whole file, when `BIDI_CHARACTER_TEST` names it.
#[test]
#[ignore]
fn unicode_whole_file() {
    let Ok(p) = std::env::var("BIDI_CHARACTER_TEST") else { return };
    let text = std::fs::read_to_string(p).unwrap();
    let (mut good, mut bad) = (0, vec![]);
    for l in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        match check(l) {
            Ok(()) => good += 1,
            Err(e) => bad.push(e),
        }
    }
    for e in bad.iter().take(20) {
        eprintln!("{e}");
    }
    eprintln!("{good} right, {} wrong", bad.len());
    assert!(bad.is_empty());
}

#[test]
fn fast_scan() {
    assert!(!has_rtl("Hello, world (1-2)"));
    assert!(!has_rtl("Grüße, ñandú, Ελληνικά, Кириллица"));
    assert!(has_rtl("Shalom שלום"));
    assert!(has_rtl("مرحبا"));
    assert!(has_rtl("a\u{200F}b"));
    assert!(has_rtl("a\u{202E}b"));
}

#[test]
fn hebrew_in_latin() {
    let s = "abc אבג def";
    let (base, l) = levels(s, None);
    assert_eq!(base, 0);
    let h = s.find('א').unwrap();
    assert_eq!(l[0], 0);
    assert_eq!(l[h], 1);
    assert_eq!(*l.last().unwrap(), 0);
    // An RTL paragraph with a number: the number is left to right inside it.
    let s = "שלום 123 עולם";
    let (base, l) = levels(s, None);
    assert_eq!(base, 1);
    assert_eq!(l[s.find('1').unwrap()], 2);
    assert_eq!(visual(&[1, 1, 2, 2, 1]), vec![4, 2, 3, 1, 0]);
    assert!(mirror('(') == Some(')') && mirror('a').is_none());
}

#[test]
fn direction_of_the_first_strong_letter() {
    assert!(starts_rtl("123 שלום abc"));
    assert!(!starts_rtl("abc שלום"));
    assert!(!starts_rtl("12 34"));
    assert!(starts_rtl("«مرحبا»"));
}

#[test]
#[ignore]
fn time_of_a_paragraph() {
    let w = ["مرحبا", "بالعالم", "هذا", "نص", "تجريبي", "مع", "أرقام", "2026", "وكلمات", "كثيرة", "(بين", "أقواس)"];
    let t: Vec<&str> = (0..60).map(|k| w[k % w.len()]).collect();
    let s = t.join(" ");
    let i = std::time::Instant::now();
    for _ in 0..3000 {
        std::hint::black_box(levels(&s, Some(true)));
    }
    println!("{} bytes: {:?} per paragraph", s.len(), i.elapsed() / 3000);
    let i = std::time::Instant::now();
    for _ in 0..3000 {
        std::hint::black_box(s.chars().map(class).collect::<Vec<_>>());
    }
    println!("classes alone: {:?}", i.elapsed() / 3000);
}

/// The cursor and the selection of a line with both directions go where its letters are.
#[test]
fn places_in_a_mixed_line() {
    let mut f = crate::Fonts::default();
    let face = f.find("Carlito", false, false);
    let s = "abc שלום def";
    let l = f.shape_line(&face, s, None);
    let (a, b) = (s.find('ש').unwrap(), s.find(" def").unwrap());
    // The first Hebrew letter is the one on the right.
    assert!(l.x_of(a) > l.x_of(a + 2) && l.x_of(a + 2) > l.x_of(3));
    let v = l.spans(a, b);
    assert_eq!(v.len(), 1);
    assert!(v[0].0 > l.x_of(3) - 1e-3 && v[0].1 > v[0].0);
    // From the middle of one word to the middle of the other, two pieces.
    assert_eq!(l.spans(a + 4, b + 2).len(), 2);
    assert_eq!(l.byte_at(0.), 0);
    assert_eq!(l.byte_at(l.width), s.len());
    let near = l.byte_at((l.x_of(a) + l.x_of(a + 2)) / 2. - 0.01);
    assert!(near == a || near == a + 2);
}
