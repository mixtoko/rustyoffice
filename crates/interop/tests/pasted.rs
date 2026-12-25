//! What comes from a document of LibreOffice to one of Word carries what only the first has: the file must
//! say that others can go past it, or Word calls it damaged.
use document::compare::{run, Task};
use document::edit::{Editor, ForeignStyles};
use ooxml::Package;

#[test]
fn from_odt_to_docx() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../odf/tests/fixtures");
    let mut own = 0;
    let files = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "odt"));
    let all: Vec<_> = files.map(|f| (f.display().to_string(), std::fs::read(&f).unwrap())).chain([("a letter".to_string(), letter())]).collect();
    for (name, bytes) in all {
        let from = || Package::from_bytes(odf::text::to_docx(&bytes).unwrap().bytes).unwrap();
        let mut said = |what: &str, mut to: Editor| {
            let b = to.bytes().unwrap();
            interop::strict::check(&format!("{name}, {what}"), &b);
            own += testdir::package::parts(&b).unwrap().iter().filter(|p| String::from_utf8_lossy(&p.1).contains("urn:rustyoffice:odf")).count();
        };
        // The whole document, in another.
        let mut to = Editor::blank();
        let at = (to.start(), to.start());
        let patch = run(to.snapshot(), from(), Task::Insert).unwrap();
        to.insert_document(at, patch).unwrap();
        said("inserted", to);
        // Only its styles.
        let mut to = Editor::blank();
        let at = (to.start(), to.start());
        let styles = ForeignStyles::read(from()).unwrap();
        let all: Vec<usize> = (0..styles.list.len()).collect();
        to.import_styles(at, &styles, &all, true).unwrap();
        said("its styles", to);
    }
    assert!(own > 0, "nothing was carried");
}

const SPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\"";

/// A document with text that Word cannot say in each of the places where there is text.
fn letter() -> Vec<u8> {
    let t = |x: &str| format!("<text:p text:style-name=\"P1\">{x} <text:span text:style-name=\"T1\">girado</text:span> <text:page-count style:num-format=\"I\">II</text:page-count></text:p>");
    format!(
        "<?xml version=\"1.0\"?><office:document {SPACES} office:version=\"1.3\" office:mimetype=\"application/vnd.oasis.opendocument.text\"><office:styles><style:style style:name=\"Propio\" style:family=\"paragraph\"><style:text-properties style:text-blinking=\"true\"/></style:style></office:styles>\
         <office:automatic-styles><style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Propio\"><style:paragraph-properties fo:border=\"2pt dash-dot #112233\" loext:word-spacing=\"120%\"/></style:style>\
         <style:style style:name=\"T1\" style:family=\"text\"><style:text-properties style:text-blinking=\"true\" fo:font-weight=\"300\"/></style:style>\
         <text:list-style style:name=\"L1\"><text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"1\"><style:text-properties style:text-emphasize=\"disc below\"/></text:list-level-style-number></text:list-style>\
         <style:page-layout style:name=\"pm1\" style:page-usage=\"mirrored\"><style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"29.7cm\" fo:margin=\"2cm\"/><style:header-style><style:header-footer-properties fo:min-height=\"1cm\" fo:border=\"2pt dash-dot #112233\"/></style:header-style></style:page-layout></office:automatic-styles>\
         <office:master-styles><style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\"><style:header>{}</style:header></style:master-page></office:master-styles>\
         <office:body><office:text><text:tracked-changes><text:changed-region text:id=\"c1\"><text:insertion><office:change-info><dc:creator>Ana</dc:creator><dc:date>2026-12-24T10:00:00</dc:date></office:change-info></text:insertion></text:changed-region></text:tracked-changes>\
         <text:p>uno</text:p><text:p>dos<text:change-start text:change-id=\"c1\"/><text:span text:style-name=\"T1\">nuevo</text:span><text:change-end text:change-id=\"c1\"/><text:note text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body>{}</text:note-body></text:note><office:annotation><dc:creator>Ana</dc:creator>{}</office:annotation></text:p>\
         <text:list text:style-name=\"L1\"><text:list-item>{}</text:list-item></text:list></office:text></office:body></office:document>",
        t("encabezado"), t("nota"), t("comentario"), t("lista")
    )
    .into_bytes()
}
/// The parts of a file that have something only of this program.
fn with_ours(b: &[u8]) -> Vec<String> {
    testdir::package::parts(b).unwrap().into_iter().filter(|p| String::from_utf8_lossy(&p.1).contains("urn:rustyoffice:odf")).map(|p| p.0).collect()
}

