//! From the marks to the PDF: what was under them is not in it, and nothing is taken for a
//! redaction that is not one.
use super::super::super::tests::Bench;
use super::super::super::writer_layout::redact_ui::tests::said;
use super::*;

fn make(b: &mut Bench, r: RedactOp) -> Option<WindowCommand> {
    let c = b.app.make(order(r));
    b.paint();
    c
}
fn drag(b: &mut Bench, from: (f32, f32), until: (f32, f32)) {
    let s = b.app.slides().unwrap().position;
    let p = |q: (f32, f32)| (s.ox + q.0 * s.k, s.oy + q.1 * s.k);
    let (a, z) = (p(from), p(until));
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, Mods::default(), 1);
    b.app.move_to(z.0, z.1);
    b.app.release(z.0, z.1);
    b.paint();
}
fn write(b: &mut Bench, at: [f32; 4], text: &str) {
    b.app.with_slides(|v, f| {
        let i = v.current;
        let e = v.editor.as_mut().unwrap();
        let id = e.insert_text_box(i, at)?;
        let body = e.draw(i, f)?.1.iter().find(|s| s.id == id).and_then(|s| s.text.as_ref()).map(|t| t.body).unwrap();
        e.write(i, id, body, BodyPos::default(), BodyPos::default(), text, &[]).map(|_| ())
    })
    .unwrap();
    b.paint();
}
/// A drawing of two pages.
fn drawing() -> Bench {
    let mut b = Bench::new();
    b.app.new_drawing();
    write(&mut b, [60., 60., 400., 30.], "Informe de Zoraida Quintero");
    write(&mut b, [60., 200., 400., 30.], "Lo demás se queda");
    b.app.make(Action::Impress(Op::Drawing(OpD::NewPage)));
    write(&mut b, [60., 60., 400., 30.], "Firma: Zoraida");
    b.app.slides().unwrap().go_to(0).unwrap();
    b.paint();
    b
}
fn marks(b: &mut Bench) -> Vec<usize> {
    let f = &mut Fonts::default();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    (0..e.num()).map(|i| e.marks(i, f).unwrap().len()).collect()
}
fn pdf(b: &mut Bench, whole: bool) -> (Vec<u8>, String, String) {
    let (mut t, name) = b.app.redacted_drawing(whole).unwrap();
    let dir = testdir::TempDir::new("redact-draw");
    let to = dir.path().join("x.pdf");
    let r = t.redacted.clone().unwrap();
    t.target = Target::File(to.clone());
    super::super::super::paper::compose(t, "x", &AtomicBool::new(false)).unwrap();
    (std::fs::read(to).unwrap(), name, r.said())
}
/// What a normal PDF of it says.
fn plain(b: &mut Bench) -> String {
    let mut t = b.app.basic_job(Target::Visor).unwrap();
    let dir = testdir::TempDir::new("redact-plain");
    let to = dir.path().join("x.pdf");
    t.target = Target::File(to.clone());
    super::super::super::paper::compose(t, "x", &AtomicBool::new(false)).unwrap();
    said(&std::fs::read(to).unwrap())
}
fn search(b: &mut Bench, text: &str) {
    make(b, RedactOp::All);
    b.app.dialog.as_mut().unwrap().fields.get_mut(&TEXT).unwrap().text = text.into();
    b.key(Key::Enter, false);
    b.paint();
}
fn note(b: &Bench) -> String {
    b.app.tabs[b.app.current].note.clone().unwrap_or_default()
}

