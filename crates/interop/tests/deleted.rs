//! What is deleted is not in the saved file. Each thing that can be put in a document carries a word
//! that is nowhere else; it is deleted, saved, and the word looked for in every part, also in those
//! of the documents inside. Undoing has to bring it back, also after saving.
use interop::{wav, PNG};
use ooxml::Package;

const WORD: &str = "SECRETWORD";
type R = Result<(), String>;

/// The parts of a package where the word is, in their names too, however deep.
fn with_word(b: &[u8]) -> Vec<String> {
    let find = |b: &[u8], w: &[u8]| b.windows(w.len()).any(|x| x == w);
    let wide: Vec<u8> = WORD.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let names: Vec<String> = q.names().map(String::from).collect();
    let mut v = vec![];
    for n in names {
        let p = q.part(&n).unwrap();
        if p.starts_with(b"PK\x03\x04") {
            v.extend(with_word(&p).into_iter().map(|x| format!("{n}/{x}")));
        }
        if find(&p, WORD.as_bytes()) || find(&p, &wide) || n.to_uppercase().contains(WORD) {
            v.push(n);
        }
    }
    v.sort();
    v
}
/// What no saved file has: parts nobody points to, or types of parts that are not there.
fn left_over(b: &[u8]) -> Vec<String> {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let mut linked: Vec<String> = vec!["[content_types].xml".into()];
    let rels: Vec<String> = q.names().filter(|n| n.ends_with(".rels")).map(String::from).collect();
    for r in rels {
        let owner = r.replacen("_rels/", "", 1).trim_end_matches(".rels").to_string();
        linked.extend(q.relationships(&owner).into_values().map(|x| x.target.to_lowercase()));
        if owner.is_empty() || q.exists(&owner) {
            linked.push(r);
        }
    }
    let mut v: Vec<String> = q.names().filter(|n| !linked.iter().any(|x| x == n)).map(String::from).collect();
    let types = q.xml("[Content_Types].xml").unwrap();
    v.extend(types.all_items("Override").filter_map(|x| x.attr("PartName")).filter(|n| !q.exists(n)).map(|n| format!("type of {n}")));
    v
}
fn picture() -> Vec<u8> {
    [PNG, WORD.as_bytes()].concat()
}
fn sheet_inside() -> (Vec<u8>, ooxml::embedded::Format) {
    let mut q = spreadsheet::blank::template(WORD);
    (q.write().unwrap(), ooxml::embedded::by_ext("xlsx").unwrap())
}

/// The same document as Office leaves it, with what it says of it outside, and with parts that
/// nothing leads to.
fn from_outside(b: &[u8], folder: &str) -> Vec<u8> {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let rels = String::from_utf8(q.part("_rels/.rels").unwrap()).unwrap();
    let r = "http://schemas.openxmlformats.org";
    let app = if rels.contains("app.xml") { String::new() } else { format!("<Relationship Id=\"out1\" Type=\"{r}/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/>") };
    let more = format!("{app}<Relationship Id=\"out2\" Type=\"{r}/package/2006/relationships/metadata/thumbnail\" Target=\"docProps/thumbnail.jpeg\"/></Relationships>");
    q.set("_rels/.rels", rels.replace("</Relationships>", &more).into_bytes());
    q.set("docProps/app.xml", format!("<Properties xmlns=\"{r}/officeDocument/2006/extended-properties\" xmlns:vt=\"{r}/officeDocument/2006/docPropsVTypes\"><Company>Mine</Company><TitlesOfParts><vt:vector size=\"1\" baseType=\"lpstr\"><vt:lpstr>{WORD}</vt:lpstr></vt:vector></TitlesOfParts></Properties>").into_bytes());
    q.set("docProps/thumbnail.jpeg", picture());
    q.set(&format!("{folder}/media/old.png"), picture());
    q.set(&format!("{folder}/old/_rels/part.xml.rels"), format!("<Relationships><Relationship Id=\"a\" Type=\"{r}/x\" Target=\"part2.xml\"/></Relationships>").into_bytes());
    q.set(&format!("{folder}/old/part2.xml"), WORD.into());
    let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    let ty = if types.contains("/docProps/app.xml") { "" } else { "<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>" };
    q.set("[Content_Types].xml", types.replace("</Types>", &format!("<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>{ty}<Override PartName=\"/{folder}/old/part2.xml\" ContentType=\"application/xml\"/></Types>")).into_bytes());
    q.write().unwrap()
}
fn from_others<T: Open>(blank: &[u8], folder: &str, touch: fn(&mut T) -> R) {
    let b = from_outside(blank, folder);
    assert_eq!(with_word(&b).len(), 4);
    let mut e = T::read(&b);
    touch(&mut e).unwrap();
    let b = e.save().unwrap();
    // The parts nothing led to when it was opened are not of the ones deleted here.
    assert_eq!(with_word(&b), [format!("{folder}/media/old.png"), format!("{folder}/old/part2.xml")]);
    let app = Package::from_bytes(b).unwrap().part("docProps/app.xml").unwrap();
    assert!(String::from_utf8(app).unwrap().contains("Mine"));
}

