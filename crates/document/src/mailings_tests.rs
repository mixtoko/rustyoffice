use crate::blank::template;
use crate::edit::Editor;
use crate::mailings::*;
use crate::merge::{Data, Template};
use crate::{paragraphs, Block, Document};
use ooxml::Package;

fn read(b: Vec<u8>) -> Document {
    let mut q = Package::from_bytes(b).unwrap();
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    Document::read(&mut q, &part, &n, &mut Default::default()).unwrap()
}
fn texts(d: &Document) -> Vec<String> {
    let mut v = vec![];
    for s in &d.sections {
        paragraphs(&s.blocks, &mut |p| v.push(p.text()));
    }
    v
}
fn data(n: usize) -> Data {
    Data::new_ones(std::iter::once(vec!["Nombre".to_string(), "Piso".to_string(), "Ciudad".to_string()]).chain((1..=n).map(|i| vec![format!("N{i}"), if i % 2 == 0 { format!("P{i}") } else { String::new() }, format!("C{i}")])))
}

#[test]
fn sheets_close_with_the_paper() {
    for s in LABELS.iter().chain(&CARDS) {
        s.check().unwrap_or_else(|e| panic!("{}: {e}", s.name));
        let w = 2. * s.left + s.pitch.0 * (s.cols - 1) as f64 + s.width;
        let h = 2. * s.top + s.pitch.1 * (s.rows - 1) as f64 + s.height;
        assert!((w - s.paper.0).abs() < 0.1 && (h - s.paper.1).abs() < 0.1, "{}: {w} x {h}", s.name);
    }
}

#[test]
fn edges_do_not_drift() {
    for s in LABELS.iter().chain(&CARDS) {
        let d = read(s.document(template(), &lines("a", 9.), Fill::All, false).unwrap().write().unwrap());
        let sec = &d.sections[0];
        let Block::Table(t) = &sec.blocks[0] else { panic!() };
        // Every edge within a hundredth of a millimetre of where it should be.
        let mm = |pt: f32| pt as f64 * 25.4 / 72.;
        let mut y = mm(sec.margin[0]);
        let gaps = s.pitch.1 - s.height > 0.1;
        for (i, r) in t.rows.iter().filter(|r| r.height > 0.).enumerate() {
            assert!(r.exact);
            if !gaps {
                assert!((y - s.top - s.pitch.1 * i as f64).abs() < 0.02, "{} fila {i}: {y}", s.name);
            }
            y += mm(r.height);
        }
        let mut x = mm(sec.margin[3]);
        let mut labels = 0;
        for w in &t.grid {
            if (mm(*w) - s.width).abs() < 0.05 {
                assert!((x - s.left - s.pitch.0 * labels as f64).abs() < 0.02, "{} columna {labels}: {x}", s.name);
                labels += 1;
            }
            x += mm(*w);
        }
        assert_eq!(labels, s.cols, "{}", s.name);
    }
}

#[test]
fn bad_measures() {
    let s = LABELS[0];
    for bad in [Sheet { cols: 0, ..s }, Sheet { rows: 51, ..s }, Sheet { left: 30., ..s }, Sheet { top: 40., ..s }, Sheet { width: f64::NAN, ..s }, Sheet { pitch: (10., 10.), ..s }, Sheet { paper: (1e9, 1.), ..s }] {
        assert!(bad.document(template(), &[], Fill::All, false).is_err(), "{bad:?}");
    }
    assert!(s.document(template(), &[], Fill::One(8, 0), false).is_err());
    assert!(s.document(template(), &lines(&"x".repeat(6000), 9.), Fill::All, false).is_err());
}

#[test]
fn fills() {
    let s = LABELS[1];
    let t = texts(&read(s.document(template(), &lines("Ana <&>\nVigo\n\n", 9.), Fill::All, true).unwrap().write().unwrap()));
    assert_eq!(t.iter().filter(|t| *t == "Ana <&>").count(), 21);
    assert_eq!(t.iter().filter(|t| *t == "Vigo").count(), 21);
    let d = read(s.document(template(), &lines("Ana", 9.), Fill::One(1, 2), false).unwrap().write().unwrap());
    let Block::Table(t) = &d.sections[0].blocks[0] else { panic!() };
    // Columns: label, gap, label, gap, label.
    let Block::Paragraph(p) = &t.rows[1].cells[4].blocks[0] else { panic!() };
    assert_eq!(p.text(), "Ana");
    assert_eq!(texts(&d).iter().filter(|t| !t.is_empty()).count(), 1);
}