#[test]
fn a_text_marked_everywhere() {
    let mut b = drawing();
    b.app.tabs[0].title = "Zoraida.odg".into();
    assert!(b.app.redacted_drawing(false).is_err() && !b.app.has_redaction_marks());
    assert!(plain(&mut b).contains("Zoraida"), "the test can find it");
    search(&mut b, "zoraida");
    assert_eq!(marks(&mut b), [1, 1]);
    assert!(note(&b).contains('2'), "{}", note(&b));
    // Again: they are marked already.
    search(&mut b, "zoraida");
    assert_eq!(marks(&mut b), [1, 1]);
    assert!(b.app.has_redaction_marks());
    for whole in [false, true] {
        let (f, name, s) = pdf(&mut b, whole);
        let all = said(&f);
        assert!(!all.contains("Zoraida") && !name.contains("Zoraida"), "{name}");
        assert_eq!(all.contains("Lo demás se queda") && all.contains("Quintero"), !whole);
        assert!(s.contains('2') && !s.contains("imagen"), "{s}");
    }
    // The drawing has them still, until they are taken away.
    assert_eq!(marks(&mut b), [1, 1]);
    make(&mut b, RedactOp::Next);
    assert_eq!(b.app.slides().unwrap().current, 1);
    make(&mut b, RedactOp::Clear);
    assert_eq!(marks(&mut b), [0, 0]);
    b.app.make(Action::Undo);
    assert_eq!(marks(&mut b), [1, 1]);
}
#[test]
fn areas_with_the_mouse_and_from_a_shape() {
    let mut b = drawing();
    make(&mut b, RedactOp::Drag);
    drag(&mut b, (50., 50.), (500., 100.));
    // It goes on, a click marks nothing, and Esc ends it.
    drag(&mut b, (300., 300.), (300., 300.));
    drag(&mut b, (300., 300.), (400., 400.));
    b.key(Key::Esc, false);
    assert!(b.app.slides().unwrap().tool().is_none());
    assert_eq!(marks(&mut b), [2, 0]);
    let all = said(&pdf(&mut b, false).0);
    assert!(!all.contains("Informe") && !all.contains("Quintero") && all.contains("Lo demás se queda") && all.contains("Firma"));
    // A shape chosen, and the mark of it chosen: it goes.
    let v = b.app.slides().unwrap();
    let id = v.shapes()[1].id;
    v.sel = vec![id];
    make(&mut b, RedactOp::Toggle);
    assert_eq!(marks(&mut b), [3, 0]);
    assert!(!said(&pdf(&mut b, false).0).contains("Lo demás"));
    let v = b.app.slides().unwrap();
    v.sel = vec![v.shapes().last().unwrap().id];
    make(&mut b, RedactOp::Toggle);
    assert_eq!(marks(&mut b), [2, 0]);
}
#[test]
fn a_mark_is_not_taken_for_a_redaction() {
    let t = testdir::TempDir::new("redact-marks");
    let mut b = drawing();
    search(&mut b, "zoraida");
    // Saved, they are still there, they hide nothing, and it is said.
    let to = t.join("a.odg");
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Save(id, Some(to.clone())));
    assert!(to.is_file() && note(&b).contains("no tapan nada"), "{}", note(&b));
    let mut c = Bench::new();
    c.app.open(to);
    c.wait();
    assert!(c.app.has_redaction_marks());
    assert_eq!(marks(&mut c), [1, 1]);
    assert!(!said(&pdf(&mut c, false).0).contains("Zoraida"));
    // A normal PDF, and the mail, ask before.
    let j = b.app.basic_job(Target::Visor).unwrap();
    assert!(b.app.with_marks_known(t.join("n.pdf"), j).is_none() && b.app.prompt.take().is_some());
    b.app.forget_export();
    assert!(b.app.marks_ask_mail() && b.app.prompt.take().is_some());
    // Copied, it is said too.
    let v = b.app.slides().unwrap();
    v.sel = vec![v.shapes().last().unwrap().id];
    b.app.make(Action::Copy);
    assert!(note(&b).contains("no tapan nada"), "{}", note(&b));
}
#[test]
fn a_pdf_is_never_written_over_by_its_redaction() {
    let t = testdir::TempDir::new("redact-pdf");
    let mut b = drawing();
    let mut j = b.app.basic_job(Target::Visor).unwrap();
    let from = t.join("a.pdf");
    j.target = Target::File(from.clone());
    super::super::super::paper::compose(j, "a", &AtomicBool::new(false)).unwrap();
    let before = std::fs::read(&from).unwrap();
    let mut b = Bench::new();
    b.app.open(from.clone());
    b.wait();
    b.paint();
    search(&mut b, "zoraida");
    assert_eq!(marks(&mut b), [1, 1]);
    let Some(WindowCommand::SaveAs { name, .. }) = make(&mut b, RedactOp::Export) else { panic!("{}", note(&b)) };
    assert!(name.ends_with(".pdf") && name != "a.pdf");
    assert!(b.app.pdf_job(from.clone()).is_none() && note(&b).contains("abierto"));
    assert_eq!(std::fs::read(&from).unwrap(), before);
    let Some(WindowCommand::SaveAs { .. }) = make(&mut b, RedactOp::Export) else { panic!() };
    let to = t.join("b.pdf");
    b.app.export_pdf(to.clone());
    b.wait_for(|e| matches!(e, Event::Pdf(..)));
    assert!(note(&b).contains("Sitios tapados: 2") && !note(&b).contains("van como imagen"), "{}", note(&b));
    let all = said(&std::fs::read(&to).unwrap());
    assert!(!all.contains("Zoraida") && all.contains("Lo demás se queda"));
}
/// A PDF from its objects, the first of them the catalogue.
fn by_hand(objects: &[String]) -> Vec<u8> {
    let mut o = b"%PDF-1.7\n".to_vec();
    let mut at = vec![];
    for (i, x) in objects.iter().enumerate() {
        at.push(o.len());
        o.extend(format!("{} 0 obj\n{x}\nendobj\n", i + 1).bytes());
    }
    let start = o.len();
    o.extend(format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).bytes());
    at.iter().for_each(|a| o.extend(format!("{a:010} 00000 n \n").bytes()));
    o.extend(format!("trailer\n<< /Size {} /Root 1 0 R /Info 9 0 R >>\nstartxref\n{start}\n%%EOF", at.len() + 1).bytes());
    o
}
/// What another program may have left in a PDF, some of it out of sight.
#[test]
fn what_a_pdf_of_others_has_under_the_mark() {
    let stream = |dict: &str, s: &str| format!("<< {dict} /Length {} >>\nstream\n{s}\nendstream", s.len());
    // From the bottom: 300 points high. The mark is from 40 to 260 across, and from 40 to 160 down.
    let page = "\
q 220 0 0 100 40 145 cm /Im Do Q\n\
BT /F 12 Tf 3 Tr 50 240 Td (Escondido) Tj ET\n\
BT /F 12 Tf 0 Tr 1 1 1 rg 50 220 Td (Blanco) Tj ET\n\
0 g BT /F 12 Tf 50 200 Td [(Pi) -20 (e) 30 (zas)] TJ ET\n\
0.5 g 50 190 80 20 re f\n\
0 g q 0.7 0.7 -0.7 0.7 150 160 cm BT /F 12 Tf 0 0 Td (Girado) Tj ET Q\n\
q 1 0 0 1 150 200 cm /Fm Do Q\n\
/Pattern cs /P scn 60 150 60 20 re f 0 g\n\
BT /T3 20 Tf 200 200 Td (ab) Tj ET\n\
BT /F 12 Tf 50 60 Td (Se queda) Tj ET\n";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Outlines 10 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Annots [12 0 R 13 0 R] /Resources << /Font << /F 5 0 R /T3 6 0 R >> /XObject << /Im 7 0 R /Fm 8 0 R >> /Pattern << /P 14 0 R >> >> >>".into(),
        stream("", page),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /FirstChar 97 /LastChar 98 /Widths [1000 1000] /Encoding << /Type /Encoding /Differences [97 /a /b] >> /CharProcs << /a 15 0 R /b 15 0 R >> /Resources << >> /ToUnicode 16 0 R >>".into(),
        stream("/Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode", "11AA3322BB44>"),
        stream("/Type /XObject /Subtype /Form /BBox [0 0 100 30] /Resources << /Font << /F 5 0 R >> >>", "BT /F 12 Tf 0 5 Td (Agrupado) Tj ET"),
        "<< /Title (Expediente Escondido) /Author (Autor) >>".into(),
        "<< /Type /Outlines /First 11 0 R /Last 11 0 R /Count 1 >>".into(),
        "<< /Title (Marcador) /Parent 10 0 R /Dest [3 0 R /Fit] >>".into(),
        "<< /Type /Annot /Subtype /Link /Rect [50 195 130 215] /Border [0 0 0] /A << /S /URI /URI (https://a.es/enlace) >> >>".into(),
        "<< /Type /Annot /Subtype /Text /Rect [50 195 70 215] /Contents (Nota) >>".into(),
        stream("/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 60 20] /XStep 60 /YStep 20 /Resources << /Font << /F 5 0 R >> >> /Matrix [1 0 0 1 60 150]", "BT /F 12 Tf 2 5 Td (Motivo) Tj ET"),
        stream("", "1000 0 0 0 750 750 d1 0 0 750 750 re f"),
        stream("", "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n1 begincodespacerange <00> <FF> endcodespacerange\n2 beginbfchar <61> <0058> <62> <0059> endbfchar\nendcmap end end"),
    ];
    let t = testdir::TempDir::new("redact-others");
    let from = t.join("a.pdf");
    std::fs::write(&from, by_hand(&objects)).unwrap();
    let mut b = Bench::new();
    b.app.open(from);
    b.wait();
    b.paint();
    b.app.prompt = None;
    b.app.prepare_slides().unwrap();
    let before = plain(&mut b);
    // The links of a PDF do not come with it.
    for w in ["Piezas", "Girado", "Agrupado", "XY", "Blanco"] {
        assert!(before.contains(w), "{w} was there");
    }
    assert!(b.app.put_marks(vec![(None, vec![[40., 40., 260., 160.]])]), "{}", note(&b));
    for whole in [false, true] {
        let (f, name, s) = pdf(&mut b, whole);
        let all = said(&f);
        assert_eq!(all.contains("Se queda"), !whole, "it is read");
        for w in ["Escondido", "Blanco", "Piezas", "zas", "Girado", "Agrupado", "Motivo", "XY", "Nota", "Marcador", "Autor", "a.es", "Expediente", "/Type3 /a"] {
            assert!(!all.contains(w), "{w}: {s}");
        }
        assert!(name.ends_with(".pdf"));
        // Not one pixel of the picture is left: all of it was under the mark.
        let odg = pdf_import::to_odg(f, None, &Default::default()).ok().unwrap().odg;
        let mut q = ooxml::Package::from_bytes(odg).unwrap();
        let names: Vec<String> = q.names().filter(|n| n.starts_with("Pictures/")).map(String::from).collect();
        for n in names {
            let im = image::load_from_memory(&q.part(&n).unwrap()).unwrap().into_rgb8();
            assert!(!im.pixels().any(|p| p[1] > p[0].saturating_add(60)), "{n}: green");
        }
    }
}
/// The spaces of a justified line add up to its width, and so measure the word that is not there.
#[test]
fn a_justified_paragraph_does_not_measure_the_word() {
    let of = |name: &str| {
        let mut b = Bench::new();
        b.app.new_drawing();
        write(&mut b, [60., 60., 400., 90.], &format!("El contrato firmó ayer por la tarde doña {name} ante el notario"));
        let v = b.app.slides().unwrap();
        v.sel = vec![v.shapes()[0].id];
        b.app.make(Action::HAlign(3));
        b.paint();
        b
    };
    let words = |b: &mut Bench| -> Vec<(String, f32, f32)> {
        let v = b.app.slides().unwrap();
        let p = v.editor.as_mut().unwrap().unmarked(0, &mut Fonts::default()).unwrap();
        p.commands.iter().filter_map(|c| if let Command::Text { x, y, shape, .. } = c { Some((shape.text.trim().to_string(), *x, *y)) } else { None }).collect()
    };
    let (mut a, mut b) = (of("Marina"), of("Marisa"));
    let (x, y) = (words(&mut a), words(&mut b));
    let at = |v: &[(String, f32, f32)], w: &str| v.iter().find(|q| q.0 == w).cloned().unwrap_or_else(|| panic!("{v:?}"));
    let (p, q) = (at(&x, "Marina"), at(&y, "Marisa"));
    let (c, d) = (at(&x, "doña"), at(&y, "doña"));
    assert!(p.2 == q.2 && c.1 != d.1, "it is justified: {x:?}");
    let area = [p.1.min(q.1) - 1., p.2 - 20., 470., p.2 + 6.];
    let files = [&mut a, &mut b].map(|b| {
        assert!(b.app.put_marks(vec![(None, vec![area])]));
        let (mut t, _) = b.app.redacted_drawing(false).unwrap();
        t.op.created = Some(1);
        t.op.title = "x".into();
        let dir = testdir::TempDir::new("redact-justified");
        t.target = Target::File(dir.path().join("x.pdf"));
        super::super::super::paper::compose(t, "x", &AtomicBool::new(false)).unwrap();
        std::fs::read(dir.path().join("x.pdf")).unwrap()
    });
    assert!(said(&files[0]).contains("doña") && files[0] == files[1]);
}
/// Whatever the file is asked to have besides its pages, it does not say what was covered.
#[test]
fn nothing_besides_the_pages_tells_it() {
    let mut b = drawing();
    search(&mut b, "zoraida");
    let file = |b: &mut Bench, redacted: bool| {
        let (mut t, _) = b.app.redacted_drawing(false).unwrap();
        let w = |s: &str| format!("Zoraida {s}");
        let bbox = [60., 60., 100., 20.];
        t.op.title = w("title");
        t.op.author = w("author");
        t.op.subject = w("subject");
        t.op.keywords = w("keywords");
        t.op.bookmarks = vec![pdf::Bookmark { title: w("bookmark"), level: 1, page: 0, y: 10. }];
        t.op.targets = [("Zoraida-target".to_string(), (0, 10.))].into();
        t.op.notes = vec![pdf::Note { page: 0, bbox, author: String::new(), text: w("note") }];
        t.op.tags = Some(Arc::new(pdf::Structure::plain("Zoraida-lang")));
        t.op.forms = Arc::new(vec![pdf::FormField { page: 0, bbox, name: "Zoraida-name".into(), kind: pdf::FieldKind::Choice { items: vec![w("item")], chosen: Some(0), free: true }, read_only: false, date: None, size: 10., room: 0., paragraph: 1 }]);
        t.op.only_seen = false;
        t.marks = Marks::Slides(true);
        t.bookmarks = true;
        if !redacted {
            t.redacted = None;
        }
        let dir = testdir::TempDir::new("redact-options");
        t.target = Target::File(dir.path().join("x.pdf"));
        super::super::super::paper::compose(t, "Zoraida file", &AtomicBool::new(false)).unwrap();
        said(&std::fs::read(dir.path().join("x.pdf")).unwrap())
    };
    let all = file(&mut b, false);
    for s in ["title", "author", "subject", "keywords", "note", "item"] {
        assert!(all.contains(&format!("Zoraida {s}")), "the test can find the {s}");
    }
    assert!(all.contains("Zoraida-name") && all.contains("Zoraida-lang"));
    let all = file(&mut b, true);
    assert!(!all.to_lowercase().contains("zoraida") && all.contains("Lo demás se queda"));
}
/// What dresses the letters goes with them: a line over them, one under raised letters, how wide
/// they are. Where a text after it begins is the only thing that may tell. Two files that only differ under the mark are the same one.
#[test]
fn what_dresses_the_letters_does_not_measure_the_word() {
    let over = "style:text-overline-style=solid;style:text-overline-type=double";
    let ln = "<a:ln w='9525'><a:solidFill><a:srgbClr val='FF0000'/></a:solidFill></a:ln><a:noFill/>";
    let glow = "<a:effectLst><a:glow rad='72000'><a:srgbClr val='00CC00'/></a:glow></a:effectLst>";
    let kinds = [
        ("plain", "", "", ""),
        ("over", over, "", ""),
        ("over, turned", over, "", " vert='vert'"),
        ("wide", "style:text-scale=150%", " u='sng'", ""),
        ("relief", "style:font-relief=embossed", " strike='sngStrike'", ""),
        ("hollow", "", ln, ""),
        ("glow", "", glow, ""),
        ("marked", over, "<a:highlight><a:srgbClr val='FFFF00'/></a:highlight>", ""),
        ("struck", "", " strike='dblStrike' u='heavy'", ""),
        ("raised", "style:text-position=30% 100%", " baseline='30000' u='sng'", ""),
        ("very raised", &format!("style:text-position=100% 100%;{over}"), " baseline='100000' u='dbl' strike='dblStrike'", ""),
        ("sunk", &format!("style:text-position=-60% 100%;{over}"), " baseline='-60000' u='wavy'", ""),
        ("small", &format!("style:text-position=60% 40%;{over}"), " baseline='60000' u='sng'", ""),
    ];
    let dir = testdir::TempDir::new("redact-dressed");
    let mut bad = vec![];
    for ((kind, kept, more, body), alone) in kinds.iter().flat_map(|k| [(k, false), (k, true)]) {
        // With other words in its line, and without them.
        let between = if alone { "</a:p><a:p>" } else { "" };
        let (attrs, inside) = if more.starts_with('<') { ("", *more) } else { (*more, "") };
        let open = |name: &str| {
            let run = |t: &str, attrs: &str, inside: &str| format!("<a:r><a:rPr sz='2000'{attrs}>{inside}</a:rPr><a:t>{t}</a:t></a:r>");
            let ext = format!("{inside}<a:extLst><a:ext uri='urn:rustyoffice:odf'><ro:odf xmlns:ro='urn:rustyoffice:odf' letters='{kept}'/></a:ext></a:extLst>");
            let s = format!("<p:sp><p:nvSpPr><p:cNvPr id='40' name='t'/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x='635000' y='635000'/><a:ext cx='6350000' cy='3810000'/></a:xfrm><a:prstGeom prst='rect'/></p:spPr><p:txBody><a:bodyPr{body}/><a:p>{}{between}{}</a:p></p:txBody></p:sp>", run("El notario ", "", ""), run(name, attrs, &ext));
            let mut q = ooxml::Package::from_bytes(presentation::edit::Editor::blank().bytes().unwrap()).unwrap();
            let n = "ppt/slides/slide1.xml";
            let x = String::from_utf8(q.part(n).unwrap()).unwrap().replacen("</p:spTree>", &format!("{s}</p:spTree>"), 1);
            q.changes.insert(n.into(), (n.into(), Some(Arc::new(x.into_bytes()))));
            let to = dir.path().join(format!("{name}.pptx"));
            std::fs::write(&to, q.write().unwrap()).unwrap();
            let mut b = Bench::new();
            b.app.open(to);
            b.wait();
            b.paint();
            b.app.prepare_slides().unwrap();
            b
        };
        let mut two = ["Mariana", "Iliil"].map(open);
        // The mark that finding the longer one puts.
        let mut found = vec![];
        for (b, name) in two.iter_mut().zip(["Mariana", "Iliil"]) {
            let v = b.app.slides().unwrap();
            let p = v.editor.as_mut().unwrap().unmarked(0, &mut Fonts::default()).unwrap();
            found.extend(pdf::redact::find(&p.commands, name).into_iter().flatten());
        }
        let area = found.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
        assert_eq!(found.len(), 2, "{kind}");
        let files = two.each_mut().map(|b| {
            assert!(b.app.put_marks(vec![(None, vec![area])]));
            let (mut t, _) = b.app.redacted_drawing(false).unwrap();
            t.op.created = Some(1);
            t.op.title = "x".into();
            t.target = Target::File(dir.path().join("x.pdf"));
            super::super::super::paper::compose(t, "x", &AtomicBool::new(false)).unwrap();
            std::fs::read(dir.path().join("x.pdf")).unwrap()
        });
        assert!(said(&files[0]).contains("notario"), "{kind}: it goes as text");
        if files[0] != files[1] {
            bad.push((*kind, alone));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
/// Letters drawn as figures are not text on the page: they are found all the same, and nothing of them is left.
#[test]
fn a_text_drawn_as_figures_is_marked_too() {
    for turned in [false, true] {
        let mut b = drawing();
        b.app.with_slides(|v, f| {
            let i = v.current;
            let e = v.editor.as_mut().unwrap();
            let id = e.insert_fontwork(i, &render::fontwork::GALLERY[1], "Señora Zoraida", [100., 300., 300., 100.])?;
            if turned {
                e.rotate_shapes(i, &[(id, [100., 300., 300., 100.], 40.)])?;
            }
            e.draw(i, f).map(|_| ())
        })
        .unwrap();
        // Its file is called as what it says, and nothing else says it.
        b.app.with_slides(|v, f| {
            let e = v.editor.as_mut().unwrap();
            for i in 0..e.num() {
                let others: Vec<u32> = e.draw(i, f)?.1.iter().filter(|s| s.fontwork.is_none()).map(|s| s.id).collect();
                e.delete_shapes(i, &others)?;
                e.draw(i, f)?;
            }
            Ok(())
        })
        .unwrap();
        b.app.tabs[0].title = "Zoraida.odg".into();
        b.paint();
        search(&mut b, "zoraida");
        assert_eq!(marks(&mut b), [1, 0]);
        let (t, name) = b.app.redacted_drawing(false).unwrap();
        assert!(!name.contains("Zoraida") && !t.op.title.contains("Zoraida"), "{name}");
        let f = &mut Fonts::default();
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        let letters = |c: &[Command]| c.iter().filter(|c| matches!(c, Command::Figure(_))).count();
        let mut p = vec![e.unmarked(0, f).unwrap()];
        let areas = vec![e.marks(0, f).unwrap()];
        assert!(letters(&p[0].commands) > 10);
        pdf::redact::redact(&mut p, &areas, false, &AtomicBool::new(false)).unwrap();
        // Only the two black boxes.
        assert!(letters(&p[0].commands) <= 2, "{turned}: {:?}", letters(&p[0].commands));
    }
}
/// The letters along the outline of a shape in an ODF drawing go with their shadow and their lines.
#[test]
fn a_text_along_a_shape_is_marked_too() {
    for says in ["", " drawooo:fontwork-outline=\"true\" drawooo:fontwork-shadow=\"slant\" drawooo:fontwork-shadow-offset-x=\"1cm\" drawooo:fontwork-shadow-offset-y=\"1cm\"", " drawooo:fontwork-hide-form=\"true\""] {
        let shape = |y: u32, t: &str| format!("<draw:ellipse draw:style-name=\"g\" svg:x=\"3cm\" svg:y=\"{y}cm\" svg:width=\"5cm\" svg:height=\"3cm\"><text:p>{t}</text:p></draw:ellipse>");
        let names: String = [("office", "office"), ("style", "style"), ("text", "text"), ("draw", "drawing"), ("fo", "xsl-fo-compatible"), ("svg", "svg-compatible")].iter().map(|(k, v)| format!(" xmlns:{k}=\"urn:oasis:names:tc:opendocument:xmlns:{v}:1.0\"")).collect();
        let flat = format!("<office:document{names} xmlns:drawooo=\"http://openoffice.org/2010/draw\" office:mimetype=\"application/vnd.oasis.opendocument.graphics\"><office:automatic-styles><style:page-layout style:name=\"L\"><style:page-layout-properties fo:page-width=\"20cm\" fo:page-height=\"20cm\"/></style:page-layout><style:style style:name=\"g\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"solid\" svg:stroke-width=\"0.1cm\" draw:fill=\"none\" drawooo:fontwork-style=\"rotate\"{says}/></style:style></office:automatic-styles><office:master-styles><style:master-page style:name=\"M\" style:page-layout-name=\"L\"/></office:master-styles><office:body><office:drawing><draw:page draw:master-page-name=\"M\">{}{}</draw:page></office:drawing></office:body></office:document>", shape(3, "Zoraida"), shape(13, "Another"));
        let mut e = presentation::edit::Editor::new(odf::slides::to_pptx(flat.as_bytes()).unwrap().bytes).unwrap();
        let f = &mut Fonts::default();
        let letters = |c: &[Command]| c.iter().filter(|c| matches!(c, Command::Figure(_))).count();
        let mut p = vec![e.unmarked(0, f).unwrap()];
        let n = letters(&p[0].commands);
        assert!(n >= 14, "{says}: {n}");
        let said: Vec<_> = pdf::redact::as_figures(&p[0].texts).filter(|t| t.1.contains("Zoraida")).collect();
        assert_eq!(said.len(), 1, "{says}");
        // The box is that of everything that is drawn of it, the shadow too.
        let areas = vec![vec![said[0].0]];
        pdf::redact::redact(&mut p, &areas, false, &AtomicBool::new(false)).unwrap();
        // The other one is as it was, and of this one there may only be its outline and the black box.
        let left = letters(&p[0].commands);
        assert!(!pdf::redact::as_figures(&p[0].texts).any(|t| t.1.contains("Zoraida")) && left >= n / 2 && left <= n / 2 + 2, "{says}: {left} of {n}");
    }
}
#[test]
fn an_equation_under_a_mark_goes_whole() {
    let mut b = Bench::new();
    b.app.new_drawing();
    let row = |s: &str| presentation::equation::read_syntax(s);
    b.app.with_slides(|v, f| v.editor.as_mut().unwrap().insert_equation_box(0, &row("Zoraida over 7351"), f).map(|_| ())).unwrap();
    b.paint();
    // Its letters are those of equations.
    let t = plain(&mut b);
    assert!(t.contains('\u{1D44D}') && t.contains("7351"), "{t}");
    search(&mut b, "zoraida");
    assert_eq!(marks(&mut b), [1]);
    for whole in [false, true] {
        let s = said(&pdf(&mut b, whole).0);
        assert!(!s.contains("Zoraida") && !s.contains('\u{1D44D}') && !s.contains("7351"), "{s}");
    }
}
/// All there is of it in the PDF is its picture, that is cut as any other one.
#[test]
fn a_video_inside_a_turned_group() {
    const FILM: &[u8] = b"\0\0\0\x18ftypmp42 Zoraida speaks";
    const AT: [f32; 4] = [100., 100., 160., 90.];
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let red: Vec<u8> = [0xC0, 0x10, 0x20].repeat(16 * 9);
    let png = render::image_write::png(&red, 16, 9, image::ExtendedColorType::Rgb8).unwrap();
    b.app
        .with_slides(|v, _| {
            let e = v.editor.as_mut().unwrap();
            let film = e.insert_media(0, FILM.to_vec(), "mp4", "video/mp4", "film.mp4", png, (160., 90.))?;
            e.set_boxes(0, &[(film, AT)])?;
            let s = e.insert_shape(0, 0, [300., 100., 40., 90.])?;
            let g = e.group_shapes(0, &[(film, AT), (s, [300., 100., 40., 90.])])?;
            e.rotate_shapes(0, &[(g, [100., 100., 240., 90.], 90.)])?;
            // The film is now from 175, 25 to 265, 185: its upper half.
            e.insert_marks(&[(0, vec![[170., 20., 270., 105.]])], "").map(|_| ())
        })
        .unwrap();
    b.paint();
    let red = |p: &layout::Page, y: usize| {
        let (w, h) = (p.width as usize, p.height as usize);
        let m = Map::from_page(p, w, h, 0xFFFFFF, &mut Painter::default());
        (170..270).filter(|x| m.px[y * w + x] & 0xFFFFFF == 0xC01020).count()
    };
    let pages = |t: &Job| match &t.origin {
        Origin::Pages(p, _) => p.ready().unwrap()[0].clone(),
        _ => panic!("no pages"),
    };
    let t = b.app.redacted_drawing(false).unwrap().0;
    let p = pages(&t);
    assert!(red(&p, 60) > 80 && red(&p, 150) > 80, "{} {}", red(&p, 60), red(&p, 150));
    let p = pages(&applied(t, &AtomicBool::new(false)).unwrap());
    assert_eq!(red(&p, 60), 0);
    assert!(red(&p, 150) > 80);
    let out = pdf(&mut b, false).0;
    assert!(memchr::memmem::find(&out, b"ftypmp42").is_none() && memchr::memmem::find(&out, b"Zoraida").is_none());
}
