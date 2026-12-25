use crate::edit::{Axis2, Editor};
use crate::stylize::Restyle;
use crate::{Range, Workbook};

fn open(b: &[u8]) -> (Workbook, Editor) {
    let mut l = crate::csv::read(crate::csv::decode(b.to_vec()), "a".into());
    let mut e = Editor::new(b.to_vec(), true).unwrap();
    e.to_excel(&mut l).unwrap();
    (l, e)
}
fn r(a: &str) -> Range {
    let (a, b) = a.split_once(':').unwrap_or((a, a));
    let (a, b) = (crate::cell_ref(a).unwrap(), crate::cell_ref(b).unwrap());
    Range { f0: a.0, c0: a.1, f1: b.0, c1: b.1 }
}
fn text(l: &Workbook, e: &Editor) -> String {
    String::from_utf8(e.csv_bytes(l).unwrap()).unwrap()
}
const BANK: &str = "\"Fecha\";Concepto;Importe\r\n\"05/01/2026\";\"Luz\";-1.234,50\r\n3/2/2026;  Agua ;+20\r\n01/01/2026;\"Nómina; enero\";1500,00\r\n";

/// Rows and columns that move take their letters with them: quotes, spaces and signs that a value does not keep.
#[test]
fn letters_follow_their_rows_and_columns() {
    let lines: Vec<&str> = BANK.split_inclusive("\r\n").collect();
    let (mut l, mut e) = open(BANK.as_bytes());
    e.insert(&mut l, 0, Axis2::Rows, 1, 2).unwrap();
    assert_eq!(text(&l, &e), format!("{};;\r\n;;\r\n{}{}{}", lines[0], lines[1], lines[2], lines[3]));
    e.write(&mut l, 0, vec![(1, 1, "Gas".into())]).unwrap();
    assert_eq!(text(&l, &e), format!("{};Gas;\r\n;;\r\n{}{}{}", lines[0], lines[1], lines[2], lines[3]));
    while e.undo(&mut l, false).is_some() {}
    assert_eq!(text(&l, &e), BANK);
    e.insert(&mut l, 0, Axis2::Rows, 1, -1).unwrap();
    assert_eq!(text(&l, &e), format!("{}{}{}", lines[0], lines[2], lines[3]));
    e.undo(&mut l, false);
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    e.write(&mut l, 0, vec![(0, 1, "Tipo".into()), (2, 1, "casa".into())]).unwrap();
    assert_eq!(text(&l, &e), "\"Fecha\";Tipo;Concepto;Importe\r\n\"05/01/2026\";;\"Luz\";-1.234,50\r\n3/2/2026;casa;  Agua ;+20\r\n01/01/2026;;\"Nómina; enero\";1500,00\r\n");
    e.insert(&mut l, 0, Axis2::Columns, 0, -1).unwrap();
    assert_eq!(text(&l, &e), "\"Tipo\";Concepto;Importe\r\n;\"Luz\";-1.234,50\r\ncasa;  Agua ;+20\r\n;\"Nómina; enero\";1500,00\r\n");
}
#[test]
fn letters_follow_a_sorted_list() {
    let (mut l, mut e) = open(BANK.trim_end().as_bytes());
    e.sort_by(&mut l, 0, r("A1:C4"), &[(0, false)], true).unwrap();
    assert_eq!(text(&l, &e), "\"Fecha\";Concepto;Importe\r\n01/01/2026;\"Nómina; enero\";1500,00\r\n\"05/01/2026\";\"Luz\";-1.234,50\r\n3/2/2026;  Agua ;+20");
    // And one changed after it is a line like the others.
    e.write(&mut l, 0, vec![(2, 1, "Electricidad".into())]).unwrap();
    assert!(text(&l, &e).contains("\r\n\"05/01/2026\";\"Electricidad\";-1.234,50\r\n3/2/2026;  Agua ;+20"));
}
/// Every line has as many fields as before the change did, whatever is added.
#[test]
fn lines_stay_even() {
    let (mut l, mut e) = open(b"a,b\n1,2\n3,4\n");
    e.write(&mut l, 0, vec![(1, 2, "x".into()), (3, 0, "5".into())]).unwrap();
    assert_eq!(text(&l, &e), "a,b,\n1,2,x\n3,4,\n5,,\n");
    let (mut l, mut e) = open(b"title\n\na,b\n1,2\n");
    e.write(&mut l, 0, vec![(3, 2, "x".into())]).unwrap();
    assert_eq!(text(&l, &e), "title\n\na,b\n1,2,x\n");
    let (mut l, mut e) = open(b"a,b,\n1,2,\n");
    e.write(&mut l, 0, vec![(0, 0, "c".into())]).unwrap();
    assert_eq!(text(&l, &e), "c,b,\n1,2,\n");
}
/// What is new is written as the rest: all between quotes, if it all was.
#[test]
fn quotes_as_in_the_rest() {
    let (mut l, mut e) = open(b"\"a\",\"b\"\n\"1\",\"x\"\n");
    e.write(&mut l, 0, vec![(2, 0, "7".into()), (2, 1, "y".into())]).unwrap();
    assert_eq!(text(&l, &e), "\"a\",\"b\"\n\"1\",\"x\"\n\"7\",\"y\"\n");
}
/// A date or an amount shown in another way is written as it is seen, without losing figures.
#[test]
fn another_format_is_written() {
    let (mut l, mut e) = open(b"f;n\n05/01/2026;3,5\n06/01/2026;3,75\n");
    e.style(&mut l, 0, r("A2:A3"), &|_, _| vec![Restyle::Format("yyyy\\-mm\\-dd".into())]).unwrap();
    assert_eq!(text(&l, &e), "f;n\n2026-01-05;3,5\n2026-01-06;3,75\n");
    e.style(&mut l, 0, r("B2"), &|_, _| vec![Restyle::Format("0.00".into())]).unwrap();
    e.style(&mut l, 0, r("B3"), &|_, _| vec![Restyle::Format("0".into())]).unwrap();
    assert_eq!(text(&l, &e), "f;n\n2026-01-05;3,50\n2026-01-06;3,75\n");
}
/// Any order and any change: reading what was written gives what the sheet has.
#[test]
fn what_is_written_reads_back() {
    let mut n = 11u64;
    let mut rnd = move |k: u64| {
        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (n >> 33) % k
    };
    for _ in 0..150 {
        let src: String = (0..rnd(9)).map(|_| (0..1 + rnd(4)).map(|_| ["", "1", "x", "\"q\"\"\"", "2,50", " z", "\"\"", "05/01/2026"][rnd(8) as usize]).collect::<Vec<_>>().join(";") + if rnd(9) == 0 { "\r\n" } else { "\n" }).collect();
        let src = format!("a;b;c\n{src}");
        let (mut l, mut e) = open(src.as_bytes());
        assert_eq!(text(&l, &e), src);
        for _ in 0..rnd(4) {
            let (at, axis) = (rnd(4) as u32, if rnd(2) == 0 { Axis2::Rows } else { Axis2::Columns });
            let _ = match rnd(4) {
                0 => e.insert(&mut l, 0, axis, at, 1),
                1 => e.insert(&mut l, 0, axis, at, -1),
                2 => e.write(&mut l, 0, vec![(rnd(8) as u32, at, ["", "7", "w;", "1,25"][rnd(4) as usize].into())]),
                _ => e.sort_by(&mut l, 0, r("A1:D9"), &[(at, rnd(2) == 0)], true),
            };
        }
        let out = text(&l, &e);
        let again = crate::csv::read_with(format!("sep=;\n{out}"), "a".into(), false);
        for f in 0..14 {
            for c in 0..6 {
                assert_eq!(again.visible(&again.sheets[0], f, c).trim(), l.visible(&l.sheets[0], f, c).trim(), "{f},{c} of {src:?} -> {out:?}");
            }
        }
    }
}
/// CSV=/path/file.csv cargo test --release -p spreadsheet time_csv -- --ignored --nocapture
#[test]
#[ignore]
fn time_csv() {
    let b = std::fs::read(std::env::var("CSV").unwrap()).unwrap();
    let mut t = std::time::Instant::now();
    let mut lap = |what: &str| {
        eprintln!("{what}: {:?}", t.elapsed());
        t = std::time::Instant::now();
    };
    let mut l = crate::csv::read(crate::csv::decode(b.clone()), "a".into());
    lap("read");
    let mut e = Editor::new(b, true).unwrap();
    e.to_excel(&mut l).unwrap();
    lap("edit");
    e.csv_bytes(&l).unwrap();
    lap("write as it was");
    let v = e.insert(&mut l, 0, Axis2::Rows, 1, 1);
    lap(&format!("insert a row {v:?}"));
    e.csv_bytes(&l).unwrap();
    lap("write");
    let v = e.insert(&mut l, 0, Axis2::Columns, 1, 1);
    lap(&format!("insert a column {v:?}"));
    e.csv_bytes(&l).unwrap();
    lap("write");
    let all = Range { f0: 0, c0: 0, f1: l.sheets[0].used.0 - 1, c1: l.sheets[0].used.1 - 1 };
    let v = e.sort_by(&mut l, 0, all, &[(4, true)], true);
    lap(&format!("sort {v:?}"));
    e.csv_bytes(&l).unwrap();
    lap("write");
    e.bytes(&l).unwrap();
    lap("xlsx");
}

