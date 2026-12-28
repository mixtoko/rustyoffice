//! What a presentation of LibreOffice keeps however many times it goes from one program to the other.
use super::drawing_tests::part;
use super::tests::relayout;

/// A presentation as LibreOffice writes it: a master with its styles, and what a test puts in it.
fn deck(styles: &str, automatic: &str, master: &str, pages: &str) -> Vec<u8> {
    let b = super::tests::native_odp();
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:presentation=\"urn:oasis:names:tc:opendocument:xmlns:presentation:1.0\"";
    relayout(&b, &|n, x| match n {
        "styles.xml" => format!(
            r##"<office:document-styles {ns} office:version="1.3"><office:styles><style:default-style style:family="graphic"><style:text-properties fo:font-family="Liberation Serif" fo:font-size="18pt"/></style:default-style><style:style style:name="standard" style:family="graphic"><style:graphic-properties draw:fill-color="#112233"/></style:style>{styles}</office:styles><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="28cm" fo:page-height="15.75cm"/></style:page-layout>{automatic}</office:automatic-styles><office:master-styles><style:master-page style:name="Home" style:page-layout-name="PM1">{master}</style:master-page></office:master-styles></office:document-styles>"##
        ),
        "content.xml" => format!(r#"<office:document-content {ns} office:version="1.3"><office:body><office:presentation>{pages}</office:presentation></office:body></office:document-content>"#),
        _ => x,
    })
}
/// Open, save and open again, twice.
fn turns(b: &[u8]) -> [String; 2] {
    let one = super::from_pptx(&super::to_pptx(b).unwrap().bytes).unwrap().bytes;
    let two = super::from_pptx(&super::to_pptx(&one).unwrap().bytes).unwrap().bytes;
    [one, two].map(|b| part(&b, "styles.xml") + &part(&b, "content.xml"))
}
fn frame(class: &str, style: &str, at: &str, text: &str) -> String {
    format!(r#"<draw:frame presentation:style-name="{style}" {at} presentation:class="{class}"><draw:text-box>{text}</draw:text-box></draw:frame>"#)
}
const TITLE: &str = r#"svg:x="1.4cm" svg:y="0.6cm" svg:width="25cm" svg:height="2.6cm""#;
const BELOW: &str = r#"svg:x="1.4cm" svg:y="3.6cm" svg:width="25cm" svg:height="9cm""#;

#[test]
fn the_footer_of_a_master_keeps_its_letter() {
    let styles = r#"<style:style style:name="Home-backgroundobjects" style:family="presentation"/>"#;
    let foot = r#"svg:x="9cm" svg:y="14cm" svg:width="8cm" svg:height="1cm""#;
    let by_paragraph = r#"<style:style style:name="MP1" style:family="paragraph"><style:text-properties fo:font-size="13pt"/></style:style>"#;
    let by_span = r#"<style:style style:name="MT1" style:family="text"><style:text-properties fo:font-size="13pt"/></style:style>"#;
    // LibreOffice leaves a space beside it when it had one.
    let spaced = r#"<text:p><text:span text:style-name="MT1"><text:s/></text:span><text:span text:style-name="MT1"><presentation:footer/></text:span></text:p>"#;
    for (style, text) in [(by_span, spaced), (by_paragraph, r#"<text:p text:style-name="MP1"><presentation:footer/></text:p>"#), (by_span, r#"<text:p><text:span text:style-name="MT1"><presentation:footer/></text:span></text:p>"#)] {
        let b = deck(styles, style, &frame("footer", "Home-backgroundobjects", foot, text), r#"<draw:page draw:name="One" draw:master-page-name="Home"/>"#);
        for x in turns(&b) {
            let name = x.split("<presentation:footer/></text:span>").next().unwrap().rsplit("text:style-name=\"").next().unwrap().split('"').next().unwrap();
            let own = x.split(&format!("style:name=\"{name}\"")).nth(1).unwrap().split("</style:style>").next().unwrap();
            assert!(own.contains("fo:font-size=\"13pt\"") && own.contains("Liberation Serif"), "{own}");
        }
    }
}

#[test]
fn a_subtitle_is_where_its_master_says() {
    let styles = r#"<style:style style:name="Home-subtitle" style:family="presentation"><style:graphic-properties draw:textarea-vertical-align="middle"/></style:style>"#;
    let page = format!(r#"<draw:page draw:name="One" draw:master-page-name="Home">{}{}</draw:page>"#, frame("title", "Home-title", TITLE, "<text:p>Welcome</text:p>"), frame("subtitle", "Home-subtitle", BELOW, "<text:p>To all</text:p>"));
    for x in turns(&deck(styles, "", "", &page)) {
        let frame = x.split("To all").next().unwrap().rsplit("<draw:frame").next().unwrap();
        let name = frame.split("presentation:style-name=\"").nth(1).unwrap().split('"').next().unwrap();
        assert!(x.split(&format!("style:name=\"{name}\"")).nth(1).unwrap().split("</style:style>").next().unwrap().contains("vertical-align=\"middle\""), "{frame}");
    }
}

#[test]
fn slides_say_their_layout_and_make_no_masters() {
    let (title, body) = (frame("title", "Home-title", TITLE, ""), frame("outline", "Home-outline1", BELOW, ""));
    let say = |class: &str, at: &str| frame(class, &format!("Home-{class}"), at, "<text:p>Words</text:p>");
    let page = |v: &str| format!(r#"<draw:page draw:master-page-name="Home">{v}</draw:page>"#);
    let pages = page(&(say("title", TITLE) + &say("outline", BELOW))) + &page(&(say("title", TITLE) + &say("subtitle", BELOW))) + &page(&say("title", TITLE)) + &page("");
    let styles = r##"<style:style style:name="Home-subtitle" style:family="presentation"><style:text-properties fo:color="#abcdef"/></style:style>"##;
    for x in turns(&deck(styles, "", &(title + &body), &pages)) {
        assert_eq!(x.matches("<style:master-page ").count(), 1, "{x}");
        let given: Vec<&str> = x.split("<draw:page ").skip(1).map(|p| p.split('>').next().unwrap().split("page-layout-name=\"").nth(1).map_or("", |n| n.split('"').next().unwrap())).collect();
        assert_eq!(given, ["AL2T1", "AL1T0", "AL4T19", ""]);
        assert!(given.iter().filter(|n| !n.is_empty()).all(|n| x.contains(&format!("<style:presentation-page-layout style:name=\"{n}\">"))));
        assert!(x.split("style:name=\"Patron1-subtitle\"").nth(1).unwrap().split("</style:style>").next().unwrap().contains("#abcdef"));
    }
}

#[test]
fn a_table_with_no_design_looks_as_the_shapes() {
    let cell = |t: &str| format!("<table:table-cell><text:p>{t}</text:p></table:table-cell>");
    let table = |name: &str| format!(r#"<draw:page draw:master-page-name="Home"><draw:frame {BELOW}><table:table{name}><table:table-column/><table:table-row table:default-cell-style-name="standard">{}</table:table-row></table:table></draw:frame></draw:page>"#, cell("Plan"));
    for x in turns(&deck("", "", "", &table(""))) {
        assert!(x.split("<table:table-cell").count() > 1 && x.contains("draw:fill-color=\"#112233\""), "{x}");
    }
}

#[test]
fn the_margins_of_a_page_are_kept() {
    let margins = r#"fo:margin-top="1cm" fo:margin-bottom="2cm" fo:margin-left="1.5cm" fo:margin-right="0.5cm""#;
    let b = relayout(&deck("", "", "", r#"<draw:page draw:master-page-name="Home"/>"#), &|n, x| if n == "styles.xml" { x.replace("<style:page-layout-properties ", &format!("<style:page-layout-properties {margins} ")) } else { x });
    for x in turns(&b) {
        assert!(x.split("style:name=\"PM1\"").nth(1).unwrap().split("/>").next().unwrap().contains(margins), "{x}");
    }
}

#[test]
fn a_link_in_a_title_looks_as_the_title() {
    let styles = r##"<style:style style:name="Home-title" style:family="presentation"><style:text-properties fo:color="#1c4587"/></style:style>"##;
    let link = r#"<text:p><text:a xmlns:xlink="http://www.w3.org/1999/xlink" xlink:type="simple" xlink:href="https://example.org/">site</text:a></text:p>"#;
    let page = format!(r#"<draw:page draw:master-page-name="Home">{}</draw:page>"#, frame("title", "Home-title", TITLE, link));
    let b = deck(styles, "", "", &page);
    let slide = part(&super::to_pptx(&b).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(slide.contains("1C4587") && slide.contains("u=\"none\""), "{slide}");
    for x in turns(&b) {
        let run = x.split("https://example.org/").next().unwrap().rsplit("<text:p").next().unwrap();
        for name in run.split("<text:span text:style-name=\"").skip(1).map(|n| n.split('"').next().unwrap()) {
            let own = x.split(&format!("style:name=\"{name}\"")).nth(1).unwrap().split("</style:style>").next().unwrap();
            assert!(!own.contains("text-underline-style=\"solid\"") && (!own.contains("fo:color") || own.contains("#1c4587")), "{own}");
        }
    }
}

#[test]
fn an_automatic_colour_is_still_so() {
    let own = r##"<style:style style:name="dark" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#101010"/></style:style><style:style style:name="light" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#fefefe"/></style:style><style:style style:name="Home-title" style:family="presentation"><style:text-properties style:use-window-font-color="true"/></style:style>"##;
    let shape = |s: &str| format!(r#"<draw:custom-shape draw:style-name="{s}" {BELOW}><text:p>On {s}</text:p></draw:custom-shape>"#);
    let page = format!(r#"<draw:page draw:master-page-name="Home">{}{}{}</draw:page>"#, frame("title", "Home-title", TITLE, "<text:p>Hello</text:p>"), shape("dark"), shape("light"));
    let b = deck(own, "", "", &page);
    // It is seen in white over something dark.
    let slide = part(&super::to_pptx(&b).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(slide.split("On dark").next().unwrap().contains(r#"<a:sysClr val="window" lastClr="FFFFFF"/>"#), "{slide}");
    for x in turns(&b) {
        assert!(!x.contains("fo:color=\"#ffffff\"") && !x.contains("fo:color=\"#000000\"") && x.matches("style:use-window-font-color=\"true\"").count() > 2, "{x}");
    }
}

/// Its layout has no place for one: it was seen as the text of the master, and joined with the master
/// of the title slides it went on as a subtitle, centred and without its bullet.
#[test]
fn a_subtitle_pasted_among_text_stays_as_it_was_seen() {
    let styles = r##"<style:style style:name="Home-subtitle" style:family="presentation"><style:paragraph-properties fo:text-align="center"/><style:text-properties fo:font-size="30pt"/></style:style><style:style style:name="Home-outline1" style:family="presentation"><style:paragraph-properties fo:text-align="start"/><style:text-properties fo:font-size="20pt"/></style:style>"##;
    let frame = |class: &str, y: u8, t: &str| format!(r#"<draw:frame svg:x="2cm" svg:y="{y}cm" svg:width="24cm" svg:height="4cm" presentation:style-name="Home-{}" presentation:class="{class}"><draw:text-box><text:p>{t}</text:p></draw:text-box></draw:frame>"#, if class == "outline" { "outline1" } else { class });
    let master = frame("title", 1, "") + &frame("outline", 6, "");
    let page = |n: &str, class: &str| format!(r#"<draw:page draw:name="{n}" draw:master-page-name="Home">{}{}</draw:page>"#, frame("title", 1, "Uno"), frame(class, 6, "Dos"));
    let d = deck(styles, "", &master, &(page("p1", "subtitle") + &page("p2", "outline")));
    let p = super::to_pptx(&d).unwrap().bytes;
    let mut e = presentation::edit::Editor::new(p).unwrap();
    let mut f = render::Fonts::default();
    let subtitle = |e: &mut presentation::edit::Editor, f: &mut render::Fonts, i: usize| e.draw(i, f).unwrap().1.into_iter().find(|s| s.placeholder.as_deref() == Some("subTitle")).unwrap();
    let s = subtitle(&mut e, &mut f, 0);
    let c = e.copy(0, &[(s.id, s.bbox)]).unwrap();
    e.paste(1, &c).unwrap();
    let look = |s: presentation::ShapeView| {
        let t = s.text.unwrap();
        (t.paragraphs[0].align, t.paragraphs[0].bullet, t.checkpoints[0].size)
    };
    let (one, two) = (look(subtitle(&mut e, &mut f, 0)), look(subtitle(&mut e, &mut f, 1)));
    let o = super::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    assert_eq!(part(&o, "styles.xml").matches("<style:master-page ").count(), 1);
    let mut e = presentation::edit::Editor::new(super::to_pptx(&o).unwrap().bytes).unwrap();
    assert_eq!((look(subtitle(&mut e, &mut f, 0)), look(subtitle(&mut e, &mut f, 1))), (one, two));
    assert_ne!(one, two);
}

/// Put on a slide that had none, they are as in its master, also before the file is opened again.
#[test]
fn a_new_footer_is_as_in_its_master() {
    let auto = r##"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:style><style:style style:name="T1" style:family="text"><style:text-properties fo:font-size="11pt" fo:color="#595959"/></style:style>"##;
    let master = r#"<draw:frame svg:x="9cm" svg:y="14cm" svg:width="9cm" svg:height="1cm" presentation:class="footer"><draw:text-box><text:p text:style-name="P1"><text:span text:style-name="T1"><presentation:footer/></text:span></text:p></draw:text-box></draw:frame>"#;
    let p = super::to_pptx(&deck("", auto, master, r#"<draw:page draw:name="p" draw:master-page-name="Home"/>"#)).unwrap().bytes;
    let mut e = presentation::edit::Editor::new(p).unwrap();
    e.set_footer(&[0], &presentation::edit::Footer { text: Some("Pie".into()), ..Default::default() }, false).unwrap();
    let mut f = render::Fonts::default();
    let mut look = |e: &mut presentation::edit::Editor| {
        let t = e.draw(0, &mut f).unwrap().1.into_iter().find(|s| s.placeholder.as_deref() == Some("ftr")).unwrap().text.unwrap();
        (t.paragraphs[0].align, t.checkpoints[0].size, t.checkpoints[0].letter.color)
    };
    assert_eq!(look(&mut e), (1, 11., 0x595959));
    let o = super::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    assert_eq!(look(&mut presentation::edit::Editor::new(super::to_pptx(&o).unwrap().bytes).unwrap()), (1, 11., 0x595959));
}

/// Of the frames of a master LibreOffice only keeps their style: that is what has to say that the text is made to fit.
#[test]
fn a_master_that_makes_its_text_fit_says_it_in_its_style() {
    let fits = r#"<style:style style:name="Home-outline1" style:family="presentation"><style:graphic-properties draw:auto-grow-height="false" draw:fit-to-size="false" style:shrink-to-fit="true"/></style:style>"#;
    let never = r#"<style:style style:name="pr1" style:family="presentation" style:parent-style-name="Home-outline1"><style:graphic-properties draw:auto-grow-height="false" draw:fit-to-size="false" style:shrink-to-fit="false"/></style:style>"#;
    let master = frame("outline", "Home-outline1", BELOW, "<text:p>Outline</text:p>");
    let page = |k: &str, style: &str| format!(r#"<draw:page draw:name="{k}" draw:master-page-name="Home">{}</draw:page>"#, frame("outline", style, BELOW, &format!("<text:p>Text {k}</text:p>")));
    let b = deck(fits, "", &master, &(page("One", "Home-outline1") + &page("Two", "pr1")));
    let b = relayout(&b, &|n, x| if n == "content.xml" { x.replace("<office:body>", &format!("<office:automatic-styles>{never}</office:automatic-styles><office:body>")) } else { x });
    let of = |x: &str, name: &str| x.split(&format!("style:name=\"{name}\"")).nth(1).unwrap().split("</style:style>").next().unwrap().to_string();
    for x in turns(&b) {
        assert!(x.split("style:display-name=\"Home-outline1\"").nth(1).unwrap().split("</style:style>").next().unwrap().contains("style:shrink-to-fit=\"true\""), "{x}");
        let style = |k: &str| of(&x, x.split(&format!("Text {k}<")).next().unwrap().rsplit("presentation:style-name=\"").next().unwrap().split('"').next().unwrap());
        assert!(!style("One").contains("style:shrink-to-fit=\"false\""), "{}", style("One"));
        assert!(style("Two").contains("style:shrink-to-fit=\"false\""), "{}", style("Two"));
    }
}

/// The next shape drawn in LibreOffice was not seen: its style had neither fill nor line once saved here.
#[test]
fn the_next_shape_is_painted_as_the_file_says() {
    let own = r##"<style:style style:name="standard" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.1cm" svg:stroke-color="#127a02" draw:fill="solid" draw:fill-color="#18a303"/></style:style>"##;
    let bare = r#"<style:style style:name="gr1" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="none" draw:fill="none"/></style:style>"#;
    let shape = |style: &str, text: &str, x: u32| format!(r#"<draw:custom-shape draw:style-name="{style}" svg:x="{x}cm" svg:y="4cm" svg:width="3cm" svg:height="2cm"><text:p>{text}</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 Z N"/></draw:custom-shape>"#);
    let b = deck("", "", "", &format!(r#"<draw:page draw:name="One" draw:master-page-name="Home">{}{}</draw:page>"#, shape("standard", "Green", 2), shape("gr1", "Bare", 9)));
    let b = relayout(&b, &|n, x| match n {
        "styles.xml" => x.replace(r##"<style:style style:name="standard" style:family="graphic"><style:graphic-properties draw:fill-color="#112233"/></style:style>"##, own),
        "content.xml" => x.replace("<office:body>", &format!("<office:automatic-styles>{bare}</office:automatic-styles><office:body>")),
        _ => x,
    });
    let of = |x: &str, name: &str| x.split(&format!("style:name=\"{name}\"")).nth(1).unwrap().split("</style:style>").next().unwrap().to_string();
    for x in turns(&b) {
        let standard = of(&x, "standard");
        assert!(["draw:fill=\"solid\"", "draw:fill-color=\"#18a303\"", "svg:stroke-color=\"#127a02\"", "svg:stroke-width=\"0.1cm\""].iter().all(|k| standard.contains(k)), "{standard}");
        let page = x.split("<office:body>").nth(1).unwrap();
        for (text, fill) in [("Green", "draw:fill-color=\"#18a303\""), ("Bare", "draw:fill=\"none\"")] {
            let style = of(&x, page.split(&format!(">{text}<")).next().unwrap().rsplit("draw:style-name=\"").next().unwrap().split('"').next().unwrap());
            assert!(style.contains(fill) && style.contains("draw:stroke="), "{text}: {style}");
        }
    }
    // Without anything of its own, that of LibreOffice.
    let b = presentation::edit::Editor::blank().bytes().unwrap();
    let standard = of(&part(&super::from_pptx(&b).unwrap().bytes, "styles.xml"), "standard");
    assert!(standard.contains("draw:fill-color=\"#729fcf\"") && standard.contains("svg:stroke-color=\"#3465a4\""), "{standard}");
}

/// A page turned with a table and a chart in it: the chart turns for all, and the table says it.
#[test]
fn a_table_and_a_chart_of_a_turned_page() {
    use presentation::edit::Editor;
    let mut f = render::Fonts::default();
    let mut e = Editor::blank_drawing();
    let t = e.insert_table(0, 2, 3).unwrap();
    e.set_boxes(0, &[(t, [40., 20., 300., 60.])]).unwrap();
    let g = ooxml::chart::preset::sample(ooxml::chart::preset::LINES, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let book = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).unwrap();
    let c = e.insert_chart(0, &g, book, &mut f).unwrap();
    e.set_boxes(0, &[(c, [50., 200., 200., 150.])]).unwrap();
    let places = |e: &mut Editor| -> Vec<([f32; 4], f32)> { e.draw(0, &mut render::Fonts::default()).unwrap().1.iter().map(|s| (s.bbox, s.rotation)).collect() };
    for (right, angle) in [(true, 90.), (true, 180.), (false, 90.), (false, 0.), (false, 270.)] {
        e.turn_pages(&[0], right, &mut f).unwrap();
        let was = places(&mut e);
        assert!(was.len() == 2 && was.iter().all(|x| x.1 == angle));
        let out = super::from_pptx_drawing(&e.bytes().unwrap()).unwrap();
        assert_eq!(out.warnings.iter().any(|w| w.contains("las tablas giradas")), angle != 0., "{:?}", out.warnings);
        if let Some(d) = std::env::var_os("ODF_VOLCAR").filter(|_| angle == 90.) {
            std::fs::write(std::path::Path::new(&d).join("turned.odg"), &out.bytes).unwrap();
        }
        let x = part(&out.bytes, "content.xml");
        assert_eq!(x.matches(super::TURN).count(), (angle != 0.) as usize, "{x}");
        assert_eq!(x.split("<table:table").next().unwrap().rsplit("<draw:frame").next().unwrap().matches("draw:transform").count(), 0);
        let b = super::to_pptx(&out.bytes).unwrap().bytes;
        testdir::package::check("a turned page", &b);
        let now = places(&mut Editor::new(b).unwrap());
        for (a, b) in was.iter().zip(&now) {
            assert!((a.1 - b.1).abs() < 0.01 && a.0.iter().zip(b.0).all(|(a, b)| (a - b).abs() < 0.3), "{angle}: {a:?} {b:?}");
        }
    }
}
