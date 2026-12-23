use super::*;
use crate::slides::model::{Master, Shape, Kind};
use crate::slides::{from_pptx_drawing, read_odp, read_pptx, to_pptx as pptx_of, write_odp, Zip};

const A4: Size = (7_560_000, 10_692_000);
const A3: Size = (15_120_000, 10_692_000);

fn page(master: usize, size: Option<Size>) -> Slide {
    let mut f = Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] });
    (f.bbox.w, f.bbox.h) = (360_000, 360_000);
    Slide { master, size, show_master_shapes: true, shapes: vec![f], ..Default::default() }
}
fn empty_zip() -> Vec<u8> {
    zip::ZipWriter::new(std::io::Cursor::new(vec![])).finish().unwrap().into_inner()
}
fn odg(p: &Pres) -> Vec<u8> {
    let z = empty_zip();
    let mut z = Zip::from_bytes(&z).unwrap();
    write_odp::write(p, &mut z, true).unwrap()
}
fn read(b: &[u8]) -> Pres {
    read_odp::read(&mut Zip::from_bytes(b).unwrap()).unwrap()
}
fn sizes(p: &Pres) -> Vec<Size> {
    p.slides.iter().map(|l| l.size.unwrap_or((p.width, p.height))).collect()
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Zip::from_bytes(b).unwrap().read(n).unwrap()).unwrap()
}
fn mixed() -> Pres {
    let master = |n: &str| Master { name: n.into(), ..Default::default() };
    Pres { width: A3.0, height: A3.1, masters: vec![master("Uno"), master("Dos")], slides: vec![page(0, Some(A4)), page(0, None), page(1, Some(A4)), page(0, Some(A4))], ..Default::default() }
}

#[test]
fn a_master_is_written_once_per_size_and_read_as_one() {
    let p = mixed();
    let b = odg(&p);
    let s = part(&b, "styles.xml");
    // Two sizes, and the first master twice.
    assert_eq!((s.matches("<style:page-layout ").count(), s.matches("<style:master-page ").count()), (2, 3));
    assert!(s.contains("ro:repeats=\"Patron1\"") && s.contains("style:display-name=\"Uno (2)\""));
    let q = read(&b);
    assert_eq!((q.width, q.height), A3);
    assert_eq!((q.masters.len(), sizes(&q)), (2, vec![A4, A3, A4, A4]));
    assert_eq!(q.slides.iter().map(|l| l.master).collect::<Vec<_>>(), [0, 0, 1, 0]);
    // LibreOffice forgets the mark: then they are masters like the others, with the same sizes.
    let mut z = Zip::from_bytes(&b).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for n in z.names.clone() {
        let mut c = z.read(&n).unwrap();
        if n == "styles.xml" {
            c = s.replace(" ro:repeats=\"Patron1\"", "").into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, &c).unwrap();
    }
    let q = read(&w.finish().unwrap().into_inner());
    assert_eq!((q.masters.len(), sizes(&q)), (3, vec![A4, A3, A4, A4]));
}

#[test]
fn the_sizes_go_through_the_pptx_in_memory() {
    let b = odg(&mixed());
    let x = pptx_of(&b).unwrap().bytes;
    let pres = part(&x, "ppt/presentation.xml");
    assert_eq!(pres.matches("<ro:page ").count(), 3);
    let q = read_pptx::read(&mut Zip::from_bytes(&x).unwrap()).unwrap();
    assert_eq!(sizes(&q), [A4, A3, A4, A4]);
    let again = read(&from_pptx_drawing(&x).unwrap().bytes);
    assert_eq!(sizes(&again), [A4, A3, A4, A4]);
}

#[test]
fn one_size_says_nothing_even_if_the_first_master_has_another() {
    let mut p = mixed();
    p.slides = vec![page(1, Some(A4)), page(1, Some(A4))];
    let b = odg(&p);
    let q = read(&b);
    assert_eq!((q.width, q.height), A4);
    assert!(q.slides.iter().all(|l| l.size.is_none() && l.master == 1));
    assert!(!part(&pptx_of(&b).unwrap().bytes, "ppt/presentation.xml").contains("ro:page"));
}

#[test]
fn bad_sizes_are_ignored_or_clamped() {
    let read = |a: &str| from_pptx(&Node::read(format!("<sldId><extLst><ext uri=\"{URI}\"><page {a}/></ext></extLst></sldId>").as_bytes()).unwrap());
    assert_eq!(read("cx=\"0\" cy=\"5\""), None);
    assert_eq!(read("cx=\"-9\""), None);
    assert_eq!(read("cx=\"1\" cy=\"9000000000000000\""), Some(SIDES));
}

#[test]
fn many_masters_of_the_same_name_get_titles_of_their_own_quickly() {
    const N: usize = 100_000;
    let master = |n: &str| Master { name: n.into(), ..Default::default() };
    let mut masters = vec![master("Uno"); N];
    // Already in use: it is skipped.
    masters.push(master("Uno (3)"));
    let slides = (0..N).flat_map(|m| [page(m, Some(A4)), page(m, None)]).collect();
    let p = Pres { width: A3.0, height: A3.1, masters, slides, ..Default::default() };
    let t = std::time::Instant::now();
    let u = used(&p);
    assert!(t.elapsed().as_secs() < 40, "{:?}", t.elapsed());
    let copies: Vec<&str> = u.list.iter().filter(|u| u.repeats.is_some()).map(|u| u.shown.as_str()).collect();
    assert_eq!((copies.len(), copies[0], copies[1]), (N, "Uno (2)", "Uno (4)"));
    assert_eq!(copies.iter().collect::<std::collections::HashSet<_>>().len(), N);
}