#[test]
fn a_record_on_each_label() {
    let s = LABELS[9]; // 1 x 2
    let b = s.document(template(), &lines("Sra. «Nombre»\n«Piso»\n«Ciudad»", 9.), Fill::Records, false).unwrap().write().unwrap();
    let p = Template::from_docx(b).unwrap();
    assert_eq!(p.names(), ["Nombre", "Piso", "Ciudad"]);
    assert_eq!(p.records_per_copy(), 2);
    let run = |n: usize| {
        let rows: Vec<usize> = (0..n).collect();
        let d = read(p.generate(&data(n), &rows, &mut |_| true).unwrap());
        (d.sections.len(), texts(&d).into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>())
    };
    // Lines without data disappear; one sheet for every two records.
    assert_eq!(run(2), (1, ["Sra. N1", "C1", "Sra. N2", "P2", "C2"].map(String::from).to_vec()));
    let (n, t) = run(3);
    assert_eq!(n, 2);
    // Nothing after the last record, not even the fixed text.
    assert_eq!(t, ["Sra. N1", "C1", "Sra. N2", "P2", "C2", "Sra. N3", "C3"]);
    assert_eq!(run(1), (1, vec!["Sra. N1".into(), "C1".into()]));
    assert_eq!(run(4).0, 2);
}

#[test]
fn next_alone_and_dropped_lines() {
    // NEXT in the same line as a field that comes out empty still counts.
    let s = LABELS[9];
    let b = s.document(template(), &lines("«Piso»\n«Ciudad»", 9.), Fill::Records, false).unwrap().write().unwrap();
    let p = Template::from_docx(b).unwrap();
    let d = read(p.generate(&data(4), &[0, 2, 1], &mut |_| true).unwrap());
    let t: Vec<String> = texts(&d).into_iter().filter(|t| !t.is_empty()).collect();
    assert_eq!(t, ["C1", "C3", "P2", "C2"]);
}

#[test]
fn first_label_to_the_rest() {
    let s = LABELS[4]; // 2 x 7, with gaps between columns
    let mut e = Editor::from_package(s.document(template(), &[], Fill::All, false).unwrap()).unwrap();
    assert_eq!(e.label_count(), Some(14));
    assert!(!e.labels_pending());
    let a = e.start();
    let x = e.insert_merge_field((a, a), "Nombre").unwrap();
    let x = e.split(x).unwrap();
    e.insert_merge_field(x, "Ciudad").unwrap();
    assert!(e.labels_pending());
    let a = e.start();
    e.copy_first_label((a, a)).unwrap();
    assert!(!e.labels_pending());
    assert_eq!(e.merge_fields().len(), 14 * 2 + 13);
    assert_eq!(e.merge_fields().last().unwrap().ahead, 13);
    // Again gives the same, and it is a single undo step.
    let a = e.start();
    e.copy_first_label((a, a)).unwrap();
    assert_eq!(e.merge_fields().len(), 14 * 2 + 13);
    e.undo(false);
    e.undo(false);
    assert!(e.labels_pending());
    e.undo(true);
    let p = e.merge_template().unwrap();
    let rows: Vec<usize> = (0..30).collect();
    let d = read(p.generate(&data(30), &rows, &mut |_| true).unwrap());
    assert_eq!(d.sections.len(), 3);
    let t: Vec<String> = texts(&d).into_iter().filter(|t| t.starts_with('N')).collect();
    assert_eq!(t, (1..=30).map(|i| format!("N{i}")).collect::<Vec<_>>());
    // An ordinary document is not a sheet of labels.
    let mut e = Editor::blank();
    assert_eq!(e.label_count(), None);
    let a = e.start();
    e.insert_table((a, a), 3, 3).unwrap();
    assert_eq!(e.label_count(), None);
    assert!(e.copy_first_label((e.start(), e.start())).is_err());
}

fn dl() -> Envelope {
    let (to_pos, from_pos) = Envelope::positions(220., 110.);
    Envelope { width: 220., height: 110., to: "Ana Ruiz\nCalle Mayor 1\n28001 Madrid".into(), from: "Luis\nVigo".into(), to_pos, from_pos }
}