#[test]
fn every_place_of_an_odt_to_docx() {
    let from = || Package::from_bytes(odf::text::to_docx(&letter()).unwrap().bytes).unwrap();
    let whole = odf::text::to_docx(&letter()).unwrap().bytes;
    interop::strict::check("converted", &whole);
    let parts = with_ours(&whole);
    for p in ["document", "header1", "footnotes", "comments", "numbering", "styles"] {
        assert!(parts.iter().any(|x| x.ends_with(&format!("/{p}.xml"))), "{p}: {parts:?}");
    }
    // One that says nothing of us.
    let mut plain = Editor::blank();
    let at = (plain.start(), plain.start());
    let at = plain.write(at, "uno", &[]).unwrap();
    let at = plain.split(at).unwrap();
    plain.write(at, "dos", &[]).unwrap();
    let plain = plain.bytes().unwrap();
    assert!(with_ours(&plain).is_empty());
    let open = || Editor::new(plain.clone()).unwrap();
    // Inserted, with its notes and its lists: its comments are not brought.
    let mut to = open();
    let at = (to.start(), to.start());
    let patch = run(to.snapshot(), from(), Task::Insert).unwrap();
    to.insert_document(at, patch).unwrap();
    let b = to.bytes().unwrap();
    interop::strict::check("inserted", &b);
    let parts = with_ours(&b);
    for p in ["document", "footnotes", "numbering", "styles"] {
        assert!(parts.iter().any(|x| x.ends_with(&format!("/{p}.xml"))), "{p}: {parts:?}");
    }
    // Its changes, and the differences with it.
    for task in [Task::Combine, Task::Compare] {
        let mut to = open();
        let at = (to.start(), to.start());
        let patch = run(to.snapshot(), from(), task).unwrap();
        to.apply_patch(at, patch).unwrap();
        let b = to.bytes().unwrap();
        interop::strict::check(&format!("{task:?}"), &b);
        assert!(with_ours(&b).iter().any(|x| x.ends_with("/document.xml")), "{task:?}: {:?}", with_ours(&b));
    }
}

#[test]
fn a_sheet_of_an_ods_to_xlsx() {
    use spreadsheet::{edit::Editor, Workbook};
    let ods = format!(
        "<?xml version=\"1.0\"?><office:document {SPACES} office:version=\"1.3\" office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\"><office:automatic-styles>\
         <style:style style:name=\"ce1\" style:family=\"table-cell\"><style:table-cell-properties style:rotation-angle=\"45\" style:rotation-align=\"none\" fo:border=\"2.5pt fine-dashed #112233\" style:shadow=\"#808080 0.1cm 0.1cm\"/><style:text-properties style:text-underline-style=\"wave\" fo:font-weight=\"300\"/></style:style>\
         <style:style style:name=\"T1\" style:family=\"text\"><style:text-properties style:text-overline-style=\"solid\" fo:color=\"#ff0000\"/></style:style></office:automatic-styles>\
         <office:body><office:spreadsheet><table:table table:name=\"Suya\"><table:table-column/><table:table-row><table:table-cell table:style-name=\"ce1\" office:value-type=\"string\"><text:p>uno <text:span text:style-name=\"T1\">dos</text:span></text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document>"
    );
    let open = |b: Vec<u8>| (Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b, false).unwrap());
    let own = odf::sheets::to_xlsx(ods.as_bytes()).unwrap().bytes;
    interop::strict::check("converted", &own);
    assert!(!with_ours(&own).is_empty());
    let (from, mut other) = open(own);
    let (mut to, mut e) = open(interop::calc::samples().swap_remove(0).ooxml);
    e.import_sheets(&mut to, 0, &from, &mut other, &[0]).unwrap();
    let b = e.bytes(&to).unwrap();
    assert!(String::from_utf8_lossy(&testdir::package::parts(&b).unwrap().iter().find(|p| p.0 == "xl/workbook.xml").unwrap().1).contains("Suya"));
    interop::strict::check("a sheet of an ODS", &b);
}