/// The three programs, seen the same way.
trait Open: Sized {
    fn read(b: &[u8]) -> Self;
    fn save(&mut self) -> Result<Vec<u8>, String>;
    fn undo(&mut self, redo: bool);
    fn odf(&mut self) -> Vec<Vec<u8>>;
}
struct Case<T> {
    name: &'static str,
    put: fn(&mut T) -> R,
    remove: fn(&mut T) -> R,
}

fn check<T: Open>(blank: &[u8], c: &Case<T>, bad: &mut Vec<String>) {
    let name = c.name;
    let mut tell = |when: &str, b: Result<Vec<u8>, String>, there: bool| match b {
        Ok(b) => {
            let v = with_word(&b);
            if v.is_empty() == there {
                bad.push(format!("{name}, {when}: {}", if there { "the word is not there".into() } else { v.join(", ") }));
            }
            if b.windows(16).any(|w| w == b"[Content_Types].") {
                bad.extend(testdir::package::problems(&b).into_iter().chain(left_over(&b)).map(|x| format!("{name}, {when}: {x}")));
            }
        }
        Err(e) => bad.push(format!("{name}, {when}: {e}")),
    };
    // In the same session it was put in, and in another one.
    let mut e = T::read(blank);
    if let Err(x) = (c.put)(&mut e) {
        return tell("put", Err(x), true);
    }
    let first = e.save();
    tell("put", first.clone(), true);
    let Ok(first) = first else { return };
    for (how, mut e) in [("now", e), ("opened again", T::read(&first))] {
        if let Err(x) = (c.remove)(&mut e) {
            tell(how, Err(x), true);
            continue;
        }
        tell(how, e.save(), false);
        e.odf().into_iter().for_each(|b| tell(&format!("{how}, in OpenDocument"), Ok(b), false));
        e.undo(false);
        tell(&format!("{how}, undone"), e.save(), true);
        e.undo(true);
        let last = e.save();
        tell(&format!("{how}, redone"), last.clone(), false);
        if let Ok(b) = last {
            tell(&format!("{how}, saved again"), T::read(&b).save(), false);
        }
    }
}
fn run<T: Open>(blank: Vec<u8>, cases: &[Case<T>]) {
    let mut bad = vec![];
    cases.iter().for_each(|c| check(&blank, c, &mut bad));
    assert!(bad.is_empty(), "{} things left:\n{}", bad.len(), bad.join("\n"));
}

mod text {
    use super::*;
    use document::edit::*;
    use document::*;