#[test]
fn envelope_before_the_document() {
    let mut e = Editor::blank();
    let a = e.start();
    e.write((a, a), "Querida Ana:", &[]).unwrap();
    let a = e.start();
    let s = e.insert_envelope((a, a), &dl()).unwrap();
    assert_eq!(e.paragraph(s.0.p).unwrap().text(), "Ana Ruiz");
    assert_eq!(e.envelope().unwrap(), ("Ana Ruiz\nCalle Mayor 1\n28001 Madrid".into(), "Luis\nVigo".into()));
    let d = read(e.bytes().unwrap());
    assert_eq!(d.sections.len(), 2);
    assert_eq!((d.sections[0].page_num_start, d.sections[1].page_num_start), (Some(0), None));
    assert!((d.sections[0].width - 623.6).abs() < 0.1 && (d.sections[1].width - 595.3).abs() < 0.1);
    // A second one takes its place.
    let v = Envelope { to: "Eva".into(), ..dl() };
    let a = e.start();
    e.insert_envelope((a, a), &v).unwrap();
    assert_eq!(e.doc.sections.len(), 2);
    assert_eq!(e.envelope().unwrap().0, "Eva");
    e.undo(false);
    e.undo(false);
    assert_eq!(e.doc.sections.len(), 1);
    assert_eq!(e.envelope(), None);
    for bad in [Envelope { width: 5000., ..dl() }, Envelope { to_pos: (300., 50.), ..dl() }, Envelope { to_pos: (100., 5.), ..dl() }, Envelope { from_pos: (f64::NAN, 0.), ..dl() }] {
        let a = e.start();
        assert!(e.insert_envelope((a, a), &bad).is_err());
    }
}

/// For the people of some data and with nothing else written, there is no blank page after it.
#[test]
fn envelope_for_people_is_the_whole_document() {
    let v = Envelope { to: "«Nombre»\n«Ciudad»".into(), ..dl() };
    let mut e = Editor::blank();
    let a = e.start();
    e.insert_envelope((a, a), &v).unwrap();
    assert_eq!(e.doc.sections.len(), 1);
    assert!((e.doc.sections[0].width - 623.6).abs() < 0.1);
    assert_eq!(e.envelope().unwrap().1, "Luis\nVigo");
    // Changed, it is still alone, and undone the page comes back.
    let a = e.start();
    e.insert_envelope((a, a), &Envelope { from: "Eva".into(), ..v.clone() }).unwrap();
    assert_eq!((e.doc.sections.len(), e.envelope().unwrap().1), (1, "Eva".to_string()));
    let d = read(e.merge_template().unwrap().generate(&data(3), &[0, 1, 2], &mut |_| true).unwrap());
    assert_eq!(d.sections.len(), 3);
    e.undo(false);
    e.undo(false);
    assert!((e.doc.sections[0].width - 595.3).abs() < 0.1);
    // With something written it goes before it.
    let a = e.start();
    e.write((a, a), "Hola", &[]).unwrap();
    let a = e.start();
    e.insert_envelope((a, a), &v).unwrap();
    assert_eq!(e.doc.sections.len(), 2);
}
/// A table of two rows of a fixed height is what somebody wrote, and not an envelope to be replaced.
#[test]
fn a_table_like_an_envelope_is_not_one() {
    let row = |t: &str| format!("<w:tr><w:trPr><w:trHeight w:val=\"900\" w:hRule=\"exact\"/></w:trPr><w:tc><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc></w:tr>");
    let mut e = crate::index_tests::editor_with(&format!("<w:tbl>{}{}</w:tbl><w:p/>", row("Kept"), row("Too")));
    assert_eq!(e.envelope(), None);
    let a = e.start();
    e.insert_envelope((a, a), &Envelope { to: "«Nombre»".into(), ..dl() }).unwrap();
    let d = read(e.bytes().unwrap());
    assert!(format!("{d:?}").contains("Kept"));
}

#[test]
fn envelope_merges_and_drops_empty_lines() {
    let v = Envelope { to: "«Nombre»\n«Piso»\n«Ciudad»".into(), ..dl() };
    let p = Template::from_docx(v.document(template()).unwrap().write().unwrap()).unwrap();
    let d = read(p.generate(&data(2), &[0, 1], &mut |_| true).unwrap());
    assert_eq!(d.sections.len(), 2);
    assert_eq!(texts(&d).into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>(), ["Luis", "Vigo", "N1", "C1", "Luis", "Vigo", "N2", "P2", "C2"]);
}
