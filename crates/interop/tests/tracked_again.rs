//! Tracked changes saved in another format and opened again: they are the same ones, and accepting
//! or rejecting them gives the same text.
use document::edit::{ChangeKind, Editor};
use document::Block;

/// The text with its tables, a line for each paragraph.
fn lines(blocks: &[Block], v: &mut Vec<String>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => v.push(p.text()),
            Block::Table(t) => {
                for r in &t.rows {
                    v.push("row".into());
                    for c in &r.cells {
                        v.push("cell".into());
                        lines(&c.blocks, v);
                    }
                }
                v.push("end".into());
            }
            #[allow(unreachable_patterns)]
            _ => {}
        }
    }
}
fn text(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    e.doc.sections.iter().for_each(|s| lines(&s.blocks, &mut v));
    for n in &e.doc.notes {
        v.push("note".into());
        lines(&n.blocks, &mut v);
    }
    v
}
/// Who did what and when, and to what text: those that go one after the other, together.
fn changes(e: &Editor) -> Vec<String> {
    let mut v: Vec<(ChangeKind, String, String, String)> = vec![];
    for mut c in e.list_changes() {
        // RTF only says the minute.
        c.date.truncate(16);
        let t: String = c.text.split_whitespace().collect();
        match v.last_mut() {
            Some(l) if l.0 == c.kind && l.1 == c.author && l.2 == c.date => l.3 += &t,
            _ => v.push((c.kind, c.author, c.date, t)),
        }
    }
    v.into_iter().map(|c| format!("{c:?}")).collect()
}
fn resolved(b: &[u8], accept: bool) -> Vec<u8> {
    let mut e = Editor::new(b.to_vec()).unwrap();
    let s = (e.start(), e.start());
    let _ = e.resolve_all_changes(s, accept);
    e.bytes().unwrap()
}
fn text_of(b: &[u8]) -> Vec<String> {
    text(&Editor::new(b.to_vec()).unwrap())
}
type Again = (&'static str, fn(&[u8]) -> Result<(Vec<u8>, Vec<String>), String>);
const FORMATS: [Again; 2] = [
    ("odt", |b| {
        let o = odf::text::from_docx(b)?;
        Ok((odf::text::to_docx(&o.bytes)?.bytes, o.warnings))
    }),
    ("rtf", |b| {
        let o = odf::text::to_rtf_checked(b, &mut |_, _| None, Some(|b| binary::rtf::to_docx(b).ok().map(|x| x.bytes)), None)?;
        Ok((binary::rtf::to_docx(&o.bytes)?.bytes, o.warnings))
    }),
];
fn wrong(b: &[u8]) -> Vec<(String, String)> {
    let mut bad = vec![];
    let one = Editor::new(b.to_vec()).unwrap();
    for (name, again) in FORMATS {
        let (c, said) = match again(b) {
            Ok(x) => x,
            Err(e) => {
                bad.push((format!("{name} not saved"), e));
                continue;
            }
        };
        // As the document without changes comes back, which may be another too.
        let settled = |accept| again(&resolved(b, accept)).map(|x| text_of(&x.0)).unwrap_or_default();
        for (what, is, should) in [("accept", text_of(&resolved(&c, true)), settled(true)), ("reject", text_of(&resolved(&c, false)), settled(false)), ("changes", changes(&Editor::new(c.clone()).unwrap()), changes(&one))] {
            if is != should {
                bad.push((format!("{name} {what}{}", if said.is_empty() { "" } else { ", said" }), format!("\n     is     {is:?}\n     should {should:?}{}", if said.is_empty() { String::new() } else { format!("\n     said {said:?}") })));
            }
        }
    }
    bad
}
fn docx(body: &str) -> Vec<u8> {
    let mut q = document::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    q.write().unwrap()
}
const YO: &str = "w:id=\"1\" w:author=\"Yo\" w:date=\"2026-12-24T10:00:00Z\"";
const ANA: &str = "w:id=\"2\" w:author=\"Ana\" w:date=\"2026-01-02T03:04:00Z\"";
fn t(x: &str) -> String {
    format!("<w:r><w:t>{x}</w:t></w:r>")
}
fn ins(who: &str, x: &str) -> String {
    format!("<w:ins {who}>{x}</w:ins>")
}
fn del(who: &str, x: &str) -> String {
    let x = x.replace("w:t>", "w:delText>").replace("w:instrText", "w:delInstrText");
    format!("<w:del {who}>{x}</w:del>")
}
/// A paragraph with that in its mark.
fn p(mark: &str, x: &str) -> String {
    format!("<w:p><w:pPr><w:rPr>{mark}</w:rPr></w:pPr>{x}</w:p>")
}
fn row(mark: &str, cells: &[String]) -> String {
    let cells: String = cells.iter().map(|c| format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr>{c}</w:tc>")).collect();
    format!("<w:tr><w:trPr>{mark}</w:trPr>{cells}</w:tr>")
}
fn table(rows: &str) -> String {
    format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>{rows}</w:tbl>")
}
/// Each one was lost, or became something of the text, in one of the formats.
#[test]
fn what_people_do_comes_back() {
    let (my_ins, my_del) = (format!("<w:ins {YO}/>"), format!("<w:del {YO}/>"));
    let her_ins = format!("<w:ins {ANA}/>");
    let empty = [p("", ""), p("", "")];
    let field = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    let cap = "<w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/>";
    let samples = [
        ("inserted by one and deleted by another", p("", &(t("a") + &ins(ANA, &t("b")) + &ins(ANA, &del(YO, &t("c"))) + &ins(ANA, &t("d")) + &t("e")))),
        ("ends of paragraph", p(&my_ins, &t("a")) + &p(&my_del, &t("b")) + &p("", &t("c"))),
        ("an end of both", p(&(her_ins.clone() + &my_del), &t("a")) + &p("", &t("b"))),
        ("empty rows", table(&(row("", &[p("", &t("a")), p("", &t("b"))]) + &row(&my_ins, &empty) + &row(&my_del, &empty))) + &p("", &t("c"))),
        ("a row of hers with my text deleted", table(&(row("", &[p("", &t("a")), p("", &t("b"))]) + &row(&her_ins, &[p("", &ins(ANA, &del(YO, &t("c")))), p("", &ins(YO, &t("d")))]))) + &p("", &t("e"))),
        ("a table I delete with a row of hers", p("", &t("x")) + &table(&(row(&my_del, &[p("", &del(YO, &t("a"))), p("", &del(YO, &t("b")))]) + &row(&(her_ins.clone() + &my_del), &[p("", &ins(ANA, &del(YO, &t("c")))), p("", &ins(ANA, &del(YO, &t("d"))))]))) + &p("", &t("y"))),
        ("a control of mine in a row of hers", p("", &t("x")) + &table(&(row("", &[p("", &t("a")), p("", &t("b"))]) + &row(&her_ins, &[p("", &(ins(ANA, &t("c")) + &format!("<w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>", ins(YO, &t("d"))))), p("", &ins(ANA, &t("e")))]))) + &p("", &t("y"))),
        ("a table at the end", p("", &t("a")) + &table(&row(&my_ins, &[p("", &ins(YO, &t("b"))), p("", "")])) + &p(&my_ins, "")),
        ("a field inserted", p("", &(t("a") + &ins(YO, field) + &t("b")))),
        ("a field deleted", p("", &(t("a") + &del(YO, field) + &t("b")))),
        ("the last of a section", p("", &t("a")) + &p(&my_del, &t("b")) + &p("", &t("c")).replace("</w:rPr></w:pPr>", "</w:rPr><w:sectPr/></w:pPr>") + &p("", &t("d"))),
    ];
    let mut bad = vec![];
    for (name, body) in samples {
        bad.extend(wrong(&docx(&body)).into_iter().map(|(k, x)| format!("{name}: {k} {x}")));
    }
    // A floating object goes at a character and between two that are not seen, as LibreOffice writes
    // it: it lost it on rejecting. Nobody sees them when it is opened again.
    let shape = r#"<w:r><w:drawing><wp:anchor xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" simplePos="0" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1" relativeHeight="1" distT="0" distB="0" distL="0" distR="0"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>900000</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="900000" cy="600000"/><wp:wrapNone/><wp:docPr id="3" name="Shape"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="600000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#;
    for change in [del(YO, shape), ins(YO, shape)] {
        let b = docx(&p("", &(t("a") + &change + &t("b"))));
        bad.extend(wrong(&b).into_iter().map(|(k, x)| format!("a floating shape: {k} {x}")));
        let o = odf::text::from_docx(&b).unwrap().bytes;
        let x = ooxml::Package::from_bytes(o.clone()).unwrap().part("content.xml").unwrap().to_vec();
        let x = String::from_utf8_lossy(&x);
        assert!(x.contains("\u{200B}<draw:custom-shape") && x.contains("</draw:custom-shape>\u{200B}") && x.contains("anchor-type=\"char\""), "{x}");
        assert!(!text_of(&odf::text::to_docx(&o).unwrap().bytes).concat().contains('\u{200B}'));
    }
    // In RTF an equation was as if nobody had deleted it.
    let equation = r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:r><m:t>abc</m:t></m:r></m:oMath>"#;
    for change in [del(YO, equation), ins(YO, equation)] {
        let b = docx(&p("", &(t("a") + &change + &t("b"))));
        for (name, again) in FORMATS {
            let c = again(&b).unwrap().0;
            for accept in [true, false] {
                let has = |b: &[u8]| String::from_utf8_lossy(&ooxml::Package::from_bytes(b.to_vec()).unwrap().part("word/document.xml").unwrap()).contains("oMath");
                if has(&resolved(&c, accept)) != has(&resolved(&b, accept)) {
                    bad.push(format!("{name}, an equation, {accept}"));
                }
            }
        }
    }
    // LibreOffice takes the rest of the text along with a field that has its change outside.
    let o = odf::text::to_rtf(&docx(&p("", &ins(YO, field))), &mut |_, _| None).unwrap().bytes;
    let o = String::from_utf8(o).unwrap();
    assert!(o.contains("{\\field{\\*\\fldinst{\\revised") && !o.contains("\\field{\\*\\fldinst{ PAGE"), "{o}");
    // Nor the end of an empty cell: its row says it.
    let empty = format!("<w:p><w:pPr><w:rPr>{}</w:rPr></w:pPr></w:p>", ins(YO, "").replace("></w:ins>", "/>"));
    let o = odf::text::to_rtf(&docx(&(table(&row(&ins(YO, "").replace("></w:ins>", "/>"), &[empty.clone(), empty])) + &p("", &t("z")))), &mut |_, _| None).unwrap().bytes;
    let o = String::from_utf8(o).unwrap();
    assert!(o.contains("\\row}") && !o.contains("\\cell}"), "{o}");
    // It is no longer a drop cap, but it is still deleted.
    let b = docx(&format!("<w:p><w:pPr>{cap}</w:pPr>{}</w:p>{}", del(YO, &t("A")), p("", &t("bc"))));
    for (name, again) in FORMATS {
        let c = again(&b).unwrap().0;
        for (accept, should) in [(true, "bc"), (false, "Abc")] {
            let is = text_of(&resolved(&c, accept)).concat();
            if is != should {
                bad.push(format!("{name}, a drop cap: {is}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
/// What there is no place for is said.
#[test]
fn what_does_not_come_back_is_said() {
    let cell = "<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr><w:p/></w:tc>";
    let marked = cell.replace("</w:tcPr>", &format!("<w:cellIns {YO}/></w:tcPr>"));
    let old = format!("<w:p><w:pPr><w:jc w:val=\"center\"/><w:pPrChange {YO}><w:pPr/></w:pPrChange></w:pPr>{}</w:p>", t("a"));
    let page = p("", &(t("a") + &ins(YO, "<w:r><w:br w:type=\"page\"/></w:r>") + &t("b")));
    let section = p(&format!("<w:ins {YO}/>"), &t("a")).replace("</w:rPr></w:pPr>", "</w:rPr><w:sectPr/></w:pPr>") + &p("", &t("b"));
    // In RTF, LibreOffice reads nothing after it.
    let first = p("", &(ins(YO, "<w:r><w:br/></w:r>") + &t("a")));
    let later = p("", &(t("a") + &ins(YO, "<w:r><w:br/></w:r>") + &t("b")));
    // My text in a row she deleted: it was not saved.
    let hers = table(&(row("", &[p("", &t("a")), p("", &t("b"))]) + &row(&format!("<w:del {ANA}/>"), &[p("", &(del(ANA, &t("c")) + &ins(YO, &t("d")))), p("", &del(ANA, &t("e")))]))) + &p("", &t("f"));
    // Rejecting is right, and accepting leaves two paragraphs that were one.
    let around = p(&format!("<w:del {YO}/>"), &(t("w") + &del(YO, &t("x")))) + &table(&(row(&format!("<w:del {YO}/>"), &[p("", &del(YO, &t("a"))), p("", &del(YO, &t("b")))]) + &row(&format!("<w:ins {ANA}/><w:del {YO}/>"), &[p("", &ins(ANA, &del(YO, &t("c")))), p("", &ins(ANA, &del(YO, &t("d"))))]))) + &p("", &(del(YO, &t("y")) + &t("z")));
    // The first is what is not kept in ODT, and the second, in RTF.
    for (body, not) in [(table(&format!("<w:tr>{cell}{marked}</w:tr>")) + "<w:p/>", [true, true]), (old, [false, true]), (page, [true, false]), (section, [true, true]), (first, [false, true]), (later, [false, false]), (hers, [true, false]), (around, [true, false])] {
        for ((name, again), not) in FORMATS.iter().zip(not) {
            let said = again(&docx(&body)).unwrap().1;
            assert_eq!(!said.is_empty(), not, "{name}: {said:?} {body}");
        }
    }
}
/// What is only a mark goes with the text it was inserted with.
#[test]
fn links_and_entries_go_whole() {
    let field = |i: &str, t: &str| {
        let c = |k: &str| format!("<w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r>");
        format!("{}<w:r><w:instrText xml:space=\"preserve\"> {i} </w:instrText></w:r>{}{t}{}", c("begin"), if t.is_empty() { String::new() } else { c("separate") }, c("end"))
    };
    let form = format!("<w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>", ins(YO, &t("x")));
    let (link, entry) = (field("HYPERLINK \"https://example.org\"", &t("link")), field("XE \"word\"", ""));
    for x in [ins(YO, &link), format!("<w:hyperlink w:anchor=\"a\">{}</w:hyperlink>", ins(YO, &t("link"))), ins(YO, &entry), form] {
        let b = docx(&p("", &(t("a") + &x + &t("b"))));
        for (name, again) in FORMATS {
            let c = resolved(&again(&b).unwrap().0, false);
            assert_eq!(text_of(&c), ["ab"], "{name}");
            let x = String::from_utf8_lossy(&ooxml::Package::from_bytes(c).unwrap().part("word/document.xml").unwrap()).into_owned();
            assert!(!x.contains("fldChar") && !x.contains("hyperlink"), "{name} {x}");
        }
    }
}
/// Rejecting one just inserted left an empty paragraph and a field that shows nothing.
#[test]
fn an_index_goes_whole() {
    let field = |k: &str| format!("<w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r>");
    let mark = format!("<w:ins {YO}/>");
    let toc = p(&mark, &ins(YO, &(field("begin") + "<w:r><w:instrText> TOC \\o \"1-3\" </w:instrText></w:r>" + &field("separate") + &t("b") + &field("end"))));
    let toc = format!("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>{}{toc}</w:sdtContent></w:sdt>", p(&mark, &ins(YO, &t("Contents"))));
    let b = docx(&(p("", &t("a")) + &toc + &p("", &t("c"))));
    for (name, again) in FORMATS {
        let c = resolved(&again(&b).unwrap().0, false);
        assert_eq!(text_of(&c), ["a", "c"], "{name}");
        let x = String::from_utf8_lossy(&ooxml::Package::from_bytes(c).unwrap().part("word/document.xml").unwrap()).into_owned();
        assert!(!x.contains("fldChar"), "{x}");
    }
}
/// All those of a folder: `DIR`, `EXAMPLES` of each kind.
#[test]
#[ignore]
fn those_of_a_folder() {
    let Ok(dir) = std::env::var("DIR") else { return };
    let mut all: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<String>>> = Default::default();
    let mut n = 0;
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|f| f.to_string_lossy().ends_with("@tracked.docx")).collect();
    files.sort();
    for f in files {
        n += 1;
        let name = f.file_stem().unwrap().to_string_lossy().into_owned();
        let body = name.split('@').next().unwrap().to_string();
        for (k, s) in wrong(&std::fs::read(&f).unwrap()) {
            all.entry(k).or_default().entry(body.clone()).or_default().push(format!("{name} {s}"));
        }
    }
    let examples = std::env::var("EXAMPLES").ok().and_then(|x| x.parse().ok()).unwrap_or(1);
    println!("{n} files");
    for (k, v) in all {
        println!("== {k} {}", v.values().map(Vec::len).sum::<usize>());
        for (body, v) in v {
            println!("  {body} {}", v.len());
            v.iter().take(examples).for_each(|x| println!("    {x}"));
        }
    }
}
/// Those of a folder in the other formats, to look at them: `DIR`, `OUT`.
#[test]
#[ignore]
fn write_them() {
    let (Ok(dir), Ok(out)) = (std::env::var("DIR"), std::env::var("OUT")) else { return };
    for f in std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|x| x == "docx")) {
        let b = std::fs::read(&f).unwrap();
        let name = f.file_stem().unwrap().to_string_lossy().into_owned();
        for (x, o) in [("odt", odf::text::from_docx(&b)), ("rtf", odf::text::to_rtf(&b, &mut |_, _| None))] {
            if let Ok(o) = o {
                if let Ok(back) = if x == "odt" { odf::text::to_docx(&o.bytes) } else { binary::rtf::to_docx(&o.bytes) } {
                    std::fs::write(format!("{out}/{name}.{x}.docx"), back.bytes).unwrap();
                }
                std::fs::write(format!("{out}/{name}.{x}"), o.bytes).unwrap();
            }
        }
    }
}