    impl Open for Editor {
        fn read(b: &[u8]) -> Self {
            Editor::new(b.to_vec()).unwrap()
        }
        fn save(&mut self) -> Result<Vec<u8>, String> {
            self.bytes()
        }
        fn undo(&mut self, redo: bool) {
            Editor::undo(self, redo).unwrap();
        }
        fn odf(&mut self) -> Vec<Vec<u8>> {
            vec![odf::text::from_docx(&self.held_bytes().unwrap()).unwrap().bytes]
        }
    }
    fn whole(e: &Editor) -> Selection {
        let mut p = 0;
        all_paragraphs(&e.doc, &mut |q| if p == 0 { p = q.id });
        e.whole_text(p).unwrap()
    }
    fn all(e: &mut Editor) -> R {
        let s = whole(e);
        e.delete(s).map(drop)
    }
    fn end(e: &Editor) -> Selection {
        let s = whole(e).1;
        (s, s)
    }
    fn no_header(e: &mut Editor) -> R {
        let s = end(e);
        e.set_header_text(s, false, &HeaderText { zones: Default::default(), more: false }).map(drop)
    }
    const CASES: &[Case<Editor>] = &[
        Case { name: "text", put: |e| e.write(end(e), WORD, &[]).map(drop), remove: all },
        Case { name: "picture", put: |e| e.insert_image(end(e), picture(), "png", 20, 20).map(drop), remove: all },
        Case {
            name: "svg",
            put: |e| e.insert_picture(end(e), PNG.to_vec(), Some(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><title>{WORD}</title></svg>").into_bytes()), "png", 20, 20).map(drop),
            remove: all,
        },
        Case { name: "link", put: |e| e.set_link(end(e), &format!("https://example.org/{WORD}"), "web").map(drop), remove: all },
        Case { name: "link without its text", put: |e| e.set_link(end(e), &format!("https://example.org/{WORD}"), "web").map(drop), remove: |e| {
            let mut s = whole(e);
            s.0.i = 1;
            s.1.i = 1;
            e.remove_link(s).map(drop)
        } },
        Case {
            name: "footnote",
            put: |e| {
                let s = e.insert_note(end(e), false)?;
                e.write(s, WORD, &[]).map(drop)
            },
            remove: all,
        },
        Case {
            name: "one endnote of two",
            put: |e| {
                let s = e.write(end(e), "a", &[])?;
                let n = e.insert_note(s, true)?;
                e.write(n, "stays", &[])?;
                let s = e.write(end(e), "b", &[])?;
                let n = e.insert_note(s, true)?;
                let n = e.write(n, WORD, &[])?;
                e.insert_image(n, picture(), "png", 20, 20).map(drop)
            },
            remove: |e| {
                let s = end(e).1;
                e.delete((TextPos { i: s.i - 2, ..s }, s)).map(drop)
            },
        },
        Case {
            name: "comment",
            put: |e| {
                let s = e.write(end(e), "text", &[])?;
                e.set_comment((TextPos { i: 0, ..s.1 }, s.1), WORD).map(drop)
            },
            remove: |e| e.delete_comment(end(e), 0).map(drop),
        },
        Case {
            // Deleting only its text leaves it marked where it was, in sight.
            name: "comment with an answer",
            put: |e| {
                let s = e.write(end(e), "text", &[])?;
                let s = e.set_comment((TextPos { i: 0, ..s.1 }, s.1), WORD)?;
                e.reply(s, 0, WORD).map(drop)
            },
            remove: |e| e.delete_comment(end(e), 0).map(drop),
        },
        Case {
            name: "chart",
            put: |e| {
                let g = ooxml::chart::preset::sample(0, &[WORD, "s", "t"], &["a", "b", "c", "d"], &Default::default());
                let b = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).map_err(|e| e.to_string())?;
                e.insert_chart(end(e), &g, b).map(drop)
            },
            remove: all,
        },
        Case {
            name: "object",
            put: |e| {
                let (b, f) = sheet_inside();
                e.insert_embedded(end(e), b, &f, picture(), (90., 40.)).map(drop)
            },
            remove: all,
        },
        Case {
            name: "shape",
            put: |e| e.insert_shape(end(e), &NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: None, text: WORD.into(), width: 90., height: 40., x: Some(9.), y: 9. }).map(drop),
            remove: all,
        },
        Case { name: "header", put: |e| e.set_header_text(end(e), false, &HeaderText { zones: [WORD.into(), String::new(), String::new()], more: false }).map(drop), remove: no_header },
        Case {
            name: "header with a picture",
            put: |e| {
                e.set_header_text(end(e), false, &HeaderText { zones: ["logo".into(), String::new(), String::new()], more: false })?;
                let mut p = 0;
                e.doc.sections[0].headers.iter().flatten().for_each(|z| paragraphs(z, &mut |q| p = q.id));
                let t = TextPos { p, i: 0 };
                e.insert_image((t, t), picture(), "png", 20, 20).map(drop)
            },
            remove: |e| {
                let mut p = 0;
                e.doc.sections[0].headers.iter().flatten().for_each(|z| paragraphs(z, &mut |q| p = q.id));
                let s = e.whole_text(p).ok_or("no header")?;
                e.delete(s).map(drop)
            },
        },
        Case { name: "watermark", put: |e| e.set_picture_watermark(end(e), Some(PictureWatermark { bytes: picture(), ext: "png", width: 20, height: 20, washout: true })).map(drop), remove: |e| e.set_picture_watermark(end(e), None).map(drop) },
        Case {
            name: "table",
            put: |e| {
                let s = e.insert_table(end(e), 2, 2)?;
                e.write(s, WORD, &[]).map(drop)
            },
            remove: |e| {
                let s = whole(e).0;
                e.remove_table(s).map(drop)
            },
        },
        Case {
            name: "section with its own header",
            put: |e| {
                let s = e.write(end(e), "one", &[])?;
                let s = e.section_break(s)?;
                e.set_header_text(s, false, &HeaderText { zones: [WORD.into(), String::new(), String::new()], more: false }).map(drop)
            },
            remove: no_header,
        },
        Case { name: "style", put: |e| {
            let s = e.write(end(e), "text", &[])?;
            e.new_style(s, WORD, false).map(drop)
        }, remove: |e| {
            let id = e.styles().into_iter().find(|s| s.1 == WORD || s.0 == WORD).ok_or("no style")?.0;
            e.delete_style(end(e), &id).map(drop)
        } },
    ];

