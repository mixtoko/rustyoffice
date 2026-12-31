use super::*;
use crate::edit::Editor;

fn document(b: &[u8]) -> Document {
    Document::from_package(&mut Package::from_bytes(b.to_vec()).unwrap()).unwrap()
}
/// Opens and saves without touching anything.
fn trip(s: &[u8], f: Format) -> (Vec<u8>, Vec<String>) {
    let (docx, _) = to_docx(s, f).unwrap();
    // It has to be editable too.
    Editor::from_package(Package::from_bytes(docx.clone()).unwrap()).unwrap();
    from_document(&document(&docx), f, Some(s), "t")
}
fn md(s: &str) -> String {
    String::from_utf8(trip(s.as_bytes(), Format::Markdown).0).unwrap()
}
fn html(s: &str) -> String {
    String::from_utf8(trip(s.as_bytes(), Format::Html).0).unwrap()
}

/// The sides of a document are those where its text begins and ends; those of a page, left and right.
#[test]
fn text_from_right_to_left_keeps_its_side() {
    let p = |a: &str| format!("<w:p><w:pPr><w:bidi/><w:jc w:val=\"{a}\"/></w:pPr><w:r><w:t>a{a}</w:t></w:r></w:p>");
    let body = format!("{}{}{}<w:p><w:r><w:t>ltr</w:t></w:r></w:p><w:tbl><w:tblPr><w:bidiVisual/></w:tblPr><w:tblGrid><w:gridCol w:w=\"900\"/><w:gridCol w:w=\"900\"/></w:tblGrid><w:tr><w:tc>{}</w:tc><w:tc><w:p><w:r><w:t>two</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>end</w:t></w:r></w:p>", p("start"), p("end"), p("center"), p("end"));
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let d = document(&q.write().unwrap());
    let page = String::from_utf8(from_document(&d, Format::Html, None, "t").0).unwrap();
    for x in ["<p dir=\"rtl\">", "<p dir=\"rtl\" style=\"text-align:left\">", "<p dir=\"rtl\" style=\"text-align:center\">", "<p>", "<table dir=\"rtl\"", "<td style=\"text-align:left\">", "<td dir=\"ltr\">"] {
        assert!(page.contains(x), "{x}\n{page}");
    }
    let copied = crate::export::html(&d, "t");
    assert!(copied.contains("<p dir=\"rtl\" style=\"text-align:left\">") && copied.contains("<table dir=\"rtl\"") && copied.contains("<td dir=\"ltr\">"), "{copied}");
    // And it comes back as it was.
    let seen = |d: &Document| {
        let mut v = vec![];
        crate::all_paragraphs(d, &mut |p| v.push((p.text(), p.prop.rtl, p.prop.align)));
        v
    };
    let back = document(&to_docx(page.as_bytes(), Format::Html).unwrap().0);
    assert_eq!(seen(&back), seen(&d));
    assert!(back.sections[0].blocks.iter().any(|b| matches!(b, Block::Table(t) if t.rows[0].rtl)));
    assert_eq!(html(&page), page);
    // What all the page says.
    let all = "<html dir=\"rtl\"><body>\n<p>one</p>\n<p style=\"text-align:left\">two</p>\n<p dir=\"ltr\">three</p>\n</body></html>\n";
    assert_eq!(seen(&document(&to_docx(all.as_bytes(), Format::Html).unwrap().0)), [("one".to_string(), true, Align::Left), ("two".into(), true, Align::Right), ("three".into(), false, Align::Left)]);
    assert_eq!(html(all), all);
}

#[test]
fn text_keeps_its_encoding_and_breaks() {
    let texts: [&[u8]; 10] = [
        b"one\ntwo\n\n  three\tx\n",
        b"without a last break",
        b"dos\r\nlines\r\n",
        b"old\rmac\r",
        "\u{feff}con marca: ñ\n".as_bytes(),
        &[0xFF, 0xFE, b'h', 0, 0xF1, 0, b'\n', 0, b'x', 0],
        b"cami\xF3n \x80 5\r\n",
        b"",
        b"page\x0cother\n",
        b"\n\n",
    ];
    for t in texts {
        let (b, w) = trip(t, Format::Text);
        assert_eq!(b, t, "{:?}", String::from_utf8_lossy(t));
        assert!(w.is_empty(), "{w:?}");
    }
    // Without a mark, UTF-16 is known by its zeros.
    assert_eq!(decode(&[b'h', 0, b'o', 0, b'l', 0, b'a', 0]), "hola");
}

#[test]
fn text_warns_of_what_it_loses() {
    let (docx, _) = to_docx(b"uno\ndos\xF1", Format::Text).unwrap();
    let mut e = Editor::from_package(Package::from_bytes(docx).unwrap()).unwrap();
    let s = e.start();
    e.write((s, s), "→ ", &[]).unwrap();
    let (b, w) = from_document(&document(&e.bytes().unwrap()), Format::Text, Some(b"uno\ndos\xF1"), "");
    assert_eq!(String::from_utf8(b).unwrap(), "→ uno\ndosñ");
    assert_eq!(w.len(), 1, "{w:?}");
    let (docx, _) = to_docx(b"# T\n\n**b** and [l](https://a.es)\n\n- x\n", Format::Markdown).unwrap();
    let (b, w) = from_document(&document(&docx), Format::Text, None, "");
    assert_eq!(String::from_utf8(b).unwrap(), "T\nb and l\n- x\n");
    assert_eq!(w.len(), 1, "{w:?}");
}

#[test]
fn markdown_stays_the_same() {
    // What is already written the way it is written here does not change.
    for s in [
        "# Title\n\nSome **bold**, *italic*, ***both***, ~~struck~~ and `code`.\n",
        "Line one  \nline two\n",
        "- one\n- two\n  - inner\n    1. deep\n    2. deeper\n- three\n\nafter\n",
        "3. three\n4. four\n\n   more of four\n\n   ```rust\n   fn x() {}\n\n   }\n   ```\n5. five\n",
        "- [ ] to do\n- [x] done\n",
        "> quoted\n>\n> > deeper\n>\n> - item\n\nout\n",
        "```\nplain `code`\n\n  indented\n```\n\n~~x~~\n",
        "| a | b |\n| --- | ---: |\n| 1 \\| 2 | **x** |\n",
        "---\ntitle: x\n---\n\ntext ![alt](a.png \"t\") more[^1] $x_1$ y\n\n[^1]: The note\n",
        "[a *b*](https://x.es/a_b) <https://y.es> <a@b.es>\n",
        "<div align=\"center\">\n  <b>x</b>\n</div>\n\na<br/>b\n".replace("<br/>", "  \n").as_str(),
        "one\n\n---\n\ntwo\n",
        "1\\. not a list\n\n\\# nor a title\n\n\\- nor this\n\n\\*a\\* \\_b\\_ c_d \\[e\\](f) 2 < 3 \\<b>\n",
        "- a\n- b\n\n* c\n* d\n",
        "**bold *both*** and **a**`c`\n",
    ] {
        assert_eq!(md(s), s, "\n{s}");
    }
}