#[test]
fn a_plus_before_an_amount() {
    let v = |t: &str| crate::csv_values::value(t, b',').map(|x| x.0);
    assert_eq!((v("+1.250,50"), v("+3,20 €"), v("+34600111222"), v("+5"), v("+1/2/2026")), (Some(1250.5), Some(3.2), None, None, None));
}

/// With a single column no separator is written, and one inside the text would be taken for it.
#[test]
fn a_single_column_keeps_the_signs_that_separate() {
    let (mut l, mut e) = open(b"a\r\nb\r\n");
    e.write(&mut l, 0, vec![(0, 0, "x, y".into()), (1, 0, "z;".into())]).unwrap();
    assert_eq!(text(&l, &e), "\"x, y\"\r\n\"z;\"\r\n");
    let other = crate::csv::read(crate::csv::decode(crate::csv::export(&l, 0)), "a".into());
    assert_eq!([0, 1].map(|f| other.visible(&other.sheets[0], f, 0)), ["x, y", "z;"]);
}

/// Every line as wide as the last cell would be 17,000 million fields.
#[test]
fn a_cell_at_the_far_corner_does_not_fill_the_file() {
    let (mut l, mut e) = open(b"a;b\r\nc;d\r\n");
    e.write(&mut l, 0, vec![(crate::MAX_ROWS - 1, crate::MAX_COLS - 1, "x".into())]).unwrap();
    let b = e.csv_bytes(&l).unwrap();
    assert!(b.len() < 4_000_000, "{}", b.len());
    assert!(b.starts_with(b"a;b\r\nc;d\r\n") && b.ends_with(b";x\r\n"));
}

