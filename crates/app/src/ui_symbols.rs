//! Guard: every character the interface writes must be in the bundled fonts (Carlito or the
//! symbol font). Any other one sends the app to fontconfig, which delays the first frame by
//! 10 to 20 ms. Document text may use any character: that goes through fallback fonts lazily.

/// Invisible characters the app handles itself; they are never drawn.
fn invisible(c: char) -> bool {
    c.is_control() || c.is_whitespace() || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

/// String and char literals of Rust source, with `\u{…}` escapes resolved. Comments are skipped.
fn literals(s: &str) -> Vec<String> {
    let b: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    let read = |i: &mut usize, end: char, raw: usize| -> String {
        let mut t = String::new();
        while *i < b.len() {
            let c = b[*i];
            if raw == 0 && c == '\\' && *i + 1 < b.len() {
                if b[*i + 1] == 'u' && b.get(*i + 2) == Some(&'{') {
                    let f = (*i + 3..b.len()).find(|&k| b[k] == '}').unwrap_or(b.len() - 1);
                    let h: String = b[*i + 3..f].iter().collect();
                    t.extend(u32::from_str_radix(&h, 16).ok().and_then(char::from_u32));
                    *i = f + 1;
                } else {
                    *i += 2;
                }
                continue;
            }
            if c == end && (raw == 0 || b[*i + 1..].iter().take(raw - 1).all(|&h| h == '#') && b.len() >= *i + raw) {
                *i += raw.max(1);
                return t;
            }
            t.push(c);
            *i += 1;
        }
        t
    };
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                i += 1;
            }
            i += 2;
        } else if c == 'r' && (next == Some('"') || next == Some('#')) && !b.get(i.wrapping_sub(1)).is_some_and(|p| p.is_alphanumeric() || *p == '_') {
            let mut k = i + 1;
            while b.get(k) == Some(&'#') {
                k += 1;
            }
            if b.get(k) == Some(&'"') {
                let n = k - i - 1;
                i = k + 1;
                out.push(read(&mut i, '"', n + 1));
            } else {
                i += 1;
            }
        } else if c == '"' {
            i += 1;
            out.push(read(&mut i, '"', 0));
        } else if c == '\'' {
            // A char literal, not a lifetime: 'x' or '\…'.
            if next == Some('\\') || b.get(i + 2) == Some(&'\'') {
                i += 1;
                out.push(read(&mut i, '\'', 0));
            } else {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

#[test]
fn ui_without_fontconfig() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut pending_items = vec![root];
    let mut bad = std::collections::BTreeMap::<char, std::collections::BTreeSet<String>>::new();
    let mut seen = 0;
    while let Some(d) = pending_items.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                pending_items.push(p);
                continue;
            }
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            // Tests, and this file, which names the characters it allows.
            if !name.ends_with(".rs") || name.starts_with("tests") || name.ends_with("_tests.rs") || name == "ui_symbols.rs" {
                continue;
            }
            let s = std::fs::read_to_string(&p).unwrap();
            // Unit tests usually close the file and may use any text.
            let s = s.split("\n#[cfg(test)]").next().unwrap_or_default();
            seen += 1;
            for l in literals(s) {
                for c in l.chars().filter(|c| !c.is_ascii() && !invisible(*c) && !render::fonts::no_fallback(*c)) {
                    bad.entry(c).or_default().insert(name.clone());
                }
            }
        }
    }
    assert!(seen > 50, "no source files found");
    // The translations are interface text too.
    for e in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("i18n")).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with(".tsv") {
            let t = std::fs::read_to_string(e.path()).unwrap();
            for c in t.chars().filter(|c| !c.is_ascii() && !invisible(*c) && !render::fonts::no_fallback(*c)) {
                bad.entry(c).or_default().insert(name.clone());
            }
        }
    }
    let list: Vec<String> = bad.iter().map(|(c, f)| format!("{c:?} U+{:04X} in {f:?}", *c as u32)).collect();
    assert!(list.is_empty(), "characters the bundled fonts lack (add them to tools/symbols.py or use another one):\n{}", list.join("\n"));
}

#[test]
fn reads_literals() {
    let v = literals("let a = \"x▾\"; // \"no ✓\"\nlet b = '✓'; fn f<'a>(x: &'a str) {} let r = r#\"q\"u\"#; let e = \"\\u{2610}\\\"\";");
    // Escapes other than \u{…} are ASCII and dropped.
    assert_eq!(v, vec!["x▾", "✓", "q\"u", "☐"]);
}
