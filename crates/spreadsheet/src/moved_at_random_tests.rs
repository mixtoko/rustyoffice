//! Many workbooks with a bit of everything, changed at random: the cells that are not read again after a
//! change have to be the ones of the package. `in_place::check` compares them after each one; here the
//! file, what is undone and what is redone are compared too.
use crate::edit::{Axis2, Editor};
use crate::{Kind, Range, Sheet, Workbook};
use ooxml::Package;
use std::fmt::Write as _;

pub(crate) struct Dice(pub u64);
impl Dice {
    pub(crate) fn roll(&mut self, k: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % k
    }
    pub(crate) fn one<'a>(&mut self, v: &[&'a str]) -> &'a str {
        v[self.roll(v.len())]
    }
}
const FORMULAS: [&str; 26] = [
    "A1+1", "SUM(A1:C4)", "$B$3*2", "SUM(Dos!A1:B9)", "Dos!C2&amp;\"A1\"", "'Tres hojas'!B4", "SUM(A:A)", "SUM($2:3)", "IF(A2&gt;1,\"sí\",B5)", "Total*2", "INDEX(A1:D9,2,2)", "ROW()", "ROW(B4)", "COLUMN(C1)", "OFFSET(A1,1,1)",
    "SUM(Uno:Dos!A2)", "Uno!A3:B5 Uno!B2:B9", "NOPE(A4)", "SUM(A1:C4,B7)", "#REF!+1", "A3:A3", "COUNTIF(A1:A9,\"&gt;2\")", "Uno!$A$2", "SUM(C4:A1)", "LEN(\"B2\")+D$7", "1E3+B2",
];
/// They fill several cells, and nearly always have an error in the first one: they are tried again when they are read.
const ARRAYS: [&str; 5] = ["=A1:A3*\"x\"", "=A1:B3/(A1:B3-1)*NOPE(A4)", "=SI.ERROR(A1:A4/0;B1:B2)", "=1/A1:A4", "=A2:B6/A1"];
fn sheet(d: &mut Dice, shape: usize) -> String {
    let mut s = String::from("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">");
    if d.roll(3) == 0 {
        s += "<sheetPr><outlinePr summaryBelow=\"0\"/></sheetPr>";
    }
    if d.roll(3) == 0 {
        s += "<sheetViews><sheetView workbookViewId=\"0\"><pane xSplit=\"1\" ySplit=\"2\" topLeftCell=\"B3\" state=\"frozen\"/></sheetView></sheetViews>";
    }
    s += d.one(&["<sheetFormatPr defaultRowHeight=\"15\"/>", "<sheetFormatPr defaultRowHeight=\"18\" customHeight=\"1\"/>", "", "<sheetFormatPr defaultRowHeight=\"15\" zeroHeight=\"1\"/>"][..if shape % 9 == 0 { 4 } else { 3 }]);
    if d.roll(2) == 0 {
        s += "<cols><col min=\"2\" max=\"3\" width=\"7\" customWidth=\"1\"/><col min=\"5\" max=\"6\" width=\"12\" style=\"2\" outlineLevel=\"1\" customWidth=\"1\"/></cols>";
    }
    s += "<sheetData>";
    let rows = 6 + d.roll(9);
    let shared = d.roll(4) == 0;
    // Where an array goes, so that nothing else is written there.
    let array = (d.roll(4) == 0).then(|| (3 + d.roll(4), 4));
    let cached = d.roll(5) > 0;
    let mut base = None;
    for f in 1..=rows {
        if d.roll(8) == 0 {
            continue;
        }
        let _ = write!(s, "<row r=\"{f}\"");
        s += match d.roll(12) {
            0 => " ht=\"31.5\" customHeight=\"1\"",
            1 => " hidden=\"1\"",
            2 | 3 => " outlineLevel=\"1\"",
            4 => " outlineLevel=\"2\" hidden=\"1\" ht=\"22\"",
            5 => " s=\"1\" customFormat=\"1\"",
            6 => " collapsed=\"1\" spans=\"1:7\"",
            7 => " ht=\"26\"",
            _ => "",
        };
        s += ">";
        // Now and then as other programs write it.
        let odd = d.roll(12) == 0;
        for c in 0..7 {
            let a = format!("{}{f}", (b'A' + c as u8) as char);
            if let Some((af, ac)) = array {
                if f == af && (c == ac || c == ac + 1) {
                    s += &if c == ac { format!("<c r=\"{a}\"><f t=\"array\" ref=\"{a}:F{f}\">A1:B1*2</f><v>2</v></c>") } else { format!("<c r=\"{a}\"><v>4</v></c>") };
                    continue;
                }
            }
            if shared && c == 6 && f > 1 {
                let v = if cached { "<v>3</v>" } else { "" };
                s += &if *base.get_or_insert(f) == f { format!("<c r=\"{a}\"><f t=\"shared\" ref=\"{a}:G{rows}\" si=\"0\">A{f}+$B$2+Dos!A1</f>{v}</c>") } else { format!("<c r=\"{a}\"><f t=\"shared\" si=\"0\"/>{v}</c>") };
                continue;
            }
            let k = d.roll(24);
            let style = ["", " s=\"1\"", " s=\"2\"", " s=\"3\""][d.roll(12).min(3)];
            let place = if odd { format!("{style} r=\"{a}\"") } else { format!(" r=\"{a}\"{style}") };
            s += &match k {
                0..=4 => format!("<c{place}><v>{}</v></c>", d.roll(90)),
                5 | 6 => format!("<c{place} t=\"s\"><v>{}</v></c>", d.roll(4)),
                7 => format!("<c{place} t=\"inlineStr\"><is><t>r=\"A1\" &lt;f> {}</t></is></c>", d.roll(9)),
                8 => format!("<c{place} t=\"inlineStr\"><is><r><rPr><b/></rPr><t>gor</t></r><r><t>do</t></r></is></c>"),
                9 => format!("<c{place} t=\"b\"><v>1</v></c>"),
                10 => format!("<c{place} t=\"e\"><v>#N/A</v></c>"),
                11 | 12 => format!("<c{place}/>"),
                13..=16 => {
                    let t = d.one(&FORMULAS);
                    if cached || d.roll(2) == 0 { format!("<c{place}><f>{t}</f><v>7</v></c>") } else { format!("<c{place}><f>{t}</f></c>") }
                }
                _ => String::new(),
            };
        }
        s += "</row>";
    }
    s += "</sheetData>";
    let any = |d: &mut Dice| {
        let (f, c) = (1 + d.roll(8), d.roll(5));
        format!("{}{f}:{}{}", (b'A' + c as u8) as char, (b'A' + (c + d.roll(3)) as u8) as char, f + d.roll(4))
    };
    if d.roll(3) == 0 {
        s += "<autoFilter ref=\"A2:C9\"/>";
    }
    if d.roll(3) == 0 && array.is_none() {
        let r = any(d);
        if r.split(':').next() != r.split(':').nth(1) {
            let _ = write!(s, "<mergeCells count=\"1\"><mergeCell ref=\"{r}\"/></mergeCells>");
        }
    }
    if d.roll(3) == 0 {
        let (r, t) = (any(d), d.one(&FORMULAS));
        let _ = write!(s, "<conditionalFormatting sqref=\"{r} F2\"><cfRule type=\"expression\" priority=\"1\"><formula>{t}</formula></cfRule></conditionalFormatting>");
    }
    if d.roll(3) == 0 {
        let r = any(d);
        let _ = write!(s, "<dataValidations count=\"1\"><dataValidation type=\"list\" sqref=\"{r}\"><formula1>Dos!$A$1:$A$4</formula1></dataValidation></dataValidations>");
    }
    if d.roll(3) == 0 {
        let _ = write!(s, "<hyperlinks><hyperlink ref=\"B3\" location=\"'Tres hojas'!A2\"/><hyperlink ref=\"{}\" location=\"Dos!A1\"/></hyperlinks>", any(d));
    }
    s + "</worksheet>"
}
pub(crate) fn book(d: &mut Dice, shape: usize) -> Vec<u8> {
    let b = crate::blank::template("H").write().unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    e.rename(&mut l, 0, "Uno").unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    e.rename(&mut l, 1, "Dos").unwrap();
    e.add_sheet(&mut l, 1).unwrap();
    e.rename(&mut l, 2, "Tres hojas").unwrap();
    e.define_name(&mut l, None, "Total", None, "Uno!$A$2:$A$6").unwrap();
    let parts = e.parts.clone();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    for p in &parts {
        q.set(p, sheet(d, shape).into_bytes());
    }
    q.set("xl/sharedStrings.xml", b"<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><si><t>uno</t></si><si><t>dos palabras que no caben en su columna</t></si><si><r><rPr><b/></rPr><t>ne</t></r><r><t>gra</t></r></si><si><t>=A1</t></si></sst>".to_vec());
    ooxml::parts::add_relationship(&mut q, "xl/workbook.xml", "xl/sharedStrings.xml", "sharedStrings").unwrap();
    let styles = String::from_utf8(q.part("xl/styles.xml").unwrap()).unwrap();
    let (a, b) = (styles.find("<cellXfs").unwrap(), styles.find("</cellXfs>").unwrap());
    let xf = "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"";
    let more = format!("<cellXfs count=\"4\">{xf}/>{xf} applyAlignment=\"1\"><alignment wrapText=\"1\"/></xf><xf numFmtId=\"4\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/><xf numFmtId=\"14\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>");
    q.set("xl/styles.xml", format!("{}{more}{}", &styles[..a], &styles[b..]).into_bytes());
    let b = q.write().unwrap();
    if d.roll(3) == 0 {
        return b;
    }
    // With the results it has to have.
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b.clone(), false).unwrap();
    e.recalculate_all(&mut l).unwrap();
    e.bytes(&l).unwrap_or(b)
}
/// Everything there is to see in a workbook. The heights go apart: see `in_place::check`.
pub(crate) fn seen(l: &Workbook) -> (String, String) {
    let (mut s, mut t) = (format!("{:?}\n", l.names), String::new());
    for x in &l.sheets {
        let mut h = Sheet::clone(x);
        (h.rows, h.cells, h.texts, h.formulas, h.bases) = Default::default();
        (h.arrays, h.no_value, h.previous_heights) = Default::default();
        h.height = crate::Axis::new(h.height.default, vec![]);
        h.warnings.clear();
        // It does not go back when a cell is undone.
        h.used = (0, 0);
        let _ = writeln!(s, "{h:?}");
        for i in 0..x.rows.len() {
            let f = x.rows[i].num;
            for c in x.row_range(i).iter().filter(|c| c.kind != Kind::Blank || c.style != 0 || c.formula) {
                let _ = writeln!(s, "{} «{}» {:?} {} {:?}", Range::single(f, c.col as u32).a1(), l.visible(x, f, c.col as u32), x.formula(f, c.col as u32), c.style, x.arrays.at(f, c.col as u32).map(|a| a.range));
            }
        }
        for f in 0..30 {
            let _ = write!(t, "{:.0} ", x.height.size(f));
        }
        t.push('\n');
    }
    (s, t)
}
fn same(a: &(String, String), b: &(String, String), what: &str) {
    for (a, b) in [(&a.0, &b.0), (&a.1, &b.1)] {
        if let Some((n, (x, y))) = a.lines().zip(b.lines()).enumerate().find(|(_, (x, y))| x != y) {
            let k = x.bytes().zip(y.bytes()).take_while(|(x, y)| x == y).count().saturating_sub(60);
            let cut = |t: &str| String::from_utf8_lossy(&t.as_bytes()[k..t.len().min(k + 160)]).into_owned();
            panic!("{what}, line {n}:\n{}\n{}", cut(x), cut(y));
        }
        assert_eq!(a.lines().count(), b.lines().count(), "{what}");
    }
}
fn change(d: &mut Dice, l: &mut Workbook, e: &mut Editor) -> String {
    let i = d.roll(l.sheets.len());
    let (f, c) = (d.roll(12) as u32, d.roll(7) as u32);
    let n = [1, 1, 2, 5, -1, -1, -2, -4][d.roll(8)];
    let r = Range { f0: f, c0: c, f1: f + d.roll(3) as u32, c1: c + d.roll(2) as u32 };
    let at = |d: &mut Dice| -> Vec<u32> {
        let mut v: Vec<u32> = (0..1 + d.roll(4)).map(|_| d.roll(12) as u32).collect();
        v.sort_unstable();
        v
    };
    let k = d.roll(35);
    println!("== {k} in {i}, {f} {c} {n} {r:?}");
    // Some cannot be done, and then nothing changes.
    let done: Result<(), String> = match k {
        0..=2 => e.insert(l, i, Axis2::Rows, f, n),
        3 | 4 => e.insert(l, i, Axis2::Columns, c, n.clamp(-2, 2)),
        5 => {
            let mut v = at(d);
            v.dedup();
            e.remove_rows_at(l, i, v)
        }
        6 => {
            let v = at(d);
            e.whole(l, (i, r), |e, l| e.insert_rows_at(l, i, v))
        }
        7 => {
            let name = d.one(&["Otra", "Con espacio", "L'altra", "A1", "Uno", "R&D"]);
            e.rename(l, i, name)
        }
        8 => {
            let to = d.roll(l.sheets.len());
            e.move_sheet(l, i, to)
        }
        9 if l.sheets.len() < 5 => e.copy_sheet(l, i).map(|_| ()),
        10 if l.sheets.len() > 2 => e.remove_sheet(l, i),
        11 => e.insert_cells(l, i, r, if n > 0 { Axis2::Rows } else { Axis2::Columns }),
        12 => e.remove_cells(l, i, r, if n > 0 { Axis2::Rows } else { Axis2::Columns }),
        13 => e.sort(l, i, Range { f0: 1, c0: 0, f1: 8, c1: 6 }, c, n > 0),
        14 => e.show_rows(l, i, true, &[(f, f + 1)], n > 0),
        15 => e.write(l, i, vec![(f, c, d.one(&["5", "", "hola", "=A1*2", "=SUMA(Uno!A1:B4)", "texto largo que no cabe"]).to_string())]),
        // What the mouse does: moved or copied somewhere else, and filled to any side.
        30..=32 => {
            let (tf, tc) = (d.roll(12) as u32, d.roll(7) as u32);
            e.drag_cells(l, i, r, Range { f0: tf, c0: tc, f1: tf + r.f1 - r.f0, c1: tc + r.c1 - r.c0 }, n < 0).map(drop)
        }
        33 | 34 => {
            let by = 1 + d.roll(4) as u32;
            let to = [Range { f1: r.f1 + by, ..r }, Range { f0: r.f0.saturating_sub(by), ..r }, Range { c1: r.c1 + by, ..r }, Range { c0: r.c0.saturating_sub(by), ..r }][d.roll(4)];
            e.fill_in(l, i, r, to)
        }
        27..=29 => {
            let x = d.one(&ARRAYS);
            e.write(l, i, vec![(f, c, x.to_string())])
        }
        16 => e.whole(l, (i, r), |e, l| e.unrecorded(|e| e.merge(l, i, r))),
        17 => {
            let clip = Editor::copy(l, d.roll(l.sheets.len()), r, String::new(), false);
            e.paste(l, i, Range::single(d.roll(12) as u32, d.roll(7) as u32), &clip, false).map(|_| ())
        }
        18 => {
            let def = crate::rules::Definition { kind: "expression".into(), formulas: vec![format!("A{}>1", f + 1)], ..Default::default() };
            let mut v: Vec<_> = (0..l.sheets[i].conditional.len()).map(|k| crate::rules::NewRule { ranges: l.sheets[i].conditional[k].ranges.clone(), source: crate::rules::RuleSource::Equals(k as u32) }).collect();
            v.push(crate::rules::NewRule { ranges: vec![r], source: crate::rules::RuleSource::New(def, None) });
            e.conditional(l, i, v)
        }
        // Notes and links go along with what is sorted, and away with what is repeated.
        20 if l.sheets[i].threads.contains_key(&(f, c)) => e.talk(l, i, (f, c), "Eva", crate::threads::Talk::Reply(format!("respuesta {n}"))),
        20 if !l.sheets[i].comments.contains_key(&(f, c)) => e.talk(l, i, (f, c), "Ana", crate::threads::Talk::New(format!("hilo {n}"))),
        19 | 20 => e.set_comment(l, i, (f, c), Some(format!("nota {n}"))),
        21 => e.link(l, i, (f, c), Some("#Dos!A3".into()), None),
        22 => e.remove_duplicates(l, i, Range { f0: 1, c0: 0, f1: 8, c1: 6 }, &[c.min(6)], n > 0).map(|_| ()),
        23 => {
            let on = !l.is_recording();
            e.record_changes(l, on)
        }
        24 | 25 => {
            let ids: Vec<u32> = l.changes.iter().flat_map(|t| t.list()).map(|c| c.id).filter(|_| d.roll(2) == 0).collect();
            e.decide(l, &ids, k == 24).map(|_| ())
        }
        _ => e.validate(l, i, r, Some(crate::validation::Validation { class: crate::validation::Class::Own, f1: format!("B{}>0", f + 1), ..Default::default() })),
    };
    if let Err(x) = done {
        println!("   not {k}: {x}");
        // But nothing that is done to a good workbook makes of it a broken one.
        assert!(!x.contains("dañado"), "{k} in {i}, {f} {c} {n}: {x}");
    }
    format!("{k} in {i}, {f} {c} {n}")
}
fn saved(e: &mut Editor, l: &Workbook) -> Vec<u8> {
    e.bytes(l).unwrap_or_else(|x| {
        crate::in_place::check(l, &Workbook::from_package(&mut e.package, &mut |_| {}).unwrap(), true);
        panic!("{x}");
    })
}
fn play(seed: u64) {
    let mut d = Dice(seed.wrapping_mul(7919) + 3);
    println!("seed {seed}");
    let b = book(&mut d, seed as usize);
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let mut before = vec![seen(&l)];
    for _ in 0..6 {
        if d.roll(6) == 0 && e.undo(&mut l, false).is_some() {
            before.pop();
            same(before.last().unwrap(), &seen(&l), &format!("undone, seed {seed}"));
        }
        assert_eq!(e.done.len() + 1, before.len());
        let what = change(&mut d, &mut l, &mut e);
        let new = seen(&l);
        if d.roll(3) == 0 {
            let b = saved(&mut e, &l);
            crate::in_place::check(&l, &Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap(), true);
        }
        if e.done.len() == before.len() {
            before.push(new);
        } else {
            same(before.last().unwrap(), &new, &format!("seed {seed}, {what}"));
        }
    }
    let b = saved(&mut e, &l);
    crate::in_place::check(&l, &Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap(), true);
    for x in before.iter().rev().skip(1) {
        e.undo(&mut l, false);
        same(x, &seen(&l), &format!("undone, seed {seed}"));
    }
    for x in before.iter().skip(1) {
        e.undo(&mut l, true);
        same(x, &seen(&l), &format!("redone, seed {seed}"));
    }
    e.bytes(&l).unwrap();
}
/// `FROM` and `UNTIL` give other workbooks: each number is one.
#[test]
fn as_reading_it_again() {
    let of = |n: &str, usual| std::env::var(n).map_or(usual, |n| n.parse().unwrap());
    // In the last one, rows go from what a fixed array reads, which has an error of a dynamic one.
    for seed in (of("FROM", 0)..of("UNTIL", 200)).chain([1535]) {
        play(seed);
    }
}
/// An array that does not fit goes to the file with another error: the ones that read it have its own when
/// it is opened again, in all the cells of an array too, and lose it with the rows they read.
#[test]
fn an_array_that_reads_one_that_does_not_fit() {
    let (mut l, mut e) = with("<row r=\"2\"><c r=\"A2\"><v>1</v></c></row><row r=\"3\"><c r=\"B3\"><v>7</v></c></row>", "");
    e.write(&mut l, 0, vec![(1, 1, "=A2:A4*2".into())]).unwrap();
    e.write_array(&mut l, 0, Range { f0: 5, c0: 4, f1: 5, c1: 5 }, "=A2:B2*2").unwrap();
    let show = |l: &Workbook| [(1, 1), (5, 4), (5, 5), (4, 4), (4, 5)].map(|(f, c)| l.visible(&l.sheets[0], f, c)).join(" ");
    let again = |e: &mut Editor, l: &Workbook| {
        let b = Workbook::from_package(&mut Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        crate::in_place::check(l, &b, true);
        show(&b)
    };
    assert_eq!(show(&l), "#¡DESBORDAMIENTO! 2 #¡DESBORDAMIENTO!  ");
    assert_eq!(again(&mut e, &l), show(&l));
    e.insert(&mut l, 0, Axis2::Rows, 1, -1).unwrap();
    assert_eq!(show(&l), "7   #¡REF! #¡REF!");
    assert_eq!(again(&mut e, &l), show(&l));
}

/// A relationship: its name, its kind, where it goes and whether that is outside.
type Went = (String, String, String, bool);
/// Every relationship goes to a part that there is, no two have the same name, each one that a part uses
/// is its own, and all the parts are reached from the first. Returns where those of each part go.
fn well_related(q: &mut Package, names: &[String]) -> std::collections::BTreeMap<String, Vec<(String, String)>> {
    let mut all = std::collections::BTreeMap::new();
    for n in std::iter::once("").chain(names.iter().map(String::as_str)).filter(|n| !n.ends_with(".rels")) {
        // As they are written: reading them would hide one that is twice.
        let written = q.part(&ooxml::parts::rels_path(n)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let list: Vec<Went> = written.split("<Relationship ").skip(1).map(|x| {
            let of = |k: &str| crate::chunks::attributes(x.split('>').next().unwrap().trim_end_matches('/')).find(|a| a.0 == k).map(|a| a.1.to_string());
            let (to, external) = (of("Target").unwrap(), of("TargetMode").is_some_and(|m| m == "External"));
            let to = if external || to.starts_with('#') { to } else { ooxml::resolve(n.rsplit_once('/').map_or("", |x| x.0), &to) };
            (of("Id").unwrap(), of("Type").unwrap().rsplit('/').next().unwrap().to_string(), to, external)
        }).collect();
        let mut ids: Vec<&String> = list.iter().map(|r| &r.0).collect();
        ids.sort();
        assert!(ids.windows(2).all(|w| w[0] != w[1]), "{n} has one twice: {ids:?}");
        for (id, _, to, _) in list.iter().filter(|r| !r.3 && !r.2.starts_with('#')) {
            assert!(names.iter().any(|x| x.eq_ignore_ascii_case(to)), "{n}: {id} goes to {to}, that is not there");
        }
        if !n.is_empty() && !n.ends_with(".bin") {
            let s = String::from_utf8_lossy(&q.part(n).unwrap()).into_owned();
            for x in [" r:id=\"", " r:embed=\"", " r:link=\"", " r:pict=\""].iter().flat_map(|a| s.split(a).skip(1)) {
                let id = x.split('"').next().unwrap();
                assert!(id.is_empty() || list.iter().any(|r| r.0 == id), "{n} uses {id}, that it does not have: {list:?}");
            }
            // The kind of a sheet is that of its part.
            if n == "xl/workbook.xml" {
                for x in s.split("<sheet ").skip(1) {
                    let id = x.split(" r:id=\"").nth(1).and_then(|x| x.split('"').next()).unwrap();
                    assert!(list.iter().any(|r| r.0 == id && r.1 == "worksheet"), "{id}: {list:?}");
                }
            }
        }
        all.insert(n.to_string(), list.into_iter().map(|(id, kind, to, _)| (id, format!("{kind} {to}"))).collect::<Vec<_>>());
    }
    let (mut seen, mut next) = (std::collections::BTreeSet::new(), vec![String::new()]);
    while let Some(n) = next.pop() {
        for (_, to) in all.get(&n).into_iter().flatten() {
            let to = to.split_once(' ').unwrap().1;
            if let Some(x) = names.iter().find(|x| x.eq_ignore_ascii_case(to)).filter(|x| seen.insert(x.to_string())) {
                next.push(x.clone());
            }
        }
    }
    let lost: Vec<_> = names.iter().filter(|n| !n.ends_with(".rels") && !n.eq_ignore_ascii_case("[content_types].xml") && !seen.contains(*n)).collect();
    assert!(lost.is_empty(), "nothing goes to {lost:?}");
    all
}
/// The parts of a file, with an element in each line. The results of the formulas are apart: saving
/// has compared the ones there are with the workbook, and the ones that are not there are computed
/// when it is opened.
fn parts_of(e: &mut Editor, l: &Workbook) -> std::collections::BTreeMap<String, String> {
    let mut q = Package::from_bytes(saved(e, l)).unwrap();
    let mut v = std::collections::BTreeMap::new();
    // The identifiers of the threads are new each time: each one is told by its order.
    let mut ids: Vec<String> = vec![];
    let mut plain = |s: String| {
        let mut o = String::new();
        for (k, x) in s.split('{').enumerate() {
            match x.get(..37).filter(|i| k > 0 && i.ends_with('}') && i.matches('-').count() == 4) {
                Some(i) => {
                    let n = ids.iter().position(|y| y == i).unwrap_or_else(|| {
                        ids.push(i.into());
                        ids.len() - 1
                    });
                    o += &format!("{{{n}}}{}", &x[37..]);
                }
                None => o += &if k > 0 { format!("{{{x}") } else { x.to_string() },
            }
        }
        o
    };
    let mut names: Vec<String> = q.names().map(String::from).collect();
    names.sort();
    let places = well_related(&mut q, &names);
    for n in names {
        let b = q.part(&n).unwrap();
        // An empty row may be written in two ways.
        let mut s = String::from_utf8_lossy(&b).replace("\"></row>", "\"/>").replace("><", ">\n<");
        // The number of a relationship depends on when it is made: what counts is where it goes.
        for (id, to) in places.get(&n).into_iter().flatten() {
            s = s.replace(&format!("=\"{id}\""), &format!("=\"-> {to}\""));
        }
        if n.to_lowercase().ends_with(".rels") {
            let mut v: Vec<String> = s.lines().map(|x| x.split(' ').filter(|x| !x.starts_with("Id=")).collect::<Vec<_>>().join(" ")).collect();
            v.sort();
            s = v.join("\n");
        }
        // Nor does the order of what a row or a cell says matter, and `spans` is
        // only a hint that goes when the row is written again.
        let sorted = |x: &str| {
            let name = ["<row ", "<c "].into_iter().find(|n| x.starts_with(n))?;
            let mut v: Vec<String> = crate::chunks::attributes(&x[name.len()..]).filter(|a| a.0 != "spans").map(|a| format!("{}=\"{}\"", a.0, a.1)).collect();
            v.sort();
            Some(format!("{name}{}{}", v.join(" "), if x.ends_with("/>") { "/>" } else { ">" }))
        };
        // A row that says nothing may not be there.
        let nothing = |x: &str| x.strip_prefix("<row r=\"").and_then(|x| x.strip_suffix("\"/>")).is_some_and(|x| !x.contains('"'));
        s = s.lines().filter(|x| !nothing(x)).map(|x| sorted(x).unwrap_or_else(|| x.into()) + "\n").collect();
        if s.contains("tc={") || s.contains("hreadedcomments") {
            s = plain(s).split(' ').filter(|x| !x.starts_with("dT=")).collect::<Vec<_>>().join(" ");
        }
        // Neither the second they are made at nor the sum of the parts are of the changes.
        if n.to_lowercase().starts_with("customxml/") {
            s = s.split(' ').filter(|x| !x.starts_with("t=\"") && !x.starts_with("sum=\"")).collect::<Vec<_>>().join(" ");
        }
        if let Some(i) = e.parts.iter().position(|p| p.eq_ignore_ascii_case(&n)) {
            let mut formula = false;
            let place = |x: &str| crate::chunks::attributes(x.strip_prefix("<c ")?.trim_end_matches('>')).find(|a| a.0 == "r").and_then(|a| crate::cell_ref(a.1));
            s = s.lines().filter_map(|x| {
                let at = place(x);
                if let Some((f, c)) = at {
                    formula = l.sheets[i].formula(f, c).is_some() || l.sheets[i].arrays.covering(f, c).is_some();
                }
                match at {
                    // What an array fills is a result: a file without it does not have the cell.
                    Some((f, c)) if formula && l.sheets[i].formula(f, c).is_none() && !x.contains(" s=") => None,
                    Some(_) if formula => Some(format!("{}\n", ["/", " t=\"e\"", " t=\"str\"", " t=\"b\""].iter().fold(x.to_string(), |x, t| x.replace(t, "")))),
                    _ => (!formula || !x.starts_with("<v>") && x != "</c>").then(|| format!("{x}\n")),
                }
            }).collect();
        }
        v.insert(n, s);
    }
    // What says that an array is dynamic may stay when there is none left: then nothing looks at it.
    if !v.values().any(|s| s.contains(" cm=\"")) {
        v.retain(|n, _| !n.to_lowercase().ends_with("/metadata.xml"));
        // Nor does the number of what comes after it matter: the workbook says those that it uses.
        for (n, s) in &mut v {
            let ids = n.to_lowercase().ends_with("workbook.xml.rels");
            let line = |x: &str| x.split(' ').filter(|x| !ids || !x.starts_with("Id=")).collect::<Vec<_>>().join(" ") + "\n";
            *s = s.lines().filter(|x| !x.to_lowercase().contains("metadata")).map(line).collect();
        }
    }
    v
}
/// The same changes writing the rows of the parts each time and only when saving give the same
/// workbook and the same file, part by part.
#[test]
fn as_writing_the_rows_each_time() {
    use crate::later::{AT_ONCE, LATER};
    let of = |n: &str, usual: u64| std::env::var(n).map_or(usual, |n| n.parse().unwrap());
    let before = LATER.get();
    // In the last ones, a copied sheet gets another number, and a height is undone with rows waiting.
    for seed in (of("FROM", 0)..of("UNTIL", 120)).chain([230, 9103]) {
        println!("seed {seed}");
        let mut d = Dice(seed.wrapping_mul(104_729) + 11);
        let b = book(&mut d, seed as usize);
        let state = d.0;
        let [slow, fast] = [true, false].map(|slow| {
            AT_ONCE.set(slow);
            let mut d = Dice(state);
            let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
            let mut e = Editor::new(b.clone(), false).unwrap();
            let mut v = vec![];
            // Read without its result, a formula is as tall as its text: rows are compared until one may be.
            let mut heights = true;
            for _ in 0..9 {
                change(&mut d, &mut l, &mut e);
                if d.roll(8) == 0 {
                    e.undo(&mut l, false);
                }
                if d.roll(12) == 0 {
                    e.undo(&mut l, true);
                }
                heights &= !l.sheets.iter().any(|h| h.formulas.iter().any(|x| h.cell(x.0, x.1 as u32).is_some_and(|c| l.styles.style(c.style).wrap_text)));
                // The file does not say that a hidden row had its height fixed.
                let mut read = l.clone();
                for h in read.sheets.iter_mut().map(std::sync::Arc::make_mut) {
                    let height = h.height.clone();
                    h.fixed_heights.retain(|f| height.size(*f) > 0.);
                    // Nor are both said at the same second.
                    h.threads.values_mut().for_each(|t| std::sync::Arc::make_mut(t).said.iter_mut().for_each(|r| r.date.clear()));
                }
                let (cells, rows) = seen(&read);
                v.push(((cells, if heights { rows } else { String::new() }), (d.roll(4) == 0).then(|| parts_of(&mut e, &l))));
            }
            v.push((Default::default(), Some(parts_of(&mut e, &l))));
            AT_ONCE.set(false);
            v
        });
        for (n, (a, b)) in slow.iter().zip(&fast).enumerate() {
            same(&a.0, &b.0, &format!("seed {seed}, change {n}"));
            let (Some(a), Some(b)) = (&a.1, &b.1) else { continue };
            assert!(a.keys().eq(b.keys()), "seed {seed}, change {n}: {:?}", a.keys().filter(|k| !b.contains_key(*k)).chain(b.keys().filter(|k| !a.contains_key(*k))).collect::<Vec<_>>());
            for (part, x) in a {
                same(&(x.clone(), String::new()), &(b[part].clone(), String::new()), &format!("seed {seed}, change {n}, {part}"));
            }
        }
    }
    assert!(LATER.get() > before);
}
/// The rows laid again at once are those put cell by cell: what is seen, what is saved and what is undone.
#[test]
fn laid_rows_are_the_same() {
    let of = |n: &str, usual| std::env::var(n).map_or(usual, |n| n.parse().unwrap());
    let mut done = 0;
    // Undoing the last one left a cell twice beside an array.
    for seed in (of("FROM", 0)..of("UNTIL", 300u64)).chain([6355]) {
        let mut d = Dice(seed.wrapping_mul(104_729) + 11);
        let b = book(&mut d, 1);
        let one = || {
            let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
            let mut e = Editor::new(b.clone(), false).unwrap();
            e.recalculate_all(&mut l).unwrap();
            (l, e)
        };
        let ((mut l, mut e), (mut l2, mut e2)) = (one(), one());
        let (before, steps) = (seen(&l), e.done.len());
        for _ in 0..2 {
            let i = d.roll(3);
            let (c0, f0) = (d.roll(4) as u32, d.roll(3) as u32);
            let r = Range { f0, c0, f1: f0 + 3 + d.roll(12) as u32, c1: c0 + d.roll(5) as u32 };
            let rows: Vec<u32> = (r.f0..=r.f1).filter(|_| d.roll(9) > 0).collect();
            let mut from = rows.clone();
            for k in (1..from.len()).rev() {
                from.swap(k, d.roll(k + 1));
            }
            if d.roll(4) == 0 {
                from.sort_unstable();
                from.retain(|_| d.roll(3) > 0);
            }
            // Neither can put them over a part of an array.
            let other = e2.put_cells(&mut l2, i, r, &rows, &from);
            if e.lay_rows(&mut l, i, r, &rows, &from) == Ok(true) {
                done += 1;
                assert_eq!(other, Ok(()));
            } else {
                assert_eq!(e.put_cells(&mut l, i, r, &rows, &from), other);
            }
            same(&seen(&l2), &seen(&l), &format!("seed {seed}"));
        }
        let (b, b2) = (saved(&mut e, &l), saved(&mut e2, &l2));
        let read = |b: Vec<u8>| Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        crate::in_place::check(&l, &read(b), true);
        crate::in_place::check(&l, &read(b2), true);
        while e.done.len() > steps {
            e.undo(&mut l, false);
        }
        same(&before, &seen(&l), &format!("undone, seed {seed}"));
    }
    assert!(done > 100, "{done}");
}

fn with(rows: &str, cols: &str) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(crate::blank::template("H").write().unwrap()).unwrap();
    let part = "xl/worksheets/sheet1.xml";
    let s = String::from_utf8(q.part(part).unwrap()).unwrap().replace("<sheetData/>", &format!("{cols}<sheetData>{rows}</sheetData>"));
    q.set(part, s.into_bytes());
    let s = String::from_utf8(q.part("xl/styles.xml").unwrap()).unwrap();
    q.set("xl/styles.xml", s.replace("</cellXfs>", "<xf numFmtId=\"4\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/></cellXfs>").into_bytes());
    let b = q.write().unwrap();
    (Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b, false).unwrap())
}
/// A range that gets longer or shorter, or a cell that goes, changes a result even if they were blank.
#[test]
fn results_follow_what_they_read() {
    let (mut l, mut e) = with("<row r=\"1\"><c r=\"A1\"><v>5</v></c><c r=\"B1\"><f>INDEX(A1:A9,4)</f><v>8</v></c><c r=\"C1\"><f>2+A3</f><v>2</v></c><c r=\"D1\"><f>C1*2</f><v>4</v></c></row><row r=\"4\"><c r=\"A4\"><v>8</v></c></row>", "");
    let show = |l: &Workbook| ["B1", "C1", "D1"].map(|p| { let (f, c) = crate::cell_ref(p).unwrap(); l.visible(&l.sheets[0], f, c) }).join(" ");
    assert_eq!(show(&l), "8 2 4");
    e.insert(&mut l, 0, Axis2::Rows, 1, 1).unwrap();
    assert_eq!(show(&l), "0 2 4");
    e.undo(&mut l, false);
    e.insert(&mut l, 0, Axis2::Rows, 2, -1).unwrap();
    assert_eq!(show(&l), "0 #¡REF! #¡REF!");
    e.bytes(&l).unwrap();
}
/// A cell without a format in a column that has one is not like one that is not there.
#[test]
fn cells_without_the_format_of_their_column() {
    let (mut l, mut e) = with("<row r=\"1\"><c r=\"A1\"><v>2</v></c><c r=\"B1\"/></row><row r=\"2\"><c r=\"A2\"><v>1</v></c><c r=\"B2\" s=\"1\"><v>3</v></c></row>", "<cols><col min=\"2\" max=\"2\" width=\"9\" style=\"1\"/></cols>");
    let styles = |l: &Workbook| [0, 1, 2].map(|f| l.sheets[0].style(f, 1));
    assert_eq!(styles(&l), [0, 1, 1]);
    e.sort(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 1 }, 0, false).unwrap();
    assert_eq!(styles(&l), [1, 0, 1]);
    let b = e.bytes(&l).unwrap();
    let again = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(styles(&again), [1, 0, 1]);
}

