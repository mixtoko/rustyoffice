//! What comes from a document of LibreOffice to one of Word carries what only the first has: the file must
//! say that others can go past it, or Word calls it damaged.
use document::compare::{run, Task};
use document::edit::{Editor, ForeignStyles};
use ooxml::Package;

#[test]
fn from_odt_to_docx() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../odf/tests/fixtures");
    let mut own = 0;
    for f in std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "odt")) {
        let name = f.display().to_string();
        let from = || Package::from_bytes(odf::text::to_docx(&std::fs::read(&f).unwrap()).unwrap().bytes).unwrap();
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
