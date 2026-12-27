//! Packs the interface translations (`i18n/<lang>.tsv` and `i18n/engine/<lang>.tsv`) for the
//! binary. The Spanish keys are not in it, only a number for each one: `i18n_keys.bin` has
//! where each group of keys starts, the tag of each key and the entry it is (see
//! `src/lang_key.rs`). Each language is the list of its texts, in the order of the entries, a
//! zero after each one: English as it is, the others deflated.
//! The guide and the texts of the templates go on their own (see `whole`).
//! Writes `$OUT_DIR/i18n_tables.rs` with the constants that include them.
//!
//! The program itself is linked by the `rustyoffice` package (crates/rustyoffice).
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

include!("src/lang_key.rs");

/// The two tables of a language; the interface goes last, as its wording wins if a key is in both.
const FOLDERS: [&str; 2] = ["i18n/engine", "i18n"];

/// `\n`, `\t` and `\\` escapes, so a line of the table holds any string.
fn unescape(s: &str) -> String {
    let mut r = String::with_capacity(s.len());
    let mut c = s.chars();
    while let Some(x) = c.next() {
        match (x, if x == '\\' { c.next() } else { None }) {
            ('\\', Some('n')) => r.push('\n'),
            ('\\', Some('t')) => r.push('\t'),
            ('\\', Some(o)) => r.push(o),
            _ => r.push(x),
        }
    }
    r
}
fn entries(f: &Path) -> Vec<(String, String)> {
    println!("cargo:rerun-if-changed={}", f.display());
    let s = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
    s.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split_once('\t').unwrap_or((l, "")))
        .map(|(k, v)| (unescape(k), unescape(v)))
        .collect()
}
fn deflate(b: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(b).expect("deflate");
    z.finish().expect("deflate")
}
/// One text after another, a zero after each one.
fn list<'a>(texts: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut o = vec![];
    for t in texts {
        assert!(!t.contains('\0'), "zero in {t}");
        o.extend_from_slice(t.as_bytes());
        o.push(0);
    }
    o
}

fn main() {
    println!("cargo:rerun-if-changed=i18n");
    println!("cargo:rerun-if-changed=src/lang_key.rs");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let write = |name: &str, b: &[u8]| std::fs::write(out.join(name), b).expect("write");

    // The entries, in the order of the English tables: the languages follow it.
    let (mut keys, mut english, mut at) = (vec![], vec![], HashMap::new());
    for folder in FOLDERS {
        for (k, v) in entries(&Path::new(folder).join("en.tsv")) {
            match at.get(&k) {
                Some(&i) => english[i] = v,
                None => {
                    at.insert(k.clone(), keys.len());
                    keys.push(k);
                    english.push(v);
                }
            }
        }
    }
    let mut order: Vec<(u64, usize)> = keys.iter().enumerate().map(|(i, k)| (key_hash(&[k]), i)).collect();
    order.sort();
    let mut b: Vec<u8> = vec![];
    for g in 0..=1usize << GROUP_BITS {
        let start = order.partition_point(|o| group_and_tag(o.0).0 < g);
        b.extend(u16::try_from(start).expect("fewer than 65536 entries").to_le_bytes());
    }
    for w in order.windows(2) {
        assert!(group_and_tag(w[0].0) != group_and_tag(w[1].0), "same number: {} | {}", keys[w[0].1], keys[w[1].1]);
    }
    order.iter().for_each(|o| b.extend(group_and_tag(o.0).1.to_le_bytes()));
    order.iter().for_each(|o| b.extend((o.1 as u16).to_le_bytes()));
    write("i18n_keys.bin", &b);
    write("i18n-en.txt", &list(english.iter().map(|s| s.as_str())));

    let engine = entries(&Path::new(FOLDERS[0]).join("en.tsv"));
    write("i18n_templates.z", &deflate(&list(engine.iter().map(|e| e.0.as_str()).filter(|k| k.contains("{}")))));

    let mut files: Vec<_> = std::fs::read_dir("i18n").expect("i18n").filter_map(|e| e.ok()).map(|e| e.path()).collect();
    files.sort();
    let mut index = format!("const ENTRIES: usize = {};\nconst PACKED: &[(&str, &[u8])] = &[\n", keys.len());
    for f in files {
        let code = match (f.file_stem().and_then(|s| s.to_str()), f.extension().and_then(|s| s.to_str())) {
            (Some(c), Some("tsv")) if c != "en" => c.to_string(),
            _ => continue,
        };
        // What it lacks is in English; pt-BR only has what differs from pt and leaves it empty.
        let mut texts = if code == "pt-BR" { vec![String::new(); keys.len()] } else { english.clone() };
        for folder in FOLDERS {
            for (k, v) in entries(&Path::new(folder).join(format!("{code}.tsv"))) {
                if let (Some(&i), false) = (at.get(&k), v.is_empty()) {
                    texts[i] = v;
                }
            }
        }
        write(&format!("i18n-{code}.z"), &deflate(&list(texts.iter().map(|s| s.as_str()))));
        index.push_str(&format!("    ({code:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/i18n-{code}.z\"))),\n"));
    }
    write("i18n_tables.rs", (index + "];\n").as_bytes());
    write("guide.z", &whole("guide"));
    write("templates.z", &whole("templates"));
    write("other_names.z", &whole("other_names"));
    write("guide_langs.rs", format!("&{ORDER:?}").as_bytes());
}

/// Each beside those it looks like, as what is in the last 32 KB is written again for next to
/// nothing.
const ORDER: [&str; 12] = ["es", "gl", "pt", "pt-BR", "ca", "it", "fr", "en", "nl", "de", "pl", "eu"];
/// The guide (`i18n/guide/<lang>.txt`), the templates or the other names, without comments: every language one
/// after another in a single stream, a zero between them.
fn whole(folder: &str) -> Vec<u8> {
    let texts = ORDER.map(|code| {
        let f = format!("i18n/{folder}/{code}.txt");
        println!("cargo:rerun-if-changed={f}");
        let s = std::fs::read_to_string(&f).unwrap_or_else(|e| panic!("{f}: {e}"));
        s.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect::<Vec<_>>().join("\n")
    });
    deflate(&list(texts.iter().map(|s| s.as_str())))
}