/// Small amounts have the format of the large ones of the file, and keep their letters.
#[test]
fn small_amounts_group_as_the_large_ones() {
    let shows = |b: &str| {
        let (mut l, mut e) = open(b.as_bytes());
        assert_eq!(text(&l, &e), b);
        e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
        let blank = b.lines().next().unwrap().replace(|c| c != ';', "");
        assert_eq!(text(&l, &e), format!("{blank}\n{b}"));
        e.write(&mut l, 0, vec![(1, 2, "=A2*10".into())]).unwrap();
        l.visible(&l.sheets[0], 1, 2)
    };
    assert_eq!(shows("+581,87 €;a\n1.250,50 €;b\n"), "5.818,70 €");
    // Nothing is grouped in this one, or not always.
    assert_eq!(shows("+581,87 €;a\n1250,50 €;b\n"), "5818,70 €");
    assert_eq!(shows("581,87 €;a\n1250,50 €;b\n1.250,50 €;c\n"), "5818,70 €");
}

/// A copy as CSV keeps the spaces of the texts too.
#[test]
fn a_copy_keeps_the_spaces_of_texts() {
    let (l, _) = open(b" a ;1,50 \r\n");
    let o = crate::csv::Output { sep: b';', ..Default::default() };
    assert_eq!(String::from_utf8(crate::csv::export_with(&l, 0, &o)).unwrap(), "\u{feff}\" a \";1,50\r\n");
}

