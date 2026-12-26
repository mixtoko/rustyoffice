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
    assert!(o.contains(&format!("<table>\n{cols}\n<tr><td>a</td>")) && o.matches("<colgroup").count() == 1, "{o}");
    // Without the other table they are still of this one.
    let blocks = &mut d.sections[0].blocks;
    let k = blocks.iter().position(|b| matches!(b, crate::Block::Table(_))).unwrap();
    blocks.remove(k);
    assert!(saved(&d).contains(&format!("{cols}\n<tr><td>a</td>")));
}