/// HTML goes on until an empty line: without it, the note after it is part of the HTML and not a note.
#[test]
fn notes_of_markdown_stay_out_of_the_html_before_them() {
    for s in ["a[^1]\n\n<div>x</div>\n\n[^1]: note\n", "a\n\n[^1]: one\n[^2]: two\n\n[a]: http://a.es\n", "> <div>x</div>\n>\n> [^1]: note\n"] {
        assert_eq!(md(s), s);
    }
}
#[test]
fn markdown_other_ways_of_writing() {
    for (a, b) in [
        ("Title\n=====\n\nSub\n---\ntext\nsame\n", "# Title\n\n## Sub\n\ntext same\n"),
        ("* a\n* b\n+ c\n", "- a\n- b\n\n* c\n"),
        ("    code\n", "```\ncode\n```\n"),
        ("__b__ _i_ x_y_z\n", "**b** *i* x_y_z\n"),
        ("[a][r] and [r]\n\n[r]: https://x.es\n", "[a](https://x.es) and [r](https://x.es)\n\n[r]: https://x.es\n"),
        ("see https://x.es/a_b, ok\n", "see <https://x.es/a_b>, ok\n"),
        ("H<sub>2</sub>O <u>u</u> &copy; &amp;amp;\n", "H<sub>2</sub>O <u>u</u> © \\&amp;\n"),
        ("a|b\n-|-\n1\n", "| a | b |\n| --- | --- |\n| 1 |  |\n"),
        ("un*frigging*believable **a.**b\n", "un*frigging*believable \\*\\*a.\\*\\*b\n"),
        ("```python title=\"x\"\na\n```\n", "```python title=\"x\"\na\n```\n"),
        ("> lazy\ngoes on\n", "> lazy goes on\n"),
    ] {
        assert_eq!(md(a), b, "\n{a}");
        // And from there on it is stable.
        assert_eq!(md(b), b);
    }
}

#[test]
fn page_keeps_its_head_and_its_scripts() {
    let s = "<!DOCTYPE html>\n<html lang=\"es\">\n<head><meta charset=\"utf-8\"><style>p{color:red}</style><title>x</title></head>\n<body class=\"a\">\n<h1>Uno</h1>\n<p>Hola <b>negrita </b><b><i>y</i></b> <a href=\"/otra\">otra</a> <img src=\"a.png\" alt=\"z\"> fin</p>\n<ul>\n<li>a\n<ol start=\"4\">\n<li>b</li>\n</ol>\n</li>\n<li>c</li>\n</ul>\n<blockquote>\n<p style=\"text-align:center\">cita</p>\n</blockquote>\n<pre><code class=\"language-rust\">a &lt; b\n\n  c</code></pre>\n<script>if (a<b) { x(\"</p>\") }</script>\n<hr>\n<table>\n<tr><th>A</th><th>B</th></tr>\n<tr><td colspan=\"2\">x<br>y</td></tr>\n<tr><td rowspan=\"2\">1</td><td>2</td></tr>\n<tr><td>3</td></tr>\n</table>\n<p><br></p>\n<!-- nota -->\n</body>\n</html>\n";
    let (docx, w) = to_docx(s.as_bytes(), Format::Html).unwrap();
    assert!(w.is_empty(), "{w:?}");
    let d = document(&docx);
    let mut text = String::new();
    crate::all_paragraphs(&d, &mut |p| text.push_str(&format!("{}|", p.text())));
    assert!(text.starts_with("Uno|Hola negrita y otra <img src=\"a.png\" alt=\"z\"> fin|a|b|c|cita|a < b||  c|"), "{text}");
    assert_eq!(html(s), s);
    assert_eq!(html(&html(s)), s);
}