    #[test]
    fn deleted_from_texts() {
        let blank = document::blank::template().write().unwrap();
        from_others::<Editor>(&blank, "word", |e| e.write(end(e), "x", &[]).map(drop));
        run(blank, CASES);
    }
    /// A note that came without its mark is not of the ones deleted.
    #[test]
    fn a_note_nobody_deleted_stays() {
        let mut e = Editor::read(&document::blank::template().write().unwrap());
        for t in ["first", "second"] {
            let n = e.insert_note(end(&e), false).unwrap();
            e.write(n, t, &[]).unwrap();
        }
        let mut q = Package::from_bytes(e.save().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        let i = x.find("<w:footnoteReference").unwrap();
        let j = i + x[i..].find("/>").unwrap() + 2;
        q.set("word/document.xml", [&x[..i], &x[j..]].concat().into_bytes());
        let mut e = Editor::read(&q.write().unwrap());
        all(&mut e).unwrap();
        let b = e.save().unwrap();
        let notes = String::from_utf8(Package::from_bytes(b).unwrap().part("word/footnotes.xml").unwrap()).unwrap();
        assert!(notes.contains("first") && !notes.contains("second"), "{notes}");
    }
    /// What Word says of a comment in other parts goes with it, and that of the others stays.
    #[test]
    fn what_is_said_of_a_comment() {
        let mut e = Editor::read(&document::blank::template().write().unwrap());
        let s = e.write(end(&e), "one", &[]).unwrap();
        let s = e.set_comment((TextPos { i: 0, ..s.1 }, s.1), "stays").unwrap();
        let s = e.write((s.1, s.1), " two", &[]).unwrap();
        e.set_comment((TextPos { i: s.1.i - 3, ..s.1 }, s.1), "goes").unwrap();
        let mut q = Package::from_bytes(e.save().unwrap()).unwrap();
        let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
        // Each one with its author, as Word writes them.
        let x = text(&mut q, "word/comments.xml");
        let ids: Vec<String> = x.split("w14:paraId=\"").skip(1).map(|s| s[..8].to_string()).collect();
        assert_eq!(ids.len(), 2);
        let mut k = 0;
        let x: String = x
            .split("w:author=\"")
            .enumerate()
            .map(|(i, s)| {
                k += (i > 0) as usize;
                if i == 0 { s.to_string() } else { format!("w:author=\"{}{}", ["Ana", "Eva"][k - 1], &s[s.find('"').unwrap()..]) }
            })
            .collect();
        q.set("word/comments.xml", x.into_bytes());
        let ns = "xmlns:w15=\"http://schemas.microsoft.com/office/word/2012/wordml\" xmlns:w16cid=\"http://schemas.microsoft.com/office/word/2016/wordml/cid\" xmlns:w16cex=\"http://schemas.microsoft.com/office/word/2018/wordml/cex\"";
        let new = [
            ("commentsIds", format!("<w16cid:commentsIds {ns}><w16cid:commentId w16cid:paraId=\"{}\" w16cid:durableId=\"0A\"/><w16cid:commentId w16cid:paraId=\"{}\" w16cid:durableId=\"0B\"/></w16cid:commentsIds>", ids[0], ids[1])),
            ("commentsExtensible", format!("<w16cex:commentsExtensible {ns}><w16cex:commentExtensible w16cex:durableId=\"0A\"/><w16cex:commentExtensible w16cex:durableId=\"0B\"/></w16cex:commentsExtensible>")),
            ("people", format!("<w15:people {ns}><w15:person w15:author=\"Ana\"/><w15:person w15:author=\"Eva\"/><w15:person w15:author=\"Luz\"/></w15:people>")),
        ];
        let mut rels = text(&mut q, "word/_rels/document.xml.rels");
        for (n, x) in new {
            q.set(&format!("word/{n}.xml"), x.into_bytes());
            rels = rels.replace("</Relationships>", &format!("<Relationship Id=\"x{n}\" Type=\"http://schemas.microsoft.com/office/2011/relationships/{n}\" Target=\"{n}.xml\"/></Relationships>"));
        }
        q.set("word/_rels/document.xml.rels", rels.into_bytes());
        let mut e = Editor::read(&q.write().unwrap());
        let k = e.doc.comments.iter().position(|c| c.text == "goes").unwrap();
        let s = end(&e);
        let see = |e: &mut Editor| {
            let mut q = Package::from_bytes(e.save().unwrap()).unwrap();
            ["commentsExtended", "commentsIds", "commentsExtensible", "people"].map(|n| q.exists(&format!("word/{n}.xml")).then(|| text(&mut q, &format!("word/{n}.xml"))).unwrap_or_default())
        };
        let full = see(&mut e);
        e.delete_comment(s, k).unwrap();
        let [ex, i, d, p] = see(&mut e);
        assert!(!ex.contains(&ids[1]) && i.contains(&ids[0]) && !i.contains(&ids[1]), "{ex} {i}");
        assert!(d.contains("0A") && !d.contains("0B"), "{d}");
        assert!(p.contains("Ana") && !p.contains("Eva") && p.contains("Luz"), "{p}");
        Editor::undo(&mut e, false).unwrap();
        assert_eq!(see(&mut e), full);
    }
    /// Everything there is in a document.
    #[test]
    fn a_text_with_nothing_left() {
        let mut bad = vec![];
        // What is hidden or protected cannot be deleted without showing it before.
        for s in interop::writer::samples().into_iter().filter(|s| !["named-section", "everything"].contains(&s.name)) {
            let mut e = Editor::new(s.ooxml).unwrap();
            if let Err(x) = all(&mut e) {
                bad.push(format!("{}: {x}", s.name));
                continue;
            }
            let b = e.bytes().unwrap();
            let q = Package::from_bytes(b.clone()).unwrap();
            bad.extend(q.names().filter(|n| ["embeddings", "charts/", "diagrams"].iter().any(|x| n.contains(x))).map(|n| format!("{}: {n}", s.name)));
            bad.extend(testdir::package::problems(&b).into_iter().chain(left_over(&b)).map(|x| format!("{}: {x}", s.name)));
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}

mod slides {
    use super::*;
    use presentation::edit::*;
    use render::Fonts;

    impl Open for Editor {
        fn read(b: &[u8]) -> Self {
            Editor::new(b.to_vec()).unwrap()
        }
        fn save(&mut self) -> Result<Vec<u8>, String> {
            self.bytes()
        }
        fn undo(&mut self, redo: bool) {
            assert!(Editor::undo(self, redo));
        }
        fn odf(&mut self) -> Vec<Vec<u8>> {
            let b = self.bytes().unwrap();
            vec![odf::slides::from_pptx(&b).unwrap().bytes, odf::slides::from_pptx_drawing(&b).unwrap().bytes]
        }
    }
    /// What the case has put, in the first slide.
    fn shapes(e: &mut Editor) -> R {
        let v: Vec<u32> = e.draw(0, &mut Fonts::default())?.1.iter().filter(|s| s.placeholder.is_none()).map(|s| s.id).collect();
        e.delete_shapes(0, &v)
    }
    fn slide(e: &mut Editor) -> R {
        e.delete_slide(0)
    }
    fn put_picture(e: &mut Editor) -> R {
        e.insert_image(0, picture(), "png", 20, 20).map(drop)
    }
    fn put_chart(e: &mut Editor) -> R {
        let g = ooxml::chart::preset::sample(0, &[WORD, "s", "t"], &["a", "b", "c", "d"], &Default::default());
        let b = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).map_err(|e| e.to_string())?;
        e.insert_chart(0, &g, b, &mut Fonts::default()).map(drop)
    }
    fn put_object(e: &mut Editor) -> R {
        let (b, f) = sheet_inside();
        e.insert_embedded(0, b, &f, picture(), (90., 40.)).map(drop)
    }
    fn put_media(e: &mut Editor) -> R {
        e.insert_media(0, [&wav()[..], WORD.as_bytes()].concat(), "wav", "audio/wav", &format!("{WORD}.wav"), picture(), (90., 40.)).map(drop)
    }
    fn put_table(e: &mut Editor) -> R {
        let c = NewCell { text: WORD.into(), bold: false, italic: false, color: None, fill: None, align: "l", ..Default::default() };
        e.insert_cells(0, &[vec![c]]).map(drop)
    }
    const CASES: &[Case<Editor>] = &[
        Case { name: "picture", put: put_picture, remove: shapes },
        Case { name: "slide with a picture", put: put_picture, remove: slide },
        Case { name: "chart", put: put_chart, remove: shapes },
        Case { name: "slide with a chart", put: put_chart, remove: slide },
        Case { name: "object", put: put_object, remove: shapes },
        Case { name: "slide with an object", put: put_object, remove: slide },
        Case { name: "sound", put: put_media, remove: shapes },
        Case { name: "slide with a sound", put: put_media, remove: slide },
        Case { name: "table", put: put_table, remove: shapes },
        Case { name: "notes", put: |e| e.set_notes(0, WORD), remove: |e| e.set_notes(0, "") },
        Case { name: "slide with notes", put: |e| e.set_notes(0, WORD), remove: slide },
        Case { name: "comment", put: |e| e.add_comment(0, "Ana", WORD, (9., 9.)).map(drop), remove: |e| e.delete_comment(0, 0) },
        Case { name: "slide with a comment", put: |e| e.add_comment(0, "Ana", WORD, (9., 9.)).map(drop), remove: slide },
        Case { name: "background", put: |e| e.set_background(0, Background::Image(picture(), "png".into())), remove: |e| e.set_background(0, Background::Color(0xFFFFFF)) },
        Case { name: "slide with a background", put: |e| e.set_background(0, Background::Image(picture(), "png".into())), remove: slide },
        Case { name: "sound of the transition", put: |e| e.set_transition_sound(&[0], Some(([&wav()[..], WORD.as_bytes()].concat(), format!("{WORD}.wav")))), remove: |e| e.set_transition_sound(&[0], None) },
        Case { name: "slide with a name", put: |e| e.insert_fontwork(0, &render::fontwork::GALLERY[3], WORD, [9., 9., 90., 40.]).map(drop), remove: slide },
    ];

    #[test]
    fn deleted_from_slides() {
        let mut e = Editor::blank();
        e.new_slide(Some(0), 1).unwrap();
        let blank = e.bytes().unwrap();
        from_others::<Editor>(&blank, "ppt", |e| e.set_notes(0, "x"));
        run(blank, CASES);
    }
    #[test]
    fn a_presentation_with_nothing_left() {
        let mut bad = vec![];
        for s in interop::slides::samples() {
            let mut e = Editor::new(s.ooxml).unwrap();
            let n = e.num();
            e.new_slide(Some(n - 1), 1).unwrap();
            e.delete_slides(&(0..n).collect::<Vec<_>>()).unwrap();
            let b = e.bytes().unwrap();
            let q = Package::from_bytes(b.clone()).unwrap();
            bad.extend(q.names().filter(|n| ["media/", "embeddings", "charts/", "comments/", "notesslides/"].iter().any(|x| n.contains(x))).map(|n| format!("{}: {n}", s.name)));
            bad.extend(testdir::package::problems(&b).into_iter().chain(left_over(&b)).map(|x| format!("{}: {x}", s.name)));
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}

mod sheets {
    use super::*;
    use spreadsheet::edit::Editor;
    use spreadsheet::*;

    struct Book(Workbook, Editor);
    impl Open for Book {
        fn read(b: &[u8]) -> Self {
            let l = Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
            Book(l, Editor::new(b.to_vec(), false).unwrap())
        }
        fn save(&mut self) -> Result<Vec<u8>, String> {
            self.1.bytes(&self.0)
        }
        fn undo(&mut self, redo: bool) {
            self.1.undo(&mut self.0, redo).unwrap();
        }
        fn odf(&mut self) -> Vec<Vec<u8>> {
            let b = self.save().unwrap();
            vec![odf::sheets::from_xlsx(&spreadsheet::for_ods(&b).unwrap().unwrap_or(b)).unwrap().bytes]
        }
    }
    fn r(s: &str) -> Range {
        Range::read(s).unwrap()
    }
    fn put(b: &mut Book, v: &[(&str, &str)]) -> R {
        b.1.write(&mut b.0, 0, v.iter().map(|(a, t)| (r(a).f0, r(a).c0, t.to_string())).collect())
    }
    fn sheet(b: &mut Book) -> R {
        b.1.remove_sheet(&mut b.0, 0)
    }
    fn object(b: &mut Book) -> R {
        b.1.remove_object(&mut b.0, 0, 0)
    }
    fn cells(b: &mut Book) -> R {
        b.1.delete(&mut b.0, 0, r("A1:C9"))
    }
    fn put_picture(b: &mut Book) -> R {
        b.1.insert_image(&mut b.0, 0, (1, 1), picture(), "png", (20, 20)).map(drop)
    }
    fn put_note(b: &mut Book) -> R {
        b.1.set_comment(&mut b.0, 0, (0, 0), Some(WORD.into()))
    }
    fn put_chart(b: &mut Book) -> R {
        put(b, &[("A1", "x"), ("B1", WORD), ("A2", "a"), ("B2", "1")])?;
        b.1.insert_chart(&mut b.0, 0, r("A1:B2"), 0).map(drop)
    }
    fn put_link(b: &mut Book) -> R {
        b.1.link(&mut b.0, 0, (0, 0), Some(format!("https://example.org/{WORD}")), Some("web".into()))
    }
    fn put_table(b: &mut Book) -> R {
        put(b, &[("A1", WORD), ("B1", "n"), ("A2", "a"), ("B2", "1")])?;
        b.1.create_table(&mut b.0, 0, r("A1:B2"), true, None).map(drop)
    }
    fn put_pivot(b: &mut Book) -> R {
        use spreadsheet::pivot::{Data, Definition, Function};
        b.1.write(&mut b.0, 1, vec![(0, 0, "k".into()), (0, 1, "n".into()), (1, 0, WORD.into()), (1, 1, "1".into())])?;
        let d = Definition { rows: vec![0], values: vec![Data::new(1, Function::Sum)], ..Definition::fresh(1, r("A1:B2")) };
        b.1.create_pivot(&mut b.0, &d, Target::Cell(0, 0, 5)).map(drop)
    }
    const CASES: &[Case<Book>] = &[
        Case { name: "cell", put: |b| put(b, &[("A1", WORD)]), remove: cells },
        Case { name: "cell typed again", put: |b| put(b, &[("A1", WORD)]), remove: |b| put(b, &[("A1", "other")]) },
        Case { name: "row", put: |b| put(b, &[("A2", WORD), ("A3", "stays")]), remove: |b| b.1.remove_rows(&mut b.0, 0, 1, 1) },
        Case { name: "sheet", put: |b| put(b, &[("A1", WORD)]), remove: sheet },
        Case { name: "name of a sheet", put: |b| b.1.rename(&mut b.0, 0, WORD), remove: |b| b.1.rename(&mut b.0, 0, "Other") },
        Case { name: "validation", put: |b| {
            use spreadsheet::validation::{Class, Validation};
            b.1.validate(&mut b.0, 0, r("A1"), Some(Validation { class: Class::List, f1: format!("\"{WORD},b\""), ..Default::default() }))
        }, remove: |b| b.1.validate(&mut b.0, 0, r("A1"), None) },
        Case { name: "shape", put: |b| b.1.insert_shape(&mut b.0, 0, [9., 9., 90., 40.], &shapes::Shape { text: WORD.into(), ..shapes::Shape::new("rect") }).map(drop), remove: object },
        Case { name: "picture", put: put_picture, remove: object },
        Case { name: "sheet with a picture", put: put_picture, remove: sheet },
        Case { name: "note", put: put_note, remove: |b| b.1.set_comment(&mut b.0, 0, (0, 0), None) },
        Case { name: "sheet with a note", put: put_note, remove: sheet },
        Case { name: "sheet with a chart", put: put_chart, remove: sheet },
        Case { name: "data of a chart", put: put_chart, remove: cells },
        Case { name: "link", put: put_link, remove: |b| b.1.link(&mut b.0, 0, (0, 0), None, None) },
        Case { name: "sheet with a link", put: put_link, remove: sheet },
        Case { name: "sheet with a table", put: put_table, remove: sheet },
        Case { name: "header of a table", put: put_table, remove: |b| put(b, &[("A1", "other")]) },
        Case { name: "name", put: |b| b.1.define_name(&mut b.0, None, WORD, None, "=3"), remove: |b| b.1.remove_name(&mut b.0, WORD, None) },
        Case { name: "header", put: |b| b.1.headers_and_footers(&mut b.0, 0, (WORD.into(), String::new()), None, None), remove: |b| b.1.headers_and_footers(&mut b.0, 0, Default::default(), None, None) },
        Case { name: "scenario", put: |b| {
            put(b, &[("A1", "1")])?;
            b.1.save_scenario(&mut b.0, 0, WORD, "", &[r("A1")])
        }, remove: |b| b.1.remove_scenario(&mut b.0, 0, 0) },
        Case { name: "custom view", put: |b| b.1.save_view(&mut b.0, WORD, true, 0, &[]), remove: |b| b.1.remove_view(&mut b.0, 0) },
        Case { name: "pivot table and its data", put: put_pivot, remove: |b| {
            b.1.remove_pivot(&mut b.0, 0, 0)?;
            b.1.delete(&mut b.0, 1, r("A1:B2"))
        } },
    ];
    #[test]
    fn deleted_from_sheets() {
        let q = spreadsheet::blank::template("One").write().unwrap();
        let mut b = Book::read(&q);
        b.1.add_sheet(&mut b.0, 0).unwrap();
        let blank = b.save().unwrap();
        from_others::<Book>(&blank, "xl", |b| put(b, &[("A1", "x")]));
        run(blank, CASES);
    }
    #[test]
    fn a_workbook_with_nothing_left() {
        let mut bad = vec![];
        for s in interop::calc::samples() {
            let mut b = Book::read(&s.ooxml);
            if b.0.sheets.iter().any(|h| !h.pivots().is_empty()) {
                continue;
            }
            let n = b.0.sheets.len();
            b.1.add_sheet(&mut b.0, n - 1).unwrap();
            for _ in 0..n {
                b.1.remove_sheet(&mut b.0, 0).unwrap();
            }
            let b = b.save().unwrap();
            let q = Package::from_bytes(b.clone()).unwrap();
            bad.extend(q.names().filter(|n| ["media/", "drawings/", "charts/", "comments", "tables/", "slicer"].iter().any(|x| n.contains(x))).map(|n| format!("{}: {n}", s.name)));
            bad.extend(testdir::package::problems(&b).into_iter().chain(left_over(&b)).map(|x| format!("{}: {x}", s.name)));
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