/// A copy as CSV has as many fields in every line, the empty ones too.
#[test]
fn a_copy_has_even_lines() {
    let (mut l, mut e) = open(b"a;b;c\n1\n\n;2\n");
    let o = crate::csv::Output { sep: b';', ..Default::default() };
    let copy = |l: &Workbook| String::from_utf8(crate::csv::export_with(l, 0, &o)).unwrap();
    assert_eq!(copy(&l), "\u{feff}a;b;c\r\n1;;\r\n;;\r\n;2;\r\n");
    // Unless one lost cell would fill the file with them.
    e.write(&mut l, 0, vec![(crate::MAX_ROWS - 1, crate::MAX_COLS - 1, "x".into())]).unwrap();
    let b = copy(&l);
    assert!(b.len() < 4_000_000 && b.starts_with("\u{feff}a;b;c\r\n1\r\n\r\n;2\r\n"));
}
/// The opened file keeps the empty fields each line ended with, also in the lines that change.
#[test]
fn empty_fields_at_the_end_stay() {
    let src = "a;b;;\n1;;;\n2;x\n;;;;\n3;;\n;;\n";
    let (mut l, mut e) = open(src.as_bytes());
    assert_eq!(text(&l, &e), src);
    e.write(&mut l, 0, vec![(1, 0, "7".into()), (4, 0, "8".into())]).unwrap();
    assert_eq!(text(&l, &e), "a;b;;\n7;;;\n2;x\n;;;;\n8;;\n;;\n");
    while e.undo(&mut l, false).is_some() {}
    e.sort_by(&mut l, 0, r("A2:B5"), &[(0, true)], false).unwrap();
    assert!(text(&l, &e).starts_with("a;b;;\n3;;\n2;x\n1;;;\n"), "{}", text(&l, &e));
}
/// A file of an old program goes on with its letters, unless what is typed does not fit in them
/// or nothing says any more which they are.
#[test]
fn letters_of_dos_stay() {
    let (mut l, mut e) = open(b"a\xA4o;caf\x82\n1;2\n");
    e.write(&mut l, 0, vec![(1, 0, "ESPAÑA".into())]).unwrap();
    assert_eq!(e.csv_bytes(&l).unwrap(), b"a\xA4o;caf\x82\nESPA\xA5A;2\n");
    e.write(&mut l, 0, vec![(1, 1, "5 €".into())]).unwrap();
    assert_eq!(text(&l, &e), "\u{feff}año;café\nESPAÑA;5 €\n");
    e.write(&mut l, 0, vec![(0, 0, "x".into()), (1, 0, "y".into()), (1, 1, "z".into())]).unwrap();
    assert_eq!(text(&l, &e), "\u{feff}x;café\ny;z\n");
}
/// The longest text that fits in a cell, also in a column of texts.
#[test]
fn the_longest_text_is_imported() {
    use crate::csv::{detect, import, ColumnKind};
    let t = "a".repeat(32_767);
    let mut o = detect(t.as_bytes()).0;
    for kinds in [vec![], vec![ColumnKind::Text], vec![ColumnKind::Date(0)]] {
        o.kinds = kinds;
        let (l, mut e) = import(t.as_bytes(), &o, "a").unwrap();
        assert_eq!(l.visible(&l.sheets[0], 0, 0).len(), 32_767);
        e.bytes(&l).unwrap();
        assert!(import(format!("{t}a").as_bytes(), &o, "a").is_err());
    }
}