/// A file that repeats a cell is read whole each time, and the copy of a sheet takes a name that can be
/// given even if its own cannot.
#[test]
fn broken_files_too() {
    let twice = "<c r=\"B2\"><v>8</v></c>".repeat(9);
    let (mut l, mut e) = with(&format!("<row r=\"1\"><c r=\"A1\"><f>SUM(B1:B3)</f><v>8</v></c></row><row r=\"2\">{twice}</row><row r=\"4\"><c r=\"B4\"><v>1</v></c></row>"), "");
    let part = e.workbook_part.clone();
    let s = String::from_utf8(e.package.part(&part).unwrap()).unwrap().replace("name=\"H\"", "name=\"'[a]:*?/\\\"");
    e.package.set(&part, s.into_bytes());
    e.insert(&mut l, 0, Axis2::Rows, 1, 2).unwrap();
    e.insert(&mut l, 0, Axis2::Columns, 0, 1).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 1, -1).unwrap();
    e.copy_sheet(&mut l, 0).unwrap();
    assert_eq!(l.sheets[1].name, "a (2)");
    // Once empty, none of them is left.
    e.write(&mut l, 0, vec![(2, 2, String::new())]).unwrap();
    e.bytes(&l).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 0, 1), "0");
}

/// An array that cannot be computed leaves on opening the cells it had in the file: they are not of
/// anybody when something else is saved.
#[test]
fn what_an_array_had_is_not_left_loose() {
    for new in ["_xlfn.SEQUENCE(3)of:=1</f>", "_xlfn.SEQUENCE(2)</f>"] {
        let (mut l, mut e) = with("<row r=\"3\"><c r=\"C3\"><v>7</v></c></row>", "");
        e.write(&mut l, 0, vec![(0, 0, "=SECUENCIA(3)".into())]).unwrap();
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let part = "xl/worksheets/sheet1.xml";
        let s = String::from_utf8(q.part(part).unwrap()).unwrap().replace("_xlfn.SEQUENCE(3)</f><v>1</v>", new);
        assert!(s.contains(new) && s.contains("ref=\"A1:A3\""), "{s}");
        q.set(part, s.into_bytes());
        let b = q.write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        assert!(l.sheets[0].cell(2, 0).is_none());
        e.write(&mut l, 0, vec![(2, 1, "=A1:A9".into())]).unwrap();
        e.bytes(&l).unwrap();
        e.insert(&mut l, 0, Axis2::Rows, 1, 2).unwrap();
        e.bytes(&l).unwrap();
        e.insert(&mut l, 0, Axis2::Rows, 2, -1).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "5".into())]).unwrap();
        e.bytes(&l).unwrap();
    }
}
/// Undoing what made a row taller leaves the file as it was: the height of its text is said only if it was.
#[test]
fn a_row_that_grows_and_is_undone() {
    let text = "uno dos tres cuatro cinco seis siete ocho";
    let cell = |c: &str, t: &str| format!("<c r=\"{c}\" s=\"2\" t=\"inlineStr\"><is><t>{t}</t></is></c>");
    let wide = format!("<row r=\"5\">{}</row>", cell("A5", &[text; 3].join(" ")));
    for (row, said) in [
        ("<row r=\"2\"><c r=\"A2\"><v>1</v></c></row>".to_string(), None),
        ("<row r=\"2\" ht=\"15\"><c r=\"A2\"><v>1</v></c></row>".into(), Some("15")),
        (format!("<row r=\"2\">{}</row>", cell("A2", text)), None),
        (format!("<row r=\"2\" ht=\"33\">{}</row>", cell("A2", text)), Some("33")),
    ] {
        let (_, mut e) = with(&format!("{row}{wide}"), "");
        let name = e.parts[0].clone();
        // The usual height is a little less than that of a line, as in many files.
        let s = String::from_utf8(e.package.part(&name).unwrap()).unwrap();
        let at = s.find("<sheetData").unwrap();
        let before = s[..at].split("<sheetFormatPr").next().unwrap();
        e.package.set(&name, format!("{before}<sheetFormatPr defaultRowHeight=\"14.4\"/>{}", &s[at..]).into_bytes());
        let z = String::from_utf8(e.package.part("xl/styles.xml").unwrap()).unwrap();
        e.package.set("xl/styles.xml", z.replace("</cellXfs>", "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyAlignment=\"1\"><alignment wrapText=\"1\"/></xf></cellXfs>").into_bytes());
        let b = e.package.write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let ht = |e: &mut Editor, l: &Workbook| {
            let mut q = Package::from_bytes(e.bytes(l).unwrap()).unwrap();
            let s = String::from_utf8(q.part(&name).unwrap()).unwrap();
            let t = s.split("<row r=\"2\"").nth(1).unwrap().split('>').next().unwrap();
            t.split("ht=\"").nth(1).map(|x| x.split('"').next().unwrap().to_string())
        };
        let was = l.sheets[0].height.size(1);
        for save in [false, true] {
            e.drag_cells(&mut l, 0, Range::single(4, 0), Range::single(1, 1), true).unwrap();
            let grown = l.sheets[0].height.size(1);
            assert!(grown > was + 1., "{row}");
            if save {
                assert!(ht(&mut e, &l).is_some());
            }
            e.undo(&mut l, false);
            assert_eq!((l.sheets[0].height.size(1), ht(&mut e, &l).as_deref()), (was, said), "{row} {save}");
            e.undo(&mut l, true);
            assert_eq!((l.sheets[0].height.size(1), ht(&mut e, &l).is_some()), (grown, true));
            e.undo(&mut l, false);
        }
    }
}
