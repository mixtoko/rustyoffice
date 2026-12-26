use super::super::tests::{native_odp, pptx_model};
use super::super::{read_odp, to_pptx, from_pptx, Zip};
use super::*;

fn unzip(b: &[u8], n: &str) -> String {
    String::from_utf8(Zip::from_bytes(b).unwrap().read(n).unwrap()).unwrap()
}
fn in_language(l: &str, other: &str) -> Vec<u8> {
    // Every text in one language but one word.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(native_odp())).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut b = vec![];
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        if name == "content.xml" {
            let x = String::from_utf8(b).unwrap();
            let x = x.replacen("</office:automatic-styles>", &format!("<style:style style:name=\"foreign\" style:family=\"text\"><style:text-properties{other}/></style:style></office:automatic-styles>"), 1);
            b = x.replace("Rombo", "<text:span text:style-name=\"foreign\">Rombo</text:span>").into_bytes();
        } else if name == "styles.xml" {
            let x = String::from_utf8(b).unwrap();
            let d = ["graphic", "presentation"].map(|k| format!("<style:default-style style:family=\"{k}\"><style:text-properties{l}/></style:default-style>")).concat();
            assert!(x.contains("<office:styles>"));
            b = x.replacen("<office:styles>", &format!("<office:styles>{d}"), 1).into_bytes();
        }
        w.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, &b).unwrap();
    }
    w.finish().unwrap().into_inner()
}

#[test]
fn tags() {
    let l = |s: &str| Lang::new(s).map(|l| l.as_str().to_string());
    assert_eq!((l("es-ES").as_deref(), l("ast").as_deref()), (Some("es-ES"), Some("ast")));
    for bad in ["", "e", "none", "zxx", "-es", "a\"/><x/>", "es ES", "zh-Hant-TW-too-long"] {
        assert_eq!(l(bad), None, "{bad}");
    }
    assert_eq!(Lang::from_odf(Some("eu"), Some("none"), None).unwrap().odf(), " fo:language=\"eu\" fo:country=\"none\"");
    assert_eq!(Lang::from_odf(Some("pt"), Some("BR"), None).unwrap().as_str(), "pt-BR");
    assert_eq!(Lang::from_odf(None, Some("BR"), None), None);
    // Those that do not fit in a language and a country, and none.
    let long = Lang::new("ca-ES-valencia").unwrap();
    assert_eq!(long.odf(), " style:rfc-language-tag=\"ca-ES-valencia\" fo:language=\"ca\" fo:country=\"ES\"");
    assert_eq!(Lang::from_odf(Some("ca"), Some("ES"), Some("ca-ES-valencia")), Some(long));
    assert_eq!(Lang::new("sr-Latn-RS").unwrap().odf(), " style:rfc-language-tag=\"sr-Latn-RS\" fo:language=\"sr\" fo:country=\"RS\"");
    assert_eq!([Lang::from_odf(Some("zxx"), Some("none"), None), Lang::from_pptx(Some("es-ES"), Some("1"))], [Some(Lang::NONE); 2]);
    assert_eq!(Lang::NONE.odf(), " fo:language=\"zxx\" fo:country=\"none\"");
}

#[test]
fn language_of_an_odp_and_of_one_word() {
    let odp = in_language(" fo:language=\"de\" fo:country=\"DE\"", " fo:language=\"fr\" fo:country=\"FR\"");
    let p = to_pptx(&odp).unwrap().bytes;
    let x = unzip(&p, "ppt/slides/slide2.xml");
    let i = x.find("Rombo").unwrap();
    assert!(x[..i].rsplit("<a:rPr").next().unwrap().starts_with(" lang=\"fr-FR\""));
    assert!(x.contains("lang=\"de-DE\"") && x.matches("fr-FR").count() == 1 && !x.contains("es-ES"), "{x}");
    // And back.
    let m = pptx_model(&p);
    assert_eq!(m.lang, Lang::new("de-DE"));
    let o = from_pptx(&p).unwrap().bytes;
    assert!(unzip(&o, "styles.xml").contains("<style:text-properties fo:font-size=\"18pt\" style:letter-kerning=\"true\" fo:language=\"de\" fo:country=\"DE\"/>"));
    let c = unzip(&o, "content.xml");
    assert!(c.matches("fo:language=\"fr\"").count() == 1 && !c.contains("fo:language=\"de\""), "{c}");
    assert_eq!(read_odp::read(&mut Zip::from_bytes(&o).unwrap()).unwrap().lang, Lang::new("de-DE"));
}

#[test]
fn without_a_language_that_of_the_program() {
    let x = unzip(&to_pptx(&native_odp()).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(x.contains(&format!("lang=\"{}\"", ooxml::text_language())));
}

#[test]
fn what_is_not_checked_stays_so() {
    let odp = in_language(" fo:language=\"de\" fo:country=\"DE\"", " fo:language=\"zxx\" fo:country=\"none\"");
    let p = to_pptx(&odp).unwrap().bytes;
    let x = unzip(&p, "ppt/slides/slide2.xml");
    let i = x.find("Rombo").unwrap();
    assert!(x[..i].rsplit("<a:rPr").next().unwrap().starts_with(" lang=\"de-DE\" noProof=\"1\""));
    assert_eq!((x.matches("noProof").count(), pptx_model(&p).lang), (1, Lang::new("de-DE")));
    let c = unzip(&from_pptx(&p).unwrap().bytes, "content.xml");
    assert_eq!(c.matches("fo:language=\"zxx\" fo:country=\"none\"").count(), 1, "{c}");
}