/// Whatever a file is like, changing a cell only changes its letters.
#[test]
fn only_the_cell_changes() {
    let bodies: [&[&str]; 10] = [
        &["name", "ann", "bob"],
        &["a,b", "ann,2", "bob,3"],
        &["a;b;", "ann;2;", "bob;3;"],
        &["\"name\",\"n\"", "\"ann\",\"2\"", "\"bob\",\"3\""],
        &["\"name\",n", "\"ann\",2", "\"bob\",3.50"],
        &["name|n", "ann|2", "", "bob|3"],
        &["sep=;", "a;b", "ann;2", "bob;3"],
        &["a\tb", "ann\t2", "bob\t\"x\ty\""],
        &["n", "ann", "1,5", "2,5"],
        &["note", "ann", "Yes, of course", "No", "Well, yes, no"],
    ];
    for body in bodies {
        for brk in ["\n", "\r\n", "\r"] {
            for end in ["", brk, &brk.repeat(3)] {
                for code in 0..4 {
                    let t = body.join(brk) + end;
                    // A letter that is not ASCII, so that its encoding is seen.
                    let t = t.replace("bob", "bób");
                    if code == 3 && !t.contains('ó') {
                        continue;
                    }
                    let bytes = |t: &str| -> Vec<u8> {
                        match code {
                            0 => t.as_bytes().to_vec(),
                            1 => [b"\xef\xbb\xbf", t.as_bytes()].concat(),
                            2 => std::iter::once(0xFEFFu16).chain(t.encode_utf16()).flat_map(u16::to_le_bytes).collect(),
                            _ => t.chars().map(|c| c as u32 as u8).collect(),
                        }
                    };
                    let b = bytes(&t);
                    let tabs = body[0].contains('\t');
                    let mut l = crate::csv::read_with(crate::csv::decode(b.clone()), "a".into(), tabs);
                    let mut e = Editor::from_csv(b.clone(), tabs);
                    e.to_excel(&mut l).unwrap();
                    assert_eq!(e.csv_bytes(&l).unwrap(), b, "{t:?}");
                    assert_eq!(l.visible(&l.sheets[0], 1, 0), "ann", "{t:?}");
                    e.write(&mut l, 0, vec![(1, 0, "zoe".into())]).unwrap();
                    assert_eq!(e.csv_bytes(&l).unwrap(), bytes(&t.replace("ann", "zoe")), "{t:?} {code}");
                    // Taken away, only its line is shorter.
                    e.write(&mut l, 0, vec![(1, 0, String::new())]).unwrap();
                    let empty = t.replace("\"ann\"", "ann").replace("ann", "");
                    assert_eq!(e.csv_bytes(&l).unwrap(), bytes(&empty), "{t:?} {code}");
                }
            }
        }
    }
}
/// What is added at the end ends as the last line did, and is quoted as the other texts.
#[test]
fn a_line_added_at_the_end() {
    for (src, out) in [("a\nb", "a\nb\nx"), ("a\r\nb\r\n", "a\r\nb\r\nx\r\n"), ("\"a\",1\n\"b\",2", "\"a\",1\n\"b\",2\n\"x\","), ("a\rb\r", "a\rb\rx\r")] {
        let (mut l, mut e) = open(src.as_bytes());
        e.write(&mut l, 0, vec![(2, 0, "x".into())]).unwrap();
        assert_eq!(text(&l, &e), out);
    }
}
/// The commas of the only column there is are not separators, and those of a list under a title are.
#[test]
fn commas_of_a_single_column() {
    use crate::csv::detect;
    let asks = |t: &str| {
        let (o, doubt) = detect(t.as_bytes());
        (o.sep, doubt)
    };
    assert_eq!(asks("price\n1,5\n2\n-1.250,75 €\n"), (b';', false));
    assert_eq!(asks("note\nYes, of course\nNo\nWell, yes, no\n"), (b';', false));
    assert_eq!(asks("report\n\na, b\nc, d\n"), (b',', true));
    assert_eq!(asks("report\na,b\nc,d\n"), (b',', true));
    assert_eq!(asks("note\n\"x\",1\n"), (b',', true));
}
/// Read with the dialog and saved as a CSV, it goes on as it was.
#[test]
fn an_imported_one_goes_on_as_it_was() {
    use crate::csv::{detect, import, ColumnKind, Encoding};
    let changed = |b: &[u8], o: &crate::csv::Options| {
        let (mut l, mut e) = import(b, o, "a").unwrap();
        assert!(e.undo(&mut l, false).is_none());
        e.write(&mut l, 0, vec![(2, 0, "zoe".into())]).unwrap();
        e.goes_on_as_csv(o.sep == b'\t').then(|| e.csv_bytes(&l).unwrap())
    };
    let t = "report\nann,\"1\"\nbob,2.50";
    let (o, doubt) = detect(t.as_bytes());
    assert!(doubt);
    assert_eq!(changed(t.as_bytes(), &o).unwrap(), t.replace("bob", "zoe").as_bytes());
    let marked = [b"\xef\xbb\xbf", t.replace('\n', "\r\n").as_bytes()].concat();
    let out = changed(&marked, &detect(&marked).0).unwrap();
    assert_eq!(out, [b"\xef\xbb\xbf", t.replace("bob", "zoe").replace('\n', "\r\n").as_bytes()].concat());
    // In the encoding that was chosen, if it is read back the same.
    let old = b"a\xf1o;1\nx;2\nbob;3\n";
    let o = crate::csv::Options { code: Encoding::Iso885915, ..detect(old).0 };
    assert_eq!(changed(old, &o).unwrap(), b"a\xf1o;1\nx;2\nzoe;3\n");
    // With lines or columns left out, it is another file.
    assert!(changed(t.as_bytes(), &crate::csv::Options { from: 1, ..o.clone() }).is_none());
    assert!(changed(t.as_bytes(), &crate::csv::Options { kinds: vec![ColumnKind::Standard, ColumnKind::Hide], ..o.clone() }).is_none());
    assert!(changed(t.as_bytes(), &crate::csv::Options { cuts: Some(vec![2]), ..o }).is_none());
}
/// Left with a single column, it is saved as such, and again after opening it.
#[test]
fn down_to_a_single_column() {
    for (file, want) in [("a,b\n1,2\n3,4\n", "a\n1\n3\n"), ("a;b\r\n1;2\r\n3;4\r\n", "a\r\n1\r\n3\r\n"), ("a,b,\n1,2,\n3,4,\n", "a,\n1,\n3,\n")] {
        for clear in [false, true] {
            let (mut l, mut e) = open(file.as_bytes());
            if clear {
                e.write(&mut l, 0, (0..3).map(|f| (f, 1, String::new())).collect()).unwrap();
            } else {
                e.insert(&mut l, 0, Axis2::Columns, 1, -1).unwrap();
            }
            let saved = text(&l, &e);
            let (mut l, mut e) = open(saved.as_bytes());
            e.write(&mut l, 0, vec![(1, 0, "9".into())]).unwrap();
            assert_eq!((saved.as_str(), text(&l, &e)), (want, want.replace('1', "9")), "{file:?} {clear}");
        }
    }
}