#[test]
fn pages_of_any_kind() {
    // An old encoding goes to UTF-8, and the page says so.
    let (b, _) = trip(b"<html><head><meta http-equiv=\"Content-Type\" content=\"text/html; charset=ISO-8859-1\"></head><body><p>a\xF1o</body></html>", Format::Html);
    assert_eq!(String::from_utf8(b).unwrap(), "<html><head><meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"></head><body>\n<p>año</p>\n</body></html>");
    // A fragment stays a fragment.
    assert_eq!(html("<P>one<p>two <b>three\n"), "<p>one</p>\n<p>two <b>three</b></p>\n");
    let (_, w) = to_docx(b"<p class=x>a</p>", Format::Html).unwrap();
    assert_eq!(w.len(), 1);
    // Dangerous links are not links.
    assert_eq!(html("<a href=\"javascript:x()\">y</a>"), "<p>y</p>");
    for to in [r"\\\\host\\x", "//host/x", r"/\\host/x"] {
        assert_eq!(html(&format!("<a href=\"{to}\">y</a>")), "<p>y</p>", "{to}");
    }
}

#[test]
fn through_the_editor() {
    let s = b"# T\n\npara\n\n- x\n";
    let (docx, _) = to_docx(s, Format::Markdown).unwrap();
    let mut e = Editor::from_package(Package::from_bytes(docx).unwrap()).unwrap();
    let a = e.start();
    e.write((a, a), "New ", &[]).unwrap();
    let (b, w) = from_document(&document(&e.bytes().unwrap()), Format::Markdown, Some(s), "");
    assert_eq!((String::from_utf8(b).unwrap().as_str(), w.len()), ("# New T\n\npara\n\n- x\n", 0), "{w:?}");
}

#[test]
fn garbage_does_not_hang() {
    let t = std::time::Instant::now();
    let many = |s: &str| s.repeat(20_000);
    for s in [many("["), many("*a "), many("**a_"), many("<u>"), many("`a``"), many("> "), many("- "), many("<b><i>"), many("<div><table><td>"), many("![a]("), many("[a]"), many("<pre>"), many("&a"), many("$a"), many("<svg>"), many("|-"), many("<ul><li>"), many("~~a"), "\u{0}<\u{fffe}&#x0;".into(), many("[^a]: x\n"), many("1. a\n\n"), many("</p>"), "<blockquote>".repeat(300) + "x" + &"</blockquote>".repeat(300)] {
        for f in [Format::Text, Format::Markdown, Format::Html] {
            let (docx, _) = to_docx(s.as_bytes(), f).unwrap();
            assert!(Package::from_bytes(docx).is_ok());
        }
    }
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
}

/// What is made from a file is read, or it is said that it is too much.
#[test]
fn more_tables_than_are_read() {
    let table = "| a | b |\n|:-:|--:|\n| 1 | 2 |\n\n";
    assert!(to_docx(table.repeat(100_000).as_bytes(), Format::Markdown).is_err());
    let (b, _) = to_docx(table.repeat(200).as_bytes(), Format::Markdown).unwrap();
    let d = crate::Document::from_package(&mut ooxml::Package::from_bytes(b).unwrap()).unwrap();
    assert!(!d.sections.is_empty());
}

#[test]
fn a_table_at_a_side_of_a_page() {
    let page = "<table style='float: right; margin-left: 10pt' width=200><tr><td>a</td><td>b</td></tr></table><p>round</p><table align=left><tr><td>one two</td></tr></table><p>x</p><table><tr><td>c</td></tr></table>";
    let (b, _) = to_docx(page.as_bytes(), Format::Html).unwrap();
    let d = crate::Document::from_package(&mut ooxml::Package::from_bytes(b).unwrap()).unwrap();
    let v: Vec<_> = d.sections[0].blocks.iter().filter_map(|b| if let crate::Block::Table(t) = b { Some((t.float.as_deref().map(|f| (f.h.1, f.distance[3])), t.grid.iter().sum::<f32>())) } else { None }).collect();
    assert_eq!(v[..2], [(Some((crate::Place::Aligned(1.), 10.)), 150.), (Some((crate::Place::Aligned(0.), 0.)), 54.)]);
    assert!(v[2].0.is_none());
    // And it goes out as it came in.
    let h = html(&format!("<!DOCTYPE html><html><body>{page}</body></html>"));
    assert!(h.contains("<table style=\"float:right;margin:0pt 0pt 0pt 10pt;width:150pt\">") && h.contains("<table>\n"), "{h}");
}
#[test]
fn the_look_that_the_rules_of_a_page_give() {
    let s = "<html><head><style>p{font-size:12pt} .c{color:#c00000;text-align:center;font-weight:bold} td.y{background:yellow} h1{color:navy}</style></head><body>\n<h1>T</h1>\n<p class=\"c\">uno <span style=\"font-family:Georgia;background-color:#00ff00\">dos</span></p>\n<p>x <font color=\"#0000ff\" size=\"3\">y</font></p>\n<table>\n<tr><td class=\"y\">a</td><td>b</td></tr>\n</table>\n</body></html>";
    let (docx, _) = to_docx(s.as_bytes(), Format::Html).unwrap();
    let d = document(&docx);
    let mut v = vec![];
    crate::all_paragraphs(&d, &mut |p| p.chunks.iter().for_each(|r| v.push((p.prop.align, r.prop.color, r.prop.bold, r.prop.size, r.prop.font.to_string(), r.prop.background))));
    let c = "Calibri".to_string();
    assert_eq!(v[..5], [
        (Align::Left, Some(0x80), true, 18., c.clone(), None),
        (Align::Center, Some(0xC00000), true, 12., c.clone(), None),
        (Align::Center, Some(0xC00000), true, 12., "Georgia".into(), Some(0xFF00)),
        (Align::Left, None, false, 12., c.clone(), None),
        (Align::Left, Some(0xFF), false, 12., c, None),
    ]);
    // It goes back with what its rules do not say by themselves, and the classes are not lost in silence.
    let (b, w) = trip(s.as_bytes(), Format::Html);
    let h = String::from_utf8(b).unwrap();
    assert!(w.is_empty(), "{w:?}");
    for x in ["<h1>T</h1>", "<p style=\"text-align:center\"><b><span style=\"color:#c00000\">uno </span></b><b><span style=\"color:#c00000;background-color:#00ff00;font-family:'Georgia'\">dos</span></b></p>", "<p>x <span style=\"color:#0000ff\">y</span></p>", "<td style=\"background-color:#ffff00\">a</td><td>b</td>"] {
        assert!(h.contains(x), "{x}\n{h}");
    }
    assert_eq!(html(&h), h);
    // What is taken away is said, or the rule would put it back.
    let mut e = Editor::from_package(Package::from_bytes(docx).unwrap()).unwrap();
    let a = e.start();
    let all = (a, { let mut z = a; z.i = 1; z });
    e.format_value(all, &[crate::edit::CharFormat::Color(None)]).unwrap();
    let (b, _) = from_document(&document(&e.bytes().unwrap()), Format::Html, Some(s.as_bytes()), "");
    assert!(String::from_utf8(b).unwrap().contains("<h1><span style=\"color:#000000\">T</span></h1>"));
}

/// What a table says of its columns and the marks of the clipboard are not letters of the page, and the
/// columns go back to their table.
#[test]
fn the_columns_of_a_table_are_not_seen() {
    let cols = "<!--[if x]>y<![endif]--><colgroup span=2><col class=xl65 width=93 style='mso-width-source:userset;width:70pt'><col width=20></colgroup>";
    let page = format!("<html><body><!--StartFragment--><p>one</p><table><tr><td>first</td><td>x</td></tr></table><table border=0>{cols}<tr><td>a</td><td>b</td></tr></table><!--EndFragment--></body></html>");
    let (docx, _) = to_docx(page.as_bytes(), Format::Html).unwrap();
    let mut d = Document::from_package(&mut Package::from_bytes(docx).unwrap()).unwrap();
    let said = |d: &Document| crate::export::text(d).0;
    assert!(!said(&d).contains('<') && !said(&d).contains("if x"), "{}", said(&d));
    let saved = |d: &Document| String::from_utf8(from_document(d, Format::Html, Some(page.as_bytes()), "t").0).unwrap();
    let o = saved(&d);
    assert!(o.contains(&format!("<table border=\"0\">\n{cols}\n<tr><td>a</td>")) && o.matches("<colgroup").count() == 1, "{o}");
    // Without the other table they are still of this one.
    let blocks = &mut d.sections[0].blocks;
    let k = blocks.iter().position(|b| matches!(b, crate::Block::Table(_))).unwrap();
    blocks.remove(k);
    assert!(saved(&d).contains(&format!("{cols}\n<tr><td>a</td>")));
}

fn new_page(e: &mut Editor) -> (String, Vec<String>) {
    let (b, w) = from_document(&document(&e.bytes().unwrap()), Format::Html, None, "t");
    (String::from_utf8(b).unwrap(), w)
}
fn letters_of(page: &str) -> Vec<(String, Option<u32>, f32, String, bool)> {
    let d = document(&to_docx(page.as_bytes(), Format::Html).unwrap().0);
    let mut v = vec![];
    crate::all_paragraphs(&d, &mut |p| p.chunks.iter().for_each(|r| if let crate::RunContent::Text(t) = &r.content { v.push((t.clone(), r.prop.color, r.prop.size, r.prop.font.to_string(), r.prop.bold)) }));
    v
}
/// Of a new document, what all of a paragraph has is said too, and it comes back.
#[test]
fn a_new_page_says_its_letters() {
    use crate::edit::CharFormat;
    let mut e = Editor::from_package(crate::blank::template()).unwrap();
    let a = e.start();
    let next = e.write((a, a), "Rojo y grande\nnormal\notro", &[]).unwrap();
    let end = |p: crate::edit::TextPos, i: u32| crate::edit::TextPos { i, ..p };
    // With the mark of the paragraph, as when all of it is chosen.
    e.format_value((a, end(a, 13)), &[CharFormat::Color(Some(0xFF0000)), CharFormat::Size(24.), CharFormat::Font("Georgia".into())]).unwrap();
    let (h, w) = new_page(&mut e);
    assert!(w.is_empty(), "{w:?}\n{h}");
    let v = letters_of(&h);
    assert_eq!(v[0], ("Rojo y grande".into(), Some(0xFF0000), 24., "Georgia".into(), false), "{h}");
    assert_eq!((v[1].1, v[1].2, v[1].3.as_str()), (None, 11., "Calibri"), "{h}");
    // All of it: its rules say it, and no letter has to.
    e.format_value((a, next.1), &[CharFormat::Color(Some(0xC0)), CharFormat::Size(14.), CharFormat::Font("Arial".into())]).unwrap();
    let (h, w) = new_page(&mut e);
    assert!(w.is_empty() && h.contains("p{font-family:'Arial';font-size:14pt;color:#0000c0}") && !h.contains("<span"), "{w:?}\n{h}");
    assert!(letters_of(&h).iter().all(|x| (x.1, x.2, x.3.as_str()) == (Some(0xC0), 14., "Arial")), "{h}");
    // Saved again it is the same.
    assert_eq!(html(&h), h);
    // The usual letters are not a format of their own once it is open.
    let (docx, _) = to_docx(new_page(&mut Editor::from_package(crate::blank::template()).unwrap()).0.as_bytes(), Format::Html).unwrap();
    assert!(!String::from_utf8(Package::from_bytes(docx).unwrap().part("word/document.xml").unwrap()).unwrap().contains("w:rFonts"));
}
/// What it does not say is told before it is lost, once.
#[test]
fn a_new_page_tells_what_it_does_not_say() {
    let page = |body: &str, styles: &str| {
        let mut q = crate::blank::template();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        q.set("word/document.xml", x.replace("<w:p/>", body).into_bytes());
        let s = String::from_utf8(q.part("word/styles.xml").unwrap()).unwrap();
        q.set("word/styles.xml", s.replace("</w:styles>", &format!("{styles}</w:styles>")).into_bytes());
        let d = document(&q.write().unwrap());
        let (b, w) = from_document(&d, Format::Html, None, "t");
        (String::from_utf8(b).unwrap(), w.len(), crate::export::page(&d, "t"))
    };
    let p = |ppr: &str, rpr: &str| format!("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:p><w:pPr>{ppr}</w:pPr><w:r><w:rPr>{rpr}</w:rPr><w:t>b</w:t></w:r></w:p>");
    for (ppr, rpr, saved, exported) in [
        ("<w:jc w:val=\"center\"/>", "<w:b/><w:color w:val=\"FF0000\"/><w:shd w:val=\"clear\" w:fill=\"FFFF00\"/><w:u w:val=\"single\"/>", 0, 0),
        ("<w:ind w:firstLine=\"400\"/>", "", 1, 1),
        ("<w:ind w:left=\"800\"/>", "", 1, 1),
        ("<w:spacing w:before=\"400\"/>", "", 1, 1),
        ("<w:pBdr><w:top w:val=\"single\" w:sz=\"8\" w:color=\"FF0000\"/></w:pBdr>", "", 1, 1),
        ("<w:shd w:val=\"clear\" w:fill=\"FFFF00\"/>", "", 0, 0),
        ("", "<w:caps/>", 1, 0),
        ("", "<w:u w:val=\"wave\"/>", 1, 1),
        ("", "<w:spacing w:val=\"60\"/>", 1, 1),
    ] {
        let (h, n, (x, w)) = page(&p(ppr, rpr), "");
        assert_eq!((n, w.len()), (saved, exported), "{ppr}{rpr}\n{h}\n{x}\n{w:?}");
    }
    // The lines of a table that are the same all over are said, and others are not.
    let table = |edge: &str, first: &str, grid: [u32; 2]| format!("<w:tbl><w:tblPr><w:tblBorders>{}</w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w=\"{}\"/><w:gridCol w:w=\"{}\"/></w:tblGrid><w:tr><w:tc><w:tcPr>{first}</w:tcPr><w:p/></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p/>", ["top", "left", "bottom", "right", "insideH", "insideV"].map(|s| format!("<w:{s} w:val=\"{edge}\" w:sz=\"8\" w:color=\"0000FF\"/>")).concat(), grid[0], grid[1]);
    let (h, n, _) = page(&table("single", "", [2000, 2000]), "");
    assert!(n == 0 && h.contains("td,th{border:1pt solid #0000ff;padding:0 5pt}"), "{h}");
    let (h, n, _) = page(&table("none", "", [2000, 2000]), "");
    assert!(n == 0 && !h.contains("border:"), "{h}");
    for t in [table("single", "<w:tcBorders><w:top w:val=\"nil\"/></w:tcBorders>", [2000, 2000]), table("dashed", "", [2000, 2000]), table("single", "<w:vAlign w:val=\"center\"/>", [2000, 2000]), table("single", "", [1000, 3000])] {
        assert_eq!(page(&t, "").1, 1, "{t}");
    }
    // A heading that is not bold, of another colour and font.
    let style = "<w:style w:type=\"paragraph\" w:styleId=\"H1\"><w:name w:val=\"heading 1\"/><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\"/><w:color w:val=\"2F5496\"/><w:sz w:val=\"40\"/></w:rPr></w:style>";
    let (h, n, (x, _)) = page("<w:p><w:pPr><w:pStyle w:val=\"H1\"/></w:pPr><w:r><w:t>T</w:t></w:r><w:r><w:rPr><w:b/><w:color w:val=\"FF0000\"/></w:rPr><w:t>x</w:t></w:r></w:p><w:p><w:r><w:t>one two</w:t></w:r></w:p>", style);
    assert_eq!(n, 0);
    for h in [&h, &x] {
        let v = letters_of(h);
        assert_eq!(v[..2], [("T".into(), Some(0x2F5496), 20., "Arial".into(), false), ("x".into(), Some(0xFF0000), 20., "Arial".into(), true)], "{h}");
        assert_eq!((v[2].1, v[2].2, v[2].3.as_str()), (None, 11., "Calibri"), "{h}");
    }
    assert_eq!(html(&h), h);
}
/// A cell goes to the side that its paragraph says, as the pages that are exported write it.
#[test]
fn a_cell_goes_as_its_paragraph() {
    let h = html("<table><tr><td><p style=\"text-align:right\">1</p></td><td><p>2</p><p align=center>3</p></td><td align=center><div>4</div></td></tr></table>");
    assert!(h.contains("<td style=\"text-align:right\">1</td>") && h.contains("<td>2<br>3</td>") && h.contains("<td style=\"text-align:center\">4</td>"), "{h}");
}
/// The rules for the cells of a table with a class are read, and those of another are not.
#[test]
fn the_rules_of_a_table_with_a_class() {
    let s = "<html><head><style>table.t td{color:#cc0000;background:#eeeeee} table.t th{font-weight:normal;background:navy;color:white}</style></head><body><table class=t><tr><th>a</th></tr><tr><td>b</td></tr></table><table><tr><td>c</td></tr></table></body></html>";
    let v = letters_of(s);
    assert_eq!(v.iter().map(|x| (x.0.as_str(), x.1, x.4)).collect::<Vec<_>>(), [("a", Some(0xFF_FFFF), false), ("b", Some(0xCC_0000), false), ("c", None, false)]);
    let h = html(s);
    assert_eq!(letters_of(&h), v, "{h}");
}
/// The lines of a table are those that its tag says, also when it has another column or another heading; a new one
/// has some.
#[test]
fn the_lines_of_a_table_go_back_to_it() {
    const TAG: &str = "<table border=\"1\" cellspacing=\"0\" cellpadding=\"4\" style=\"border-collapse:collapse\">";
    let ours = |body: &str| format!("<!DOCTYPE html>\n<html>\n<head>\n<title>t</title>\n</head>\n<body>\n{body}<p>end</p>\n</body>\n</html>\n");
    let row = "<tr><td>a</td><td>b</td></tr>\n</table>\n";
    let h = ours(&format!("{TAG}\n{row}"));
    assert_eq!((html(&h), trip(h.as_bytes(), Format::Html).1), (h.clone(), vec![]));
    let change = |h: &str, f: &dyn Fn(&mut Editor, crate::edit::Selection)| {
        let mut e = Editor::new(to_docx(h.as_bytes(), Format::Html).unwrap().0).unwrap();
        let s = e.start();
        f(&mut e, (s, s));
        let (b, w) = from_document(&e.doc, Format::Html, Some(h.as_bytes()), "t");
        (String::from_utf8(b).unwrap(), w)
    };
    let (o, w) = change(&h, &|e, s| {
        let s = e.write(s, "x", &[]).unwrap();
        e.insert_column(s.1, true).unwrap();
    });
    assert!(o.contains(TAG) && o.contains("<td>xa</td>") && o.matches("<td>").count() == 3 && w.is_empty(), "{w:?}{o}");
    // Another one, there and in a page whose rules give lines to the cells.
    let new = |e: &mut Editor, s| {
        e.insert_table(s, 2, 2).unwrap();
    };
    let p = ours("<p>one</p>\n");
    let (o, w) = change(&p, &new);
    assert!(o.contains(TAG) && w.is_empty(), "{w:?}{o}");
    let (o, w) = change(&p.replace("</head>", "<style>td{border:1pt solid red}</style></head>"), &new);
    assert!(o.contains("<table>") && w.is_empty(), "{w:?}{o}");
    // Of somebody else, with what else the tag says left out.
    let h = ours(&format!("<table class=x BORDER=2 style='width:9pt; border-color: red;border-image:url(a;b)' rules=\"all\" onclick=\"a()\">{row}<table>{row}"));
    let (o, w) = trip(h.as_bytes(), Format::Html);
    let o = String::from_utf8(o).unwrap();
    assert!(o.contains("<table border=\"2\" style=\"border-color: red\" rules=\"all\">") && o.contains("<table>") && w.is_empty(), "{w:?}{o}");
    // And at a side.
    let h = ours(&format!("<table align=right border=1 style=\"border-collapse:collapse\">{row}"));
    let o = String::from_utf8(trip(h.as_bytes(), Format::Html).0).unwrap();
    assert!(o.contains("<table border=\"1\" style=\"float:right;") && o.contains(";border-collapse:collapse\">"), "{o}");
    assert_eq!(html(&o), o);
}
/// What the program itself gives to what it opens is not something that is lost, and a line has its tag.
#[test]
fn a_page_that_loses_nothing_says_nothing() {
    let parts = [
        "<hr>\n",
        "<blockquote>\n<p>quoted</p>\n</blockquote>\n",
        "<pre><code>let a = 1;</code></pre>\n",
        "<!-- a comment -->\n",
        "<form action=\"x\"><input name=\"a\"></form>\n",
        "<h1>One</h1>\n",
        "<h5>Five</h5>\n",
        "<ul>\n<li>a\n<ul>\n<li>b</li>\n</ul>\n</li>\n</ul>\n",
        "<table>\n<tr><th>a</th><th>b</th></tr>\n</table>\n",
        "<p style=\"text-align:center\"><a href=\"https://example.com/\">link</a></p>\n",
        "<p style=\"background-color:#ffeecc\">with <mark>a mark</mark></p>\n",
        "<h2 style=\"background-color:#ddeeff\">Two</h2>\n",
        "<ul>\n<li><p style=\"background-color:#ddeeff\">c</p></li>\n</ul>\n",
        "<table>\n<tr><td style=\"background-color:#ddeeff\">a</td><td>b</td></tr>\n</table>\n",
    ];
    for x in parts.iter().map(|x| x.to_string()).chain([parts.concat()]) {
        let h = format!("<html><head></head>\n<body>\n<p>before</p>\n{x}<p>after</p>\n</body></html>\n");
        let (o, w) = trip(h.as_bytes(), Format::Html);
        assert_eq!((String::from_utf8(o).unwrap(), w), (h, vec![]));
    }
    // A new one, and saved again before it is closed.
    let mut e = Editor::from_package(crate::blank::template()).unwrap();
    let s = e.start();
    let s = e.write((s, s), "one", &[]).unwrap();
    let s = e.insert_line(s).unwrap();
    let s = e.write(s, "two", &[]).unwrap();
    e.insert_table(s, 2, 2).unwrap();
    let (h, w) = crate::export::page(&e.doc, "t");
    assert!(w.is_empty() && h.contains("<hr>") && h.contains("<table border"), "{w:?}\n{h}");
    let (o, w) = from_document(&e.doc, Format::Html, Some(h.as_bytes()), "t");
    let o = String::from_utf8(o).unwrap();
    assert!(w.is_empty() && o.contains("<hr>") && o.contains("<table border"), "{w:?}\n{o}");
    assert!(new_page(&mut e).1.is_empty());
    assert!(String::from_utf8(from_document(&e.doc, Format::Markdown, None, "t").0).unwrap().contains("\n---\n"));
    // Neither does opening it, also with the look of its letters and cells; what does not go back does.
    let told = |x: &str| to_docx(x.as_bytes(), Format::Html).unwrap().1;
    assert!(told(&h).is_empty() && told(&o).is_empty(), "{:?}", told(&h));
    let kept = "<p style=\"text-align:center\">a <span style=\"color:#ff0000;background-color:#ffff00;font-family:'Lato';font-size:14pt\">b</span></p>\n<table border=\"1\" style=\"border-collapse:collapse\">\n<tr><th>x</th><th style=\"background-color:#00ff00\">y</th></tr>\n</table>\n";
    let page = |x: &str| format!("<html><head></head>\n<body>\n{x}<p>end</p>\n</body></html>\n");
    assert_eq!((told(&page(kept)), String::from_utf8(trip(page(kept).as_bytes(), Format::Html).0).unwrap()), (vec![], page(kept)));
    for x in ["<p style=\"margin:3pt\">a</p>", "<p style=\"background-color:red\">a</p>", "<table style=\"width:50%\"><tr><td>a</td></tr></table>", "<p class=\"x\">a</p>", "<p><span style=\"color:#f00;letter-spacing:2pt\">a</span></p>"] {
        assert_eq!(told(&page(x)).len(), 1, "{x}");
    }
    // What is really lost is still said.
    let mut e = Editor::new(to_docx(o.as_bytes(), Format::Html).unwrap().0).unwrap();
    let s = e.start();
    e.paragraphs_with((s, s), &crate::edit::ParaFormat::Level(1)).unwrap();
    assert_eq!(from_document(&e.doc, Format::Html, Some(o.as_bytes()), "t").1.len(), 1);
}
/// The title of a table is a paragraph beside it, and its title again when it is saved.
#[test]
fn a_table_has_its_title() {
    let page = |head: &str, x: &str| format!("<html><head>{head}</head>\n<body>\n<p>one</p>\n{x}<p>end</p>\n</body></html>\n");
    let texts = |s: &str| {
        let mut v = vec![];
        crate::all_paragraphs(&document(&to_docx(s.as_bytes(), Format::Html).unwrap().0), &mut |p| v.push(p.text()));
        v
    };
    let row = "<tr><td>a</td></tr>\n</table>\n";
    let above = ["one", "The title", "a", "end"];
    let below = ["one", "a", "The title", "end"];
    let bottom = "<style>caption{caption-side:bottom;text-align:left}</style>";
    for (head, x, seen) in [
        ("", format!("<table border=\"1\">\n<caption>The <b>title</b></caption>\n<colgroup><col width=\"9\"></colgroup>\n{row}"), above),
        ("", format!("<table>\n<caption style=\"text-align:right;caption-side:bottom\">The title</caption>\n{row}"), below),
        (bottom, format!("<table>\n<caption>The title</caption>\n{row}"), below),
        (bottom, format!("<table>\n<caption style=\"caption-side:top\">The title</caption>\n{row}"), above),
        ("<style>table{caption-side:bottom}</style>", format!("<table>\n<caption>The title</caption>\n{row}"), below),
        ("", format!("<blockquote>\n<table>\n<caption>The title</caption>\n{row}</blockquote>\n"), above),
    ] {
        let h = page(head, &x);
        assert_eq!(texts(&h), seen, "{x}");
        let (o, w) = trip(h.as_bytes(), Format::Html);
        assert_eq!((String::from_utf8(o).unwrap(), w), (h.clone(), vec![]));
        assert!(to_docx(h.as_bytes(), Format::Html).unwrap().1.is_empty(), "{x}");
    }
    // Written in some other way, and what is between the rows or before a cell.
    for (x, seen) in [
        ("<table><caption align=bottom><p>The title</caption><tr><td>a</table>", &below[..]),
        ("<table><caption>The title<tr><td>a</table>", &above),
        ("<table><caption>The title<tbody><tr><td>a</table>", &above),
        ("<table><tr>The title<td>a</td></tr> \n&nbsp;</table>", &above),
        ("<table><caption> </caption><tr><td>a</table>", &["one", "a", "end"]),
        ("<table><caption>The title</caption></table>", &["one", "The title", "end"]),
        ("<table><tr><td>a<caption>b</caption></td></tr></table>", &["one", "a", "end"]),
    ] {
        let t = texts(&page("", x));
        assert_eq!(t.iter().map(|t| t.split('\n').next().unwrap()).collect::<Vec<_>>(), seen, "{x}");
        let o = html(&page("", x));
        assert_eq!((texts(&o), html(&o)), (t, o.clone()), "{x}");
    }
    // Without its table it is a paragraph.
    let (docx, _) = to_docx(page("", &format!("<table>\n<caption>The title</caption>\n{row}")).as_bytes(), Format::Html).unwrap();
    let mut d = document(&docx);
    d.sections[0].blocks.retain(|b| !matches!(b, crate::Block::Table(_)));
    let o = String::from_utf8(from_document(&d, Format::Html, None, "t").0).unwrap();
    assert!(o.contains("<p style=\"text-align:center\">The title</p>") && !o.contains("<caption"), "{o}");
}
/// Each table has its own lines, whatever happens to the others, also after saving more than once.
#[test]
fn a_table_does_not_take_the_lines_of_another() {
    let table = |tag: &str, cells: usize| format!("<table{tag}>\n<tr>{}</tr>\n</table>\n", "<td>a</td>".repeat(cells));
    let (one, red, five) = (" border=\"1\"", " border=\"1\" bordercolor=\"red\"", " border=\"5\"");
    let h = format!("<html><head></head>\n<body>\n<p>first</p>\n{}<p>middle</p>\n{}<p>end</p>\n{}<p>last</p>\n</body></html>\n", table(one, 2), table(red, 3), table(five, 3));
    let tags = |o: &str| o.split("<table").skip(1).map(|t| t.split('>').next().unwrap().to_string()).collect::<Vec<_>>();
    let open = || Editor::new(to_docx(h.as_bytes(), Format::Html).unwrap().0).unwrap();
    let place = |e: &Editor, k: usize| {
        let crate::Block::Table(t) = e.doc.sections[0].blocks.iter().filter(|b| matches!(b, crate::Block::Table(_))).nth(k).unwrap() else { panic!() };
        let crate::Block::Paragraph(p) = &t.rows[0].cells[0].blocks[0] else { panic!() };
        crate::edit::TextPos { p: p.id, i: 0 }
    };
    let saved = |e: &mut Editor, old: &str| {
        let (b, w) = from_document(&document(&e.bytes().unwrap()), Format::Html, Some(old.as_bytes()), "t");
        assert!(w.is_empty(), "{w:?}");
        String::from_utf8(b).unwrap()
    };
    // With as many columns as the next one.
    let mut e = open();
    e.insert_column(place(&e, 0), true).unwrap();
    let o = saved(&mut e, &h);
    assert_eq!(tags(&o), [one, red, five]);
    assert_eq!(saved(&mut e, &o), o);
    // Without the first one, with one more, and with a copy of the last one.
    e.remove_table(place(&e, 0)).unwrap();
    let o = saved(&mut e, &o);
    assert_eq!(tags(&o), [red, five]);
    let s = e.start();
    e.insert_table((s, s), 1, 3).unwrap();
    let o = saved(&mut e, &o);
    assert_eq!(tags(&o), [LINES_NEW, red, five]);
    assert_eq!(saved(&mut e, &o), o);
}
const LINES_NEW: &str = " border=\"1\" cellspacing=\"0\" cellpadding=\"4\" style=\"border-collapse:collapse\"";
/// A table left without lines has none when the page is opened again, and those that are drawn are there.
#[test]
fn a_table_without_lines_stays_without_them() {
    use crate::edit::{CellLine, LineKind, Sides};
    let edges = |e: &Editor| crate::unsaid::has_lines(e.doc.sections[0].blocks.iter().find_map(|b| if let crate::Block::Table(t) = b { Some(t) } else { None }).unwrap());
    for (head, tag, drawn) in [("", " border=\"1\" cellpadding=\"3\" rules=\"all\"", true), ("", "", true), ("", " border=\"0\" cellpadding=\"3\"", false), ("<style>td{border:1pt solid red}</style>", "", true), ("<style>td{border:1pt solid red}</style>", " border=\"0\"", true)] {
        let h = format!("<html><head>{head}</head>\n<body>\n<table{tag}>\n<tr><td>a</td><td>b</td></tr>\n</table>\n<p>end</p>\n</body></html>\n");
        let mut e = Editor::new(to_docx(h.as_bytes(), Format::Html).unwrap().0).unwrap();
        assert_eq!(edges(&e), drawn, "{tag}");
        assert_eq!(html(&h), h);
        let mut old = h.clone();
        for on in [!drawn, drawn, !drawn] {
            let a = e.start();
            let all = (a, crate::edit::TextPos { p: e.neighbor(a.p, 1).unwrap(), i: 1 });
            let line = on.then_some(CellLine { kind: LineKind::Single, width: 0.5, color: 0xA6_A6A6 });
            e.cell_borders(all, Sides { top: true, bottom: true, left: true, right: true, rows: true, columns: true }, line).unwrap();
            assert_eq!(edges(&e), on, "{tag}");
            let (b, w) = from_document(&document(&e.bytes().unwrap()), Format::Html, Some(old.as_bytes()), "t");
            let o = String::from_utf8(b).unwrap();
            assert!(w.is_empty(), "{tag} {on}: {w:?}\n{o}");
            if on == drawn {
                assert_eq!(o, h);
            }
            let (docx, told) = to_docx(o.as_bytes(), Format::Html).unwrap();
            assert!(told.is_empty(), "{told:?}{o}");
            assert_eq!((edges(&Editor::new(docx).unwrap()), html(&o)), (on, o.clone()), "{tag} {on}: {o}");
            old = o;
        }
    }
    // With lines of its cells, it has them.
    let h = "<table border=0><tr><td style=\"border:1px solid red\">a</td></tr></table>";
    assert!(edges(&Editor::new(to_docx(h.as_bytes(), Format::Html).unwrap().0).unwrap()));
}
/// The look of a line across goes back to it, or it is said that it does not.
#[test]
fn a_line_across_has_its_look() {
    let page = |x: &str| format!("<html><head></head>\n<body>\n<p>one</p>\n{x}\n<p>end</p>\n</body></html>\n");
    for x in ["<hr style=\"border:none;border-top:3px solid red\">", "<hr width=\"50%\" size=\"4\">", "<hr noshade=\"\">\n<hr>\n<hr style=\"color:#f00\">\n<hr style=\"color:#f00\">"] {
        let (o, w) = trip(page(x).as_bytes(), Format::Html);
        assert_eq!((String::from_utf8(o).unwrap(), w), (page(x), vec![]));
        assert!(to_docx(page(x).as_bytes(), Format::Html).unwrap().1.is_empty());
    }
    assert!(html(&page("<HR SIZE=2 STYLE='margin:0;\n  color: red' onclick=\"x()\"/>")).contains("<hr size=\"2\" style=\"margin:0; color: red\">"));
    for x in ["<hr class=\"x\">".to_string(), format!("<hr style=\"color:{}\">", "x".repeat(300))] {
        assert_eq!((html(&page(&x)), to_docx(page(&x).as_bytes(), Format::Html).unwrap().1.len()), (page("<hr>"), 1), "{x}");
    }
}
/// What a document of others says of its tables and its lines writes nothing else in the page.
#[test]
fn what_goes_with_a_table_is_not_trusted() {
    let h = "<html><head></head>\n<body>\n<table border=\"1\">\n<colgroup><!-- mine --><col width=\"9\"></colgroup>\n<tr><td>a</td></tr>\n</table>\n<hr width=\"9\">\n<p>end</p>\n</body></html>\n";
    let d = document(&to_docx(h.as_bytes(), Format::Html).unwrap().0);
    let write = |web: &str, look: &str, old: &str| {
        let mut d = d.clone();
        for b in &mut d.sections[0].blocks {
            match b {
                crate::Block::Table(t) => t.web = Some(web.into()),
                crate::Block::Paragraph(p) if p.prop.style.starts_with("HorizontalRule-") => p.prop.style = format!("HorizontalRule-{look}").into(),
                _ => {}
            }
        }
        String::from_utf8(from_document(&d, Format::Html, Some(old.as_bytes()), "t").0).unwrap()
    };
    for bad in ["<script>x()</script>", "<col onclick=\"x()\">", "<col><img src=x onerror=x()>", "<col a=\"", "x()"] {
        for web in [format!("1 border=\"1\">{bad}"), format!(" border=\"1\" onclick=\"x()\"{bad}"), format!("{bad}>{bad}")] {
            let o = write(&web, &format!(" width=\"9\" onclick=\"x()\">{bad}"), "<p></p>");
            assert!(!o.contains("x()") && !o.contains("script") && !o.contains("a=\""), "{web}: {o}");
        }
    }
    assert_eq!(html(h), h);
    assert!(write("1 border=\"1\"><colgroup><col width=\"5\"></colgroup>", " width=\"9\"", "").contains("<table border=\"1\">\n<colgroup><col width=\"5\"></colgroup>"));
}
/// Thousands of different ones take no longer.
#[test]
fn many_different_tables_and_lines_across() {
    let one = |k: usize| format!("<table><col data-x=\"{k}\"><tr><td>a</td></tr></table><hr width=\"{k}\">\n");
    let h = format!("<html><head></head>\n<body>\n{}</body></html>\n", (0..40_000).map(one).collect::<String>());
    let time = testdir::CpuTimer::start();
    let o = html(&h);
    assert!(o.contains("data-x=\"39999\"") && o.contains("<hr width=\"9\">"));
    assert!(time.elapsed().as_secs_f32() < 20., "{:?}", time.elapsed());
}
/// A rule that says that something is not bold, when it would not be anyway, says nothing of its letters.
#[test]
fn what_is_not_bold_does_not_become_it() {
    for w in ["400", "300", "normal"] {
        for tag in ["p", "td", "li", "caption", "p,td,h1,th"] {
            let h = format!("<html><head><style>{tag}{{font-weight:{w}}}</style></head>\n<body>\n<h1>T</h1>\n<p>one</p>\n<ul>\n<li>item</li>\n</ul>\n<table border=\"1\">\n<caption>cap</caption>\n<tr><th>h</th></tr>\n<tr><td>a</td></tr>\n</table>\n<p>end</p>\n</body></html>\n");
            assert_eq!(html(&h), h, "{tag} {w}");
        }
    }
}
/// The lines that a table of Excel gives to its cells with classes, that go, are said in its tag.
#[test]
fn lines_of_classes_are_kept() {
    for (rule, tag) in [(".x{border:.5pt solid windowtext}", "<table border=0 cellpadding=0 cellspacing=0>"), ("td{border:none}.x{border:.5pt solid windowtext}", "<table border=0>"), ("", "<table border=0>")] {
        let cell = if rule.is_empty() { "<td style='border:1px solid black'>" } else { "<td class=x>" };
        let h = format!("<html><head><style>{rule}</style></head>\n<body>\n{tag}<tr>{cell}a</td>{cell}b</td></tr></table>\n</body></html>\n");
        let o = html(&h);
        assert!(o.contains("<table border=\"1\"") && o.contains("<td style=\"border:.5pt solid\">a") == rule.contains("none"), "{o}");
        assert_eq!(html(&o), o);
    }
}
/// With another column, what was said of each one is not that of those that are there.
#[test]
fn the_widths_of_other_columns_go() {
    let h = "<html><head></head>\n<body>\n<table border=\"1\">\n<colgroup><col width=\"9\"><col width=\"5\"></colgroup>\n<tr><td>a</td><td>b</td></tr>\n</table>\n<p>end</p>\n</body></html>\n";
    assert_eq!(html(h), h);
    let mut d = document(&to_docx(h.as_bytes(), Format::Html).unwrap().0);
    for b in &mut d.sections[0].blocks {
        if let crate::Block::Table(t) = b {
            t.grid.truncate(1);
            t.rows.iter_mut().for_each(|r| r.cells.truncate(1));
        }
    }
    let o = String::from_utf8(from_document(&d, Format::Html, Some(h.as_bytes()), "t").0).unwrap();
    assert!(!o.contains("<col") && o.contains("<tr><td>a</td></tr>"), "{o}");
}
/// The figures of Excel are to the right though the rule of its cells says something that is not an alignment.
#[test]
fn figures_of_excel_are_to_the_right() {
    let o = html("<style>td{text-align:general}</style><table border=1><tr><td align=right>7</td></tr></table><p>x</p>");
    assert!(o.contains("<td style=\"text-align:right\">7</td>"), "{o}");
}
/// Lines around a table, or under some of its cells, are not a grid.
#[test]
fn some_lines_are_not_a_grid() {
    let h = "<html><head><style>td{border:none}</style></head>\n<body>\n<table border=\"1\">\n<tr><td>a</td><td>b</td></tr>\n</table>\n<p>x</p>\n</body></html>\n";
    assert_eq!(html(h), h);
    let some = html("<table border=0><tr><td>a</td><td>b</td><td style='border-bottom:1px solid'>c</td></tr></table><p>x</p>");
    assert!(some.contains("<table border=\"0\">"), "{some}");
    let all = html("<table><tr><td style='border:1px solid'>a</td></tr></table><p>x</p>");
    assert!(all.contains("<table border=\"1\""), "{all}");
}
/// The bold of a rule is taken off.
#[test]
fn the_bold_of_a_rule_is_taken_off() {
    let h = "<html><head><style>p{font-weight:bold;font-style:italic}</style></head>\n<body>\n<p>uno</p>\n</body></html>\n";
    let mut d = document(&to_docx(h.as_bytes(), Format::Html).unwrap().0);
    for b in &mut d.sections[0].blocks {
        if let crate::Block::Paragraph(p) = b {
            p.chunks.iter_mut().for_each(|c| c.prop = std::sync::Arc::new(crate::PropC { bold: false, italic: false, ..(*c.prop).clone() }));
        }
    }
    let o = String::from_utf8(from_document(&d, Format::Html, Some(h.as_bytes()), "t").0).unwrap();
    assert!(o.contains("<span style=\"font-weight:normal;font-style:normal\">uno</span>"), "{o}");
    assert_eq!(html(&o), o);
}

/// What is behind a paragraph, and what is marked, is read and goes back as it was.
#[test]
fn the_colour_behind_a_paragraph_and_a_mark() {
    let kept = "<p style=\"background-color:#ffee00\">uno <mark>dos</mark> tres</p>\n<h2 style=\"text-align:center;background-color:#00ffcc\">t</h2>\n<ul>\n<li><p style=\"background-color:#eeeeee\">a</p></li>\n<li>b</li>\n</ul>\n<p>fin</p>\n";
    let page = |x: &str, css: &str| format!("<html><head><style>{css}</style></head><body>\n{x}</body></html>");
    let trip = |s: &str| {
        let (docx, w) = to_docx(s.as_bytes(), Format::Html).unwrap();
        let d = document(&docx);
        let mut v = vec![];
        crate::all_paragraphs(&d, &mut |p| v.push((p.prop.background, p.chunks.iter().find(|c| c.prop.background.is_some()).map(|c| c.prop.background.unwrap()))));
        (String::from_utf8(from_document(&d, Format::Html, Some(s.as_bytes()), "").0).unwrap(), v, w)
    };
    let (out, seen, w) = trip(&page(kept, ""));
    assert_eq!(out, page(kept, ""));
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(seen, [(Some(0xFF_EE00), Some(0xFF_FF00)), (Some(0x00_FFCC), None), (Some(0xEE_EEEE), None), (None, None), (None, None)]);
    // Those of the rules and of what is around are seen too, and what a rule says is not said again.
    let (out, seen, _) = trip(&page("<p>a <mark>m</mark></p>\n<div style=\"background:#abcdef\"><h1>b</h1></div>\n", "p{background:#112233} mark{background:#ffc0cb}"));
    assert_eq!(seen, [(Some(0x11_2233), Some(0xFF_C0CB)), (Some(0xAB_CDEF), None)]);
    assert!(out.contains("<p>a <mark>m</mark></p>\n<h1 style=\"background-color:#abcdef\">b</h1>"), "{out}");
    // A paragraph of a cell gives it to the cell.
    let (out, ..) = trip(&page("<table border=\"1\"><tr><td><p style=\"background-color:#abcdef\">a</p></td></tr></table>", ""));
    assert!(out.contains("<td style=\"background-color:#abcdef\">a</td>"), "{out}");
}
